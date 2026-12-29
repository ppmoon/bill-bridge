use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use bill_domain::{DocumentId, ExtractionStatus, RedactionStatus, SessionId};
use bill_parser::{
    extract_text_spans, materialize_ledger, parse_csv, parse_generic_csv, parse_text_pdf,
    parse_vision_json, ExtractedStatementDraft,
};
use bill_redaction::{
    import_document, redact_text_preserving_columns, ConfirmImageInput, ConfirmTextInput,
    DetectedFormat, SourceDocument, TextRedactionPolicy,
};
use bill_runtime::{
    endpoint_from_provider, validate_egress_url, ProviderConsentToken, SanitizedArtifact,
    SanitizedPayload, DEFAULT_MEMORY_BUDGET_BYTES, MAX_DOCUMENT_BYTES,
};
use serde::Deserialize;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::dto::{
    ConsentTokenRequestDto, CsvDialectDto, DocumentUploadRequestDto, ExtractModeDto,
    ExtractRequestDto, ExtractResponseDto, PageFrameDto, RedactionConfirmRequestDto,
    RedactionConfirmResponseDto, RedactionPreviewDto, RedactionPreviewRequestDto,
    SourceDocumentDto,
};
use crate::error::ApiError;
use crate::AppState;

/// Per-session Stage 1/2 documents. Raw bytes live only inside `bill-redaction`.
#[derive(Clone)]
pub struct DocumentStore {
    inner: Arc<Mutex<HashMap<SessionId, SessionDocuments>>>,
    memory_budget: usize,
}

#[derive(Default)]
struct SessionDocuments {
    records: HashMap<DocumentId, DocumentRecord>,
    memory_bytes: usize,
}

struct DocumentRecord {
    document: SourceDocument,
    pdf_draft: Option<ExtractedStatementDraft>,
    extraction_status: ExtractionStatus,
    statement_id: Option<bill_domain::StatementId>,
}

impl DocumentStore {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            memory_budget: DEFAULT_MEMORY_BUDGET_BYTES,
        }
    }

    pub async fn drop_session(&self, session_id: SessionId) {
        self.inner.lock().await.remove(&session_id);
    }

    pub async fn clear(&self) {
        self.inner.lock().await.clear();
    }

    async fn memory_used(&self) -> usize {
        self.inner
            .lock()
            .await
            .values()
            .map(|session| session.memory_bytes)
            .sum()
    }
}

impl Default for DocumentStore {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Deserialize)]
pub struct UploadQuery {
    pub filename: Option<String>,
    pub flow: Option<String>,
}

pub async fn upload_document(
    State(state): State<AppState>,
    Path(sid): Path<String>,
    Query(query): Query<UploadQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    let session_id = parse_session_id(&sid)?;
    ensure_session(&state, session_id).await?;
    let (filename, flow, bytes) = decode_upload(&headers, &query, &body)?;
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(ApiError::payload_too_large());
    }
    enforce_budget(&state, bytes.len() + filename.len()).await?;

    let mut document = import_document(session_id, &filename, bytes).map_err(ApiError::from)?;
    classify_pdf_flow(&mut document, flow.as_deref())?;
    let preview = prepare_uploaded_document(&mut document)?;
    let dto = source_document_dto(&document, preview);

    let mut guard = state.documents.inner.lock().await;
    let session = guard.entry(session_id).or_default();
    session.memory_bytes = session
        .memory_bytes
        .saturating_add(document_memory_bytes(&document));
    session.records.insert(
        document.id,
        DocumentRecord {
            document,
            pdf_draft: None,
            extraction_status: ExtractionStatus::Pending,
            statement_id: None,
        },
    );
    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn preview_redaction(
    State(state): State<AppState>,
    Path((sid, did)): Path<(String, String)>,
    payload: Result<Json<RedactionPreviewRequestDto>, JsonRejection>,
) -> Result<Json<RedactionPreviewDto>, ApiError> {
    let Json(body) = payload.map_err(|err| crate::map_json_rejection(&err))?;
    let session_id = parse_session_id(&sid)?;
    let document_id = parse_document_id(&did)?;
    ensure_session(&state, session_id).await?;
    let policy = body
        .policy
        .map(TextRedactionPolicy::from)
        .unwrap_or_default();

    let preview = state
        .documents
        .with_record_mut(session_id, document_id, |record| {
            if !record.document.raw_bytes_present() {
                return Err(ApiError::from(
                    bill_redaction::RedactionError::RawBytesAlreadyReleased,
                ));
            }
            if record.document.status == RedactionStatus::Redacting
                && record.document.detected_format.is_text_like()
            {
                let _ = record.document.update_text_policy(policy.clone());
            }
            preview_for_document(&record.document, &policy)
        })
        .await?;
    Ok(Json(preview))
}

pub async fn confirm_redaction(
    State(state): State<AppState>,
    Path((sid, did)): Path<(String, String)>,
    payload: Result<Json<RedactionConfirmRequestDto>, JsonRejection>,
) -> Result<Json<RedactionConfirmResponseDto>, ApiError> {
    let Json(body) = payload.map_err(|err| crate::map_json_rejection(&err))?;
    let session_id = parse_session_id(&sid)?;
    let document_id = parse_document_id(&did)?;
    ensure_session(&state, session_id).await?;

    let response = {
        let mut guard = state.documents.inner.lock().await;
        let session = guard
            .get_mut(&session_id)
            .ok_or_else(|| ApiError::not_found("document not found"))?;
        let record = session
            .records
            .get_mut(&document_id)
            .ok_or_else(|| ApiError::not_found("document not found"))?;
        let before = document_memory_bytes(&record.document);
        confirm_record(record, body)?;
        if record.document.raw_bytes_present() {
            return Err(ApiError::from(
                bill_redaction::RedactionError::RawBytesRequired,
            ));
        }
        let after = document_memory_bytes(&record.document);
        session.memory_bytes = session
            .memory_bytes
            .saturating_sub(before)
            .saturating_add(after);
        let artifact = record
            .document
            .sanitized_artifact()
            .ok_or_else(|| ApiError::bad_request("sanitized artifact missing"))?;
        RedactionConfirmResponseDto {
            document_id,
            artifact_id: artifact.id,
            sanitized_hash: artifact.sanitized_hash.clone(),
            status: record.document.status,
            raw_bytes_present: record.document.raw_bytes_present(),
        }
    };
    Ok(Json(response))
}

pub async fn issue_consent_token(
    State(state): State<AppState>,
    Path((sid, did)): Path<(String, String)>,
    payload: Result<Json<ConsentTokenRequestDto>, JsonRejection>,
) -> Result<(StatusCode, Json<ProviderConsentToken>), ApiError> {
    let Json(body) = payload.map_err(|err| crate::map_json_rejection(&err))?;
    let session_id = parse_session_id(&sid)?;
    let document_id = parse_document_id(&did)?;
    ensure_session(&state, session_id).await?;

    let sanitized_hash = state
        .documents
        .with_record(session_id, document_id, |record| {
            if record.document.status != RedactionStatus::RedactedConfirmed {
                return Err(ApiError::from(
                    bill_redaction::RedactionError::IllegalTransition(
                        "consent requires RedactedConfirmed",
                    ),
                ));
            }
            let artifact = record
                .document
                .sanitized_artifact()
                .ok_or_else(|| ApiError::bad_request("sanitized artifact missing"))?;
            if let Some(expected) = body.sanitized_hash.as_deref() {
                if expected != artifact.sanitized_hash {
                    return Err(ApiError::from(
                        bill_runtime::RuntimeError::ConsentHashMismatch,
                    ));
                }
            }
            Ok(artifact.sanitized_hash.clone())
        })
        .await?;

    let endpoint = endpoint_from_provider(&body.target_provider).map_err(ApiError::from)?;
    validate_egress_url(&endpoint).map_err(ApiError::from)?;

    let token = state
        .runtime
        .store
        .issue_consent_token(
            session_id,
            sanitized_hash,
            body.target_provider,
            body.target_model,
        )
        .await
        .map_err(ApiError::from)?;
    Ok((StatusCode::CREATED, Json(token)))
}

pub async fn extract_document(
    State(state): State<AppState>,
    Path((sid, did)): Path<(String, String)>,
    payload: Result<Json<ExtractRequestDto>, JsonRejection>,
) -> Result<Json<ExtractResponseDto>, ApiError> {
    let Json(body) = payload.map_err(|err| crate::map_json_rejection(&err))?;
    let session_id = parse_session_id(&sid)?;
    let document_id = parse_document_id(&did)?;
    ensure_session(&state, session_id).await?;

    let snapshot = state
        .documents
        .with_record(session_id, document_id, |record| {
            if record.document.status != RedactionStatus::RedactedConfirmed {
                return Err(ApiError::from(
                    bill_redaction::RedactionError::IllegalTransition(
                        "extract requires RedactedConfirmed",
                    ),
                ));
            }
            Ok(ExtractSnapshot {
                format: record.document.detected_format,
                pdf_draft: record.pdf_draft.clone(),
                artifact: clone_runtime_artifact(record)?,
            })
        })
        .await?;

    let mode = body
        .mode
        .unwrap_or_else(|| infer_extract_mode(snapshot.format, &snapshot.artifact));
    let (draft, warnings) = match mode {
        ExtractModeDto::Deterministic => {
            deterministic_extract(&snapshot, body.csv_dialect, body.csv_column_map)?
        }
        ExtractModeDto::Vision => {
            let token_id = body
                .consent_token_id
                .ok_or_else(|| ApiError::from(bill_runtime::RuntimeError::EgressConsentRequired))?;
            let response = state
                .runtime
                .egress
                .extract_for_session(
                    &state.runtime.store,
                    session_id,
                    &snapshot.artifact,
                    token_id,
                )
                .await
                .map_err(ApiError::from)?;
            let draft = parse_vision_json(&response.json_body).map_err(ApiError::from)?;
            let warnings = draft.parse_warnings.clone();
            (draft, warnings)
        }
    };

    let statement_id = Uuid::new_v4();
    let ledger = materialize_ledger(&draft, session_id, statement_id, document_id)
        .map_err(ApiError::from)?;
    let stored = state
        .workbench
        .insert_ledger(session_id, ledger)
        .await
        .map_err(ApiError::from)?;

    state
        .documents
        .with_record_mut(session_id, document_id, |record| {
            record.extraction_status = ExtractionStatus::DraftReady;
            record.statement_id = Some(stored.id);
            Ok(())
        })
        .await?;

    Ok(Json(ExtractResponseDto {
        document_id,
        statement_id: stored.id,
        extraction_status: ExtractionStatus::DraftReady,
        verification_status: stored.report.status,
        parse_warnings: warnings,
        ledger: stored,
    }))
}

struct ExtractSnapshot {
    format: DetectedFormat,
    pdf_draft: Option<ExtractedStatementDraft>,
    artifact: SanitizedArtifact,
}

fn infer_extract_mode(format: DetectedFormat, artifact: &SanitizedArtifact) -> ExtractModeDto {
    match artifact.payload {
        SanitizedPayload::RedactedPngFrames(_) => ExtractModeDto::Vision,
        SanitizedPayload::MaskedText(_) => {
            if matches!(
                format,
                DetectedFormat::ScannedPdf | DetectedFormat::ImageScreenshot
            ) {
                ExtractModeDto::Vision
            } else {
                ExtractModeDto::Deterministic
            }
        }
    }
}

fn deterministic_extract(
    snapshot: &ExtractSnapshot,
    dialect: Option<CsvDialectDto>,
    column_map: Option<crate::dto::CsvColumnMapDto>,
) -> Result<(ExtractedStatementDraft, Vec<String>), ApiError> {
    match snapshot.format {
        DetectedFormat::CsvWechat | DetectedFormat::CsvAlipay | DetectedFormat::CsvBankGeneric => {
            let text = match &snapshot.artifact.payload {
                SanitizedPayload::MaskedText(text) => text.as_str(),
                SanitizedPayload::RedactedPngFrames(_) => {
                    return Err(ApiError::bad_request("CSV extract requires masked text"));
                }
            };
            let draft = if let Some(map) = column_map {
                parse_generic_csv(text, &map.into()).map_err(ApiError::from)?
            } else {
                parse_csv(text, dialect.map(Into::into)).map_err(ApiError::from)?
            };
            let warnings = draft.parse_warnings.clone();
            Ok((draft, warnings))
        }
        DetectedFormat::TextPdf => {
            let draft = snapshot.pdf_draft.clone().ok_or_else(|| {
                ApiError::bad_request("text PDF extract requires a confirmed local parse draft")
            })?;
            let warnings = draft.parse_warnings.clone();
            Ok((draft, warnings))
        }
        DetectedFormat::ScannedPdf | DetectedFormat::ImageScreenshot => Err(ApiError::from(
            bill_runtime::RuntimeError::EgressConsentRequired,
        )),
    }
}

fn confirm_record(
    record: &mut DocumentRecord,
    body: RedactionConfirmRequestDto,
) -> Result<(), ApiError> {
    let frames = decode_frames(body.frames_base64.as_deref())?;
    if !frames.is_empty() {
        let pages = body
            .pages
            .unwrap_or_default()
            .into_iter()
            .map(Into::into)
            .collect();
        record
            .document
            .confirm_image_redaction(ConfirmImageInput { frames, pages })
            .map_err(ApiError::from)?;
        record.pdf_draft = None;
        return Ok(());
    }

    if record.document.detected_format.is_text_like() {
        let policy = body
            .policy
            .map(TextRedactionPolicy::from)
            .unwrap_or_default();
        record
            .document
            .confirm_text_redaction(ConfirmTextInput { policy })
            .map_err(ApiError::from)?;
        return Ok(());
    }

    if record.document.detected_format == DetectedFormat::TextPdf {
        let policy = body
            .policy
            .map(TextRedactionPolicy::from)
            .unwrap_or_default();
        let raw = record
            .document
            .raw_bytes_slice()
            .ok_or_else(|| ApiError::from(bill_redaction::RedactionError::RawBytesRequired))?
            .to_vec();
        let draft = parse_text_pdf(&raw).map_err(ApiError::from)?;
        let extracted = pdf_preview_text(&raw)?;
        let (masked, _) = redact_text_preserving_columns(&extracted, &policy);
        record
            .document
            .confirm_masked_text(masked, policy)
            .map_err(ApiError::from)?;
        record.pdf_draft = Some(draft);
        return Ok(());
    }

    Err(ApiError::from(
        bill_redaction::RedactionError::InvalidRedactionInput(
            "image confirmation requires redacted PNG frames",
        ),
    ))
}

fn prepare_uploaded_document(
    document: &mut SourceDocument,
) -> Result<Option<RedactionPreviewDto>, ApiError> {
    if document.detected_format.is_text_like() {
        document.apply_auto_rules().map_err(ApiError::from)?;
        let policy = document.text_policy.clone().unwrap_or_default();
        return Ok(Some(preview_for_document(document, &policy)?));
    }
    if document.detected_format == DetectedFormat::TextPdf {
        document.open_canvas(Vec::new()).map_err(ApiError::from)?;
        document.text_policy = Some(TextRedactionPolicy::default());
        return Ok(Some(preview_for_document(
            document,
            &TextRedactionPolicy::default(),
        )?));
    }
    document.open_canvas(Vec::new()).map_err(ApiError::from)?;
    Ok(None)
}

fn preview_for_document(
    document: &SourceDocument,
    policy: &TextRedactionPolicy,
) -> Result<RedactionPreviewDto, ApiError> {
    if document.detected_format.is_text_like() {
        let (masked, audit) = document
            .preview_text_redaction(policy)
            .map_err(ApiError::from)?;
        return Ok(RedactionPreviewDto {
            masked_text: masked,
            audit: audit.into(),
        });
    }
    if document.detected_format == DetectedFormat::TextPdf {
        let raw = document.raw_bytes_slice().ok_or_else(|| {
            ApiError::from(bill_redaction::RedactionError::RawBytesAlreadyReleased)
        })?;
        let extracted = pdf_preview_text(raw)?;
        let (masked, audit) = redact_text_preserving_columns(&extracted, policy);
        return Ok(RedactionPreviewDto {
            masked_text: masked,
            audit: audit.into(),
        });
    }
    Err(ApiError::bad_request(
        "text preview is only available for CSV, text, or text PDF documents",
    ))
}

fn classify_pdf_flow(document: &mut SourceDocument, flow: Option<&str>) -> Result<(), ApiError> {
    if let Some(flow) = flow {
        match flow {
            "scanned" | "scanned_pdf" => {
                document.detected_format = DetectedFormat::ScannedPdf;
                return Ok(());
            }
            "image" | "screenshot" => {
                document.detected_format = DetectedFormat::ImageScreenshot;
                return Ok(());
            }
            "text" | "text_pdf" | "csv" => return Ok(()),
            _ => return Err(ApiError::bad_request("unknown document flow")),
        }
    }
    if document.detected_format == DetectedFormat::TextPdf {
        if let Some(raw) = document.raw_bytes_slice() {
            if parse_text_pdf(raw).is_err() {
                document.detected_format = DetectedFormat::ScannedPdf;
            }
        }
    }
    Ok(())
}

fn decode_upload(
    headers: &HeaderMap,
    query: &UploadQuery,
    body: &Bytes,
) -> Result<(String, Option<String>, Vec<u8>), ApiError> {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if content_type.starts_with("application/json") {
        let dto: DocumentUploadRequestDto =
            serde_json::from_slice(body).map_err(|err| ApiError::bad_request(err.to_string()))?;
        let bytes = match dto.content_base64 {
            Some(encoded) => decode_base64(&encoded)?,
            None => return Err(ApiError::bad_request("JSON upload requires content_base64")),
        };
        let flow = dto.flow.or_else(|| query.flow.clone());
        return Ok((dto.filename, flow, bytes));
    }
    let filename = query
        .filename
        .clone()
        .or_else(|| {
            headers
                .get("x-filename")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "upload.bin".into());
    Ok((filename, query.flow.clone(), body.to_vec()))
}

fn decode_frames(frames: Option<&[String]>) -> Result<Vec<Vec<u8>>, ApiError> {
    let Some(frames) = frames else {
        return Ok(Vec::new());
    };
    frames.iter().map(|frame| decode_base64(frame)).collect()
}

fn source_document_dto(
    document: &SourceDocument,
    preview: Option<RedactionPreviewDto>,
) -> SourceDocumentDto {
    SourceDocumentDto {
        document_id: document.id,
        session_id: document.session_id,
        original_filename: document.original_filename.clone(),
        detected_format: document.detected_format.into(),
        encoding: document.encoding.into(),
        status: document.status,
        raw_bytes_present: document.raw_bytes_present(),
        text_policy: document.text_policy.clone().map(Into::into),
        pages: document.pages.iter().map(PageFrameDto::from).collect(),
        artifact_id: document.active_artifact_id,
        sanitized_hash: document
            .sanitized_artifact()
            .map(|artifact| artifact.sanitized_hash.clone()),
        preview,
    }
}

fn clone_runtime_artifact(record: &DocumentRecord) -> Result<SanitizedArtifact, ApiError> {
    let artifact = record
        .document
        .sanitized_artifact()
        .ok_or_else(|| ApiError::bad_request("sanitized artifact missing"))?;
    let payload = match &artifact.payload {
        bill_redaction::SanitizedPayload::MaskedText(text) => {
            SanitizedPayload::MaskedText(text.clone())
        }
        bill_redaction::SanitizedPayload::RedactedPngFrames(frames) => {
            SanitizedPayload::RedactedPngFrames(frames.clone())
        }
    };
    Ok(SanitizedArtifact {
        id: artifact.id,
        document_id: artifact.document_id,
        sanitized_hash: artifact.sanitized_hash.clone(),
        payload,
        confirmed_at_utc: artifact.confirmed_at_utc.clone(),
    })
}

fn document_memory_bytes(document: &SourceDocument) -> usize {
    document
        .raw_byte_len()
        .saturating_add(document.original_filename.len())
        .saturating_add(document.sanitized_payload_len())
}

async fn enforce_budget(state: &AppState, needed: usize) -> Result<(), ApiError> {
    let used = state.documents.memory_used().await;
    let runtime_used = state.runtime.store.memory_used().await;
    if used.saturating_add(runtime_used).saturating_add(needed) > state.documents.memory_budget {
        return Err(ApiError::payload_too_large());
    }
    Ok(())
}

impl DocumentStore {
    async fn with_record<R>(
        &self,
        session_id: SessionId,
        document_id: DocumentId,
        f: impl FnOnce(&DocumentRecord) -> Result<R, ApiError>,
    ) -> Result<R, ApiError> {
        let guard = self.inner.lock().await;
        let record = guard
            .get(&session_id)
            .and_then(|session| session.records.get(&document_id))
            .ok_or_else(|| ApiError::not_found("document not found"))?;
        f(record)
    }

    async fn with_record_mut<R>(
        &self,
        session_id: SessionId,
        document_id: DocumentId,
        f: impl FnOnce(&mut DocumentRecord) -> Result<R, ApiError>,
    ) -> Result<R, ApiError> {
        let mut guard = self.inner.lock().await;
        let record = guard
            .get_mut(&session_id)
            .and_then(|session| session.records.get_mut(&document_id))
            .ok_or_else(|| ApiError::not_found("document not found"))?;
        f(record)
    }
}

async fn ensure_session(state: &AppState, session_id: SessionId) -> Result<(), ApiError> {
    state
        .runtime
        .store
        .get(session_id)
        .await
        .map_err(ApiError::from)?;
    Ok(())
}

fn parse_session_id(raw: &str) -> Result<SessionId, ApiError> {
    Uuid::parse_str(raw).map_err(|_| ApiError::bad_request("session id must be a UUID"))
}

fn parse_document_id(raw: &str) -> Result<DocumentId, ApiError> {
    Uuid::parse_str(raw).map_err(|_| ApiError::bad_request("document id must be a UUID"))
}

fn pdf_preview_text(raw: &[u8]) -> Result<String, ApiError> {
    let (spans, _) = extract_text_spans(raw).map_err(ApiError::from)?;
    Ok(spans
        .into_iter()
        .map(|span| span.text)
        .collect::<Vec<_>>()
        .join("\n"))
}

fn decode_base64(input: &str) -> Result<Vec<u8>, ApiError> {
    fn val(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let filtered: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if filtered.len() % 4 != 0 {
        return Err(ApiError::bad_request("invalid base64 payload"));
    }
    let mut out = Vec::with_capacity(filtered.len() / 4 * 3);
    for chunk in filtered.as_chunks::<4>().0 {
        let pad = chunk.iter().filter(|b| **b == b'=').count();
        let n0 = val(chunk[0]).ok_or_else(|| ApiError::bad_request("invalid base64 payload"))?;
        let n1 = val(chunk[1]).ok_or_else(|| ApiError::bad_request("invalid base64 payload"))?;
        let n2 = if chunk[2] == b'=' {
            0
        } else {
            val(chunk[2]).ok_or_else(|| ApiError::bad_request("invalid base64 payload"))?
        };
        let n3 = if chunk[3] == b'=' {
            0
        } else {
            val(chunk[3]).ok_or_else(|| ApiError::bad_request("invalid base64 payload"))?
        };
        out.push((n0 << 2) | (n1 >> 4));
        if pad < 2 {
            out.push((n1 << 4) | (n2 >> 2));
        }
        if pad < 1 {
            out.push((n2 << 6) | n3);
        }
    }
    Ok(out)
}
