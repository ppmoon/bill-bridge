import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, devices } from "@playwright/test";

const frontendRoot = path.dirname(fileURLToPath(import.meta.url));
const fullstackPort = 18765;

function resolveBillBridgeBin(): string | null {
  const fromEnv = process.env.BILL_BRIDGE_BIN;
  if (fromEnv !== undefined && fromEnv.length > 0 && existsSync(fromEnv)) {
    return path.resolve(fromEnv);
  }
  const candidates = [
    path.resolve(frontendRoot, "../backend/target/release/bill-cli"),
    path.resolve(frontendRoot, "../backend/target/debug/bill-cli"),
  ];
  return candidates.find((candidate) => existsSync(candidate)) ?? null;
}

const billBridgeBin = resolveBillBridgeBin();
const fullstack = billBridgeBin !== null;
if (fullstack) {
  process.env.BILLBRIDGE_FULLSTACK = "1";
}

const fullstackCommand =
  billBridgeBin === null
    ? ""
    : `${billBridgeBin} --port ${fullstackPort} --no-open`;

export default defineConfig({
  testDir: "./e2e",
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  reporter: "list",
  use: {
    baseURL: fullstack
      ? `http://127.0.0.1:${fullstackPort}`
      : "http://127.0.0.1:5173",
    trace: "on-first-retry",
    acceptDownloads: true,
  },
  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"] },
    },
  ],
  webServer: fullstack
    ? {
        command: fullstackCommand,
        url: `http://127.0.0.1:${fullstackPort}`,
        reuseExistingServer: !process.env.CI,
        timeout: 120_000,
      }
    : {
        command: "npm run dev",
        url: "http://127.0.0.1:5173",
        reuseExistingServer: !process.env.CI,
        timeout: 120_000,
      },
});
