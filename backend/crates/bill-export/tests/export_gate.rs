mod common;

use bill_domain::{
    CashflowDirection, ForceExportAcknowledgment, MismatchedStatementSummary, VerificationStatus,
};
use bill_export::{export_with_gate, ExportError, ExportRequest, ExportTargetFormat, GateDecision};
use common::{mismatch_ledger, row, unverifiable_ledger, verified_ledger};
use uuid::Uuid;

fn request(
    ledger: bill_domain::StatementLedger,
    format: ExportTargetFormat,
    ack: Option<ForceExportAcknowledgment>,
) -> ExportRequest {
    ExportRequest {
        session_id: ledger.session_id,
        ledgers: vec![ledger],
        target_format: format,
        force_ack: ack,
        beancount_mapping: None,
        created_at_utc: "2026-12-29T00:00:00Z".into(),
    }
}

fn fresh_ack(ledger: &bill_domain::StatementLedger) -> ForceExportAcknowledgment {
    ForceExportAcknowledgment {
        acknowledged_mismatches: vec![MismatchedStatementSummary {
            statement_id: ledger.id,
            display_name: ledger.metadata.display_name.clone(),
            ledger_revision: ledger.revision,
            summary_discrepancy: ledger
                .report
                .summary_discrepancy
                .expect("mismatch discrepancy"),
        }],
        user_note: Some("force".into()),
        acknowledged_at_utc: "2026-12-29T00:00:00Z".into(),
    }
}

#[test]
fn verified_export_is_allowed_without_warning() {
    let ledger = verified_ledger();
    assert_eq!(ledger.report.status, VerificationStatus::Verified);
    let artifact = export_with_gate(request(ledger, ExportTargetFormat::StandardCsv, None))
        .expect("verified export");
    assert_eq!(artifact.gate_decision, GateDecision::AllowedVerified);
    assert!(artifact.warning_header.is_none());
    assert!(!artifact
        .payload_text
        .to_lowercase()
        .contains("unverifiable"));
}

#[test]
fn mismatch_without_ack_is_blocked() {
    let ledger = mismatch_ledger();
    assert_eq!(ledger.report.status, VerificationStatus::Mismatch);
    let err = export_with_gate(request(ledger, ExportTargetFormat::StandardCsv, None))
        .expect_err("blocked");
    match err {
        ExportError::BlockedByMismatch { mismatched } => {
            assert_eq!(mismatched.len(), 1);
            assert_eq!(mismatched[0].ledger_revision, 3);
            assert_ne!(mismatched[0].summary_discrepancy.amount_minor, 0);
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn stale_force_ack_revision_is_rejected() {
    let ledger = mismatch_ledger();
    let mut ack = fresh_ack(&ledger);
    ack.acknowledged_mismatches[0].ledger_revision = ledger.revision - 1;
    let err = export_with_gate(request(ledger, ExportTargetFormat::Beancount, Some(ack)))
        .expect_err("stale ack");
    assert_eq!(err, ExportError::StaleForceExportAck);
}

#[test]
fn forced_mismatch_export_carries_exact_delta_warning() {
    let ledger = mismatch_ledger();
    let discrepancy = ledger.report.summary_discrepancy.expect("delta");
    let ack = fresh_ack(&ledger);
    let artifact = export_with_gate(request(ledger, ExportTargetFormat::Beancount, Some(ack)))
        .expect("forced export");
    assert!(matches!(
        artifact.gate_decision,
        GateDecision::ForceAllowedWithMismatchWarning { .. }
    ));
    let header = artifact.warning_header.expect("warning header");
    let expected_delta = if discrepancy.amount_minor < 0 {
        format!("-{}", discrepancy.amount_minor.unsigned_abs())
    } else {
        discrepancy.amount_minor.to_string()
    };
    // Integer minor units are formatted with currency scale, never floats.
    assert!(header.contains("WARNING: Statement mismatch-stmt has reconciliation discrepancy"));
    assert!(header.contains("CNY"));
    assert!(artifact
        .payload_text
        .contains("WARNING: Statement mismatch-stmt"));
    assert!(!artifact.payload_text.contains(" balance "));
    let formatted = {
        let scale = 2u32;
        let neg = discrepancy.amount_minor < 0;
        let abs = discrepancy.amount_minor.unsigned_abs();
        let factor = 10u128.pow(scale);
        let whole = abs / factor;
        let frac = abs % factor;
        let sign = if neg { "-" } else { "" };
        format!("{sign}{whole}.{frac:02}")
    };
    assert!(
        header.contains(&formatted),
        "header={header} expected {formatted}"
    );
    let _ = expected_delta;
}

#[test]
fn unverifiable_export_is_amber_and_never_labeled_verified() {
    let ledger = unverifiable_ledger();
    assert_eq!(ledger.report.status, VerificationStatus::Unverifiable);
    let artifact = export_with_gate(request(ledger, ExportTargetFormat::StandardCsv, None))
        .expect("unverifiable export");
    match artifact.gate_decision {
        GateDecision::AllowedUnverifiableWithNotice {
            unverifiable_statement_ids,
        } => assert_eq!(unverifiable_statement_ids, vec![Uuid::from_u128(100)]),
        other => panic!("unexpected decision: {other:?}"),
    }
    let header = artifact.warning_header.expect("amber header");
    assert!(header.contains("UNVERIFIABLE"));
    assert!(!header.to_lowercase().contains("verified"));
    assert!(artifact.payload_text.contains("UNVERIFIABLE"));
    assert!(!artifact.payload_text.to_lowercase().contains("verified"));
}

#[test]
fn csv_formula_injection_is_neutralized() {
    let mut ledger = verified_ledger();
    ledger.rows[0].counterparty = "=CMD()".into();
    ledger.rows[0].description = "+1+1".into();
    ledger.rows[0].notes = "@SUM".into();
    ledger.rows[0].category.primary = "-2+3".into();
    ledger.report = bill_domain::evaluate_reconciliation(&ledger).expect("recompute");
    ledger.report.status = VerificationStatus::Verified;

    for format in [
        ExportTargetFormat::StandardCsv,
        ExportTargetFormat::ActualBudgetCsv,
        ExportTargetFormat::FireflyIiiCsv,
    ] {
        let artifact = export_with_gate(request(ledger.clone(), format, None)).expect("csv");
        let payload = artifact.payload_text;
        assert!(payload.contains("\"'=CMD()\""), "{format:?}: {payload}");
        assert!(payload.contains("\"'+1+1\""), "{format:?}: {payload}");
        if format == ExportTargetFormat::StandardCsv {
            assert!(payload.contains("\"'@SUM\""), "{payload}");
            assert!(payload.contains("\"'-2+3\""), "{payload}");
        }
        if format != ExportTargetFormat::StandardCsv {
            assert!(
                payload.contains("\"'@SUM\"")
                    || payload.contains("\"'-2+3\"")
                    || payload.contains("\"'+1+1\""),
                "{payload}"
            );
        }
    }
}

#[test]
fn ofx_fitid_is_deterministic_and_unique_for_same_day_same_amount() {
    let mut ledger = verified_ledger();
    ledger.rows = vec![
        row(0, 1000, CashflowDirection::Outflow, Some(9000), "cafe"),
        row(1, 1000, CashflowDirection::Outflow, Some(8000), "cafe"),
    ];
    ledger.balance_anchors.closing_balance = Some(common::total(8000));
    ledger.report = bill_domain::evaluate_reconciliation(&ledger).expect("recompute");

    let first =
        export_with_gate(request(ledger.clone(), ExportTargetFormat::Ofx, None)).expect("ofx 1");
    let second = export_with_gate(request(ledger, ExportTargetFormat::Ofx, None)).expect("ofx 2");
    let fitids_a = extract_fitids(&first.payload_text);
    let fitids_b = extract_fitids(&second.payload_text);
    assert_eq!(fitids_a, fitids_b);
    assert_eq!(fitids_a.len(), 2);
    assert_ne!(fitids_a[0], fitids_a[1]);
    assert_eq!(fitids_a[0].len(), 32);
}

#[test]
fn beancount_postings_are_zero_sum_and_verified_emits_balance() {
    let ledger = verified_ledger();
    let artifact =
        export_with_gate(request(ledger, ExportTargetFormat::Beancount, None)).expect("beancount");
    assert!(artifact.payload_text.contains(" balance "));
    assert_eq!(sum_beancount_postings(&artifact.payload_text), 0);
}

fn extract_fitids(payload: &str) -> Vec<String> {
    payload
        .lines()
        .filter_map(|line| {
            line.strip_prefix("<FITID>")
                .and_then(|rest| rest.strip_suffix("</FITID>"))
                .map(ToOwned::to_owned)
        })
        .collect()
}

fn sum_beancount_postings(payload: &str) -> i128 {
    let mut sum = 0i128;
    for line in payload.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Assets:")
            || trimmed.starts_with("Expenses:")
            || trimmed.starts_with("Income:")
        {
            let amount = trimmed.split_whitespace().nth(1).expect("amount token");
            sum += parse_minor(amount);
        }
    }
    sum
}

fn parse_minor(amount: &str) -> i128 {
    let neg = amount.starts_with('-');
    let raw = amount.trim_start_matches('-');
    let minor = if let Some((whole, frac)) = raw.split_once('.') {
        let whole: i128 = whole.parse().expect("whole");
        let frac: i128 = frac.parse().expect("frac");
        whole * 100 + frac
    } else {
        raw.parse::<i128>().expect("int") * 100
    };
    if neg {
        -minor
    } else {
        minor
    }
}
