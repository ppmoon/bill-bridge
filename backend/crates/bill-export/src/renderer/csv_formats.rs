use bill_domain::{CashflowDirection, StatementLedger};

use crate::csv::{csv_raw_cell, csv_row, csv_text_cell};
use crate::error::ExportError;
use crate::money_fmt::{format_money_minor_signed, format_money_total};

pub(crate) fn render_standard_csv(
    ledgers: &[StatementLedger],
    warning_header: Option<&str>,
) -> Result<String, ExportError> {
    let mut out = String::new();
    write_warning_lines(&mut out, warning_header, '#');
    out.push_str(&csv_row(&[
        csv_raw_cell("statement_id"),
        csv_raw_cell("sequence_no"),
        csv_raw_cell("booking_date"),
        csv_raw_cell("counterparty"),
        csv_raw_cell("description"),
        csv_raw_cell("amount"),
        csv_raw_cell("currency"),
        csv_raw_cell("direction"),
        csv_raw_cell("printed_balance"),
        csv_raw_cell("category"),
        csv_raw_cell("notes"),
    ]));
    out.push('\n');
    for ledger in ledgers {
        for row in ledger.rows.iter().filter(|row| row.is_active()) {
            let signed = row.signed_delta();
            out.push_str(&csv_row(&[
                csv_raw_cell(&ledger.id.to_string()),
                csv_raw_cell(&row.sequence_no.to_string()),
                csv_raw_cell(row.booking_date.as_str()),
                csv_text_cell(&row.counterparty),
                csv_text_cell(&row.description),
                csv_raw_cell(&format_money_minor_signed(row.amount, signed)),
                csv_raw_cell(row.amount.currency.as_str()),
                csv_raw_cell(direction_label(row.direction)),
                csv_raw_cell(
                    &row.printed_balance
                        .map(format_money_total)
                        .unwrap_or_default(),
                ),
                csv_text_cell(&row.category.primary),
                csv_text_cell(&row.notes),
            ]));
            out.push('\n');
        }
    }
    Ok(out)
}

pub(crate) fn render_actual_budget_csv(
    ledgers: &[StatementLedger],
    warning_header: Option<&str>,
) -> Result<String, ExportError> {
    let mut out = String::new();
    write_warning_lines(&mut out, warning_header, '#');
    out.push_str(&csv_row(&[
        csv_raw_cell("Date"),
        csv_raw_cell("Payee"),
        csv_raw_cell("Notes"),
        csv_raw_cell("Category"),
        csv_raw_cell("Amount"),
    ]));
    out.push('\n');
    for ledger in ledgers {
        for row in ledger.rows.iter().filter(|row| row.is_active()) {
            out.push_str(&csv_row(&[
                csv_raw_cell(row.booking_date.as_str()),
                csv_text_cell(&row.counterparty),
                csv_text_cell(&row.description),
                csv_text_cell(&row.category.primary),
                csv_raw_cell(&format_money_minor_signed(row.amount, row.signed_delta())),
            ]));
            out.push('\n');
        }
    }
    Ok(out)
}

pub(crate) fn render_firefly_csv(
    ledgers: &[StatementLedger],
    warning_header: Option<&str>,
) -> Result<String, ExportError> {
    let mut out = String::new();
    write_warning_lines(&mut out, warning_header, '#');
    out.push_str(&csv_row(&[
        csv_raw_cell("date"),
        csv_raw_cell("description"),
        csv_raw_cell("amount"),
        csv_raw_cell("currency_code"),
        csv_raw_cell("source_name"),
        csv_raw_cell("destination_name"),
        csv_raw_cell("category"),
        csv_raw_cell("notes"),
    ]));
    out.push('\n');
    for ledger in ledgers {
        let account = ledger.metadata.account_label.as_str();
        for row in ledger.rows.iter().filter(|row| row.is_active()) {
            let (source, dest) = match row.direction {
                CashflowDirection::Outflow => (account, row.counterparty.as_str()),
                CashflowDirection::Inflow => (row.counterparty.as_str(), account),
            };
            out.push_str(&csv_row(&[
                csv_raw_cell(row.booking_date.as_str()),
                csv_text_cell(&row.description),
                csv_raw_cell(&format_money_minor_signed(row.amount, row.signed_delta())),
                csv_raw_cell(row.amount.currency.as_str()),
                csv_text_cell(source),
                csv_text_cell(dest),
                csv_text_cell(&row.category.primary),
                csv_text_cell(&row.notes),
            ]));
            out.push('\n');
        }
    }
    Ok(out)
}

fn write_warning_lines(out: &mut String, warning_header: Option<&str>, marker: char) {
    if let Some(header) = warning_header {
        for line in header.lines() {
            out.push(marker);
            out.push(' ');
            out.push_str(line);
            out.push('\n');
        }
    }
}

fn direction_label(direction: CashflowDirection) -> &'static str {
    match direction {
        CashflowDirection::Inflow => "inflow",
        CashflowDirection::Outflow => "outflow",
    }
}
