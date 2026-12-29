use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use bill_domain::{DomainError, LocalDateError, MismatchedStatementSummary};
use bill_export::ExportError;
use bill_parser::ParseError;
use bill_playbook::PlaybookError;
use bill_redaction::RedactionError;
use bill_runtime::RuntimeError;
use serde::Serialize;
use serde_json::{json, Value};
use ts_rs::TS;

/// Standard `{ "error": { code, message, details? } }` envelope.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "ApiErrorEnvelope")]
pub struct ApiErrorEnvelope {
    pub error: ApiErrorBody,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(rename = "ApiErrorBody")]
pub struct ApiErrorBody {
    pub code: String,
    pub message: String,
    #[ts(optional, type = "unknown")]
    pub details: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub details: Option<Value>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            details: None,
        }
    }

    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "BAD_REQUEST", message)
    }

    pub fn invalid_token() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "INVALID_LOCAL_TOKEN",
            "missing or invalid X-BillBridge-Token",
        )
    }

    pub fn forbidden_origin() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "FORBIDDEN_ORIGIN",
            "Host or Origin is not allowed",
        )
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "NOT_FOUND", message)
    }

    pub fn revision_conflict(details: Value) -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "REVISION_CONFLICT",
            "optimistic revision conflict",
        )
        .with_details(details)
    }

    pub fn payload_too_large() -> Self {
        Self::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "PAYLOAD_TOO_LARGE",
            "request body or session memory budget exceeded",
        )
    }

    pub fn invalid_date() -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "INVALID_DATE",
            "LocalDate failed Gregorian / leap-year validation",
        )
    }

    pub fn pdf_encrypted() -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "PDF_ENCRYPTED_UNSUPPORTED",
            "password-protected PDF is not supported",
        )
    }

    pub fn envelope(&self) -> ApiErrorEnvelope {
        ApiErrorEnvelope {
            error: ApiErrorBody {
                code: self.code.to_string(),
                message: self.message.clone(),
                details: self.details.clone(),
            },
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.envelope())).into_response()
    }
}

impl From<RuntimeError> for ApiError {
    fn from(err: RuntimeError) -> Self {
        let status =
            StatusCode::from_u16(err.http_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let message = match &err {
            RuntimeError::BadRequest(msg) => (*msg).to_string(),
            RuntimeError::NotFound | RuntimeError::SessionMissing(_) => {
                "session or resource not found".into()
            }
            other => other.code().to_string(),
        };
        Self::new(status, err.code(), message)
    }
}

impl From<DomainError> for ApiError {
    fn from(err: DomainError) -> Self {
        match err {
            DomainError::InvalidDate(_) => Self::invalid_date(),
            DomainError::RevisionConflict { expected, actual } => Self::revision_conflict(json!({
                "expected_revision": expected,
                "actual_revision": actual,
            })),
            DomainError::ExportBlockedByMismatch => Self::export_blocked(Vec::new()),
            DomainError::StaleForceExportAck => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "STALE_FORCE_EXPORT_ACK",
                "force-export acknowledgment is stale",
            ),
            DomainError::CurrencyMismatch => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "CURRENCY_MISMATCH",
                "currency mismatch",
            ),
            DomainError::IntegerOverflow => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "INTEGER_OVERFLOW",
                "integer overflow",
            ),
            other => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "UNPROCESSABLE_ENTITY",
                other.to_string(),
            ),
        }
    }
}

impl ApiError {
    pub fn export_blocked(mismatched: Vec<MismatchedStatementSummary>) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "EXPORT_BLOCKED_BY_MISMATCH",
            "export blocked by mismatched statement",
        )
        .with_details(json!({ "mismatched": mismatched }))
    }

    pub fn stale_force_export_ack() -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "STALE_FORCE_EXPORT_ACK",
            "force-export acknowledgment is stale",
        )
    }
}

impl From<ExportError> for ApiError {
    fn from(err: ExportError) -> Self {
        match err {
            ExportError::BlockedByMismatch { mismatched } => Self::export_blocked(mismatched),
            ExportError::StaleForceExportAck => Self::stale_force_export_ack(),
            ExportError::EmptySelection => Self::bad_request("no statements selected for export"),
            ExportError::CurrencyMismatch => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "CURRENCY_MISMATCH",
                "currency mismatch",
            ),
            ExportError::IntegerOverflow => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "INTEGER_OVERFLOW",
                "integer overflow",
            ),
            ExportError::InvalidDate => Self::invalid_date(),
        }
    }
}

impl From<PlaybookError> for ApiError {
    fn from(err: PlaybookError) -> Self {
        match err {
            PlaybookError::IntegerOverflow => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "INTEGER_OVERFLOW",
                "integer overflow",
            ),
            PlaybookError::CurrencyMismatch => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "CURRENCY_MISMATCH",
                "currency mismatch",
            ),
        }
    }
}

impl From<LocalDateError> for ApiError {
    fn from(_: LocalDateError) -> Self {
        Self::invalid_date()
    }
}

impl From<RedactionError> for ApiError {
    fn from(err: RedactionError) -> Self {
        let status =
            StatusCode::from_u16(err.http_status()).unwrap_or(StatusCode::UNPROCESSABLE_ENTITY);
        let details = match &err {
            RedactionError::RedactionVerificationFailed {
                page_index,
                x,
                y,
                w,
                h,
            } => Some(json!({
                "page_index": page_index,
                "x": x,
                "y": y,
                "w": w,
                "h": h,
            })),
            _ => None,
        };
        let mut api = Self::new(status, err.code(), err.to_string());
        api.details = details;
        api
    }
}

impl From<ParseError> for ApiError {
    fn from(err: ParseError) -> Self {
        match err {
            ParseError::PdfEncryptedUnsupported => Self::pdf_encrypted(),
            ParseError::VisionSchemaInvalid => Self::new(
                StatusCode::BAD_GATEWAY,
                "VISION_SCHEMA_INVALID",
                "vision provider returned a non-conforming JSON payload",
            ),
            ParseError::IntegerOverflow => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "INTEGER_OVERFLOW",
                "integer overflow",
            ),
            ParseError::InvalidDate => Self::invalid_date(),
            other => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                other.code(),
                other.to_string(),
            ),
        }
    }
}

/// Map an Axum / serde rejection that failed `LocalDate` validation onto `422 INVALID_DATE`.
pub fn map_date_rejection(message: &str) -> Option<ApiError> {
    if message.contains("InvalidCalendarDate")
        || message.contains("InvalidFormat")
        || message.contains("LocalDate")
        || message.contains("INVALID_DATE")
    {
        Some(ApiError::invalid_date())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_covers_standard_codes() {
        let cases = [
            ApiError::bad_request("bad"),
            ApiError::invalid_token(),
            ApiError::forbidden_origin(),
            ApiError::not_found("missing"),
            ApiError::revision_conflict(json!({"revision": 6})),
            ApiError::payload_too_large(),
            ApiError::invalid_date(),
            ApiError::pdf_encrypted(),
            ApiError::from(RuntimeError::VisionRateLimited),
            ApiError::from(RuntimeError::VisionSchemaInvalid),
            ApiError::from(RuntimeError::VisionProviderTimeout),
        ];
        let expected = [
            (400, "BAD_REQUEST"),
            (401, "INVALID_LOCAL_TOKEN"),
            (403, "FORBIDDEN_ORIGIN"),
            (404, "NOT_FOUND"),
            (409, "REVISION_CONFLICT"),
            (413, "PAYLOAD_TOO_LARGE"),
            (422, "INVALID_DATE"),
            (422, "PDF_ENCRYPTED_UNSUPPORTED"),
            (429, "VISION_RATE_LIMITED"),
            (502, "VISION_SCHEMA_INVALID"),
            (504, "VISION_PROVIDER_TIMEOUT"),
        ];
        for (err, (status, code)) in cases.into_iter().zip(expected) {
            assert_eq!(err.status.as_u16(), status);
            assert_eq!(err.code, code);
            let body = serde_json::to_value(err.envelope()).expect("json");
            assert_eq!(body["error"]["code"], code);
        }
    }
}
