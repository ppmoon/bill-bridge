import type {
  BalanceAnchors,
  ReconciliationReportDto,
} from "../../shared/types/generated";
import { formatMoneyDto } from "../../shared/money";

type ReconciliationBannerProps = {
  report: ReconciliationReportDto;
  anchors: BalanceAnchors;
  busy: boolean;
  onJumpToDivergence: (rowId: string) => void;
  onFlipRow: (rowId: string) => void;
  onFlipAll: () => void;
};

function statusCopy(status: ReconciliationReportDto["status"]): {
  title: string;
  icon: string;
  className: string;
} {
  if (status === "verified") {
    return {
      title: "已对平 (Verified)",
      icon: "✓",
      className: "bb-recon-banner bb-recon-verified",
    };
  }
  if (status === "mismatch") {
    return {
      title: "未对平 (Mismatch)",
      icon: "✕",
      className: "bb-recon-banner bb-recon-mismatch",
    };
  }
  return {
    title: "无法验证 (Unverifiable)",
    icon: "?",
    className: "bb-recon-banner bb-recon-unverifiable",
  };
}

export function ReconciliationBanner({
  report,
  anchors,
  busy,
  onJumpToDivergence,
  onFlipRow,
  onFlipAll,
}: ReconciliationBannerProps) {
  const copy = statusCopy(report.status);
  const discrepancy = report.summary_discrepancy;
  const firstCandidate = report.sign_flip_candidates[0] ?? null;

  return (
    <section className={copy.className} aria-live="polite">
      <div className="bb-recon-title">
        <span className="bb-recon-icon" aria-hidden="true">
          {copy.icon}
        </span>
        <strong>{copy.title}</strong>
        {report.status === "mismatch" && discrepancy !== null ? (
          <span className="bb-recon-delta">差额 {formatMoneyDto(discrepancy)}</span>
        ) : null}
        {report.status === "verified" ? (
          <span>账实已对平，差额 0</span>
        ) : null}
        {report.status === "unverifiable" ? (
          <span>无印刷余额列，请人工抽查原行。此状态不会显示为已对平。</span>
        ) : null}
      </div>
      <dl className="bb-recon-metrics">
        <div>
          <dt>期初</dt>
          <dd>
            {anchors.opening_balance === null
              ? "—"
              : formatMoneyDto(anchors.opening_balance)}
          </dd>
        </div>
        <div>
          <dt>流入</dt>
          <dd>{formatMoneyDto(report.inflow_total)}</dd>
        </div>
        <div>
          <dt>流出</dt>
          <dd>{formatMoneyDto(report.outflow_total)}</dd>
        </div>
        <div>
          <dt>期末 / 期望</dt>
          <dd>
            {anchors.closing_balance === null
              ? "—"
              : formatMoneyDto(anchors.closing_balance)}
            {report.expected_closing_balance !== null
              ? ` / ${formatMoneyDto(report.expected_closing_balance)}`
              : ""}
          </dd>
        </div>
      </dl>
      {report.status === "mismatch" ? (
        <div className="bb-recon-actions">
          {report.first_divergence !== null ? (
            <button
              type="button"
              className="bb-btn"
              disabled={busy}
              onClick={() => onJumpToDivergence(report.first_divergence!.row_id)}
            >
              定位首次断裂点 #{report.first_divergence.sequence_no + 1}
            </button>
          ) : null}
          {firstCandidate !== null ? (
            <>
              <span>
                反号嫌疑 #{firstCandidate.sequence_no + 1} ·{" "}
                {formatMoneyDto(firstCandidate.amount)}
              </span>
              <button
                type="button"
                className="bb-btn bb-btn-primary"
                disabled={busy}
                onClick={() => onFlipRow(firstCandidate.row_id)}
              >
                翻转该行方向
              </button>
              <button
                type="button"
                className="bb-btn"
                disabled={busy}
                onClick={onFlipAll}
              >
                整表翻转方向
              </button>
            </>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}
