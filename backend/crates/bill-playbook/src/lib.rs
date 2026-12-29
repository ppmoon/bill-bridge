//! BC-4 deterministic financial playbooks.
//! Read-only over `StatementLedger` snapshots; zero I/O; no float arithmetic.

#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_possible_truncation
)]
#![forbid(unsafe_code)]

mod error;
mod integer;
mod merchant;
mod playbook1;
mod playbook2;
mod playbook3;
mod port;
mod snapshot;
mod transfer;
mod trust;
mod types;

pub use error::PlaybookError;
pub use playbook1::run_playbook1;
pub use playbook2::run_playbook2;
pub use playbook3::run_playbook3;
pub use port::LocalPlaybookScriptPort;
pub use snapshot::merge_statements;
pub use transfer::detect_internal_transfers;
pub use trust::{summarize_trust, DataTrustBanner, DataTrustSummary};
pub use types::{
    AnalysisScope, AnomalyFinding, AnomalyKind, CategoryMetric, CurrencyRollup,
    CustomPlaybookResult, InternalTransferPair, MergedLedgerView, MergedViewRow,
    PendingDuplicateCluster, Playbook1CurrencyResult, Playbook1Result, Playbook2CurrencyResult,
    Playbook2Result, Playbook3CurrencyResult, Playbook3Result, PlaybookKind, RecurringCadence,
    RecurringSubscriptionItem, RefundKind, RefundPair, RowRef, TransferPairStatus,
};

/// Workspace wiring probe used by `bill-server` health aggregation.
pub fn crate_ready() -> bool {
    true
}

/// Run all three built-in playbooks over the same read-only snapshots.
pub fn run_builtin_playbooks(
    ledgers: &[&bill_domain::StatementLedger],
    scope: &AnalysisScope,
    confirmed_transfers: &[InternalTransferPair],
) -> Result<(Playbook1Result, Playbook2Result, Playbook3Result), PlaybookError> {
    Ok((
        run_playbook1(ledgers, scope)?,
        run_playbook2(ledgers, scope, confirmed_transfers)?,
        run_playbook3(ledgers, scope)?,
    ))
}
