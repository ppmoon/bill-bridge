import { useMemo, useState } from "react";
import type {
  CurrencyCode,
  InternalTransferPairDto,
  PlaybookRunResponseDto,
} from "../../shared/types/generated";
import { formatBasisPoints, formatMoneyDto } from "../../shared/money";

type PlaybookTab = "1" | "2" | "3";

type PlaybookDashboardProps = {
  result: PlaybookRunResponseDto;
  onJumpToRow: (statementId: string, transactionId: string) => void;
};

function currencyKeys(result: PlaybookRunResponseDto): CurrencyCode[] {
  const keys = new Set<CurrencyCode>();
  for (const key of Object.keys(result.playbook1.results_by_currency)) {
    keys.add(key as CurrencyCode);
  }
  for (const key of Object.keys(result.playbook2.results_by_currency)) {
    keys.add(key as CurrencyCode);
  }
  for (const key of Object.keys(result.playbook3.results_by_currency)) {
    keys.add(key as CurrencyCode);
  }
  return [...keys];
}

export function PlaybookDashboard({ result, onJumpToRow }: PlaybookDashboardProps) {
  const currencies = useMemo(() => currencyKeys(result), [result]);
  const [tab, setTab] = useState<PlaybookTab>("1");
  const [currency, setCurrency] = useState<CurrencyCode | null>(currencies[0] ?? null);
  const activeCurrency = currency ?? currencies[0] ?? null;

  const pb1 =
    activeCurrency === null
      ? null
      : (result.playbook1.results_by_currency[activeCurrency] ?? null);
  const pb2 =
    activeCurrency === null
      ? null
      : (result.playbook2.results_by_currency[activeCurrency] ?? null);
  const pb3 =
    activeCurrency === null
      ? null
      : (result.playbook3.results_by_currency[activeCurrency] ?? null);

  return (
    <section className="bb-stage">
      <h2>财务分析 Playbook</h2>
      <p className="bb-muted">多币种分组隔离，不做隐式汇率换算。</p>
      <div className="bb-toolbar">
        {currencies.map((code) => (
          <button
            key={code}
            type="button"
            className={code === activeCurrency ? "bb-btn bb-btn-primary" : "bb-btn"}
            onClick={() => setCurrency(code)}
          >
            {code}
          </button>
        ))}
      </div>
      <div className="bb-toolbar">
        <button
          type="button"
          className={tab === "1" ? "bb-btn bb-btn-primary" : "bb-btn"}
          onClick={() => setTab("1")}
        >
          Playbook 1 · 隐形订阅
        </button>
        <button
          type="button"
          className={tab === "2" ? "bb-btn bb-btn-primary" : "bb-btn"}
          onClick={() => setTab("2")}
        >
          Playbook 2 · 收支与储蓄率
        </button>
        <button
          type="button"
          className={tab === "3" ? "bb-btn bb-btn-primary" : "bb-btn"}
          onClick={() => setTab("3")}
        >
          Playbook 3 · 异常与内转审计
        </button>
      </div>

      {activeCurrency === null ? (
        <p className="bb-muted">当前范围没有可展示的币种分组。</p>
      ) : null}

      {tab === "1" && pb1 !== null ? (
        pb1.subscriptions.length === 0 ? (
          <p>未发现周期性订阅。</p>
        ) : (
          <table className="bb-sample-table">
            <thead>
              <tr>
                <th>商户</th>
                <th>周期</th>
                <th>单次金额</th>
                <th>年化估算</th>
                <th>命中</th>
              </tr>
            </thead>
            <tbody>
              {pb1.subscriptions.map((item) => (
                <tr key={`${item.normalized_merchant}-${item.inferred_cadence}`}>
                  <td>{item.normalized_merchant}</td>
                  <td>{item.inferred_cadence}</td>
                  <td className="bb-num">{formatMoneyDto(item.typical_amount)}</td>
                  <td className="bb-num">{formatMoneyDto(item.annualized_cost)}</td>
                  <td>
                    {item.occurrence_row_ids.map((ref) => (
                      <button
                        key={`${ref.statement_id}-${ref.transaction_id}`}
                        type="button"
                        className="bb-btn"
                        onClick={() => onJumpToRow(ref.statement_id, ref.transaction_id)}
                      >
                        查看原行
                      </button>
                    ))}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )
      ) : null}

      {tab === "2" && pb2 !== null ? (
        <div>
          <div className="bb-kpi-grid">
            <article>
              <h3>总流入</h3>
              <p className="bb-num">{formatMoneyDto(pb2.total_inflow)}</p>
            </article>
            <article>
              <h3>总流出</h3>
              <p className="bb-num">{formatMoneyDto(pb2.total_outflow)}</p>
            </article>
            <article>
              <h3>净储蓄</h3>
              <p className="bb-num">{formatMoneyDto(pb2.net_savings)}</p>
            </article>
            <article>
              <h3>储蓄率</h3>
              <p className="bb-num">
                {pb2.savings_rate_bps === null
                  ? "—（无流入）"
                  : formatBasisPoints(pb2.savings_rate_bps.bps)}
              </p>
            </article>
          </div>
          <p>
            固定支出 {formatBasisPoints(pb2.fixed_share_bps.bps)} · 可选支出{" "}
            {formatBasisPoints(pb2.discretionary_share_bps.bps)}
          </p>
          <div className="bb-share-bar" aria-hidden="true">
            <span style={{ width: `${Math.min(100, Math.trunc(pb2.fixed_share_bps.bps / 100))}%` }} />
          </div>
          <table className="bb-sample-table">
            <thead>
              <tr>
                <th>分类</th>
                <th>笔数</th>
                <th>金额</th>
                <th>占比</th>
              </tr>
            </thead>
            <tbody>
              {pb2.category_breakdown.map((item) => (
                <tr key={item.category}>
                  <td>{item.category}</td>
                  <td>{item.row_count}</td>
                  <td className="bb-num">{formatMoneyDto(item.total_outflow)}</td>
                  <td className="bb-num">{formatBasisPoints(item.share_bps.bps)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : null}

      {tab === "3" && pb3 !== null ? (
        <div className="bb-playbook3">
          <h3>异常发现</h3>
          {pb3.anomalies.length === 0 ? (
            <p className="bb-muted">未发现大额异常。</p>
          ) : (
            <ul>
              {pb3.anomalies.map((item) => (
                <li key={item.row.transaction_id}>
                  {item.kind} · {formatMoneyDto(item.amount)} · {item.category}{" "}
                  <button
                    type="button"
                    className="bb-btn"
                    onClick={() =>
                      onJumpToRow(item.row.statement_id, item.row.transaction_id)
                    }
                  >
                    定位原行
                  </button>
                </li>
              ))}
            </ul>
          )}
          <h3>未裁决疑似重复</h3>
          {pb3.pending_suspected_duplicates.length === 0 ? (
            <p className="bb-muted">没有待裁决的疑似重复。</p>
          ) : (
            <ul>
              {pb3.pending_suspected_duplicates.map((cluster) => (
                <li key={cluster.cluster_id}>
                  簇 {cluster.cluster_id} · {cluster.row_ids.length} 行
                  {cluster.row_ids[0] !== undefined ? (
                    <button
                      type="button"
                      className="bb-btn"
                      onClick={() =>
                        onJumpToRow(
                          cluster.row_ids[0]!.statement_id,
                          cluster.row_ids[0]!.transaction_id,
                        )
                      }
                    >
                      前往裁决
                    </button>
                  ) : null}
                </li>
              ))}
            </ul>
          )}
          <h3>30 日退款 / 冲正配对</h3>
          {pb3.refund_pairs.length === 0 ? (
            <p className="bb-muted">未发现退款配对。</p>
          ) : (
            <ul>
              {pb3.refund_pairs.map((pair) => (
                <li key={`${pair.outflow.transaction_id}-${pair.inflow.transaction_id}`}>
                  {pair.kind} · {formatMoneyDto(pair.outflow_amount)} →{" "}
                  {formatMoneyDto(pair.inflow_amount)} · 间隔 {pair.date_gap_days} 天
                </li>
              ))}
            </ul>
          )}
        </div>
      ) : null}

      <InternalTransferTable pairs={result.internal_transfers} onJumpToRow={onJumpToRow} />
    </section>
  );
}

function InternalTransferTable({
  pairs,
  onJumpToRow,
}: {
  pairs: InternalTransferPairDto[];
  onJumpToRow: (statementId: string, transactionId: string) => void;
}) {
  return (
    <div>
      <h3>内部转账配对</h3>
      {pairs.length === 0 ? (
        <p className="bb-muted">未匹配到内部转账。</p>
      ) : (
        <table className="bb-sample-table">
          <thead>
            <tr>
              <th>金额</th>
              <th>间隔天数</th>
              <th>状态</th>
              <th>流出</th>
              <th>流入</th>
            </tr>
          </thead>
          <tbody>
            {pairs.map((pair) => (
              <tr key={pair.id}>
                <td className="bb-num">{formatMoneyDto(pair.amount)}</td>
                <td>{pair.date_gap_days}</td>
                <td>{pair.status}</td>
                <td>
                  <button
                    type="button"
                    className="bb-btn"
                    onClick={() =>
                      onJumpToRow(pair.outflow_statement_id, pair.outflow_row_id)
                    }
                  >
                    查看出流行
                  </button>
                </td>
                <td>
                  <button
                    type="button"
                    className="bb-btn"
                    onClick={() =>
                      onJumpToRow(pair.inflow_statement_id, pair.inflow_row_id)
                    }
                  >
                    查看流入行
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}
