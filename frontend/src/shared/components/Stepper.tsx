export type WorkflowStep = 1 | 2 | 3 | 4;

const STEPS: Array<{ id: WorkflowStep; label: string }> = [
  { id: 1, label: "1. 导入脱敏" },
  { id: 2, label: "2. 解析抽取" },
  { id: 3, label: "3. 对账工作台" },
  { id: 4, label: "4. 分析与导出" },
];

type StepperProps = {
  current: WorkflowStep;
  unlocked: WorkflowStep;
  onSelect: (step: WorkflowStep) => void;
};

export function Stepper({ current, unlocked, onSelect }: StepperProps) {
  return (
    <nav className="bb-stepper" aria-label="工作流步骤">
      {STEPS.map((step, index) => {
        const enabled = step.id <= unlocked;
        return (
          <span key={step.id} className="bb-stepper-item">
            {index > 0 ? <span className="bb-stepper-sep">→</span> : null}
            <button
              type="button"
              className={
                step.id === current
                  ? "bb-step bb-step-active"
                  : enabled
                    ? "bb-step"
                    : "bb-step bb-step-locked"
              }
              disabled={!enabled}
              onClick={() => onSelect(step.id)}
            >
              {step.label}
            </button>
          </span>
        );
      })}
    </nav>
  );
}
