# 01. 领域模型（Domain Model）— BillBridge

- **适用仓库**：`ppmoon/bill-bridge`
- **技术栈基线**：Rust 本地后端 + React + TypeScript 前端 SPA（本地优先、默认零落盘）
- **文档角色**：本项目统一语言（Ubiquitous Language）与架构边界基线，作为第 2 步（UI/UX 交互设计）与第 3 步（数据结构 / ER 图 / 状态机）的唯一领域输入。

---

## 1. 统一语言词汇表（Ubiquitous Language）

前后端代码、API DTO、UI 文案与测试用例必须严格复用以下术语，禁止混用同义词。

| 中文术语 | 英文标准名 | 精确定义与约束 |
| :--- | :--- | :--- |
| 原始账单文档 | `SourceDocument` | 用户拖入的原始文件（文本 PDF、扫描 PDF、手机截图、CSV），**仅存在于本地脱敏上下文内存**，禁止任何网络外发。 |
| 脱敏产物 | `SanitizedArtifact` | 经本地物理销毁敏感像素（图像/扫描件）或正则掩码（文本/CSV）并由用户确认后的不可变产物；**唯一允许进入外部视觉抽取的载体**。 |
| 脱敏确认 | `RedactionConfirmation` | 用户预览脱敏结果后做出的显式确认动作，触发 `SourceDocument` 从 `Redacting` 变为 `RedactedConfirmed`。 |
| 外部模型授权凭证 | `ProviderConsentToken` | 绑定单个 `sanitized_hash` 与目标模型（BYOK / Ollama）的一次性用户显式授权令牌；无此令牌严禁发起任何模型请求。 |
| 抽取草稿 | `ExtractedStatementDraft` | 本地解析器或视觉模型产出的未验算候选结果，仅含原始文本字段与来源锚点，**不含可信数学汇总**。 |
| 来源锚点 | `SourceAnchor` | 交易行在原文档中的定位信息（PDF/图片页码 + 归一化矩形框 `[x0,y0,x1,y1]`，或 CSV 原始行号），用于对账时原图/原行对照纠错。 |
| 整数分金额 | `MoneyMinor` | 以币种最小货币单位表示的非负整数金额（Rust `i64` 单行 / `i128` 汇总；前后端 JSON 序列化为十进制字符串），**全系统禁止浮点数金额**。 |
| 现金流方向 | `CashflowDirection` | 交易资金方向枚举：`Inflow`（流入/收入/贷方增）或 `Outflow`（流出/支出/借方减）。 |
| 标准账单表 | `StatementLedger` | 单份账单对应的标准交易集合与余额锚点，是**独立余额对账的最小聚合根**。 |
| 交易行 | `TransactionRow` | `StatementLedger` 内的单条标准交易记录，包含日期、商户/摘要、金额、方向、印刷余额（可选）、分类、重复标记与来源锚点。 |
| 余额锚点 | `BalanceAnchors` | 账单印刷的期初余额（`opening_balance`）与期末余额（`closing_balance`），可为空（如微信/支付宝 CSV）。 |
| 对账验算报告 | `ReconciliationReport` | Rust 确定性引擎针对单张 `StatementLedger` 实时计算的余额验算与诊断快照。 |
| 验证状态 | `VerificationStatus` | 三态枚举：`Verified`（绿灯：有印刷余额且差额为 0）、`Mismatch`（红灯：有印刷余额但差额非 0）、`Unverifiable`（琥珀灯：无印刷余额列，绝不伪装绿灯）。 |
| 首次断裂点 | `DivergencePoint` | 逐行余额链验算中，第一条 `期望余额 != 印刷余额` 的交易行及其差额。 |
| 反号诊断候选 | `SignFlipDiagnosis` | 满足 `abs(discrepancy) == 2 * row.amount_minor` 的交易行，提示可能发生了借贷方向识别错误。 |
| 疑似重复 | `SuspectedDuplicate` | 无唯一银行流水号时，同日同金额同方向的启发式重复标记；**只能待用户人工裁决，禁止自动删除**。 |
| 对账工作区 | `ReconciliationSession` | 当前本地内存会话的顶层工作区，管理多张 `StatementLedger`、逻辑合并视图 `MergedLedgerView` 及内部转账配对。 |
| 内部转账配对 | `InternalTransferPair` | 多账单合并视图下，跨账户同日（或邻日）同金额同币种反向交易的配对记录，用于分析时剔除重复统计。 |
| 财务分析剧本 | `Playbook` | 运行在标准交易集上的本地确定性财务分析模块（隐形订阅、支出结构与储蓄率、异常/重复/退款/内部转账审计、以及后续受限本地脚本）。 |
| 导出门禁 | `ExportGate` | 导出前的确定性检查点：存在 `Mismatch` 账单时默认锁定，需用户提交 `ForceExportAcknowledgment` 才允许带警告强制导出。 |
| 导出制品 | `ExportArtifact` | 按目标格式（标准 CSV / Actual Budget / Firefly III / Beancount）确定性渲染的内存文件及信任警告元数据。 |

---

## 2. 限界上下文（Bounded Contexts）与上下文映射（Context Map）

系统划分为 **1 个共享内核（Shared Kernel）+ 6 个限界上下文**。核心域为 **BC-3 统一账单与对账工作台** 与 **BC-1 导入与本地脱敏**。

### 2.1 上下文映射图

![BillBridge 业务领域模型与上下文映射](diagrams/01-business-domain-model.png)

[draw.io 源文件](diagrams/01-business-domain-model.drawio)

```mermaid
flowchart TB
    subgraph FE["React + TypeScript SPA（本地浏览器渲染与交互层）"]
        UI_REDACT["Canvas 图像涂黑 / 页眉页脚遮罩 / 脱敏预览确认"]
        UI_GRID["类 Excel 对账工作台 / 原图对照 / 批量编辑"]
        UI_PLAYBOOK["Playbook 交互报表 / 导出门禁确认弹窗"]
    end

    subgraph BE["Rust 本地后端（确定性计算、解析、内存状态与出口防火墙）"]
        SK["Shared Kernel<br/>确定性财务原语<br/>MoneyMinor(i64/i128) · CurrencyCode · LocalDate · SourceAnchor"]

        BC1["BC-1 导入与本地脱敏<br/>Ingestion & Redaction<br/>编码探测 · 文本层脱敏 · SanitizedArtifact 签发"]
        BC2["BC-2 解析与结构化抽取<br/>Parsing & Extraction<br/>PDF 坐标解析 · CSV 解析 · 脱敏视觉抽取适配"]
        BC3["BC-3 统一账单与对账工作台 [核心域]<br/>Ledger & Reconciliation<br/>StatementLedger · 余额链验算 · 反号诊断 · 重复标记 · 多账单合并"]
        BC4["BC-4 本地财务分析<br/>Financial Analytics / Playbook<br/>订阅排查 · 储蓄率体检 · 异常/退款/内转审计"]
        BC5["BC-5 导出与门禁<br/>Export & Gatekeeping<br/>门禁校验 · Actual/Firefly/Beancount/CSV 渲染"]
        BC6["BC-6 本地临时运行时 [支撑域]<br/>Local Ephemeral Runtime<br/>纯内存存储 · 关闭零化 · Egress Guard 出口防火墙"]
    end

    EXT["外部/本地视觉模型（可选）<br/>BYOK API / 本地 Ollama"]

    UI_REDACT <-->|"原始文件仅本地处理<br/>提交脱敏帧/规则"| BC1
    UI_GRID <-->|"编辑命令 / 验算快照"| BC3
    UI_PLAYBOOK <-->|"分析请求 / 强制导出确认"| BC4
    UI_PLAYBOOK <-->|"门禁状态 / 下载制品"| BC5

    BC1 -->|"OHS / SanitizedArtifact<br/>(绝不传递 RawDocument)"| BC2
    BC2 -->|"ACL / ExtractedStatementDraft<br/>(丢弃一切 AI 数学字段)"| BC3
    BC3 -->|"Published Language<br/>(StandardLedgerSnapshot + VerificationStatus)"| BC4
    BC3 -->|"Published Language<br/>(StandardLedgerSnapshot + WorkspaceGateStatus)"| BC5

    BC2 -.->|"仅经 BC-6 Egress Guard 放行<br/>SanitizedArtifact + ConsentToken"| BC6
    BC6 -.->|"用户显式触发后调用"| EXT

    SK -.-> BC1
    SK -.-> BC2
    SK -.-> BC3
    SK -.-> BC4
    SK -.-> BC5
```

### 2.2 上下游关系与前后端职责预留

| 上下文 | 上下游关系模式 | Rust 后端职责 | React 前端职责 |
| :--- | :--- | :--- | :--- |
| **Shared Kernel** | Shared Kernel（所有核心上下文共享） | 定义 `MoneyMinor(i64/i128)`、`CurrencyCode`、`BasisPoints(i32)`、`LocalDate` 与溢出检查运算 | 仅做格式化显示与输入校验，**不执行任何财务汇总或余额验算** |
| **BC-1 导入与本地脱敏** | Upstream → BC-2（Published `SanitizedArtifact`） | 文件格式嗅探、UTF-8/BOM/GB18030 解码、文本 PDF/CSV 正则与关键词掩码、签发 `sanitized_hash` | 文件拖放、PDF/图片渲染至 `<canvas>`、一键页眉/页脚遮罩、手动涂黑物理覆盖像素并导出脱敏 PNG |
| **BC-2 解析与结构化抽取** | Downstream of BC-1；ACL 隔离外部视觉模型 | 文本 PDF 坐标聚类表抽取、CSV 前言/表尾跳过解析、解析器将原始金额文本确定性转为 `MoneyMinor`；封装视觉模型 Prompt 与 JSON Schema 校验 | 展示解析进度、CSV 未知模板手动列映射 UI、触发 BYOK/Ollama 视觉抽取的显式授权弹窗 |
| **BC-3 统一账单与对账工作台** | Core Domain；Published Language → BC-4 / BC-5 | 持有 `ReconciliationSession` 与 `StatementLedger` 内存真源；执行所有编辑命令、Undo/Redo 栈、余额链实时验算、首次断裂点与反号诊断、重复检测、内转配对 | 类 Excel 虚拟滚动表格、筛选/排序/搜索、就地编辑、原图 `SourceAnchor` 高亮对照、三态对账灯与差额诊断条 |
| **BC-4 本地财务分析** | Downstream of BC-3（只读快照） | 运行 Playbook 1/2/3 确定性计算引擎；后续运行受限本地分析脚本沙箱 | 渲染订阅清单、收支与储蓄率图表、异常/重复/退款/内转审阅交互，**强制展示数据信任横幅** |
| **BC-5 导出与门禁** | Downstream of BC-3（门禁强校验） | 执行 `ExportGate` 校验；将整数分精确格式化为目标财务软件文件字节流并附警告元数据 | 展示导出格式选择、Beancount 科目映射配置、未对平二次确认强制导出弹窗、触发浏览器本地下载 |
| **BC-6 本地临时运行时** | 基础设施支撑域 | 纯内存 `SessionStore`（默认零落盘、退出零化）；`EgressGuard` 拦截一切未经 `RedactedConfirmed` + `ProviderConsentToken` 的外部网络调用 | 管理会话存活心跳、提供「一键清空内存会话」按钮 |

---

## 3. 核心聚合根、实体与值对象

### 3.1 Shared Kernel 值对象（全系统复用）

```text
CurrencyCode: ISO 4217 (e.g. CNY, USD, HKD, JPY) + minor_unit_scale: u8 (CNY=2, JPY=0, BHD=3)
MoneyMinor:   { amount_minor: i64 (>= 0), currency: CurrencyCode }
MoneyTotal:   { amount_minor: i128, currency: CurrencyCode } // 汇总防溢出
BasisPoints:  i32  // 10000 = 100.00%，用于储蓄率与占比，杜绝浮点
CashflowDirection: Inflow | Outflow
LocalDate:    YYYY-MM-DD (无时区纯日历日期)
SourceAnchor:
  | PdfImageBox { page_index: u32, bbox_norm: [u16; 4] } // 万分比归一化坐标 0..10000
  | CsvLineRef  { line_number: u32, raw_line_preview: String }
  | ManualEntry
```

### 3.2 BC-1 聚合：`SourceDocument`（原始账单与脱敏聚合）

- **聚合根**：`SourceDocument`（标识：`DocumentId(Uuid)`）
- **归属**：内存持有于 Rust 后端（图像 `<canvas>` 涂黑阶段由前端生成脱敏 PNG 后回传，原图像素不在外部网络暴露）
- **内部实体**：
  - `PageFrame`：`page_index`, `width_px`, `height_px`, `redaction_regions: Vec<RedactionRegion>`
  - `RedactionRegion`：`region_id`, `kind: HeaderPreset | FooterPreset | ManualBrush`, `bbox_norm: [u16; 4]`
- **核心值对象**：
  - `DetectedFormat`：`TextPdf | ScannedPdf | ImageScreenshot | CsvWechat | CsvAlipay | CsvBankGeneric`
  - `TextEncoding`：`Utf8 | Utf8Bom | Gb18030`
  - `TextRedactionPolicy`：`mask_bank_card: bool`, `mask_id_number: bool`, `mask_phone: bool`, `mask_name_keywords: Vec<String>`
  - `RedactionStatus`：`Raw -> Redacting -> RedactedConfirmed`
  - `SanitizedArtifact`（`RedactedConfirmed` 时生成的不可变值对象）：`artifact_id`, `sanitized_hash: Sha256`, `payload: SanitizedText | SanitizedPngFrames(Vec<Vec<u8>>)`, `confirmed_at`
- **生命周期**：创建（导入）→ 探测格式与编码 → 应用自动脱敏规则/画布遮罩 → 用户预览确认（冻结生成 `SanitizedArtifact`）→ 会话结束销毁零化。

### 3.3 BC-2 聚合：`ExtractionJob`（解析与抽取任务聚合）

- **聚合根**：`ExtractionJob`（标识：`ExtractionJobId(Uuid)`）
- **核心属性与值对象**：
  - `document_id: DocumentId`、`sanitized_artifact_id: ArtifactId`、`sanitized_hash: Sha256`
  - `mode: ExtractionMode`（`DeterministicPdfCoords | DeterministicCsv { preset } | VisionByok { provider_id, model } | VisionOllama { endpoint, model }`）
  - `consent_token: Option<ProviderConsentToken>`（仅视觉模式必填，校验 `token.sanitized_hash == job.sanitized_hash`）
  - `status: ExtractionStatus`（`Pending -> Running -> DraftReady | Failed { reason }`）
  - `draft: Option<ExtractedStatementDraft>`：
    - `detected_institution: Option<String>`
    - `detected_currency: CurrencyCode`
    - `opening_balance_raw: Option<String>`、`closing_balance_raw: Option<String>`
    - `has_printed_balance_column: bool`
    - `rows: Vec<ExtractedRawRow>`（每行仅含原始字符串字段 + `SourceAnchor` + 解析置信度/告警，由 Rust 确定性解析器转为 `MoneyMinor` 与 `LocalDate`）

### 3.4 BC-3 聚合一：`StatementLedger`（单账单标准表聚合，核心域）

- **聚合根**：`StatementLedger`（标识：`StatementId(Uuid)`）
- **内部实体**：
  - `TransactionRow`（标识：`TransactionId(Uuid)`）
    - `sequence_no: u32`（账单内顺序号，决定逐行余额链顺序）
    - `booking_date: LocalDate`、`value_date: Option<LocalDate>`
    - `counterparty: String`（商户/交易对手）、`description: String`（摘要/附言）
    - `amount: MoneyMinor`（非负整数分）、`direction: CashflowDirection`
    - `printed_balance: Option<MoneyMinor>`（账单原印逐行余额，可空）
    - `external_ref_id: Option<String>`（银行/平台唯一流水号，可空）
    - `category: CategoryTag`、`notes: String`
    - `origin: RowOrigin`（`Extracted | ManualInserted | MergedFrom(Vec<TransactionId>)`）
    - `audit_status: RowAuditStatus`（`Active | Excluded`）
    - `duplicate_flag: DuplicateFlag`（`None | ExactRefDuplicate { ref_id } | SuspectedDuplicate { cluster_id, resolution: Pending | ConfirmedDuplicate | MarkedDistinct }`）
    - `source_anchor: SourceAnchor`
- **核心值对象**：
  - `StatementMetadata`：`display_name`, `account_label`, `currency: CurrencyCode`, `period: Option<DateRange>`, `has_printed_balance_column: bool`, `source_document_id: DocumentId`
  - `BalanceAnchors`：`opening_balance: Option<MoneyMinor>`, `closing_balance: Option<MoneyMinor>`
  - `ReconciliationReport`（聚合内派生状态，每次命令执行后同步确定性重算）：
    - `status: VerificationStatus`（`Verified | Mismatch | Unverifiable`）
    - `inflow_total: MoneyTotal`、`outflow_total: MoneyTotal`
    - `expected_closing_balance: Option<MoneyTotal>`
    - `summary_discrepancy: Option<MoneyTotal>`（`expected_closing - printed_closing`）
    - `first_divergence: Option<DivergencePoint>`
    - `sign_flip_candidates: Vec<SignFlipDiagnosis>`
  - `EditCommandLog`（Undo/Redo 命令栈）：`UpdateAmount`, `FlipDirection`, `UpdatePrintedBalance`, `EditTextFields`, `InsertRow`, `DeleteRow`, `MergeWrappedRows`, `ReorderRow`, `BatchSetCategory`, `SetBalanceAnchors`, `ResolveDuplicate`
- **生命周期**：从 `ExtractedStatementDraft` 物化生成 → 立即执行首次确定性对账验算 → 接收用户在工作台的连续编辑命令并实时重算 `ReconciliationReport` → 达到 `Verified`（或保持 `Unverifiable` / 显式带差额继续）→ 供 BC-4/BC-5 读取快照。

### 3.5 BC-3 聚合二：`ReconciliationSession`（对账会话与多账单合并聚合）

- **聚合根**：`ReconciliationSession`（标识：`SessionId(Uuid)`）
- **职责边界**：通过 `StatementId` 引用多张 `StatementLedger`（不吞并单账单内部交易行，保证单账单独立验算），维护跨账单关系。
- **内部实体与值对象**：
  - `statement_ids: Vec<StatementId>`（当前会话纳管的全部账单）
  - `MergedLedgerView`（逻辑合并视图配置：选中的 `statement_ids`、全局筛选/排序条件）
  - `InternalTransferPair`：`pair_id`, `outflow_ref: (StatementId, TransactionId)`, `inflow_ref: (StatementId, TransactionId)`, `amount: MoneyMinor`, `status: Suggested | Confirmed | Rejected`
  - `WorkspaceGateStatus`：`AllVerified | HasUnverifiableOnly | BlockedByMismatch { mismatched: Vec<(StatementId, MoneyTotal)> }`

### 3.6 BC-4 聚合：`PlaybookRun`（本地财务分析聚合）

- **聚合根**：`PlaybookRun`（标识：`PlaybookRunId(Uuid)`）
- **核心属性与值对象**：
  - `playbook_kind: PlaybookKind`（`RecurringSubscriptions | SpendingAndSavingsHealth | AnomalyAndTransferAudit | CustomLocalScript { script_hash }`）
  - `scope: AnalysisScope`（选中的 `StatementId` 集合、日期区间、是否剔除已确认 `InternalTransferPair`）
  - `trust_banner: DataTrustBanner`（继承自 `WorkspaceGateStatus`：`Verified | ContainsUnverifiable | ForcedWithMismatch`）
  - `results_by_currency: Map<CurrencyCode, PlaybookOutput>`（多币种分组隔离，严禁跨币种直接相加）：
    - Playbook 1：`Vec<RecurringSubscriptionItem>`（归一化商户、推断周期 `Weekly/Monthly/Quarterly/Yearly`、单次金额 `MoneyMinor`、年化估算 `MoneyTotal`、命中行列表）
    - Playbook 2：`total_inflow: MoneyTotal`, `total_outflow: MoneyTotal`, `net_savings: MoneyTotal`, `savings_rate_bps: Option<BasisPoints>`, `fixed_vs_discretionary_bps`, `category_breakdown: Vec<CategoryMetric>`
    - Playbook 3：`anomalies: Vec<AnomalyFinding>`, `pending_suspected_duplicates: Vec<DuplicateCluster>`, `refund_pairs: Vec<RefundPair>`, `transfer_candidates: Vec<InternalTransferPair>`

### 3.7 BC-5 聚合：`ExportArtifact`（导出制品与门禁聚合）

- **聚合根**：`ExportArtifact`（标识：`ExportId(Uuid)`）
- **核心属性与值对象**：
  - `target_format: ExportTargetFormat`（`StandardCsv | ActualBudgetCsv | FireflyIIICsv | Beancount`）
  - `source_statement_ids: Vec<StatementId>`
  - `gate_decision: GateDecision`：
    - `AllowedVerified`
    - `AllowedUnverifiableWithNotice { unverifiable_ids }`
    - `ForceAllowedWithMismatchWarning { ack: ForceExportAcknowledgment }`
  - `account_mapping: Option<BeancountAccountMapping>`
  - `payload_bytes: Vec<u8>`、`filename: String`、`warning_header: Option<String>`、`created_at`

---

## 4. 核心领域事件与不变量清单

### 4.1 核心领域事件流

```mermaid
sequenceDiagram
    participant U as 用户 (React SPA)
    participant BC1 as BC-1 导入与脱敏
    participant BC2 as BC-2 解析与抽取
    participant BC3 as BC-3 账单与对账
    participant BC4 as BC-4 分析 Playbook
    participant BC5 as BC-5 导出门禁

    U->>BC1: 拖入原始账单文件
    BC1-->>BC1: DocumentImported
    U->>BC1: 涂黑/掩码并点击确认
    BC1->>BC2: DocumentRedactionConfirmed (携带 SanitizedArtifact)
    Note over BC2: 若选视觉模型，须先校验 ProviderConsentToken
    BC2->>BC3: StatementDraftExtracted (纯文本草稿 + SourceAnchor)
    BC3-->>BC3: LedgerMaterialized & ReconciliationEvaluated
    U->>BC3: 就地编辑 / 翻转借贷 / 确认重复
    BC3-->>BC3: TransactionEdited -> ReconciliationEvaluated
    U->>BC4: 运行 Playbook 1/2/3
    BC4-->>U: PlaybookCompleted (附 DataTrustBanner)
    U->>BC5: 请求导出
    alt 存在 Mismatch 且未显式强制确认
        BC5-->>U: ExportBlockedByMismatch
    else 通过门禁或提交 ForceExportAcknowledgment
        BC5-->>U: ExportArtifactGenerated
    end
```

| 领域事件 | 触发上下文 | 关键负载 | 下游响应 |
| :--- | :--- | :--- | :--- |
| `DocumentImported` | BC-1 | `document_id`, `detected_format`, `encoding` | 初始化脱敏工作台与推荐掩码规则 |
| `DocumentRedactionConfirmed` | BC-1 | `document_id`, `sanitized_artifact_id`, `sanitized_hash` | 解锁 BC-2 解析与（可选）外部视觉抽取 |
| `ExternalVisionAuthorized` | BC-6 / BC-2 | `sanitized_hash`, `provider`, `consent_token` | `EgressGuard` 允许本次脱敏帧外发 |
| `StatementDraftExtracted` | BC-2 | `job_id`, `draft`（含 `SourceAnchor`） | BC-3 物化 `StatementLedger` |
| `ReconciliationEvaluated` | BC-3 | `statement_id`, `status`, `summary_discrepancy`, `first_divergence`, `sign_flip_candidates` | 实时刷新前端三态灯、断裂行高亮与导出门禁状态 |
| `SuspectedDuplicateDetected` | BC-3 | `statement_id`, `cluster_id`, `row_ids` | UI 标记待确认，**不改变行参与计算状态** |
| `DuplicateResolvedByUser` | BC-3 | `cluster_id`, `resolution` | 若确认重复则将选定冗余行置为 `Excluded` 并重算余额 |
| `PlaybookCompleted` | BC-4 | `run_id`, `trust_banner`, `results_by_currency` | 前端渲染分析结果与信任横幅 |
| `ExportBlockedByMismatch` | BC-5 | `mismatched_statements`（含精确整数分差额） | 前端弹出强制导出风险确认弹窗 |
| `ExportArtifactGenerated` | BC-5 | `export_id`, `format`, `gate_decision` | 触发本地文件下载 |

### 4.2 不可突破的领域不变量（对应 4 条护栏）

| 编号 | 对应护栏 | 不变量名称 | 精确可验证规则 | 强制执行位置 |
| :--- | :--- | :--- | :--- | :--- |
| **INV-01** | 护栏 1：原始账单零上传 | 脱敏出口屏障（Egress Sanitization Barrier） | 任何发往外部 API / Ollama 的载荷，在 Rust 类型系统上只接受 `SanitizedArtifact`（绝不接受 `RawDocument`），且必须通过 `EgressGuard` 校验 `RedactionStatus::RedactedConfirmed` + 与 `sanitized_hash` 匹配的 `ProviderConsentToken`。 | BC-1 类型隔离 + BC-6 `EgressGuard` |
| **INV-02** | 护栏 1：原始账单零上传 | 默认纯内存零落盘（Zero-Persistence Default） | 默认模式下，所有聚合根仅驻留本地内存，不写本地数据库、不写临时明文文件；会话销毁或进程退出时清零敏感字节缓冲区。 | BC-6 `SessionStore` |
| **INV-03** | 护栏 2：AI 绝不碰数学运算 | 整数分唯一表示（Integer Minor-Unit Only） | 全领域模型与前后端 API 契约中**禁止出现 `f32`/`f64`/JS `number` 金额与余额**；单行金额为 `i64`、汇总为 `i128`（溢出检查运算），比率为 `BasisPoints(i32)`。 | Shared Kernel + API DTO Schema |
| **INV-04** | 护栏 2：AI 绝不碰数学运算 | 确定性算力权威（Deterministic Math Authority） | 视觉/分类模型只允许输出未验算的原始字符串字段、分类建议或受限分析脚本；模型输出中的任何小计/余额计算字段在 BC-2 ACL 层一律丢弃，所有对账与 Playbook 数学计算必须由 Rust 引擎完成。 | BC-2 ACL + BC-3/BC-4 引擎 |
| **INV-05** | 护栏 3：导出与分析门禁 | 诚实验证状态（Honest Verification State） | 若 `has_printed_balance_column == false` 且 `opening_balance`/`closing_balance` 缺失，`VerificationStatus` 必须恒为 `Unverifiable`（琥珀色）；状态机禁止将其转换或渲染为 `Verified`（绿灯）。 | BC-3 `ReconciliationReport` 计算器 |
| **INV-06** | 护栏 3：导出与分析门禁 | 未对平导出门禁（Export Gate Enforcement） | 当导出范围内存在任意 `StatementLedger.status == Mismatch` 时，`ExportGate` 必须拒绝常规导出；仅当请求携带 `ForceExportAcknowledgment`（含各账单差额快照）时方可执行强制导出，且产物与界面必须附带差额警告。 | BC-5 `ExportGate` |
| **INV-07** | 护栏 4：同日同金额绝不自动删除 | 启发式重复禁自动删（No Auto-Delete on Heuristic Duplicates） | 缺少唯一 `external_ref_id` 的同日同金额同方向行，系统只能标记 `SuspectedDuplicate { resolution: Pending }`，**禁止自动删除或自动设为 `Excluded`**；仅响应用户显式 `ResolveDuplicate` 命令才可变更行状态。 | BC-3 重复检测器 & 命令处理器 |
| **INV-08** | 领域完整性 | 多币种计算隔离（Multi-Currency Isolation） | 不同 `CurrencyCode` 的 `MoneyMinor` 在类型运算层禁止直接加减；多账单合并分析必须按 `CurrencyCode` 分组输出，不做隐式汇率换算。 | Shared Kernel + BC-3/BC-4 |

---

## 5. 关键设计权衡与留给第 2 / 3 步的接口约定

### 5.1 关键设计权衡（Trade-offs）

1. **金额采用「非负整数分 + 显式 `CashflowDirection`」而非单一有符号整数**
   - **理由**：个人账单对账中最高频的纠错是「翻转借贷方向（FlipDirection）」与「反号诊断（差额 = 2 × 交易额）」。方向与数值解耦能彻底消除 CSV/PDF 中负号约定不统一（如信用卡支出为正、借记卡支出为负）导致的双负号歧义；运算时由 `signed_delta()` 确定性派生有符号差值。
   - **边界条件**：遇到同方向冲销/退款（如支出列出现负值），解析层规范化为相反方向 `Inflow` 并保留 `raw_amount_text` 供原行核对。

2. **多账单合并采用「独立 `StatementLedger` 聚合 + `MergedLedgerView` 逻辑视图」而非物理合表**
   - **理由**：每张账单拥有独立的期初/期末印刷余额与逐行余额链，物理合表会破坏单账单的余额链验算与断裂点定位。逻辑视图既保证每张账单独立呈现红/绿/琥珀验证状态，又支持跨账单统一筛选、内部转账配对与 Playbook 联合分析。

3. **图像物理脱敏放在 React `<canvas>`，文本脱敏与出口防火墙放在 Rust 后端**
   - **理由**：扫描 PDF/手机截图的页眉/页脚一键遮罩与手绘涂黑需要低延迟交互，前端 `<canvas>` 直接用纯黑矩形覆盖像素并导出新 PNG，物理销毁原像素后传给 Rust 封装为 `SanitizedArtifact`；Rust `EgressGuard` 作为唯一网络出口把关，确保即使前端逻辑出错也无法将原始文件发出。

4. **默认纯内存零落盘与前端刷新的权衡**
   - **理由**：严格满足护栏 1「默认不落盘、无远程数据库」。将 `ReconciliationSession` 驻留在本地 Rust 后端内存中，既保证不落磁盘，又能避免用户误刷新 React 页面导致已编辑的对账进度丢失；用户点击「销毁会话」或退出本地后端进程时，内存缓冲区立即清零。

### 5.2 留给第 2 步（UI/UX 设计师）的领域约束约定

- **三态对账灯不可妥协**：`Verified`（绿）、`Mismatch`（红）、`Unverifiable`（琥珀，文案明确为「无法验证」，禁止使用对勾图标或绿色样式）。
- **四处显式人工确认门禁**：
  1. 第一关离开前：脱敏结果预览与「确认已脱敏」门禁；
  2. 第二关调用 BYOK/Ollama 前：明确展示即将发送的脱敏图帧与目标服务地址的显式授权弹窗；
  3. 第三关疑似重复行：行内标记「疑似重复」并提供人工「确认重复（排除）/ 标记为独立交易」操作，绝不静默折叠或删除；
  4. 导出前：若含 `Mismatch` 账单，默认禁用常规导出按钮，需二次确认弹窗展示精确差额后方可「强制导出（附差额警告）」。
- **原图/原行对照**：选中任意 `TransactionRow`（尤其是 `first_divergence` 与 `sign_flip_candidates`）时，利用 `SourceAnchor` 在侧栏高亮对应脱敏图像区域或 CSV 原始行。

### 5.3 留给第 3 步（数据结构 / ER 图 / 状态机）的契约约定

- **前后端金额 JSON 契约（BLK-01 单一真源）**：`MoneyMinor` / `MoneyTotal` 的 JSON 线格式与 `docs/03-data-er-state-machines.md` §1.2 / §1.7 完全一致，统一序列化为 `{ "amount_minor": "12345", "currency": "CNY" }`（`amount_minor` 用十进制字符串，规避 JS `Number` 精度问题）。金额对象**不携带** `scale` 字段，避免与 `CurrencyCode` 派生小数位出现双源歧义。小数位由 `bill-domain::CurrencyCode::minor_unit_scale()` 唯一决定，并通过 `ts-rs` 导出 `CurrencyCode` 与 `CURRENCY_SCALE_MAP` 常量表供前端格式化；`contract-sync-check` 强制校验该导出与 Rust 真源一致。比率统一为 `{ "bps": 3250 }`（表示 `32.50%`）。
- **第 3 步需完整展开的 4 个状态机**：
  1. `SourceDocument` 脱敏状态机（`Raw -> Redacting -> RedactedConfirmed -> Destroyed`）；
  2. `ExtractionJob` 抽取状态机（含本地确定性路径与 `ProviderConsentToken` 校验路径）；
  3. `StatementLedger` 对账验证状态机（`Unverifiable` 吸收态、`Verified <-> Mismatch` 随编辑命令实时迁移）；
  4. `DuplicateResolution` 人工裁决状态机（`Pending -> ConfirmedDuplicate | MarkedDistinct`，支持 Undo 回退至 `Pending`）。
- **第 3 步需明确的内存 ER 与并发边界**：`ReconciliationSession (1) -> (*) StatementLedger (1) -> (*) TransactionRow`，以及单会话命令串行化（保证 Undo/Redo 与 `ReconciliationReport` 快照严格一致）。
