import { Stepper, type WorkflowStep } from "./Stepper";

type TopBarProps = {
  currentStep: WorkflowStep;
  unlockedStep: WorkflowStep;
  sessionId: string | null;
  tokenReady: boolean;
  onSelectStep: (step: WorkflowStep) => void;
  onClearSession: () => void;
};

export function TopBar({
  currentStep,
  unlockedStep,
  sessionId,
  tokenReady,
  onSelectStep,
  onClearSession,
}: TopBarProps) {
  return (
    <header className="bb-topbar">
      <div className="bb-brand">
        <h1>BillBridge</h1>
        <p>本地优先 · 默认零落盘 · 整数分对账</p>
      </div>
      <Stepper
        current={currentStep}
        unlocked={unlockedStep}
        onSelect={onSelectStep}
      />
      <div className="bb-topbar-status">
        <span className="bb-pill" title={sessionId ?? "尚未创建会话"}>
          {sessionId === null ? "纯内存运行中" : "会话已建立 · 零落盘"}
        </span>
        <span className={tokenReady ? "bb-pill bb-pill-ok" : "bb-pill bb-pill-warn"}>
          {tokenReady ? "本地令牌已就绪" : "等待本地令牌"}
        </span>
        <button
          type="button"
          className="bb-btn bb-btn-danger"
          onClick={onClearSession}
          disabled={sessionId === null}
        >
          清空当前会话
        </button>
      </div>
    </header>
  );
}
