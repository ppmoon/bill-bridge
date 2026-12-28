# 04. 系统架构与模块边界（System Architecture & Module Boundaries）— BillBridge

- **适用仓库**：`ppmoon/bill-bridge`
- **上游基线**：`docs/01-domain-model.md`、`docs/03-data-er-state-machines.md`
- **技术栈**：Rust 本地后端（Cargo Workspace + Axum）+ React + TypeScript 前端 SPA（Vite）
- **核心架构原则**：本地优先、默认零落盘、前后端职责单向隔离、编译期 + 运行期双保险防泄密、全链路零浮点金额。

---

## 1. 总体架构图与部署形态

### 1.1 系统总体架构与信任边界

![BillBridge 系统总体架构与信任边界](diagrams/04-system-architecture.png)

[draw.io 源文件](diagrams/04-system-architecture.drawio)

```mermaid
flowchart TB
    subgraph HOST["用户本机（Local Machine — 唯一数据信任边界）"]
        subgraph BROWSER["浏览器本地沙箱（React + TypeScript SPA）"]
            SPA_UI["工作台 UI<br/>(虚拟滚动表 · Playbook 图表 · 门禁弹窗)"]
            SPA_CANVAS["物理脱敏引擎<br/>(PDF.js 本地 Worker + HTML5 Canvas 像素涂黑)"]
            SPA_API["Typed API Client<br/>(Zod 校验 · X-BillBridge-Token · 409 重同步)"]
        end

        subgraph RUST_PROC["Rust 本地后端进程（仅绑定 127.0.0.1，纯内存零落盘）"]
            SRV["bill-server (Axum)<br/>Host/Origin/Token 防护 · 静态 SPA 托管 · REST API"]
            RT["bill-runtime<br/>SessionStore(RAM + ZeroizeOnDrop) · EgressGuard"]
            RED["bill-redaction<br/>编码探测 · 文本掩码 · PNG 元数据剥离"]
            PAR["bill-parser<br/>PDF 坐标解析 · CSV 解析 · 视觉 ACL 适配"]
            DOM["bill-domain [纯内存零 I/O]<br/>聚合 · 状态机 · 整数分对账引擎 · Undo/Redo"]
            PB["bill-playbook [纯内存零 I/O]<br/>Playbook 1/2/3 · 受限本地脚本扩展点"]
            EXP["bill-export [纯内存零 I/O]<br/>ExportGate 门禁 · Actual/Firefly/Beancount/CSV"]
        end

        OLLAMA["本地 Ollama（可选）<br/>127.0.0.1:11434"]
    end

    BYOK["外部 BYOK 视觉/分类模型（可选）<br/>仅在用户显式授权后发送 SanitizedArtifact"]

    SPA_UI --> SPA_API
    SPA_CANVAS -->|"导出已物理涂黑 PNG 字节"| SPA_API
    SPA_API <-->|"HTTP over 127.0.0.1<br/>Cache-Control: no-store"| SRV

    SRV --> RT
    SRV --> RED
    SRV --> PAR
    SRV --> DOM
    SRV --> PB
    SRV --> EXP

    PAR -.->|"VisionClientPort trait<br/>(仅接收 SanitizedArtifact + ConsentToken)"| RT
    RT -.->|"EgressGuard 校验放行"| OLLAMA
    RT -.->|"EgressGuard 校验放行"| BYOK
```

### 1.2 部署与运行形态

| 运行形态 | 说明 | 隐私与零落盘保障 |
| :--- | :--- | :--- |
| **本地单二进制（默认推荐）** | `bill-server` 单一 Rust 二进制内置打包后的 React 静态资源（`rust-embed`），启动时监听 `127.0.0.1:<port>` 并自动生成一次性 256-bit 会话令牌，浏览器直接访问本机地址。 | 无数据库文件、无磁盘缓存、进程退出即彻底释放并清零内存。 |
| **本地开发模式** | Rust `bill-server` 监听 `127.0.0.1:38421`，Vite dev server 监听 `127.0.0.1:5173` 并将 `/api/v1/*` 反向代理至后端。 | 与生产一致的 API 契约与 Token 校验。 |
| **本地 Docker Compose（可选）** | 单容器或双容器部署，端口强制映射 `127.0.0.1:38421:38421`，容器配置 `read_only: true`、无持久化 Volume 挂载。 | 容器文件系统只读，物理杜绝意外写盘。 |

---

## 2. Rust 后端 Crate / Module 边界设计（Cargo Workspace）

### 2.1 Workspace 目录结构

```text
backend/
├── Cargo.toml                 # Workspace 根配置，统一 lints 与依赖版本
└── crates/
    ├── bill-domain/           # 核心领域层：零 I/O、零网络、零浮点
    ├── bill-redaction/        # BC-1：编码探测、文本掩码、PNG 脱敏与元数据剥离
    ├── bill-parser/           # BC-2：PDF 坐标表抽取、CSV 解析、视觉模型 ACL
    ├── bill-playbook/         # BC-4：3 个确定性财务分析 Playbook + 脚本沙箱端口
    ├── bill-export/           # BC-5：ExportGate 门禁与多格式确定性渲染器
    ├── bill-runtime/          # BC-6：纯内存 SessionStore、EgressGuard、Zeroize 生命周期
    └── bill-server/           # 接入层：Axum HTTP API、安全中间件、DTO 映射、SPA 托管
```

### 2.2 Crate 依赖方向（严格无环 DAG）

```mermaid
flowchart BT
    DOM["bill-domain<br/>(零 I/O · 禁止浮点)"]

    RED["bill-redaction"] --> DOM
    PAR["bill-parser"] --> DOM
    PB["bill-playbook"] --> DOM
    EXP["bill-export"] --> DOM

    RT["bill-runtime<br/>(唯一允许依赖 reqwest)"] --> DOM
    RT --> PAR

    SRV["bill-server<br/>(Axum 接入层)"] --> DOM
    SRV --> RED
    SRV --> PAR
    SRV --> PB
    SRV --> EXP
    SRV --> RT
```

### 2.3 各 Crate 职责边界与硬约束

| Crate | 核心职责 | 严禁越界的行为（CI 强制检查） |
| :--- | :--- | :--- |
| **`bill-domain`** | Shared Kernel（`MoneyMinor`/`MoneyTotal`/`CurrencyCode`/`BasisPoints`/`SourceAnchor`）、全部核心聚合与状态机、确定性对账验算引擎（汇总 + 逐行余额链 + 反号诊断）、启发式重复检测、单账单 `LedgerCommand` + `LedgerInversePatch` 事务模型。 | `#![deny(clippy::float_arithmetic)]`；禁止依赖任何 I/O、文件系统、网络、HTTP 或 async runtime crate（如 `tokio`/`reqwest`/`std::fs`）。 |
| **`bill-redaction`** | 文件类型魔数嗅探、UTF-8/BOM/GB18030 解码（`encoding_rs`）、文本/CSV 正则与关键词掩码、前端上传的脱敏 PNG 校验与 EXIF/`tEXt`/`iTXt`/`zTXt` 元数据块剥离、签发不可变 `SanitizedArtifact` 与 `sanitized_hash`。 | 禁止对外发起网络请求；`RawDocumentBytes` 仅在本 crate 内构造并持有 `ZeroizeOnDrop`，不实现 `Serialize`。 |
| **`bill-parser`** | 确定性文本 PDF 坐标聚类表抽取、CSV 解析器（内置微信/支付宝/常见银行模板 + 通用列映射 + 跳过前言与汇总尾行）、视觉模型 Prompt 构造与严格 JSON Schema ACL 校验（丢弃一切 AI 输出的计算/汇总字段）。 | **禁止直接依赖 `reqwest` 或打开 socket**；外部视觉调用通过 `VisionClientPort` trait 依赖倒置，由 `bill-runtime` 注入受 `EgressGuard` 保护的实现。 |
| **`bill-playbook`** | Playbook 1（隐形订阅与周期扣费）、Playbook 2（支出结构/固定与弹性/储蓄率）、Playbook 3（异常/疑似重复/退款冲销/内部转账审计）；定义 `LocalPlaybookScriptPort` 扩展接口供后续受限本地脚本沙箱接入。 | `#![deny(clippy::float_arithmetic)]`；只读消费 `StatementLedger` 快照，禁止修改账单状态，禁止网络/磁盘 I/O。 |
| **`bill-export`** | `ExportGate` 门禁强校验（INV-06）；将整数分确定性渲染为 `StandardCsv`、`ActualBudgetCsv`（及可选 OFX 预留）、`FireflyIiiCsv`、`Beancount`（含余额断言与差额警告头注释）。 | 禁止绕过 `ExportGate` 直接调用渲染器（渲染器方法为 `pub(crate)`，仅通过 `export_with_gate()` 暴露）。 |
| **`bill-runtime`** | 纯内存 `SessionStore`（每会话独立 `Arc<Mutex<SessionRuntime>>` + 空闲 TTL 自动清理零化）、`ProviderConsentToken` 签发与一次性消费校验、`EgressGuard`（实现 `VisionClientPort`）。 | Workspace 中**唯一允许依赖 `reqwest`** 的 crate；`EgressGuard` 签名只接受 `&SanitizedArtifact` 与 `&mut ProviderConsentToken`，编译期无法传入 `RawDocumentBytes`。令牌消费必须在 `SessionRuntime` 互斥锁内原子完成：校验 `!consumed && now < expires_at && hash_eq` 后立即置 `consumed = true`，再释放锁发起网络 I/O。 |
| **`bill-server`** | Axum 路由、仅监听 `127.0.0.1`、Host/Origin/Token 安全中间件、请求体大小上限、HTTP DTO 转换与统一错误码映射、静态 React SPA 托管。 | 禁止在 Handler 中编写任何财务计算或状态机判断逻辑，所有业务决策下沉至 `bill-domain` / `bill-export`。 |

---

## 3. React + TypeScript 前端 SPA 模块边界

### 3.1 前端目录结构（Feature-Sliced）

```text
frontend/src/
├── app/                       # 路由、全局 ErrorBoundary、会话心跳与「清空内存」顶栏
├── shared/
│   ├── types/                 # 与 Rust 1:1 对齐的 DTO 类型定义（DecimalIntString 等）
│   ├── format/                # 纯展示格式化：formatMoneyMinor / formatBps（基于 BigInt 字符串切片，禁运算）
│   ├── api/                   # 唯一 HTTP 客户端（自动注入 X-BillBridge-Token、Zod 校验、409 重同步）
│   └── ui/                    # 基础无业务组件（三态验证灯 VerificationBadge、确认弹窗等）
└── features/
    ├── redaction/             # 第一关：本地 PDF.js Worker 渲染、<canvas> 涂黑/页眉页脚遮罩、脱敏确认门禁
    ├── extraction/            # 第二关：本地解析触发、CSV 未知模板列映射、BYOK/Ollama 显式授权弹窗
    ├── workbench/             # 第三关：虚拟滚动类 Excel 表格、就地编辑/Undo/Redo、原图 SourceAnchor 对照、重复裁决、多账单合并与内转配对
    ├── playbooks/             # 第四关：Playbook 1/2/3 报表视图 + 强制展示的 DataTrustBanner
    └── export/                # 导出：格式选择、Beancount 科目映射、未对平强制导出二次确认弹窗
```

### 3.2 前端硬性架构约束

1. **禁止前端做财务运算**：
   - `shared/format` 仅允许使用 `BigInt` 与字符串切片将 `"12345"` 格式化为 `"123.45"`；
   - 表格页脚汇总、期初期末差额、储蓄率、占比**一律直接渲染 Rust 返回的 `ReconciliationReportDto` / `PlaybookRunDto`**，前端严禁对 `rows` 做 `reduce` 求和。
   - 通过 ESLint 自定义规则禁止在 `features/` 中对 `amount_minor` 调用 `Number()` / `parseFloat()`。
2. **纯本地静态资源，零外部 CDN**：
   - `pdfjs-dist` Worker、字体与图标全部打入本地 bundle，浏览器在完全断网状态下仍可完成第一关至第四关（除显式选择远程 BYOK 外）。
3. **图像物理销毁闭环**：
   - `features/redaction` 在 `<canvas>` 上将用户框选的页眉/页脚/涂黑区域直接用纯黑像素（`#000000`, `alpha = 1`）栅格化覆盖到离屏画布，调用 `canvas.toBlob("image/png")` 导出新像素帧上传给 Rust `bill-redaction`，**不发送原始未遮罩图 + 坐标叠加层**，确保原像素在物理层面不可恢复。

---

## 4. 前后端 HTTP API 契约总览

基础路径：`/api/v1`，所有请求必须携带 `X-BillBridge-Token` 请求头，所有响应固定返回 `Cache-Control: no-store, no-cache`。

### 4.1 核心端点清单

| 模块 | Method & Path | 用途 | 关键请求/响应约定 |
| :--- | :--- | :--- | :--- |
| **会话** | `POST /sessions` | 创建纯内存对账会话 | 返回 `{ session_id, session_revision }` |
| **会话** | `GET /sessions/{sid}` | 获取会话概览与 `WorkspaceGateStatus` | 前端刷新后恢复当前内存会话状态 |
| **会话** | `DELETE /sessions/{sid}` | 立即销毁会话并清零内存 | 同步触发 `zeroize()`，返回 `204 No Content` |
| **导入与脱敏** | `POST /sessions/{sid}/documents` | 流式上传原始文件（`multipart/form-data`） | 返回 `document_id`, `detected_format`, `encoding`, 推荐脱敏策略 |
| **导入与脱敏** | `PUT /documents/{did}/text-redaction` | 更新文本/CSV 脱敏规则并返回脱敏预览 | 仅返回脱敏后预览片段，不回传未脱敏敏感字段 |
| **导入与脱敏** | `POST /documents/{did}/confirm-redaction` | 提交脱敏确认（图像类附物理涂黑 PNG 帧） | 冻结生成 `SanitizedArtifact`，返回 `artifact_id` 与 `sanitized_hash` |
| **导入与脱敏** | `GET /documents/{did}/sanitized-pages/{idx}` | 按页获取已脱敏 PNG（供工作台原图对照） | 二进制 `image/png` + `Cache-Control: no-store` |
| **解析与抽取** | `POST /documents/{did}/consent-tokens` | 用户显式授权后签发一次性 `ProviderConsentToken` | 必填 `sanitized_hash`, `target_provider`, `target_model` |
| **解析与抽取** | `POST /documents/{did}/extractions` | 触发本地确定性解析或脱敏视觉抽取 | 视觉模式必填 `consent_token_id`；成功后自动物化 `StatementLedger` |
| **解析与抽取** | `GET /extractions/{jid}` | 查询抽取任务状态与解析告警 | 返回 `ExtractionStatus` 及生成后的 `statement_id` |
| **对账工作台** | `GET /sessions/{sid}/ledgers` | 列出当前会话所有账单摘要与三态灯 | 不含全量行，轻量刷新侧栏 |
| **对账工作台** | `GET /ledgers/{lid}` | 获取单账单完整快照（含 `rows` 与 `report`） | 支持分页/筛选查询参数，用于大账单加载 |
| **对账工作台** | `POST /ledgers/{lid}/commands` | 提交单账单编辑/重复裁决命令 | 必填 `expected_revision`；返回新 `revision` + 变更行 + 最新 `ReconciliationReport` + `WorkspaceGateStatus` |
| **对账工作台** | `POST /ledgers/{lid}/undo` | 撤销上一步编辑 | 必填 `expected_revision`；同步重算 `ReconciliationReport` |
| **对账工作台** | `POST /ledgers/{lid}/redo` | 重做上一步撤销 | 必填 `expected_revision`；同步重算 `ReconciliationReport` |
| **对账工作台** | `DELETE /ledgers/{lid}` | 从会话移除单张账单 | 级联清理关联 `InternalTransferPair` 并重算门禁 |
| **多账单合并** | `GET /sessions/{sid}/merged-view` | 获取多账单逻辑合并视图（筛选/排序/搜索） | 仅返回只读联合行视图 + 各账单独立 `VerificationStatus` |
| **多账单合并** | `POST /sessions/{sid}/internal-transfers/detect` | 确定性检测跨账户内部转账候选 | 返回 `InternalTransferPair` 列表（初始态 `Suggested`） |
| **多账单合并** | `PATCH /sessions/{sid}/internal-transfers/{pid}` | 用户确认或拒绝内部转账配对 | `status: "confirmed" | "rejected"` |
| **财务分析** | `POST /sessions/{sid}/playbooks/run` | 运行 Playbook 1/2/3（或后续本地脚本） | 返回 `PlaybookRunDto`（按 `CurrencyCode` 分组 + 强制 `DataTrustBanner`） |
| **导出与门禁** | `POST /sessions/{sid}/exports/check-gate` | 预检所选账单导出门禁状态 | 返回 `WorkspaceGateStatus`（含红灯账单精确整数分差额） |
| **导出与门禁** | `POST /sessions/{sid}/exports` | 生成导出制品（红灯时须带 `ForceExportAcknowledgment`） | 返回 `export_id`, `gate_decision`, `warning_header` |
| **导出与门禁** | `GET /exports/{eid}/download` | 下载导出文件字节流 | `Content-Disposition: attachment`，下载后可选自动销毁 |

### 4.2 统一错误响应与状态码

```json
{
  "error": {
    "code": "EXPORT_BLOCKED_BY_MISMATCH",
    "message": "所选账单中存在 1 份未对平账单，默认锁定导出",
    "details": {
      "mismatched": [
        {
          "statement_id": "550e8400-e29b-41d4-a716-446655440000",
          "ledger_revision": 12,
          "summary_discrepancy": { "amount_minor": "-3500", "currency": "CNY" }
        }
      ]
    }
  }
}
```

| HTTP 状态码 | 错误码（`error.code`） | 含义与前端处理策略 |
| :--- | :--- | :--- |
| `401 / 403` | `INVALID_LOCAL_TOKEN` / `FORBIDDEN_ORIGIN` | 本地令牌无效或跨站 Host/Origin 拦截，拒绝请求。 |
| `409` | `REVISION_CONFLICT` | 乐观锁版本冲突；响应体附带最新 `StatementLedgerDto`，前端自动重同步状态。 |
| `413` | `PAYLOAD_TOO_LARGE` | 单文件超限（默认 50MB）或会话总内存超限（默认 200MB）。 |
| `422` | `EXPORT_BLOCKED_BY_MISMATCH` | 触发导出门禁；前端展示差额明细并引导用户修复或显式强制确认。 |
| `422` | `STALE_FORCE_EXPORT_ACK` | 强制导出确认中的 `ledger_revision` 已过期（账单在确认后被修改），须重新确认。 |
| `422` | `EGRESS_CONSENT_REQUIRED` / `CONSENT_HASH_MISMATCH` | 未脱敏或无有效一次性 `ProviderConsentToken`，`EgressGuard` 拦截外发。 |
| `422` | `CURRENCY_MISMATCH` / `INTEGER_OVERFLOW` | 跨币种非法合并或整数分溢出保护触发。 |
| `422` | `INVALID_DATE` | `LocalDate` 未通过公历/闰年校验（如 `2026-02-29`、`2026-13-45`）。 |
| `422` | `PDF_ENCRYPTED_UNSUPPORTED` | PDF 受密码保护，当前版本不支持本地解锁；引导用户先在本地解除密码或改用 CSV/截图。 |
| `429` | `VISION_RATE_LIMITED` | 视觉模型上游限流；保留 `SanitizedArtifact`，提示稍后重签令牌重试。 |
| `502` | `VISION_SCHEMA_INVALID` | 视觉模型返回非约定 JSON Schema 或畸形响应；任务转 `Failed`，不写入账单。 |
| `504` | `VISION_PROVIDER_TIMEOUT` | 视觉模型超时或中途断流；释放连接，保留 `SanitizedArtifact` 供重试。 |

### 4.3 大文件与多页图像流式传输策略

- **上传**：`POST /documents` 与 `POST /confirm-redaction` 使用 `multipart/form-data` 流式读取，单文件硬上限 50MB、单会话内存预算硬上限 200MB，防止超大扫描 PDF 导致本地 OOM。
- **多页脱敏图像按需加载**：前端工作台对照原图时，按当前选中行的 `SourceAnchor.page_index` 懒加载 `GET /documents/{did}/sanitized-pages/{idx}`，不一次性拉取整本 50 页高清 PNG。
- **高频编辑增量返回**：`POST /ledgers/{lid}/commands` 仅返回受影响行（`updated_rows` / `removed_row_ids`）+ 最新 `ReconciliationReport` + `WorkspaceGateStatus`，避免 10,000 行账单每次改单元格全量回传。

---

## 5. 安全与隐私架构红线（Defense in Depth）

| 防护层 | 威胁场景 | 强制架构措施 |
| :--- | :--- | :--- |
| **网络监听隔离** | 局域网内其他设备访问本机账单服务 | `bill-server` 默认硬编码绑定 `127.0.0.1`，除非显式传入 CLI 警告开关否则拒绝绑定 `0.0.0.0`。 |
| **防 DNS Rebinding 与恶意网页 CSRF** | 用户同时打开恶意网页，JS 尝试向 `http://127.0.0.1:38421/api/v1/*` 发起跨站请求窃取内存账单 | 1. 强校验 `Host` 头仅允许 `127.0.0.1:<port>` / `localhost:<port>`；<br>2. 强校验 `Origin` 头（禁止通配符 CORS `*`）；<br>3. 启动时生成 256-bit 随机 `X-BillBridge-Token` 注入本机 SPA 页面，所有 `/api/v1/*` 请求必须携带该自定义头。 |
| **浏览器磁盘零缓存** | 浏览器 HTTP 缓存把脱敏图或交易 JSON 落盘到用户缓存目录 | 全部 `/api/v1/*` 响应头强制设置 `Cache-Control: no-store, no-cache, must-revalidate`、`Pragma: no-cache`；前端严禁将账单数据写入 `localStorage` / `IndexedDB` / `sessionStorage`。 |
| **严格前端 CSP** | XSS 或第三方依赖悄悄外发数据 | `Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; connect-src 'self'; object-src 'none'; frame-ancestors 'none'`。 |
| **`EgressGuard` 双保险** | 代码 Bug 导致原始文件误发给外部 AI 或未授权静默外发 | **编译期**：仅 `bill-runtime` 可依赖 `reqwest`；`RawDocumentBytes` 无 `Serialize`；<br>**运行期**：`EgressGuard` 在 `SessionRuntime` 互斥锁内原子校验并消费 `ProviderConsentToken`（`!consumed && now < expires_at && sanitized_hash` 一致），随后才释放锁外发；同时要求 `RedactedConfirmed`、剥离 PNG 元数据块、屏蔽云元数据 IP（如 `169.254.169.254`）。 |
| **零敏感日志（Log Redaction）** | 崩溃日志或终端输出泄露卡号、商户名、交易金额 | `tracing` 日志规范禁止记录任何请求体、`TransactionRow`、原始文本、BYOK API Key；自定义 `Debug` 实现对敏感字段输出 `[REDACTED]`，仅记录 `session_id` / `statement_id` / 行数 / 耗时 / 错误码。 |
| **进程退出与空闲零化** | 进程结束后敏感账单残留在内存页 | 敏感字节容器统一使用 `zeroize::ZeroizeOnDrop`；监听 `SIGINT`/`SIGTERM` 优雅清理全部 `SessionStore`；空闲会话超时（默认 2 小时，可配置）自动销毁零化。 |
