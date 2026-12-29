use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::currency::CurrencyCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MoneyError {
    #[error("MoneyMinor amount_minor must be non-negative")]
    NegativeAmount,
}

/// Single-row non-negative integer minor-unit amount. Direction is [`CashflowDirection`].
/// JSON wire format is `{ "amount_minor": "12345", "currency": "CNY" }` with no `scale` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MoneyMinorDto")]
pub struct MoneyMinor {
    #[serde(with = "crate::serde_int_str::i64_non_negative")]
    #[ts(type = "string")]
    pub amount_minor: i64,
    pub currency: CurrencyCode,
}

/// Aggregate / balance / discrepancy amount. Signed `i128` prevents multi-statement overflow.
/// JSON wire format is `{ "amount_minor": "-4500", "currency": "CNY" }` with no `scale` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "MoneyTotalDto")]
pub struct MoneyTotal {
    #[serde(with = "crate::serde_int_str::i128_str")]
    #[ts(type = "string")]
    pub amount_minor: i128,
    pub currency: CurrencyCode,
}

/// Cashflow direction. Amounts stay non-negative; sign lives here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum CashflowDirection {
    Inflow,
    Outflow,
}

/// Integer basis points (`10000` = `100.00%`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(rename = "BasisPointsDto")]
pub struct BasisPoints {
    pub bps: i32,
}

impl MoneyMinor {
    pub fn new(amount_minor: i64, currency: CurrencyCode) -> Result<Self, MoneyError> {
        if amount_minor < 0 {
            return Err(MoneyError::NegativeAmount);
        }
        Ok(Self {
            amount_minor,
            currency,
        })
    }

    /// Signed minor-unit delta used by the running-balance chain.
    pub const fn signed_delta(self, dir: CashflowDirection) -> i128 {
        match dir {
            CashflowDirection::Inflow => self.amount_minor as i128,
            CashflowDirection::Outflow => -(self.amount_minor as i128),
        }
    }
}

impl MoneyTotal {
    pub const fn new(amount_minor: i128, currency: CurrencyCode) -> Self {
        Self {
            amount_minor,
            currency,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_minor_rejects_negative_and_omits_scale() {
        assert_eq!(
            MoneyMinor::new(-1, CurrencyCode::CNY),
            Err(MoneyError::NegativeAmount)
        );
        let money = MoneyMinor::new(12345, CurrencyCode::CNY).expect("non-negative");
        let json = serde_json::to_value(money).expect("serialize");
        assert_eq!(json["amount_minor"], "12345");
        assert_eq!(json["currency"], "CNY");
        assert!(json.get("scale").is_none());
    }

    #[test]
    fn money_total_serializes_signed_decimal_string() {
        let total = MoneyTotal::new(-4500, CurrencyCode::CNY);
        let json = serde_json::to_value(total).expect("serialize");
        assert_eq!(json["amount_minor"], "-4500");
        assert!(json.get("scale").is_none());
    }

    #[test]
    fn signed_delta_uses_direction_not_amount_sign() {
        let amount = MoneyMinor::new(100, CurrencyCode::JPY).expect("ok");
        assert_eq!(amount.signed_delta(CashflowDirection::Inflow), 100);
        assert_eq!(amount.signed_delta(CashflowDirection::Outflow), -100);
    }
}
