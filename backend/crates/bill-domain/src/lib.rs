//! BillBridge Shared Kernel and deterministic domain core.
//!
//! This crate is pure memory: no filesystem, no network, no async runtime.

#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_possible_truncation
)]
#![forbid(unsafe_code)]

mod currency;
mod date;
mod money;
mod serde_int_str;

pub use currency::{CurrencyCode, CURRENCY_SCALE_MAP};
pub use date::{LocalDate, LocalDateError};
pub use money::{BasisPoints, CashflowDirection, MoneyError, MoneyMinor, MoneyTotal};
