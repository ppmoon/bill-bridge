import { ExtractionPlaceholder } from "../features/extraction";
import { ExportPlaceholder } from "../features/export";
import { PlaybooksPlaceholder } from "../features/playbooks";
import { RedactionPlaceholder } from "../features/redaction";
import { WorkbenchPlaceholder } from "../features/workbench";
import { AppShell } from "../shared/components/AppShell";

export function App() {
  return (
    <AppShell>
      <RedactionPlaceholder />
      <ExtractionPlaceholder />
      <WorkbenchPlaceholder />
      <PlaybooksPlaceholder />
      <ExportPlaceholder />
    </AppShell>
  );
}
