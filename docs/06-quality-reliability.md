# 06. 质量指标、测试策略与可靠性规格（Quality Metrics & Reliability）— BillBridge

- **适用仓库**：`ppmoon/bill-bridge`
- **上游基线**：
  - `docs/01-domain-model.md`（领域模型与 `INV-01`～`INV-08` 不变量）
  - `docs/02-ui-ux-design.md`（四段式交互与 React 组件契约）
  - `docs/03-data-er-state-machines.md`（Rust/TS DTO、5 个核心状态机与 Undo/Redo 事务）
  - `docs/04-system-architecture.md`（7-Crate Workspace、API 契约与纵深防御红线）
  - `docs/05-core-logic-algorithms.md`（脱敏、解析、对账、内转配对、Playbook 1～3 与导出算法）
- **文档定位**：定义本项目的可量化质量红线（SLI/SLO）、分层自动化测试规格（L1～L4）、边界条件与故障模式分析（FMEA）、以及合入 `main` 分支的 CI 发布门禁规则。**本文档不修改业务建模或 UI 视觉，只给出可自动化验证的验收标准与阻塞项。**

---

## 1. 核心质量指标与红线（SLI / SLO / Release Gates）

> **门禁分级定义**：
> - **P0 Blocker**：任一指标不达标直接阻断 PR 合并与版本发布，禁止降级豁免。
> - **P1 Gate**：发版前必须达标；允许在专项性能/兼容 PR 中临时附追踪 Issue，但禁止带病进入正式 Release。

### 1.1 正确性红线（Correctness）

| ID | 指标项 | 量化目标 / 阈值 | 测量与自动化验证手段 | 门禁级别 |
| :--- | :--- | :--- | :--- | :--- |
| **QM-COR-01** | 领域不变量合规率（`INV-01`～`INV-08`） | **100%（0 违背）** | Rust 单元测试 + `proptest`（每属性 ≥ 1,000 例）+ Axum 负向集成测试 | **P0 Blocker** |
| **QM-COR-02** | 全链路零浮点金额 | **0 处**金额/余额/汇总/比率使用 `f32`/`f64` 或 JS `Number` | 编译期：`bill-domain`/`bill-playbook`/`bill-export` 启用 `#![deny(clippy::float_arithmetic, clippy::float_cmp)]`；前端 ESLint 禁 `Number(amount_minor)` / `parseFloat` | **P0 Blocker** |
| **QM-COR-03** | 金额解析与格式化无损往返 | **0 精度丢失、0 静默舍入**（覆盖 `0`～`i64::MAX` 及各币种 `scale`） | `proptest` 往返属性测试 `parse(format(x)) == x`；超小数位（如 CNY `1.234`）100% 返回 `FractionalPrecisionExceeded` | **P0 Blocker** |
| **QM-COR-04** | 未对平导出门禁不可绕过率（`INV-06`） | **100%**（常规路径 0 绕过，过期 `ledger_revision` 的强制确认 100% 拒绝） | `bill-export` 渲染器可见性限定 `pub(crate)` + Axum `422 EXPORT_BLOCKED_BY_MISMATCH` / `STALE_FORCE_EXPORT_ACK` 负向测试 | **P0 Blocker** |
| **QM-COR-05** | 诚实验证状态准确率（`INV-05`） | **100%**（无印刷余额列且无锚点时，`Verified` 误报率为 **0%**） | 状态机穷举单测 + 微信/支付宝无余额 Golden Fixture 断言恒为 `Unverifiable` | **P0 Blocker** |
| **QM-COR-06** | 启发式重复零自动删除（`INV-07`） | **0 行**被系统自动删除或自动置 `Excluded` | `detect_duplicates` 属性测试 + 黄金样本回归断言 `active_row_count` 不变 | **P0 Blocker** |
| **QM-COR-07** | Undo / Redo 任意命令序列可逆性 | **100% 状态等价**（任意长度 ≤ 200 的合法命令序列全撤销后与初始 `rows`/`report` 按位一致） | `proptest` 状态机模型测试（`bill-domain`），同步验证 `revision` 单调递增 | **P0 Blocker** |
| **QM-COR-08** | 多币种计算隔离与事务原子性（`INV-08`） | **0 处**跨币种直接加减；命令校验失败时回滚率 **100%** | 多币种混合 Golden Fixture + 溢出/非法命令事务回滚单测 | **P0 Blocker** |
| **QM-COR-09** | Beancount 复式借贷平衡 | **100%** 分录满足 `leg1 + leg2 == 0`（`Verified` 才输出 `balance` 断言，`ForceAllowed` 禁输出） | `bill-export` 单元测试 + 正则/语法校验器断言 | **P0 Blocker** |

### 1.2 性能与资源指标（Performance & Resource）

> **基准硬件约定**：标准 CI Runner（4 vCPU / 8GB RAM，Release 构建 `--release`）及典型用户笔记本，测试输入为 **5,000 行标准账单**（单账单或 3 账单合并总计 5,000 行）。

| ID | 指标项 | 量化目标 / 阈值 | 测量与自动化验证手段 | 门禁级别 |
| :--- | :--- | :--- | :--- | :--- |
| **QM-PRF-01** | 5,000 行 CSV 本地脱敏 + 解析延迟 | **P95 ≤ 150 ms** | `criterion` 基准测试（`bill-redaction` + `bill-parser`） | **P1 Gate** |
| **QM-PRF-02** | 5,000 行文本 PDF 坐标聚类解析延迟 | **P95 ≤ 600 ms** | `criterion` 基准测试（基于合成 5,000 行多页文本 PDF） | **P1 Gate** |
| **QM-PRF-03** | 5,000 行确定性对账诊断全量重算延迟 | **P95 ≤ 3 ms**（10,000 行 ≤ 6 ms） | `criterion` 基准测试 `evaluate_reconciliation` + `detect_duplicates` | **P0 Blocker** |
| **QM-PRF-04** | 单行编辑 / Undo / Redo 端到端 API 延迟 | **P95 ≤ 25 ms**（本地回环 `POST /ledgers/{lid}/commands`） | Axum 集成基准测试（含互斥锁、重算、JSON 序列化） | **P1 Gate** |
| **QM-PRF-05** | Playbook 1 / 2 / 3（5,000 行）执行延迟 | **单项 P95 ≤ 30 ms，三项合计 ≤ 80 ms** | `criterion` 基准测试（`bill-playbook`） | **P1 Gate** |
| **QM-PRF-06** | 10 页 1080p 脱敏 PNG 像素校验 + 元数据剥离 | **P95 ≤ 250 ms** | `criterion` 基准测试 `verify_and_strip_png_frames` | **P1 Gate** |
| **QM-PRF-07** | Rust 后端进程 RSS 内存峰值硬上限 | **RSS ≤ 200 MB**（单会话 50MB 文件 / 5,000 行 + 200 步 Undo）；超限时拒绝新写入（`413`）而非 OOM | 集成压测读取 `/proc/self/status` `VmHWM` + 内存预算计量器单测 | **P0 Blocker** |
| **QM-PRF-08** | 前端首屏可交互时间（TTI）与产物体积 | 本地回环 **TTI ≤ 800 ms**；首屏 JS（不含懒加载 PDF.js Worker）gzip ≤ 250 KB | Playwright Performance Timing + Vite bundle size CI 校验 | **P1 Gate** |
| **QM-PRF-09** | 5,000 行虚拟滚动表格（`LedgerGrid`）帧率 | 连续滚动 **P95 ≥ 55 FPS**（目标 60 FPS），长帧（> 33.3 ms）占比 **< 2%**，DOM 节点渲染数 **≤ 80 行** | Playwright `requestAnimationFrame` 采样脚本 + DOM 行数断言 | **P1 Gate** |

### 1.3 隐私与安全指标（Privacy & Security）

| ID | 指标项 | 量化目标 / 阈值 | 测量与自动化验证手段 | 门禁级别 |
| :--- | :--- | :--- | :--- | :--- |
| **QM-SEC-01** | 原始账单零外发（`INV-01`） | **0 字节**未脱敏原始数据离开本机；`EgressGuard` 拦截率 **100%** | 编译期：`cargo-deny` 禁止非 `bill-runtime` 依赖 `reqwest`/`ureq`/`isahc` + `RawDocumentBytes` 无 `Serialize`；运行期：`EgressGuard` 负向集成测试 + Playwright `page.route` 全局外发监听 | **P0 Blocker** |
| **QM-SEC-02** | PNG 非渲染元数据零残留 | **0 个** `tEXt` / `iTXt` / `zTXt` / `eXIf` / `tIME` / `pHYs` / `cHRM` / `iCCP` 非必要隐私块残留 | `bill-redaction` PNG Chunk 解析断言（注入全部 8 类元数据块后验证输出仅含白名单渲染块） | **P0 Blocker** |
| **QM-SEC-03** | 物理涂黑像素不可恢复性 | 指定 `RedactionRegion` 内缩 1px 区域 **100% 像素**满足 `RGBA == (0,0,0,255)` | Rust `verify_and_strip_png_frames` 单测 + Playwright `<canvas>` 导出 PNG 像素级采样断言 | **P0 Blocker** |
| **QM-SEC-04** | 日志零敏感字段（Log Redaction） | **0 条**日志包含卡号、身份证、手机号、商户/摘要原文、金额原文、BYOK API Key | 自定义 `tracing` 内存捕获 Layer，运行全链路后正则扫描所有日志事件 | **P0 Blocker** |
| **QM-SEC-05** | 本地服务边界强校验 | 1. 默认仅绑定 `127.0.0.1`（100%）；<br>2. 缺/错 `X-BillBridge-Token` 100% 返回 `401`；<br>3. 非法 `Host`/`Origin` 100% 返回 `403`；<br>4. 全部 `/api/v1/*` 响应 100% 含 `Cache-Control: no-store, no-cache, must-revalidate` | Axum 安全中间件集成测试矩阵 + Playwright 响应头全局断言 | **P0 Blocker** |
| **QM-SEC-06** | 默认零落盘与内存清零（`INV-02`） | 进程运行全程 **0 个**账单临时/持久化文件写入磁盘；`DELETE /sessions/{sid}` 后敏感字节缓冲区 **100% 零化**；浏览器 `localStorage`/`sessionStorage`/`IndexedDB` **0 字节**账单数据 | 集成测试在只读目录运行 + `zeroize` 内存验证单测 + Playwright Storage API 断言 | **P0 Blocker** |
| **QM-SEC-07** | CSV 公式注入防护率 | **100%** 以 `=` / `+` / `-` / `@` / `\t` / `\r`（含前导空白）开头的文本单元格被前缀 `'` 并按 RFC 4180 转义 | `bill-export` 单元测试 + 恶意摘要 Golden Fixture 回归 | **P0 Blocker** |
| **QM-SEC-08** | 依赖供应链与高危漏洞 | **0 个** RustSec / npm `High` 及以上未豁免漏洞；**0 个**不合规许可证 | `cargo-deny check` + `npm audit --audit-level=high` | **P0 Blocker** |

---

## 2. 分层测试策略（Testing Pyramid）

```text
           /\          L4: Playwright E2E（全链路 + Canvas 像素 + 零外发监听）  [~10 个核心场景]
          /  \         L3: Golden Fixtures 黄金样本回归集（6 类真实形态样本）    [~12 组快照用例]
         /----\        L2: 契约一致性 + Axum API + EgressGuard + Fake Vision   [~45 个集成用例]
        /      \       L1: Rust 单元测试 + proptest 属性测试 + Vitest 单测      [~200+ 用例 & 1000x 随机]
       ----------
```

### 2.1 L1：Rust 单元测试 + `proptest` 属性测试

> `proptest` 默认配置：本地开发 `PROPTEST_CASES=256`，CI 主流水线 `PROPTEST_CASES=1000`，Nightly 夜间跑 `PROPTEST_CASES=10000`；所有失败回归种子文件（`proptest-regressions/`）**必须提交入仓**。

| 用例 ID | 所属 Crate | 测试类型 | 输入域 / 生成策略 | 断言不变量 |
| :--- | :--- | :--- | :--- | :--- |
| **UT-DOM-01** | `bill-domain` | `proptest` | `amount in 0..=i64::MAX`, `currency in CurrencyCode::ALL` | `parse_money_minor(format_money_minor(m)) == Ok(m)`，零精度丢失 |
| **UT-DOM-02** | `bill-domain` | `proptest` | 随机 1～500 行交易（含正序/倒序印刷余额、随机注入 1 处反号或单点错额） | 1. 合法余额链必判定 `Verified` 且 `summary_discrepancy == Some(0)`；<br>2. 单处反号必判定 `Mismatch` 且 `sign_flip_candidates` 精确命中该行；<br>3. 下游继承差额行**不被误报**为 `first_divergence` |
| **UT-DOM-03** | `bill-domain` | `proptest` | 随机长度 1～200 的合法 `LedgerCommand` 序列（增/删/改额/翻转/合并折行/改分类/锚点/重复裁决） | 执行全部命令再全量 `Undo`，`rows` 与 `ReconciliationReport` 与初始态 **100% 相等**；再全量 `Redo` 与撤销前 **100% 相等**；每步 `revision` 严格 +1 |
| **UT-DOM-04** | `bill-domain` | 单元 + `proptest` | `i64::MAX` 临界行重复累加、超 `i128::MAX` 极端构造 | 触发 `Err(IntegerOverflow)` 并原样回滚，绝不 panic 或整数回绕 |
| **UT-DOM-05** | `bill-domain` | 单元 | 无印刷余额列且 `opening/closing == None` 下执行所有 `LedgerCommand` | `VerificationStatus` 恒为 `Unverifiable`（`INV-05`） |
| **UT-DOM-06** | `bill-domain` | `proptest` | 随机生成含同日同金额同方向行的账单（无 `external_ref_id`） | `detect_duplicates` 后行数不变、所有行 `audit_status` 不变、仅标 `Pending`；重跑不覆盖用户已裁决的 `MarkedDistinct`/`ConfirmedDuplicate`（`INV-07`） |
| **UT-DOM-07** | `bill-domain` | `proptest` | 混合 `CNY`/`USD`/`JPY` 多账单合并与 `detect_internal_transfers` | 1. 币种间无交叉相加（`INV-08`）；<br>2. 每条 `TransactionId` 最多出现在 1 个 `InternalTransferPair` 中（严格 1-to-1）；<br>3. 输出顺序确定性可复现 |
| **UT-RED-01** | `bill-redaction` | `proptest` | 随机 UTF-8 / UTF-8 BOM / GB18030 文本混合有效/无效 Luhn 银行卡、GB 11643-1999 身份证、手机号 | 1. 合法卡号/身份证/手机号 100% 掩码；<br>2. 非 Luhn 16 位流水号不被误杀；<br>3. 脱敏前后 CSV 列数与引号配对 100% 一致 |
| **UT-RED-02** | `bill-redaction` | 单元 | 注入 `tEXt`/`iTXt`/`zTXt`/`eXIf`/`tIME`/`pHYs` 的 PNG + 正常涂黑/漏涂 1 像素 PNG | 1. 正常图剥离所有元数据块且 `SHA-256` 确定；<br>2. 漏涂哪怕 1 个非黑像素（如 `RGBA(1,0,0,255)`）100% 返回 `RedactionVerificationFailed` |
| **UT-PAR-01** | `bill-parser` | `proptest` | 中英文货币格式（`¥1,234.50`、`(88.00)`、`100 借`、`-0.00`、`1.234`、`1e5`、`--`） | 合法格式无损转 `i64`；`1.234`（CNY）返回 `FractionalPrecisionExceeded`；科学计数法/非法字符拒绝而非静默截断 |
| **UT-PAR-02** | `bill-parser` | 单元 | 含多行折行摘要、跨页重复表头、页尾「本页小计」的 PDF `TextSpan` 集合 | 折行摘要正确合并且 `SourceAnchor` 取联合包围盒；重复表头与小计行 100% 过滤 |
| **UT-PB-01** | `bill-playbook` | `proptest` | 合成周期扣费（±5% 边界、闰年 2 月 28/29 天间隔）、全同金额 `MAD == 0`、零收入储蓄率、多币种 | 1. 零除零 panic；<br>2. `MAD == 0` 时正确回退 `2x` 阈值；<br>3. `total_inflow == 0` 时 `savings_rate_bps == None`；<br>4. 结果按 `CurrencyCode` 严格隔离 |
| **UT-EXP-01** | `bill-export` | `proptest` | 任意 Unicode 与公式前缀（`=`/`+`/`-`/`@`/`\t`/`\r`、前导空格 + `=`）字符串 + 各类 `VerificationStatus` | 1. 100% 公式前缀转义；<br>2. `FITID` 重复导出幂等且同日同额两笔不碰撞；<br>3. `Mismatch` 无有效 `Ack` 必拒；`Beancount` 借贷和恒为 0 |

### 2.2 L2：契约与集成测试

#### A. Rust DTO ↔ TypeScript 类型一致性自动化验证
- **单一真源方案**：使用 `ts-rs`（或 `specta`）在 Rust `bill-domain` / `bill-server` DTO 上派生生成 `frontend/src/shared/types/generated.ts`。
- **自动化验证**：CI 运行 `cargo test export_ts_bindings` 生成最新 TS 定义，随后执行 `git diff --exit-code frontend/src/shared/types/generated.ts`；任何 Rust 字段名、枚举 tag（`#[serde(tag = "kind", rename_all = "snake_case")]`）或字符串金额类型变更未同步前端时，CI 立即失败。
- **运行期双保险**：在集成测试中将 Rust 真实序列化出的全部核心 DTO JSON 样本喂给前端 `shared/api` 的 **Zod Schema** 执行解析断言，确保字段级与枚举判别联合 100% 兼容。

#### B. Axum HTTP API 集成测试清单（`bill-server`）

| 用例 ID | 目标端点 | 测试场景 | 必须断言 |
| :--- | :--- | :--- | :--- |
| **IT-API-01** | 全部 `/api/v1/*` | 缺失/错误 `X-BillBridge-Token`；恶意 `Host: evil.com`；跨站 `Origin: https://evil.example` | 分别返回 `401 INVALID_LOCAL_TOKEN`、`403 FORBIDDEN_ORIGIN`；合法响应 100% 含 `Cache-Control: no-store, no-cache, must-revalidate` 与 `Pragma: no-cache` |
| **IT-API-02** | `POST /ledgers/{lid}/commands` | 两个并发写请求携带相同 `expected_revision = 5` | 仅 1 个成功返回 `200`（`revision = 6`），另 1 个必返回 `409 REVISION_CONFLICT` 且响应体携带 `revision = 6` 的最新 `StatementLedgerDto` |
| **IT-API-03** | `POST /sessions/{sid}/exports` | 含 `Mismatch` 账单且不带 `ForceExportAcknowledgment` | 返回 `422 EXPORT_BLOCKED_BY_MISMATCH`，`details.mismatched` 含精确整数分差额字符串 |
| **IT-API-04** | `POST /sessions/{sid}/exports` | 携带 `ForceExportAcknowledgment` 但期间账单执行过编辑或 `Undo`（`revision` 变更） | 返回 `422 STALE_FORCE_EXPORT_ACK`，拒绝导出 |
| **IT-API-05** | `POST /sessions/{sid}/documents` | 上传 51MB 文件，或累积上传超过 200MB 会话内存上限 | 返回 `413 PAYLOAD_TOO_LARGE`，进程 RSS 不飙升、既有会话数据不受损 |
| **IT-API-06** | `DELETE /sessions/{sid}` | 销毁会话后再访问该会话下任意文档/账单/导出端点 | 返回 `404`，且内存监控确认 `SessionRuntime` 已释放 |

#### C. `EgressGuard` 正向与负向拦截测试（`bill-runtime`）

| 用例 ID | 场景 | 必须断言 |
| :--- | :--- | :--- |
| **IT-EGR-01** | 未确认脱敏（`Redacting`）或 `sanitized_hash` 与 `ProviderConsentToken` 不一致 | `EgressGuard` 返回 `422 EGRESS_CONSENT_REQUIRED` / `CONSENT_HASH_MISMATCH`；Mock HTTP Server 收到请求数 **== 0** |
| **IT-EGR-02** | 同一 `ProviderConsentToken` 连续或并发发起 2 次请求 | 仅第 1 次放行，第 2 次 100% 拦截（一次性消费原子性） |
| **IT-EGR-03** | `ProviderConsentToken` 已超过 TTL 过期时间 | 100% 拦截，Mock Server 收到请求数 **== 0** |
| **IT-EGR-04** | SSRF / 非法目标地址（`http://169.254.169.254/latest/meta-data/`、`http://[::ffff:169.254.169.254]`、`file:///etc/passwd`、非白名单内网私有 IP 且非显式配置的本地 Ollama） | 100% 拦截并返回 `422 EGRESS_TARGET_FORBIDDEN`，不发起任何 TCP 连接 |
| **IT-EGR-05** | 正向授权发送已脱敏 PNG 至本地 Mock Ollama / BYOK 端点 | Mock Server 收到载荷校验：仅含脱敏后 PNG（无 `eXIf`/`tEXt` 元数据、涂黑区 100% 纯黑），不含原始文件名或原始文档字节 |

#### D. Fake Ollama / BYOK 视觉模型畸形响应测试（`wiremock` 本地桩）

| 用例 ID | Fake 模型注入故障 | 预期系统行为与断言 |
| :--- | :--- | :--- |
| **IT-VIS-01** | 响应超时（挂起 > 配置超时阈值，如 30s / 测试桩 200ms）或中途 TCP 断流 | `ExtractionStatus` 转 `Failed`，返回明确超时错误码，释放连接，原 `SanitizedArtifact` 完整保留供重试 |
| **IT-VIS-02** | 返回 HTTP `429` / `500` / 非 JSON 文本 / 截断 JSON | 转 `Failed`，不污染工作区，不泄露 API Key 至日志或前端错误消息 |
| **IT-VIS-03** | 模型输出附带伪造的 `total_inflow`、`total_outflow`、`calculated_balance`（蓄意篡改汇总） | BC-2 ACL 层 **100% 丢弃** AI 汇总字段，Rust 引擎重算真实汇总（`INV-04`） |
| **IT-VIS-04** | 模型幻觉篡改单行金额导致与印刷余额不符，或幻觉漏抽一行 | 对账引擎 100% 捕获 `VerificationStatus::Mismatch`，精确指出 `first_divergence` 与 `summary_discrepancy`，锁定导出门禁 |
| **IT-VIS-05** | 模型返回非法币种（`"RMB"`/`"XYZ"`）、非法日期（`"2026-02-30"`）、超范围 `bbox_norm`（`[0,0,15000,10000]`）或负金额字符串 | 非法行隔离进 `parse_warnings` 或按规则拒绝，绝不 panic，也不把非法数据静默写为 `0` |

### 2.3 L3：黄金样本回归集（Golden Fixtures）

- **目录规范**：`tests/fixtures/golden/<fixture_id>/`，包含 `input.*`（**严格使用合成脱敏账单，禁止提交任何真实个人账单**）、`redaction_policy.json`（或涂黑坐标 `masks.json`）、`expected_ledger.json`、`expected_report.json`、`expected_export/*`。
- **快照更新规则**：禁止自动化脚本静默覆写黄金快照；仅在算法预期变更时由工程师人工运行 `UPDATE_GOLDEN=1 cargo test` 并在 PR Diff 中逐行审查整数分与状态变动。

| 样本 ID | 输入特征 | 核心断言 |
| :--- | :--- | :--- |
| **GF-01** | **对平银行文本 PDF**（含期初期末余额、逐行余额、跨页重复表头、折行摘要、页尾小计） | `VerificationStatus::Verified`；`summary_discrepancy == "0"`；折行摘要合并且 `SourceAnchor` 联合包围盒正确；小计行已过滤 |
| **GF-02** | **反号不平银行 PDF**（人为翻转 1 笔 `123.45` 借贷方向，且下游 20 行余额均继承该偏移） | `VerificationStatus::Mismatch`；`summary_discrepancy == "-24690"`（或 `"+24690"`）；`first_divergence` 精确指向该行；`sign_flip_candidates` 仅命中该行且 Confidence=High；执行 `FlipDirection` 后立即转为 `Verified` |
| **GF-03** | **微信 / 支付宝 GB18030 带前言 CSV**（16 行前言、无印刷余额列、含 `交易关闭`、`不计收支`、银行卡/手机号敏感词、同日同金额 2 笔真实咖啡消费） | 编码识别 `Gb18030`；敏感词 100% 掩码且列数不变；`VerificationStatus == Unverifiable`（`INV-05`）；`交易关闭` 默认 `Excluded`；2 笔同日同金额咖啡标 `SuspectedDuplicate(Pending)` 且 **0 删除**（`INV-07`） |
| **GF-04** | **扫描件 / 手机截图 PNG**（注入 EXIF GPS + `tEXt` 注释 + 顶底账户敏感区） | 涂黑后导出 PNG 无元数据块、遮罩区 100% 纯黑；经 Fake Vision 抽取后 `SourceAnchor::PdfImageBox` 可定位；原始 PNG 不外发 |
| **GF-05** | **多币种混合工作区**（`CNY` + `USD` + `JPY`（`scale=0`）3 份账单 + 跨账单同币种内转） | `MergedLedgerView` 与 Playbook 1/2/3 按 `CNY`/`USD`/`JPY` 严格分桶输出，无跨币种汇总（`INV-08`）；`JPY` 格式化无小数点；内转配对 1-to-1 且初始态 `Suggested` |
| **GF-06** | **含 CSV 公式注入恶意摘要样本**（摘要含 `=cmd|'/C calc'!A0`、`+SUM(1,2)`、`-1+1`、`@HYPERLINK(...)`、`  =1+1`、内嵌双引号与换行） | 导出 `StandardCsv` / `ActualBudgetCsv` / `FireflyIiiCsv` 后全部危险单元格被前缀 `'` 并按 RFC 4180 转义；Beancount 特殊字符安全转义且借贷平衡 |

### 2.4 L4：前端单元测试（Vitest）与浏览器端到端验证（Playwright）

#### A. Vitest 前端单元测试范围
- `shared/format`：`formatMoneyMinor` / `formatBps` 纯 `BigInt` 格式化（覆盖 `"0"`、`"-1"`、`"900719925474099300"` 超 `Number.MAX_SAFE_INTEGER` 精度验证、`JPY scale=0`）。
- `shared/api`：Zod DTO 校验失败处理、`X-BillBridge-Token` 自动注入、`409 REVISION_CONFLICT` 自动重同步状态机测试。
- 关键组件逻辑：`ReconciliationBanner` 三态文案与色标（确认 `Unverifiable` 永不显示绿色）、`ForceExportConfirmModal` 必须勾选确认且展示精确差额后才解锁提交按钮、`DataTrustBanner` 在 Playbook 视图强制常驻不可关闭。

#### B. Playwright E2E 核心场景清单（驱动真实 `bill-server` + Fake Vision 桩）

| 用例 ID | 场景描述 | 关键自动化断言 |
| :--- | :--- | :--- |
| **E2E-01** | **四段式完整主链路（对平路径）**：导入对平文本 PDF → Step 1 预览确认脱敏 → Step 2 本地解析 → Step 3 验证绿灯、就地编辑 + `Ctrl+Z`/`Ctrl+Y` → Step 4 运行 Playbook 1/2/3 → 导出 CSV/Beancount | 1. 四段门禁按序解锁；<br>2. 编辑触发红灯、Undo 恢复绿灯；<br>3. 下载文件字节与期望一致；<br>4. 全程 `console.error == 0` & `pageerror == 0` |
| **E2E-02** | **`<canvas>` 物理涂黑像素级断言**：导入扫描截图 PNG → 在 `RedactionCanvasStage` 使用页眉遮罩 + 手动涂黑矩形 → 确认物理脱敏 → 授权发送至 Fake Vision | 1. 拦截前端上传的 `confirm-redaction` multipart PNG 字节，解码像素断言涂黑矩形内缩 1px 区域 **100% 为 `RGBA(0,0,0,255)`**；<br>2. 断言 Fake Vision 收到的 PNG 与后端 `sanitized_hash` 一致且无 EXIF/`tEXt` |
| **E2E-03** | **未对平导出门禁与强制导出链路**：导入反号不平 PDF（GF-02）→ 尝试导出（按钮禁用/拦截）→ 弹出 `ForceExportConfirmModal` 验证差额显示 → 强制导出校验警告头；随后返回 Step 3 点击「一键翻转借贷」→ 变绿灯正常导出 | 常规导出被拒（`422`）；强制导出文件首行含精确差额警告；翻转后无需警告头且 Beancount 含 `balance` 断言 |
| **E2E-04** | **同日同金额人工裁决 & 多账单内转**：导入 GF-03 + 另一银行账单 → 核对 2 笔同日同金额行未被删除 → 手动裁决「标记为独立交易」/「确认重复」+ Undo | 裁决前活跃行数不变；裁决后余额实时联动；Undo 完整回退至 `Pending` |
| **E2E-05** | **全局网络零外发与零落盘监控**（作为所有 E2E 用例的全局 Fixture Hook）：通过 `page.route('**/*')` 监听浏览器发出的每一个请求 | 1. **0 个**请求目标非 `127.0.0.1` / `localhost`（覆盖字体、CDN、PDF.js Worker、图标、API）；<br>2. 所有 `/api/v1/*` 响应均含 `cache-control: no-store`；<br>3. `localStorage.length == 0`、`sessionStorage.length == 0`、IndexedDB 数据库数为 `0` |
| **E2E-06** | **5,000 行大账单虚拟滚动流畅度**：加载 5,000 行账单并在 `LedgerGrid` 连续滚动 3 秒 | 渲染 DOM 行节点数 ≤ 80；采样 FPS P95 ≥ 55；无内存泄漏报错 |

---

## 3. 边界条件、故障模式分析（FMEA）与容错可靠性设计

![BillBridge 质量、FMEA 与 CI 门禁总览](diagrams/06-quality-fmea-ci.png)

[draw.io 源文件](diagrams/06-quality-fmea-ci.drawio)

### 3.1 FMEA 故障模式与应对矩阵

| 编号 | 故障模式 | 触发边界条件 | 严重度 / 影响 | 自动检测机制 | 容错与缓解措施 | 用户降级体验 | 关联测试 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **FM-01** | **超大 / 加密 / 损坏 PDF** | 文件 > 50MB、AES/RC4 密码保护、截断 PDF、PDF 炸弹（超高分辨率内嵌图导致解压超限） | 高（解析失败或 OOM 崩溃） | 流式读取计字节（超 50MB 立即中断返回 `413`）；魔数 + PDF 头/加密字典检测；单页渲染像素上限（≤ 25MP） | 拒绝加载加密/损坏文件，不写入 `SessionStore`；渲染 Worker 独立超时熔断 | 清晰提示「暂不支持密码保护 PDF，请先在本地解除密码」或「文件超过 50MB 上限，建议按月拆分」；引导改用 CSV 或截图模式 | IT-API-05 |
| **FM-02** | **编码损坏 / 混合编码 / 缺列 / 脏前言 CSV** | UTF-8 与 GB18030 混杂、替换字符 ≥ 1%、缺关键金额/日期列、非标准银行多行前言/汇总尾行 | 中（乱码或解析漏行） | `encoding_rs` 错误率阈值检查（`< 1%`）；方言表头命中计数；RFC 4180 引号未闭合检测 | 允许用户在 Step 1 手动切换编码（UTF-8 / GB18030）；无法自动识别方言时自动降级进入 `CsvColumnMapper` 手动列映射与起止行微调 | 展示脱敏前 10 行预览，提供编码下拉与列映射器，实时预览命中首尾行，绝不静默丢弃无法识别的行 | GF-03, UT-RED-01 |
| **FM-03** | **视觉模型超时 / 限流 / 幻觉 / 篡改金额 / 非法坐标** | BYOK 网络抖动、`429` 限流、Ollama 未启动、返回非 JSON、幻觉增删行、篡改金额或返回越界 `bbox_norm` | 高（错账或抽取卡死） | 请求硬超时（默认 60s）+ 严格 JSON Schema 校验 + BC-2 ACL 丢弃所有 AI 汇总字段 + 确定性余额链验算 | 标记任务 `Failed` 供重签令牌重试；单行字段解析失败隔离至 `parse_warnings`；越界 `bbox_norm` 钳位或降级为页级定位；余额差额触发 `Mismatch` 红灯 + 导出锁定 | 明确提示超时/限流原因，保留已脱敏 `SanitizedArtifact` 免重复涂黑；幻觉错额行高亮 `first_divergence` 并打开原图对照抽屉供人工 1 键修正 | IT-VIS-01～05 |
| **FM-04** | **进程内存逼近/超过 200MB 硬上限** | 同时导入多份高分辨率多页扫描 PDF、或 5,000+ 行高频编辑导致堆内存膨胀 | 高（本地进程 OOM 被 OS Kill，丢失未导出会话） | `SessionStore` 维护精确字节预算计量器（按文档原始字节 + 脱敏帧 + 账单估算实时累加）；`undo_stack` 硬上限 200 步 | 1. `RedactedConfirmed` 后强制释放并零化图像类 `raw_bytes`；<br>2. 预算超 200MB 时新上传直接返回 `413 PAYLOAD_TOO_LARGE`；<br>3. 空闲会话 TTL（默认 2h）自动清理零化 | 顶部内存水位预警（> 80% 提示）；触发上限时提示「当前会话内存已达 200MB 安全上限，请先导出并移除已完成的账单」 | QM-PRF-07, IT-API-05 |
| **FM-05** | **浏览器刷新 / 标签页关闭 / 后端重启导致会话丢失** | 零落盘架构下，F5 刷新、误关标签页或 Rust 后端进程重启 | 中（未导出编辑进度丢失） | 前端 `beforeunload` 监听（存在未导出改动时拦截提示）；启动/刷新时调用 `GET /sessions/{sid}` 探测内存会话存活 | **浏览器刷新**：若后端仍在运行且通过 URL hash 持有无敏感语义的 `session_id` UUID，自动拉取 `GET /sessions/{sid}` 无损恢复；<br>**后端重启**：`404` 明确告知内存已清零并引导重新导入 | 刷新且后端存活时无缝恢复当前 Step 与账单；误关页弹出浏览器原生离开确认；后端重启后展示「零落盘保护：本地内存会话已清空」引导页 | IT-API-06 |
| **FM-06** | **并发编辑 `409` 乐观锁冲突** | 快速连击快捷键（如连按翻转方向 + Ctrl+Z）或同浏览器打开双标签页操作同一会话 | 中（视图过期导致误覆盖） | `SessionRuntime` 互斥锁串行化 + 严格比对 `expected_revision == ledger.revision` | 后端拒绝过期写并返回 `409 REVISION_CONFLICT` + 最新 `StatementLedgerDto`；前端 `shared/api` 统一拦截并合并最新快照，且前端写操作队列化防乱序 | 轻量 Toast 提示「账单状态已同步为最新版本，请确认当前行后重试」，不丢失已成功提交的编辑 | IT-API-02 |
| **FM-07** | **时钟 / 日期边界异常** | 闰年 `02-29` vs 非闰年 `02-29`、跨年 `12-31 → 01-01`、银行倒序账单、无年份日期（`12/05`）、本地时区偏移 | 中（余额链断裂误报、内转/周期计算错乱） | `LocalDate` 严格日历合法性校验（拒绝 `2026-02-29`）；余额链自动正/逆序试算；无时区日期解析 | 倒序账单自动按逆序验算余额链而不改动显示顺序；无年份日期结合账单期起止年份补全（跨年按月份回绕推断）并标 `parse_warning`；全链路禁用 `Date` 时区转换 | 倒序账单正常绿灯通过；缺年份或异常日期行标琥珀色警告引导核对原图 | UT-DOM-02, UT-PB-01 |
| **FM-08** | **金额极端值与异常输入** | 超 `i64::MAX`、多账单汇总逼近 `i128`、`-0.00`、超币种小数位（`1.234` CNY）、千分位错位、科学计数法（`1e5`） | 高（溢出 panic 或静默精度丢失） | 全量使用 `checked_add`/`checked_sub`/`checked_mul`；严格字符级状态机解析器 | `-0.00` 规范化为 `0`；超小数位返回 `FractionalPrecisionExceeded`；溢出返回 `422 INTEGER_OVERFLOW` 并回滚事务 | 行内编辑器标红并给出具体错误原因（如「人民币最多支持 2 位小数」），拒绝提交不合法改动 | UT-DOM-04, UT-PAR-01 |
| **FM-09** | **PNG 物理涂黑未覆盖或元数据剥离失败** | Canvas 缩放取整偏差导致涂黑边缘露像素、或损坏 PNG 块导致解码失败 | **极高（隐私泄露红线）** | Rust `verify_and_strip_png_frames` 独立二次解码验证涂黑区 100% 纯黑 + 白名单 Chunk 重组 | 校验失败时**绝不签发 `SanitizedArtifact`**，阻断后续一切解析与外发（`EgressGuard` 无产物可发） | 阻断确认并高亮异常页码，提示「第 N 页脱敏像素校验未通过，请重新涂黑后确认」 | UT-RED-02, E2E-02 |

### 3.2 故障检测与安全降级恢复流图

```mermaid
flowchart TD
    IN["用户导入文件 / 提交操作"] --> SIZE{"大小 <= 50MB 且<br/>会话内存 <= 200MB ?"}
    SIZE -- "否" --> E413["返回 413 PAYLOAD_TOO_LARGE<br/>保护既有会话不 OOM"]
    SIZE -- "是" --> FMT{"格式 / 编码 /<br/>加密校验通过 ?"}

    FMT -- "加密或损坏" --> DEG_FMT["拒绝入库 · 引导解除密码<br/>或改用 CSV / 截图模式"]
    FMT -- "编码存疑 / 未知 CSV" --> DEG_CSV["降级至手动编码切换 +<br/>CsvColumnMapper 列映射"]
    FMT -- "通过" --> RED["Step 1 本地脱敏<br/>(文本掩码 / Canvas 物理涂黑)"]

    RED --> V_PNG{"PNG 像素 100% 纯黑<br/>且元数据剥离成功 ?"}
    V_PNG -- "否" --> BLK_RED["拒绝签发 SanitizedArtifact<br/>高亮异常页要求重涂"]
    V_PNG -- "是" --> ART["冻结 SanitizedArtifact<br/>强制释放图像 raw_bytes"]

    ART --> EXT{"抽取路径"}
    EXT -- "本地确定性解析" --> PARSE["Rust PDF/CSV 解析器"]
    EXT -- "视觉模型 (BYOK/Ollama)" --> EGR{"EgressGuard 校验<br/>Token + Hash + SSRF ?"}
    EGR -- "任一失败" --> BLK_EGR["返回 422 阻断外发<br/>0 字节出站"]
    EGR -- "通过" --> VIS["调用视觉模型 + ACL 剥离数学字段"]
    VIS -- "超时 / 429 / 畸形 JSON" --> DEG_VIS["标记 Failed · 保留 Artifact<br/>支持重签 Token 重试或切本地解析"]
    VIS -- "成功" --> RECON["Rust 确定性对账引擎<br/>(纯整数 i64/i128)"]
    PARSE --> RECON

    RECON --> STAT{"VerificationStatus"}
    STAT -- "Verified" --> ALLOW["解锁常规导出"]
    STAT -- "Unverifiable" --> ALLOW_U["允许导出 + 附无法验证提示<br/>(永不伪装绿灯)"]
    STAT -- "Mismatch" --> LOCK["锁定常规导出 (422)<br/>高亮断裂点 + 原图对照"]
    LOCK --> FIX["用户编辑 / 翻转方向<br/>(409 冲突自动重同步)"]
    FIX --> RECON
    LOCK -- "显式提交 ForceExportAck<br/>(revision 强一致)" --> FORCE["强制导出 + 顶部强制差额警告<br/>(Beancount 禁出 balance 断言)"]
```

---

## 4. CI 自动化质量门禁（GitHub Actions 流水线规格）

### 4.1 CI 检查矩阵

| Job ID | 执行命令（核心） | 目标范围 | 超时 | 门禁级别 |
| :--- | :--- | :--- | :--- | :--- |
| **`rust-lint-security`** | `cargo fmt --all -- --check`<br>`cargo clippy --workspace --all-targets -- -D warnings`<br>`cargo deny check advisories licenses bans sources` | 全部 7 个 Rust Crate（含 `float_arithmetic` 禁令与 `reqwest` 仅限 `bill-runtime` 禁令） | 10 min | **P0 Blocker** |
| **`rust-test-proptest`** | `PROPTEST_CASES=1000 cargo test --workspace --locked` | L1 单元 + `proptest` + L2 Axum/`EgressGuard`/Fake Vision + L3 Golden Fixtures | 15 min | **P0 Blocker** |
| **`contract-sync-check`** | `cargo test -p bill-server export_ts_bindings`<br>`git diff --exit-code frontend/src/shared/types/generated.ts` | Rust DTO ↔ TypeScript 契约单一真源一致性 | 5 min | **P0 Blocker** |
| **`frontend-lint-unit`** | `npm ci`<br>`npm run lint`（ESLint 含禁 `Number(amount_minor)` / `parseFloat` 规则）<br>`npm run typecheck`（`tsc --noEmit`）<br>`npm run test:unit`（Vitest）<br>`npm audit --audit-level=high` | React + TS 前端 SPA | 8 min | **P0 Blocker** |
| **`e2e-playwright`** | 构建 `bill-server` + 前端产物，启动本地服务与 Fake Vision 桩，运行 `npx playwright test` | L4 全链路 E2E + `<canvas>` 物理像素断言 + `page.route` 零外发 + 零落盘 + 5,000 行滚动帧率 | 15 min | **P0 Blocker** |
| **`static-privacy-audit`** | 脚本扫描（详见 4.2）：<br>1. 除 `bill-runtime` 外禁止出现 `reqwest`/`TcpStream`；<br>2. `bill-server` 默认监听地址必须为 `127.0.0.1`；<br>3. 前端禁止 `localStorage`/`sessionStorage`/`indexedDB` 及外链 CDN；<br>4. `tracing` 日志宏禁止打印敏感结构体 | 全仓源码静态安全审计 | 3 min | **P0 Blocker** |
| **`perf-regression`** | `cargo bench --workspace --no-fail-fast`（校验 P95 阈值与 5,000 行 RSS ≤ 200MB） | `bill-domain` / `bill-parser` / `bill-playbook` / `bill-redaction` | 15 min | **P1 Gate**（PR 告警，Release 必过） |

> **`clippy::float_arithmetic` 精确作用域规则**：
> - `bill-domain`、`bill-playbook`、`bill-export`：**Crate 级全局 `#![deny(clippy::float_arithmetic, clippy::float_cmp, clippy::cast_possible_truncation)]`，零例外**。
> - `bill-redaction`、`bill-parser`：核心财务解析模块同样禁止浮点；仅允许在第三方 PDF/图像渲染适配层（若上游库签名强制要求 `f32` 坐标）对单个转换函数使用带注释的 `#[allow(clippy::float_arithmetic)]` 并立即转为 `i32`（1/100 pt）或 `u16`（0..=10000 万分比）。

### 4.2 静态隐私审计与前端防浮点规则规格

#### 前端 ESLint 自定义规则（`frontend/eslint.config.js`）
```js
// 禁止在前端业务逻辑中将金额/基点转为 JS Number 或浮点解析
"no-restricted-syntax": [
  "error",
  {
    "selector": "CallExpression[callee.name=/^(Number|parseFloat)$/] > MemberExpression[property.name='amount_minor']",
    "message": "INV-03 禁止将 amount_minor 转为 JS Number，请使用 shared/format 基于 BigInt 格式化。"
  },
  {
    "selector": "CallExpression[callee.name='parseFloat']",
    "message": "INV-03 禁止使用 parseFloat 处理财务数值。"
  },
  {
    "selector": "MemberExpression[object.name=/^(localStorage|sessionStorage|indexedDB)$/]",
    "message": "INV-02 默认零落盘模式禁止使用浏览器持久化存储。"
  }
]
```

#### `cargo-deny` 关键防线（`backend/deny.toml`）
```toml
[bans]
# 禁止绕过 bill-runtime 独自引入网络客户端 crate
deny = [
  { name = "ureq", reason = "网络请求必须统一经由 bill-runtime::EgressGuard" },
  { name = "isahc", reason = "网络请求必须统一经由 bill-runtime::EgressGuard" },
  { name = "surf", reason = "网络请求必须统一经由 bill-runtime::EgressGuard" },
  { name = "reqwest", wrappers = ["bill-runtime"], reason = "仅允许 bill-runtime 通过 EgressGuard 使用 reqwest" },
]
```

### 4.3 可直接落仓的 `.github/workflows/ci.yml` 蓝图

```yaml
name: BillBridge CI Gate

on:
  pull_request:
    branches: [main]
  push:
    branches: [main]

concurrency:
  group: ci-${{ github.workflow }}-${{ github.ref }}
  cancel-in-progress: true

env:
  CARGO_TERM_COLOR: always
  RUSTFLAGS: "-D warnings"

jobs:
  rust-lint-security:
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: rustfmt, clippy
      - uses: Swatinem/rust-cache@v2
        with:
          workspaces: backend -> target
      - run: cargo fmt --all -- --check
        working-directory: backend
      - run: cargo clippy --workspace --all-targets -- -D warnings
        working-directory: backend
      - uses: EmbarkStudios/cargo-deny-action@v2
        with:
          manifest-path: backend/Cargo.toml
          command: check advisories licenses bans sources

  rust-test-proptest:
    runs-on: ubuntu-latest
    timeout-minutes: 15
    env:
      PROPTEST_CASES: "1000"
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
        with:
          workspaces: backend -> target
      - run: cargo test --workspace --locked
        working-directory: backend

  contract-sync-check:
    runs-on: ubuntu-latest
    timeout-minutes: 5
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
        with:
          workspaces: backend -> target
      - run: cargo test -p bill-server export_ts_bindings --locked
        working-directory: backend
      - run: git diff --exit-code frontend/src/shared/types/generated.ts

  frontend-lint-unit:
    runs-on: ubuntu-latest
    timeout-minutes: 8
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
        with:
          node-version: "22"
          cache: npm
          cache-dependency-path: frontend/package-lock.json
      - run: npm ci
        working-directory: frontend
      - run: npm run lint
        working-directory: frontend
      - run: npm run typecheck
        working-directory: frontend
      - run: npm run test:unit
        working-directory: frontend
      - run: npm audit --audit-level=high
        working-directory: frontend

  static-privacy-audit:
    runs-on: ubuntu-latest
    timeout-minutes: 3
    steps:
      - uses: actions/checkout@v4
      - name: Audit no unauthorized network egress or external CDN
        run: |
          # 1. 除 bill-runtime 外禁止直接引用 reqwest 或裸 TcpStream
          ! grep -rnE "reqwest::|TcpStream::connect" backend/crates/ --exclude-dir=bill-runtime
          # 2. 前端源码禁止引入外部 CDN 链接
          ! grep -rnE "https?://(cdn\.|unpkg\.|fonts\.googleapis\.|cdnjs\.)" frontend/src/ frontend/index.html
          # 3. 禁止浏览器持久化存储 API
          ! grep -rnE "\b(localStorage|sessionStorage|indexedDB)\b" frontend/src/

  e2e-playwright:
    needs: [rust-lint-security, frontend-lint-unit]
    runs-on: ubuntu-latest
    timeout-minutes: 15
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: actions/setup-node@v4
        with:
          node-version: "22"
          cache: npm
          cache-dependency-path: frontend/package-lock.json
      - uses: Swatinem/rust-cache@v2
        with:
          workspaces: backend -> target
      - run: npm ci && npm run build
        working-directory: frontend
      - run: npx playwright install --with-deps chromium
        working-directory: frontend
      - run: cargo build --release -p bill-server --locked
        working-directory: backend
      - run: npx playwright test
        working-directory: frontend
        env:
          BILL_BRIDGE_BIN: ../backend/target/release/bill-server
```

### 4.4 合入 `main` 分支保护必过条件（Branch Protection Rules）

1. **必须全部通过的 Status Checks**：`rust-lint-security`、`rust-test-proptest`、`contract-sync-check`、`frontend-lint-unit`、`static-privacy-audit`、`e2e-playwright`（共 6 项 P0 门禁，禁止 Admin 绕过）。
2. **Release Tag（`v*.*.*`）附加条件**：额外要求 `perf-regression` 全部指标达标（5,000 行对账 ≤ 3ms、RSS ≤ 200MB）。
3. **测试回归约束**：任何修复 P0/P1 Bug 的 PR 必须附带至少 1 条复现该 Bug 的自动化回归用例（L1/L2/L3/L4 之一）。

---

## 5. 跨文档审查发现的风险阻塞项与验收条件

在通读并交叉比对 `01`～`05` 设计文档后，识别出以下 **5 项正确性/安全/可靠性阻塞项**。**本 PR 已全部关闭**，设计基线可进入实现。

| 编号 | 状态 | 风险类别 | 跨文档发现的问题 | 本 PR 中的关闭方式 |
| :--- | :--- | :--- | :--- | :--- |
| **BLK-01** | **已解决** | **契约一致性 / 正确性** | `01` §5.3 曾约定金额 JSON 含 `"scale": 2`，而 `03` 的 Rust/`MoneyMinorDto` 不含 `scale`。 | 统一为 `03` 线格式 `{ amount_minor, currency }`，金额对象不再携带 `scale`。小数位以 `CurrencyCode::minor_unit_scale()` 为唯一真源，经 `ts-rs` 导出 `CURRENCY_SCALE_MAP`，并由 `contract-sync-check` 校验。`02` 前端 DTO 同步去掉 `scale`。 |
| **BLK-02** | **已解决** | **可靠性 / 内存红线** | `03` 曾写 `raw_bytes` 在 `RedactedConfirmed` 后「可」释放。 | `ConfirmRedaction` 后**强制** `raw_bytes.take()` 并丢弃，触发 `ZeroizeOnDrop`。`ReopenRedaction` 需用户重新导入原始文件。 |
| **BLK-03** | **已解决** | **正确性 / 防 Panic** | `03` 曾定义 `pub struct LocalDate(pub String)`。 | 内部字段改为私有；`parse` / `TryFrom` / 自定义 `Deserialize` 执行公历与闰年校验；非法日期返回 `422 INVALID_DATE`。 |
| **BLK-04** | **已解决** | **安全 / 并发原子性** | 令牌消费缺少锁内原子语义，且 `04` 缺少视觉/加密 PDF 错误码。 | `03`/`04` 规定在 `SessionRuntime` 互斥锁内校验并立即置 `consumed = true`，再释放锁做网络 I/O。`04` §4.2 补齐 `504 VISION_PROVIDER_TIMEOUT`、`502 VISION_SCHEMA_INVALID`、`429 VISION_RATE_LIMITED`、`422 PDF_ENCRYPTED_UNSUPPORTED`。 |
| **BLK-05** | **已解决** | **正确性 / 对账闭环** | `LedgerCommand` 缺少单行印刷余额修正命令。 | `03` 增加 `UpdatePrintedBalance { row_id, new_printed_balance: Option<MoneyTotal> }` 与逆补丁 `RestorePrintedBalance`；`01`/`02` 同步纳入命令栈与就地编辑路径。 |
