use bill_domain::{CurrencyCode, MoneyMinor};
use bill_parser::{parse_money_minor, MoneyParseError};
use proptest::prelude::*;

fn format_minor(amount: i64, currency: CurrencyCode) -> String {
    let scale = currency.minor_unit_scale();
    if scale == 0 {
        return amount.to_string();
    }
    let factor = 10i64.pow(u32::from(scale));
    let whole = amount / factor;
    let frac = amount % factor;
    format!("{whole}.{frac:0width$}", width = usize::from(scale))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn parse_format_roundtrip(amount in 0i64..=1_000_000_000_000i64, idx in 0usize..9) {
        let currency = CurrencyCode::ALL[idx];
        let rendered = format_minor(amount, currency);
        let (parsed, dir) = parse_money_minor(&rendered, currency).unwrap();
        prop_assert_eq!(parsed, MoneyMinor::new(amount, currency).unwrap());
        prop_assert_eq!(dir, None);
    }

    #[test]
    fn extra_fractional_digit_is_rejected(amount in 0i64..10_000i64) {
        let raw = format!("{}.234", amount);
        let err = parse_money_minor(&raw, CurrencyCode::CNY).unwrap_err();
        prop_assert_eq!(err, MoneyParseError::FractionalPrecisionExceeded);
    }
}

#[test]
fn ut_par_01_currency_forms() {
    assert_eq!(
        parse_money_minor("¥1,234.50", CurrencyCode::CNY)
            .unwrap()
            .0
            .amount_minor,
        123_450
    );
    assert!(parse_money_minor("(88.00)", CurrencyCode::CNY).is_ok());
    assert!(parse_money_minor("100 借", CurrencyCode::CNY).is_ok());
    assert_eq!(
        parse_money_minor("-0.00", CurrencyCode::CNY)
            .unwrap()
            .0
            .amount_minor,
        0
    );
    assert_eq!(
        parse_money_minor("1.234", CurrencyCode::CNY).unwrap_err(),
        MoneyParseError::FractionalPrecisionExceeded
    );
    assert_eq!(
        parse_money_minor("1e5", CurrencyCode::CNY).unwrap_err(),
        MoneyParseError::InvalidAmount
    );
    assert_eq!(
        parse_money_minor("--", CurrencyCode::CNY).unwrap_err(),
        MoneyParseError::EmptyAmount
    );
}
