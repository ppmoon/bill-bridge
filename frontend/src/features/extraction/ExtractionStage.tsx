import { useMemo, useState } from "react";
import type {
  CsvDialectDto,
  DetectedFormatDto,
  ExtractResponseDto,
  SourceDocumentDto,
} from "../../shared/types/generated";
import { CsvColumnMapper } from "./CsvColumnMapper";
import {
  createCsvMapperState,
  mapperIsComplete,
  toCsvColumnMap,
  type CsvMapperState,
} from "./csvMapperState";
import { VisionConsentModal } from "./VisionConsentModal";
import {
  DEFAULT_BYOK_ENDPOINT,
  DEFAULT_BYOK_MODEL,
  DEFAULT_OLLAMA_ENDPOINT,
  DEFAULT_OLLAMA_MODEL,
  type VisionProviderKind,
} from "./visionConsent";

export type DeterministicMode = "text_pdf" | "wechat" | "alipay" | "generic_csv";

type ExtractionStageProps = {
  document: SourceDocumentDto;
  sanitizedHash: string;
  maskedPreview: string | null;
  busy: boolean;
  result: ExtractResponseDto | null;
  visionError: string | null;
  onExtractDeterministic: (input: {
    dialect: CsvDialectDto | null;
    columnMap: ReturnType<typeof toCsvColumnMap>;
  }) => Promise<void>;
  onExtractVision: (input: {
    providerKind: VisionProviderKind;
    endpointUrl: string;
    modelName: string;
  }) => Promise<void>;
  onBackToRedaction: () => void;
};

function defaultDeterministicMode(format: DetectedFormatDto): DeterministicMode {
  switch (format) {
    case "csv_wechat":
      return "wechat";
    case "csv_alipay":
      return "alipay";
    case "csv_bank_generic":
      return "generic_csv";
    default:
      return "text_pdf";
  }
}

function dialectForMode(mode: DeterministicMode): CsvDialectDto | null {
  switch (mode) {
    case "wechat":
      return "wechat";
    case "alipay":
      return "alipay";
    case "generic_csv":
      return "bank_generic";
    case "text_pdf":
      return null;
  }
}

export function ExtractionStage({
  document,
  sanitizedHash,
  maskedPreview,
  busy,
  result,
  visionError,
  onExtractDeterministic,
  onExtractVision,
  onBackToRedaction,
}: ExtractionStageProps) {
  const imageLike =
    document.detected_format === "scanned_pdf" ||
    document.detected_format === "image_screenshot";
  const [mode, setMode] = useState<DeterministicMode>(
    defaultDeterministicMode(document.detected_format),
  );
  const [useVision, setUseVision] = useState(imageLike);
  const [providerKind, setProviderKind] = useState<VisionProviderKind>("VisionOllama");
  const [endpointUrl, setEndpointUrl] = useState(DEFAULT_OLLAMA_ENDPOINT);
  const [modelName, setModelName] = useState(DEFAULT_OLLAMA_MODEL);
  const [consentOpen, setConsentOpen] = useState(false);
  const [mapper, setMapper] = useState<CsvMapperState>(() =>
    createCsvMapperState(maskedPreview ?? ""),
  );

  const showMapper = !useVision && mode === "generic_csv";
  const canStartDeterministic = useMemo(() => {
    if (mode !== "generic_csv") {
      return true;
    }
    return mapperIsComplete(mapper);
  }, [mapper, mode]);

  function applyProvider(kind: VisionProviderKind) {
    setProviderKind(kind);
    if (kind === "VisionOllama") {
      setEndpointUrl(DEFAULT_OLLAMA_ENDPOINT);
      setModelName(DEFAULT_OLLAMA_MODEL);
    } else {
      setEndpointUrl(DEFAULT_BYOK_ENDPOINT);
      setModelName(DEFAULT_BYOK_MODEL);
    }
  }

  return (
    <section className="bb-stage" aria-labelledby="extraction-heading">
      <header className="bb-stage-header">
        <h2 id="extraction-heading">Step 2 · 解析抽取</h2>
        <p>
          文件: {document.original_filename} · sanitized_hash: <code>{sanitizedHash}</code>
        </p>
      </header>

      <fieldset className="bb-fieldset">
        <legend>解析模式</legend>
        <label className="bb-check">
          <input
            type="radio"
            name="extract-path"
            checked={!useVision}
            onChange={() => setUseVision(false)}
            disabled={imageLike}
          />
          本地确定性解析（零外部网络请求）
        </label>
        <label className="bb-check">
          <input
            type="radio"
            name="extract-path"
            checked={useVision}
            onChange={() => setUseVision(true)}
          />
          视觉模型（需显式授权）
        </label>
      </fieldset>

      {!useVision ? (
        <fieldset className="bb-fieldset">
          <legend>确定性模式</legend>
          {(
            [
              ["text_pdf", "Text PDF"],
              ["wechat", "微信 CSV"],
              ["alipay", "支付宝 CSV"],
              ["generic_csv", "通用 CSV（列映射）"],
            ] as const
          ).map(([value, label]) => (
            <label key={value} className="bb-check">
              <input
                type="radio"
                name="deterministic-mode"
                checked={mode === value}
                onChange={() => {
                  setMode(value);
                  if (value === "generic_csv") {
                    setMapper(createCsvMapperState(maskedPreview ?? ""));
                  }
                }}
              />
              {label}
            </label>
          ))}
        </fieldset>
      ) : (
        <div className="bb-vision-config">
          <label className="bb-check">
            <input
              type="radio"
              name="vision-provider"
              checked={providerKind === "VisionOllama"}
              onChange={() => applyProvider("VisionOllama")}
            />
            本地 Ollama
          </label>
          <label className="bb-check">
            <input
              type="radio"
              name="vision-provider"
              checked={providerKind === "VisionByok"}
              onChange={() => applyProvider("VisionByok")}
            />
            BYOK HTTPS
          </label>
          <label className="bb-mapper-field">
            端点 URL
            <input
              type="text"
              value={endpointUrl}
              onChange={(event) => setEndpointUrl(event.target.value)}
            />
          </label>
          <label className="bb-mapper-field">
            模型名称
            <input
              type="text"
              value={modelName}
              onChange={(event) => setModelName(event.target.value)}
            />
          </label>
        </div>
      )}

      {showMapper ? <CsvColumnMapper state={mapper} onChange={setMapper} /> : null}

      {busy ? <p className="bb-muted">正在解析抽取，请稍候…</p> : null}
      {visionError !== null ? (
        <div className="bb-inline-error" role="alert">
          <p>{visionError}</p>
          <p>可重试视觉抽取，或改回本地确定性解析 / 手工模式。</p>
          <button type="button" className="bb-btn" onClick={() => setUseVision(false)}>
            回退到本地解析
          </button>
        </div>
      ) : null}

      {result !== null ? (
        <div className="bb-success">
          <p>
            抽取完成，已生成账单 {result.statement_id}，校验状态 {result.verification_status}。
          </p>
          {result.parse_warnings.length > 0 ? (
            <ul>
              {result.parse_warnings.map((warning) => (
                <li key={warning}>{warning}</li>
              ))}
            </ul>
          ) : null}
        </div>
      ) : null}

      <footer className="bb-stage-footer">
        <button type="button" className="bb-btn" onClick={onBackToRedaction}>
          返回脱敏
        </button>
        {!useVision ? (
          <button
            type="button"
            className="bb-btn bb-btn-primary"
            disabled={busy || !canStartDeterministic}
            onClick={() => {
              void onExtractDeterministic({
                dialect: dialectForMode(mode),
                columnMap: mode === "generic_csv" ? toCsvColumnMap(mapper) : null,
              });
            }}
          >
            开始本地解析
          </button>
        ) : (
          <button
            type="button"
            className="bb-btn bb-btn-primary"
            disabled={busy}
            onClick={() => setConsentOpen(true)}
          >
            打开视觉授权
          </button>
        )}
      </footer>

      <VisionConsentModal
        key={consentOpen ? "consent-open" : "consent-closed"}
        open={consentOpen}
        sanitizedHash={sanitizedHash}
        providerKind={providerKind}
        endpointUrl={endpointUrl}
        modelName={modelName}
        busy={busy}
        onAuthorize={async () => {
          await onExtractVision({ providerKind, endpointUrl, modelName });
          setConsentOpen(false);
        }}
        onBackToRedaction={() => {
          setConsentOpen(false);
          onBackToRedaction();
        }}
        onCancel={() => setConsentOpen(false)}
      />
    </section>
  );
}
