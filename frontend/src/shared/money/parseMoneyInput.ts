import type { CurrencyCode } from "../types/generated";
import { CURRENCY_SCALE_MAP } from "../types/generated";
import type { MinorUnitScale } from "./formatMoneyMinor";

const UNSIGNED_INT = /^(0|[1-9][0-9]*)$/;
const DECIMAL_INPUT = /^-?(0|[1-9][0-9]*)(\.[0-9]+)?$/;

export class InvalidMoneyInputError extends Error {
  readonly input: string;

  constructor(input: string, message: string) {
    super(message);
    this.name = "InvalidMoneyInputError";
    this.input = input;
  }
}

function scaleFor(currency: CurrencyCode): MinorUnitScale {
  return CURRENCY_SCALE_MAP[currency];
}

function stripGrouping(raw: string): string {
  return raw.trim().replace(/,/g, "").replace(/_/g, "");
}

/**
 * Parse a user-typed decimal amount into an integer minor-unit string.
 * Uses string splitting and BigInt only — never floating-point conversion.
 */
export function parseMoneyInputToMinor(
  raw: string,
  currency: CurrencyCode,
  options?: { allowNegative?: boolean },
): string {
  const allowNegative = options?.allowNegative === true;
  const cleaned = stripGrouping(raw);
  if (cleaned.length === 0) {
    throw new InvalidMoneyInputError(raw, "金额不能为空");
  }
  if (!DECIMAL_INPUT.test(cleaned) && !UNSIGNED_INT.test(cleaned.replace(/^-/, ""))) {
    throw new InvalidMoneyInputError(raw, "金额只能包含数字和小数点");
  }

  const negative = cleaned.startsWith("-");
  if (negative && !allowNegative) {
    throw new InvalidMoneyInputError(raw, "交易金额必须为非负数，方向由流入/流出表示");
  }

  const unsigned = negative ? cleaned.slice(1) : cleaned;
  if (unsigned.length === 0 || unsigned === ".") {
    throw new InvalidMoneyInputError(raw, "金额格式无效");
  }

  const scale = scaleFor(currency);
  const dot = unsigned.indexOf(".");
  const whole = dot === -1 ? unsigned : unsigned.slice(0, dot);
  const fraction = dot === -1 ? "" : unsigned.slice(dot + 1);

  if (whole.length === 0 || !UNSIGNED_INT.test(whole)) {
    throw new InvalidMoneyInputError(raw, "金额整数部分无效");
  }
  if (fraction.length > scale) {
    throw new InvalidMoneyInputError(
      raw,
      scale === 0
        ? `${currency} 不支持小数位`
        : `${currency} 最多 ${scale} 位小数`,
    );
  }
  if (fraction.length > 0 && !/^[0-9]+$/.test(fraction)) {
    throw new InvalidMoneyInputError(raw, "金额小数部分无效");
  }

  const paddedFraction = fraction.padEnd(scale, "0");
  const digits = `${whole}${paddedFraction}`.replace(/^0+(?=\d)/, "");
  const canonical = BigInt(digits.length === 0 ? "0" : digits).toString();
  if (negative && canonical !== "0") {
    return `-${canonical}`;
  }
  return canonical;
}

export function parseAmountMinor(raw: string, currency: CurrencyCode): string {
  return parseMoneyInputToMinor(raw, currency, { allowNegative: false });
}

export function parsePrintedBalanceMinor(
  raw: string,
  currency: CurrencyCode,
): string | null {
  const trimmed = raw.trim();
  if (trimmed.length === 0) {
    return null;
  }
  return parseMoneyInputToMinor(trimmed, currency, { allowNegative: true });
}
