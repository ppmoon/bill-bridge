# 03. 数据结构、ER 图与状态机 — BillBridge

- **适用仓库**：`ppmoon/bill-bridge`
- **上游基线**：`docs/01-domain-model.md`（严格沿用统一语言与 INV-01 ~ INV-08 不变量）
- **技术栈**：Rust 本地后端（领域真源与确定性计算）+ React + TypeScript SPA（展示、`<canvas>` 物理脱敏与交互）

---

## 1. 核心领域数据结构（Rust 真源 + TypeScript 镜像 DTO）

### 1.1 前后端契约与序列化硬约束

1. **金额零浮点（INV-03）**：Rust 侧单行金额使用非负 `i64`（`MoneyMinor`），汇总与差额使用有符号 `i128`（`MoneyTotal`）；JSON 传输层一律序列化为**十进制字符串**（如 `"12345"`），彻底规避 JS `Number` 53 位精度与浮点舍入问题。
2. **比率零浮点（INV-03）**：所有占比与储蓄率以整数基点 `BasisPoints(i32)` 表示（`10000 = 100.00%`）。
3. **日期无时区**：交易日与记账日统一为 `LocalDate`（ISO `"YYYY-MM-DD"`），杜绝时区偏移导致跨日。`LocalDate` 内部字段私有，构造与反序列化必须通过 `parse` / `TryFrom` 做公历与闰年校验；非法日期返回 `422 INVALID_DATE`。
4. **原始字节编译期隔离（INV-01 / INV-02）**：`RawDocumentBytes` 仅存在于 Rust `bc1_redaction` 模块内部，**不实现 `serde::Serialize`**，并实现 `zeroize::ZeroizeOnDrop`，从类型系统杜绝原始文件被意外序列化外发或残留内存。
5. **判别联合约定**：Rust `enum` 统一使用 `#[serde(tag = "kind", rename_all = "snake_case")]`，与 TypeScript Discriminated Union 1:1 映射。
6. **金额 JSON 不含 `scale`（BLK-01）**：`MoneyMinor` / `MoneyTotal` 线格式仅为 `{ amount_minor, currency }`。小数位由 `CurrencyCode::minor_unit_scale()` 派生，经 `ts-rs` 导出 `CURRENCY_SCALE_MAP`，禁止在金额 DTO 上再挂一份 `scale`。

---

### 1.2 Shared Kernel（确定性财务原语）

#### Rust 定义

```rust
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// ISO 4217 币种代码（固定大写 3 字母，带最小货币单位小数位）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CurrencyCode {
    CNY, // scale = 2
    USD, // scale = 2
    HKD, // scale = 2
    EUR, // scale = 2
    GBP, // scale = 2
    JPY, // scale = 0
    SGD, // scale = 2
    AUD, // scale = 2
    CAD, // scale = 2
}

impl CurrencyCode {
    /// 币种最小单位小数位的唯一真源。前端不得手写第二份映射。
    pub const fn minor_unit_scale(self) -> u8 {
        match self {
            CurrencyCode::JPY => 0,
            _ => 2,
        }
    }
}

/// 由 ts-rs 导出到 frontend/src/shared/types/generated.ts。
/// 键为 CurrencyCode，值为 minor_unit_scale()；contract-sync-check 校验与 Rust 一致。
/// 例：CURRENCY_SCALE_MAP = { CNY: 2, USD: 2, ..., JPY: 0, ... }

/// 单行非负整数分金额（严禁负数，方向由 CashflowDirection 表达）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoneyMinor {
    /// JSON 中序列化为十进制字符串，例如 "12345"
    #[serde(with = "crate::serde_int_str::i64_non_negative")]
    pub amount_minor: i64,
    pub currency: CurrencyCode,
}

/// 汇总/余额/差额（允许为负，使用 i128 防止多账单大额汇总溢出）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoneyTotal {
    /// JSON 中序列化为十进制字符串，例如 "-4500"
    #[serde(with = "crate::serde_int_str::i128_str")]
    pub amount_minor: i128,
    pub currency: CurrencyCode,
}

/// 现金流方向
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CashflowDirection {
    Inflow,
    Outflow,
}

impl MoneyMinor {
    /// 派生用于余额链运算的有符号整数分增量
    pub const fn signed_delta(self, dir: CashflowDirection) -> i128 {
        match dir {
            CashflowDirection::Inflow => self.amount_minor as i128,
            CashflowDirection::Outflow => -(self.amount_minor as i128),
        }
    }
}

/// 整数基点（10000 = 100.00%，支持负储蓄率）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasisPoints {
    pub bps: i32,
}

/// 无时区日历日期（格式：YYYY-MM-DD）。内部字段私有，禁止绕过校验直接构造。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct LocalDate {
    iso: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalDateError {
    InvalidFormat,
    InvalidCalendarDate,
}

impl LocalDate {
    /// 严格解析 YYYY-MM-DD：月份 1..=12，日期落在该月合法区间，并按公历闰年规则校验 2 月 29 日。
    pub fn parse(input: &str) -> Result<Self, LocalDateError> {
        let bytes = input.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return Err(LocalDateError::InvalidFormat);
        }
        if !bytes[0..4].iter().all(u8::is_ascii_digit)
            || !bytes[5..7].iter().all(u8::is_ascii_digit)
            || !bytes[8..10].iter().all(u8::is_ascii_digit)
        {
            return Err(LocalDateError::InvalidFormat);
        }
        let year = input[0..4].parse::<i32>().map_err(|_| LocalDateError::InvalidFormat)?;
        let month = input[5..7].parse::<u8>().map_err(|_| LocalDateError::InvalidFormat)?;
        let day = input[8..10].parse::<u8>().map_err(|_| LocalDateError::InvalidFormat)?;
        if year < 1 || month < 1 || month > 12 || day < 1 {
            return Err(LocalDateError::InvalidCalendarDate);
        }
        let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
        let dim = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return Err(LocalDateError::InvalidCalendarDate),
        };
        if day > dim {
            return Err(LocalDateError::InvalidCalendarDate);
        }
        Ok(Self { iso: input.to_string() })
    }

    pub fn as_str(&self) -> &str {
        &self.iso
    }
}

impl TryFrom<&str> for LocalDate {
    type Error = LocalDateError;
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl TryFrom<String> for LocalDate {
    type Error = LocalDateError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl<'de> Deserialize<'de> for LocalDate {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        LocalDate::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateRange {
    pub start: LocalDate,
    pub end: LocalDate,
}

/// 交易行来源定位锚点（用于原图/原行对照纠错）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceAnchor {
    PdfImageBox {
        page_index: u32,
        /// 万分比归一化坐标 [x0, y0, x1, y1]，取值范围 0..=10000
        bbox_norm: [u16; 4],
    },
    CsvLineRef {
        line_number: u32,
        /// 仅保存已脱敏行预览，绝不存未脱敏原文
        sanitized_preview: String,
    },
    ManualEntry,
}

pub type SessionId = Uuid;
pub type DocumentId = Uuid;
pub type ArtifactId = Uuid;
pub type ExtractionJobId = Uuid;
pub type StatementId = Uuid;
pub type TransactionId = Uuid;
pub type TransferPairId = Uuid;
pub type PlaybookRunId = Uuid;
pub type ExportId = Uuid;
pub type Sha256Hex = String;
```

---

### 1.3 BC-1 导入与本地脱敏（Ingestion & Redaction）

```rust
use zeroize::{Zeroize, ZeroizeOnDrop};

/// 编译期受保护的原始文件字节：不实现 Serialize，销毁时自动清零内存
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct RawDocumentBytes(Vec<u8>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DetectedFormat {
    TextPdf,
    ScannedPdf,
    ImageScreenshot,
    CsvWechat,
    CsvAlipay,
    CsvBankGeneric,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Gb18030,
    Binary, // PDF / 图像
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactionStatus {
    Raw,
    Redacting,
    RedactedConfirmed,
    Destroyed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactionRegionKind {
    HeaderPreset,
    FooterPreset,
    ManualBrush,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionRegion {
    pub region_id: Uuid,
    pub kind: RedactionRegionKind,
    pub bbox_norm: [u16; 4],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFrame {
    pub page_index: u32,
    pub width_px: u32,
    pub height_px: u32,
    pub regions: Vec<RedactionRegion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRedactionPolicy {
    pub mask_bank_card: bool,
    pub mask_id_number: bool,
    pub mask_phone: bool,
    pub custom_keywords: Vec<String>,
}

/// BC-1 聚合根：原始文档仅保存在内存，不跨上下文泄露
pub struct SourceDocument {
    pub id: DocumentId,
    pub session_id: SessionId,
    pub original_filename: String,
    pub detected_format: DetectedFormat,
    pub encoding: TextEncoding,
    pub status: RedactionStatus,
    pub text_policy: Option<TextRedactionPolicy>,
    pub pages: Vec<PageFrame>,
    /// 仅在 Raw / Redacting 阶段持有。进入 RedactedConfirmed 后必须立即
    /// `raw_bytes.take()` 并丢弃，触发 `RawDocumentBytes` 的 `ZeroizeOnDrop`，
    /// 以满足 200 MB RSS 上限并缩短原始敏感字节驻留窗口。禁止可选释放。
    pub(crate) raw_bytes: Option<RawDocumentBytes>,
    pub active_artifact_id: Option<ArtifactId>,
}

/// 不可变脱敏产物：唯一允许传入 BC-2 抽取及 BC-6 出口防火墙的载体
pub struct SanitizedArtifact {
    pub id: ArtifactId,
    pub document_id: DocumentId,
    pub sanitized_hash: Sha256Hex,
    pub payload: SanitizedPayload,
    pub confirmed_at_utc: String,
}

#[derive(Zeroize, ZeroizeOnDrop)]
pub enum SanitizedPayload {
    MaskedText(String),
    RedactedPngFrames(Vec<Vec<u8>>),
}
```

---

### 1.4 BC-2 解析与结构化抽取（Parsing & Extraction）

```rust
/// 绑定单个脱敏产物哈希的一次性外部/本地模型授权令牌（INV-01）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConsentToken {
    pub token_id: Uuid,
    pub session_id: SessionId,
    pub sanitized_hash: Sha256Hex,
    pub target_provider: String, // e.g. "ollama:http://127.0.0.1:11434" or "byok:openai"
    pub target_model: String,
    pub issued_at_utc: String,
    pub expires_at_utc: String,
    pub consumed: bool,
}

/// 一次性令牌必须在持有 SessionRuntime 互斥锁期间原子消费：
/// 1. 校验 `!consumed && now < expires_at && sanitized_hash` 一致；
/// 2. 立即置 `consumed = true`；
/// 3. 然后才释放锁并发起网络 I/O。
/// 并发双请求携带同一 token_id 时，仅第一个能通过，第二个必须失败（IT-EGR-02）。

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExtractionMode {
    DeterministicPdfCoords,
    DeterministicCsv { preset: String },
    VisionOllama { endpoint: String, model: String },
    VisionByok { provider_id: String, model: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExtractionStatus {
    Pending,
    Running,
    DraftReady,
    Failed { code: String, message: String },
}

/// 未验算候选行（AI 或解析器产出的纯文本草稿，禁止含可信汇总字段）
#[derive(Debug, Clone, Serialize, Deserialize)]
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedStatementDraft {
    pub detected_institution: Option<String>,
    pub detected_currency: CurrencyCode,
    pub opening_balance_raw: Option<String>,
    pub closing_balance_raw: Option<String>,
    pub has_printed_balance_column: bool,
    pub rows: Vec<ExtractedRawRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractionJob {
    pub id: ExtractionJobId,
    pub document_id: DocumentId,
    pub sanitized_artifact_id: ArtifactId,
    pub sanitized_hash: Sha256Hex,
    pub mode: ExtractionMode,
    pub consent_token_id: Option<Uuid>,
    pub status: ExtractionStatus,
    pub draft: Option<ExtractedStatementDraft>,
}
```

---

### 1.5 BC-3 统一账单、对账工作台与多账单合并（核心域）

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RowOrigin {
    Extracted,
    ManualInserted,
    MergedFrom { source_row_ids: Vec<TransactionId> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowAuditStatus {
    Active,
    Excluded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateResolution {
    Pending,
    ConfirmedDuplicate,
    MarkedDistinct,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DuplicateFlag {
    None,
    ExactRefDuplicate {
        external_ref_id: String,
        cluster_id: Uuid,
        resolution: DuplicateResolution,
    },
    /// 无唯一流水号时的同日同金额同方向标记（INV-07：严禁自动删除或自动 Excluded）
    SuspectedDuplicate {
        cluster_id: Uuid,
        resolution: DuplicateResolution,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryTag {
    pub primary: String,
    pub sub: Option<String>,
    pub is_fixed_expense: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransactionRow {
    pub id: TransactionId,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatementMetadata {
    pub display_name: String,
    pub account_label: String,
    pub currency: CurrencyCode,
    pub period: Option<DateRange>,
    pub has_printed_balance_column: bool,
    pub source_document_id: DocumentId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnchorSource {
    Printed,
    UserEntered,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceAnchors {
    pub opening_balance: Option<MoneyTotal>,
    pub closing_balance: Option<MoneyTotal>,
    pub anchor_source: AnchorSource,
}

/// 三态验证灯（INV-05：无印刷余额永不为 Verified）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationStatus {
    Verified,     // 绿灯
    Mismatch,     // 红灯
    Unverifiable, // 琥珀灯（无法验证）
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivergencePoint {
    pub row_id: TransactionId,
    pub sequence_no: u32,
    pub expected_running_balance: MoneyTotal,
    pub printed_balance: MoneyTotal,
    pub step_discrepancy: MoneyTotal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignFlipDiagnosis {
    pub row_id: TransactionId,
    pub sequence_no: u32,
    pub current_direction: CashflowDirection,
    pub amount: MoneyMinor,
    /// 翻转该行后可消除的精确差额（2 * amount）
    pub flip_effect: MoneyTotal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciliationReport {
    pub statement_id: StatementId,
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

/// BC-3 核心聚合根一：单账单标准表
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatementLedger {
    pub id: StatementId,
    pub session_id: SessionId,
    pub revision: u64,
    pub metadata: StatementMetadata,
    pub balance_anchors: BalanceAnchors,
    pub rows: Vec<TransactionRow>,
    pub report: ReconciliationReport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferPairStatus {
    Suggested,
    Confirmed,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InternalTransferPair {
    pub id: TransferPairId,
    pub outflow_statement_id: StatementId,
    pub outflow_row_id: TransactionId,
    pub inflow_statement_id: StatementId,
    pub inflow_row_id: TransactionId,
    pub amount: MoneyMinor,
    pub date_gap_days: u8,
    pub status: TransferPairStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MismatchedStatementSummary {
    pub statement_id: StatementId,
    pub display_name: String,
    pub ledger_revision: u64,
    pub summary_discrepancy: MoneyTotal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorkspaceGateStatus {
    AllVerified,
    HasUnverifiableOnly {
        unverifiable_statement_ids: Vec<StatementId>,
    },
    BlockedByMismatch {
        mismatched: Vec<MismatchedStatementSummary>,
        unverifiable_statement_ids: Vec<StatementId>,
    },
}

/// BC-3 核心聚合根二：本地内存对账工作区
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciliationSession {
    pub id: SessionId,
    pub session_revision: u64,
    pub created_at_utc: String,
    pub statement_ids: Vec<StatementId>,
    pub internal_transfers: Vec<InternalTransferPair>,
    pub gate_status: WorkspaceGateStatus,
}
```

---

### 1.6 BC-4 财务分析 Playbook 与 BC-5 导出门禁

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaybookKind {
    RecurringSubscriptions,
    SpendingAndSavingsHealth,
    AnomalyAndTransferAudit,
    CustomLocalScript { script_hash: Sha256Hex },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataTrustBanner {
    Verified,
    ContainsUnverifiable,
    ForcedWithMismatch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisScope {
    pub statement_ids: Vec<StatementId>,
    pub date_range: Option<DateRange>,
    pub exclude_confirmed_internal_transfers: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecurringSubscriptionItem {
    pub normalized_merchant: String,
    pub inferred_cadence: String, // "weekly" | "monthly" | "quarterly" | "yearly"
    pub typical_amount: MoneyMinor,
    pub annualized_cost: MoneyTotal,
    pub occurrence_row_ids: Vec<(StatementId, TransactionId)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryMetric {
    pub category: String,
    pub total_outflow: MoneyTotal,
    pub share_bps: BasisPoints,
    pub row_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybookRun {
    pub id: PlaybookRunId,
    pub session_id: SessionId,
    pub playbook_kind: PlaybookKind,
    pub scope: AnalysisScope,
    pub trust_banner: DataTrustBanner,
    /// 按币种分组隔离结果（INV-08）
    pub results_by_currency: std::collections::BTreeMap<CurrencyCode, serde_json::Value>,
    pub executed_at_utc: String,
}

// --- BC-5 导出与门禁 ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportTargetFormat {
    StandardCsv,
    ActualBudgetCsv,
    FireflyIiiCsv,
    Beancount,
}

/// 强制导出确认凭证：必须绑定当前各未对平账单的 revision 与精确差额（INV-06）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForceExportAcknowledgment {
    pub acknowledged_mismatches: Vec<MismatchedStatementSummary>,
    pub user_note: Option<String>,
    pub acknowledged_at_utc: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GateDecision {
    AllowedVerified,
    AllowedUnverifiableWithNotice {
        unverifiable_statement_ids: Vec<StatementId>,
    },
    ForceAllowedWithMismatchWarning {
        ack: ForceExportAcknowledgment,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeancountAccountMapping {
    pub asset_accounts: std::collections::BTreeMap<StatementId, String>,
    pub expense_accounts: std::collections::BTreeMap<String, String>,
    pub income_accounts: std::collections::BTreeMap<String, String>,
    pub default_expense_account: String,
    pub default_income_account: String,
}

pub struct ExportArtifact {
    pub id: ExportId,
    pub session_id: SessionId,
    pub target_format: ExportTargetFormat,
    pub source_statement_ids: Vec<StatementId>,
    pub gate_decision: GateDecision,
    pub filename: String,
    pub warning_header: Option<String>,
    pub payload_sha256: Sha256Hex,
    pub payload_bytes: Vec<u8>,
    pub created_at_utc: String,
}
```

---

### 1.7 TypeScript 镜像 DTO（前端 SPA 唯一契约）

```ts
export type CurrencyCode =
  | "CNY" | "USD" | "HKD" | "EUR" | "GBP" | "JPY" | "SGD" | "AUD" | "CAD";

/** 由 ts-rs 从 CurrencyCode::minor_unit_scale() 导出，前端格式化只读此表 */
export declare const CURRENCY_SCALE_MAP: Record<CurrencyCode, 0 | 2 | 3>;

/** 整数分字符串表示，严禁使用 JS number 做金额运算 */
export type DecimalIntString = string; // e.g. "12345" or "-4500"
export type LocalDateString = string;  // "YYYY-MM-DD"，须通过后端 LocalDate::parse 校验

export interface MoneyMinorDto {
  amount_minor: DecimalIntString; // 非负
  currency: CurrencyCode;
  // 线格式不含 scale，避免与 CURRENCY_SCALE_MAP 双源
}

export interface MoneyTotalDto {
  amount_minor: DecimalIntString; // 可负
  currency: CurrencyCode;
}

export interface BasisPointsDto {
  bps: number; // 整数，10000 = 100.00%
}

export type CashflowDirection = "inflow" | "outflow";
export type VerificationStatus = "verified" | "mismatch" | "unverifiable";
export type RedactionStatus = "raw" | "redacting" | "redacted_confirmed" | "destroyed";
export type DuplicateResolution = "pending" | "confirmed_duplicate" | "marked_distinct";
export type RowAuditStatus = "active" | "excluded";
export type ExportTargetFormat =
  | "standard_csv"
  | "actual_budget_csv"
  | "firefly_iii_csv"
  | "beancount";

export type SourceAnchorDto =
  | { kind: "pdf_image_box"; page_index: number; bbox_norm: [number, number, number, number] }
  | { kind: "csv_line_ref"; line_number: number; sanitized_preview: string }
  | { kind: "manual_entry" };

export type DuplicateFlagDto =
  | { kind: "none" }
  | {
      kind: "exact_ref_duplicate";
      external_ref_id: string;
      cluster_id: string;
      resolution: DuplicateResolution;
    }
  | {
      kind: "suspected_duplicate";
      cluster_id: string;
      resolution: DuplicateResolution;
    };

export interface TransactionRowDto {
  id: string;
  statement_id: string;
  sequence_no: number;
  booking_date: LocalDateString;
  value_date: LocalDateString | null;
  counterparty: string;
  description: string;
  amount: MoneyMinorDto;
  direction: CashflowDirection;
  printed_balance: MoneyTotalDto | null;
  external_ref_id: string | null;
  category: {
    primary: string;
    sub: string | null;
    is_fixed_expense: boolean | null;
  };
  notes: string;
  audit_status: RowAuditStatus;
  duplicate_flag: DuplicateFlagDto;
  source_anchor: SourceAnchorDto;
}

export interface ReconciliationReportDto {
  statement_id: string;
  ledger_revision: number;
  status: VerificationStatus;
  active_row_count: number;
  excluded_row_count: number;
  pending_duplicate_count: number;
  inflow_total: MoneyTotalDto;
  outflow_total: MoneyTotalDto;
  expected_closing_balance: MoneyTotalDto | null;
  summary_discrepancy: MoneyTotalDto | null;
  first_divergence: {
    row_id: string;
    sequence_no: number;
    expected_running_balance: MoneyTotalDto;
    printed_balance: MoneyTotalDto;
    step_discrepancy: MoneyTotalDto;
  } | null;
  sign_flip_candidates: Array<{
    row_id: string;
    sequence_no: number;
    current_direction: CashflowDirection;
    amount: MoneyMinorDto;
    flip_effect: MoneyTotalDto;
  }>;
}

export interface StatementLedgerDto {
  id: string;
  session_id: string;
  revision: number;
  metadata: {
    display_name: string;
    account_label: string;
    currency: CurrencyCode;
    period: { start: LocalDateString; end: LocalDateString } | null;
    has_printed_balance_column: boolean;
    source_document_id: string;
  };
  balance_anchors: {
    opening_balance: MoneyTotalDto | null;
    closing_balance: MoneyTotalDto | null;
    anchor_source: "printed" | "user_entered" | "none";
  };
  rows: TransactionRowDto[];
  report: ReconciliationReportDto;
}

export type WorkspaceGateStatusDto =
  | { kind: "all_verified" }
  | { kind: "has_unverifiable_only"; unverifiable_statement_ids: string[] }
  | {
      kind: "blocked_by_mismatch";
      mismatched: Array<{
        statement_id: string;
        display_name: string;
        ledger_revision: number;
        summary_discrepancy: MoneyTotalDto;
      }>;
      unverifiable_statement_ids: string[];
    };
```

---

## 2. 内存实体关系图（Memory ER Diagram）

> 默认零落盘，以下 ER 模型描述 Rust 本地后端内存中各聚合根与实体的引用关系、基数与级联生命周期。

![BillBridge 内存实体关系图](diagrams/03a-er-diagram.png)

[draw.io 源文件](diagrams/03a-er-diagram.drawio)

```mermaid
erDiagram
    RECONCILIATION_SESSION ||--o{ SOURCE_DOCUMENT : "owns"
    RECONCILIATION_SESSION ||--o{ STATEMENT_LEDGER : "manages"
    RECONCILIATION_SESSION ||--o{ INTERNAL_TRANSFER_PAIR : "tracks"
    RECONCILIATION_SESSION ||--o{ PLAYBOOK_RUN : "executes"
    RECONCILIATION_SESSION ||--o{ EXPORT_ARTIFACT : "produces"

    SOURCE_DOCUMENT ||--o{ PAGE_FRAME : "contains_pages"
    PAGE_FRAME ||--o{ REDACTION_REGION : "has_masks"
    SOURCE_DOCUMENT ||--o| SANITIZED_ARTIFACT : "freezes_active"

    SANITIZED_ARTIFACT ||--o{ PROVIDER_CONSENT_TOKEN : "authorizes_by_hash"
    SANITIZED_ARTIFACT ||--o{ EXTRACTION_JOB : "feeds"
    EXTRACTION_JOB ||--o| STATEMENT_LEDGER : "materializes"

    STATEMENT_LEDGER ||--|{ TRANSACTION_ROW : "contains_ordered"
    STATEMENT_LEDGER ||--|| RECONCILIATION_REPORT : "derives_live"
    STATEMENT_LEDGER ||--o{ LEDGER_MUTATION_ENTRY : "records_undo_redo"

    TRANSACTION_ROW ||--o{ INTERNAL_TRANSFER_PAIR : "outflow_or_inflow_ref"

    RECONCILIATION_SESSION {
        uuid id PK
        u64 session_revision
        string created_at_utc
        string gate_status_kind
    }

    SOURCE_DOCUMENT {
        uuid id PK
        uuid session_id FK
        string detected_format
        string text_encoding
        string redaction_status
        uuid active_artifact_id FK
    }

    SANITIZED_ARTIFACT {
        uuid id PK
        uuid document_id FK
        string sanitized_hash UK
        string confirmed_at_utc
    }

    PROVIDER_CONSENT_TOKEN {
        uuid token_id PK
        string sanitized_hash FK
        string target_provider
        bool consumed
        string expires_at_utc
    }

    EXTRACTION_JOB {
        uuid id PK
        uuid document_id FK
        uuid sanitized_artifact_id FK
        string extraction_mode
        string status
    }

    STATEMENT_LEDGER {
        uuid id PK
        uuid session_id FK
        uuid source_document_id FK
        u64 revision
        string currency_code
        bool has_printed_balance_column
        string opening_balance_minor
        string closing_balance_minor
    }

    TRANSACTION_ROW {
        uuid id PK
        uuid statement_id FK
        u32 sequence_no
        string booking_date
        string amount_minor
        string direction
        string printed_balance_minor
        string external_ref_id
        string audit_status
        string duplicate_flag_kind
    }

    RECONCILIATION_REPORT {
        uuid statement_id PK
        u64 ledger_revision
        string verification_status
        string inflow_total_minor
        string outflow_total_minor
        string summary_discrepancy_minor
        uuid first_divergence_row_id
    }

    LEDGER_MUTATION_ENTRY {
        u64 entry_seq PK
        uuid statement_id FK
        u64 before_revision
        u64 after_revision
        string stack_side
    }

    INTERNAL_TRANSFER_PAIR {
        uuid id PK
        uuid session_id FK
        uuid outflow_row_id FK
        uuid inflow_row_id FK
        string amount_minor
        string status
    }

    PLAYBOOK_RUN {
        uuid id PK
        uuid session_id FK
        string playbook_kind
        string trust_banner
        string executed_at_utc
    }

    EXPORT_ARTIFACT {
        uuid id PK
        uuid session_id FK
        string target_format
        string gate_decision_kind
        string payload_sha256
    }
```

### 2.1 引用完整性与级联清理规则

| 操作 | 级联行为 |
| :--- | :--- |
| 重新修改 `SourceDocument` 遮罩 | 作废并零化旧 `SanitizedArtifact` 及关联的未消费 `ProviderConsentToken`。 |
| 移除会话中某张 `StatementLedger` | 级联删除其 `TransactionRow`、`LedgerMutationEntry`、`ReconciliationReport`，自动移除引用该账单的 `InternalTransferPair`，并重算 `WorkspaceGateStatus`。 |
| 销毁 `ReconciliationSession` | 释放并 `zeroize` 全部 `RawDocumentBytes`、`SanitizedPayload`、`ExportArtifact.payload_bytes` 与 BYOK 内存密钥。 |

---

## 3. 核心状态机（State Machines）

![BillBridge 核心状态机总览](diagrams/03b-state-machines.png)

[draw.io 源文件](diagrams/03b-state-machines.drawio)

### 3.1 `RedactionStatus`（脱敏生命周期状态机）

```mermaid
stateDiagram-v2
    [*] --> Raw : ImportDocument
    Raw --> Redacting : ApplyAutoRules / OpenCanvas
    Redacting --> Redacting : UpdateMaskOrPolicy
    Redacting --> RedactedConfirmed : ConfirmRedaction [生成不可变 SanitizedArtifact]
    RedactedConfirmed --> Redacting : ReopenRedaction [作废旧 Artifact 与 ConsentToken]
    Raw --> Destroyed : DestroySession
    Redacting --> Destroyed : DestroySession
    RedactedConfirmed --> Destroyed : DestroySession
    Destroyed --> [*]
```

| 当前状态 | 触发事件 | 守卫条件（Guard） | 目标状态 | 副作用 |
| :--- | :--- | :--- | :--- | :--- |
| `Raw` | `ApplyAutoRules` / `OpenCanvas` | 文件格式与编码嗅探成功 | `Redacting` | 生成默认掩码建议或渲染 `<canvas>` 页帧 |
| `Redacting` | `ConfirmRedaction` | 文本脱敏已预览，或图像 `<canvas>` 已导出物理涂黑 PNG | `RedactedConfirmed` | 计算 `sanitized_hash`，冻结 `SanitizedArtifact`；**强制** `raw_bytes.take()` 并丢弃，触发 `ZeroizeOnDrop` |
| `RedactedConfirmed` | `ReopenRedaction` | 无运行中的 `ExtractionJob`；原始文件须由用户重新导入（`raw_bytes` 已强制释放） | `Redacting` | 零化旧 `SanitizedArtifact`，作废关联 `ProviderConsentToken` |
| 任意非终态 | `DestroySession` | 无 | `Destroyed` | 零化 `RawDocumentBytes` 与 `SanitizedPayload` |

---

### 3.2 `ExtractionStatus`（解析与抽取状态机）

```mermaid
stateDiagram-v2
    [*] --> Pending : CreateExtractionJob
    Pending --> Running : StartLocalParse [DeterministicMode]
    Pending --> Running : StartVisionParse [ValidConsentToken && HashMatched]
    Running --> DraftReady : ParseSucceeded [SchemaValid && MathStripped]
    Running --> Failed : ParseError / NetworkError / SchemaInvalid
    Failed --> Pending : RetryJob [重新申请 ConsentToken（视觉模式）]
    DraftReady --> [*]
```

| 当前状态 | 触发事件 | 守卫条件（Guard） | 目标状态 | 副作用 |
| :--- | :--- | :--- | :--- | :--- |
| `Pending` | `StartLocalParse` | `mode` 为本地确定性解析且 `SanitizedArtifact` 存在 | `Running` | 启动 Rust PDF 坐标解析或 CSV 解析器 |
| `Pending` | `StartVisionParse` | 持有 `SessionRuntime` 互斥锁期间原子校验：`RedactedConfirmed` + `!consumed` + `now < expires_at` + `sanitized_hash` 一致 | `Running` | 锁内立即置 `consumed = true`，随后释放锁；仅发送 `SanitizedArtifact`。并发第二次请求必须失败 |
| `Running` | `ParseSucceeded` | 输出通过 JSON Schema 校验；ACL 丢弃所有 AI 汇总/计算字段 | `DraftReady` | 触发 `StatementDraftExtracted`，由 BC-3 物化 `StatementLedger` |
| `Running` | `ParseError` | 解码/网络/Schema 失败 | `Failed` | 记录结构化错误码，不污染现有账单 |

---

### 3.3 `VerificationStatus`（对账验证状态机）

```mermaid
stateDiagram-v2
    [*] --> Unverifiable : Materialize [无印刷余额列 && 无期初期末锚点]
    [*] --> Verified : Materialize [有余额锚点/列 && 差额 == 0 && 余额链无断裂]
    [*] --> Mismatch : Materialize [有余额锚点/列 && (差额 != 0 || 余额链断裂)]

    Unverifiable --> Unverifiable : AnyRowEdit / Undo / Redo [仍无余额锚点]
    Unverifiable --> Verified : SetBalanceAnchors [用户补录期初期末 && 验算差额 == 0]
    Unverifiable --> Mismatch : SetBalanceAnchors [用户补录期初期末 && 验算差额 != 0]

    Verified --> Mismatch : EditCommand / Undo / Redo [差额 != 0 || 余额链断裂]
    Verified --> Verified : EditCommand / Undo / Redo [差额 == 0 && 余额链无断裂]
    Mismatch --> Verified : EditCommand / Undo / Redo [差额 == 0 && 余额链无断裂]
    Mismatch --> Mismatch : EditCommand / Undo / Redo [仍存在差额或断裂]

    Verified --> Unverifiable : ClearBalanceAnchors [清除手动锚点且无印刷余额列]
    Mismatch --> Unverifiable : ClearBalanceAnchors [清除手动锚点且无印刷余额列]
```

> **核心不变量验证（INV-05）**：当 `has_printed_balance_column == false` 且 `balance_anchors` 为空时，无论如何增删改行，状态机恒停留在 `Unverifiable`（琥珀色），不存在任何通向 `Verified` 的隐式边。

---

### 3.4 `DuplicateResolution`（启发式重复人工裁决状态机）

```mermaid
stateDiagram-v2
    [*] --> Pending : HeuristicDuplicateDetected [同日+同金额+同方向, 无唯一流水号]
    Pending --> ConfirmedDuplicate : UserResolve(ConfirmedDuplicate) [选定冗余行 audit_status -> Excluded]
    Pending --> MarkedDistinct : UserResolve(MarkedDistinct) [保持 Active]
    ConfirmedDuplicate --> Pending : UndoCommand [恢复 Active 并重算余额]
    MarkedDistinct --> Pending : UndoCommand
    ConfirmedDuplicate --> MarkedDistinct : UserResolve(MarkedDistinct) [恢复 Active 并重算余额]
    MarkedDistinct --> ConfirmedDuplicate : UserResolve(ConfirmedDuplicate) [置 Excluded 并重算余额]
```

> **核心不变量验证（INV-07）**：`Pending` 态没有系统自动触发的出边；系统绝不自动执行 `ConfirmedDuplicate` 或 `DeleteRow`。

---

### 3.5 `ExportGate`（导出门禁状态流转）

```mermaid
stateDiagram-v2
    [*] --> Evaluating : RequestExport
    Evaluating --> AllowedVerified : AllSelectedVerified
    Evaluating --> AllowedUnverifiableWithNotice : NoMismatch && HasUnverifiable
    Evaluating --> LockedByMismatch : ExistsMismatch && NoValidAck
    LockedByMismatch --> ForceAllowedWithWarning : SubmitForceExportAck [AckRevision == CurrentRevision && DiscrepancyMatched]
    LockedByMismatch --> LockedByMismatch : LedgerEdited [需重新确认新差额]

    AllowedVerified --> ArtifactGenerated : RenderFormat
    AllowedUnverifiableWithNotice --> ArtifactGenerated : RenderFormat [附无法验证提示]
    ForceAllowedWithWarning --> ArtifactGenerated : RenderFormat [附精确差额警告头]
    ArtifactGenerated --> [*]
```

| 门禁态 | 校验条件 | 导出结果 |
| :--- | :--- | :--- |
| `AllowedVerified` | 所选账单全部 `Verified` | 正常导出，`warning_header = None` |
| `AllowedUnverifiableWithNotice` | 无 `Mismatch`，至少 1 张 `Unverifiable` | 允许导出，附注哪些账单无印刷余额无法数学验证 |
| `LockedByMismatch` | 至少 1 张 `Mismatch` 且未提交有效 `ForceExportAcknowledgment` | 返回 `Err(ExportBlockedByMismatch)` 及各账单精确整数分差额 |
| `ForceAllowedWithWarning` | 提交的 `ForceExportAcknowledgment` 中每个 `ledger_revision` 与当前内存真源一致 | 允许强制导出；CSV/Beancount 头部及 UI 响应强制附带差额警告 |

---

## 4. 单会话命令串行化与 Undo/Redo 事务模型

### 4.1 串行化与乐观并发控制

单台本地机器上，虽然通常是单用户操作，但 React 前端快速连续按键（例如连续翻转方向、快速 Ctrl+Z、批量改分类同时触发 Playbook）仍可能产生并发 HTTP 请求竞态。设计如下确定性并发模型：

1. **会话级单通道串行（Per-Session Mutex / Actor）**：
   - Rust 后端 `SessionStore` 为每个 `SessionId` 持有独立的 `Arc<tokio::sync::Mutex<SessionRuntime>>`。
   - 所有对同一会话的写命令（单账单编辑、Undo/Redo、内部转账配对）在获取该会话锁后**严格按到达顺序串行执行**，无交叉写竞态。
   - **`ProviderConsentToken` 原子消费（BLK-04）**：`EgressGuard` 必须在同一把 `SessionRuntime` 互斥锁内完成 `!consumed && now < expires_at && hash_eq` 校验，并立即置 `consumed = true`，然后才释放锁发起网络 I/O。禁止先放行再标记，避免 TOCTOU 导致一次性令牌被并发复用。该语义由 `IT-EGR-02` 验证。
2. **乐观版本校验（`expected_revision: u64`）**：
   - 前端每次提交 `LedgerCommand` 必须携带当前看到的 `expected_revision`；
   - 若 `expected_revision != ledger.revision`，后端立即拒绝并返回 `409 Conflict` + 最新 `StatementLedgerDto` 快照，避免基于过期视图覆盖编辑。
3. **原子执行与同步重算**：
   - 单次命令在内存事务内执行：`Validate -> Apply -> ComputeInversePatch -> RecomputeReconciliationReport -> RecomputeWorkspaceGate -> Commit(revision += 1)`。
   - 任何校验失败（如金额非法、溢出、目标行不存在、跨币种冲突）均**原样回滚**，不修改 `rows`、不入 Undo 栈、不递增 `revision`。

```mermaid
flowchart LR
    CMD["前端提交 LedgerCommand<br/>(expected_revision)"] --> LOCK["获取 SessionRuntime 互斥锁"]
    LOCK --> VER{"expected_revision ==<br/>ledger.revision ?"}
    VER -- "否" --> ERR409["返回 409 Conflict + 最新快照"]
    VER -- "是" --> APPLY["执行确定性变更<br/>并生成 InversePatch"]
    APPLY --> CHECK{"校验通过且<br/>无 i64/i128 溢出 ?"}
    CHECK -- "否" --> ROLLBACK["丢弃临时变更<br/>返回 422 领域错误"]
    CHECK -- "是" --> RECON["同步重算 ReconciliationReport<br/>(期初期末 + 逐行余额链 + 反号诊断)"]
    RECON --> GATE["同步更新 WorkspaceGateStatus<br/>入 Undo 栈 · 清空 Redo 栈 · revision++"]
    GATE --> OK["返回新 revision + 更新行 + 最新 Report"]
```

### 4.2 Undo / Redo 逆补丁事务模型

不采用整表深拷贝（10,000 行全量快照会导致 Undo 栈内存膨胀），而采用**命令 + 精确逆补丁（Inverse Patch）**：

```rust
pub struct LedgerMutationEntry {
    pub entry_seq: u64,
    pub before_revision: u64,
    pub after_revision: u64,
    pub forward: LedgerCommand,
    pub inverse: LedgerInversePatch,
}

pub enum LedgerCommand {
    UpdateAmount { row_id: TransactionId, new_amount: MoneyMinor },
    FlipDirection { row_id: TransactionId },
    /// 就地修正单行印刷余额（含清空为 None）。用于 OCR/PDF 误读印刷余额、交易金额本身正确的场景。
    UpdatePrintedBalance { row_id: TransactionId, new_printed_balance: Option<MoneyTotal> },
    EditTextFields { row_id: TransactionId, booking_date: LocalDate, counterparty: String, description: String, notes: String },
    InsertRow { after_sequence_no: u32, row: TransactionRow },
    DeleteRow { row_id: TransactionId },
    MergeWrappedRows { primary_row_id: TransactionId, absorbed_row_ids: Vec<TransactionId> },
    BatchSetCategory { row_ids: Vec<TransactionId>, category: CategoryTag },
    SetBalanceAnchors { anchors: BalanceAnchors },
    ResolveDuplicate { cluster_id: Uuid, target_row_id: TransactionId, resolution: DuplicateResolution },
}

pub enum LedgerInversePatch {
    RestoreRow { index: usize, previous: TransactionRow },
    RestorePrintedBalance { row_id: TransactionId, previous: Option<MoneyTotal> },
    RemoveInsertedRow { row_id: TransactionId },
    ReinsertDeletedRow { index: usize, previous: TransactionRow },
    UnmergeRows { primary_previous: TransactionRow, absorbed_previous: Vec<(usize, TransactionRow)> },
    RestoreCategories { previous: Vec<(TransactionId, CategoryTag)> },
    RestoreBalanceAnchors { previous: BalanceAnchors },
    RestoreDuplicateStates { previous: Vec<(TransactionId, DuplicateFlag, RowAuditStatus)> },
}
```

- **新命令写入**：压入 `undo_stack`（默认上限 200 步，防极端长会话内存无限增长），同时清空 `redo_stack`。
- **`Undo` 执行**：弹出 `undo_stack` 顶元素，应用 `inverse` 补丁，压入 `redo_stack`，**强制同步重算 `ReconciliationReport` 与 `WorkspaceGateStatus`**，并递增 `ledger.revision`（注意：`Undo` 同样递增 `revision`，防止旧的 `ForceExportAcknowledgment` 在撤销后被误复用）。
- **`Redo` 执行**：弹出 `redo_stack` 顶元素，重放 `forward` 命令，压入 `undo_stack`，同步重算并递增 `ledger.revision`。

### 4.3 性能与确定性边界

- 余额链与汇总验算为单次线性扫描 $O(N)$（仅整数加减与比较），反号诊断在存在差额时单次 $O(N)$ 过滤 `2 * amount == abs(discrepancy)`；10,000 行账单在 Rust 中完整重算耗时 < 2ms，满足「30 秒完成对账」的实时交互体验目标。
