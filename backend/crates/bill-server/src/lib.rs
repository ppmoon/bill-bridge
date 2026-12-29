//! Axum access layer. Handlers stay free of financial calculations.

#![forbid(unsafe_code)]

mod documents;
mod dto;
mod error;
mod security;
mod serve;
mod spa;
mod workbench;

use std::time::Duration;

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use bill_domain::{DomainError, LedgerCommand, SessionId, StatementId, StatementLedger};
use bill_export::{export_with_gate, ExportRequest};
use bill_playbook::{
    detect_internal_transfers, run_builtin_playbooks, summarize_trust, AnalysisScope,
};
use bill_runtime::{format_utc, RuntimeHandle};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

pub use documents::DocumentStore;
pub use dto::{
    ConsentTokenRequestDto, CsvColumnMapDto, CsvDialectDto, DateProbeDto, DetectedFormatDto,
    DirectionConventionDto, DocumentUploadRequestDto, ExportRequestDto, ExtractModeDto,
    ExtractRequestDto, ExtractResponseDto, LedgerCommandRequestDto, LedgerCommandResponseDto,
    LedgerListDto, LedgerSummaryDto, PageFrameDto, PlaybookRunRequestDto, PlaybookRunResponseDto,
    RedactionAuditSummaryDto, RedactionConfirmRequestDto, RedactionConfirmResponseDto,
    RedactionPreviewDto, RedactionPreviewRequestDto, RedactionRegionDto, RedactionRegionKindDto,
    SessionCreatedDto, SessionOverviewDto, SourceDocumentDto, TextEncodingDto,
    TextRedactionPolicyDto, UndoRedoRequestDto, WorkspaceGateStatusDto,
};
pub use error::{ApiError, ApiErrorBody, ApiErrorEnvelope};
pub use security::{
    generate_api_token, parse_allowed_host, CONTENT_SECURITY_POLICY, MAX_BODY_BYTES, TOKEN_HEADER,
};
pub use serve::{
    bind_addr as bind_listener, bind_loopback, run_until_shutdown, serve_listener,
    serve_listener_with_options, ServeOptions,
};
pub use spa::spa_assets_embedded;
pub use workbench::WorkbenchStore;

/// Loopback-only bind host. Non-loopback addresses are rejected.
pub const BIND_HOST: &str = "127.0.0.1";
/// Local development port from the architecture baseline.
pub const BIND_PORT: u16 = 38421;

pub const CACHE_CONTROL_NO_STORE: &str = "no-store, no-cache, must-revalidate";

#[derive(Clone)]
pub struct AppState {
    pub api_token: String,
    pub bind_port: u16,
    /// When true, loopback Host/Origin checks accept any TCP port.
    pub allow_any_loopback_port: bool,
    /// Extra Host/Origin names allowed besides loopback. Empty keeps local-only checks.
    pub allowed_hosts: Vec<String>,
    pub max_body_bytes: usize,
    pub runtime: RuntimeHandle,
    pub workbench: WorkbenchStore,
    pub documents: DocumentStore,
}

impl AppState {
    pub fn new(api_token: String) -> Self {
        Self::with_bind_port(api_token, BIND_PORT)
    }

    pub fn with_bind_port(api_token: String, bind_port: u16) -> Self {
        Self {
            api_token,
            bind_port,
            allow_any_loopback_port: false,
            allowed_hosts: Vec::new(),
            max_body_bytes: MAX_BODY_BYTES,
            runtime: RuntimeHandle::new().expect("egress guard"),
            workbench: WorkbenchStore::new(),
            documents: DocumentStore::new(),
        }
    }

    pub fn for_test(api_token: impl Into<String>) -> Self {
        Self::for_test_with_vision_timeout(api_token, bill_runtime::DEFAULT_VISION_TIMEOUT)
    }

    pub fn for_test_with_vision_timeout(api_token: impl Into<String>, timeout: Duration) -> Self {
        Self {
            api_token: api_token.into(),
            bind_port: BIND_PORT,
            allow_any_loopback_port: false,
            allowed_hosts: Vec::new(),
            max_body_bytes: MAX_BODY_BYTES,
            runtime: RuntimeHandle::with_timeout(timeout).expect("egress guard"),
            workbench: WorkbenchStore::new(),
            documents: DocumentStore::new(),
        }
    }

    /// Test and extraction hook: materialize a ledger into the in-memory workbench.
    pub async fn seed_ledger(
        &self,
        session_id: SessionId,
        ledger: StatementLedger,
    ) -> Result<StatementLedger, DomainError> {
        self.workbench.insert_ledger(session_id, ledger).await
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new(generate_api_token())
    }
}

#[derive(Debug, Serialize)]
struct HealthBody {
    status: &'static str,
}

pub fn app() -> Router {
    app_with_state(AppState::default())
}

pub fn app_with_state(state: AppState) -> Router {
    let max_body = state.max_body_bytes;
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/sessions", post(create_session))
        .route(
            "/api/v1/sessions/:id",
            get(get_session).delete(delete_session),
        )
        .route("/api/v1/sessions/:sid/ledgers", get(list_ledgers))
        .route("/api/v1/sessions/:sid/ledgers/:lid", get(get_ledger))
        .route(
            "/api/v1/sessions/:sid/ledgers/:lid/commands",
            post(apply_command),
        )
        .route("/api/v1/sessions/:sid/ledgers/:lid/undo", post(undo_ledger))
        .route("/api/v1/sessions/:sid/ledgers/:lid/redo", post(redo_ledger))
        .route("/api/v1/sessions/:sid/playbooks/run", post(run_playbooks))
        .route("/api/v1/sessions/:sid/exports", post(create_export))
        .route(
            "/api/v1/sessions/:sid/documents",
            post(documents::upload_document),
        )
        .route(
            "/api/v1/sessions/:sid/documents/:did/redaction/preview",
            post(documents::preview_redaction),
        )
        .route(
            "/api/v1/sessions/:sid/documents/:did/redaction/confirm",
            post(documents::confirm_redaction),
        )
        .route(
            "/api/v1/sessions/:sid/documents/:did/consent-tokens",
            post(documents::issue_consent_token),
        )
        .route(
            "/api/v1/sessions/:sid/documents/:did/extract",
            post(documents::extract_document),
        )
        .route("/api/v1/dates/parse", post(parse_date))
        .fallback(spa::spa_handler)
        .layer(DefaultBodyLimit::max(max_body))
        .layer(middleware::from_fn(security::payload_too_large_middleware))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security::security_middleware,
        ))
        .layer(middleware::from_fn(security::cache_control_middleware))
        .layer(middleware::from_fn(security::csp_middleware))
        .with_state(state)
}

async fn health(State(_state): State<AppState>) -> Response {
    (StatusCode::OK, Json(HealthBody { status: "ok" })).into_response()
}

async fn create_session(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    let (session_id, session_revision) = state
        .runtime
        .store
        .create_session()
        .await
        .map_err(ApiError::from)?;
    Ok((
        StatusCode::CREATED,
        Json(SessionCreatedDto {
            session_id,
            session_revision,
        }),
    ))
}

async fn get_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<SessionOverviewDto>, ApiError> {
    let session_id = parse_session_id(&id)?;
    let handle = state
        .runtime
        .store
        .get(session_id)
        .await
        .map_err(ApiError::from)?;
    let runtime = handle.lock().await;
    Ok(Json(SessionOverviewDto {
        session_id: runtime.id,
        session_revision: runtime.session_revision,
        created_at_utc: runtime.created_at_utc.clone(),
    }))
}

async fn delete_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let session_id = parse_session_id(&id)?;
    state
        .runtime
        .store
        .delete_session(session_id)
        .await
        .map_err(ApiError::from)?;
    state.workbench.drop_session(session_id).await;
    state.documents.drop_session(session_id).await;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_ledgers(
    State(state): State<AppState>,
    Path(sid): Path<String>,
) -> Result<Json<LedgerListDto>, ApiError> {
    let session_id = parse_session_id(&sid)?;
    ensure_session(&state, session_id).await?;
    let ledgers = state
        .workbench
        .with_session(session_id, |bench| bench.snapshots())
        .await;
    Ok(Json(LedgerListDto {
        ledgers: ledgers.iter().map(dto::summarize_ledger).collect(),
    }))
}

async fn get_ledger(
    State(state): State<AppState>,
    Path((sid, lid)): Path<(String, String)>,
) -> Result<Json<StatementLedger>, ApiError> {
    let session_id = parse_session_id(&sid)?;
    let statement_id = parse_statement_id(&lid)?;
    ensure_session(&state, session_id).await?;
    let ledger = state
        .workbench
        .with_session(session_id, |bench| {
            bench
                .ledgers
                .get(&statement_id)
                .map(|session| session.ledger.clone())
        })
        .await
        .ok_or_else(|| ApiError::not_found("ledger not found"))?;
    Ok(Json(ledger))
}

async fn apply_command(
    State(state): State<AppState>,
    Path((sid, lid)): Path<(String, String)>,
    payload: Result<Json<LedgerCommandRequestDto>, JsonRejection>,
) -> Result<Json<LedgerCommandResponseDto>, ApiError> {
    let Json(body) = payload.map_err(|err| map_json_rejection(&err))?;
    mutate_ledger(
        state,
        sid,
        lid,
        body.expected_revision,
        Mutation::Command(body.command),
    )
    .await
}

async fn undo_ledger(
    State(state): State<AppState>,
    Path((sid, lid)): Path<(String, String)>,
    payload: Result<Json<UndoRedoRequestDto>, JsonRejection>,
) -> Result<Json<LedgerCommandResponseDto>, ApiError> {
    let Json(body) = payload.map_err(|err| map_json_rejection(&err))?;
    mutate_ledger(state, sid, lid, body.expected_revision, Mutation::Undo).await
}

async fn redo_ledger(
    State(state): State<AppState>,
    Path((sid, lid)): Path<(String, String)>,
    payload: Result<Json<UndoRedoRequestDto>, JsonRejection>,
) -> Result<Json<LedgerCommandResponseDto>, ApiError> {
    let Json(body) = payload.map_err(|err| map_json_rejection(&err))?;
    mutate_ledger(state, sid, lid, body.expected_revision, Mutation::Redo).await
}

enum Mutation {
    Command(LedgerCommand),
    Undo,
    Redo,
}

async fn mutate_ledger(
    state: AppState,
    sid: String,
    lid: String,
    expected_revision: u64,
    mutation: Mutation,
) -> Result<Json<LedgerCommandResponseDto>, ApiError> {
    let session_id = parse_session_id(&sid)?;
    let statement_id = parse_statement_id(&lid)?;
    ensure_session(&state, session_id).await?;

    let result = state
        .workbench
        .with_session_mut(session_id, |bench| {
            let session = bench
                .ledgers
                .get_mut(&statement_id)
                .ok_or_else(|| ApiError::not_found("ledger not found"))?;
            let before_ids: Vec<_> = session.ledger.rows.iter().map(|row| row.id).collect();
            let apply_result = match mutation {
                Mutation::Command(command) => session.apply(expected_revision, command),
                Mutation::Undo => session.undo(expected_revision),
                Mutation::Redo => session.redo(expected_revision),
            };
            if let Err(DomainError::RevisionConflict { expected, actual }) = apply_result {
                return Err(ApiError::revision_conflict(json!({
                    "expected_revision": expected,
                    "actual_revision": actual,
                    "ledger": session.ledger,
                })));
            }
            apply_result.map_err(ApiError::from)?;
            let after_ids: Vec<_> = session.ledger.rows.iter().map(|row| row.id).collect();
            let removed_row_ids = before_ids
                .into_iter()
                .filter(|id| !after_ids.contains(id))
                .collect();
            let revision = session.ledger.revision;
            let updated_rows = session.ledger.rows.clone();
            let report = session.ledger.report.clone();
            let ledger = session.ledger.clone();
            let snapshots = bench.snapshots();
            Ok(LedgerCommandResponseDto {
                revision,
                updated_rows,
                removed_row_ids,
                report,
                gate_status: dto::workspace_gate(&snapshots),
                ledger,
            })
        })
        .await?;
    Ok(Json(result))
}

async fn run_playbooks(
    State(state): State<AppState>,
    Path(sid): Path<String>,
    payload: Result<Json<PlaybookRunRequestDto>, JsonRejection>,
) -> Result<Json<PlaybookRunResponseDto>, ApiError> {
    let Json(body) = payload.map_err(|err| map_json_rejection(&err))?;
    let session_id = parse_session_id(&sid)?;
    ensure_session(&state, session_id).await?;
    let snapshots = state
        .workbench
        .with_session(session_id, |bench| bench.snapshots())
        .await;
    let refs: Vec<&StatementLedger> = snapshots.iter().collect();
    let scope = body.scope.unwrap_or_else(|| AnalysisScope {
        statement_ids: snapshots.iter().map(|ledger| ledger.id).collect(),
        date_range: None,
        exclude_confirmed_internal_transfers: true,
    });
    let transfers = detect_internal_transfers(&refs, &scope);
    let confirmed: Vec<_> = transfers
        .iter()
        .filter(|pair| pair.status == bill_playbook::TransferPairStatus::Confirmed)
        .cloned()
        .collect();
    let (playbook1, playbook2, playbook3) =
        run_builtin_playbooks(&refs, &scope, &confirmed).map_err(ApiError::from)?;
    Ok(Json(PlaybookRunResponseDto {
        trust: summarize_trust(&refs),
        playbook1,
        playbook2,
        playbook3,
        internal_transfers: transfers,
    }))
}

async fn create_export(
    State(state): State<AppState>,
    Path(sid): Path<String>,
    payload: Result<Json<ExportRequestDto>, JsonRejection>,
) -> Result<Json<bill_export::ExportArtifact>, ApiError> {
    let Json(body) = payload.map_err(|err| map_json_rejection(&err))?;
    let session_id = parse_session_id(&sid)?;
    ensure_session(&state, session_id).await?;
    let snapshots = state
        .workbench
        .with_session(session_id, |bench| bench.snapshots())
        .await;
    let selected = if let Some(ids) = body.statement_ids {
        let mut chosen = Vec::new();
        for id in ids {
            let ledger = snapshots
                .iter()
                .find(|ledger| ledger.id == id)
                .cloned()
                .ok_or_else(|| ApiError::not_found("ledger not found"))?;
            chosen.push(ledger);
        }
        chosen
    } else {
        snapshots
    };
    let created_at_utc = format_utc(state.runtime.store.clock().now());
    let artifact = export_with_gate(ExportRequest {
        session_id,
        ledgers: selected,
        target_format: body.target_format,
        force_ack: body.force_export_acknowledgment,
        beancount_mapping: body.beancount_mapping,
        created_at_utc,
    })
    .map_err(ApiError::from)?;
    Ok(Json(artifact))
}

async fn parse_date(
    payload: Result<Json<DateProbeDto>, JsonRejection>,
) -> Result<Json<DateProbeDto>, ApiError> {
    match payload {
        Ok(Json(dto)) => Ok(Json(dto)),
        Err(err) => {
            if let Some(mapped) = error::map_date_rejection(&err.body_text()) {
                Err(mapped)
            } else {
                Err(ApiError::bad_request(err.body_text()))
            }
        }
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

fn parse_statement_id(raw: &str) -> Result<StatementId, ApiError> {
    Uuid::parse_str(raw).map_err(|_| ApiError::bad_request("statement id must be a UUID"))
}

pub(crate) fn map_json_rejection(err: &JsonRejection) -> ApiError {
    if let Some(mapped) = error::map_date_rejection(&err.body_text()) {
        mapped
    } else {
        ApiError::bad_request(err.body_text())
    }
}

pub fn bind_addr() -> std::net::SocketAddr {
    std::net::SocketAddr::from(([127, 0, 0, 1], BIND_PORT))
}

impl AppState {
    /// Drop every in-memory session and zeroize sensitive buffers on process shutdown.
    pub async fn shutdown_and_zeroize(&self) {
        self.runtime.store.clear().await;
        self.documents.clear().await;
        self.workbench.clear().await;
    }
}

/// Force the access-layer crate to link every library crate in the workspace DAG.
pub fn workspace_crates_linked() -> bool {
    bill_redaction::crate_ready()
        && bill_parser::crate_ready()
        && bill_playbook::crate_ready()
        && bill_export::crate_ready()
        && bill_runtime::RuntimeVisionClient::new().is_ok()
        && bill_domain::CurrencyCode::CNY.minor_unit_scale() == 2
}
