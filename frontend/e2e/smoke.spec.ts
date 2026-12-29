import { expect, test } from "@playwright/test";

test("SPA renders BillBridge with zero external network requests", async ({
  page,
}) => {
  const externalRequests: string[] = [];

  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.hostname !== "127.0.0.1" && url.hostname !== "localhost") {
      externalRequests.push(request.url());
    }
  });

  await page.goto("/");
  await expect(page.getByRole("heading", { name: "BillBridge" })).toBeVisible();
  await expect(page).toHaveTitle("BillBridge");
  expect(externalRequests).toEqual([]);
});
