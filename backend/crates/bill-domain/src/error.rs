use thiserror::Error;
use uuid::Uuid;

use crate::date::LocalDateError;
use crate::ids::TransactionId;
use crate::money::MoneyError;

/// Domain failures. Callers map these onto HTTP 409/422 without leaking internals.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error("INVALID_DATE")]
    InvalidDate(#[from] LocalDateError),
    #[error("INVALID_AMOUNT")]
    InvalidAmount(#[from] MoneyError),
    #[error("CURRENCY_MISMATCH")]
    CurrencyMismatch,
    #[error("INTEGER_OVERFLOW")]
    IntegerOverflow,
    #[error("REVISION_CONFLICT")]
    RevisionConflict { expected: u64, actual: u64 },
    #[error("ROW_NOT_FOUND")]
    RowNotFound(TransactionId),
    #[error("DUPLICATE_ROW_ID")]
    DuplicateRowId(TransactionId),
    #[error("CLUSTER_NOT_FOUND")]
    ClusterNotFound(Uuid),
    #[error("INVALID_COMMAND")]
    InvalidCommand(&'static str),
    #[error("ILLEGAL_TRANSITION")]
    IllegalTransition(&'static str),
    #[error("STALE_FORCE_EXPORT_ACK")]
    StaleForceExportAck,
    #[error("EXPORT_BLOCKED_BY_MISMATCH")]
    ExportBlockedByMismatch,
    #[error("INVALID_SOURCE_ANCHOR")]
    InvalidSourceAnchor,
    #[error("NEGATIVE_AMOUNT")]
    NegativeAmount,
}
