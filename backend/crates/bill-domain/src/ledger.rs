use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::currency::CurrencyCode;
use crate::date::LocalDate;
use crate::ids::{ClusterId, DocumentId, SessionId, StatementId, TransactionId};
use crate::money::{CashflowDirection, MoneyMinor, MoneyTotal};
use crate::source_anchor::SourceAnchor;
use crate::state::{DuplicateResolution, VerificationStatus};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum RowOrigin {
    Extracted,
    ManualInserted,
    MergedFrom {
        #[ts(type = "Array<string>")]
        source_row_ids: Vec<TransactionId>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum RowAuditStatus {
    Active,
    Excluded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(tag = "kind", rename_all = "snake_case", rename = "DuplicateFlagDto")]
pub enum DuplicateFlag {
    None,
    ExactRefDuplicate {
        external_ref_id: String,
        #[ts(type = "string")]
        cluster_id: ClusterId,
        resolution: DuplicateResolution,
    },
    SuspectedDuplicate {
        #[ts(type = "string")]
        cluster_id: ClusterId,
        resolution: DuplicateResolution,
    },
}

impl DuplicateFlag {
    pub fn cluster_id(&self) -> Option<ClusterId> {
        match self {
            Self::None => None,
            Self::ExactRefDuplicate { cluster_id, .. }
            | Self::SuspectedDuplicate { cluster_id, .. } => Some(*cluster_id),
        }
    }

    pub fn resolution(&self) -> Option<DuplicateResolution> {
        match self {
            Self::None => None,
            Self::ExactRefDuplicate { resolution, .. }
            | Self::SuspectedDuplicate { resolution, .. } => Some(*resolution),
        }
    }

    pub fn with_resolution(&self, resolution: DuplicateResolution) -> Self {
        match self {
            Self::None => Self::None,
            Self::ExactRefDuplicate {
                external_ref_id,
                cluster_id,
                ..
            } => Self::ExactRefDuplicate {
                external_ref_id: external_ref_id.clone(),
                cluster_id: *cluster_id,
                resolution,
            },
            Self::SuspectedDuplicate { cluster_id, .. } => Self::SuspectedDuplicate {
                cluster_id: *cluster_id,
                resolution,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CategoryTag {
    pub primary: String,
    pub sub: Option<String>,
    pub is_fixed_expense: Option<bool>,
}

impl CategoryTag {
    pub fn uncategorized() -> Self {
        Self {
            primary: "uncategorized".into(),
            sub: None,
            is_fixed_expense: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "TransactionRowDto")]
pub struct TransactionRow {
    #[ts(type = "string")]
    pub id: TransactionId,
    #[ts(type = "string")]
    pub statement_id: StatementId,
    pub sequence_no: u32,
    pub booking_date: LocalDate,
    pub value_date: Option<LocalDate>,
    pub counterparty: String,
    pub description: String,
    pub amount: MoneyMinor,
    pub direction: CashflowDirection,
    pub printed_balance: Option<MoneyTotal>,
    pub external_ref_id: Option<String>,
    pub category: CategoryTag,
    pub notes: String,
    pub origin: RowOrigin,
    pub audit_status: RowAuditStatus,
    pub duplicate_flag: DuplicateFlag,
    pub source_anchor: SourceAnchor,
}

impl TransactionRow {
    pub fn signed_delta(&self) -> i128 {
        self.amount.signed_delta(self.direction)
    }

    pub fn is_active(&self) -> bool {
        self.audit_status == RowAuditStatus::Active
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DateRange {
    pub start: LocalDate,
    pub end: LocalDate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StatementMetadata {
    pub display_name: String,
    pub account_label: String,
    pub currency: CurrencyCode,
    pub period: Option<DateRange>,
    pub has_printed_balance_column: bool,
    #[ts(type = "string")]
    pub source_document_id: DocumentId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum AnchorSource {
    Printed,
    UserEntered,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BalanceAnchors {
    pub opening_balance: Option<MoneyTotal>,
    pub closing_balance: Option<MoneyTotal>,
    pub anchor_source: AnchorSource,
}

impl BalanceAnchors {
    pub fn empty() -> Self {
        Self {
            opening_balance: None,
            closing_balance: None,
            anchor_source: AnchorSource::None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DivergencePoint {
    #[ts(type = "string")]
    pub row_id: TransactionId,
    pub sequence_no: u32,
    pub expected_running_balance: MoneyTotal,
    pub printed_balance: MoneyTotal,
    pub step_discrepancy: MoneyTotal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SignFlipDiagnosis {
    #[ts(type = "string")]
    pub row_id: TransactionId,
    pub sequence_no: u32,
    pub current_direction: CashflowDirection,
    pub amount: MoneyMinor,
    pub flip_effect: MoneyTotal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ReconciliationReportDto")]
pub struct ReconciliationReport {
    #[ts(type = "string")]
    pub statement_id: StatementId,
    #[ts(type = "number")]
    pub ledger_revision: u64,
    pub status: VerificationStatus,
    pub active_row_count: u32,
    pub excluded_row_count: u32,
    pub pending_duplicate_count: u32,
    pub inflow_total: MoneyTotal,
    pub outflow_total: MoneyTotal,
    pub expected_closing_balance: Option<MoneyTotal>,
    pub summary_discrepancy: Option<MoneyTotal>,
    pub first_divergence: Option<DivergencePoint>,
    pub sign_flip_candidates: Vec<SignFlipDiagnosis>,
}

/// Integer root-cause hints produced when the lamp is `Mismatch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum RootCauseHint {
    SignFlip {
        #[ts(type = "string")]
        row_id: TransactionId,
    },
    ExtraOrDuplicateRow {
        #[ts(type = "string")]
        row_id: TransactionId,
    },
    MissingAmount {
        amount_minor: String,
        direction_missing_inflow: bool,
    },
    DigitTransposition,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DiagnosisReport {
    pub target_discrepancy: Option<MoneyTotal>,
    pub hints: Vec<RootCauseHint>,
}

/// BC-3 aggregate: one statement ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "StatementLedgerDto")]
pub struct StatementLedger {
    #[ts(type = "string")]
    pub id: StatementId,
    #[ts(type = "string")]
    pub session_id: SessionId,
    #[ts(type = "number")]
    pub revision: u64,
    pub metadata: StatementMetadata,
    pub balance_anchors: BalanceAnchors,
    pub rows: Vec<TransactionRow>,
    pub report: ReconciliationReport,
}

impl StatementLedger {
    pub fn row_index(&self, row_id: TransactionId) -> Option<usize> {
        self.rows.iter().position(|row| row.id == row_id)
    }

    pub fn resequence(&mut self) {
        for (idx, row) in self.rows.iter_mut().enumerate() {
            row.sequence_no = u32::try_from(idx).unwrap_or(u32::MAX);
        }
    }
}

pub fn empty_report(statement_id: StatementId, currency: CurrencyCode) -> ReconciliationReport {
    ReconciliationReport {
        statement_id,
        ledger_revision: 0,
        status: VerificationStatus::Unverifiable,
        active_row_count: 0,
        excluded_row_count: 0,
        pending_duplicate_count: 0,
        inflow_total: MoneyTotal::new(0, currency),
        outflow_total: MoneyTotal::new(0, currency),
        expected_closing_balance: None,
        summary_discrepancy: None,
        first_divergence: None,
        sign_flip_candidates: Vec::new(),
    }
}
