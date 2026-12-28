import { ESLint } from "eslint";
import { describe, expect, it } from "vitest";

async function lintSource(source: string): Promise<ESLint.LintResult> {
  const eslint = new ESLint({
    cwd: joinFrontendRoot(),
  });
  const [result] = await eslint.lintText(source, {
    filePath: "src/eslint-guardrail-fixture.ts",
  });
  if (result === undefined) {
    throw new Error("ESLint returned no result");
  }
  return result;
}

function joinFrontendRoot(): string {
  return new URL("..", import.meta.url).pathname;
}

describe("ESLint privacy and money guardrails", () => {
  it("passes a clean source file", async () => {
    const result = await lintSource(
      'export const label = "BillBridge";\nexport const amount = "12345";\n',
    );
    expect(result.errorCount).toBe(0);
  });

  it("rejects parseFloat under INV-03", async () => {
    const result = await lintSource("export const n = parseFloat('1.23');\n");
    expect(result.errorCount).toBeGreaterThan(0);
    expect(
      result.messages.some(
        (message) =>
          message.ruleId === "no-restricted-syntax" ||
          message.ruleId === "no-restricted-globals",
      ),
    ).toBe(true);
  });

  it("rejects browser persistence APIs under INV-02", async () => {
    const result = await lintSource(
      "export function leak() { return localStorage.length + sessionStorage.length + indexedDB; }\n",
    );
    expect(result.errorCount).toBeGreaterThan(0);
    expect(
      result.messages.some(
        (message) =>
          message.ruleId === "no-restricted-syntax" ||
          message.ruleId === "no-restricted-globals",
      ),
    ).toBe(true);
  });
});
