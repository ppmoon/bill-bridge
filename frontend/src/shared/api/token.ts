declare global {
  interface Window {
    __BILLBRIDGE_TOKEN__?: string;
  }
}

/** Read the loopback API token injected by the local host page, if present. */
export function readInjectedApiToken(): string {
  if (typeof window !== "undefined") {
    const injected = window.__BILLBRIDGE_TOKEN__;
    if (typeof injected === "string" && injected.length > 0) {
      return injected;
    }
  }
  const envToken = import.meta.env.VITE_BILLBRIDGE_TOKEN;
  return typeof envToken === "string" ? envToken : "";
}
