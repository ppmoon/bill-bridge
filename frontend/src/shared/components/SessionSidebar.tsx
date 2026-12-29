import type {
  LedgerSummaryDto,
  RedactionStatus,
  SourceDocumentDto,
} from "../types/generated";

export type SidebarDocument = {
  document: SourceDocumentDto;
  ledger: LedgerSummaryDto | null;
};

type SessionSidebarProps = {
  documents: SidebarDocument[];
  selectedDocumentId: string | null;
  onSelectDocument: (documentId: string) => void;
  onImportClick: () => void;
};

function statusLabel(status: RedactionStatus, hasLedger: boolean): string {
  if (hasLedger) {
    return "已抽取";
  }
  switch (status) {
    case "raw":
      return "待脱敏";
    case "redacting":
      return "脱敏中";
    case "redacted_confirmed":
      return "已冻结";
    case "destroyed":
      return "已销毁";
  }
}

function statusClass(status: RedactionStatus, hasLedger: boolean): string {
  if (hasLedger) {
    return "bb-badge bb-badge-info";
  }
  if (status === "redacted_confirmed") {
    return "bb-badge bb-badge-info";
  }
  return "bb-badge";
}

function verificationBadge(status: LedgerSummaryDto["status"]): {
  label: string;
  className: string;
} {
  if (status === "verified") {
    return { label: "✓ 已对平", className: "bb-badge bb-badge-ok" };
  }
  if (status === "mismatch") {
    return { label: "✕ 未对平", className: "bb-badge bb-badge-mismatch" };
  }
  return { label: "? 无法验证", className: "bb-badge bb-badge-unverifiable" };
}

export function SessionSidebar({
  documents,
  selectedDocumentId,
  onSelectDocument,
  onImportClick,
}: SessionSidebarProps) {
  return (
    <aside className="bb-sidebar" aria-label="当前会话账单">
      <button type="button" className="bb-btn bb-btn-primary" onClick={onImportClick}>
        + 导入新账单
      </button>
      <h2>当前会话</h2>
      {documents.length === 0 ? (
        <p className="bb-muted">尚未导入文档。原始文件仅在本地内存处理。</p>
      ) : (
        <ul className="bb-doc-list">
          {documents.map((item) => {
            const selected = item.document.document_id === selectedDocumentId;
            return (
              <li key={item.document.document_id}>
                <button
                  type="button"
                  className={selected ? "bb-doc bb-doc-active" : "bb-doc"}
                  onClick={() => onSelectDocument(item.document.document_id)}
                >
                  <span className="bb-doc-name">{item.document.original_filename}</span>
                  <span className={statusClass(item.document.status, item.ledger !== null)}>
                    {statusLabel(item.document.status, item.ledger !== null)}
                  </span>
                  {item.ledger !== null ? (
                    <>
                      <span className={verificationBadge(item.ledger.status).className}>
                        {verificationBadge(item.ledger.status).label}
                      </span>
                      <span className="bb-muted">{item.ledger.currency}</span>
                    </>
                  ) : (
                    <span className="bb-muted">{item.document.detected_format}</span>
                  )}
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </aside>
  );
}
