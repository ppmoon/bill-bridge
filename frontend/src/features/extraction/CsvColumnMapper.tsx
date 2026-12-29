import type { DirectionConventionDto } from "../../shared/types/generated";
import {
  mapperIsComplete,
  setMapperConvention,
  setMapperField,
  type CsvMapperState,
} from "./csvMapperState";

type MapperField =
  | "date"
  | "description"
  | "merchant"
  | "amount"
  | "debit"
  | "credit"
  | "balance"
  | "direction";

type CsvColumnMapperProps = {
  state: CsvMapperState;
  onChange: (state: CsvMapperState) => void;
};

function ColumnSelect({
  label,
  value,
  headers,
  optional,
  onChange,
}: {
  label: string;
  value: number | null;
  headers: string[];
  optional: boolean;
  onChange: (column: number | null) => void;
}) {
  return (
    <label className="bb-mapper-field">
      {label}
      <select
        value={value === null ? "" : String(value)}
        onChange={(event) => {
          const raw = event.target.value;
          onChange(raw.length === 0 ? null : Number.parseInt(raw, 10));
        }}
      >
        {optional ? <option value="">忽略</option> : <option value="">请选择</option>}
        {headers.map((header, index) => (
          <option key={`${header}-${index}`} value={String(index)}>
            {index + 1}. {header.length > 0 ? header : `列 ${index + 1}`}
          </option>
        ))}
      </select>
    </label>
  );
}

export function CsvColumnMapper({ state, onChange }: CsvColumnMapperProps) {
  function update(field: MapperField, column: number | null) {
    onChange(setMapperField(state, field, column));
  }

  return (
    <section className="bb-mapper" aria-labelledby="csv-mapper-heading">
      <h3 id="csv-mapper-heading">CSV 列映射</h3>
      <p className="bb-muted">请为日期、摘要与金额（或借贷列）指定对应列，金额计算仍由本地后端完成。</p>
      <div className="bb-mapper-grid">
        <ColumnSelect
          label="日期"
          value={state.date}
          headers={state.headers}
          optional={false}
          onChange={(column) => update("date", column)}
        />
        <ColumnSelect
          label="摘要"
          value={state.description}
          headers={state.headers}
          optional
          onChange={(column) => update("description", column)}
        />
        <ColumnSelect
          label="商户"
          value={state.merchant}
          headers={state.headers}
          optional
          onChange={(column) => update("merchant", column)}
        />
        <label className="bb-mapper-field">
          方向约定
          <select
            value={state.convention}
            onChange={(event) =>
              onChange(
                setMapperConvention(
                  state,
                  event.target.value as DirectionConventionDto,
                ),
              )
            }
          >
            <option value="signed_or_label">带符号金额 / 收支标签</option>
            <option value="debit_credit">借方 / 贷方分列</option>
          </select>
        </label>
        {state.convention === "signed_or_label" ? (
          <>
            <ColumnSelect
              label="金额"
              value={state.amount}
              headers={state.headers}
              optional={false}
              onChange={(column) => update("amount", column)}
            />
            <ColumnSelect
              label="方向列（可选）"
              value={state.direction}
              headers={state.headers}
              optional
              onChange={(column) => update("direction", column)}
            />
          </>
        ) : (
          <>
            <ColumnSelect
              label="借方 / 支出"
              value={state.debit}
              headers={state.headers}
              optional
              onChange={(column) => update("debit", column)}
            />
            <ColumnSelect
              label="贷方 / 收入"
              value={state.credit}
              headers={state.headers}
              optional
              onChange={(column) => update("credit", column)}
            />
          </>
        )}
        <ColumnSelect
          label="余额（可选）"
          value={state.balance}
          headers={state.headers}
          optional
          onChange={(column) => update("balance", column)}
        />
      </div>
      <div className="bb-table-wrap">
        <table className="bb-sample-table">
          <thead>
            <tr>
              {state.headers.map((header, index) => (
                <th key={`${header}-${index}`}>{header.length > 0 ? header : `列 ${index + 1}`}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {state.sampleRows.map((row, rowIndex) => (
              <tr key={`sample-${rowIndex}`}>
                {state.headers.map((_, colIndex) => (
                  <td key={`cell-${rowIndex}-${colIndex}`}>{row[colIndex] ?? ""}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {!mapperIsComplete(state) ? (
        <p className="bb-inline-error">请至少映射日期列，以及金额列或借/贷列。</p>
      ) : null}
    </section>
  );
}
