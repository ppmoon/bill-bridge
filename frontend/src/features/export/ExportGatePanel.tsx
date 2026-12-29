import { useState } from "react";
import type {
  ExportGate,
  ExportTargetFormat,
  LedgerSummaryDto,
  MismatchedStatementSummary,
} from "../../shared/types/generated";
import { ForceExportConfirmModal } from "./ForceExportConfirmModal";

const FORMATS: Array<{ id: ExportTargetFormat; label: string }> = [
  { id: "standard_csv", label: "StandardCsv" },
  { id: "actual_budget_csv", label: "ActualBudgetCsv" },
  { id: "firefly_iii_csv", label: "FireflyIiiCsv" },
  { id: "ofx", label: "Ofx" },
  { id: "beancount", label: "Beancount" },
];

type ExportGatePanelProps = {
  ledgers: LedgerSummaryDto[];
  gate: ExportGate;
  mismatched: MismatchedStatementSummary[];
  busy: boolean;
  lastWarning: string | null;
  onExport: (format: ExportTargetFormat) => Promise<void>;
  onForceExport: (format: ExportTargetFormat) => Promise<void>;
  onReturnToFix: () => void;
};

export function ExportGatePanel({
  ledgers,
  gate,
  mismatched,
  busy,
  lastWarning,
  onExport,
  onForceExport,
  onReturnToFix,
}: ExportGatePanelProps) {
  const [format, setFormat] = useState<ExportTargetFormat>("standard_csv");
  const [modalOpen, setModalOpen] = useState(false);
  const locked = gate === "blocked_by_mismatch";
  const unverifiableCount = ledgers.filter(
    (ledger) => ledger.status === "unverifiable",
  ).length;

  return (
    <section className="bb-stage">
      <h2>导出门禁</h2>
      <label className="bb-toolbar-field">
        格式
        <select
          value={format}
          onChange={(event) =>
            setFormat(event.target.value as ExportTargetFormat)
          }
        >
          {FORMATS.map((item) => (
            <option key={item.id} value={item.id}>
              {item.label}
            </option>
          ))}
        </select>
      </label>
      {locked ? (
        <div className="bb-export-locked" role="alert">
          <strong>常规导出已锁定</strong>
          <p>
            含 {mismatched.length} 张未对平账单。导出按钮已锁定，须先修复差额或完成二次确认。
          </p>
          <div className="bb-toolbar">
            <button type="button" className="bb-btn bb-btn-primary" onClick={onReturnToFix}>
              返回修复差额
            </button>
            <button
              type="button"
              className="bb-btn bb-btn-danger"
              disabled={busy}
              onClick={() => setModalOpen(true)}
            >
              查看差额并强制导出
            </button>
            <button type="button" className="bb-btn" disabled>
              导出文件
            </button>
          </div>
        </div>
      ) : (
        <div className="bb-toolbar">
          <button
            type="button"
            className={
              gate === "allowed_with_warning"
                ? "bb-btn bb-export-amber"
                : "bb-btn bb-btn-primary"
            }
            disabled={busy || ledgers.length === 0}
            onClick={() => {
              void onExport(format);
            }}
          >
            {gate === "allowed_with_warning"
              ? "导出文件（含无法验证账单）"
              : "导出文件（已对平）"}
          </button>
          {gate === "allowed_with_warning" ? (
            <span className="bb-muted">
              其中 {unverifiableCount} 张账单无印刷余额列，产物将附带提示说明。
            </span>
          ) : null}
        </div>
      )}
      {lastWarning !== null ? (
        <p className="bb-export-warning">本次导出附带警告：{lastWarning}</p>
      ) : null}
      <ForceExportConfirmModal
        open={modalOpen}
        mismatched={mismatched}
        busy={busy}
        onReturnToFix={() => {
          setModalOpen(false);
          onReturnToFix();
        }}
        onCancel={() => setModalOpen(false)}
        onConfirm={async () => {
          await onForceExport(format);
          setModalOpen(false);
        }}
      />
    </section>
  );
}
