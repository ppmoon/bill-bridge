import type {
  CsvColumnMapDto,
  CurrencyCode,
  DirectionConventionDto,
} from "../../shared/types/generated";

export type CsvMapperState = {
  headers: string[];
  sampleRows: string[][];
  date: number | null;
  description: number | null;
  merchant: number | null;
  amount: number | null;
  debit: number | null;
  credit: number | null;
  balance: number | null;
  direction: number | null;
  convention: DirectionConventionDto;
  currency: CurrencyCode;
};

const DATE_HINTS = ["日期", "交易时间", "交易日期", "date", "time", "booking"];
const DESC_HINTS = ["摘要", "说明", "商品", "备注", "description", "desc", "memo"];
const MERCHANT_HINTS = ["商户", "对方", "交易对方", "merchant", "counterparty", "payee"];
const AMOUNT_HINTS = ["金额", "交易金额", "amount"];
const DEBIT_HINTS = ["借方", "支出", "debit", "outflow"];
const CREDIT_HINTS = ["贷方", "收入", "credit", "inflow"];
const BALANCE_HINTS = ["余额", "balance"];
const DIRECTION_HINTS = ["收/支", "收支", "方向", "direction"];

export function parseCsvPreview(text: string, maxRows = 10): {
  headers: string[];
  sampleRows: string[][];
} {
  const records = parseRfc4180(text).filter((row) =>
    row.some((cell) => cell.trim().length > 0),
  );
  if (records.length === 0) {
    return { headers: [], sampleRows: [] };
  }
  const headerIndex = findHeaderIndex(records);
  const headers = records[headerIndex] ?? [];
  const sampleRows = records.slice(headerIndex + 1, headerIndex + 1 + maxRows);
  return { headers, sampleRows };
}

export function createCsvMapperState(
  text: string,
  currency: CurrencyCode = "CNY",
): CsvMapperState {
  const { headers, sampleRows } = parseCsvPreview(text);
  const date = guessColumn(headers, DATE_HINTS);
  const description = guessColumn(headers, DESC_HINTS);
  const merchant = guessColumn(headers, MERCHANT_HINTS);
  const amount = guessColumn(headers, AMOUNT_HINTS);
  const debit = guessColumn(headers, DEBIT_HINTS);
  const credit = guessColumn(headers, CREDIT_HINTS);
  const balance = guessColumn(headers, BALANCE_HINTS);
  const direction = guessColumn(headers, DIRECTION_HINTS);
  const convention: DirectionConventionDto =
    debit !== null && credit !== null ? "debit_credit" : "signed_or_label";
  return {
    headers,
    sampleRows,
    date,
    description,
    merchant,
    amount: convention === "debit_credit" ? null : amount,
    debit,
    credit,
    balance,
    direction,
    convention,
    currency,
  };
}

export function setMapperField(
  state: CsvMapperState,
  field:
    | "date"
    | "description"
    | "merchant"
    | "amount"
    | "debit"
    | "credit"
    | "balance"
    | "direction",
  column: number | null,
): CsvMapperState {
  return { ...state, [field]: column };
}

export function setMapperConvention(
  state: CsvMapperState,
  convention: DirectionConventionDto,
): CsvMapperState {
  if (convention === "debit_credit") {
    return { ...state, convention, amount: null };
  }
  return { ...state, convention, debit: null, credit: null };
}

export function mapperIsComplete(state: CsvMapperState): boolean {
  if (state.date === null) {
    return false;
  }
  if (state.convention === "debit_credit") {
    return state.debit !== null || state.credit !== null;
  }
  return state.amount !== null;
}

export function toCsvColumnMap(state: CsvMapperState): CsvColumnMapDto | null {
  if (!mapperIsComplete(state) || state.date === null) {
    return null;
  }
  return {
    date: state.date,
    description: state.description,
    merchant: state.merchant,
    amount: state.convention === "signed_or_label" ? state.amount : null,
    debit: state.convention === "debit_credit" ? state.debit : null,
    credit: state.convention === "debit_credit" ? state.credit : null,
    balance: state.balance,
    direction: state.direction,
    convention: state.convention,
    currency: state.currency,
  };
}

function guessColumn(headers: string[], hints: string[]): number | null {
  const lowered = headers.map((header) => header.trim().toLowerCase());
  for (const hint of hints) {
    const needle = hint.toLowerCase();
    const index = lowered.findIndex((header) => header.includes(needle));
    if (index >= 0) {
      return index;
    }
  }
  return null;
}

function findHeaderIndex(records: string[][]): number {
  for (let i = 0; i < Math.min(records.length, 40); i += 1) {
    const joined = (records[i] ?? []).join("").toLowerCase();
    if (
      DATE_HINTS.some((hint) => joined.includes(hint.toLowerCase())) ||
      AMOUNT_HINTS.some((hint) => joined.includes(hint.toLowerCase()))
    ) {
      return i;
    }
  }
  return 0;
}

export function parseRfc4180(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let inQuotes = false;
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"') {
        if (text[i + 1] === '"') {
          cell += '"';
          i += 1;
        } else {
          inQuotes = false;
        }
      } else {
        cell += ch;
      }
      continue;
    }
    if (ch === '"') {
      inQuotes = true;
      continue;
    }
    if (ch === ",") {
      row.push(cell);
      cell = "";
      continue;
    }
    if (ch === "\n") {
      row.push(cell);
      rows.push(row);
      row = [];
      cell = "";
      continue;
    }
    if (ch === "\r") {
      continue;
    }
    cell += ch;
  }
  if (cell.length > 0 || row.length > 0) {
    row.push(cell);
    rows.push(row);
  }
  return rows;
}
