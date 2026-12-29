//! BC-4 deterministic financial playbooks. Read-only over ledger snapshots; no float arithmetic.

#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_possible_truncation
)]
#![forbid(unsafe_code)]

use bill_domain::CurrencyCode;

/// Placeholder until M3a lands Playbook 1/2/3.
pub fn crate_ready() -> bool {
    let _ = CurrencyCode::JPY.minor_unit_scale();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depends_only_on_domain_kernel() {
        assert!(crate_ready());
    }
}
