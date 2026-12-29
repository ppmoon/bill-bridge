use thiserror::Error;

/// Typed BC-1 failures. HTTP mapping stays in `bill-server`; this crate only names the codes.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RedactionError {
    #[error("PDF_ENCRYPTED_UNSUPPORTED")]
    PdfEncryptedUnsupported,
    #[error("UNSUPPORTED_FORMAT")]
    UnsupportedFormat,
    #[error("UNSUPPORTED_ENCODING")]
    UnsupportedEncoding,
    #[error("CORRUPT_DOCUMENT")]
    CorruptDocument,
    #[error("INVALID_PNG")]
    InvalidPng,
    #[error("REDACTION_VERIFICATION_FAILED")]
    RedactionVerificationFailed {
        page_index: u32,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    },
    #[error("RAW_BYTES_REQUIRED")]
    RawBytesRequired,
    #[error("RAW_BYTES_ALREADY_RELEASED")]
    RawBytesAlreadyReleased,
    #[error("ILLEGAL_TRANSITION")]
    IllegalTransition(&'static str),
    #[error("INVALID_REDACTION_INPUT")]
    InvalidRedactionInput(&'static str),
}

impl RedactionError {
    /// Stable machine-readable code for API mapping.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::PdfEncryptedUnsupported => "PDF_ENCRYPTED_UNSUPPORTED",
            Self::UnsupportedFormat => "UNSUPPORTED_FORMAT",
            Self::UnsupportedEncoding => "UNSUPPORTED_ENCODING",
            Self::CorruptDocument => "CORRUPT_DOCUMENT",
            Self::InvalidPng => "INVALID_PNG",
            Self::RedactionVerificationFailed { .. } => "REDACTION_VERIFICATION_FAILED",
            Self::RawBytesRequired => "RAW_BYTES_REQUIRED",
            Self::RawBytesAlreadyReleased => "RAW_BYTES_ALREADY_RELEASED",
            Self::IllegalTransition(_) => "ILLEGAL_TRANSITION",
            Self::InvalidRedactionInput(_) => "INVALID_REDACTION_INPUT",
        }
    }

    /// Suggested HTTP status. Encrypted PDFs are `422` per the architecture baseline.
    pub const fn http_status(&self) -> u16 {
        match self {
            Self::PdfEncryptedUnsupported
            | Self::UnsupportedFormat
            | Self::UnsupportedEncoding
            | Self::CorruptDocument
            | Self::InvalidPng
            | Self::RedactionVerificationFailed { .. }
            | Self::InvalidRedactionInput(_) => 422,
            Self::RawBytesRequired | Self::RawBytesAlreadyReleased | Self::IllegalTransition(_) => {
                409
            }
        }
    }
}
