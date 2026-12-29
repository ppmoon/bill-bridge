import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";

const fixturePath = path.join(
  path.dirname(fileURLToPath(import.meta.url)),
  "fixtures",
  "sign_flipped_bank.csv",
);

const fullstack = process.env.BILLBRIDGE_FULLSTACK === "1";

function collectExternalRequests(page: Page): string[] {
  const externalRequests: string[] = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.hostname !== "127.0.0.1" && url.hostname !== "localhost") {
      externalRequests.push(request.url());
    }
  });
  return externalRequests;
}

async function browserStorageLengths(page: Page): Promise<{
  local: number;
  session: number;
  indexedDb: number;
}> {
  return page.evaluate(async () => {
    const local = window["localStorage"].length;
    const session = window["sessionStorage"].length;
    const indexedDbApi = window["indexedDB"];
    let indexedDb = 0;
    if (indexedDbApi !== undefined && "databases" in indexedDbApi) {
      const databases = await indexedDbApi.databases();
      indexedDb = databases.length;
    }
    return { local, session, indexedDb };
  });
}

test.describe("full-stack local binary", () => {
  test.skip(!fullstack, "requires compiled bill-cli/bill-server with embedded SPA");

  test("four-stage loop stays on loopback with zero browser storage", async ({
    page,
  }) => {
    const externalRequests = collectExternalRequests(page);
    const apiCacheHeaders: string[] = [];
    page.on("response", (response) => {
      const url = new URL(response.url());
      if (url.pathname.startsWith("/api/v1/")) {
        apiCacheHeaders.push(response.headers()["cache-control"] ?? "");
      }
    });

    const documentResponse = await page.goto("/");
    expect(documentResponse).not.toBeNull();
    expect(documentResponse?.headers()["cache-control"]).toContain("no-store");
    expect(documentResponse?.headers()["content-security-policy"]).toContain(
      "default-src 'self'",
    );
    expect(documentResponse?.headers()["content-security-policy"]).toContain(
      "connect-src 'self'",
    );

    await expect(page.getByRole("heading", { name: "BillBridge" })).toBeVisible();
    await expect(page.getByText("本地令牌已就绪")).toBeVisible();

    await page.locator('input[type="file"]').setInputFiles(fixturePath);
    await expect(
      page.getByRole("heading", { name: "Step 1 · 本地脱敏（文本模式）" }),
    ).toBeVisible();
    await expect(page.getByText("脱敏结果预览")).toBeVisible();
    await page.getByRole("button", { name: "确认脱敏并冻结" }).click();

    await expect(
      page.getByRole("heading", { name: "Step 2 · 解析抽取" }),
    ).toBeVisible();
    await page.getByRole("button", { name: "开始本地解析" }).click();

    await expect(page.getByText("未对平 (Mismatch)")).toBeVisible();
    await page.getByRole("button", { name: "4. 分析与导出" }).click();
    await expect(page.getByText("常规导出已锁定")).toBeVisible();
    await expect(page.getByRole("button", { name: "导出文件" })).toBeDisabled();

    await page.getByRole("button", { name: "返回修复差额" }).click();
    await expect(page.getByText("未对平 (Mismatch)")).toBeVisible();
    await page.getByRole("button", { name: "翻转该行方向" }).click();
    await expect(page.getByText("已对平 (Verified)")).toBeVisible();

    await page.getByRole("button", { name: "4. 分析与导出" }).click();
    await expect(page.getByText("✓ 数据已验证")).toBeVisible();
    await expect(
      page.getByRole("button", { name: "Playbook 1 · 隐形订阅" }),
    ).toBeVisible();
    await page.getByRole("button", { name: "Playbook 2 · 收支与储蓄率" }).click();
    await expect(
      page.getByRole("button", { name: "Playbook 2 · 收支与储蓄率" }),
    ).toBeVisible();
    await page.getByRole("button", { name: "Playbook 3 · 异常与内转审计" }).click();
    await expect(
      page.getByRole("button", { name: "Playbook 3 · 异常与内转审计" }),
    ).toBeVisible();

    const downloadPromise = page.waitForEvent("download");
    await page.getByRole("button", { name: "导出文件（已对平）" }).click();
    const download = await downloadPromise;
    expect(download.suggestedFilename().length).toBeGreaterThan(0);

    const storage = await browserStorageLengths(page);
    expect(storage.local).toBe(0);
    expect(storage.session).toBe(0);
    expect(storage.indexedDb).toBe(0);
    expect(externalRequests).toEqual([]);
    expect(apiCacheHeaders.length).toBeGreaterThan(0);
    expect(apiCacheHeaders.every((value) => value.includes("no-store"))).toBe(
      true,
    );
  });
});
