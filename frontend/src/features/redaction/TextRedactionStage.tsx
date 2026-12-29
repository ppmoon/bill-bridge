import { useState } from "react";
import type {
  RedactionPreviewDto,
  SourceDocumentDto,
  TextRedactionPolicyDto,
} from "../../shared/types/generated";

type TextRedactionStageProps = {
  document: SourceDocumentDto;
  policy: TextRedactionPolicyDto;
  preview: RedactionPreviewDto | null;
  busy: boolean;
  frozenHash: string | null;
  onPolicyChange: (policy: TextRedactionPolicyDto) => void;
  onConfirm: () => void;
};

export function TextRedactionStage({
  document,
  policy,
  preview,
  busy,
  frozenHash,
  onPolicyChange,
  onConfirm,
}: TextRedactionStageProps) {
  const [keywordDraft, setKeywordDraft] = useState("");

  function addKeyword() {
    const keyword = keywordDraft.trim();
    if (keyword.length === 0 || policy.custom_keywords.includes(keyword)) {
      return;
    }
    onPolicyChange({
      ...policy,
      custom_keywords: [...policy.custom_keywords, keyword],
    });
    setKeywordDraft("");
  }

  const audit = preview?.audit;
  const hitCount =
    audit === undefined
      ? 0
      : audit.bank_cards_masked +
        audit.id_numbers_masked +
        audit.phones_masked +
        audit.emails_masked +
        audit.keywords_masked;

  return (
    <section className="bb-stage" aria-labelledby="text-redaction-heading">
      <header className="bb-stage-header">
        <h2 id="text-redaction-heading">Step 1 · 本地脱敏（文本模式）</h2>
        <p>
          文件: {document.original_filename} · 编码: {document.encoding} · 格式:{" "}
          {document.detected_format}
        </p>
      </header>
      <div className="bb-split">
        <div>
          <h3>脱敏规则</h3>
          <label className="bb-check">
            <input
              type="checkbox"
              checked={policy.mask_bank_card}
              onChange={(event) =>
                onPolicyChange({ ...policy, mask_bank_card: event.target.checked })
              }
            />
            银行卡号掩码
            {audit !== undefined ? `（命中 ${audit.bank_cards_masked} 处）` : ""}
          </label>
          <label className="bb-check">
            <input
              type="checkbox"
              checked={policy.mask_id_number}
              onChange={(event) =>
                onPolicyChange({ ...policy, mask_id_number: event.target.checked })
              }
            />
            身份证号掩码
            {audit !== undefined ? `（命中 ${audit.id_numbers_masked} 处）` : ""}
          </label>
          <label className="bb-check">
            <input
              type="checkbox"
              checked={policy.mask_phone}
              onChange={(event) =>
                onPolicyChange({ ...policy, mask_phone: event.target.checked })
              }
            />
            手机号掩码
            {audit !== undefined ? `（命中 ${audit.phones_masked} 处）` : ""}
          </label>
          <label className="bb-check">
            <input
              type="checkbox"
              checked={policy.mask_email}
              onChange={(event) =>
                onPolicyChange({ ...policy, mask_email: event.target.checked })
              }
            />
            邮箱掩码
            {audit !== undefined ? `（命中 ${audit.emails_masked} 处）` : ""}
          </label>
          <div className="bb-keyword-row">
            <input
              type="text"
              value={keywordDraft}
              placeholder="自定义姓名 / 敏感词"
              onChange={(event) => setKeywordDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  addKeyword();
                }
              }}
            />
            <button type="button" className="bb-btn" onClick={addKeyword}>
              + 添加关键词
            </button>
          </div>
          <ul className="bb-chip-list">
            {policy.custom_keywords.map((keyword) => (
              <li key={keyword}>
                <span>{keyword}</span>
                <button
                  type="button"
                  onClick={() =>
                    onPolicyChange({
                      ...policy,
                      custom_keywords: policy.custom_keywords.filter(
                        (item) => item !== keyword,
                      ),
                    })
                  }
                >
                  ×
                </button>
              </li>
            ))}
          </ul>
          <p className="bb-muted">
            {hitCount === 0
              ? "未检测到预设敏感信息（仍可手动添加姓名关键词）。"
              : `掩码命中清单（共 ${hitCount} 处）`}
          </p>
        </div>
        <div>
          <h3>脱敏结果预览</h3>
          {busy && preview === null ? (
            <p className="bb-muted">正在生成脱敏预览…</p>
          ) : (
            <pre className="bb-preview">{preview?.masked_text ?? "暂无预览"}</pre>
          )}
        </div>
      </div>
      {frozenHash !== null ? (
        <p className="bb-hash">
          已冻结 sanitized_hash: <code>{frozenHash}</code>
        </p>
      ) : null}
      <footer className="bb-stage-footer">
        <p className="bb-muted">原始文件仅在本地内存处理，确认后将冻结为不可变脱敏产物。</p>
        <button
          type="button"
          className="bb-btn bb-btn-primary"
          disabled={busy || frozenHash !== null}
          onClick={onConfirm}
        >
          确认脱敏并冻结
        </button>
      </footer>
    </section>
  );
}
