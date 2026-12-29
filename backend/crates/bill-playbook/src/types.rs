use std::collections::BTreeMap;

use bill_domain::{
    BasisPoints, ClusterId, CurrencyCode, DateRange, LocalDate, MoneyMinor, MoneyTotal,
    StatementId, TransactionId, TransferPairId,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::trust::DataTrustSummary;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(tag = "kind", rename_all = "snake_case", rename = "PlaybookKindDto")]
pub enum PlaybookKind {
    RecurringSubscriptions,
    SpendingAndSavingsHealth,
    AnomalyAndTransferAudit,
    CustomLocalScript { script_hash: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "AnalysisScopeDto")]
pub struct AnalysisScope {
    #[ts(type = "Array<string>")]
    pub statement_ids: Vec<StatementId>,
    pub date_range: Option<DateRange>,
    pub exclude_confirmed_internal_transfers: bool,
}

impl Default for AnalysisScope {
    fn default() -> Self {
        Self {
            statement_ids: Vec::new(),
            date_range: None,
            exclude_confirmed_internal_transfers: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "RowRefDto")]
pub struct RowRef {
    #[ts(type = "string")]
    pub statement_id: StatementId,
    #[ts(type = "string")]
    pub transaction_id: TransactionId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum TransferPairStatus {
    Suggested,
    Confirmed,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "InternalTransferPairDto")]
pub struct InternalTransferPair {
    #[ts(type = "string")]
    pub id: TransferPairId,
    #[ts(type = "string")]
    pub outflow_statement_id: StatementId,
    #[ts(type = "string")]
    pub outflow_row_id: TransactionId,
    #[ts(type = "string")]
    pub inflow_statement_id: StatementId,
    #[ts(type = "string")]
    pub inflow_row_id: TransactionId,
    pub amount: MoneyMinor,
    pub date_gap_days: u8,
    pub status: TransferPairStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum RecurringCadence {
    Weekly,
    Biweekly,
    Monthly,
    Quarterly,
    Yearly,
}

impl RecurringCadence {
    pub const fn multiplier(self) -> i128 {
        match self {
            Self::Weekly => 52,
            Self::Biweekly => 26,
            Self::Monthly => 12,
            Self::Quarterly => 4,
            Self::Yearly => 1,
        }
    }

    pub const fn min_span_days(self) -> i32 {
        match self {
            Self::Weekly => 6,
            Self::Biweekly => 13,
            Self::Monthly => 27,
            Self::Quarterly => 85,
            Self::Yearly => 355,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Weekly => "weekly",
            Self::Biweekly => "biweekly",
            Self::Monthly => "monthly",
            Self::Quarterly => "quarterly",
            Self::Yearly => "yearly",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "RecurringSubscriptionItemDto")]
pub struct RecurringSubscriptionItem {
    pub normalized_merchant: String,
    pub inferred_cadence: RecurringCadence,
    pub typical_amount: MoneyMinor,
    pub annualized_cost: MoneyTotal,
    pub occurrence_row_ids: Vec<RowRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "CategoryMetricDto")]
pub struct CategoryMetric {
    pub category: String,
    pub total_outflow: MoneyTotal,
    pub share_bps: BasisPoints,
    pub row_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "Playbook1CurrencyResultDto")]
pub struct Playbook1CurrencyResult {
    pub subscriptions: Vec<RecurringSubscriptionItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "Playbook2CurrencyResultDto")]
pub struct Playbook2CurrencyResult {
    pub total_inflow: MoneyTotal,
    pub total_outflow: MoneyTotal,
    pub net_savings: MoneyTotal,
    pub savings_rate_bps: Option<BasisPoints>,
    pub fixed_outflow: MoneyTotal,
    pub discretionary_outflow: MoneyTotal,
    pub fixed_share_bps: BasisPoints,
    pub discretionary_share_bps: BasisPoints,
    pub category_breakdown: Vec<CategoryMetric>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum AnomalyKind {
    LargeOutlier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "AnomalyFindingDto")]
pub struct AnomalyFinding {
    pub row: RowRef,
    pub kind: AnomalyKind,
    pub amount: MoneyMinor,
    pub category: String,
    pub median_minor: String,
    pub mad_minor: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum RefundKind {
    FullRefund,
    PartialRefund,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "RefundPairDto")]
pub struct RefundPair {
    pub outflow: RowRef,
    pub inflow: RowRef,
    pub outflow_amount: MoneyMinor,
    pub inflow_amount: MoneyMinor,
    pub kind: RefundKind,
    pub date_gap_days: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "PendingDuplicateClusterDto")]
pub struct PendingDuplicateCluster {
    #[ts(type = "string")]
    pub cluster_id: ClusterId,
    #[ts(type = "string")]
    pub statement_id: StatementId,
    pub row_ids: Vec<RowRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "Playbook3CurrencyResultDto")]
pub struct Playbook3CurrencyResult {
    pub anomalies: Vec<AnomalyFinding>,
    pub pending_suspected_duplicates: Vec<PendingDuplicateCluster>,
    pub refund_pairs: Vec<RefundPair>,
    pub transfer_candidates: Vec<InternalTransferPair>,
    pub excluded_rows: Vec<RowRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "Playbook1ResultDto")]
pub struct Playbook1Result {
    pub trust: DataTrustSummary,
    #[ts(type = "Record<CurrencyCode, Playbook1CurrencyResultDto>")]
    pub results_by_currency: BTreeMap<CurrencyCode, Playbook1CurrencyResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "Playbook2ResultDto")]
pub struct Playbook2Result {
    pub trust: DataTrustSummary,
    #[ts(type = "Record<CurrencyCode, Playbook2CurrencyResultDto>")]
    pub results_by_currency: BTreeMap<CurrencyCode, Playbook2CurrencyResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "Playbook3ResultDto")]
pub struct Playbook3Result {
    pub trust: DataTrustSummary,
    #[ts(type = "Record<CurrencyCode, Playbook3CurrencyResultDto>")]
    pub results_by_currency: BTreeMap<CurrencyCode, Playbook3CurrencyResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MergedViewRowDto")]
pub struct MergedViewRow {
    pub row: RowRef,
    pub booking_date: LocalDate,
    pub currency: CurrencyCode,
    pub amount: MoneyMinor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "CurrencyRollupDto")]
pub struct CurrencyRollup {
    pub inflow_total: MoneyTotal,
    pub outflow_total: MoneyTotal,
    pub active_row_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MergedLedgerViewDto")]
pub struct MergedLedgerView {
    pub rows: Vec<MergedViewRow>,
    #[ts(type = "Record<CurrencyCode, CurrencyRollupDto>")]
    pub rollups_by_currency: BTreeMap<CurrencyCode, CurrencyRollup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "CustomPlaybookResultDto")]
pub struct CustomPlaybookResult {
    pub trust: DataTrustSummary,
    pub script_hash: String,
    pub notes: Vec<String>,
}
