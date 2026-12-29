use bill_domain::{
    ForceExportAcknowledgment, MismatchedStatementSummary, SessionId, StatementId, StatementLedger,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

pub type ExportId = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case", rename = "ExportTargetFormat")]
pub enum ExportTargetFormat {
    StandardCsv,
    ActualBudgetCsv,
    FireflyIiiCsv,
    Ofx,
    Beancount,
}

impl ExportTargetFormat {
    pub const fn file_extension(self) -> &'static str {
        match self {
            Self::StandardCsv | Self::ActualBudgetCsv | Self::FireflyIiiCsv => "csv",
            Self::Ofx => "ofx",
            Self::Beancount => "beancount",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StandardCsv => "standard_csv",
            Self::ActualBudgetCsv => "actual_budget_csv",
            Self::FireflyIiiCsv => "firefly_iii_csv",
            Self::Ofx => "ofx",
            Self::Beancount => "beancount",
        }
    }
}

/// Successful gate outcomes. `Mismatch` never produces a clean `AllowedVerified`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(tag = "kind", rename_all = "snake_case", rename = "GateDecisionDto")]
pub enum GateDecision {
    AllowedVerified,
    AllowedUnverifiableWithNotice {
        #[ts(type = "Array<string>")]
        unverifiable_statement_ids: Vec<StatementId>,
    },
    ForceAllowedWithMismatchWarning {
        ack: ForceExportAcknowledgment,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "BeancountAccountMappingDto")]
pub struct BeancountAccountMapping {
    #[ts(type = "Record<string, string>")]
    pub asset_accounts: std::collections::BTreeMap<String, String>,
    pub expense_accounts: std::collections::BTreeMap<String, String>,
    pub income_accounts: std::collections::BTreeMap<String, String>,
    pub default_expense_account: String,
    pub default_income_account: String,
}

impl Default for BeancountAccountMapping {
    fn default() -> Self {
        Self {
            asset_accounts: std::collections::BTreeMap::new(),
            expense_accounts: std::collections::BTreeMap::new(),
            income_accounts: std::collections::BTreeMap::new(),
            default_expense_account: "Expenses:Uncategorized".into(),
            default_income_account: "Income:Uncategorized".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportRequest {
    pub session_id: SessionId,
    pub ledgers: Vec<StatementLedger>,
    pub target_format: ExportTargetFormat,
    pub force_ack: Option<ForceExportAcknowledgment>,
    pub beancount_mapping: Option<BeancountAccountMapping>,
    pub created_at_utc: String,
}

/// In-memory export artifact. Payload bytes never leave through a renderer entrypoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ExportArtifactDto")]
pub struct ExportArtifact {
    #[ts(type = "string")]
    pub id: ExportId,
    #[ts(type = "string")]
    pub session_id: SessionId,
    pub target_format: ExportTargetFormat,
    #[ts(type = "Array<string>")]
    pub source_statement_ids: Vec<StatementId>,
    pub gate_decision: GateDecision,
    pub filename: String,
    pub warning_header: Option<String>,
    pub payload_sha256: String,
    /// UTF-8 payload for text formats. Binary is not used by current renderers.
    pub payload_text: String,
    pub created_at_utc: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "ExportBlockedDetailsDto")]
pub struct ExportBlockedDetails {
    pub mismatched: Vec<MismatchedStatementSummary>,
}
