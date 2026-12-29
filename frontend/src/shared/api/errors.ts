export type ApiErrorBody = {
  error: {
    code: string;
    message: string;
    details?: unknown;
  };
};

export class BillBridgeApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly details: unknown;

  constructor(status: number, code: string, message: string, details?: unknown) {
    super(message);
    this.name = "BillBridgeApiError";
    this.status = status;
    this.code = code;
    this.details = details;
  }
}

/** HTTP 409 REVISION_CONFLICT — caller should resync from the latest ledger snapshot. */
export class RevisionConflictError extends BillBridgeApiError {
  readonly latestSnapshot: unknown;

  constructor(message: string, latestSnapshot: unknown, details?: unknown) {
    super(409, "REVISION_CONFLICT", message, details);
    this.name = "RevisionConflictError";
    this.latestSnapshot = latestSnapshot;
  }
}

export function isRevisionConflictError(
  error: unknown,
): error is RevisionConflictError {
  return error instanceof RevisionConflictError;
}

const USER_MESSAGES: Record<string, string> = {
  INVALID_LOCAL_TOKEN: "本地访问令牌无效或缺失，请使用本机启动页提供的令牌后重试。",
  FORBIDDEN_ORIGIN: "请求来源不被允许，请仅通过本机 127.0.0.1 访问 BillBridge。",
  NOT_FOUND: "未找到对应的会话、文档或账单，请重新导入或刷新当前会话。",
  REVISION_CONFLICT: "账单版本已变化，已按最新快照重新同步，请核对后再提交。",
  PAYLOAD_TOO_LARGE: "文件过大或当前会话内存已达上限，请拆分文件或清空会话后重试。",
  PDF_ENCRYPTED_UNSUPPORTED:
    "该 PDF 受密码保护，当前版本无法在本地解锁。请先解除密码，或改用 CSV / 截图导入。",
  UNSUPPORTED_FORMAT: "不支持的文件格式。请导入 CSV、文本、PDF、PNG 或 JPEG。",
  UNSUPPORTED_ENCODING: "无法识别文件编码。请另存为 UTF-8 或 GB18030 后再导入。",
  CORRUPT_DOCUMENT: "文件已损坏或无法解析，请检查后重新导入。",
  INVALID_PNG: "脱敏图像不是有效的 PNG，请重新导出涂黑后的页面。",
  REDACTION_VERIFICATION_FAILED:
    "物理涂黑校验失败：遮罩区域内仍有未覆盖像素。请重新涂黑后再次确认。",
  RAW_BYTES_ALREADY_RELEASED: "原始文件字节已释放，无法再次预览未脱敏内容。",
  RAW_BYTES_REQUIRED: "确认脱敏需要仍驻留内存的原始文件，请重新导入。",
  ILLEGAL_TRANSITION: "当前文档状态不允许该操作，请按导入 → 脱敏 → 抽取的顺序继续。",
  INVALID_REDACTION_INPUT: "脱敏确认参数无效，请检查涂黑区域后重试。",
  EGRESS_CONSENT_REQUIRED:
    "尚未获得有效的一次性视觉授权令牌。请先在授权弹窗中确认后再发送脱敏图像。",
  CONSENT_HASH_MISMATCH: "授权指纹与当前脱敏产物不一致，请重新确认脱敏并再次授权。",
  EGRESS_TARGET_FORBIDDEN: "目标视觉模型端点不被允许。请使用本地 Ollama 或 HTTPS BYOK 地址。",
  VISION_RATE_LIMITED: "视觉模型请求过于频繁，请稍后重试，或改用本地确定性解析 / 手工处理。",
  VISION_SCHEMA_INVALID:
    "视觉模型返回了无法识别的结果。可重试、切换本地 Ollama / BYOK，或改用本地解析。",
  VISION_PROVIDER_TIMEOUT: "视觉模型响应超时。可重试，或回退到本地确定性解析 / 手工模式。",
  VISION_TRANSPORT: "无法连接视觉模型服务。请检查端点是否可达，或改用本地解析。",
  CSV_HEADER_NOT_FOUND: "未能自动识别 CSV 表头，请使用列映射指定日期、摘要与金额列。",
  MALFORMED_CSV: "CSV 内容无法解析，请检查分隔符与引号后重试。",
  MALFORMED_PDF: "PDF 无法解析。若为扫描件，请按图像流程进行物理涂黑。",
  NO_TRANSACTION_ROWS: "未解析到交易行。请检查列映射或改用视觉抽取。",
  INVALID_DATE: "日期未通过公历校验，请检查账单日期格式。",
  BAD_REQUEST: "请求参数无效，请检查后重试。",
  HTTP_ERROR: "本地服务返回了无法识别的错误。",
  NETWORK_ERROR: "无法连接本地 BillBridge 服务，请确认后端已在 127.0.0.1 启动。",
  EXPORT_BLOCKED_BY_MISMATCH:
    "所选账单尚未对平，常规导出已锁定。请返回工作台修复差额，或在二次确认后强制导出。",
  STALE_FORCE_EXPORT_ACK:
    "强制导出确认已过期：账单版本或差额已变化，请重新核对后再确认。",
  UNPROCESSABLE_ENTITY: "本地服务拒绝了该操作，请检查输入后重试。",
  CURRENCY_MISMATCH: "币种不一致，无法完成该操作。",
  INTEGER_OVERFLOW: "整数金额超出可表示范围。",
};

export function userFacingErrorMessage(error: unknown): string {
  if (error instanceof BillBridgeApiError) {
    const mapped = USER_MESSAGES[error.code];
    if (mapped !== undefined) {
      return mapped;
    }
    if (error.status === 413) {
      return USER_MESSAGES.PAYLOAD_TOO_LARGE ?? error.message;
    }
    if (error.status === 429) {
      return USER_MESSAGES.VISION_RATE_LIMITED ?? error.message;
    }
    if (error.status === 502) {
      return USER_MESSAGES.VISION_SCHEMA_INVALID ?? error.message;
    }
    if (error.status === 504) {
      return USER_MESSAGES.VISION_PROVIDER_TIMEOUT ?? error.message;
    }
    if (error.status === 409) {
      return USER_MESSAGES.ILLEGAL_TRANSITION ?? error.message;
    }
    if (error.status === 422 && error.code === "PDF_ENCRYPTED_UNSUPPORTED") {
      return USER_MESSAGES.PDF_ENCRYPTED_UNSUPPORTED ?? error.message;
    }
    return error.message;
  }
  if (error instanceof TypeError) {
    return USER_MESSAGES.NETWORK_ERROR ?? "无法连接本地 BillBridge 服务。";
  }
  if (error instanceof Error && error.message.length > 0) {
    return error.message;
  }
  return "发生未知错误，请重试。";
}

export function isVisionFailure(error: unknown): boolean {
  if (!(error instanceof BillBridgeApiError)) {
    return false;
  }
  return (
    error.status === 429 ||
    error.status === 502 ||
    error.status === 504 ||
    error.code === "VISION_RATE_LIMITED" ||
    error.code === "VISION_SCHEMA_INVALID" ||
    error.code === "VISION_PROVIDER_TIMEOUT" ||
    error.code === "VISION_TRANSPORT"
  );
}
