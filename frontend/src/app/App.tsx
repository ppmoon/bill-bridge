import { useCallback, useMemo, useState } from "react";
import { ExtractionStage } from "../features/extraction";
import { providerTarget } from "../features/extraction/visionConsent";
import { AnalyticsAndExportStage } from "../features/playbooks";
import {
  ImportDropzone,
  RedactionCanvasStage,
  TextRedactionStage,
} from "../features/redaction";
import { defaultTextPolicy } from "../features/redaction/textPolicy";
import { ReconciliationWorkbench } from "../features/workbench";
import {
  createBillBridgeClient,
  isVisionFailure,
  readInjectedApiToken,
  userFacingErrorMessage,
} from "../shared/api";
import { AppShell, type SidebarDocument, type WorkflowStep } from "../shared/components";
import type {
  CsvColumnMapDto,
  CsvDialectDto,
  ExtractResponseDto,
  LedgerSummaryDto,
  PageFrameDto,
  RedactionConfirmResponseDto,
  RedactionPreviewDto,
  SourceDocumentDto,
  StatementLedgerDto,
  TextRedactionPolicyDto,
} from "../shared/types/generated";

type LocalDocument = {
  dto: SourceDocumentDto;
  file: File;
  policy: TextRedactionPolicyDto;
  preview: RedactionPreviewDto | null;
  confirm: RedactionConfirmResponseDto | null;
  extract: ExtractResponseDto | null;
  ledger: LedgerSummaryDto | null;
  redactedFrames: string[];
};

function isTextFlow(format: SourceDocumentDto["detected_format"]): boolean {
  return (
    format === "csv_wechat" ||
    format === "csv_alipay" ||
    format === "csv_bank_generic" ||
    format === "text_pdf"
  );
}

function uploadFlow(file: File): string | undefined {
  const name = file.name.toLowerCase();
  if (name.endsWith(".pdf")) {
    return undefined;
  }
  if (name.endsWith(".png") || name.endsWith(".jpg") || name.endsWith(".jpeg")) {
    return "image";
  }
  if (name.endsWith(".csv") || name.endsWith(".txt")) {
    return "csv";
  }
  return undefined;
}

export function App() {
  const [token, setToken] = useState(readInjectedApiToken);
  const [tokenInput, setTokenInput] = useState(token);

  function apiClient() {
    const active = tokenInput.trim() || token;
    return createBillBridgeClient({
      getToken: () => active,
    });
  }

  const [sessionId, setSessionId] = useState<string | null>(null);
  const [documents, setDocuments] = useState<LocalDocument[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [step, setStep] = useState<WorkflowStep>(1);
  const [busy, setBusy] = useState(false);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [visionError, setVisionError] = useState<string | null>(null);
  const [showImporter, setShowImporter] = useState(true);
  const [drawerOpen, setDrawerOpen] = useState(true);
  const [jumpTarget, setJumpTarget] = useState<{
    statementId: string;
    transactionId: string;
  } | null>(null);

  const selected = documents.find((item) => item.dto.document_id === selectedId) ?? null;
  const unlockedStep: WorkflowStep = documents.some((item) => item.extract !== null)
    ? 4
    : documents.some((item) => item.confirm !== null)
      ? 2
      : 1;
  const selectedLedgerId =
    selected?.extract?.statement_id ?? selected?.ledger?.id ?? null;
  const api = useMemo(
    () =>
      createBillBridgeClient({
        getToken: () => tokenInput.trim() || token,
      }),
    [token, tokenInput],
  );
  const pageImages = useMemo(() => {
    const images: Record<number, string> = {};
    selected?.redactedFrames.forEach((frame, index) => {
      images[index] = `data:image/png;base64,${frame}`;
    });
    return images;
  }, [selected]);

  const sidebarDocs: SidebarDocument[] = documents.map((item) => ({
    document: item.dto,
    ledger: item.ledger,
  }));

  function applyToken() {
    setToken(tokenInput.trim());
  }

  async function ensureSession(): Promise<string> {
    if (sessionId !== null) {
      return sessionId;
    }
    const created = await apiClient().createSession();
    setSessionId(created.session_id);
    return created.session_id;
  }

  async function handleImport(file: File) {
    applyToken();
    setBusy(true);
    setErrorMessage(null);
    try {
      const sid = await ensureSession();
      const bytes = new Uint8Array(await file.arrayBuffer());
      const flow = uploadFlow(file);
      const dto = await apiClient().uploadDocument(sid, {
        filename: file.name,
        bytes,
        ...(flow !== undefined ? { flow } : {}),
      });
      const policy = dto.text_policy ?? defaultTextPolicy();
      const local: LocalDocument = {
        dto,
        file,
        policy,
        preview: dto.preview,
        confirm: null,
        extract: null,
        ledger: null,
        redactedFrames: [],
      };
      setDocuments((prev) => [...prev, local]);
      setSelectedId(dto.document_id);
      setShowImporter(false);
      setStep(1);
    } catch (error) {
      setErrorMessage(userFacingErrorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function refreshPreview(documentId: string, policy: TextRedactionPolicyDto) {
    if (sessionId === null) {
      return;
    }
    setBusy(true);
    setErrorMessage(null);
    try {
      const preview = await apiClient().previewRedaction(sessionId, documentId, policy);
      setDocuments((prev) =>
        prev.map((item) =>
          item.dto.document_id === documentId ? { ...item, policy, preview } : item,
        ),
      );
    } catch (error) {
      setErrorMessage(userFacingErrorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function confirmText() {
    if (sessionId === null || selected === null) {
      return;
    }
    setBusy(true);
    setErrorMessage(null);
    try {
      const confirm = await apiClient().confirmRedaction(sessionId, selected.dto.document_id, {
        policy: selected.policy,
        frames_base64: null,
        pages: null,
      });
      setDocuments((prev) =>
        prev.map((item) =>
          item.dto.document_id === selected.dto.document_id
            ? {
                ...item,
                confirm,
                dto: {
                  ...item.dto,
                  status: confirm.status,
                  sanitized_hash: confirm.sanitized_hash,
                  artifact_id: confirm.artifact_id,
                  raw_bytes_present: confirm.raw_bytes_present,
                },
              }
            : item,
        ),
      );
      setStep(2);
    } catch (error) {
      setErrorMessage(userFacingErrorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function confirmImage(payload: { framesBase64: string[]; pages: PageFrameDto[] }) {
    if (sessionId === null || selected === null) {
      return;
    }
    setBusy(true);
    setErrorMessage(null);
    try {
      const confirm = await apiClient().confirmRedaction(sessionId, selected.dto.document_id, {
        policy: null,
        frames_base64: payload.framesBase64,
        pages: payload.pages,
      });
      setDocuments((prev) =>
        prev.map((item) =>
          item.dto.document_id === selected.dto.document_id
            ? {
                ...item,
                confirm,
                redactedFrames: payload.framesBase64,
                dto: {
                  ...item.dto,
                  status: confirm.status,
                  sanitized_hash: confirm.sanitized_hash,
                  artifact_id: confirm.artifact_id,
                  raw_bytes_present: confirm.raw_bytes_present,
                },
              }
            : item,
        ),
      );
      setStep(2);
    } catch (error) {
      setErrorMessage(userFacingErrorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function extractDeterministic(input: {
    dialect: CsvDialectDto | null;
    columnMap: CsvColumnMapDto | null;
  }) {
    if (sessionId === null || selected === null) {
      return;
    }
    setBusy(true);
    setErrorMessage(null);
    setVisionError(null);
    try {
      const extract = await apiClient().extractDocument(sessionId, selected.dto.document_id, {
        mode: "deterministic",
        consent_token_id: null,
        csv_dialect: input.dialect,
        csv_column_map: input.columnMap,
      });
      const listed = await apiClient().listLedgers(sessionId);
      const ledger =
        listed.ledgers.find((item) => item.id === extract.statement_id) ?? null;
      setDocuments((prev) =>
        prev.map((item) =>
          item.dto.document_id === selected.dto.document_id
            ? { ...item, extract, ledger }
            : item,
        ),
      );
      setStep(3);
    } catch (error) {
      setErrorMessage(userFacingErrorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function extractVision(input: {
    providerKind: "VisionByok" | "VisionOllama";
    endpointUrl: string;
    modelName: string;
  }) {
    if (sessionId === null || selected === null || selected.confirm === null) {
      return;
    }
    setBusy(true);
    setErrorMessage(null);
    setVisionError(null);
    try {
      const consent = await apiClient().issueConsentToken(sessionId, selected.dto.document_id, {
        sanitized_hash: selected.confirm.sanitized_hash,
        target_provider: providerTarget(input.providerKind, input.endpointUrl),
        target_model: input.modelName,
      });
      const extract = await apiClient().extractDocument(sessionId, selected.dto.document_id, {
        mode: "vision",
        consent_token_id: consent.token_id,
        csv_dialect: null,
        csv_column_map: null,
      });
      const listed = await apiClient().listLedgers(sessionId);
      const ledger =
        listed.ledgers.find((item) => item.id === extract.statement_id) ?? null;
      setDocuments((prev) =>
        prev.map((item) =>
          item.dto.document_id === selected.dto.document_id
            ? { ...item, extract, ledger }
            : item,
        ),
      );
      setStep(3);
    } catch (error) {
      const message = userFacingErrorMessage(error);
      if (isVisionFailure(error)) {
        setVisionError(message);
      } else {
        setErrorMessage(message);
      }
      throw error;
    } finally {
      setBusy(false);
    }
  }

  async function clearSession() {
    if (sessionId === null) {
      return;
    }
    const confirmed = window.confirm("确认清空当前内存会话？此操作不可撤销。");
    if (!confirmed) {
      return;
    }
    setBusy(true);
    setErrorMessage(null);
    try {
      await apiClient().deleteSession(sessionId);
    } catch (error) {
      setErrorMessage(userFacingErrorMessage(error));
    } finally {
      setSessionId(null);
      setDocuments([]);
      setSelectedId(null);
      setStep(1);
      setShowImporter(true);
      setVisionError(null);
      setBusy(false);
    }
  }

  const handleLedgerChange = useCallback((ledger: StatementLedgerDto) => {
    setDocuments((prev) =>
      prev.map((item) =>
        item.extract?.statement_id === ledger.id
          ? {
              ...item,
              ledger: {
                id: ledger.id,
                display_name: ledger.metadata.display_name,
                revision: ledger.revision,
                status: ledger.report.status,
                currency: ledger.metadata.currency,
              },
            }
          : item,
      ),
    );
  }, []);

  const tokenReady = tokenInput.trim().length > 0;

  return (
    <AppShell
      currentStep={step}
      unlockedStep={unlockedStep}
      sessionId={sessionId}
      tokenReady={tokenReady}
      documents={sidebarDocs}
      selectedDocumentId={selectedId}
      errorMessage={errorMessage}
      onSelectStep={(next) => {
        if (next <= unlockedStep) {
          setStep(next);
        }
      }}
      onClearSession={() => {
        void clearSession();
      }}
      onSelectDocument={(documentId) => {
        setSelectedId(documentId);
        setShowImporter(false);
        const doc = documents.find((item) => item.dto.document_id === documentId);
        if (doc?.extract !== null && doc?.extract !== undefined) {
          setStep(3);
        } else if (doc?.confirm !== null && doc?.confirm !== undefined) {
          setStep(2);
        } else {
          setStep(1);
        }
      }}
      onImportClick={() => {
        setShowImporter(true);
        setStep(1);
      }}
    >
      {!tokenReady ? (
        <section className="bb-stage">
          <h2>本地访问令牌</h2>
          <p>
            后端启动时会生成本机令牌。开发模式下请粘贴令牌；正式打包后由本地页面注入，不会写入浏览器存储。
          </p>
          <div className="bb-keyword-row">
            <input
              type="password"
              value={tokenInput}
              onChange={(event) => setTokenInput(event.target.value)}
              placeholder="X-BillBridge-Token"
              autoComplete="off"
            />
            <button type="button" className="bb-btn bb-btn-primary" onClick={applyToken}>
              使用令牌
            </button>
          </div>
        </section>
      ) : null}

      {step === 1 && (showImporter || selected === null) ? (
        <ImportDropzone disabled={!tokenReady} busy={busy} onFile={(file) => void handleImport(file)} />
      ) : null}

      {step === 1 && selected !== null && !showImporter ? (
        isTextFlow(selected.dto.detected_format) ? (
          <TextRedactionStage
            document={selected.dto}
            policy={selected.policy}
            preview={selected.preview}
            busy={busy}
            frozenHash={selected.confirm?.sanitized_hash ?? selected.dto.sanitized_hash}
            onPolicyChange={(policy) => {
              setDocuments((prev) =>
                prev.map((item) =>
                  item.dto.document_id === selected.dto.document_id
                    ? { ...item, policy }
                    : item,
                ),
              );
              void refreshPreview(selected.dto.document_id, policy);
            }}
            onConfirm={() => {
              void confirmText();
            }}
          />
        ) : (
          <RedactionCanvasStage
            key={selected.dto.document_id}
            document={selected.dto}
            file={selected.file}
            busy={busy}
            frozenHash={selected.confirm?.sanitized_hash ?? selected.dto.sanitized_hash}
            onConfirm={confirmImage}
          />
        )
      ) : null}

      {step === 2 && selected !== null && selected.confirm !== null ? (
        <ExtractionStage
          document={selected.dto}
          sanitizedHash={selected.confirm.sanitized_hash}
          maskedPreview={selected.preview?.masked_text ?? null}
          busy={busy}
          result={selected.extract}
          visionError={visionError}
          onExtractDeterministic={extractDeterministic}
          onExtractVision={extractVision}
          onBackToRedaction={() => setStep(1)}
        />
      ) : null}

      {step === 2 && (selected === null || selected.confirm === null) ? (
        <section className="bb-stage">
          <h2>解析抽取</h2>
          <p>请先完成当前文档的脱敏确认，再进入解析抽取。</p>
        </section>
      ) : null}

      {step === 3 ? (
        sessionId !== null && selectedLedgerId !== null ? (
          <ReconciliationWorkbench
            key={`${selectedLedgerId}:${jumpTarget?.transactionId ?? ""}`}
            client={api}
            sessionId={sessionId}
            ledgerId={selectedLedgerId}
            csvPreview={selected?.preview?.masked_text ?? null}
            pageImages={pageImages}
            drawerOpen={drawerOpen}
            onDrawerOpenChange={setDrawerOpen}
            jumpToRowId={
              jumpTarget !== null && jumpTarget.statementId === selectedLedgerId
                ? jumpTarget.transactionId
                : null
            }
            onLedgerChange={handleLedgerChange}
          />
        ) : (
          <section className="bb-stage">
            <h2>对账工作台</h2>
            <p>请先完成解析抽取，生成标准账单后再进入对账。</p>
          </section>
        )
      ) : null}

      {step === 4 ? (
        sessionId !== null ? (
          <AnalyticsAndExportStage
            client={api}
            sessionId={sessionId}
            onJumpToRow={(statementId, transactionId) => {
              const doc = documents.find(
                (item) => item.extract?.statement_id === statementId,
              );
              if (doc !== undefined) {
                setSelectedId(doc.dto.document_id);
              }
              setJumpTarget({ statementId, transactionId });
              setDrawerOpen(true);
              setStep(3);
            }}
            onReturnToWorkbench={() => setStep(3)}
          />
        ) : (
          <section className="bb-stage">
            <h2>分析与导出</h2>
            <p>请先导入并解析至少一张账单。</p>
          </section>
        )
      ) : null}
    </AppShell>
  );
}
