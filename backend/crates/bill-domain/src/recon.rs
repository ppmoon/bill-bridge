use crate::error::DomainError;
use crate::ledger::{
    DiagnosisReport, DivergencePoint, ReconciliationReport, RootCauseHint, SignFlipDiagnosis,
    StatementLedger, TransactionRow,
};
use crate::money::{CashflowDirection, MoneyTotal};
use crate::state::{VerificationCapability, VerificationEvent, VerificationStatus};

/// Evaluate the deterministic reconciliation report for a ledger snapshot.
pub fn evaluate_reconciliation(
    ledger: &StatementLedger,
) -> Result<ReconciliationReport, DomainError> {
    let currency = ledger.metadata.currency;
    let mut inflow: i128 = 0;
    let mut outflow: i128 = 0;
    let mut active_row_count: u32 = 0;
    let mut excluded_row_count: u32 = 0;
    let mut pending_duplicate_count: u32 = 0;

    for row in &ledger.rows {
        if row.amount.currency != currency {
            return Err(DomainError::CurrencyMismatch);
        }
        if let Some(printed) = row.printed_balance {
            if printed.currency != currency {
                return Err(DomainError::CurrencyMismatch);
            }
        }
        match row.audit_status {
            crate::ledger::RowAuditStatus::Active => {
                active_row_count = active_row_count
                    .checked_add(1)
                    .ok_or(DomainError::IntegerOverflow)?;
                match row.direction {
                    CashflowDirection::Inflow => {
                        inflow = inflow
                            .checked_add(i128::from(row.amount.amount_minor))
                            .ok_or(DomainError::IntegerOverflow)?;
                    }
                    CashflowDirection::Outflow => {
                        outflow = outflow
                            .checked_add(i128::from(row.amount.amount_minor))
                            .ok_or(DomainError::IntegerOverflow)?;
                    }
                }
            }
            crate::ledger::RowAuditStatus::Excluded => {
                excluded_row_count = excluded_row_count
                    .checked_add(1)
                    .ok_or(DomainError::IntegerOverflow)?;
            }
        }
        if matches!(
            row.duplicate_flag.resolution(),
            Some(crate::state::DuplicateResolution::Pending)
        ) {
            pending_duplicate_count = pending_duplicate_count
                .checked_add(1)
                .ok_or(DomainError::IntegerOverflow)?;
        }
    }

    if let Some(opening) = ledger.balance_anchors.opening_balance {
        if opening.currency != currency {
            return Err(DomainError::CurrencyMismatch);
        }
    }
    if let Some(closing) = ledger.balance_anchors.closing_balance {
        if closing.currency != currency {
            return Err(DomainError::CurrencyMismatch);
        }
    }

    let capability = VerificationCapability {
        has_printed_balance_column: ledger.metadata.has_printed_balance_column,
        has_opening: ledger.balance_anchors.opening_balance.is_some(),
        has_closing: ledger.balance_anchors.closing_balance.is_some(),
    };

    let expected_closing = match ledger.balance_anchors.opening_balance {
        Some(opening) => Some(
            opening
                .amount_minor
                .checked_add(inflow)
                .and_then(|v| v.checked_sub(outflow))
                .ok_or(DomainError::IntegerOverflow)?,
        ),
        None => None,
    };
    let summary_discrepancy = match (expected_closing, ledger.balance_anchors.closing_balance) {
        (Some(expected), Some(closing)) => Some(
            expected
                .checked_sub(closing.amount_minor)
                .ok_or(DomainError::IntegerOverflow)?,
        ),
        _ => None,
    };

    let time_order = chronological_indices(ledger);
    let (first_divergence, chain_intact) =
        walk_balance_chain(ledger, &time_order, expected_closing)?;

    let discrepancy_zero = match summary_discrepancy {
        Some(0) => first_divergence.is_none() && chain_intact,
        Some(_) => false,
        None => chain_intact && (capability.has_printed_balance_column || capability.has_opening),
    };

    let status = if capability.unverifiable_isolated() {
        VerificationStatus::Unverifiable
    } else if !capability.has_printed_balance_column
        && summary_discrepancy.is_none()
        && !capability.has_opening
    {
        // Closing-only without a printed chain cannot be mathematically verified.
        VerificationStatus::Unverifiable
    } else {
        VerificationStatus::evaluate(
            capability,
            discrepancy_zero,
            chain_intact && first_divergence.is_none(),
            VerificationEvent::Materialize,
            None,
        )
    };

    let target_d = first_divergence
        .as_ref()
        .map(|d| d.step_discrepancy.amount_minor)
        .or(summary_discrepancy);

    let sign_flip_candidates = if status == VerificationStatus::Mismatch {
        diagnose_sign_flips(ledger, target_d.unwrap_or(0), currency)
    } else {
        Vec::new()
    };

    Ok(ReconciliationReport {
        statement_id: ledger.id,
        ledger_revision: ledger.revision,
        status,
        active_row_count,
        excluded_row_count,
        pending_duplicate_count,
        inflow_total: MoneyTotal::new(inflow, currency),
        outflow_total: MoneyTotal::new(outflow, currency),
        expected_closing_balance: expected_closing.map(|v| MoneyTotal::new(v, currency)),
        summary_discrepancy: if capability.unverifiable_isolated() {
            None
        } else {
            summary_discrepancy.map(|v| MoneyTotal::new(v, currency))
        },
        first_divergence: if capability.unverifiable_isolated() {
            None
        } else {
            first_divergence
        },
        sign_flip_candidates,
    })
}

/// Integer diagnosis for sign-flip, omission/extra, and digit transposition.
pub fn diagnose_root_causes(
    ledger: &StatementLedger,
    report: &ReconciliationReport,
) -> DiagnosisReport {
    if report.status != VerificationStatus::Mismatch {
        return DiagnosisReport {
            target_discrepancy: report.summary_discrepancy,
            hints: Vec::new(),
        };
    }
    let discrepancy = report
        .first_divergence
        .as_ref()
        .map(|d| d.step_discrepancy.amount_minor)
        .or(report.summary_discrepancy.map(|d| d.amount_minor));
    let Some(d) = discrepancy else {
        return DiagnosisReport {
            target_discrepancy: None,
            hints: Vec::new(),
        };
    };

    let mut hints = Vec::new();
    let mut matched_amount = false;
    for row in ledger.rows.iter().filter(|r| r.is_active()) {
        let delta = row.signed_delta();
        if delta.checked_mul(2) == Some(d) {
            hints.push(RootCauseHint::SignFlip { row_id: row.id });
        }
        if delta == d {
            hints.push(RootCauseHint::ExtraOrDuplicateRow { row_id: row.id });
            matched_amount = true;
        }
        if d.unsigned_abs() == u128::from(row.amount.amount_minor.unsigned_abs()) {
            matched_amount = true;
        }
    }
    if !matched_amount && d != 0 {
        hints.push(RootCauseHint::MissingAmount {
            amount_minor: d.unsigned_abs().to_string(),
            direction_missing_inflow: d < 0,
        });
    }
    if d != 0 && d % 9 == 0 {
        hints.push(RootCauseHint::DigitTransposition);
    }
    DiagnosisReport {
        target_discrepancy: Some(MoneyTotal::new(d, ledger.metadata.currency)),
        hints,
    }
}

fn diagnose_sign_flips(
    ledger: &StatementLedger,
    discrepancy: i128,
    currency: crate::currency::CurrencyCode,
) -> Vec<SignFlipDiagnosis> {
    if discrepancy == 0 {
        return Vec::new();
    }
    ledger
        .rows
        .iter()
        .filter(|row| row.is_active())
        .filter(|row| row.signed_delta().checked_mul(2) == Some(discrepancy))
        .map(|row| SignFlipDiagnosis {
            row_id: row.id,
            sequence_no: row.sequence_no,
            current_direction: row.direction,
            amount: row.amount,
            flip_effect: MoneyTotal::new(
                row.signed_delta().saturating_mul(2).saturating_neg(),
                currency,
            ),
        })
        .collect()
}

fn chronological_indices(ledger: &StatementLedger) -> Vec<usize> {
    let mut indexed: Vec<usize> = (0..ledger.rows.len()).collect();
    indexed.sort_by_key(|idx| ledger.rows[*idx].sequence_no);

    let printed_count = indexed
        .iter()
        .filter(|idx| {
            ledger.rows[**idx].is_active() && ledger.rows[**idx].printed_balance.is_some()
        })
        .count();
    if printed_count < 2 {
        return indexed;
    }

    let hit_asc = chain_hits(ledger, &indexed);
    let mut desc = indexed.clone();
    desc.reverse();
    let hit_desc = chain_hits(ledger, &desc);
    if hit_desc > hit_asc {
        desc
    } else {
        indexed
    }
}

fn chain_hits(ledger: &StatementLedger, order: &[usize]) -> u32 {
    let mut prev_printed: Option<i128> = None;
    let mut accum: i128 = 0;
    let mut hits: u32 = 0;
    for idx in order {
        let row = &ledger.rows[*idx];
        if !row.is_active() {
            continue;
        }
        accum = accum.saturating_add(row.signed_delta());
        if let Some(printed) = row.printed_balance {
            if let Some(prev) = prev_printed {
                if prev.saturating_add(accum) == printed.amount_minor {
                    hits = hits.saturating_add(1);
                }
            }
            prev_printed = Some(printed.amount_minor);
            accum = 0;
        }
    }
    hits
}

fn walk_balance_chain(
    ledger: &StatementLedger,
    order: &[usize],
    _expected_closing: Option<i128>,
) -> Result<(Option<DivergencePoint>, bool), DomainError> {
    let currency = ledger.metadata.currency;
    let mut running = ledger
        .balance_anchors
        .opening_balance
        .map(|b| b.amount_minor);
    let mut prev_printed: Option<i128> = None;
    let mut accum_delta: i128 = 0;
    let mut first_divergence = None;
    let mut chain_intact = true;
    let mut saw_printed = false;

    for idx in order {
        let row = &ledger.rows[*idx];
        if !row.is_active() {
            continue;
        }
        let delta = row.signed_delta();
        accum_delta = accum_delta
            .checked_add(delta)
            .ok_or(DomainError::IntegerOverflow)?;
        if let Some(current) = running.as_mut() {
            *current = current
                .checked_add(delta)
                .ok_or(DomainError::IntegerOverflow)?;
        }
        let Some(printed) = row.printed_balance else {
            continue;
        };
        saw_printed = true;
        let local_err = match prev_printed {
            Some(prev) => prev
                .checked_add(accum_delta)
                .and_then(|v| v.checked_sub(printed.amount_minor))
                .ok_or(DomainError::IntegerOverflow)?,
            None => match running {
                Some(expected) => expected
                    .checked_sub(printed.amount_minor)
                    .ok_or(DomainError::IntegerOverflow)?,
                None => 0,
            },
        };
        if local_err != 0 {
            chain_intact = false;
            if first_divergence.is_none() {
                let expected_running = running.unwrap_or_else(|| {
                    prev_printed
                        .and_then(|p| p.checked_add(accum_delta))
                        .unwrap_or(printed.amount_minor)
                });
                first_divergence = Some(DivergencePoint {
                    row_id: row.id,
                    sequence_no: row.sequence_no,
                    expected_running_balance: MoneyTotal::new(expected_running, currency),
                    printed_balance: printed,
                    step_discrepancy: MoneyTotal::new(local_err, currency),
                });
            }
        }
        // local_err == 0 with running != printed is an inherited upstream delta, not a new break.
        prev_printed = Some(printed.amount_minor);
        accum_delta = 0;
        if running.is_none() {
            running = Some(printed.amount_minor);
        }
    }

    if !saw_printed {
        chain_intact = true;
    }
    Ok((first_divergence, chain_intact))
}

/// Active rows in detected chronological order. Display `sequence_no` is unchanged.
pub fn active_rows_in_time_order(ledger: &StatementLedger) -> Vec<&TransactionRow> {
    chronological_indices(ledger)
        .into_iter()
        .map(|idx| &ledger.rows[idx])
        .filter(|row| row.is_active())
        .collect()
}
