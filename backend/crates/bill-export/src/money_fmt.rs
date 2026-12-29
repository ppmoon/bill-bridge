use bill_domain::{CurrencyCode, MoneyMinor, MoneyTotal};

/// Lossless integer minor-unit formatting. Never uses floating point.
pub(crate) fn format_money_total(total: MoneyTotal) -> String {
    format_signed_minor(total.amount_minor, total.currency)
}

pub(crate) fn format_money_minor_signed(amount: MoneyMinor, signed_minor: i128) -> String {
    format_signed_minor(signed_minor, amount.currency)
}

pub(crate) fn format_signed_minor(amount_minor: i128, currency: CurrencyCode) -> String {
    let scale = currency.minor_unit_scale();
    let neg = amount_minor < 0;
    let abs = amount_minor.unsigned_abs();
    let sign = if neg { "-" } else { "" };
    if scale == 0 {
        return format!("{sign}{abs}");
    }
    let factor = 10u128.pow(u32::from(scale));
    let whole = abs / factor;
    let frac = abs % factor;
    format!("{sign}{whole}.{frac:0width$}", width = usize::from(scale))
}
