/// Deterministic playbook failures. Arithmetic never panics or wraps.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlaybookError {
    #[error("integer overflow in playbook arithmetic")]
    IntegerOverflow,
    #[error("transaction currency does not match the isolated currency bucket")]
    CurrencyMismatch,
}
