use thiserror::Error;
use uuid::Uuid;

/// Runtime failures mapped by `bill-server` onto the standard HTTP error envelope.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RuntimeError {
    #[error("BAD_REQUEST")]
    BadRequest(&'static str),
    #[error("NOT_FOUND")]
    NotFound,
    #[error("PAYLOAD_TOO_LARGE")]
    PayloadTooLarge,
    #[error("INVALID_DATE")]
    InvalidDate,
    #[error("PDF_ENCRYPTED_UNSUPPORTED")]
    PdfEncryptedUnsupported,
    #[error("REVISION_CONFLICT")]
    RevisionConflict,
    #[error("EGRESS_CONSENT_REQUIRED")]
    EgressConsentRequired,
    #[error("CONSENT_HASH_MISMATCH")]
    ConsentHashMismatch,
    #[error("EGRESS_TARGET_FORBIDDEN")]
    EgressTargetForbidden,
    #[error("VISION_RATE_LIMITED")]
    VisionRateLimited,
    #[error("VISION_SCHEMA_INVALID")]
    VisionSchemaInvalid,
    #[error("VISION_PROVIDER_TIMEOUT")]
    VisionProviderTimeout,
    #[error("VISION_TRANSPORT")]
    VisionTransport,
    #[error("SESSION_LOCK")]
    SessionMissing(Uuid),
}

impl RuntimeError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "BAD_REQUEST",
            Self::NotFound | Self::SessionMissing(_) => "NOT_FOUND",
            Self::PayloadTooLarge => "PAYLOAD_TOO_LARGE",
            Self::InvalidDate => "INVALID_DATE",
            Self::PdfEncryptedUnsupported => "PDF_ENCRYPTED_UNSUPPORTED",
            Self::RevisionConflict => "REVISION_CONFLICT",
            Self::EgressConsentRequired => "EGRESS_CONSENT_REQUIRED",
            Self::ConsentHashMismatch => "CONSENT_HASH_MISMATCH",
            Self::EgressTargetForbidden => "EGRESS_TARGET_FORBIDDEN",
            Self::VisionRateLimited => "VISION_RATE_LIMITED",
            Self::VisionSchemaInvalid => "VISION_SCHEMA_INVALID",
            Self::VisionProviderTimeout => "VISION_PROVIDER_TIMEOUT",
            Self::VisionTransport => "VISION_TRANSPORT",
        }
    }

    pub const fn http_status(&self) -> u16 {
        match self {
            Self::BadRequest(_) => 400,
            Self::NotFound | Self::SessionMissing(_) => 404,
            Self::PayloadTooLarge => 413,
            Self::InvalidDate
            | Self::PdfEncryptedUnsupported
            | Self::EgressConsentRequired
            | Self::ConsentHashMismatch
            | Self::EgressTargetForbidden => 422,
            Self::RevisionConflict => 409,
            Self::VisionRateLimited => 429,
            Self::VisionSchemaInvalid | Self::VisionTransport => 502,
            Self::VisionProviderTimeout => 504,
        }
    }
}
