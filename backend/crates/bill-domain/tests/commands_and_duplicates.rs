mod common;

use bill_domain::{
    detect_duplicates, CashflowDirection, DomainError, DuplicateFlag, DuplicateResolution,
    LedgerCommand, LedgerSession, LocalDate, MoneyTotal, RowAuditStatus, VerificationStatus,
};
use common::{balanced_chain, ledger_with, money, row, total};

#[test]
fn unverifiable_stays_unverifiable_across_edits() {
    let ledger = ledger_with(
        vec![row(0, 250, CashflowDirection::Outflow, None, "cafe")],
        None,
        None,
        false,
    );
    let mut session = LedgerSession::new(ledger).unwrap();
    let row_id = session.ledger.rows[0].id;
    session
        .apply(
            0,
            LedgerCommand::UpdateAmount {
                row_id,
                new_amount: money(300),
            },
        )
        .unwrap();
    assert_eq!(
        session.ledger.report.status,
        VerificationStatus::Unverifiable
    );
    session.undo(1).unwrap();
    assert_eq!(
        session.ledger.report.status,
        VerificationStatus::Unverifiable
    );
}

#[test]
fn update_printed_balance_round_trips() {
    let ledger = balanced_chain(3);
    let original_printed = ledger.rows[1].printed_balance;
    let mut session = LedgerSession::new(ledger).unwrap();
    let row_id = session.ledger.rows[1].id;
    session
        .apply(
            session.ledger.revision,
            LedgerCommand::UpdatePrintedBalance {
                row_id,
                new_printed_balance: Some(total(1)),
            },
        )
        .unwrap();
    assert_eq!(session.ledger.report.status, VerificationStatus::Mismatch);
    session.undo(session.ledger.revision).unwrap();
    assert_eq!(session.ledger.rows[1].printed_balance, original_printed);
    assert_eq!(session.ledger.report.status, VerificationStatus::Verified);
}

#[test]
fn revision_conflict_does_not_mutate() {
    let mut session = LedgerSession::new(balanced_chain(2)).unwrap();
    let row_id = session.ledger.rows[0].id;
    let err = session
        .apply(99, LedgerCommand::FlipDirection { row_id })
        .unwrap_err();
    assert!(matches!(err, DomainError::RevisionConflict { .. }));
    assert_eq!(session.ledger.revision, 0);
}

#[test]
fn suspected_duplicates_never_delete_or_auto_exclude() {
    let mut rows = vec![
        row(
            0,
            1800,
            CashflowDirection::Outflow,
            None,
            "Starbucks Coffee",
        ),
        row(
            1,
            1800,
            CashflowDirection::Outflow,
            None,
            "Starbucks Coffee",
        ),
    ];
    let before_len = rows.len();
    let clusters = detect_duplicates(&mut rows);
    assert_eq!(rows.len(), before_len);
    assert!(rows
        .iter()
        .all(|r| r.audit_status == RowAuditStatus::Active));
    assert!(!clusters.is_empty());
    assert!(rows.iter().all(|r| matches!(
        r.duplicate_flag,
        DuplicateFlag::SuspectedDuplicate {
            resolution: DuplicateResolution::Pending,
            ..
        }
    )));
}

#[test]
fn user_resolution_is_preserved_on_redetect_and_undo_restores_pending() {
    let ledger = ledger_with(
        vec![
            row(0, 1800, CashflowDirection::Outflow, None, "Cafe"),
            row(1, 1800, CashflowDirection::Outflow, None, "Cafe"),
        ],
        None,
        None,
        false,
    );
    let mut session = LedgerSession::new(ledger).unwrap();
    let cluster_id = session.ledger.rows[0]
        .duplicate_flag
        .cluster_id()
        .expect("cluster");
    let target = session.ledger.rows[1].id;
    session
        .apply(
            session.ledger.revision,
            LedgerCommand::ResolveDuplicate {
                cluster_id,
                target_row_id: target,
                resolution: DuplicateResolution::ConfirmedDuplicate,
            },
        )
        .unwrap();
    assert_eq!(
        session.ledger.rows[1].audit_status,
        RowAuditStatus::Excluded
    );
    session.undo(session.ledger.revision).unwrap();
    assert_eq!(session.ledger.rows[1].audit_status, RowAuditStatus::Active);
    assert_eq!(
        session.ledger.rows[1].duplicate_flag.resolution(),
        Some(DuplicateResolution::Pending)
    );
}

#[test]
fn undo_redo_restores_rows_and_increments_revision() {
    let initial = balanced_chain(4);
    let initial_rows = initial.rows.clone();
    let mut session = LedgerSession::new(initial).unwrap();
    let row_id = session.ledger.rows[0].id;
    session
        .apply(0, LedgerCommand::FlipDirection { row_id })
        .unwrap();
    assert_eq!(session.ledger.revision, 1);
    session
        .apply(
            1,
            LedgerCommand::EditTextFields {
                row_id,
                booking_date: LocalDate::parse("2026-01-16").unwrap(),
                counterparty: "edited".into(),
                description: "edited".into(),
                notes: "n".into(),
            },
        )
        .unwrap();
    assert_eq!(session.ledger.revision, 2);
    session.undo(2).unwrap();
    session.undo(3).unwrap();
    assert_eq!(session.ledger.revision, 4);
    assert_eq!(session.ledger.rows, initial_rows);
    session.redo(4).unwrap();
    session.redo(5).unwrap();
    assert_eq!(session.ledger.revision, 6);
    assert_eq!(session.ledger.rows[0].counterparty, "edited");
}

#[test]
fn invalid_date_is_rejected() {
    assert!(LocalDate::parse("2026-02-29").is_err());
    assert!(LocalDate::parse("2026-13-45").is_err());
    let err = serde_json::from_str::<LocalDate>("\"2026-02-29\"").unwrap_err();
    assert!(!err.to_string().is_empty());
}

#[test]
fn currency_mismatch_rolls_back() {
    let mut session = LedgerSession::new(balanced_chain(2)).unwrap();
    let row_id = session.ledger.rows[0].id;
    let err = session
        .apply(
            0,
            LedgerCommand::UpdatePrintedBalance {
                row_id,
                new_printed_balance: Some(MoneyTotal::new(10, bill_domain::CurrencyCode::USD)),
            },
        )
        .unwrap_err();
    assert_eq!(err, DomainError::CurrencyMismatch);
    assert_eq!(session.ledger.revision, 0);
}
