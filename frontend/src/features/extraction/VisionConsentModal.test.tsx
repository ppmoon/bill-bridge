/** @vitest-environment jsdom */
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { VisionConsentModal } from "./VisionConsentModal";
import { canAuthorizeVision } from "./visionConsent";

describe("Vision consent modal gating", () => {
  it("keeps authorize disabled until the explicit checkbox is confirmed", async () => {
    const user = userEvent.setup();
    const onAuthorize = vi.fn(async () => undefined);
    render(
      <VisionConsentModal
        open
        sanitizedHash="abc123"
        providerKind="VisionOllama"
        endpointUrl="http://127.0.0.1:11434/api/generate"
        modelName="llava"
        busy={false}
        onAuthorize={onAuthorize}
        onBackToRedaction={() => undefined}
        onCancel={() => undefined}
      />,
    );

    expect(screen.getByText("abc123")).toBeTruthy();
    expect(screen.getByText("本地回环地址 · 无外网传输")).toBeTruthy();
    const authorize = screen.getByRole("button", { name: "授权并开始视觉抽取" });
    expect(authorize).toHaveProperty("disabled", true);
    expect(canAuthorizeVision(false)).toBe(false);

    await user.click(
      screen.getByLabelText("我已检查上述脱敏预览，确认不含敏感隐私信息，授权本次发送。"),
    );
    expect(authorize).toHaveProperty("disabled", false);
    await user.click(authorize);
    expect(onAuthorize).toHaveBeenCalledTimes(1);
  });
});
