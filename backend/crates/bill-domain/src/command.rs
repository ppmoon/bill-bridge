use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::duplicates::detect_duplicates;
use crate::error::DomainError;
use crate::ids::TransactionId;
use crate::ledger::{
    BalanceAnchors, CategoryTag, DuplicateFlag, RowAuditStatus, StatementLedger, TransactionRow,
};
use crate::money::{CashflowDirection, MoneyMinor, MoneyTotal};
use crate::recon::evaluate_reconciliation;
use crate::source_anchor::SourceAnchor;
use crate::state::DuplicateResolution;

pub const UNDO_STACK_LIMIT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum LedgerCommand {
    UpdateAmount {
        #[ts(type = "string")]
        row_id: TransactionId,
        new_amount: MoneyMinor,
    },
    FlipDirection {
        #[ts(type = "string")]
        row_id: TransactionId,
    },
    UpdatePrintedBalance {
        #[ts(type = "string")]
        row_id: TransactionId,
        new_printed_balance: Option<MoneyTotal>,
    },
    EditTextFields {
        #[ts(type = "string")]
        row_id: TransactionId,
        booking_date: crate::date::LocalDate,
        counterparty: String,
        description: String,
        notes: String,
    },
    UpdateSourceAnchor {
        #[ts(type = "string")]
        row_id: TransactionId,
        source_anchor: SourceAnchor,
    },
    InsertRow {
        after_sequence_no: u32,
        row: Box<TransactionRow>,
    },
    DeleteRow {
        #[ts(type = "string")]
        row_id: TransactionId,
    },
    MergeWrappedRows {
        #[ts(type = "string")]
        primary_row_id: TransactionId,
        #[ts(type = "Array<string>")]
        absorbed_row_ids: Vec<TransactionId>,
    },
    BatchSetCategory {
        #[ts(type = "Array<string>")]
        row_ids: Vec<TransactionId>,
        category: CategoryTag,
    },
    SetBalanceAnchors {
        anchors: BalanceAnchors,
    },
    ResolveDuplicate {
        #[ts(type = "string")]
        cluster_id: Uuid,
        #[ts(type = "string")]
        target_row_id: TransactionId,
        resolution: DuplicateResolution,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum LedgerInversePatch {
    RestoreRow {
        index: usize,
        previous: Box<TransactionRow>,
    },
    RestorePrintedBalance {
        #[ts(type = "string")]
        row_id: TransactionId,
        previous: Option<MoneyTotal>,
    },
    RemoveInsertedRow {
        #[ts(type = "string")]
        row_id: TransactionId,
    },
    ReinsertDeletedRow {
        index: usize,
        previous: Box<TransactionRow>,
    },
    UnmergeRows {
        primary_previous: Box<TransactionRow>,
        absorbed_previous: Vec<(usize, TransactionRow)>,
    },
    RestoreCategories {
        previous: Vec<(TransactionId, CategoryTag)>,
    },
    RestoreBalanceAnchors {
        previous: BalanceAnchors,
    },
    RestoreDuplicateStates {
        previous: Vec<(TransactionId, DuplicateFlag, RowAuditStatus)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerMutationEntry {
    pub entry_seq: u64,
    pub before_revision: u64,
    pub after_revision: u64,
    pub forward: LedgerCommand,
    pub inverse: LedgerInversePatch,
}

/// In-memory ledger plus undo/redo stacks.
#[derive(Debug, Clone)]
pub struct LedgerSession {
    pub ledger: StatementLedger,
    undo_stack: Vec<LedgerMutationEntry>,
    redo_stack: Vec<LedgerMutationEntry>,
    next_seq: u64,
}

impl LedgerSession {
    pub fn new(mut ledger: StatementLedger) -> Result<Self, DomainError> {
        ledger.resequence();
        detect_duplicates(&mut ledger.rows);
        ledger.report = evaluate_reconciliation(&ledger)?;
        Ok(Self {
            ledger,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            next_seq: 1,
        })
    }

    pub fn apply(
        &mut self,
        expected_revision: u64,
        command: LedgerCommand,
    ) -> Result<(), DomainError> {
        self.check_revision(expected_revision)?;
        let before = self.ledger.revision;
        let inverse = apply_forward(&mut self.ledger, &command)?;
        self.recompute()?;
        self.ledger.revision = before.checked_add(1).ok_or(DomainError::IntegerOverflow)?;
        self.ledger.report.ledger_revision = self.ledger.revision;
        let after = self.ledger.revision;
        self.undo_stack.push(LedgerMutationEntry {
            entry_seq: self.next_seq,
            before_revision: before,
            after_revision: after,
            forward: command,
            inverse,
        });
        self.next_seq = self.next_seq.saturating_add(1);
        if self.undo_stack.len() > UNDO_STACK_LIMIT {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        Ok(())
    }

    pub fn undo(&mut self, expected_revision: u64) -> Result<(), DomainError> {
        self.check_revision(expected_revision)?;
        let entry = self
            .undo_stack
            .pop()
            .ok_or(DomainError::InvalidCommand("undo stack empty"))?;
        apply_inverse(&mut self.ledger, &entry.inverse)?;
        self.recompute()?;
        self.ledger.revision = self
            .ledger
            .revision
            .checked_add(1)
            .ok_or(DomainError::IntegerOverflow)?;
        self.ledger.report.ledger_revision = self.ledger.revision;
        self.redo_stack.push(entry);
        Ok(())
    }

    pub fn redo(&mut self, expected_revision: u64) -> Result<(), DomainError> {
        self.check_revision(expected_revision)?;
        let mut entry = self
            .redo_stack
            .pop()
            .ok_or(DomainError::InvalidCommand("redo stack empty"))?;
        let inverse = apply_forward(&mut self.ledger, &entry.forward)?;
        entry.inverse = inverse;
        self.recompute()?;
        self.ledger.revision = self
            .ledger
            .revision
            .checked_add(1)
            .ok_or(DomainError::IntegerOverflow)?;
        self.ledger.report.ledger_revision = self.ledger.revision;
        self.undo_stack.push(entry);
        Ok(())
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    fn check_revision(&self, expected_revision: u64) -> Result<(), DomainError> {
        if expected_revision != self.ledger.revision {
            return Err(DomainError::RevisionConflict {
                expected: expected_revision,
                actual: self.ledger.revision,
            });
        }
        Ok(())
    }

    fn recompute(&mut self) -> Result<(), DomainError> {
        detect_duplicates(&mut self.ledger.rows);
        self.ledger.report = evaluate_reconciliation(&self.ledger)?;
        Ok(())
    }
}

fn apply_forward(
    ledger: &mut StatementLedger,
    command: &LedgerCommand,
) -> Result<LedgerInversePatch, DomainError> {
    match command {
        LedgerCommand::UpdateAmount { row_id, new_amount } => {
            if new_amount.amount_minor < 0 {
                return Err(DomainError::NegativeAmount);
            }
            if new_amount.currency != ledger.metadata.currency {
                return Err(DomainError::CurrencyMismatch);
            }
            let index = require_row(ledger, *row_id)?;
            let previous = Box::new(ledger.rows[index].clone());
            ledger.rows[index].amount = *new_amount;
            Ok(LedgerInversePatch::RestoreRow { index, previous })
        }
        LedgerCommand::FlipDirection { row_id } => {
            let index = require_row(ledger, *row_id)?;
            let previous = Box::new(ledger.rows[index].clone());
            ledger.rows[index].direction = match previous.direction {
                CashflowDirection::Inflow => CashflowDirection::Outflow,
                CashflowDirection::Outflow => CashflowDirection::Inflow,
            };
            Ok(LedgerInversePatch::RestoreRow { index, previous })
        }
        LedgerCommand::UpdatePrintedBalance {
            row_id,
            new_printed_balance,
        } => {
            if let Some(balance) = new_printed_balance {
                if balance.currency != ledger.metadata.currency {
                    return Err(DomainError::CurrencyMismatch);
                }
            }
            let index = require_row(ledger, *row_id)?;
            let previous = ledger.rows[index].printed_balance;
            ledger.rows[index].printed_balance = *new_printed_balance;
            Ok(LedgerInversePatch::RestorePrintedBalance {
                row_id: *row_id,
                previous,
            })
        }
        LedgerCommand::EditTextFields {
            row_id,
            booking_date,
            counterparty,
            description,
            notes,
        } => {
            let index = require_row(ledger, *row_id)?;
            let previous = Box::new(ledger.rows[index].clone());
            ledger.rows[index].booking_date = booking_date.clone();
            ledger.rows[index].counterparty = counterparty.clone();
            ledger.rows[index].description = description.clone();
            ledger.rows[index].notes = notes.clone();
            Ok(LedgerInversePatch::RestoreRow { index, previous })
        }
        LedgerCommand::UpdateSourceAnchor {
            row_id,
            source_anchor,
        } => {
            source_anchor.validate()?;
            let index = require_row(ledger, *row_id)?;
            let previous = Box::new(ledger.rows[index].clone());
            ledger.rows[index].source_anchor = source_anchor.clone();
            Ok(LedgerInversePatch::RestoreRow { index, previous })
        }
        LedgerCommand::InsertRow {
            after_sequence_no,
            row,
        } => {
            validate_new_row(ledger, row)?;
            if ledger.rows.iter().any(|existing| existing.id == row.id) {
                return Err(DomainError::DuplicateRowId(row.id));
            }
            let row = row.as_ref();
            let insert_at = if ledger.rows.is_empty() {
                0
            } else {
                let pos = ledger
                    .rows
                    .iter()
                    .position(|r| r.sequence_no == *after_sequence_no)
                    .map(|idx| idx + 1)
                    .unwrap_or(ledger.rows.len());
                pos
            };
            let mut inserted = row.clone();
            inserted.statement_id = ledger.id;
            ledger.rows.insert(insert_at, inserted);
            ledger.resequence();
            Ok(LedgerInversePatch::RemoveInsertedRow { row_id: row.id })
        }
        LedgerCommand::DeleteRow { row_id } => {
            let index = require_row(ledger, *row_id)?;
            let previous = Box::new(ledger.rows.remove(index));
            ledger.resequence();
            Ok(LedgerInversePatch::ReinsertDeletedRow { index, previous })
        }
        LedgerCommand::MergeWrappedRows {
            primary_row_id,
            absorbed_row_ids,
        } => {
            if absorbed_row_ids.is_empty() {
                return Err(DomainError::InvalidCommand("merge requires absorbed rows"));
            }
            let primary_index = require_row(ledger, *primary_row_id)?;
            let primary_previous = Box::new(ledger.rows[primary_index].clone());
            let mut absorbed_previous = Vec::new();
            let mut extra_text = String::new();
            let mut source_ids = vec![*primary_row_id];
            for absorbed_id in absorbed_row_ids {
                if absorbed_id == primary_row_id {
                    return Err(DomainError::InvalidCommand("cannot absorb primary row"));
                }
                let idx = require_row(ledger, *absorbed_id)?;
                absorbed_previous.push((idx, ledger.rows[idx].clone()));
                if !extra_text.is_empty() {
                    extra_text.push(' ');
                }
                extra_text.push_str(&ledger.rows[idx].description);
                source_ids.push(*absorbed_id);
            }
            absorbed_previous.sort_by_key(|(idx, _)| *idx);
            if !ledger.rows[primary_index].description.is_empty() && !extra_text.is_empty() {
                ledger.rows[primary_index].description.push(' ');
            }
            ledger.rows[primary_index].description.push_str(&extra_text);
            ledger.rows[primary_index].origin = crate::ledger::RowOrigin::MergedFrom {
                source_row_ids: source_ids,
            };
            ledger
                .rows
                .retain(|row| !absorbed_row_ids.contains(&row.id));
            ledger.resequence();
            Ok(LedgerInversePatch::UnmergeRows {
                primary_previous,
                absorbed_previous,
            })
        }
        LedgerCommand::BatchSetCategory { row_ids, category } => {
            let mut previous = Vec::new();
            for row_id in row_ids {
                let index = require_row(ledger, *row_id)?;
                previous.push((*row_id, ledger.rows[index].category.clone()));
                ledger.rows[index].category = category.clone();
            }
            Ok(LedgerInversePatch::RestoreCategories { previous })
        }
        LedgerCommand::SetBalanceAnchors { anchors } => {
            if let Some(opening) = anchors.opening_balance {
                if opening.currency != ledger.metadata.currency {
                    return Err(DomainError::CurrencyMismatch);
                }
            }
            if let Some(closing) = anchors.closing_balance {
                if closing.currency != ledger.metadata.currency {
                    return Err(DomainError::CurrencyMismatch);
                }
            }
            let previous = ledger.balance_anchors.clone();
            ledger.balance_anchors = anchors.clone();
            Ok(LedgerInversePatch::RestoreBalanceAnchors { previous })
        }
        LedgerCommand::ResolveDuplicate {
            cluster_id,
            target_row_id,
            resolution,
        } => {
            if *resolution == DuplicateResolution::Pending {
                return Err(DomainError::IllegalTransition(
                    "Pending is not a user resolution target",
                ));
            }
            let cluster_rows: Vec<usize> = ledger
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.duplicate_flag.cluster_id() == Some(*cluster_id))
                .map(|(idx, _)| idx)
                .collect();
            if cluster_rows.is_empty() {
                return Err(DomainError::ClusterNotFound(*cluster_id));
            }
            if !cluster_rows
                .iter()
                .any(|idx| ledger.rows[*idx].id == *target_row_id)
            {
                return Err(DomainError::RowNotFound(*target_row_id));
            }
            let previous = cluster_rows
                .iter()
                .map(|idx| {
                    let row = &ledger.rows[*idx];
                    (row.id, row.duplicate_flag.clone(), row.audit_status)
                })
                .collect();
            for idx in cluster_rows {
                ledger.rows[idx].duplicate_flag =
                    ledger.rows[idx].duplicate_flag.with_resolution(*resolution);
                if *resolution == DuplicateResolution::ConfirmedDuplicate
                    && ledger.rows[idx].id == *target_row_id
                {
                    ledger.rows[idx].audit_status = RowAuditStatus::Excluded;
                }
                if *resolution == DuplicateResolution::MarkedDistinct {
                    ledger.rows[idx].audit_status = RowAuditStatus::Active;
                }
            }
            Ok(LedgerInversePatch::RestoreDuplicateStates { previous })
        }
    }
}

fn apply_inverse(
    ledger: &mut StatementLedger,
    inverse: &LedgerInversePatch,
) -> Result<(), DomainError> {
    match inverse {
        LedgerInversePatch::RestoreRow { index, previous } => {
            if *index >= ledger.rows.len() {
                return Err(DomainError::InvalidCommand("restore index out of range"));
            }
            ledger.rows[*index] = previous.as_ref().clone();
            Ok(())
        }
        LedgerInversePatch::RestorePrintedBalance { row_id, previous } => {
            let index = require_row(ledger, *row_id)?;
            ledger.rows[index].printed_balance = *previous;
            Ok(())
        }
        LedgerInversePatch::RemoveInsertedRow { row_id } => {
            let index = require_row(ledger, *row_id)?;
            ledger.rows.remove(index);
            ledger.resequence();
            Ok(())
        }
        LedgerInversePatch::ReinsertDeletedRow { index, previous } => {
            let at = (*index).min(ledger.rows.len());
            ledger.rows.insert(at, previous.as_ref().clone());
            ledger.resequence();
            Ok(())
        }
        LedgerInversePatch::UnmergeRows {
            primary_previous,
            absorbed_previous,
        } => {
            if let Some(index) = ledger.row_index(primary_previous.id) {
                ledger.rows[index] = primary_previous.as_ref().clone();
            } else {
                ledger.rows.push(primary_previous.as_ref().clone());
            }
            for (index, row) in absorbed_previous {
                let at = (*index).min(ledger.rows.len());
                ledger.rows.insert(at, row.clone());
            }
            ledger.resequence();
            Ok(())
        }
        LedgerInversePatch::RestoreCategories { previous } => {
            for (row_id, category) in previous {
                let index = require_row(ledger, *row_id)?;
                ledger.rows[index].category = category.clone();
            }
            Ok(())
        }
        LedgerInversePatch::RestoreBalanceAnchors { previous } => {
            ledger.balance_anchors = previous.clone();
            Ok(())
        }
        LedgerInversePatch::RestoreDuplicateStates { previous } => {
            for (row_id, flag, audit) in previous {
                let index = require_row(ledger, *row_id)?;
                ledger.rows[index].duplicate_flag = flag.clone();
                ledger.rows[index].audit_status = *audit;
            }
            Ok(())
        }
    }
}

fn require_row(ledger: &StatementLedger, row_id: TransactionId) -> Result<usize, DomainError> {
    ledger
        .row_index(row_id)
        .ok_or(DomainError::RowNotFound(row_id))
}

fn validate_new_row(ledger: &StatementLedger, row: &TransactionRow) -> Result<(), DomainError> {
    if row.amount.currency != ledger.metadata.currency {
        return Err(DomainError::CurrencyMismatch);
    }
    if row.amount.amount_minor < 0 {
        return Err(DomainError::NegativeAmount);
    }
    if let Some(printed) = row.printed_balance {
        if printed.currency != ledger.metadata.currency {
            return Err(DomainError::CurrencyMismatch);
        }
    }
    row.source_anchor.validate()?;
    Ok(())
}
