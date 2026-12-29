import type { ExportArtifactDto } from "../../shared/types/generated";

export function downloadExportArtifact(artifact: ExportArtifactDto): void {
  const blob = new Blob([artifact.payload_text], {
    type: "text/plain;charset=utf-8",
  });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = artifact.filename;
  anchor.rel = "noopener";
  document.body.append(anchor);
  anchor.click();
  anchor.remove();
  URL.revokeObjectURL(url);
}
