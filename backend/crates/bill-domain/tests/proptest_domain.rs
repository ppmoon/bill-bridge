mod common;

use bill_domain::{
    detect_duplicates, evaluate_reconciliation, CashflowDirection, DuplicateResolution,
    LedgerCommand, LedgerSession, LocalDate, LocalDateError, RowAuditStatus, VerificationStatus,
};
use common::{balanced_chain, date, ledger_with, money, row};
use proptest::prelude::*;

fn arb_date() -> impl Strategy<Value = LocalDate> {
    (1i32..=9999, 1u8..=12, 1u8..=28).prop_map(|(y, m, d)| {
        LocalDate::parse(&format!("{y:04}-{m:02}-{d:02}")).expect("generated date")
    })
}

proptest! {
    #[test]
    fn invalid_calendar_dates_are_rejected(month in 13u8..=99, day in 1u8..=99) {
        let raw = format!("2026-{month:02}-{day:02}");
        prop_assert_eq!(LocalDate::parse(&raw), Err(LocalDateError::InvalidCalendarDate));
    }

    #[test]
    fn non_leap_feb_29_is_rejected(year in 2025i32..=2027) {
        prop_assume!(year % 4 != 0);
        let raw = format!("{year:04}-02-29");
        prop_assert_eq!(LocalDate::parse(&raw), Err(LocalDateError::InvalidCalendarDate));
    }

    #[test]
    fn valid_generated_dates_round_trip(d in arb_date()) {
        let parsed = LocalDate::parse(d.as_str()).unwrap();
        prop_assert_eq!(parsed.as_str(), d.as_str());
    }

    #[test]
    fn balanced_random_chain_is_verified(
        amounts in prop::collection::vec(1i64..5_000, 1..40),
        inflow_flags in prop::collection::vec(any::<bool>(), 1..40),
    ) {
        let n = amounts.len().min(inflow_flags.len());
        let mut rows = Vec::new();
        let mut balance: i128 = 50_000;
        for i in 0..n {
            let direction = if inflow_flags[i] {
                CashflowDirection::Inflow
            } else {
                CashflowDirection::Outflow
            };
            balance += money(amounts[i]).signed_delta(direction);
            rows.push(row(
                u32::try_from(i).unwrap(),
                amounts[i],
                direction,
                Some(balance),
                "m",
            ));
        }
        let ledger = ledger_with(rows, Some(50_000), Some(balance), true);
        let report = evaluate_reconciliation(&ledger).unwrap();
        prop_assert_eq!(report.status, VerificationStatus::Verified);
        prop_assert_eq!(report.summary_discrepancy.map(|d| d.amount_minor), Some(0));
        prop_assert!(report.first_divergence.is_none());
    }

    #[test]
    fn single_sign_flip_hits_candidate_and_not_downstream(
        flip_at in 1usize..6,
    ) {
        let mut ledger = balanced_chain(8);
        ledger.rows[flip_at].direction = match ledger.rows[flip_at].direction {
            CashflowDirection::Inflow => CashflowDirection::Outflow,
            CashflowDirection::Outflow => CashflowDirection::Inflow,
        };
        let report = evaluate_reconciliation(&ledger).unwrap();
        prop_assert_eq!(report.status, VerificationStatus::Mismatch);
        let divergence = report.first_divergence.expect("divergence");
        prop_assert_eq!(divergence.row_id, ledger.rows[flip_at].id);
        prop_assert!(report
            .sign_flip_candidates
            .iter()
            .any(|c| c.row_id == ledger.rows[flip_at].id));
        if flip_at + 1 < ledger.rows.len() {
            prop_assert_ne!(divergence.row_id, ledger.rows[flip_at + 1].id);
        }
    }

    #[test]
    fn unverifiable_never_becomes_verified_on_row_edit(amount in 1i64..10_000) {
        let ledger = ledger_with(
            vec![row(0, 100, CashflowDirection::Outflow, None, "wx")],
            None,
            None,
            false,
        );
        let mut session = LedgerSession::new(ledger).unwrap();
        let row_id = session.ledger.rows[0].id;
        session
            .apply(
                session.ledger.revision,
                LedgerCommand::UpdateAmount {
                    row_id,
                    new_amount: money(amount),
                },
            )
            .unwrap();
        prop_assert_eq!(session.ledger.report.status, VerificationStatus::Unverifiable);
    }

    #[test]
    fn detect_duplicates_never_changes_row_count_or_audit(
        extra in 1usize..4,
    ) {
        let mut rows = vec![row(0, 500, CashflowDirection::Outflow, None, "Tea Shop")];
        for i in 0..extra {
            rows.push(row(
                u32::try_from(i + 1).unwrap(),
                500,
                CashflowDirection::Outflow,
                None,
                "Tea Shop",
            ));
        }
        let before: Vec<_> = rows.iter().map(|r| (r.id, r.audit_status)).collect();
        detect_duplicates(&mut rows);
        prop_assert_eq!(rows.len(), before.len());
        for (id, audit) in before {
            let row = rows.iter().find(|r| r.id == id).unwrap();
            prop_assert_eq!(row.audit_status, audit);
            prop_assert_eq!(row.audit_status, RowAuditStatus::Active);
            if extra >= 1 {
                prop_assert_eq!(
                    row.duplicate_flag.resolution(),
                    Some(DuplicateResolution::Pending)
                );
            }
        }
    }

    #[test]
    fn undo_redo_round_trip_identity(flips in 1usize..8) {
        let initial = balanced_chain(6);
        let initial_rows = initial.rows.clone();
        let mut session = LedgerSession::new(initial).unwrap();
        let mut revision = session.ledger.revision;
        for i in 0..flips {
            let row_id = session.ledger.rows[i % session.ledger.rows.len()].id;
            session
                .apply(revision, LedgerCommand::FlipDirection { row_id })
                .unwrap();
            revision += 1;
            prop_assert_eq!(session.ledger.revision, revision);
        }
        let after_forward = session.ledger.rows.clone();
        for _ in 0..flips {
            session.undo(revision).unwrap();
            revision += 1;
            prop_assert_eq!(session.ledger.revision, revision);
        }
        prop_assert_eq!(&session.ledger.rows, &initial_rows);
        for _ in 0..flips {
            session.redo(revision).unwrap();
            revision += 1;
        }
        prop_assert_eq!(session.ledger.rows, after_forward);
    }
}

#[test]
fn parse_rejects_malformed_and_accepts_leap_day() {
    assert_eq!(
        LocalDate::parse("2026-2-09"),
        Err(LocalDateError::InvalidFormat)
    );
    assert_eq!(date("2024-02-29").as_str(), "2024-02-29");
}
