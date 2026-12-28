# 02. 交互与用户体验设计（UI/UX）— BillBridge

- **适用仓库**：`ppmoon/bill-bridge`
- **技术栈基线**：Rust 本地后端 + React + TypeScript 前端 SPA（本地优先、默认纯内存零落盘）
- **上游基线**：严格对齐 [`01-domain-model.md`](./01-domain-model.md) 中的统一语言词汇表（Ubiquitous Language）、6 个限界上下文职责边界与 8 条不可突破领域不变量（`INV-01` ~ `INV-08`）。
- **核心设计结论**：
  1. **四段式门禁工作流**：以「本地脱敏 → 统一解析抽取 → 类 Excel 确定性对账工作台 → 本地财务分析 Playbook & 导出门禁」为主骨架，4 处高风险节点设置不可绕过的显式人工确认门禁。
  2. **三态对账灯绝不妥协**：`Verified`（绿）、`Mismatch`（红）、`Unverifiable`（琥珀）采用「颜色 + 专属图标 + 显式文案」三重编码；无印刷余额列的账单恒为 `Unverifiable`，禁止使用绿灯或对勾图标。
  3. **前端零财务真值计算**：所有金额以十进制字符串 `MoneyMinorStr` 传输与渲染，前端仅负责格式化与输入校验，一切汇总、余额链验算、反号诊断与 Playbook 统计均消费 Rust 后端返回的确定性快照。

---

## 1. 信息架构与主导航

### 1.1 整体页面框架

应用采用「固定顶栏 + 可折叠左栏 + 主画布 + 按需滑出右抽屉」的四区桌面工具布局（面向 `>= 1280px` 主力桌面视口，最小可用宽度 `1024px`）。

```text
+---------------------------------------------------------------------------------------------------+
| [顶栏 TopBar · 48px]                                                                               |
| BillBridge      | 步骤条: [1.本地脱敏] -> [2.解析抽取] -> [3.对账工作台] -> [4.分析与导出]          |
|                 | [工作区聚合灯: WorkspaceGateStatus] | [纯内存运行中] | [一键清空内存会话]         |
+-----------------------+-----------------------------------------------+---------------------------+
| [左栏 SessionSidebar] | [主画布 MainStage]                             | [右抽屉 SourceAnchorDrawer]|
| 240px (可折叠至 56px) |                                               | 360px~480px (可拖拽宽)     |
|                       |  (根据当前激活步骤渲染对应视图)                 |                           |
| + 导入新账单          |  - Step 1: 文本脱敏预览 / Canvas 涂黑画布      |  当前选中 TransactionRow  |
|                       |  - Step 2: 解析进度 / CSV列映射 / 视觉授权弹窗 |  的来源锚点对照：          |
| [视图模式]            |  - Step 3: 三态横幅 + 类Excel虚拟滚动表格      |  - PdfImageBox 脱敏图高亮 |
| ○ 合并视图            |  - Step 4: DataTrustBanner + Playbook + 导出   |  - CsvLineRef 原行上下文  |
|   MergedLedgerView    |                                               |  - ManualEntry 手工标注   |
|                       |                                               |                           |
| [当前会话账单列表]    |                                               |  [缩放] [翻页] [收起抽屉] |
| ● 招行信用卡_12月 [红]|                                               |                           |
| ● 支付宝_12月     [琥]|                                               |                           |
| ● 工行借记卡_12月 [绿]|                                               |                           |
|                       |                                               |                           |
| [待处理提醒]          |                                               |                           |
| · 2 组疑似重复待裁决  |                                               |                           |
| · 1 组内部转账待确认  |                                               |                           |
+-----------------------+-----------------------------------------------+---------------------------+
```

| 区域 | 职责与核心元素 |
| :--- | :--- |
| **顶栏 `TopBar`** | 品牌标识；四段式进度步进器（显示当前账单/会话所处阶段与门禁状态）；工作区级 `WorkspaceGateStatus` 聚合状态胶囊；「本地纯内存 · 默认零落盘」状态指示；「一键清空内存会话」危险操作按钮（需确认）。 |
| **左栏 `SessionSidebar`** | 对应领域聚合 `ReconciliationSession`（对账工作区）。顶部为「+ 导入新账单」入口；中部提供「合并视图 `MergedLedgerView`」与各独立 `StatementLedger` 列表（每项显示账单名、币种徽章、独立三态 `VerificationStatus` 指示灯、当前所处步骤）；底部汇总全工作区待人工裁决计数（`SuspectedDuplicate` 与 `InternalTransferPair`）。 |
| **主画布 `MainStage`** | 承载当前激活步骤的核心任务界面。Step 1/2 面向单个 `SourceDocument` / `ExtractionJob`；Step 3 支持单账单 `StatementLedger` 对账与多账单 `MergedLedgerView` 逻辑合并视图切换；Step 4 面向 `AnalysisScope` 选中的一张或多张账单。 |
| **右抽屉 `SourceAnchorDrawer`** | 仅在 Step 3（及 Step 4 审计回跳时）可用，默认在存在 `Mismatch` 或用户选中行时展开，可快捷键 `]` 折叠。按 `SourceAnchor` 类型渲染脱敏图像高亮框或 CSV 原始行上下文，绝不展示未脱敏的外部不可控原图。 |

### 1.2 步骤门禁规则、自由回退与重跑逻辑

系统以单份 `SourceDocument` 为粒度管理前两关状态，以 `ReconciliationSession` 为粒度聚合后两关状态。

| 阶段 | 进入前置条件（门禁） | 离开条件 | 回退与重跑行为 |
| :--- | :--- | :--- | :--- |
| **Step 1：本地脱敏** | 至少导入 1 份 `SourceDocument`（`RedactionStatus::Raw` / `Redacting`）。 | 用户完成预览并点击「确认物理脱敏」，提交 `RedactionConfirmation`，后端签发不可变 `SanitizedArtifact` 与 `sanitized_hash`（状态变为 `RedactedConfirmed`）。 | 任何时候可从 Step 2/3 返回 Step 1 重新涂黑或调整掩码规则。**重跑副作用警告**：重新确认会生成新的 `sanitized_hash`，自动作废旧 `ProviderConsentToken`，并提示用户是否用新抽取结果覆盖已有 `StatementLedger`（默认不静默覆盖手工编辑）。 |
| **Step 2：统一解析抽取** | 目标文档已处于 `RedactedConfirmed` 且持有有效 `SanitizedArtifact`。 | `ExtractionJob` 达到 `DraftReady`（产出 `ExtractedStatementDraft`）并经 Rust 物化为 `StatementLedger`（触发 `LedgerMaterialized` 与首次 `ReconciliationEvaluated`）。若选择 `VisionByok` / `VisionOllama`，须先通过显式授权弹窗签发绑定 `sanitized_hash` 的 `ProviderConsentToken`。 | 允许在 Step 2 切换解析模式重跑（如本地坐标解析效果差时切换至 BYOK/Ollama），或退回 Step 1 补涂遗漏的敏感信息。 |
| **Step 3：确定性对账工作台** | 会话中至少存在 1 张已物化的 `StatementLedger`。 | **无硬阻塞进入 Step 4**（允许在存在 `Mismatch` 或 `Unverifiable` 时进入分析预览），但状态实时透传至 `DataTrustBanner` 与 `ExportGate`。 | 随时可在 Step 3 与 Step 4 间自由切换；Step 4 中点击异常行/疑似重复/内部转账可一键定位回 Step 3 对应 `StatementLedger` 的精确行。 |
| **Step 4：Playbook 分析 & 导出门禁** | 会话中至少存在 1 张 `StatementLedger`。 | 常规导出要求所选导出范围内 `WorkspaceGateStatus != BlockedByMismatch`；若存在 `Mismatch`，常规导出按钮锁死，仅当用户在二次确认弹窗提交 `ForceExportAcknowledgment` 方可强制生成带警告头的 `ExportArtifact`。 | 弹窗内提供「返回对账工作台修复差额」主推按钮，直接跳转至首张 `Mismatch` 账单的 `first_divergence` 行。 |

### 1.3 多账单（`ReconciliationSession`）管理与状态聚合呈现

遵循 `01-domain-model.md` 的「独立 `StatementLedger` 聚合 + `MergedLedgerView` 逻辑视图」设计（不物理合表，保护每张账单独立的余额链验算）：

1. **单账单独立灯（左栏列表项）**：
   - 每张 `StatementLedger` 独立展示 `VerificationStatus`（绿 `Verified` / 红 `Mismatch` / 琥珀 `Unverifiable`）与 `CurrencyCode` 标签。
   - 若为 `Mismatch`，副标题直接显示精确差额（如 `差额 -¥128.50`）；若为 `Unverifiable`，副标题显示 `无印刷余额`。
2. **工作区聚合灯（顶栏 `WorkspaceGateStatus`）**：
   - `AllVerified`（绿）：「全部已对平（N/N）」；
   - `HasUnverifiableOnly`（琥珀）：「含无法验证账单（M 张无余额列，其余已对平）」；
   - `BlockedByMismatch`（红）：「导出已锁定 · K 张账单未对平」（点击展开未对平账单清单，支持一键跳转）。
3. **视图切换机制**：
   - 点击左栏某张账单 → 进入单账单对账视图（展示逐行余额列、`BalanceAnchors`、`first_divergence` 与 `sign_flip_candidates`）。
   - 点击左栏「合并视图 `MergedLedgerView`」→ 跨账单统一筛选、搜索、批量分类与审阅 `InternalTransferPair`；**明确隐藏逐行印刷余额链列**，并在顶部以胶囊列出各成员账单的独立三态灯与多币种分组汇总（严禁跨币种求和，落实 `INV-08`）。

---

## 2. 核心用户任务流与页面线框说明

### 2.1 端到端四段式主任务流

![BillBridge 端到端用户任务流](diagrams/02a-ui-ux-user-flow.png)

[draw.io 源文件](diagrams/02a-ui-ux-user-flow.drawio)

```mermaid
flowchart LR
    S0["导入原始文件<br/>SourceDocument"] --> S1{"格式探测<br/>DetectedFormat"}
    S1 -->|"TextPdf / Csv*"| S1T["Step 1A: 文本/CSV<br/>正则掩码与关键词预览"]
    S1 -->|"ScannedPdf / ImageScreenshot"| S1I["Step 1B: Canvas 物理涂黑<br/>页眉页脚遮罩 + 手动矩形"]
    S1T --> C1["人工门禁 1:<br/>RedactionConfirmation<br/>签发 SanitizedArtifact"]
    S1I --> C1

    C1 --> S2{"Step 2: 解析模式<br/>ExtractionMode"}
    S2 -->|"本地确定性"| S2L["DeterministicPdfCoords /<br/>DeterministicCsv (+列映射)"]
    S2 -->|"视觉模型"| C2["人工门禁 2:<br/>BYOK/Ollama 授权弹窗<br/>签发 ProviderConsentToken"]
    C2 -->|"取消/发现漏涂"| S1I
    C2 -->|"确认发送脱敏帧"| S2V["VisionByok / VisionOllama<br/>(仅输出纯文本草稿)"]

    S2L --> S3["Step 3: 确定性对账工作台<br/>StatementLedger + ReconciliationReport"]
    S2V --> S3

    S3 -->|"就地编辑 / 翻转借贷 / 合并折行"| S3
    S3 -->|"人工门禁 3: SuspectedDuplicate 裁决"| S3
    S3 --> S4["Step 4: Playbook 1/2/3 分析<br/>(强制 DataTrustBanner + 分币种)"]

    S4 --> EG{"ExportGate 检查<br/>WorkspaceGateStatus"}
    EG -->|"AllVerified / HasUnverifiableOnly"| EXP["生成 ExportArtifact<br/>本地下载"]
    EG -->|"BlockedByMismatch"| C4["人工门禁 4:<br/>未对平强制导出二次确认<br/>ForceExportAcknowledgment"]
    C4 -->|"返回修复"| S3
    C4 -->|"确认风险强制导出"| EXPW["生成带 warning_header<br/>ExportArtifact 本地下载"]
```

---

### 2.2 第一关：本地脱敏（BC-1）

#### 路径 1A：文本 PDF / CSV 自动脱敏预览与掩码清单确认

- **适用格式**：`TextPdf`、`CsvWechat`、`CsvAlipay`、`CsvBankGeneric`。
- **交互目标**：让用户在 10 秒内核对编码是否正确、敏感信息是否已全部掩码，并显式确认生成 `SanitizedArtifact`。

```text
+---------------------------------------------------------------------------------+
| Step 1 · 本地脱敏（文本模式）  文件: 支付宝账单_202612.csv  [编码: GB18030 v]    |
+-----------------------------------------+---------------------------------------+
| [脱敏规则 TextRedactionPolicy]          | [脱敏结果预览 (前 50 行 / 仅显示变更)] |
| [x] 银行卡号掩码 (命中 2 处)             | L01: 姓名：***      账号：138****9021  |
| [x] 身份证号掩码 (命中 0 处)             | L02: 导出时间：2026-12-28              |
| [x] 手机号掩码   (命中 4 处)             | ------------------------------------- |
| [自定义姓名/敏感词]                      | L12: 2026-12-01 | 星巴克 | 支出 | 38.00|
| [ 张三 x ] [ + 添加关键词 ]              | L13: 2026-12-02 | 转账-*** | ...      |
|                                         |                                       |
| [掩码命中清单 (共 7 处)]                 |  (绿色高亮显示已被掩码替换的片段，     |
| · L01 姓名 "张三" -> "***"              |   鼠标悬停可短暂对比原值，默认遮蔽)    |
| · L01 手机 "138****9021" -> "138****..." |                                       |
| · L13 摘要 "张三" -> "***"              |                                       |
+-----------------------------------------+---------------------------------------+
| [!] 原始文件仅在本地内存处理，绝不外发。    [ 取消导入 ]  [ 确认已脱敏并继续 -> ] |
+---------------------------------------------------------------------------------+
```

- **关键交互细节**：
  - 顶栏提供 `TextEncoding` 手动切换下拉（`UTF-8` / `UTF-8 BOM` / `GB18030`），当自动嗅探出现中文乱码时用户可一键切换并即时重刷预览。
  - 掩码命中清单点击某条记录时，右侧预览区自动滚动并闪烁定位到对应行。
  - 点击「确认已脱敏并继续」触发 `RedactionConfirmation`，后端冻结生成不可变 `SanitizedArtifact` 与 `sanitized_hash`。

#### 路径 1B：扫描 PDF / 手机截图 `<canvas>` 物理打码工作台

- **适用格式**：`ScannedPdf`、`ImageScreenshot`。
- **交互目标**：通过低延迟 `<canvas>` 遮罩工具物理销毁原图敏感像素（导出覆盖后的新 PNG 帧），彻底杜绝「仅 CSS 遮盖」的泄露隐患。

```text
+---------------------------------------------------------------------------------+
| Step 1 · 本地脱敏（图像物理涂黑）  文件: 招行扫描账单_12月.pdf   第 [1] / 4 页   |
+---------------------------------------------------------------------------------+
| [工具栏] [一键遮罩页眉 12%][一键遮罩页脚 8%] | [■ 矩形涂黑 (B)] [⌫ 橡皮擦 (E)]  |
|          [↶ 撤销] [↷ 重做] [应用页眉/页脚到全部页] | [ - 100% + ] [适配宽度]     |
+-------------+-------------------------------------------------------------------+
| [页面缩略图] |                                                                   |
| +---------+ |   +-----------------------------------------------------------+   |
| | Page 1* | |   |███████████████████ [HeaderPreset 已遮罩] █████████████████|   |
| | 3 处遮罩| |   +-----------------------------------------------------------+   |
| +---------+ |   | 账号: ████████████  户名: ██████  (ManualBrush 拖拽黑框)   |   |
| +---------+ |   |                                                           |   |
| | Page 2  | |   | 2026-12-01  美团外卖              -42.50      12,457.50   |   |
| | 1 处遮罩| |   | 2026-12-03  工资代发          +25,000.00      37,457.50   |   |
| +---------+ |   | ...                                                       |   |
| +---------+ |   +-----------------------------------------------------------+   |
| | Page 3  | |   |███████████████████ [FooterPreset 已遮罩] █████████████████|   |
| +---------+ |   +-----------------------------------------------------------+   |
+-------------+-------------------------------------------------------------------+
| [i] 确认后将在前端 Canvas 物理销毁被遮罩像素并生成全新 PNG，原图绝不外发。        |
|                                   [ 清空当前页遮罩 ]  [ 确认物理脱敏并继续 -> ]  |
+---------------------------------------------------------------------------------+
```

- **关键交互细节**：
  - **一键页眉/页脚遮罩**：点击「一键遮罩页眉」/「一键遮罩页脚」立即创建可上下拖拽边界的 `HeaderPreset` / `FooterPreset` 黑色实心遮罩，并支持「一键应用到全部页」（多页银行 PDF 高频痛点）。
  - **手动矩形涂黑（`ManualBrush`）**：左键拖拽绘制纯黑实心矩形（`#000000`，不透明度 `100%`）；选中已有矩形可拖拽边角微调或按 `Delete`/`Backspace` 删除；橡皮擦点击任意遮罩块移除。
  - **物理销毁确认**：点击「确认物理脱敏并继续」时，前端将每页 `<canvas>` 栅格化导出为全新 PNG 字节流上传至本地 Rust 后端，后端计算 `sanitized_hash` 并签发 `SanitizedArtifact`。若多页文档存在未检视页，底部以轻量提示标出「第 3、4 页尚未浏览，确认继续？」防止漏涂。

---

### 2.3 第二关：统一解析抽取（BC-2）

```mermaid
flowchart TD
    A["已持有 SanitizedArtifact<br/>(sanitized_hash)"] --> B{"推荐解析路径"}
    B -->|"TextPdf / Csv*"| C["默认: 本地确定性解析<br/>(零外部网络请求)"]
    C --> D{"解析结果"}
    D -->|"成功"| E["物化 StatementLedger -> Step 3"]
    D -->|"未知 CSV 表头"| F["CSV 手动列映射 UI<br/>(日期/金额/方向/余额/摘要)"]
    F --> E
    D -->|"复杂/陌生 PDF 表格失败"| G["提示切换至视觉模型"]
    B -->|"ScannedPdf / ImageScreenshot"| G
    G --> H["选择视觉模型端点<br/>VisionByok / VisionOllama"]
    H --> I["弹出显式授权确认弹窗<br/>展示脱敏帧 + 端点 + sanitized_hash"]
    I -->|"用户取消 / 退回重涂"| J["返回 Step 1 修改遮罩"]
    I -->|"用户确认授权"| K["签发一次性 ProviderConsentToken<br/>经 Rust EgressGuard 发送"]
    K --> L["产出 ExtractedStatementDraft<br/>(丢弃一切 AI 数学字段)"]
    L --> E
```

#### 路径 2A：本地确定性解析 & 未知 CSV 手动列映射
- **标准直出**：文本 PDF 与已知格式 CSV（微信/支付宝/常见银行）默认零弹窗直接进入本地确定性解析，展示简明进度条（编码解码 → 跳过前言/表尾 → 坐标聚类/列解析 → 确定性转为 `MoneyMinor`），完成后自动进入 Step 3。
- **未知 CSV 列映射面板（`CsvBankGeneric`）**：当无法自动识别表头时，主画布展示前 10 行脱敏样本表格，每列顶部提供字段下拉映射（`booking_date`、`counterparty`、`description`、`amount`、`direction` / `inflow_col` / `outflow_col`、`printed_balance`、`external_ref_id`、`忽略`），以及「跳过前 N 行前言 / 跳过后 M 行表尾」数字微调器，实时预览解析命中的首尾有效行。

#### 路径 2B：BYOK / 本地 Ollama 视觉模型显式授权确认弹窗（人工门禁 2）

严格落实 `INV-01` 与 `INV-04`：无此弹窗确认绝不签发 `ProviderConsentToken`，Rust `EgressGuard` 将拒绝一切未授权外发。

```text
+-----------------------------------------------------------------------+
|  [盾牌警告图标] 确认发送脱敏图像至外部/本地视觉模型                    [x] |
+-----------------------------------------------------------------------+
|  即将发送以下【已物理脱敏】的图像帧进行纯文本表格识别：                  |
|                                                                       |
|  +-------------+  +-------------+  +-------------+                    |
|  | [脱敏帧 P1] |  | [脱敏帧 P2] |  | [脱敏帧 P3] |  (点击可放大检视)   |
|  | ████ 已涂黑 |  | ████ 已涂黑 |  | ████ 已涂黑 |                    |
|  +-------------+  +-------------+  +-------------+                    |
|                                                                       |
|  目标服务类型:  [● BYOK 外部 API]  [○ 本地 Ollama (无外网出站)]        |
|  目标端点 URL:  https://api.example.com/v1/chat/completions           |
|  目标模型名称:  gpt-4o / qwen2.5-vl-72b                               |
|  脱敏校验指纹:  sha256: 9f8a3c12...e4b1 (与本次 SanitizedArtifact 绑定)|
|                                                                       |
|  [i] 安全说明：                                                        |
|  1. 原始未脱敏文档不会被发送，本次授权令牌仅对上述指纹生效一次。         |
|  2. 视觉模型仅提取文字与坐标，所有金额合计与余额验算均由本地 Rust 完成。 |
|                                                                       |
|  [ ] 我已检查上述脱敏预览，确认不含敏感隐私信息，授权本次发送。         |
+-----------------------------------------------------------------------+
|  [ <- 退回 Step 1 补充涂黑 ]        [ 取消 ]   [ 授权并开始视觉抽取 ]  |
+-----------------------------------------------------------------------+
```

- **门禁约束**：
  - 复选框未勾选前，「授权并开始视觉抽取」按钮处于禁用态。
  - 若选择 `VisionOllama`（本机 `127.0.0.1` / `localhost` 端点），仍保留本弹窗以保持「模型调用透明」与 `ProviderConsentToken` 契约一致，但绿色标签注明「本地回环地址 · 无外网传输」。
  - 点击「退回 Step 1 补充涂黑」直接回到当前文档的 `<canvas>` 脱敏页并保留已有遮罩。

---

### 2.4 第三关：类 Excel 确定性对账工作台（BC-3 核心域）

#### 三态对账横幅与诊断定位流

```mermaid
flowchart LR
    R["ReconciliationReport<br/>实时快照"] --> S{"VerificationStatus"}
    S -->|"Verified (绿)"| V["绿灯横幅: 账实已对平<br/>期初 + 流入 - 流出 = 期末 (差额 0.00)"]
    S -->|"Unverifiable (琥珀)"| U["琥珀横幅: 无法验证<br/>无印刷余额列，请人工抽查原行"]
    S -->|"Mismatch (红)"| M["红灯横幅: 未对平 · 差额 X<br/>展示诊断动作条"]
    M --> D1["[定位首次断裂点 DivergencePoint]<br/>滚至行 + 红色定位环 + 展开 SourceAnchor"]
    M --> D2["[反号诊断 SignFlipDiagnosis (N 处)]<br/>提示 差额 = 2 × 交易额"]
    D2 -->|"点击一键翻转"| F["发送 FlipDirection 命令 -> Rust 重算"]
    F --> R
```

#### 对账工作台主视图线框（单账单模式 + 右侧原图对照抽屉）

![BillBridge 对账工作台线框](diagrams/02b-ui-ux-workbench-wireframe.png)

[draw.io 源文件](diagrams/02b-ui-ux-workbench-wireframe.drawio)

```text
+-----------------------------------------------------------------------+---------------------------+
| [三态对账横幅 ReconciliationBanner]                                    | [SourceAnchor 原图对照]   |
| [红叉] 未对平 (Mismatch) · 差额: -¥256.00                              | 选中行: #014 (2026-12-08) |
| 期初: ¥10,000.00 | 流入: +¥25,000.00 | 流出: -¥12,340.00 | 期末: ...  | 页码: 第 2 页 / 共 4 页   |
| [诊断建议] 首次断裂点: 第 #014 行 [立即定位]                           | +-----------------------+ |
|           反号嫌疑: #014 退款 ¥128.00 (2×128=256) [一键翻转借贷]       | | ...                   | |
+-----------------------------------------------------------------------+ | 12-07 京东   -89.00   | |
| [工具栏] [搜索商户/摘要/金额...] [方向 v] [分类 v] [状态: 含疑似重复 v]| |+---------------------+| |
| [+ 插行] [合并选中折行] [批量改分类] [期初/期末锚点] | [↶ 撤销][↷ 重做]| ||12-08 退款   +128.00 || |
+-----------------------------------------------------------------------+ |+---------------------+| |
| [ ] #  | 日期       | 商户/摘要          | 方向 | 金额      | 印刷余额 | | 12-09 滴滴   -32.00   | |
|--------+------------+--------------------+------+-----------+----------| +-----------------------+ |
| [ ] 12 | 2026-12-07 | 京东商城           | 流出 |   89.00   | 22,532.00| 原始文本: "128.00 贷"     |
| [ ] 13 | 2026-12-08 | 美团外卖 [疑似重复]| 流出 |   42.50   | 22,489.50|                           |
|        |   └─ [确认重复(排除)] [标记为独立交易]  (绝不自动删除)        | [放大][适配][高亮原框]    |
| [>] 14 | 2026-12-08 | 航空退票 [断裂][反号]| 流出*|  128.00   | 22,617.50|                           |
| [ ] 15 | 2026-12-09 | 滴滴出行           | 流出 |   32.00   | 22,585.50|                           |
+--------+------------+--------------------+------+-----------+----------+---------------------------+
| 底部状态栏: 共 148 行 (已选中 0 行 · 排除 1 行) | 币种: CNY | 快捷键 [?] | [进入分析与导出 ->]      |
+---------------------------------------------------------------------------------------------------+
```

#### 核心交互细则

1. **虚拟滚动表格与就地编辑**：
   - 使用虚拟滚动承载数千行交易，表头固定，金额列与印刷余额列强制右对齐 + `tabular-nums`。
   - **改金额（`UpdateAmount`）**：双击或按 `Enter` 编辑金额单元格，仅允许输入非负十进制数字（自动按 `CurrencyCode.minor_unit_scale` 校验小数位数，如 CNY 最多 2 位、JPY 0 位），回车后以十进制整数分字符串发送至 Rust 后端，**前端不自行修改总计或余额**，等待后端返回最新 `ReconciliationReport` 后刷新。
   - **翻转借贷（`FlipDirection`）**：点击方向胶囊（`流出`/`流入`）或选中行按快捷键 `F`，立即发送 `FlipDirection` 命令。
   - **合并折行（`MergeWrappedRows`）**：勾选相邻 2+ 条因 PDF 换行被拆断的行，点击「合并选中折行」（或 `M`），预览合并后的商户/摘要文本与保留的金额/日期，确认后合并为 `RowOrigin::MergedFrom`，同时合并关联 `SourceAnchor`；支持 `Ctrl/Cmd+Z` 无损撤销。
   - **插行 / 删行 / 改余额锚点 / 改印刷余额**：支持在当前行上/下方插入手工补录行（`RowOrigin::ManualInserted`，锚点为 `ManualEntry`）；删行发送 `DeleteRow` 命令进入 `EditCommandLog` 支持撤销；点击横幅中的期初/期末金额可弹出 `SetBalanceAnchors` 轻量浮层修正 OCR 误读的期初/期末余额。印刷余额列支持就地编辑：双击单元格后发送 `UpdatePrintedBalance`（可清空为 `null`），用于修正 OCR/PDF 把某行印刷余额识别错位、但交易金额本身正确的情况；该命令与其他编辑一样进入 Undo/Redo，并由后端同步重算余额链。
   - **批量操作**：勾选多行后顶部浮现上下文操作栏，支持 `BatchSetCategory`、批量切换 `Active`/`Excluded`。
2. **首次断裂点（`DivergencePoint`）与反号诊断（`SignFlipDiagnosis`）**：
   - 断裂行左侧显示红色竖条与 `[断裂]` 标签，鼠标悬停印刷余额单元格显示 Tooltip：`期望余额 ¥22,361.50 vs 印刷余额 ¥22,617.50（差额 -¥256.00）`。
   - 反号候选行额外显示 `[反号嫌疑]` 标签与「一键翻转」快捷按钮（满足 `abs(discrepancy) == 2 * row.amount_minor`）。
3. **侧边原图/原行（`SourceAnchor`）高亮对照联动**：
   - 选中任意行（尤其是点击「定位首次断裂点」）时，右侧 `SourceAnchorDrawer` 自动跳转：
     - `PdfImageBox`：滚动至 `page_index`，按归一化万分比坐标 `[x0, y0, x1, y1]` 在脱敏 PNG 上绘制高对比高亮框并居中视口；
     - `CsvLineRef`：展示原始脱敏 CSV 的 `line_number` 及前后各 3 行等宽文本，高亮当前行；
     - `ManualEntry`：提示「此行为用户手工补录，无原始文档锚点」。
4. **疑似重复（`SuspectedDuplicate`）人工裁决（人工门禁 3，落实 `INV-07`）**：
   - 后端检测出的 `SuspectedDuplicate { resolution: Pending }` 行**保持 `Active` 参与对账计算**，行内挂载琥珀色 `[疑似重复]` 徽章，展开行内裁决条（或点击左栏待处理提醒进入「重复簇审阅过滤视图」），成组并排展示同 `cluster_id` 的所有候选行及其 `SourceAnchor`。
   - 用户必须显式点击「确认重复（排除此行）」→ 发送 `ResolveDuplicate(ConfirmedDuplicate)` 将选定冗余行置为 `Excluded`（删除线弱化显示，重算余额）；或点击「标记为独立交易」→ 发送 `ResolveDuplicate(MarkedDistinct)` 消除告警。均支持 Undo 回退至 `Pending`。
5. **内部转账（`InternalTransferPair`）确认交互**：
   - 在 `MergedLedgerView`（及 Step 4 Playbook 3）中，展示系统匹配的跨账单 `Suggested` 内部转账配对卡片（左：流出账单+行，右：流入账单+行，中：同币种同金额标识）。
   - 用户点击「确认内部转账」（`Confirmed`）或「忽略配对」（`Rejected`）；已确认配对在 Playbook 中默认勾选剔除，避免左右手互倒虚增收支。

---

### 2.5 第四关：本地财务分析 Playbook & 导出门禁（BC-4 / BC-5）

#### 顶部信任横幅（`DataTrustBanner`）与分析范围（`AnalysisScope`）

进入 Step 4 后，画布最上方**强制常驻** `DataTrustBanner`（不可关闭），准确映射 `WorkspaceGateStatus`：
- `Verified`（绿）：「数据已验证：所选账单均已通过确定性余额对账。」
- `ContainsUnverifiable`（琥珀）：「部分账单无法验证：含 N 张无印刷余额列账单（如微信/支付宝），分析结果基于已解析行计算。」
- `ForcedWithMismatch`（红）：「警告：所选范围含未对平账单（最大差额 X），当前统计结果可能存在漏行或金额偏差，建议返回对账工作台修复。」

其下方为 `AnalysisScope` 控制条：账单多选胶囊、日期区间选择器、「剔除已确认内部转账（`InternalTransferPair::Confirmed`）」开关（默认开启）、以及**多币种分组 Tab**（当所选账单含多种 `CurrencyCode` 如 `CNY` + `USD` 时，按币种独立分 Tab 展示，附注「多币种分组隔离，不做隐式汇率换算」，落实 `INV-08`）。

#### 3 个内置确定性 Playbook 交互面板线框

```text
+---------------------------------------------------------------------------------+
| [DataTrustBanner (红/琥珀/绿 强提示)]                                            |
| 范围: [全部 3 张账单 v] [2026-12-01 ~ 2026-12-31] [x] 剔除已确认内部转账          |
| 币种隔离视图: [ CNY (主力) ]  [ USD (12 笔) ]                                    |
+---------------------------------------------------------------------------------+
| [Playbook 1: 隐形订阅排查] [Playbook 2: 收支与储蓄率] [Playbook 3: 异常与内转审计]|
+---------------------------------------------------------------------------------+
| (示例当前激活: Playbook 2 · SpendingAndSavingsHealth)                            |
| +---------------+ +---------------+ +---------------+ +-----------------------+ |
| | 总流入         | | 总流出         | | 净储蓄         | | 储蓄率 (BasisPoints)  | |
| | ¥32,500.00    | | ¥14,820.50    | | +¥17,679.50   | | 54.40%                | |
| +---------------+ +---------------+ +---------------+ +-----------------------+ |
| [固定支出 vs 可选支出占比条: 固定 41.20% | 可选 58.80%]                           |
| [分类明细表 CategoryMetric (支持点击分类下钻查看对应交易行)]                      |
|  分类       | 笔数 | 金额 (MoneyTotal) | 占比 (BasisPoints)                      |
|  住房与账单 |    4 |      ¥6,100.00    | 41.16%                                  |
|  餐饮外卖   |   38 |      ¥3,240.50    | 21.86%                                  |
+---------------------------------------------------------------------------------+
| [导出区 ExportGate] 格式: [Actual Budget CSV v] [Beancount 科目映射]             |
| 状态: [红锁] 含 1 张未对平账单，常规导出已锁定    [ 修复差额 ] [ 查看差额并强制导出 ]|
+---------------------------------------------------------------------------------+
```

| Playbook 枚举（`PlaybookKind`） | 核心展示与交互设计 |
| :--- | :--- |
| **1. `RecurringSubscriptions`**（隐形订阅排查） | 表格列出 `RecurringSubscriptionItem`：归一化商户、推断周期徽章（`Weekly`/`Monthly`/`Quarterly`/`Yearly`）、单次金额 `MoneyMinor`、年化估算 `MoneyTotal`、命中次数。点击行手风琴展开所有命中 `TransactionRow` 并支持一键跳转至 Step 3 原行核对。 |
| **2. `SpendingAndSavingsHealth`**（支出结构与储蓄率体检） | 4 张 KPI 卡片（`total_inflow`、`total_outflow`、`net_savings`、`savings_rate_bps` — 当总流入为 0 时显示 `—（无流入）` 而非 NaN/报错）；`fixed_vs_discretionary_bps` 堆叠横条；`category_breakdown` 排序列表（点击分类可下钻查看明细行）。 |
| **3. `AnomalyAndTransferAudit`**（异常/重复/退款/内转审计） | 4 个子分组卡片：`anomalies`（大额/异常波动发现）、`pending_suspected_duplicates`（未裁决重复簇，支持就地或跳转 Step 3 裁决）、`refund_pairs`（消费与退款配对）、`transfer_candidates`（`InternalTransferPair` 一键确认/忽略）。 |
| *(预留)* `CustomLocalScript` | 仅在后续版本启用时展示受限本地脚本入口，UI 上明确标注「本地确定性沙箱执行」。 |

#### 导出门禁（`ExportGate`）与未对平二次确认强制导出弹窗（人工门禁 4）

- **目标格式（`ExportTargetFormat`）**：`StandardCsv`、`ActualBudgetCsv`、`FireflyIIICsv`、`Beancount`。选择 `Beancount` 时，在导出区展开 `BeancountAccountMapping` 配置抽屉（资产账户、分类到 `Expenses:*`/`Income:*` 科目映射表）。
- **三种门禁交互态**：
  1. `AllVerified` → 主按钮为绿色「导出文件（已对平）」，点击直接生成并下载 `ExportArtifact`（`AllowedVerified`）。
  2. `HasUnverifiableOnly` → 主按钮为琥珀色「导出文件（含无法验证账单）」，按钮旁明确提示「其中 M 张账单无印刷余额列，产物将附带提示说明」（`AllowedUnverifiableWithNotice`）。
  3. `BlockedByMismatch` → **常规导出按钮置灰锁定**，展示红色锁头与精确未对平账单数；提供主推按钮「返回修复差额」与次级危险按钮「查看差额并强制导出」。

```text
+-----------------------------------------------------------------------+
|  [红警报图标] 账单尚未对平 — 确认要强制导出吗？                        [x] |
+-----------------------------------------------------------------------+
|  当前导出范围内存在以下未对平（Mismatch）账单：                        |
|                                                                       |
|  · 招行信用卡_202612 (CNY)   差额: -¥256.00  (首次断裂: #014 行)       |
|                                                                       |
|  强制导出将产生以下后果：                                              |
|  1. 导出文件可能存在漏行、重复或借贷反号，直接导入记账软件将污染账本。  |
|  2. 导出文件头部/元数据将强制写入未对平差额警告（warning_header）。     |
|                                                                       |
|  [ ] 我已知晓上述精确差额风险，仍确认提交 ForceExportAcknowledgment。  |
+-----------------------------------------------------------------------+
|  [ 返回对账工作台修复差额 (推荐) ]            [ 强制导出（附差额警告） ] |
+-----------------------------------------------------------------------+
```

---

## 3. 全量交互状态矩阵

| 视图 / 场景 | 空态（Empty） | 加载态（Loading） | 成功态（Success） | 错误态（Error） | 边界态（Edge Cases） |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **会话与文件导入**<br>(`ReconciliationSession`) | 全画布居中拖放区：支持 PDF/截图/CSV，清晰列出「本地纯内存 · 原始文件零上传 · AI 不碰数学」3 条承诺。 | 嗅探文件格式与编码时显示文件名 + 轻量进度条（不可重复拖入同文件）。 | 自动进入 Step 1 脱敏视图，左栏新增文档项。 | 不支持的格式（如 `.xlsx`/加密 PDF）或损坏文件：内联红色错误卡，说明原因与建议（如先解除 PDF 密码或另存 CSV）。 | **零落盘刷新警示**：浏览器刷新时前端重连本地 Rust 内存会话并无缝恢复；若后端进程重启/断开，顶部红色横幅提示「本地内存会话已断开或清空，请重新导入」；关闭/清空会话前弹出二次确认。 |
| **Step 1 文本/CSV 脱敏**<br>(`TextRedactionPolicy`) | 无敏感词命中时，命中清单显示「未检测到预设敏感信息（仍可手动添加姓名关键词）」。 | 切换编码或新增关键词重新扫描时，预览区局部骨架屏/微调态。 | 绿色高亮所有掩码位置，点击确认后签发 `SanitizedArtifact` 并解锁 Step 2。 | 编码解码全部失败：提示手动指定编码或检查文件是否非纯文本。 | **超大 CSV 文件（>10MB / 5000+ 行）**：预览区采用虚拟滚动 + 默认仅高亮前 200 行与全部命中行，提供「仅看掩码命中行」过滤开关避免卡顿。 |
| **Step 1 图像 Canvas 涂黑**<br>(`PageFrame` / `RedactionRegion`) | 尚未绘制遮罩时，画布顶部浮现引导条：「建议先点击一键遮罩页眉/页脚，再涂黑卡号与姓名」。 | 多页扫描 PDF 光栅化渲染或确认导出 PNG 帧时，展示逐页进度（`正在物理销毁并生成脱敏帧 2/6`）。 | 物理覆盖像素并上传本地 Rust 成功，进入 Step 2。 | Canvas 内存超限或单页分辨率过大：自动提示降采样比例或分拆 PDF。 | **多页漏检防护**：存在未浏览页面时弹窗二次提醒；支持缩放 25%~400% 与空格+拖拽平移，适配超长手机滚动长截图。 |
| **Step 2 解析与视觉授权**<br>(`ExtractionJob` / `ProviderConsentToken`) | 待触发状态：显示推荐解析引擎与「开始解析」按钮。 | 展示阶段进度（本地解析 / 等待视觉模型响应），提供「取消任务」按钮；取消后不写入脏数据。 | `DraftReady` → 自动物化为 `StatementLedger` 并跳转 Step 3。 | **本地/外部模型异常**：BYOK 401/429/超时、Ollama 未启动（连接拒绝）、或返回非合法 JSON Schema → 清晰区分错误类型，提供「重试」「切换本地 Ollama/BYOK」「检查端点配置」按钮，绝不静默降级或捏造数字。 | **未知 CSV 表头**：自动切入列映射 UI；**视觉模型返回带数学小计**：前端提示「已丢弃模型估算小计，正由本地 Rust 引擎确定性重算」。 |
| **Step 3 对账工作台**<br>(`StatementLedger` / `MergedLedgerView`) | 筛选结果为空时展示「当前筛选条件下无交易行」+「重置筛选」按钮；整表无行时提示手动插行或返回重跑解析。 | 单行编辑/翻转借贷提交命令后，对应行显示微弱脉冲态（<100ms），横幅显示「重算中…」。 | 实时刷新 `ReconciliationReport`、三态灯、断裂行与 Undo/Redo 栈状态。 | 金额输入非法（负数、字母、超出币种小数位）→ 单元格红框 + 气泡提示，禁止提交；后端命令校验失败 → 回滚单元格草稿并 Toast 提示。 | **海量行（5000+ 行）**：虚拟滚动保持 60fps；**无余额列 `Unverifiable`**：隐藏断裂点诊断，固定琥珀横幅；**未对平 `Mismatch`**：顶栏与横幅双红灯；**跨页折行**：支持跨页勾选相邻两行合并，合并后 `SourceAnchorDrawer` 可切换查看两个原锚点。 |
| **右侧原图对照抽屉**<br>(`SourceAnchorDrawer`) | 未选中行时显示「点击左侧任意交易行，在此对照脱敏原图或 CSV 原始行」。 | 切换页码加载脱敏 PNG 时展示页框占位骨架。 | 自动居中高亮 `PdfImageBox` 坐标框或 `CsvLineRef` 原始行。 | 锚点坐标越界或脱敏帧不可用时，回退显示整页脱敏图并提示「未能精确定位行框」。 | **`ManualEntry` 行**：显示中性说明卡；**合并折行（`MergedFrom`）**：提供锚点切换胶囊（`锚点 1 / 锚点 2`）。 |
| **Step 4 Playbook 分析**<br>(`PlaybookRun`) | 某 Playbook 无命中项（如无订阅、无异常、无内转）→ 展示清晰正向空态（「未发现周期性订阅」）。 | 切换 `AnalysisScope` 重算时，KPI 与列表区展示轻量骨架屏。 | 按 `CurrencyCode` 分组展示确定性结果，顶部强制挂 `DataTrustBanner`。 | `AnalysisScope` 未勾选任何账单时禁用计算并引导勾选；脚本沙箱异常（预留）展示隔离错误日志。 | **多币种共存**：强制分 Tab 隔离展示，严禁合并总计；**零流入账单**：`savings_rate_bps` 为 `null` 时显示 `—` 并说明「当期无流入」。 |
| **Step 4 导出门禁**<br>(`ExportGate` / `ExportArtifact`) | 未选择导出账单时禁用导出区。 | 渲染目标格式字节流时按钮显示旋转加载态。 | 触发浏览器本地文件下载，展示成功 Toast（含文件名与是否附带警告头）。 | Beancount 必填科目映射缺失 → 内联标红对应分类行；后端门禁拒绝（`ExportBlockedByMismatch`）→ 自动唤起二次确认强制导出弹窗。 | **未对平强制导出**：弹窗内逐条列出精确 `MoneyTotal` 差额；下载后界面保留「本次为带差额强制导出」审计提示条。 |

---

## 4. 设计系统与 React + TypeScript 前端组件契约

### 4.1 设计原则与 Design Tokens

- **视觉定位**：克制、高信息密度、审计级工具感（减少装饰性渐变与大圆角卡片，突出表格线条、等宽数字与状态信号）。
- **数字排版铁律**：所有金额（`MoneyMinor`/`MoneyTotal`）、比率（`BasisPoints`）、日期（`LocalDate`）、行号强制使用 `font-variant-numeric: tabular-nums; font-feature-settings: "tnum" 1;`，金额与余额列统一右对齐。

| Token 分类 | Token 名 | 推荐值 | 用途与无障碍约束 |
| :--- | :--- | :--- | :--- |
| **字体** | `--font-sans` | `"Inter", "PingFang SC", "Microsoft YaHei", system-ui, sans-serif` | 正文、导航、表单标签 |
| **等宽数字** | `--font-mono` | `"JetBrains Mono", "SFMono-Regular", ui-monospace, monospace` | 金额、余额、差额、CSV 原行、`sanitized_hash` |
| **三态色 · Verified** | `--status-verified-fg / bg / border` | `#15803D` / `#DCFCE7` / `#86EFAC` | 绿灯 + 实心对勾图标 + 「已对平」 |
| **三态色 · Mismatch** | `--status-mismatch-fg / bg / border` | `#B91C1C` / `#FEE2E2` / `#FCA5A5` | 红灯 + 叉号/警报图标 + 「未对平」 |
| **三态色 · Unverifiable** | `--status-unverifiable-fg / bg / border` | `#B45309` / `#FEF3C7` / `#FCD34D` | 琥珀灯 + 信息盾牌/问号图标（**严禁对勾**）+ 「无法验证」 |
| **现金流方向** | `--cashflow-inflow` / `--cashflow-outflow` | `#0F766E`（青绿，前缀 `+`）/ `#1E293B`（深炭灰，前缀 `-`） | 避免与红绿对账验证灯混淆；方向由文字胶囊 + 符号双重表达 |
| **表面与边框** | `--bg-canvas` / `--bg-surface` / `--border-subtle` | `#F8FAFC` / `#FFFFFF` / `#E2E8F0` | 表格斑马纹 `#F8FAFC`，选中行 `#EFF6FF` + 左边界 `2px solid #2563EB` |
| **紧凑间距** | `--row-height-grid` / `--radius-sm` | `36px`（表格标准行高） / `6px` | 保证 1080p 屏幕单屏可见 18~22 行交易 |

> **色觉无障碍（WCAG AA）**：所有状态灯与方向徽章对比度均 `>= 4.5:1`，且任何状态均不得仅靠颜色区分，必须同时具备「专属形状图标 + 明确中文标签」。

---

### 4.2 核心组件树

```text
AppShell
├── TopBar
│   ├── WorkflowStepper (Step 1..4 + 门禁状态)
│   ├── WorkspaceGatePill (WorkspaceGateStatus 聚合灯)
│   └── EphemeralSessionControl (内存运行指示 + 一键清空会话确认)
├── SessionSidebar (ReconciliationSession 管理)
│   ├── ImportDropzoneTrigger
│   ├── MergedViewNavItem (MergedLedgerView)
│   ├── StatementListItem[] (单账单独立三态灯 + CurrencyCode)
│   └── PendingReviewBadges (SuspectedDuplicate / InternalTransferPair 计数)
├── MainStage
│   ├── [Step 1] RedactionStage
│   │   ├── TextRedactionPreview (编码切换 + TextRedactionPolicy + 命中清单)
│   │   └── RedactionCanvasStage (PageFrame 缩略图 + Canvas 物理涂黑 + 一键页眉页脚)
│   ├── [Step 2] ExtractionStage
│   │   ├── ExtractionProgressPanel
│   │   ├── CsvColumnMapper (未知 CSV 手动列映射)
│   │   └── VisionConsentModal (BYOK/Ollama 显式授权 + ProviderConsentToken)
│   ├── [Step 3] ReconciliationWorkbench
│   │   ├── ReconciliationBanner (三态横幅 + DivergencePoint + SignFlipDiagnosis 快捷条)
│   │   ├── LedgerToolbar (搜索/筛选/批量操作/Undo-Redo/余额锚点编辑)
│   │   ├── LedgerGrid (虚拟滚动类 Excel 表格 + 行内编辑 + SuspectedDuplicate 裁决条)
│   │   └── InternalTransferReviewBar (仅 MergedLedgerView 显示)
│   └── [Step 4] AnalyticsAndExportStage
│       ├── DataTrustBanner (强制常驻)
│       ├── AnalysisScopeBar (账单/日期/内转剔除/多币种 Tab)
│       ├── PlaybookTabs (Playbook 1 / 2 / 3 独立面板)
│       └── ExportGatePanel + ForceExportConfirmModal (ExportGate + ForceExportAcknowledgment)
└── SourceAnchorDrawer (可拖拽宽度对照抽屉: PdfImageBox / CsvLineRef / ManualEntry)
```

---

### 4.3 前后端状态边界与 TypeScript 组件契约

#### 前端本地 UI 状态 vs Rust 后端真值状态边界

| 归属层 | 包含状态 | 约束说明 |
| :--- | :--- | :--- |
| **Rust 后端真值状态**<br>（Single Source of Truth） | `ReconciliationSession`、`SourceDocument`、`SanitizedArtifact`、`ExtractionJob`、`StatementLedger`、`TransactionRow[]`、`BalanceAnchors`、`ReconciliationReport`、`EditCommandLog`（Undo/Redo 栈）、`InternalTransferPair[]`、`WorkspaceGateStatus`、`PlaybookRun`、`ExportGate` 校验结果 | 前端只读消费后端快照；任何数据变更均通过确定性 Command API 提交，前端绝不本地重算余额链、总计、差额或储蓄率（`INV-03`, `INV-04`）。 |
| **React 前端本地 UI 状态**<br>（Ephemeral UI State） | 当前激活步骤与账单 ID、表格选中行/勾选集合、聚焦单元格坐标、单元格正在输入中的未提交草稿字符串、虚拟滚动偏移、前端筛选/排序视图参数、`<canvas>` 缩放比例/当前画笔工具（涂黑/橡皮擦）、`SourceAnchorDrawer` 展开/宽度、授权/强制导出弹窗的勾选态 | 仅控制呈现与交互，不持久化、不作为财务真值依据；后端快照更新时自动 reconcile 选中行。 |

#### 共享 DTO 与关键组件 Props（TypeScript）

```ts
// === Shared Kernel 前端类型契约（严禁使用 JS number 表示金额） ===

/** 十进制整数分字符串，如 "12345" 表示 ¥123.45，"-25600" 表示 -¥256.00 */
export type MoneyMinorStr = string & { readonly __brand: 'MoneyMinorStr' };

export type CurrencyCode = string; // ISO 4217: "CNY" | "USD" | "HKD" | "JPY" | ...

export interface MoneyMinorDto {
  amount_minor: MoneyMinorStr; // 非负整数字符串
  currency: CurrencyCode;
  // 不含 scale：小数位只从 ts-rs 导出的 CURRENCY_SCALE_MAP[currency] 读取
}

export interface MoneyTotalDto {
  amount_minor: MoneyMinorStr; // 可带负号的 i128 十进制字符串
  currency: CurrencyCode;
  // 不含 scale：与 MoneyMinorDto 使用同一 CurrencyCode 真源
}

/** 由 bill-domain 经 ts-rs 导出，禁止前端手写第二份币种小数位表 */
export declare const CURRENCY_SCALE_MAP: Record<CurrencyCode, number>;

export interface BasisPointsDto {
  bps: number; // 整数万分比，10000 = 100.00%
}

export type CashflowDirection = 'Inflow' | 'Outflow';
export type VerificationStatus = 'Verified' | 'Mismatch' | 'Unverifiable';
export type DataTrustBannerState = 'Verified' | 'ContainsUnverifiable' | 'ForcedWithMismatch';

export type SourceAnchorDto =
  | { kind: 'PdfImageBox'; page_index: number; bbox_norm: [number, number, number, number] }
  | { kind: 'CsvLineRef'; line_number: number; raw_line_preview: string; context_lines?: string[] }
  | { kind: 'ManualEntry' };

export type DuplicateFlagDto =
  | { kind: 'None' }
  | { kind: 'ExactRefDuplicate'; ref_id: string }
  | {
      kind: 'SuspectedDuplicate';
      cluster_id: string;
      resolution: 'Pending' | 'ConfirmedDuplicate' | 'MarkedDistinct';
    };

export interface TransactionRowDto {
  transaction_id: string;
  statement_id: string;
  sequence_no: number;
  booking_date: string; // YYYY-MM-DD
  counterparty: string;
  description: string;
  amount: MoneyMinorDto;
  direction: CashflowDirection;
  printed_balance: MoneyMinorDto | null;
  category: string;
  audit_status: 'Active' | 'Excluded';
  origin: 'Extracted' | 'ManualInserted' | 'MergedFrom';
  duplicate_flag: DuplicateFlagDto;
  source_anchor: SourceAnchorDto;
}

export interface ReconciliationReportDto {
  status: VerificationStatus;
  inflow_total: MoneyTotalDto;
  outflow_total: MoneyTotalDto;
  expected_closing_balance: MoneyTotalDto | null;
  summary_discrepancy: MoneyTotalDto | null;
  first_divergence: {
    transaction_id: string;
    sequence_no: number;
    expected_balance: MoneyTotalDto;
    printed_balance: MoneyMinorDto;
    discrepancy: MoneyTotalDto;
  } | null;
  sign_flip_candidates: Array<{
    transaction_id: string;
    sequence_no: number;
    amount: MoneyMinorDto;
    current_direction: CashflowDirection;
  }>;
}

// === 关键组件 Props ===

export interface RedactionCanvasStageProps {
  documentId: string;
  pages: Array<{ pageIndex: number; widthPx: number; heightPx: number; previewUrl: string }>;
  onConfirmSanitizedFrames: (sanitizedPngFrames: Blob[]) => Promise<void>;
  onCancel: () => void;
}

export interface VisionConsentModalProps {
  open: boolean;
  sanitizedHash: string;
  sanitizedFrameThumbnails: string[]; // 已脱敏 PNG 预览 URL
  providerKind: 'VisionByok' | 'VisionOllama';
  endpointUrl: string;
  modelName: string;
  onAuthorize: (sanitizedHash: string) => Promise<void>; // 触发签发 ProviderConsentToken
  onBackToRedaction: () => void;
  onCancel: () => void;
}

export interface ReconciliationBannerProps {
  report: ReconciliationReportDto;
  openingBalance: MoneyMinorDto | null;
  closingBalance: MoneyMinorDto | null;
  onJumpToDivergence: (transactionId: string) => void;
  onQuickFlipDirection: (transactionId: string) => Promise<void>;
  onEditBalanceAnchors: () => void;
}

export interface LedgerGridProps {
  mode: 'SingleStatement' | 'MergedLedgerView';
  rows: TransactionRowDto[];
  report: ReconciliationReportDto | null; // MergedLedgerView 下为 null
  activeRowId: string | null;
  selectedRowIds: ReadonlySet<string>;
  onSelectRow: (rowId: string) => void;
  onToggleRowSelection: (rowId: string) => void;
  onUpdateAmount: (rowId: string, newAmountMinor: MoneyMinorStr) => Promise<void>;
  onFlipDirection: (rowId: string) => Promise<void>;
  onEditText: (rowId: string, patch: { counterparty?: string; description?: string; category?: string }) => Promise<void>;
  onMergeWrappedRows: (rowIds: string[]) => Promise<void>;
  onResolveDuplicate: (clusterId: string, rowId: string, resolution: 'ConfirmedDuplicate' | 'MarkedDistinct') => Promise<void>;
}

export interface SourceAnchorDrawerProps {
  open: boolean;
  activeRow: TransactionRowDto | null;
  sanitizedPageImageUrls: Record<number, string>; // 仅展示脱敏后帧
  onClose: () => void;
}

export interface PlaybookPanelProps {
  activeKind: "RecurringSubscriptions" | "SpendingAndSavingsHealth" | "AnomalyAndTransferAudit";
  trustBanner: DataTrustBannerState;
  currencies: CurrencyCode[];
  activeCurrency: CurrencyCode;
  onSelectCurrency: (currency: CurrencyCode) => void;
  onJumpToRow: (statementId: string, transactionId: string) => void;
  onResolveTransferPair: (pairId: string, status: "Confirmed" | "Rejected") => Promise<void>;
}

export interface ExportGateModalProps {
  open: boolean;
  mismatchedStatements: Array<{
    statementId: string;
    displayName: string;
    discrepancy: MoneyTotalDto;
    firstDivergenceSeqNo: number | null;
  }>;
  onReturnToFix: (firstStatementId: string) => void;
  onConfirmForceExport: (ackPayload: {
    acknowledgedDiscrepancies: Array<{ statementId: string; discrepancy: MoneyTotalDto }>;
  }) => Promise<void>;
  onCancel: () => void;
}
```

---

### 4.4 键盘导航、类 Excel 快捷键与无障碍（a11y）规范

#### 快捷键清单

| 作用域 | 快捷键 | 动作 |
| :--- | :--- | :--- |
| **Step 1 图像脱敏** | `B` / `E` | 切换「矩形涂黑 `ManualBrush`」/「橡皮擦」 |
| **Step 1 图像脱敏** | `PageUp` / `PageDown` | 上一页 / 下一页 |
| **Step 1 图像脱敏** | `Ctrl/Cmd + Z` / `Ctrl/Cmd + Shift + Z` | 撤销 / 重做遮罩绘制 |
| **Step 3 对账工作台** | `↑` `↓` `←` `→` / `Tab` / `Shift+Tab` | 类 Excel 单元格焦点移动 |
| **Step 3 对账工作台** | `Enter` / `F2` / `Esc` | 进入单元格就地编辑 / 确认提交 / 取消编辑 |
| **Step 3 对账工作台** | `F` | 快速翻转当前行借贷方向（`FlipDirection`） |
| **Step 3 对账工作台** | `M` | 合并已勾选的相邻折行（`MergeWrappedRows`） |
| **Step 3 对账工作台** | `G` | 一键跳转至首次断裂点 `DivergencePoint` |
| **Step 3 对账工作台** | `]` | 展开 / 收起右侧 `SourceAnchorDrawer` |
| **Step 3 对账工作台** | `Ctrl/Cmd + Z` / `Ctrl/Cmd + Shift + Z` | 触发后端 `EditCommandLog` Undo / Redo |
| **全局** | `/` 或 `Ctrl/Cmd + K` | 聚焦当前视图搜索框 |
| **全局** | `?` | 打开快捷键速查浮层 |

#### 无障碍（a11y）实现要求

1. **语义角色与键盘可达**：`LedgerGrid` 使用 ARIA `role="grid"`、`role="row"`、`role="gridcell"` 及 roving `tabIndex`，确保纯键盘即可完成导入后的全流程对账与导出。
2. **实时状态播报**：`ReconciliationBanner` 与 `WorkspaceGatePill` 配置 `aria-live="polite"`（`Mismatch` 阻断导出时弹窗使用 `role="alertdialog"`），每次编辑命令重算完成后自动向读屏软件播报最新验证状态与精确差额。
3. **弹窗焦点管理**：`VisionConsentModal`、`ForceExportConfirmModal` 与「清空会话确认」弹窗必须启用 Focus Trap，打开时焦点落在安全选项或复选框说明处，按 `Esc` 安全取消且关闭后焦点准确归还触发按钮。
4. **防误触与可逆性**：所有高风险确认按钮（授权外发脱敏帧、强制导出未对平账单、一键清空内存会话）均采用「显式勾选确认 + 非默认回车触发」防误操作设计；工作台内的一切交易行编辑与重复裁决均接入后端 Undo/Redo 栈。
