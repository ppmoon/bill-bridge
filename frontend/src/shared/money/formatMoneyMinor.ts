const DECIMAL_INT = /^-?(0|[1-9][0-9]*)$/;

export type MinorUnitScale = 0 | 2 | 3;

export class InvalidMinorAmountError extends Error {
  readonly amountMinor: string;

  constructor(amountMinor: string) {
    super(`Invalid integer minor-unit amount: ${amountMinor}`);
    this.name = "InvalidMinorAmountError";
    this.amountMinor = amountMinor;
  }
}

export class InvalidMinorUnitScaleError extends Error {
  readonly scale: number;

  constructor(scale: number) {
    super(`Unsupported minor-unit scale: ${scale}`);
    this.name = "InvalidMinorUnitScaleError";
    this.scale = scale;
  }
}

function assertScale(scale: number): asserts scale is MinorUnitScale {
  if (scale !== 0 && scale !== 2 && scale !== 3) {
    throw new InvalidMinorUnitScaleError(scale);
  }
}

/**
 * Format a decimal integer minor-unit string for display.
 * Uses BigInt validation and string slicing only — no floating-point arithmetic.
 */
export function formatMoneyMinor(
  amountMinor: string,
  scale: MinorUnitScale,
): string {
  assertScale(scale);

  if (!DECIMAL_INT.test(amountMinor)) {
    throw new InvalidMinorAmountError(amountMinor);
  }

  const negative = amountMinor.startsWith("-");
  const unsigned = negative ? amountMinor.slice(1) : amountMinor;
  const canonical = BigInt(unsigned).toString();

  if (scale === 0) {
    return negative && canonical !== "0" ? `-${canonical}` : canonical;
  }

  const padded = canonical.padStart(scale + 1, "0");
  const whole = padded.slice(0, -scale);
  const fraction = padded.slice(-scale);
  const formatted = `${whole}.${fraction}`;
  return negative && canonical !== "0" ? `-${formatted}` : formatted;
}
