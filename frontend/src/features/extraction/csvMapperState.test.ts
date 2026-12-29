import { describe, expect, it } from "vitest";
import {
  createCsvMapperState,
  mapperIsComplete,
  parseCsvPreview,
  setMapperConvention,
  setMapperField,
  toCsvColumnMap,
} from "./csvMapperState";

const SAMPLE = `前言忽略
日期,摘要,金额,余额
2026-12-01,星巴克,38.00,100.00
2026-12-02,转账,12.50,87.50
`;

describe("CSV column mapper state", () => {
  it("skips preamble and reads header plus sample rows", () => {
    const preview = parseCsvPreview(SAMPLE);
    expect(preview.headers).toEqual(["日期", "摘要", "金额", "余额"]);
    expect(preview.sampleRows).toHaveLength(2);
    expect(preview.sampleRows[0]?.[1]).toBe("星巴克");
  });

  it("guesses date/description/amount/balance columns for generic CSV", () => {
    const state = createCsvMapperState(SAMPLE);
    expect(state.date).toBe(0);
    expect(state.description).toBe(1);
    expect(state.amount).toBe(2);
    expect(state.balance).toBe(3);
    expect(state.convention).toBe("signed_or_label");
    expect(mapperIsComplete(state)).toBe(true);
    expect(toCsvColumnMap(state)).toMatchObject({
      date: 0,
      amount: 2,
      balance: 3,
      convention: "signed_or_label",
      currency: "CNY",
    });
  });

  it("switches to debit/credit convention and requires a debit or credit column", () => {
    let state = createCsvMapperState("日期,借方,贷方\n2026-01-01,10.00,\n");
    state = setMapperConvention(state, "debit_credit");
    expect(state.amount).toBeNull();
    expect(state.debit).toBe(1);
    expect(state.credit).toBe(2);
    expect(mapperIsComplete(state)).toBe(true);
    state = setMapperField(state, "debit", null);
    state = setMapperField(state, "credit", null);
    expect(mapperIsComplete(state)).toBe(false);
    expect(toCsvColumnMap(state)).toBeNull();
  });
});
