//! BillBridge Shared Kernel and deterministic domain core.
//!
//! This crate is pure memory: no filesystem, no network, no async runtime.

#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_possible_truncation
)]
#![forbid(unsafe_code)]

mod command;
mod currency;
mod date;
mod duplicates;
mod error;
mod ids;
mod ledger;
mod money;
mod recon;
mod serde_int_str;
mod source_anchor;
mod state;

pub use command::{
    LedgerCommand, LedgerInversePatch, LedgerMutationEntry, LedgerSession, UNDO_STACK_LIMIT,
};
pub use currency::{CurrencyCode, CURRENCY_SCALE_MAP};
pub use date::{LocalDate, LocalDateError};
pub use duplicates::{
    detect_duplicates, detect_duplicates_on_ledger, DuplicateCluster, DuplicateTier,
};
pub use error::DomainError;
pub use ids::{
    deterministic_uuid, ArtifactId, ClusterId, DocumentId, ExtractionJobId, SessionId, Sha256Hex,
    StatementId, TransactionId, TransferPairId,
};
pub use ledger::{
    empty_report, AnchorSource, BalanceAnchors, CategoryTag, DateRange, DiagnosisReport,
    DivergencePoint, DuplicateFlag, ReconciliationReport, RootCauseHint, RowAuditStatus, RowOrigin,
    SignFlipDiagnosis, StatementLedger, StatementMetadata, TransactionRow,
};
pub use money::{BasisPoints, CashflowDirection, MoneyError, MoneyMinor, MoneyTotal};
pub use recon::{active_rows_in_time_order, diagnose_root_causes, evaluate_reconciliation};
pub use source_anchor::SourceAnchor;
pub use state::{
    DuplicateEvent, DuplicateResolution, ExportGate, ExportGateInput, ExtractionEvent,
    ExtractionGuards, ExtractionStatus, ForceExportAcknowledgment, MismatchedStatementSummary,
    RedactionEvent, RedactionStatus, VerificationCapability, VerificationEvent, VerificationStatus,
};
