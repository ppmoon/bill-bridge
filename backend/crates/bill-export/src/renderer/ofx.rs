use std::collections::BTreeMap;

use bill_domain::{CashflowDirection, StatementLedger, TransactionRow};

use crate::error::ExportError;
use crate::hash::{normalize_counterparty, sha256_fitid};
use crate::money_fmt::format_money_minor_signed;

pub(crate) fn render_ofx(
    ledgers: &[StatementLedger],
    warning_header: Option<&str>,
) -> Result<String, ExportError> {
    let mut out = String::new();
    if let Some(header) = warning_header {
        for line in header.lines() {
            out.push_str("<!-- ");
            out.push_str(line);
            out.push_str(" -->\n");
        }
    }
    out.push_str("OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\nSECURITY:NONE\nENCODING:UTF-8\nCHARSET:NONE\nCOMPRESSION:NONE\nOLDFILEUID:NONE\nNEWFILEUID:NONE\n\n");
    out.push_str("<OFX>\n<BANKMSGSRSV1>\n<STMTTRNRS>\n<STMTRS>\n");
    for ledger in ledgers {
        out.push_str("<CURDEF>");
        out.push_str(ledger.metadata.currency.as_str());
        out.push_str("</CURDEF>\n<BANKACCTFROM>\n<ACCTID>");
        out.push_str(&xml_escape(&ledger.metadata.account_label));
        out.push_str("</ACCTID>\n</BANKACCTFROM>\n<BANKTRANLIST>\n");
        let fitids = fitids_for_ledger(ledger);
        for row in ledger.rows.iter().filter(|row| row.is_active()) {
            let fitid = fitids.get(&row.id).cloned().unwrap_or_default();
            let trntype = match row.direction {
                CashflowDirection::Inflow => "CREDIT",
                CashflowDirection::Outflow => "DEBIT",
            };
            out.push_str("<STMTTRN>\n<TRNTYPE>");
            out.push_str(trntype);
            out.push_str("</TRNTYPE>\n<DTPOSTED>");
            out.push_str(&row.booking_date.as_str().replace('-', ""));
            out.push_str("</DTPOSTED>\n<TRNAMT>");
            out.push_str(&format_money_minor_signed(row.amount, row.signed_delta()));
            out.push_str("</TRNAMT>\n<FITID>");
            out.push_str(&fitid);
            out.push_str("</FITID>\n<NAME>");
            out.push_str(&xml_escape(&row.counterparty));
            out.push_str("</NAME>\n<MEMO>");
            out.push_str(&xml_escape(&row.description));
            out.push_str("</MEMO>\n</STMTTRN>\n");
        }
        out.push_str("</BANKTRANLIST>\n");
    }
    out.push_str("</STMTRS>\n</STMTTRNRS>\n</BANKMSGSRSV1>\n</OFX>\n");
    Ok(out)
}

fn fitids_for_ledger(ledger: &StatementLedger) -> BTreeMap<bill_domain::TransactionId, String> {
    let mut ordinals: BTreeMap<String, u32> = BTreeMap::new();
    let mut out = BTreeMap::new();
    let mut rows: Vec<&TransactionRow> = ledger.rows.iter().filter(|row| row.is_active()).collect();
    rows.sort_by(|left, right| {
        left.sequence_no
            .cmp(&right.sequence_no)
            .then(left.id.cmp(&right.id))
    });
    for row in rows {
        let fitid = if let Some(ref_id) = row.external_ref_id.as_ref() {
            sha256_fitid(&format!("ref|{}|{}", ledger.metadata.account_label, ref_id))
        } else {
            let key = format!(
                "{}|{}|{}|{}|{}",
                ledger.metadata.account_label,
                row.booking_date.as_str(),
                direction_token(row.direction),
                row.amount.amount_minor,
                normalize_counterparty(&row.counterparty)
            );
            let ordinal = ordinals.entry(key.clone()).or_insert(0);
            let current = *ordinal;
            *ordinal = ordinal.saturating_add(1);
            sha256_fitid(&format!("ord|{key}|{current}"))
        };
        out.insert(row.id, fitid);
    }
    out
}

fn direction_token(direction: CashflowDirection) -> &'static str {
    match direction {
        CashflowDirection::Inflow => "inflow",
        CashflowDirection::Outflow => "outflow",
    }
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
