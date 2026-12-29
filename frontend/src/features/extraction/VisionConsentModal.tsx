import { useEffect, useId, useRef, useState } from "react";
import {
  canAuthorizeVision,
  isLoopbackEndpoint,
  type VisionProviderKind,
} from "./visionConsent";

export type VisionConsentModalProps = {
  open: boolean;
  sanitizedHash: string;
  providerKind: VisionProviderKind;
  endpointUrl: string;
  modelName: string;
  busy: boolean;
  onAuthorize: () => Promise<void>;
  onBackToRedaction: () => void;
  onCancel: () => void;
};

export function VisionConsentModal({
  open,
  sanitizedHash,
  providerKind,
  endpointUrl,
  modelName,
  busy,
  onAuthorize,
  onBackToRedaction,
  onCancel,
}: VisionConsentModalProps) {
  const [acknowledged, setAcknowledged] = useState(false);
  const checkboxRef = useRef<HTMLInputElement>(null);
  const titleId = useId();

  useEffect(() => {
    if (open) {
      checkboxRef.current?.focus();
    }
  }, [open]);

  useEffect(() => {
    if (!open) {
      return;
    }
    function onKey(event: KeyboardEvent) {
      if (event.key === "Escape") {
        onCancel();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onCancel]);

  if (!open) {
    return null;
  }

  const loopback = providerKind === "VisionOllama" || isLoopbackEndpoint(endpointUrl);
  const authorizeEnabled = canAuthorizeVision(acknowledged) && !busy;

  return (
    <div className="bb-modal-backdrop" role="presentation">
      <div
        className="bb-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
      >
        <header className="bb-modal-header">
          <h2 id={titleId}>确认发送脱敏图像至外部/本地视觉模型</h2>
          <button type="button" className="bb-btn" onClick={onCancel} aria-label="关闭">
            ×
          </button>
        </header>
        <p>即将发送以下【已物理脱敏】的图像帧进行纯文本表格识别。原始未脱敏文档不会离开本机。</p>
        <dl className="bb-consent-meta">
          <div>
            <dt>目标服务类型</dt>
            <dd>{providerKind === "VisionOllama" ? "本地 Ollama" : "BYOK 外部 API"}</dd>
          </div>
          <div>
            <dt>目标端点 URL</dt>
            <dd>
              <code>{endpointUrl}</code>
              {loopback ? (
                <span className="bb-badge bb-badge-ok">本地回环地址 · 无外网传输</span>
              ) : null}
            </dd>
          </div>
          <div>
            <dt>目标模型名称</dt>
            <dd>{modelName}</dd>
          </div>
          <div>
            <dt>脱敏校验指纹</dt>
            <dd>
              <code>{sanitizedHash}</code>
            </dd>
          </div>
        </dl>
        <ul className="bb-promises">
          <li>仅已脱敏产物可离开本机；本次授权令牌仅对上述指纹生效一次。</li>
          <li>视觉模型仅提取文字，所有金额合计与余额验算均由本地引擎完成。</li>
        </ul>
        <label className="bb-check">
          <input
            ref={checkboxRef}
            type="checkbox"
            checked={acknowledged}
            onChange={(event) => setAcknowledged(event.target.checked)}
          />
          我已检查上述脱敏预览，确认不含敏感隐私信息，授权本次发送。
        </label>
        <footer className="bb-modal-footer">
          <button type="button" className="bb-btn" onClick={onBackToRedaction}>
            退回 Step 1 补充涂黑
          </button>
          <button type="button" className="bb-btn" onClick={onCancel}>
            取消
          </button>
          <button
            type="button"
            className="bb-btn bb-btn-primary"
            disabled={!authorizeEnabled}
            onClick={() => {
              void onAuthorize();
            }}
          >
            授权并开始视觉抽取
          </button>
        </footer>
      </div>
    </div>
  );
}
