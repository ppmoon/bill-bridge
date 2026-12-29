import { describe, expect, it } from "vitest";
import {
  InvalidMoneyInputError,
  parseAmountMinor,
  parsePrintedBalanceMinor,
} from "./parseMoneyInput";

describe("parseMoneyInput integer minor units", () => {
  it("parses CNY decimals into integer fen without floating point", () => {
    expect(parseAmountMinor("123.45", "CNY")).toBe("12345");
    expect(parseAmountMinor("0.01", "CNY")).toBe("1");
    expect(parseAmountMinor("1,234.50", "CNY")).toBe("123450");
    expect(parseAmountMinor("10", "CNY")).toBe("1000");
  });

  it("parses JPY as zero-decimal minor units", () => {
    expect(parseAmountMinor("12345", "JPY")).toBe("12345");
    expect(() => parseAmountMinor("12.3", "JPY")).toThrow(InvalidMoneyInputError);
  });

  it("rejects extra fractional digits and negative transaction amounts", () => {
    expect(() => parseAmountMinor("1.234", "CNY")).toThrow(InvalidMoneyInputError);
    expect(() => parseAmountMinor("-1.00", "CNY")).toThrow(InvalidMoneyInputError);
    expect(() => parseAmountMinor("abc", "CNY")).toThrow(InvalidMoneyInputError);
  });

  it("allows signed printed balances and blank-to-null", () => {
    expect(parsePrintedBalanceMinor("-256.00", "CNY")).toBe("-25600");
    expect(parsePrintedBalanceMinor("  ", "CNY")).toBeNull();
  });

  it("preserves values beyond Number.MAX_SAFE_INTEGER", () => {
    expect(parseAmountMinor("9007199254740993.00", "CNY")).toBe(
      "900719925474099300",
    );
  });
});
