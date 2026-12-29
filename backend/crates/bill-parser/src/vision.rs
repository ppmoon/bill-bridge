use bill_domain::{CurrencyCode, SourceAnchor};
use serde::Deserialize;

use crate::draft::{ExtractedRawRow, ExtractedStatementDraft};
use crate::error::ParseError;

/// Request handed to a vision provider after local redaction. Contains no raw document bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisionExtractRequest {
    pub sanitized_hash: String,
    pub prompt: String,
    pub sanitized_png_frames: Vec<Vec<u8>>,
}

/// Opaque JSON payload returned by a vision provider. ACL validation happens in this crate later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisionExtractResponse {
    pub json_body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisionClientError {
    ConsentRequired,
    Timeout,
    RateLimited,
    SchemaInvalid,
    Transport,
}

/// Dependency-inverted vision client. `bill-parser` never opens a socket; `bill-runtime` injects
/// an `EgressGuard`-protected implementation.
pub trait VisionClientPort: Send + Sync {
    fn complete_json(
        &self,
        request: &VisionExtractRequest,
    ) -> Result<VisionExtractResponse, VisionClientError>;
}

/// Structured extraction prompt. The model must return raw strings only; math fields are ignored.
pub fn build_vision_extract_prompt() -> String {
    [
        "Extract bank/wallet statement rows as JSON.",
        "Return ONLY this object shape:",
        "{",
        "  \"institution\": string,",
        "  \"currency\": \"CNY\"|\"USD\"|\"HKD\"|\"EUR\"|\"GBP\"|\"JPY\"|\"SGD\"|\"AUD\"|\"CAD\",",
        "  \"opening_balance_raw\": string|null,",
        "  \"closing_balance_raw\": string|null,",
        "  \"has_printed_balance_column\": boolean,",
        "  \"rows\": [{",
        "    \"date\": string,",
        "    \"description\": string,",
        "    \"amount_str\": string,",
        "    \"direction\": \"inflow\"|\"outflow\",",
        "    \"printed_balance_str\": string|null,",
        "    \"bbox\": [x0,y0,x1,y1]",
        "  }]",
        "}",
        "Do not compute totals, running sums, or balance-check flags.",
        "Copy printed amounts and dates exactly as they appear.",
    ]
    .join("\n")
}

/// Allowlisted vision JSON. Unknown fields such as `total_inflow` are ignored by serde.
#[derive(Debug, Deserialize)]
struct VisionAclDocument {
    institution: Option<String>,
    currency: Option<String>,
    opening_balance_raw: Option<String>,
    closing_balance_raw: Option<String>,
    has_printed_balance_column: Option<bool>,
    rows: Vec<VisionAclRow>,
}

#[derive(Debug, Deserialize)]
struct VisionAclRow {
    date: Option<String>,
    description: Option<String>,
    counterparty: Option<String>,
    amount_str: Option<String>,
    amount: Option<String>,
    direction: Option<String>,
    printed_balance_str: Option<String>,
    bbox: Option<Vec<i64>>,
    bbox_norm: Option<Vec<i64>>,
    page_index: Option<u32>,
}

/// Parse a vision JSON payload through the ACL allowlist and convert money locally.
pub fn parse_vision_json(json_body: &str) -> Result<ExtractedStatementDraft, ParseError> {
    let doc: VisionAclDocument =
        serde_json::from_str(json_body).map_err(|_| ParseError::VisionSchemaInvalid)?;
    let currency = parse_currency(doc.currency.as_deref().unwrap_or("CNY"))?;
    let mut draft = ExtractedStatementDraft::empty(currency);
    draft.detected_institution = doc.institution;
    draft.opening_balance_raw = empty_to_none(doc.opening_balance_raw);
    draft.closing_balance_raw = empty_to_none(doc.closing_balance_raw);
    draft.has_printed_balance_column = doc.has_printed_balance_column.unwrap_or_else(|| {
        draft.opening_balance_raw.is_some()
            || draft.closing_balance_raw.is_some()
            || doc.rows.iter().any(|r| {
                r.printed_balance_str
                    .as_ref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
            })
    });

    for (idx, row) in doc.rows.into_iter().enumerate() {
        let amount_raw = row.amount_str.or(row.amount).unwrap_or_default();
        let mut warnings = Vec::new();
        if crate::dates::parse_statement_date(row.date.as_deref().unwrap_or("")).is_err() {
            warnings.push("invalid date isolated for source对照".into());
        }
        if crate::money::parse_money_minor(&amount_raw, currency).is_err() {
            warnings.push(format!("unparsed amount: {amount_raw}"));
        }
        let bbox_src = row.bbox_norm.or(row.bbox);
        let source_anchor = match bbox_src {
            Some(vals) if vals.len() == 4 => SourceAnchor::PdfImageBox {
                page_index: row.page_index.unwrap_or(0),
                bbox_norm: clamp_bbox(&vals),
            },
            Some(_) => {
                warnings.push("bbox out of schema; degraded to page anchor".into());
                SourceAnchor::PdfImageBox {
                    page_index: row.page_index.unwrap_or(0),
                    bbox_norm: [0, 0, 10_000, 10_000],
                }
            }
            None => SourceAnchor::PdfImageBox {
                page_index: row.page_index.unwrap_or(0),
                bbox_norm: [0, 0, 10_000, 10_000],
            },
        };
        draft.rows.push(ExtractedRawRow {
            temp_index: u32::try_from(idx).unwrap_or(u32::MAX),
            raw_date: row.date.unwrap_or_default(),
            raw_counterparty: row.counterparty.unwrap_or_default(),
            raw_description: row.description.unwrap_or_default(),
            raw_amount: amount_raw,
            raw_direction_hint: row.direction,
            raw_printed_balance: empty_to_none(row.printed_balance_str),
            raw_external_ref_id: None,
            source_anchor,
            parse_warnings: warnings,
            exclude_from_totals: false,
            notes: String::new(),
        });
    }
    Ok(draft)
}

/// Call the injected port, then run the ACL parser. Never opens a socket itself.
pub fn extract_with_vision(
    port: &dyn VisionClientPort,
    mut request: VisionExtractRequest,
) -> Result<ExtractedStatementDraft, ParseError> {
    if request.prompt.trim().is_empty() {
        request.prompt = build_vision_extract_prompt();
    }
    let response = port.complete_json(&request).map_err(|err| match err {
        VisionClientError::SchemaInvalid => ParseError::VisionSchemaInvalid,
        other => ParseError::VisionClient(format!("{other:?}")),
    })?;
    parse_vision_json(&response.json_body)
}

fn parse_currency(raw: &str) -> Result<CurrencyCode, ParseError> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "CNY" => Ok(CurrencyCode::CNY),
        "USD" => Ok(CurrencyCode::USD),
        "HKD" => Ok(CurrencyCode::HKD),
        "EUR" => Ok(CurrencyCode::EUR),
        "GBP" => Ok(CurrencyCode::GBP),
        "JPY" => Ok(CurrencyCode::JPY),
        "SGD" => Ok(CurrencyCode::SGD),
        "AUD" => Ok(CurrencyCode::AUD),
        "CAD" => Ok(CurrencyCode::CAD),
        _ => Err(ParseError::VisionSchemaInvalid),
    }
}

fn empty_to_none(value: Option<String>) -> Option<String> {
    value.and_then(|s| {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        }
    })
}

fn clamp_bbox(vals: &[i64]) -> [u16; 4] {
    let mut out = [0u16; 4];
    for (i, v) in vals.iter().take(4).enumerate() {
        out[i] = u16::try_from((*v).clamp(0, 10_000)).unwrap_or(0);
    }
    if out[0] > out[2] {
        out.swap(0, 2);
    }
    if out[1] > out[3] {
        out.swap(1, 3);
    }
    out
}
