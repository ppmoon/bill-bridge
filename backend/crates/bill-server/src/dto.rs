use bill_domain::{
    ForceExportAcknowledgment, LedgerCommand, MismatchedStatementSummary, ReconciliationReport,
    StatementId, StatementLedger, TransactionId, TransactionRow, VerificationStatus,
};
use bill_export::{BeancountAccountMapping, ExportTargetFormat};
use bill_playbook::{
    AnalysisScope, DataTrustSummary, InternalTransferPair, Playbook1Result, Playbook2Result,
    Playbook3Result,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "SessionCreatedDto")]
pub struct SessionCreatedDto {
    #[ts(type = "string")]
    pub session_id: Uuid,
    #[ts(type = "number")]
    pub session_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "SessionOverviewDto")]
pub struct SessionOverviewDto {
    #[ts(type = "string")]
    pub session_id: Uuid,
    #[ts(type = "number")]
    pub session_revision: u64,
    pub created_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DateProbeDto {
    pub booking_date: bill_domain::LocalDate,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "LedgerSummaryDto")]
pub struct LedgerSummaryDto {
    #[ts(type = "string")]
    pub id: StatementId,
    pub display_name: String,
    #[ts(type = "number")]
    pub revision: u64,
    pub status: VerificationStatus,
    pub currency: bill_domain::CurrencyCode,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "LedgerListDto")]
pub struct LedgerListDto {
    pub ledgers: Vec<LedgerSummaryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(
    tag = "kind",
    rename_all = "snake_case",
    rename = "WorkspaceGateStatusDto"
)]
pub enum WorkspaceGateStatusDto {
    AllVerified,
    HasUnverifiableOnly {
        #[ts(type = "Array<string>")]
        unverifiable_statement_ids: Vec<StatementId>,
    },
    BlockedByMismatch {
        mismatched: Vec<MismatchedStatementSummary>,
        #[ts(type = "Array<string>")]
        unverifiable_statement_ids: Vec<StatementId>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "LedgerCommandRequestDto")]
pub struct LedgerCommandRequestDto {
    #[ts(type = "number")]
    pub expected_revision: u64,
    pub command: LedgerCommand,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "UndoRedoRequestDto")]
pub struct UndoRedoRequestDto {
    #[ts(type = "number")]
    pub expected_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "LedgerCommandResponseDto")]
pub struct LedgerCommandResponseDto {
    #[ts(type = "number")]
    pub revision: u64,
    pub updated_rows: Vec<TransactionRow>,
    #[ts(type = "Array<string>")]
    pub removed_row_ids: Vec<TransactionId>,
    pub report: ReconciliationReport,
    pub gate_status: WorkspaceGateStatusDto,
    pub ledger: StatementLedger,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "PlaybookRunRequestDto")]
pub struct PlaybookRunRequestDto {
    pub scope: Option<AnalysisScope>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "PlaybookRunResponseDto")]
pub struct PlaybookRunResponseDto {
    pub trust: DataTrustSummary,
    pub playbook1: Playbook1Result,
    pub playbook2: Playbook2Result,
    pub playbook3: Playbook3Result,
    pub internal_transfers: Vec<InternalTransferPair>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "ExportRequestDto")]
pub struct ExportRequestDto {
    #[ts(type = "Array<string>")]
    pub statement_ids: Option<Vec<StatementId>>,
    pub target_format: ExportTargetFormat,
    pub force_export_acknowledgment: Option<ForceExportAcknowledgment>,
    pub beancount_mapping: Option<BeancountAccountMapping>,
}

pub fn summarize_ledger(ledger: &StatementLedger) -> LedgerSummaryDto {
    LedgerSummaryDto {
        id: ledger.id,
        display_name: ledger.metadata.display_name.clone(),
        revision: ledger.revision,
        status: ledger.report.status,
        currency: ledger.metadata.currency,
    }
}

pub fn workspace_gate(ledgers: &[StatementLedger]) -> WorkspaceGateStatusDto {
    let mut mismatched = Vec::new();
    let mut unverifiable_statement_ids = Vec::new();
    for ledger in ledgers {
        match ledger.report.status {
            VerificationStatus::Mismatch => mismatched.push(MismatchedStatementSummary {
                statement_id: ledger.id,
                display_name: ledger.metadata.display_name.clone(),
                ledger_revision: ledger.revision,
                summary_discrepancy: ledger
                    .report
                    .summary_discrepancy
                    .unwrap_or(bill_domain::MoneyTotal::new(0, ledger.metadata.currency)),
            }),
            VerificationStatus::Unverifiable => unverifiable_statement_ids.push(ledger.id),
            VerificationStatus::Verified => {}
        }
    }
    if !mismatched.is_empty() {
        WorkspaceGateStatusDto::BlockedByMismatch {
            mismatched,
            unverifiable_statement_ids,
        }
    } else if !unverifiable_statement_ids.is_empty() {
        WorkspaceGateStatusDto::HasUnverifiableOnly {
            unverifiable_statement_ids,
        }
    } else {
        WorkspaceGateStatusDto::AllVerified
    }
}
