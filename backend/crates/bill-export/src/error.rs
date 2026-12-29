use bill_domain::{DomainError, MismatchedStatementSummary};

/// Failures from the unbypassable export gate or deterministic renderers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExportError {
    #[error("EXPORT_BLOCKED_BY_MISMATCH")]
    BlockedByMismatch {
        mismatched: Vec<MismatchedStatementSummary>,
    },
    #[error("STALE_FORCE_EXPORT_ACK")]
    StaleForceExportAck,
    #[error("no statements selected for export")]
    EmptySelection,
    #[error("CURRENCY_MISMATCH")]
    CurrencyMismatch,
    #[error("INTEGER_OVERFLOW")]
    IntegerOverflow,
    #[error("invalid export date")]
    InvalidDate,
}

impl From<DomainError> for ExportError {
    fn from(err: DomainError) -> Self {
        match err {
            DomainError::StaleForceExportAck => Self::StaleForceExportAck,
            DomainError::ExportBlockedByMismatch => Self::BlockedByMismatch {
                mismatched: Vec::new(),
            },
            DomainError::CurrencyMismatch => Self::CurrencyMismatch,
            DomainError::IntegerOverflow => Self::IntegerOverflow,
            DomainError::InvalidDate(_) => Self::InvalidDate,
            _ => Self::InvalidDate,
        }
    }
}
