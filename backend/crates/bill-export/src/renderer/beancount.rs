use bill_domain::{CashflowDirection, StatementLedger, TransactionRow, VerificationStatus};

use crate::date_util::next_civil_date;
use crate::error::ExportError;
use crate::money_fmt::{format_money_total, format_signed_minor};
use crate::types::BeancountAccountMapping;

pub(crate) fn render_beancount(
    ledgers: &[StatementLedger],
    warning_header: Option<&str>,
    mapping: Option<&BeancountAccountMapping>,
    verified_balance_assertions: bool,
) -> Result<String, ExportError> {
    let mapping = mapping.cloned().unwrap_or_default();
    let mut out = String::new();
    if let Some(header) = warning_header {
        for line in header.lines() {
            out.push_str("; ");
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
    }

    for ledger in ledgers {
        let asset = asset_account(ledger, &mapping);
        for row in ledger.rows.iter().filter(|row| row.is_active()) {
            write_transaction(&mut out, ledger, row, &asset, &mapping)?;
        }

        let allow_assertion = verified_balance_assertions
            && ledger.report.status == VerificationStatus::Verified
            && ledger.balance_anchors.closing_balance.is_some();
        if allow_assertion {
            if let Some(closing) = ledger.balance_anchors.closing_balance {
                let assertion_date = assertion_date(ledger)?;
                out.push_str(&assertion_date);
                out.push_str(" balance ");
                out.push_str(&asset);
                out.push(' ');
                out.push_str(&format_money_total(closing));
                out.push(' ');
                out.push_str(closing.currency.as_str());
                out.push('\n');
            }
        }
        out.push('\n');
    }
    Ok(out)
}

fn write_transaction(
    out: &mut String,
    ledger: &StatementLedger,
    row: &TransactionRow,
    asset: &str,
    mapping: &BeancountAccountMapping,
) -> Result<(), ExportError> {
    let signed = row.signed_delta();
    let contra = contra_account(row, mapping);
    let currency = row.amount.currency;
    if currency != ledger.metadata.currency {
        return Err(ExportError::CurrencyMismatch);
    }
    let leg_asset = signed;
    let leg_contra = signed.checked_neg().ok_or(ExportError::IntegerOverflow)?;
    if leg_asset.checked_add(leg_contra) != Some(0) {
        return Err(ExportError::IntegerOverflow);
    }

    out.push_str(row.booking_date.as_str());
    out.push_str(" * \"");
    out.push_str(&escape_beancount(&row.counterparty));
    out.push_str("\" \"");
    out.push_str(&escape_beancount(&row.description));
    out.push_str("\"\n  ");
    out.push_str(asset);
    out.push_str("  ");
    out.push_str(&format_signed_minor(leg_asset, currency));
    out.push(' ');
    out.push_str(currency.as_str());
    out.push_str("\n  ");
    out.push_str(&contra);
    out.push_str("  ");
    out.push_str(&format_signed_minor(leg_contra, currency));
    out.push(' ');
    out.push_str(currency.as_str());
    out.push('\n');
    Ok(())
}

fn asset_account(ledger: &StatementLedger, mapping: &BeancountAccountMapping) -> String {
    mapping
        .asset_accounts
        .get(&ledger.id.to_string())
        .cloned()
        .unwrap_or_else(|| {
            format!(
                "Assets:{}",
                sanitize_account(&ledger.metadata.account_label)
            )
        })
}

fn contra_account(row: &TransactionRow, mapping: &BeancountAccountMapping) -> String {
    let category = row.category.primary.as_str();
    match row.direction {
        CashflowDirection::Outflow => mapping
            .expense_accounts
            .get(category)
            .cloned()
            .unwrap_or_else(|| {
                if mapping.default_expense_account.is_empty() {
                    format!("Expenses:{}", sanitize_account(category))
                } else if category == "uncategorized" {
                    mapping.default_expense_account.clone()
                } else {
                    format!("Expenses:{}", sanitize_account(category))
                }
            }),
        CashflowDirection::Inflow => mapping
            .income_accounts
            .get(category)
            .cloned()
            .unwrap_or_else(|| {
                if mapping.default_income_account.is_empty() {
                    format!("Income:{}", sanitize_account(category))
                } else if category == "uncategorized" {
                    mapping.default_income_account.clone()
                } else {
                    format!("Income:{}", sanitize_account(category))
                }
            }),
    }
}

fn assertion_date(ledger: &StatementLedger) -> Result<String, ExportError> {
    if let Some(period) = ledger.metadata.period.as_ref() {
        return Ok(next_civil_date(&period.end)?.as_str().to_string());
    }
    if let Some(last) = ledger
        .rows
        .iter()
        .filter(|row| row.is_active())
        .map(|row| &row.booking_date)
        .max()
    {
        return Ok(next_civil_date(last)?.as_str().to_string());
    }
    Err(ExportError::InvalidDate)
}

fn sanitize_account(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "Account".into()
    } else {
        trimmed.to_string()
    }
}

fn escape_beancount(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}
