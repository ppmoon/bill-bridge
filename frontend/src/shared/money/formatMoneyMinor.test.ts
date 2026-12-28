import { describe, expect, it } from "vitest";
import {
  formatMoneyMinor,
  InvalidMinorAmountError,
  InvalidMinorUnitScaleError,
} from "./formatMoneyMinor";

describe("formatMoneyMinor", () => {
  it("formats zero for 0/2/3 decimal currencies", () => {
    expect(formatMoneyMinor("0", 0)).toBe("0");
    expect(formatMoneyMinor("0", 2)).toBe("0.00");
    expect(formatMoneyMinor("0", 3)).toBe("0.000");
  });

  it("formats two-decimal currencies with integer slicing", () => {
    expect(formatMoneyMinor("1", 2)).toBe("0.01");
    expect(formatMoneyMinor("12345", 2)).toBe("123.45");
    expect(formatMoneyMinor("100", 2)).toBe("1.00");
  });

  it("formats zero-decimal currencies without a decimal point", () => {
    expect(formatMoneyMinor("12345", 0)).toBe("12345");
    expect(formatMoneyMinor("1", 0)).toBe("1");
  });

  it("formats three-decimal currencies", () => {
    expect(formatMoneyMinor("1", 3)).toBe("0.001");
    expect(formatMoneyMinor("1234", 3)).toBe("1.234");
    expect(formatMoneyMinor("1000", 3)).toBe("1.000");
  });

  it("formats negative totals without float conversion", () => {
    expect(formatMoneyMinor("-1", 2)).toBe("-0.01");
    expect(formatMoneyMinor("-3500", 2)).toBe("-35.00");
    expect(formatMoneyMinor("-1", 0)).toBe("-1");
    expect(formatMoneyMinor("-1", 3)).toBe("-0.001");
    expect(formatMoneyMinor("-0", 2)).toBe("0.00");
  });

  it("preserves values beyond Number.MAX_SAFE_INTEGER", () => {
    expect(formatMoneyMinor("900719925474099300", 2)).toBe(
      "9007199254740993.00",
    );
    expect(formatMoneyMinor("-900719925474099300", 2)).toBe(
      "-9007199254740993.00",
    );
    expect(formatMoneyMinor("9007199254740993", 0)).toBe("9007199254740993");
    expect(formatMoneyMinor("9223372036854775807", 2)).toBe(
      "92233720368547758.07",
    );
  });

  it("rejects non-integer strings and unsupported scales", () => {
    expect(() => formatMoneyMinor("12.34", 2)).toThrow(InvalidMinorAmountError);
    expect(() => formatMoneyMinor("01", 2)).toThrow(InvalidMinorAmountError);
    expect(() => formatMoneyMinor("", 2)).toThrow(InvalidMinorAmountError);
    expect(() => formatMoneyMinor("123", 1 as never)).toThrow(
      InvalidMinorUnitScaleError,
    );
  });
});
