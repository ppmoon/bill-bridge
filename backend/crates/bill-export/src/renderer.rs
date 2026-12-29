//! Format renderers. Visibility is `pub(crate)` so export cannot bypass [`crate::export_with_gate`].

mod beancount;
mod csv_formats;
mod ofx;

use bill_domain::StatementLedger;

use crate::error::ExportError;
use crate::types::{BeancountAccountMapping, ExportTargetFormat};

pub(crate) fn render(
    format: ExportTargetFormat,
    ledgers: &[StatementLedger],
    warning_header: Option<&str>,
    mapping: Option<&BeancountAccountMapping>,
    verified_balance_assertions: bool,
) -> Result<String, ExportError> {
    match format {
        ExportTargetFormat::StandardCsv => {
            csv_formats::render_standard_csv(ledgers, warning_header)
        }
        ExportTargetFormat::ActualBudgetCsv => {
            csv_formats::render_actual_budget_csv(ledgers, warning_header)
        }
        ExportTargetFormat::FireflyIiiCsv => {
            csv_formats::render_firefly_csv(ledgers, warning_header)
        }
        ExportTargetFormat::Ofx => ofx::render_ofx(ledgers, warning_header),
        ExportTargetFormat::Beancount => beancount::render_beancount(
            ledgers,
            warning_header,
            mapping,
            verified_balance_assertions,
        ),
    }
}
