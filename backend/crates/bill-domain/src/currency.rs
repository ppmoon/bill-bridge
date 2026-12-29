use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// ISO 4217 currency code. Decimal scale is derived only from [`CurrencyCode::minor_unit_scale`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(rename_all = "UPPERCASE")]
pub enum CurrencyCode {
    CNY,
    USD,
    HKD,
    EUR,
    GBP,
    JPY,
    SGD,
    AUD,
    CAD,
}

impl CurrencyCode {
    /// Canonical iteration order used by [`CURRENCY_SCALE_MAP`] and TypeScript export.
    pub const ALL: [Self; 9] = [
        Self::CNY,
        Self::USD,
        Self::HKD,
        Self::EUR,
        Self::GBP,
        Self::JPY,
        Self::SGD,
        Self::AUD,
        Self::CAD,
    ];

    /// Single source of truth for minor-unit decimal places. Frontend must not hand-write a second map.
    pub const fn minor_unit_scale(self) -> u8 {
        match self {
            Self::JPY => 0,
            Self::CNY
            | Self::USD
            | Self::HKD
            | Self::EUR
            | Self::GBP
            | Self::SGD
            | Self::AUD
            | Self::CAD => 2,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CNY => "CNY",
            Self::USD => "USD",
            Self::HKD => "HKD",
            Self::EUR => "EUR",
            Self::GBP => "GBP",
            Self::JPY => "JPY",
            Self::SGD => "SGD",
            Self::AUD => "AUD",
            Self::CAD => "CAD",
        }
    }
}

/// `(CurrencyCode, minor_unit_scale)` pairs exported to TypeScript as `CURRENCY_SCALE_MAP`.
pub const CURRENCY_SCALE_MAP: [(CurrencyCode, u8); 9] = [
    (CurrencyCode::CNY, CurrencyCode::CNY.minor_unit_scale()),
    (CurrencyCode::USD, CurrencyCode::USD.minor_unit_scale()),
    (CurrencyCode::HKD, CurrencyCode::HKD.minor_unit_scale()),
    (CurrencyCode::EUR, CurrencyCode::EUR.minor_unit_scale()),
    (CurrencyCode::GBP, CurrencyCode::GBP.minor_unit_scale()),
    (CurrencyCode::JPY, CurrencyCode::JPY.minor_unit_scale()),
    (CurrencyCode::SGD, CurrencyCode::SGD.minor_unit_scale()),
    (CurrencyCode::AUD, CurrencyCode::AUD.minor_unit_scale()),
    (CurrencyCode::CAD, CurrencyCode::CAD.minor_unit_scale()),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_map_matches_minor_unit_scale() {
        assert_eq!(CURRENCY_SCALE_MAP.len(), CurrencyCode::ALL.len());
        for (code, scale) in CURRENCY_SCALE_MAP {
            assert_eq!(scale, code.minor_unit_scale());
        }
        assert_eq!(CurrencyCode::JPY.minor_unit_scale(), 0);
        assert_eq!(CurrencyCode::CNY.minor_unit_scale(), 2);
    }
}
