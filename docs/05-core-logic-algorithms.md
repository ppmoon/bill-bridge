# 05. 核心业务逻辑与确定性算法（Core Logic & Algorithms）— BillBridge

- **适用仓库**：`ppmoon/bill-bridge`
- **上游基线**：`docs/01-domain-model.md`、`docs/03-data-er-state-machines.md`、`docs/04-system-architecture.md`
- **硬性前提**：本文档所有财务、统计、容差与阈值算法**严格禁止使用浮点数（`f32`/`f64`）**，全链路采用 `i64`/`i128` 整数分与 `BasisPoints(i32)`（万分比，10000 = 100.00%）定点数实现，确保 `bill-domain` 与 `bill-playbook` 通过 `#![deny(clippy::float_arithmetic)]`。

![BillBridge 核心算法总览](diagrams/05-core-algorithms.png)

[draw.io 源文件](diagrams/05-core-algorithms.drawio)

---

## 1. 本地脱敏算法（`bill-redaction`）

### 1.1 文本/CSV 编码探测与流式脱敏

#### Rust 核心签名

```rust
pub fn detect_and_decode_text(raw: &RawDocumentBytes) -> Result<(String, TextEncoding), RedactionError>;
pub fn redact_text_preserving_columns(
    input: &str,
    policy: &TextRedactionPolicy,
) -> (String, RedactionAuditSummary);
```

#### 算法流程

1. **编码探测（确定性优先级）**：
   - 检查前 3 字节是否为 UTF-8 BOM (`0xEF, 0xBB, 0xBF`) → 剥离 BOM 并按 UTF-8 解码，标记 `TextEncoding::Utf8Bom`。
   - 否则尝试严格 `std::str::from_utf8(bytes)` → 成功则标记 `TextEncoding::Utf8`。
   - 否则使用 `encoding_rs::GB18030.decode(bytes)` 解码（兼容微信/支付宝/国内银行历史导出 CSV），若 `had_errors == false`（或错误替换字符占比 `< 1%`）则标记 `TextEncoding::Gb18030`，否则返回 `UnsupportedEncoding`。
2. **高精度正则 + 校验位二次验证（降低误杀流水号）**：
   - **银行卡号（13–19 位数字，允许空格/连字符分隔）**：提取纯数字后必须通过 **Luhn 校验算法** 才执行掩码，替换为 `****<后4位>`（保留尾号便于多卡区分），避免误杀银行 16–20 位普通流水号。
   - **中国大陆身份证号（18 位）**：匹配正则后校验出生日期合法性 + **GB 11643-1999 模 11 校验位**（加权 `[7,9,10,5,8,4,2,1,6,3,7,9,10,5,8,4,2]`，余数映射 `['1','0','X','9','8','7','6','5','4','3','2']`），通过才替换为 `[ID_REDACTED]`。
   - **手机号**：匹配独立数字边界内的 `1[3-9]\d{9}`（前后非数字），替换为 `1** **** <后4位>`。
   - **姓名/自定义关键词**：使用 `aho-corasick` 自动机一次线性扫描替换，占位符为 `[REDACTED]`。
3. **CSV 列结构保护**：
   - 所有掩码占位符严格仅含 ASCII 字母、数字、下划线、星号与方括号，**绝不引入 `,`、`\n`、`\r`、`"`**，确保脱敏后 CSV 行列对齐完全不变。

- **复杂度**：编码探测 $O(N)$，Luhn/身份证校验 + Aho-Corasick 扫描均为单趟 $O(N)$。
- **边界条件**：被双引号包裹的 CSV 字段内含换行符时按字符流处理不破坏引号配对；长度为 0 或单字符的自定义关键词自动忽略，防止灾难性全量替换。

### 1.2 图像 / 扫描 PDF 物理脱敏检验与元数据剥离

```rust
pub fn verify_and_strip_png_frames(
    frames: Vec<Vec<u8>>,
    expected_regions: &[PageFrame],
) -> Result<SanitizedArtifact, RedactionError>;
```

1. **PNG 签名与块级净化**：校验魔数 `\x89PNG\r\n\x1a\n`，遍历所有 PNG Chunk，**强制丢弃全部非渲染元数据块**（`tEXt`、`iTXt`、`zTXt`、`eXIf`、`tIME` 等），仅保留 `IHDR`、`PLTE`、`tRNS`、`IDAT`、`IEND` 及必要色彩块，重新打包为规范 PNG 字节流。
2. **物理涂黑像素校验**：解码像素缓冲，对 `expected_regions` 中每个 `RedactionRegion.bbox_norm` 映射回像素矩形 `[px0..px1, py0..py1]`（内缩 1px 容忍取整边界），验证矩形内 100% 像素均为纯黑不透明（`R == 0 && G == 0 && B == 0 && A == 255`）。若校验失败则拒绝签发 `SanitizedArtifact`，防止前端 `<canvas>` 漏覆盖。
3. **不可变哈希签发**：对所有净化后的 PNG 帧按页序拼接计算 `SHA-256`，生成 `sanitized_hash`。

- **复杂度**：$O(\sum W_p \times H_p)$，10 页 1080p 账单约 80–150ms。

---

## 2. 多源账单解析与统一抽取算法（`bill-parser`）

### 2.1 文本 PDF 坐标聚类表抽取

```rust
pub struct TextSpan {
    pub page_index: u32,
    pub x0_cp: i32, pub y0_cp: i32, pub x1_cp: i32, pub y1_cp: i32, // 单位：1/100 pt 整数坐标
    pub font_height_cp: i32,
    pub text: String,
}

pub fn extract_pdf_table(spans: &[TextSpan]) -> Result<ExtractedStatementDraft, ParseError>;
```

1. **Y 轴行聚类**：
   - 计算全页 `font_height_cp` 的整数中位数 `h_med`；行聚类容差 `y_tol = h_med * 45 / 100`。
   - 按 `(page_index, y_center)` 排序后贪心归并：`|span.y_center - current_row.y_center| <= y_tol` 归入同一物理行，行内按 `x0_cp` 升序排列。
2. **表头定位与 X 轴列边界推断**：
   - 扫描前 20 行寻找命中至少 3 个表头词典键（`日期/Date`, `摘要/交易对手/Description`, `收入/贷/Credit`, `支出/借/Debit`, `金额/Amount`, `余额/Balance`）的行作为表头。
   - 由表头各 Span 的 `[x0, x1]` 中点切分初始列区间，再对数据区做 X 轴投影谷值微调，将每个数据行 Span 归属到对应列。
3. **跨行折行描述合并**：
   - 若当前物理行满足 `date_col.is_empty() && amount_cols.is_empty() && balance_col.is_empty()` 且紧跟在合法交易行之后（非页眉/页脚/合计行），将其文本拼接到上一交易行的 `description`，并更新其 `SourceAnchor::PdfImageBox` 为两者的**联合包围盒** `[min(x0), min(y0), max(x1), max(y1)]`（同页内）。

- **复杂度**：$O(S \log S)$（$S$ 为 PDF 文本 Span 数）。
- **边界条件**：跨页重复表头自动识别并跳过；页尾 `本页小计 / Total` 行命中汇总黑名单正则后丢弃（绝不作为交易行入表）。

### 2.2 中英文金额字符串确定性解析为 `MoneyMinor(i64)`

```rust
pub fn parse_money_minor(
    raw: &str,
    currency: CurrencyCode,
) -> Result<(MoneyMinor, Option<CashflowDirection>), MoneyParseError>;
```

```text
1. trim 空白，剥离币种符号（¥/￥/$/€/£/HK$/CNY/USD）与千分位逗号 `,` 及空格。
2. 识别符号与借贷标记：
   - 会计括号 "(123.45)" 或前导 "-" 或后缀 "借"/"DR" -> negative_sign = true, dir_hint = Some(Outflow)
   - 前导 "+" 或后缀 "贷"/"CR"                    -> negative_sign = false, dir_hint = Some(Inflow)
3. 仅允许纯 ASCII 数字与最多一个小数点 `.`；拆分为 (int_part, frac_part)。
4. 设 scale = currency.minor_unit_scale()（如 CNY=2, JPY=0）：
   - 若 frac_part 长度 > scale：检查超出部分是否全为 '0'，若存在非零数字返回 FractionalPrecisionExceeded 错误（不静默四舍五入）。
   - 若 frac_part 长度 < scale：右侧补 '0' 至 scale 位。
5. 纯整数累积：
   - total: i64 = 0
   - 对 int_part + padded_frac 的每个数字 d：
       total = total.checked_mul(10)?.checked_add(d as i64)?
6. 返回 (MoneyMinor { amount_minor: total, currency }, dir_hint)。
```

- **边界条件**：`"0"` / `"0.00"` 合法解析为 `0`；空串或 `"--"` 返回 `EmptyAmount`；超出 `i64::MAX` 触发 `IntegerOverflow` 而非回绕。

### 2.3 CSV 确定性解析（微信 / 支付宝 / 通用银行）

1. **前言行跳过**：逐行扫描（兼容 RFC 4180 引号内换行），直到某行清洗后命中预设方言表头（微信：`交易时间 + 交易类型 + 交易对方 + 收/支 + 金额(元)`；支付宝：`交易时间 + 交易分类 + 交易对方 + 收/支 + 金额`；通用银行：至少命中日期+金额两列）。
2. **表尾汇总行截断**：遇到分隔符行（如 `---`）或首列匹配 `合计|总计|共\d+笔` 时立即终止数据读取。
3. **平台特殊状态处理**：微信/支付宝中的 `交易关闭`、`退款失败` 或 `收/支 == "不计收支"` 行保留在表中以便审计，但默认置 `audit_status = RowAuditStatus::Excluded` 并写入 `notes`，不污染收支汇总。

### 2.4 BYOK / Ollama 视觉模型 ACL 抽取

- 严格要求模型返回 JSON 对象 `{ "institution", "currency", "opening_balance_raw", "closing_balance_raw", "has_printed_balance_column", "rows": [...] }`。
- **ACL 防腐规则（INV-04）**：使用 `serde` 仅反序列化上述白名单字符串字段，**自动丢弃模型可能附带的任何 `total_inflow`、`total_outflow`、`calculated_balance`、`row_count` 字段**；所有金额与日期经由 2.2 节确定性解析器转换，单行解析失败时保留原文本至 `parse_warnings` 并隔离该行供用户原图对照修正。

---

## 3. 确定性余额对账与根因诊断引擎（`bill-domain`）

### 3.1 账单级汇总与逐行余额链验算

```rust
pub fn evaluate_reconciliation(ledger: &StatementLedger) -> ReconciliationReport;
```

#### 算法步骤

1. **验证能力判定（INV-05）**：
   - 若 `!ledger.metadata.has_printed_balance_column` 且 `balance_anchors.opening_balance.is_none()` 且 `balance_anchors.closing_balance.is_none()`：
     - 仍精确计算 `inflow_total` 与 `outflow_total`（`i128` 累加所有 `Active` 行），但强制返回 `status = VerificationStatus::Unverifiable`，`summary_discrepancy = None`，`first_divergence = None`。
2. **时间序方向自动判定（支持银行倒序账单）**：
   - 若账单中同时有 ≥ 2 行含 `printed_balance`，分别按 `sequence_no` 正序与逆序试算相邻印刷余额命中数 `hit_asc` 与 `hit_desc`；若 `hit_desc > hit_asc` 则以逆序作为时间正序执行余额链验算（不改变用户看到的原始 `sequence_no` 顺序）。
3. **账单级汇总验算（全 `i128` `checked_add`/`checked_sub`）**：
   - `inflow_total = sum(row.amount.amount_minor as i128 for row in active_rows if Inflow)`
   - `outflow_total = sum(row.amount.amount_minor as i128 for row in active_rows if Outflow)`
   - 若 `opening_balance` 存在：`expected_closing = opening_balance + inflow_total - outflow_total`
   - 若 `closing_balance` 存在：`summary_discrepancy = expected_closing - closing_balance`
4. **逐行余额链与「继承差额」隔离算法**：
   - 维护两个独立跟踪量：
     - `running_expected: i128`（从 `opening_balance` 起连续累加，记录累计偏移）
     - `prev_printed: Option<i128>`（上一条带印刷余额行的真实印刷值，用于隔离单步误差）
   - 对时间正序的每条 `Active` 行 `row`：
     - `delta = row.amount.signed_delta(row.direction)`
     - `running_expected += delta`
     - 若 `row.printed_balance == Some(pb)`：
       - 计算**局部单步差额**：`local_err = prev_printed.map(|p| p + delta - pb).unwrap_or(running_expected - pb)`
       - 若 `local_err != 0` 且 `first_divergence.is_none()`：记录 `DivergencePoint { row_id, sequence_no, expected_running_balance: running_expected, printed_balance: pb, step_discrepancy: local_err }`。
       - 若 `local_err == 0 && (running_expected - pb) != 0`：该行自身无误，仅继承上游差额，**不标为新断裂点**（避免单点错误污染整张表）。
       - 更新 `prev_printed = Some(pb)`。
5. **三态结果判定**：
   - 若 `summary_discrepancy == Some(0)`（或无汇总锚点时余额链全程 `local_err == 0`）且 `first_divergence.is_none()` → `VerificationStatus::Verified`；
   - 否则 → `VerificationStatus::Mismatch`。

- **复杂度**：$O(N)$ 时间，$O(1)$ 额外空间（不计诊断候选列表）。

### 3.2 差额根因诊断（纯整数启发式）

当 `status == Mismatch` 时，取目标差额 `D`（优先取 `first_divergence.step_discrepancy`，若无逐行余额则取 `summary_discrepancy`）：

| 诊断类型 | 确定性判定条件（全 `i128`） | 置信度 | 建议操作 |
| :--- | :--- | :--- | :--- |
| **单行借贷反号** | 存在 `Active` 行满足 `2 * row.signed_delta() == D`（即翻转该行方向后差额精确归零） | **High** | 高亮该行并提供「一键翻转借贷方向」 |
| **单行多录/疑似重复** | 存在 `Active` 行满足 `row.signed_delta() == D` | **Medium** | 提示核对该行是否多录或重复，对照原图确认 |
| **单行漏录提示** | 无匹配行时，输出精确缺失金额 `|D|` 与缺失方向（`D < 0` 缺收入，`D > 0` 缺支出） | **Medium** | 提示在断裂点附近核对原图是否漏抽一行 |
| **数字换位 / 小数点错位** | `D != 0 && D % 9 == 0`（十进制相邻位互换或小数点移一位必为 9 的倍数） | **Low (Info)** | 提示检查断裂行附近金额是否存在 OCR 换位或少/多一位小数 |

### 3.3 疑似重复检测（严守 INV-07）

```rust
pub fn detect_duplicates(rows: &mut [TransactionRow]) -> Vec<DuplicateCluster>;
```

1. **Tier 1 · 精确流水号重复**：对 `external_ref_id.is_some()` 的行按 `external_ref_id` 分组，组大小 ≥ 2 标为 `DuplicateFlag::ExactRefDuplicate { resolution: Pending }`。
2. **Tier 2 · 启发式疑似重复（无唯一流水号）**：
   - 按 `(booking_date, currency, amount_minor, direction)` 分桶（仅 `external_ref_id.is_none()` 的行）。
   - 桶内 ≥ 2 行时，计算规范化商户词集合的整数 Jaccard 相似度：`sim_bps = (intersection * 10000) / union`（两者均空时视作 `10000`）。
   - `sim_bps >= 5000` 的行归入同一 `cluster_id`，写入 `DuplicateFlag::SuspectedDuplicate { cluster_id, resolution: Pending }`。
3. **铁律**：本函数**绝不修改 `audit_status`、绝不删除任何行**；已由用户裁决为 `MarkedDistinct` 或 `ConfirmedDuplicate` 的行在重跑检测时保留其既有裁决，不覆盖用户决定。

- **复杂度**：分桶 $O(N)$，同日同金额小桶内两两比较接近 $O(N)$。

---

## 4. 多账单合并与跨源内部转账配对算法（`bill-domain`）

### 4.1 逻辑合并视图与多币种隔离（INV-08）

- `MergedLedgerView` 按 `StatementId` 集合动态聚合所有 `Active` 行，按 `(booking_date, statement_id, sequence_no)` 排序输出统一视图。
- 所有合计指标强制输出为 `BTreeMap<CurrencyCode, CurrencyRollup>`；严禁在无用户显式汇率表时将不同币种金额相加。

### 4.2 跨源内部转账一对一最优配对

```rust
pub fn detect_internal_transfers(ledgers: &[&StatementLedger]) -> Vec<InternalTransferPair>;
```

1. **候选边生成**：
   - 将所有跨不同 `StatementId` 的 `Active` 行按 `(currency, amount_minor)` 分桶（金额完全相等才可能为本金内转）。
   - 在每个桶内，枚举 `(out_row in stmt_a, in_row in stmt_b)`，要求 `stmt_a != stmt_b`、`out_row.direction == Outflow`、`in_row.direction == Inflow`，且日历间隔 `gap = |days(out_row.booking_date, in_row.booking_date)| <= 2`。
2. **确定性整数打分（`0..=100`）**：
   - 日期接近度：`gap == 0` 得 `+40`，`gap == 1` 得 `+25`，`gap == 2` 得 `+10`。
   - 渠道/转账关键词命中（`转账|提现|充值|零钱|信用卡还款|财付通|支付宝|微信支付|银联入账`）：双边命中 `+40`，单边命中 `+20`。
   - 账户别名/尾号交叉提及：`+20`。
   - 过滤掉总分 `< 50` 的弱候选。
3. **一对一防错配约束**：
   - 同一笔交易行只能归属一个 `InternalTransferPair`。
   - 将所有候选边按 `(score DESC, gap ASC, out_row.id ASC, in_row.id ASC)` 排序后执行确定性贪心二分匹配（同一金额桶内若存在多笔相同分值，优先匹配日期差最小者），保证结果 100% 可复现且不会出现多对一错配。
   - 生成的配对初始状态均为 `TransferPairStatus::Suggested`，由用户人工确认后才在 Playbook 2 中剔除。

- **复杂度**：$O(N + E \log E)$，$E$ 为同币种同金额跨账单候选边数。

---

## 5. 3 个内置确定性财务分析 Playbook 算法（`bill-playbook`）

> 所有 Playbook 均在 `results_by_currency: BTreeMap<CurrencyCode, _>` 内按币种独立运行（INV-08），并强制继承会话的 `DataTrustBanner`。

### 5.1 Playbook 1 · 隐形订阅与周期扣费排查

1. **商户名规范化**：转小写 → 剔除支付渠道前缀（`财付通-`、`支付宝-`、`微信支付-`、`APPLE.COM/BILL` 归一）→ 去除尾部纯数字门店号/订单号与多余标点。
2. **分组与金额稳定度判定（±5% 整数容差）**：
   - 按 `(currency, normalized_merchant)` 收集全部 `Active` `Outflow` 行，要求出现次数 `>= 2`。
   - 计算组内金额整数中位数 `m`；过滤保留满足 `|amt - m| * 10000 <= m * 500` 的行（仍须 `>= 2` 笔）。
3. **周期区间判定**：
   - 对命中行按 `booking_date` 升序计算相邻日期间隔 `d_1, d_2, ..., d_{k-1}`（单位：天）。
   - 定义 5 个周期桶：`Weekly [6..=8]`、`Biweekly [13..=15]`、`Monthly [27..=33]`、`Quarterly [85..=96]`、`Yearly [355..=375]`。
   - 找到命中数最多的桶；要求命中率 `hit_count * 10000 >= total_intervals * 7500`（≥ 75%），且总跨度覆盖至少 1 个完整周期。
4. **年化成本估算（纯 `i128`）**：
   - `annualized_cost = m as i128 * cadence_multiplier`（`Weekly=52, Biweekly=26, Monthly=12, Quarterly=4, Yearly=1`）。

### 5.2 Playbook 2 · 支出结构、固定/弹性消费与储蓄率体检

1. **口径净化**：
   - 仅纳入 `Active` 行；
   - 若 `scope.exclude_confirmed_internal_transfers == true`，剔除已 `Confirmed` 的 `InternalTransferPair` 双边行；
   - 对 Playbook 3 已配对的退款冲销，在净支出中扣减对应退款额，避免「买了又退」虚增消费与收入。
2. **整数基点指标计算（零浮点）**：
   - 整数四舍五入辅助函数：`div_round_half_away(num: i128, denom: i128) -> i32`：
     `let half = denom / 2; ((num * 10000 + if num >= 0 { half } else { -half }) / denom) as i32`
   - `net_savings = total_inflow - total_outflow`
   - `savings_rate_bps = if total_inflow > 0 { Some(BasisPoints { bps: div_round_half_away(net_savings, total_inflow) }) } else { None }`
   - 分类占比：`share_bps = div_round_half_away(cat_outflow, total_outflow)`（`total_outflow == 0` 时为 `0`）。
   - 固定 vs 弹性消费：凡 `category.is_fixed_expense == Some(true)` 或命中 Playbook 1 周期订阅的支出计入「固定消费」，其余计入「弹性消费」。

### 5.3 Playbook 3 · 异常 / 重复 / 退款 / 内转审计

1. **纯整数中位数 + MAD（绝对中位差）大额异常检测**：
   - 对同币种下每个分类（若该分类样本数 `< 5` 则回退至同币种全局支出集）提取所有 `Outflow` 金额排序数组 `A`：
     - 整数中位数 `M = A[n / 2]`（偶数取 `(A[n/2 - 1] + A[n/2]) / 2`）。
     - 计算绝对偏差数组 `dev_i = |A[i] - M|` 并排序取中位数 `MAD`。
     - 异常判定（零浮点、零除零风险）：若 `x > M` 且 `(x - M) * 100 >= max(MAD * 350, M * 200)`（即高出中位数至少 `3.5 × MAD`，且当多数金额相同导致 `MAD == 0` 时至少高出中位数 `2×`），则标为 `LargeOutlier`。
2. **退款冲销配对**：
   - 在同一币种内，寻找 `Outflow` 与其后 `[0..=30]` 天内的 `Inflow`，满足规范化商户相同（或摘要含 `退款|冲正|Refund` 且商户词有交集）且 `inflow.amount <= outflow.amount`：
     - 相等 → `FullRefund`；严格小于 → `PartialRefund`；
     - 按日期最近优先做 1-to-1 配对。
3. **审计清单汇总**：输出全部未决 `SuspectedDuplicate` 聚类、建议 `InternalTransferPair` 及 `Excluded`（如交易关闭、信用卡还款）审计列表。

---

## 6. 确定性导出格式化算法（`bill-export`）

### 6.1 无损整数分格式化（零浮点）

```rust
pub fn format_money_total(total: MoneyTotal) -> String {
    let scale = total.currency.minor_unit_scale();
    let neg = total.amount_minor < 0;
    let abs: u128 = total.amount_minor.unsigned_abs();
    let sign = if neg { "-" } else { "" };
    if scale == 0 {
        return format!("{sign}{abs}");
    }
    let factor: u128 = 10u128.pow(scale as u32);
    let whole = abs / factor;
    let frac = abs % factor;
    format!("{sign}{whole}.{frac:0width$}", width = scale as usize)
}
```

### 6.2 CSV 公式注入（CSV Injection）防护

- 在渲染 `StandardCsv` / `ActualBudgetCsv` / `FireflyIiiCsv` 时，对任意文本单元格（`counterparty`, `description`, `category`, `notes`）：
  - 若去除前导空白后的首字符属于 `['=', '+', '-', '@', '\t', '\r']`，强制在原串前插入单引号 `'`；
  - 随后按 RFC 4180 执行双引号转义（`"` → `""`）并包裹双引号，杜绝 Excel/Numbers 打开导出 CSV 时触发公式执行。

### 6.3 Actual Budget OFX `FITID` 确定性生成

- 为保证用户重复导出导入 Actual Budget 时幂等去重，同时不误合并同日同金额两笔真实交易：
  - 若行具备银行唯一流水号 `external_ref_id`，直接取 `SHA-256("ref|" + account_label + "|" + external_ref_id)` 前 32 位十六进制；
  - 否则按 `(account_label, booking_date, direction, amount_minor, normalized_counterparty)` 统计当日出现序号 `ordinal = 0, 1, 2, ...`，取 `SHA-256("ord|" + key + "|" + ordinal)` 前 32 位十六进制作为 `FITID`。

### 6.4 Beancount 复式记账借贷平衡与门禁警告

- 每条 `Active` 交易生成两腿分录：
  - `Assets:<Account>` 记 `signed_delta`（整数分格式化）；
  - 对应 `Expenses:<Category>` 或 `Income:<Category>` 记 `-signed_delta`；
  - 写入前断言 `leg1 + leg2 == 0`（编译/运行期双重保证借贷平衡）。
- **余额断言与门禁联动**：
  - 仅当 `VerificationStatus::Verified` 且 `closing_balance` 存在时，在文件末尾追加 `YYYY-MM-DD balance Assets:<Account> <closing> <CUR>`（日期为账期末日 +1 天，符合 Beancount 语义）；
  - 若为 `ForceAllowedWithMismatchWarning`，文件顶部强制写入 `; WARNING: Statement <name> has reconciliation discrepancy <delta> <CUR> (acknowledged at <utc>)`，且**不生成 `balance` 断言**，避免掩盖未对平差额。
