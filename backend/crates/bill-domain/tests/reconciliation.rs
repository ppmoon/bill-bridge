mod common;

use bill_domain::{
    diagnose_root_causes, evaluate_reconciliation, CashflowDirection, RootCauseHint,
    VerificationStatus,
};
use common::{balanced_chain, ledger_with, row};

#[test]
fn balanced_printed_chain_is_verified() {
    let ledger = balanced_chain(8);
    let report = evaluate_reconciliation(&ledger).expect("recon");
    assert_eq!(report.status, VerificationStatus::Verified);
    assert_eq!(report.summary_discrepancy.map(|d| d.amount_minor), Some(0));
    assert!(report.first_divergence.is_none());
}

#[test]
fn unverifiable_when_no_printed_column_and_no_anchors() {
    let rows = vec![row(0, 100, CashflowDirection::Outflow, None, "wechat")];
    let ledger = ledger_with(rows, None, None, false);
    let report = evaluate_reconciliation(&ledger).expect("recon");
    assert_eq!(report.status, VerificationStatus::Unverifiable);
    assert!(report.summary_discrepancy.is_none());
    assert!(report.first_divergence.is_none());
    assert_eq!(report.outflow_total.amount_minor, 100);
}

#[test]
fn sign_flip_is_diagnosed_and_inherited_delta_is_not_first_divergence() {
    let mut ledger = balanced_chain(6);
    // Flip the second active row; later printed balances inherit the offset.
    ledger.rows[1].direction = match ledger.rows[1].direction {
        CashflowDirection::Inflow => CashflowDirection::Outflow,
        CashflowDirection::Outflow => CashflowDirection::Inflow,
    };
    let report = evaluate_reconciliation(&ledger).expect("recon");
    assert_eq!(report.status, VerificationStatus::Mismatch);
    let divergence = report.first_divergence.as_ref().expect("first break");
    assert_eq!(divergence.row_id, ledger.rows[1].id);
    assert_eq!(report.sign_flip_candidates.len(), 1);
    assert_eq!(report.sign_flip_candidates[0].row_id, ledger.rows[1].id);

    let diagnosis = diagnose_root_causes(&ledger, &report);
    assert!(diagnosis.hints.iter().any(
        |hint| matches!(hint, RootCauseHint::SignFlip { row_id } if *row_id == ledger.rows[1].id)
    ));
}

#[test]
fn reverse_chronological_chain_is_detected() {
    let mut ledger = balanced_chain(5);
    ledger.rows.reverse();
    for (idx, row) in ledger.rows.iter_mut().enumerate() {
        row.sequence_no = u32::try_from(idx).unwrap();
    }
    let report = evaluate_reconciliation(&ledger).expect("recon");
    assert_eq!(report.status, VerificationStatus::Verified);
    assert!(report.first_divergence.is_none());
}

#[test]
fn omission_and_transposition_hints_use_integer_rules() {
    let mut ledger = balanced_chain(4);
    ledger.rows[2].amount = common::money(ledger.rows[2].amount.amount_minor + 9);
    let report = evaluate_reconciliation(&ledger).expect("recon");
    assert_eq!(report.status, VerificationStatus::Mismatch);
    let diagnosis = diagnose_root_causes(&ledger, &report);
    let d = diagnosis
        .target_discrepancy
        .expect("discrepancy")
        .amount_minor;
    assert_ne!(d, 0);
    if d % 9 == 0 {
        assert!(diagnosis
            .hints
            .iter()
            .any(|hint| matches!(hint, RootCauseHint::DigitTransposition)));
    }
}

#[test]
fn five_thousand_row_reconciliation_is_correct_and_fast_in_release() {
    let ledger = balanced_chain(5_000);
    let start = std::time::Instant::now();
    let report = evaluate_reconciliation(&ledger).expect("recon");
    let elapsed = start.elapsed();
    assert_eq!(report.status, VerificationStatus::Verified);
    assert_eq!(report.active_row_count, 5_000);
    eprintln!("5,000-row evaluate_reconciliation elapsed: {elapsed:?}");
    if !cfg!(debug_assertions) {
        assert!(
            elapsed.as_millis() <= 3,
            "5,000-row reconciliation took {elapsed:?}, expected <= 3ms in release"
        );
    }
}
