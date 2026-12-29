import { useState } from "react";
import type { MismatchedStatementSummary } from "../../shared/types/generated";
import { formatMoneyDto } from "../../shared/money";
import { canSubmitForceExport } from "./exportGateState";

type ForceExportConfirmModalProps = {
  open: boolean;
  mismatched: MismatchedStatementSummary[];
  busy: boolean;
  onReturnToFix: () => void;
  onConfirm: () => Promise<void>;
  onCancel: () => void;
};

export function ForceExportConfirmModal({
  open,
  mismatched,
  busy,
  onReturnToFix,
  onConfirm,
  onCancel,
}: ForceExportConfirmModalProps) {
  const [acknowledged, setAcknowledged] = useState(false);
  if (!open) {
    return null;
  }

  return (
    <div className="bb-modal-backdrop">
      <div
        className="bb-modal"
        role="alertdialog"
        aria-labelledby="force-export-title"
        aria-modal="true"
      >
        <div className="bb-modal-header">
          <h2 id="force-export-title">账单尚未对平 — 确认要强制导出吗？</h2>
          <button type="button" className="bb-btn" onClick={onCancel}>
            关闭
          </button>
        </div>
        <p>当前导出范围内存在以下未对平（Mismatch）账单：</p>
        <ul>
          {mismatched.map((item) => (
            <li key={item.statement_id}>
              {item.display_name} · 差额 {formatMoneyDto(item.summary_discrepancy)} ·
              版本 {item.ledger_revision}
            </li>
          ))}
        </ul>
        <p>
          强制导出将写入未对平差额警告（warning_header）。请先核对精确整数差额与账单版本。
        </p>
        <label className="bb-check">
          <input
            type="checkbox"
            checked={acknowledged}
            onChange={(event) => setAcknowledged(event.target.checked)}
          />
          我已知晓上述精确差额风险，仍确认提交 ForceExportAcknowledgment。
        </label>
        <div className="bb-modal-footer">
          <button type="button" className="bb-btn bb-btn-primary" onClick={onReturnToFix}>
            返回对账工作台修复差额
          </button>
          <button type="button" className="bb-btn" onClick={onCancel}>
            取消
          </button>
          <button
            type="button"
            className="bb-btn bb-btn-danger"
            disabled={!canSubmitForceExport(acknowledged) || busy}
            onClick={() => {
              void onConfirm();
            }}
          >
            强制导出（附差额警告）
          </button>
        </div>
      </div>
    </div>
  );
}
