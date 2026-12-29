import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import type {
  PageFrameDto,
  RedactionRegionDto,
  RedactionRegionKindDto,
  SourceDocumentDto,
} from "../../shared/types/generated";
import {
  bboxNormToPixelRect,
  blobToBase64,
  canvasToPngBlob,
  flattenBlackRects,
  footerPresetRect,
  headerPresetRect,
  normalizeDragRect,
  pixelRectToBboxNorm,
  type PixelRect,
} from "./canvasFlatten";
import {
  cloneCanvas,
  renderImageFile,
  renderPdfPages,
  type RenderedPage,
} from "./pdfRender";

type CanvasRegion = {
  region: RedactionRegionDto;
  rect: PixelRect;
};

type PageState = {
  page: RenderedPage;
  regions: CanvasRegion[];
};

type HistoryEntry = {
  pageIndex: number;
  regions: CanvasRegion[];
};

type RedactionCanvasStageProps = {
  document: SourceDocumentDto;
  file: File;
  busy: boolean;
  frozenHash: string | null;
  onConfirm: (payload: {
    framesBase64: string[];
    pages: PageFrameDto[];
  }) => Promise<void>;
};

function newRegionId(): string {
  return crypto.randomUUID();
}

export function RedactionCanvasStage({
  document,
  file,
  busy,
  frozenHash,
  onConfirm,
}: RedactionCanvasStageProps) {
  const [pages, setPages] = useState<PageState[]>([]);
  const [pageIndex, setPageIndex] = useState(0);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [draft, setDraft] = useState<PixelRect | null>(null);
  const dragStart = useRef<{ x: number; y: number } | null>(null);
  const viewRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    let cancelled = false;
    const name = file.name.toLowerCase();
    const loader =
      name.endsWith(".pdf") || file.type === "application/pdf"
        ? file.arrayBuffer().then((buffer) => renderPdfPages(new Uint8Array(buffer)))
        : renderImageFile(file);
    loader
      .then((rendered) => {
        if (cancelled) {
          return;
        }
        setPages(
          rendered.map((page) => ({
            page,
            regions: [],
          })),
        );
        setPageIndex(0);
        setHistory([]);
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          setLoadError(error instanceof Error ? error.message : "无法渲染文档页面");
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [file]);

  const current = pages[pageIndex];

  const paintView = useCallback(() => {
    const canvas = viewRef.current;
    if (canvas === null || current === undefined) {
      return;
    }
    canvas.width = current.page.widthPx;
    canvas.height = current.page.heightPx;
    const context = canvas.getContext("2d");
    if (context === null) {
      return;
    }
    context.drawImage(current.page.canvas, 0, 0);
    const image = context.getImageData(0, 0, canvas.width, canvas.height);
    const rects = current.regions.map((item) => item.rect);
    if (draft !== null) {
      rects.push(draft);
    }
    flattenBlackRects(image.data, canvas.width, canvas.height, rects);
    context.putImageData(image, 0, 0);
  }, [current, draft]);

  useEffect(() => {
    paintView();
  }, [paintView]);

  function canvasPoint(event: ReactPointerEvent<HTMLCanvasElement>): {
    x: number;
    y: number;
  } {
    const canvas = event.currentTarget;
    const bounds = canvas.getBoundingClientRect();
    const scaleX = canvas.width / bounds.width;
    const scaleY = canvas.height / bounds.height;
    return {
      x: Math.round((event.clientX - bounds.left) * scaleX),
      y: Math.round((event.clientY - bounds.top) * scaleY),
    };
  }

  function pushHistory() {
    if (current === undefined) {
      return;
    }
    setHistory((prev) => [
      ...prev,
      { pageIndex, regions: current.regions.map((item) => ({ ...item })) },
    ]);
  }

  function updateCurrentRegions(regions: CanvasRegion[]) {
    setPages((prev) =>
      prev.map((item, index) => (index === pageIndex ? { ...item, regions } : item)),
    );
  }

  function addRect(rect: PixelRect, kind: RedactionRegionKindDto) {
    if (current === undefined) {
      return;
    }
    const bbox = pixelRectToBboxNorm(rect, current.page.widthPx, current.page.heightPx);
    const snapped = bboxNormToPixelRect(bbox, current.page.widthPx, current.page.heightPx);
    if (snapped.w < 1 || snapped.h < 1) {
      return;
    }
    pushHistory();
    updateCurrentRegions([
      ...current.regions,
      {
        rect: snapped,
        region: {
          region_id: newRegionId(),
          kind,
          bbox_norm: bbox,
        },
      },
    ]);
  }

  function undo() {
    const last = history[history.length - 1];
    if (last === undefined) {
      return;
    }
    setHistory((prev) => prev.slice(0, -1));
    setPages((prev) =>
      prev.map((item, index) =>
        index === last.pageIndex ? { ...item, regions: last.regions } : item,
      ),
    );
    setPageIndex(last.pageIndex);
  }

  async function confirm() {
    const framesBase64: string[] = [];
    const pageDtos: PageFrameDto[] = [];
    for (const item of pages) {
      const canvas = cloneCanvas(item.page.canvas);
      const context = canvas.getContext("2d", { willReadFrequently: true });
      if (context === null) {
        throw new Error("无法创建 Canvas 上下文");
      }
      const image = context.getImageData(0, 0, canvas.width, canvas.height);
      flattenBlackRects(
        image.data,
        canvas.width,
        canvas.height,
        item.regions.map((region) => region.rect),
      );
      context.putImageData(image, 0, 0);
      const blob = await canvasToPngBlob(canvas);
      framesBase64.push(await blobToBase64(blob));
      pageDtos.push({
        page_index: item.page.pageIndex,
        width_px: item.page.widthPx,
        height_px: item.page.heightPx,
        regions: item.regions.map((region) => region.region),
      });
    }
    await onConfirm({ framesBase64, pages: pageDtos });
  }

  const pageLabel = useMemo(() => {
    if (pages.length === 0) {
      return "第 0 / 0 页";
    }
    return `第 ${pageIndex + 1} / ${pages.length} 页`;
  }, [pageIndex, pages.length]);

  return (
    <section className="bb-stage" aria-labelledby="canvas-redaction-heading">
      <header className="bb-stage-header">
        <h2 id="canvas-redaction-heading">Step 1 · 本地脱敏（图像物理涂黑）</h2>
        <p>
          文件: {document.original_filename} · {pageLabel}
        </p>
      </header>
      <div className="bb-toolbar">
        <button
          type="button"
          className="bb-btn"
          disabled={current === undefined}
          onClick={() => {
            if (current !== undefined) {
              addRect(
                headerPresetRect(current.page.widthPx, current.page.heightPx),
                "header_preset",
              );
            }
          }}
        >
          一键遮罩页眉 12%
        </button>
        <button
          type="button"
          className="bb-btn"
          disabled={current === undefined}
          onClick={() => {
            if (current !== undefined) {
              addRect(
                footerPresetRect(current.page.widthPx, current.page.heightPx),
                "footer_preset",
              );
            }
          }}
        >
          一键遮罩页脚 8%
        </button>
        <button type="button" className="bb-btn" onClick={undo} disabled={history.length === 0}>
          撤销
        </button>
        <button
          type="button"
          className="bb-btn"
          disabled={current === undefined || current.regions.length === 0}
          onClick={() => {
            if (current !== undefined) {
              pushHistory();
              updateCurrentRegions([]);
            }
          }}
        >
          清空当前页遮罩
        </button>
        <button
          type="button"
          className="bb-btn"
          disabled={pageIndex <= 0}
          onClick={() => setPageIndex((value) => Math.max(0, value - 1))}
        >
          上一页
        </button>
        <button
          type="button"
          className="bb-btn"
          disabled={pageIndex >= pages.length - 1}
          onClick={() => setPageIndex((value) => Math.min(pages.length - 1, value + 1))}
        >
          下一页
        </button>
      </div>
      {loading ? <p className="bb-muted">正在本地渲染页面…</p> : null}
      {loadError !== null ? (
        <p className="bb-inline-error" role="alert">
          {loadError}
        </p>
      ) : null}
      <div className="bb-canvas-layout">
        <ol className="bb-thumbs">
          {pages.map((item, index) => (
            <li key={item.page.pageIndex}>
              <button
                type="button"
                className={index === pageIndex ? "bb-thumb bb-thumb-active" : "bb-thumb"}
                onClick={() => setPageIndex(index)}
              >
                第 {index + 1} 页 · {item.regions.length} 处遮罩
              </button>
            </li>
          ))}
        </ol>
        <div className="bb-canvas-wrap">
          <canvas
            ref={viewRef}
            className="bb-canvas"
            onPointerDown={(event) => {
              if (frozenHash !== null) {
                return;
              }
              event.currentTarget.setPointerCapture(event.pointerId);
              dragStart.current = canvasPoint(event);
            }}
            onPointerMove={(event) => {
              if (dragStart.current === null || current === undefined) {
                return;
              }
              const point = canvasPoint(event);
              setDraft(
                normalizeDragRect(
                  dragStart.current.x,
                  dragStart.current.y,
                  point.x,
                  point.y,
                  current.page.widthPx,
                  current.page.heightPx,
                ),
              );
            }}
            onPointerUp={(event) => {
              if (dragStart.current === null || current === undefined) {
                return;
              }
              const point = canvasPoint(event);
              const rect = normalizeDragRect(
                dragStart.current.x,
                dragStart.current.y,
                point.x,
                point.y,
                current.page.widthPx,
                current.page.heightPx,
              );
              dragStart.current = null;
              setDraft(null);
              if (rect !== null) {
                addRect(rect, "manual_brush");
              }
            }}
          />
        </div>
      </div>
      {frozenHash !== null ? (
        <p className="bb-hash">
          已冻结 sanitized_hash: <code>{frozenHash}</code>
        </p>
      ) : (
        <p className="bb-muted">
          确认后将在前端 Canvas 物理销毁被遮罩像素并生成全新 PNG，原图绝不外发。请拖拽绘制纯黑矩形。
        </p>
      )}
      <footer className="bb-stage-footer">
        <button
          type="button"
          className="bb-btn bb-btn-primary"
          disabled={busy || loading || pages.length === 0 || frozenHash !== null}
          onClick={() => {
            void confirm().catch((error: unknown) => {
              setLoadError(error instanceof Error ? error.message : "导出脱敏帧失败");
            });
          }}
        >
          确认物理脱敏并继续
        </button>
      </footer>
    </section>
  );
}
