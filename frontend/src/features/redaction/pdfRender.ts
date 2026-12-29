import {
  GlobalWorkerOptions,
  getDocument,
  type PDFDocumentProxy,
} from "pdfjs-dist";
import pdfWorkerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import pdfRendererUrl from "pdfjs-dist/build/pdf.renderer.min.mjs?url";

let workerConfigured = false;

export function configureLocalPdfWorker(): void {
  if (workerConfigured) {
    return;
  }
  GlobalWorkerOptions.workerSrc = pdfWorkerUrl;
  GlobalWorkerOptions.rendererSrc = pdfRendererUrl;
  workerConfigured = true;
}

export type RenderedPage = {
  pageIndex: number;
  widthPx: number;
  heightPx: number;
  canvas: HTMLCanvasElement;
};

const LOCAL_PDFJS_BASE = "/pdfjs";

export async function loadPdfDocument(bytes: Uint8Array): Promise<PDFDocumentProxy> {
  configureLocalPdfWorker();
  const data = bytes.slice();
  const loadingTask = getDocument({
    data,
    cMapUrl: `${LOCAL_PDFJS_BASE}/cmaps/`,
    cMapPacked: true,
    standardFontDataUrl: `${LOCAL_PDFJS_BASE}/standard_fonts/`,
    wasmUrl: `${LOCAL_PDFJS_BASE}/wasm/`,
    useSystemFonts: true,
    disableAutoFetch: true,
    disableStream: true,
  });
  return loadingTask.promise;
}

export async function renderPdfPages(
  bytes: Uint8Array,
  scale = 1.5,
): Promise<RenderedPage[]> {
  const pdf = await loadPdfDocument(bytes);
  const pages: RenderedPage[] = [];
  try {
    for (let pageNumber = 1; pageNumber <= pdf.numPages; pageNumber += 1) {
      const page = await pdf.getPage(pageNumber);
      const viewport = page.getViewport({ scale });
      const canvas = document.createElement("canvas");
      canvas.width = Math.max(1, Math.floor(viewport.width));
      canvas.height = Math.max(1, Math.floor(viewport.height));
      const context = canvas.getContext("2d", { willReadFrequently: true });
      if (context === null) {
        throw new Error("无法创建 Canvas 上下文");
      }
      await page.render({ canvasContext: context, canvas, viewport }).promise;
      pages.push({
        pageIndex: pageNumber - 1,
        widthPx: canvas.width,
        heightPx: canvas.height,
        canvas,
      });
    }
  } finally {
    await pdf.cleanup();
  }
  return pages;
}

export async function renderImageFile(file: Blob): Promise<RenderedPage[]> {
  const bitmap = await createImageBitmap(file);
  const canvas = document.createElement("canvas");
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (context === null) {
    bitmap.close();
    throw new Error("无法创建 Canvas 上下文");
  }
  context.drawImage(bitmap, 0, 0);
  bitmap.close();
  return [
    {
      pageIndex: 0,
      widthPx: canvas.width,
      heightPx: canvas.height,
      canvas,
    },
  ];
}

export function cloneCanvas(source: HTMLCanvasElement): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = source.width;
  canvas.height = source.height;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (context === null) {
    throw new Error("无法创建 Canvas 上下文");
  }
  context.drawImage(source, 0, 0);
  return canvas;
}
