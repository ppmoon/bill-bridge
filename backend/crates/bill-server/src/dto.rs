use bill_domain::{
    CurrencyCode, ExtractionStatus, ForceExportAcknowledgment, LedgerCommand,
    MismatchedStatementSummary, ReconciliationReport, RedactionStatus, StatementId,
    StatementLedger, TransactionId, TransactionRow, VerificationStatus,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case", rename = "DetectedFormatDto")]
pub enum DetectedFormatDto {
    TextPdf,
    ScannedPdf,
    ImageScreenshot,
    CsvWechat,
    CsvAlipay,
    CsvBankGeneric,
}

impl From<bill_redaction::DetectedFormat> for DetectedFormatDto {
    fn from(value: bill_redaction::DetectedFormat) -> Self {
        match value {
            bill_redaction::DetectedFormat::TextPdf => Self::TextPdf,
            bill_redaction::DetectedFormat::ScannedPdf => Self::ScannedPdf,
            bill_redaction::DetectedFormat::ImageScreenshot => Self::ImageScreenshot,
            bill_redaction::DetectedFormat::CsvWechat => Self::CsvWechat,
            bill_redaction::DetectedFormat::CsvAlipay => Self::CsvAlipay,
            bill_redaction::DetectedFormat::CsvBankGeneric => Self::CsvBankGeneric,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case", rename = "TextEncodingDto")]
pub enum TextEncodingDto {
    Utf8,
    Utf8Bom,
    Gb18030,
    Binary,
}

impl From<bill_redaction::TextEncoding> for TextEncodingDto {
    fn from(value: bill_redaction::TextEncoding) -> Self {
        match value {
            bill_redaction::TextEncoding::Utf8 => Self::Utf8,
            bill_redaction::TextEncoding::Utf8Bom => Self::Utf8Bom,
            bill_redaction::TextEncoding::Gb18030 => Self::Gb18030,
            bill_redaction::TextEncoding::Binary => Self::Binary,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case", rename = "RedactionRegionKindDto")]
pub enum RedactionRegionKindDto {
    HeaderPreset,
    FooterPreset,
    ManualBrush,
}

impl From<RedactionRegionKindDto> for bill_redaction::RedactionRegionKind {
    fn from(value: RedactionRegionKindDto) -> Self {
        match value {
            RedactionRegionKindDto::HeaderPreset => Self::HeaderPreset,
            RedactionRegionKindDto::FooterPreset => Self::FooterPreset,
            RedactionRegionKindDto::ManualBrush => Self::ManualBrush,
        }
    }
}

impl From<bill_redaction::RedactionRegionKind> for RedactionRegionKindDto {
    fn from(value: bill_redaction::RedactionRegionKind) -> Self {
        match value {
            bill_redaction::RedactionRegionKind::HeaderPreset => Self::HeaderPreset,
            bill_redaction::RedactionRegionKind::FooterPreset => Self::FooterPreset,
            bill_redaction::RedactionRegionKind::ManualBrush => Self::ManualBrush,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "RedactionRegionDto")]
pub struct RedactionRegionDto {
    #[ts(type = "string")]
    pub region_id: Uuid,
    pub kind: RedactionRegionKindDto,
    pub bbox_norm: [u16; 4],
}

impl From<&bill_redaction::RedactionRegion> for RedactionRegionDto {
    fn from(value: &bill_redaction::RedactionRegion) -> Self {
        Self {
            region_id: value.region_id,
            kind: value.kind.into(),
            bbox_norm: value.bbox_norm,
        }
    }
}

impl From<RedactionRegionDto> for bill_redaction::RedactionRegion {
    fn from(value: RedactionRegionDto) -> Self {
        Self {
            region_id: value.region_id,
            kind: value.kind.into(),
            bbox_norm: value.bbox_norm,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "PageFrameDto")]
pub struct PageFrameDto {
    pub page_index: u32,
    pub width_px: u32,
    pub height_px: u32,
    pub regions: Vec<RedactionRegionDto>,
}

impl From<&bill_redaction::PageFrame> for PageFrameDto {
    fn from(value: &bill_redaction::PageFrame) -> Self {
        Self {
            page_index: value.page_index,
            width_px: value.width_px,
            height_px: value.height_px,
            regions: value.regions.iter().map(RedactionRegionDto::from).collect(),
        }
    }
}

impl From<PageFrameDto> for bill_redaction::PageFrame {
    fn from(value: PageFrameDto) -> Self {
        Self {
            page_index: value.page_index,
            width_px: value.width_px,
            height_px: value.height_px,
            regions: value.regions.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "TextRedactionPolicyDto")]
pub struct TextRedactionPolicyDto {
    pub mask_bank_card: bool,
    pub mask_id_number: bool,
    pub mask_phone: bool,
    pub mask_email: bool,
    pub bank_card_keep_last: u8,
    pub custom_keywords: Vec<String>,
}

impl Default for TextRedactionPolicyDto {
    fn default() -> Self {
        Self::from(bill_redaction::TextRedactionPolicy::default())
    }
}

impl From<bill_redaction::TextRedactionPolicy> for TextRedactionPolicyDto {
    fn from(value: bill_redaction::TextRedactionPolicy) -> Self {
        Self {
            mask_bank_card: value.mask_bank_card,
            mask_id_number: value.mask_id_number,
            mask_phone: value.mask_phone,
            mask_email: value.mask_email,
            bank_card_keep_last: value.bank_card_keep_last,
            custom_keywords: value.custom_keywords,
        }
    }
}

impl From<TextRedactionPolicyDto> for bill_redaction::TextRedactionPolicy {
    fn from(value: TextRedactionPolicyDto) -> Self {
        Self {
            mask_bank_card: value.mask_bank_card,
            mask_id_number: value.mask_id_number,
            mask_phone: value.mask_phone,
            mask_email: value.mask_email,
            bank_card_keep_last: value.bank_card_keep_last,
            custom_keywords: value.custom_keywords,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "RedactionAuditSummaryDto")]
pub struct RedactionAuditSummaryDto {
    pub bank_cards_masked: u32,
    pub id_numbers_masked: u32,
    pub phones_masked: u32,
    pub emails_masked: u32,
    pub keywords_masked: u32,
}

impl From<bill_redaction::RedactionAuditSummary> for RedactionAuditSummaryDto {
    fn from(value: bill_redaction::RedactionAuditSummary) -> Self {
        Self {
            bank_cards_masked: value.bank_cards_masked,
            id_numbers_masked: value.id_numbers_masked,
            phones_masked: value.phones_masked,
            emails_masked: value.emails_masked,
            keywords_masked: value.keywords_masked,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "RedactionPreviewDto")]
pub struct RedactionPreviewDto {
    pub masked_text: String,
    pub audit: RedactionAuditSummaryDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "DocumentUploadRequestDto")]
pub struct DocumentUploadRequestDto {
    pub filename: String,
    pub content_base64: Option<String>,
    pub flow: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "SourceDocumentDto")]
pub struct SourceDocumentDto {
    #[ts(type = "string")]
    pub document_id: Uuid,
    #[ts(type = "string")]
    pub session_id: Uuid,
    pub original_filename: String,
    pub detected_format: DetectedFormatDto,
    pub encoding: TextEncodingDto,
    pub status: RedactionStatus,
    pub raw_bytes_present: bool,
    pub text_policy: Option<TextRedactionPolicyDto>,
    pub pages: Vec<PageFrameDto>,
    #[ts(type = "string | null")]
    pub artifact_id: Option<Uuid>,
    pub sanitized_hash: Option<String>,
    pub preview: Option<RedactionPreviewDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "RedactionPreviewRequestDto")]
pub struct RedactionPreviewRequestDto {
    pub policy: Option<TextRedactionPolicyDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "RedactionConfirmRequestDto")]
pub struct RedactionConfirmRequestDto {
    pub policy: Option<TextRedactionPolicyDto>,
    pub frames_base64: Option<Vec<String>>,
    pub pages: Option<Vec<PageFrameDto>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "RedactionConfirmResponseDto")]
pub struct RedactionConfirmResponseDto {
    #[ts(type = "string")]
    pub document_id: Uuid,
    #[ts(type = "string")]
    pub artifact_id: Uuid,
    pub sanitized_hash: String,
    pub status: RedactionStatus,
    pub raw_bytes_present: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "ConsentTokenRequestDto")]
pub struct ConsentTokenRequestDto {
    pub sanitized_hash: Option<String>,
    pub target_provider: String,
    pub target_model: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case", rename = "CsvDialectDto")]
pub enum CsvDialectDto {
    Wechat,
    Alipay,
    BankGeneric,
}

impl From<CsvDialectDto> for bill_parser::CsvDialect {
    fn from(value: CsvDialectDto) -> Self {
        match value {
            CsvDialectDto::Wechat => Self::Wechat,
            CsvDialectDto::Alipay => Self::Alipay,
            CsvDialectDto::BankGeneric => Self::BankGeneric,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case", rename = "DirectionConventionDto")]
pub enum DirectionConventionDto {
    SignedOrLabel,
    DebitCredit,
}

impl From<DirectionConventionDto> for bill_parser::DirectionConvention {
    fn from(value: DirectionConventionDto) -> Self {
        match value {
            DirectionConventionDto::SignedOrLabel => Self::SignedOrLabel,
            DirectionConventionDto::DebitCredit => Self::DebitCredit,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "CsvColumnMapDto")]
pub struct CsvColumnMapDto {
    pub date: usize,
    pub description: Option<usize>,
    pub merchant: Option<usize>,
    pub amount: Option<usize>,
    pub debit: Option<usize>,
    pub credit: Option<usize>,
    pub balance: Option<usize>,
    pub direction: Option<usize>,
    pub convention: DirectionConventionDto,
    pub currency: CurrencyCode,
}

impl From<CsvColumnMapDto> for bill_parser::CsvColumnMap {
    fn from(value: CsvColumnMapDto) -> Self {
        Self {
            date: value.date,
            description: value.description,
            merchant: value.merchant,
            amount: value.amount,
            debit: value.debit,
            credit: value.credit,
            balance: value.balance,
            direction: value.direction,
            convention: value.convention.into(),
            currency: value.currency,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case", rename = "ExtractModeDto")]
pub enum ExtractModeDto {
    Deterministic,
    Vision,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "ExtractRequestDto")]
pub struct ExtractRequestDto {
    pub mode: Option<ExtractModeDto>,
    #[ts(type = "string | null")]
    pub consent_token_id: Option<Uuid>,
    pub csv_dialect: Option<CsvDialectDto>,
    pub csv_column_map: Option<CsvColumnMapDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "ExtractResponseDto")]
pub struct ExtractResponseDto {
    #[ts(type = "string")]
    pub document_id: Uuid,
    #[ts(type = "string")]
    pub statement_id: StatementId,
    pub extraction_status: ExtractionStatus,
    pub verification_status: VerificationStatus,
    pub parse_warnings: Vec<String>,
    pub ledger: StatementLedger,
}
