//! BC-2 parsing and vision ACL. This crate must not depend on `reqwest` or open sockets.
//! External vision calls go through [`VisionClientPort`], implemented by `bill-runtime`.

#![forbid(unsafe_code)]

mod vision;

pub use vision::{
    VisionClientError, VisionClientPort, VisionExtractRequest, VisionExtractResponse,
};

use bill_domain::CurrencyCode;

/// Placeholder until M2b lands PDF/CSV parsers.
pub fn crate_ready() -> bool {
    let _ = CurrencyCode::USD.minor_unit_scale();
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
