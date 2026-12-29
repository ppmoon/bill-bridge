export type VisionProviderKind = "VisionByok" | "VisionOllama";

export function canAuthorizeVision(acknowledged: boolean): boolean {
  return acknowledged;
}

export function isLoopbackEndpoint(endpointUrl: string): boolean {
  try {
    const url = new URL(endpointUrl);
    return (
      url.hostname === "127.0.0.1" ||
      url.hostname === "localhost" ||
      url.hostname === "[::1]"
    );
  } catch {
    return false;
  }
}

export function providerTarget(
  kind: VisionProviderKind,
  endpointUrl: string,
): string {
  const trimmed = endpointUrl.trim();
  if (kind === "VisionOllama") {
    return trimmed.startsWith("ollama:") ? trimmed : `ollama:${trimmed}`;
  }
  return trimmed.startsWith("byok:") ? trimmed : `byok:${trimmed}`;
}

export const DEFAULT_OLLAMA_ENDPOINT = "http://127.0.0.1:11434/api/generate";
export const DEFAULT_BYOK_ENDPOINT = "https://api.openai.com/v1/chat/completions";
export const DEFAULT_OLLAMA_MODEL = "llava";
export const DEFAULT_BYOK_MODEL = "gpt-4o";
