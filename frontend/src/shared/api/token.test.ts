/**
 * @vitest-environment jsdom
 */
import { afterEach, describe, expect, it } from "vitest";
import { readInjectedApiToken } from "./token";

describe("readInjectedApiToken", () => {
  afterEach(() => {
    document
      .querySelectorAll('meta[name="billbridge-session-token"]')
      .forEach((node) => node.remove());
    delete window.__BILLBRIDGE_TOKEN__;
  });

  it("reads the per-run session token from the injected meta tag", () => {
    const meta = document.createElement("meta");
    meta.setAttribute("name", "billbridge-session-token");
    meta.setAttribute("content", "meta-session-token");
    document.head.append(meta);
    expect(readInjectedApiToken()).toBe("meta-session-token");
  });
});
