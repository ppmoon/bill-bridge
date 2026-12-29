declare global {
  interface Window {
    __BILLBRIDGE_TOKEN__?: string;
  }
}

const SESSION_TOKEN_META = "billbridge-session-token";

function readMetaSessionToken(): string {
  if (typeof document === "undefined") {
    return "";
  }
  const meta = document.querySelector(`meta[name="${SESSION_TOKEN_META}"]`);
  const content = meta?.getAttribute("content")?.trim() ?? "";
  return content;
}

/** Read the loopback API token injected by the local host page, if present. */
export function readInjectedApiToken(): string {
  const metaToken = readMetaSessionToken();
  if (metaToken.length > 0) {
    return metaToken;
  }
  if (typeof window !== "undefined") {
    const injected = window.__BILLBRIDGE_TOKEN__;
    if (typeof injected === "string" && injected.length > 0) {
      return injected;
    }
  }
  const envToken = import.meta.env.VITE_BILLBRIDGE_TOKEN;
  return typeof envToken === "string" ? envToken : "";
}
