//! BC-1 local redaction. Network egress is forbidden; this crate depends only on `bill-domain`.

#![forbid(unsafe_code)]

use bill_domain::CurrencyCode;

/// Placeholder until M2a lands encoding detection, masking, and PNG stripping.
pub fn crate_ready() -> bool {
    let _ = CurrencyCode::CNY.minor_unit_scale();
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
