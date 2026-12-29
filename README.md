# BillBridge

## 项目定位

BillBridge 是本地优先的个人账单脱敏、统一对账与财务分析工作台。支持将银行文本 PDF、扫描 PDF、手机截图、CSV、微信/支付宝账单在本地物理脱敏后统一为标准账单表，30 秒内完成确定性余额对账并运行本地财务分析 Playbook，支持导出至 Actual Budget / Firefly III / Beancount / 标准 CSV。

完整产品需求见 **[docs/PRD.md](docs/PRD.md)**。

## 四条不可突破的护栏

1. **原始账单零上传。** 解析、脱敏、对账、分析全部在本地运行。无远程数据库，默认不落盘。
2. **AI 绝不碰数学运算。** 金额、借贷方向、余额验算与汇总统计全部使用整数分确定性代码完成。AI 仅在脱敏后负责陌生版式/图片结构化提取、分类建议，或按标准字段生成本地分析脚本。
3. **导出与分析门禁。** 有印刷余额但未对平时，默认锁定导出；须显式确认强制导出，并附差额警告。无余额列的账单标为琥珀色「无法验证」，绝不伪装绿灯。
4. **同日同金额绝不自动删除。** 无唯一银行流水号时仅标疑似重复，必须由用户确认。

## 四段式核心工作流

```
本地脱敏 → 统一标准账单格式 → 类 Excel 确定性对账工作台 → 本地确定性财务分析 Playbook
```

1. **本地脱敏**：文本 PDF / CSV 自动识别并掩码敏感字段；扫描件与截图在画布上遮罩后再送解析。
2. **统一标准账单格式**：常规版式本地直出；陌生版式、扫描件与截图在脱敏后交用户自选模型抽取为统一标准 JSON。
3. **类 Excel 确定性对账工作台**：筛选、编辑、合并与整数分实时重算，定位第一处差额突变行。
4. **本地确定性财务分析 Playbook**：订阅排查、支出结构体检、异常与内部转账审计。

## 技术栈

前后端分离：

- **Rust 后端**：本地解析、脱敏、整数分对账、Playbook 与导出。
- **React + TypeScript 前端 SPA**：导入、预览、对账审核台与分析界面。

## 本地运行单二进制

先构建前端静态资源，再编译并启动只监听 `127.0.0.1` 的本地进程。`bill-cli` 会把 `frontend/dist` 打进二进制，启动时生成一次性会话令牌并注入页面。

```bash
cd frontend && npm ci && npm run build
cd ../backend && cargo run -p bill-cli -- --port 8765
```

无头 / CI 环境可加 `--no-open`。`--port 0` 会让系统分配空闲端口，进程会在 stdout 打印 `http://127.0.0.1:<port>`。`Ctrl+C` 会优雅退出并清空内存会话。

默认仍只监听 `127.0.0.1`。容器 / k3s 场景可显式传入 `--bind` 与 `--allow-any-loopback-port`：

```bash
bill-cli --bind 0.0.0.0 --port 8765 --no-open --allow-any-loopback-port
```

`--allow-any-loopback-port` 只放宽已允许主机的端口匹配。默认 `Host` / `Origin` 仍必须是 `127.0.0.1` 或 `localhost`。局域网访问需显式传入可重复的 `--allowed-host`（主机名或 IPv4，不含 scheme / 路径 / 空白）：

```bash
bill-cli --bind 0.0.0.0 --port 8765 --no-open --allow-any-loopback-port \
  --allowed-host 192.168.50.221 --allowed-host n100
```

未配置时，`192.168.50.221:8765` 与 `n100:8765` 仍会被拒绝。会话令牌校验保持不变。

## k3s 部署与访问

在构建机（例如 n150）构建镜像并导入 n100 的 k3s 后，可走 SSH 隧道，或在清单启用局域网访问。

```bash
# 构建机
docker build -t localhost/bill-bridge:v1 .
docker save localhost/bill-bridge:v1 | ssh n100 sudo k3s ctr images import -

# n100
kubectl apply -f deploy/k3s/bill-bridge.yaml

# 访问机：本地端口可与 8765 不同
ssh -L 18765:127.0.0.1:8765 n100
```

然后打开 `http://127.0.0.1:18765`。当前清单把 `hostPort` 开在节点全部网卡的 `8765`，并允许 `Host` 为 `192.168.50.221` 或 `n100`，因此也可从局域网打开 `http://192.168.50.221:8765` 或 `http://n100:8765`。

开发模式仍可分别启动后端与 Vite：

```bash
cd backend && cargo run -p bill-server
cd frontend && npm run dev
```

## 本地运行 6 项 CI 门禁

```bash
# 1. rust-lint-security
cd backend && cargo fmt --all -- --check
cd backend && cargo clippy --workspace --all-targets -- -D warnings
cd backend && cargo deny check advisories licenses bans sources

# 2. rust-test-proptest
cd backend && PROPTEST_CASES=1000 cargo test --workspace --locked

# 3. contract-sync-check
cd backend && cargo test -p bill-server export_ts_bindings --locked
git diff --exit-code frontend/src/shared/types/generated.ts

# 4. frontend-lint-unit
cd frontend && npm ci && npm run lint && npm run typecheck && npm run test:unit && npm audit --audit-level=high

# 5. static-privacy-audit
# 与 .github/workflows/ci.yml 中 static-privacy-audit 作业相同的源码扫描

# 6. e2e-playwright
cd frontend && npm ci && npm run build
cd backend && cargo build --release -p bill-cli --locked
cd frontend && npx playwright install --with-deps chromium && BILL_BRIDGE_BIN=../backend/target/release/bill-cli npm run test:e2e
```


## 研发设计路线图

按 6 步工程设计流程推进。产品需求与 6 份工程设计文档均已完成；跨文档阻塞项 `BLK-01`～`BLK-05` 已在设计基线中关闭。

| 步骤 | 文档 | 内容 | 状态 |
| --- | --- | --- | --- |
| 1 | [`docs/01-domain-model.md`](docs/01-domain-model.md) | 业务领域模型 | 已完成 |
| 2 | [`docs/02-ui-ux-design.md`](docs/02-ui-ux-design.md) | 交互与用户体验 UI/UX | 已完成 |
| 3 | [`docs/03-data-er-state-machines.md`](docs/03-data-er-state-machines.md) | 数据结构、ER 图与状态机 | 已完成 |
| 4 | [`docs/04-system-architecture.md`](docs/04-system-architecture.md) | 系统架构与模块边界 | 已完成 |
| 5 | [`docs/05-core-logic-algorithms.md`](docs/05-core-logic-algorithms.md) | 核心逻辑与算法 | 已完成 |
| 6 | [`docs/06-quality-reliability.md`](docs/06-quality-reliability.md) | 质量指标与可靠性 | 已完成 |

产品需求文档：[`docs/PRD.md`](docs/PRD.md)（已交付）。

## 设计图纸（draw.io）

可编辑源文件与 2x 预览图位于 [`docs/diagrams/`](docs/diagrams/)。

| 图纸 | PNG 预览 | draw.io 源文件 | 对应文档 |
| --- | --- | --- | --- |
| 业务领域模型 | [01-business-domain-model.png](docs/diagrams/01-business-domain-model.png) | [01-business-domain-model.drawio](docs/diagrams/01-business-domain-model.drawio) | [docs/01-domain-model.md](docs/01-domain-model.md) |
| UI/UX 用户任务流 | [02a-ui-ux-user-flow.png](docs/diagrams/02a-ui-ux-user-flow.png) | [02a-ui-ux-user-flow.drawio](docs/diagrams/02a-ui-ux-user-flow.drawio) | [docs/02-ui-ux-design.md](docs/02-ui-ux-design.md) |
| 对账工作台线框 | [02b-ui-ux-workbench-wireframe.png](docs/diagrams/02b-ui-ux-workbench-wireframe.png) | [02b-ui-ux-workbench-wireframe.drawio](docs/diagrams/02b-ui-ux-workbench-wireframe.drawio) | [docs/02-ui-ux-design.md](docs/02-ui-ux-design.md) |
| 内存 ER 图 | [03a-er-diagram.png](docs/diagrams/03a-er-diagram.png) | [03a-er-diagram.drawio](docs/diagrams/03a-er-diagram.drawio) | [docs/03-data-er-state-machines.md](docs/03-data-er-state-machines.md) |
| 核心状态机 | [03b-state-machines.png](docs/diagrams/03b-state-machines.png) | [03b-state-machines.drawio](docs/diagrams/03b-state-machines.drawio) | [docs/03-data-er-state-machines.md](docs/03-data-er-state-machines.md) |
| 系统架构 | [04-system-architecture.png](docs/diagrams/04-system-architecture.png) | [04-system-architecture.drawio](docs/diagrams/04-system-architecture.drawio) | [docs/04-system-architecture.md](docs/04-system-architecture.md) |
| 核心算法 | [05-core-algorithms.png](docs/diagrams/05-core-algorithms.png) | [05-core-algorithms.drawio](docs/diagrams/05-core-algorithms.drawio) | [docs/05-core-logic-algorithms.md](docs/05-core-logic-algorithms.md) |
| 质量 / FMEA / CI | [06-quality-fmea-ci.png](docs/diagrams/06-quality-fmea-ci.png) | [06-quality-fmea-ci.drawio](docs/diagrams/06-quality-fmea-ci.drawio) | [docs/06-quality-reliability.md](docs/06-quality-reliability.md) |
