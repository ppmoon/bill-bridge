use bill_domain::{CurrencyCode, SourceAnchor};
use serde::{Deserialize, Serialize};

/// Unverified candidate row. Amounts and dates stay as raw strings until local parsers convert them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedRawRow {
    pub temp_index: u32,
    pub raw_date: String,
    pub raw_counterparty: String,
    pub raw_description: String,
    pub raw_amount: String,
    pub raw_direction_hint: Option<String>,
    pub raw_printed_balance: Option<String>,
    pub raw_external_ref_id: Option<String>,
    pub source_anchor: SourceAnchor,
    pub parse_warnings: Vec<String>,
    /// When true the row is kept for audit but materialized as `Excluded`.
    pub exclude_from_totals: bool,
    pub notes: String,
}

/// Parser / vision output. Contains no trusted totals or AI-computed balances.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedStatementDraft {
    pub detected_institution: Option<String>,
    pub detected_currency: CurrencyCode,
    pub opening_balance_raw: Option<String>,
    pub closing_balance_raw: Option<String>,
    pub has_printed_balance_column: bool,
    pub rows: Vec<ExtractedRawRow>,
    pub parse_warnings: Vec<String>,
}

impl ExtractedStatementDraft {
    pub fn empty(currency: CurrencyCode) -> Self {
        Self {
            detected_institution: None,
            detected_currency: currency,
            opening_balance_raw: None,
            closing_balance_raw: None,
            has_printed_balance_column: false,
            rows: Vec::new(),
            parse_warnings: Vec::new(),
        }
    }
}
