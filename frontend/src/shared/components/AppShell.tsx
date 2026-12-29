import type { ReactNode } from "react";
import { SessionSidebar, type SidebarDocument } from "./SessionSidebar";
import { TopBar } from "./TopBar";
import type { WorkflowStep } from "./Stepper";

type AppShellProps = {
  currentStep: WorkflowStep;
  unlockedStep: WorkflowStep;
  sessionId: string | null;
  tokenReady: boolean;
  documents: SidebarDocument[];
  selectedDocumentId: string | null;
  errorMessage: string | null;
  onSelectStep: (step: WorkflowStep) => void;
  onClearSession: () => void;
  onSelectDocument: (documentId: string) => void;
  onImportClick: () => void;
  children: ReactNode;
};

export function AppShell({
  currentStep,
  unlockedStep,
  sessionId,
  tokenReady,
  documents,
  selectedDocumentId,
  errorMessage,
  onSelectStep,
  onClearSession,
  onSelectDocument,
  onImportClick,
  children,
}: AppShellProps) {
  return (
    <div className="bb-shell">
      <TopBar
        currentStep={currentStep}
        unlockedStep={unlockedStep}
        sessionId={sessionId}
        tokenReady={tokenReady}
        onSelectStep={onSelectStep}
        onClearSession={onClearSession}
      />
      {errorMessage !== null ? (
        <div className="bb-error-banner" role="alert">
          {errorMessage}
        </div>
      ) : null}
      <div className="bb-body">
        <SessionSidebar
          documents={documents}
          selectedDocumentId={selectedDocumentId}
          onSelectDocument={onSelectDocument}
          onImportClick={onImportClick}
        />
        <main className="bb-main">{children}</main>
      </div>
    </div>
  );
}
