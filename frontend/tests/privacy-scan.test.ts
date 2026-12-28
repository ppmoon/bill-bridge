import { readdir, readFile, stat } from "node:fs/promises";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const FRONTEND_ROOT = join(import.meta.dirname, "..");
const SRC_ROOT = join(FRONTEND_ROOT, "src");
const INDEX_HTML = join(FRONTEND_ROOT, "index.html");

const CDN_PATTERN =
  /https?:\/\/(cdn\.|unpkg\.|fonts\.googleapis\.|cdnjs\.)/i;
const STORAGE_PATTERN = /\b(localStorage|sessionStorage|indexedDB)\b/;

async function collectFiles(dir: string): Promise<string[]> {
  const entries = await readdir(dir);
  const files: string[] = [];
  for (const entry of entries) {
    const fullPath = join(dir, entry);
    const info = await stat(fullPath);
    if (info.isDirectory()) {
      files.push(...(await collectFiles(fullPath)));
    } else {
      files.push(fullPath);
    }
  }
  return files;
}

describe("static privacy scan", () => {
  it("finds zero CDN URLs and zero persistence APIs in src and index.html", async () => {
    const files = [...(await collectFiles(SRC_ROOT)), INDEX_HTML];
    const violations: string[] = [];

    for (const file of files) {
      const contents = await readFile(file, "utf8");
      if (CDN_PATTERN.test(contents)) {
        violations.push(`${file}: external CDN URL`);
      }
      if (file.startsWith(SRC_ROOT) && STORAGE_PATTERN.test(contents)) {
        violations.push(`${file}: browser persistence API`);
      }
    }

    expect(violations).toEqual([]);
  });
});
