use thiserror::Error;

/// Parser failures. Callers map `code()` onto the HTTP error envelope.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseError {
    #[error("PDF_ENCRYPTED_UNSUPPORTED")]
    PdfEncryptedUnsupported,
    #[error("MALFORMED_PDF")]
    MalformedPdf,
    #[error("MALFORMED_CSV")]
    MalformedCsv,
    #[error("CSV_HEADER_NOT_FOUND")]
    CsvHeaderNotFound,
    #[error("EMPTY_AMOUNT")]
    EmptyAmount,
    #[error("INVALID_AMOUNT")]
    InvalidAmount,
    #[error("FRACTIONAL_PRECISION_EXCEEDED")]
    FractionalPrecisionExceeded,
    #[error("INTEGER_OVERFLOW")]
    IntegerOverflow,
    #[error("INVALID_DATE")]
    InvalidDate,
    #[error("VISION_SCHEMA_INVALID")]
    VisionSchemaInvalid,
    #[error("VISION_CLIENT")]
    VisionClient(String),
    #[error("NO_TRANSACTION_ROWS")]
    NoTransactionRows,
    #[error("UNSUPPORTED_ENCODING")]
    UnsupportedEncoding,
    #[error("INVALID_SOURCE_ANCHOR")]
    InvalidSourceAnchor,
}

impl ParseError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::PdfEncryptedUnsupported => "PDF_ENCRYPTED_UNSUPPORTED",
            Self::MalformedPdf => "MALFORMED_PDF",
            Self::MalformedCsv => "MALFORMED_CSV",
            Self::CsvHeaderNotFound => "CSV_HEADER_NOT_FOUND",
            Self::EmptyAmount => "EMPTY_AMOUNT",
            Self::InvalidAmount => "INVALID_AMOUNT",
            Self::FractionalPrecisionExceeded => "FRACTIONAL_PRECISION_EXCEEDED",
            Self::IntegerOverflow => "INTEGER_OVERFLOW",
            Self::InvalidDate => "INVALID_DATE",
            Self::VisionSchemaInvalid => "VISION_SCHEMA_INVALID",
            Self::VisionClient(_) => "VISION_CLIENT",
            Self::NoTransactionRows => "NO_TRANSACTION_ROWS",
            Self::UnsupportedEncoding => "UNSUPPORTED_ENCODING",
            Self::InvalidSourceAnchor => "INVALID_SOURCE_ANCHOR",
        }
    }
}

/// Money-string parse failures. Never uses floating point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoneyParseError {
    #[error("EMPTY_AMOUNT")]
    EmptyAmount,
    #[error("INVALID_AMOUNT")]
    InvalidAmount,
    #[error("FRACTIONAL_PRECISION_EXCEEDED")]
    FractionalPrecisionExceeded,
    #[error("INTEGER_OVERFLOW")]
    IntegerOverflow,
}

impl From<MoneyParseError> for ParseError {
    fn from(value: MoneyParseError) -> Self {
        match value {
            MoneyParseError::EmptyAmount => Self::EmptyAmount,
            MoneyParseError::InvalidAmount => Self::InvalidAmount,
            MoneyParseError::FractionalPrecisionExceeded => Self::FractionalPrecisionExceeded,
            MoneyParseError::IntegerOverflow => Self::IntegerOverflow,
        }
    }
}
