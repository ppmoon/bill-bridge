import type { CurrencyCode, MoneyMinorDto, MoneyTotalDto } from "../types/generated";
import { CURRENCY_SCALE_MAP } from "../types/generated";
import { formatMoneyMinor } from "./formatMoneyMinor";

const CURRENCY_SYMBOL: Record<CurrencyCode, string> = {
  CNY: "¥",
  USD: "$",
  HKD: "HK$",
  EUR: "€",
  GBP: "£",
  JPY: "¥",
  SGD: "S$",
  AUD: "A$",
  CAD: "C$",
};

export function formatMinorAmount(
  amountMinor: string,
  currency: CurrencyCode,
): string {
  return formatMoneyMinor(amountMinor, CURRENCY_SCALE_MAP[currency]);
}

export function formatMoneyDto(money: MoneyMinorDto | MoneyTotalDto): string {
  const formatted = formatMinorAmount(money.amount_minor, money.currency);
  const symbol = CURRENCY_SYMBOL[money.currency];
  if (formatted.startsWith("-")) {
    return `-${symbol}${formatted.slice(1)}`;
  }
  return `${symbol}${formatted}`;
}

export function formatSignedCashflow(
  amount: MoneyMinorDto,
  direction: "inflow" | "outflow",
): string {
  const formatted = formatMoneyDto(amount);
  return direction === "inflow" ? `+${formatted}` : `-${formatted}`;
}

/** Format integer basis points as a percent string without floating-point math. */
export function formatBasisPoints(bps: number): string {
  if (!Number.isInteger(bps)) {
    throw new Error("basis points must be an integer");
  }
  const negative = bps < 0;
  const unsigned = negative ? -bps : bps;
  const whole = Math.trunc(unsigned / 100);
  const fraction = unsigned % 100;
  const body = `${whole}.${fraction.toString().padStart(2, "0")}%`;
  return negative ? `-${body}` : body;
}

export function absMinorString(amountMinor: string): string {
  return amountMinor.startsWith("-") ? amountMinor.slice(1) : amountMinor;
}
