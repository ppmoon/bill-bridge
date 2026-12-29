use bill_domain::{CashflowDirection, CurrencyCode, MoneyMinor, MoneyTotal};

use crate::error::MoneyParseError;

/// Parse a currency amount string into non-negative [`MoneyMinor`] using only integer arithmetic.
///
/// Signs, accounting parentheses, and `借`/`贷`/`DR`/`CR` markers become an optional
/// [`CashflowDirection`] hint. The returned amount is never negative.
pub fn parse_money_minor(
    raw: &str,
    currency: CurrencyCode,
) -> Result<(MoneyMinor, Option<CashflowDirection>), MoneyParseError> {
    let parsed = parse_signed_minor(raw, currency)?;
    let amount =
        MoneyMinor::new(parsed.abs_minor, currency).map_err(|_| MoneyParseError::InvalidAmount)?;
    Ok((amount, parsed.dir_hint))
}

/// Parse a signed balance / discrepancy string into [`MoneyTotal`].
pub fn parse_money_total(raw: &str, currency: CurrencyCode) -> Result<MoneyTotal, MoneyParseError> {
    let parsed = parse_signed_minor(raw, currency)?;
    let signed = if parsed.negative {
        parsed
            .abs_minor
            .checked_neg()
            .ok_or(MoneyParseError::IntegerOverflow)?
    } else {
        parsed.abs_minor
    };
    Ok(MoneyTotal::new(i128::from(signed), currency))
}

struct SignedMinor {
    abs_minor: i64,
    negative: bool,
    dir_hint: Option<CashflowDirection>,
}

fn parse_signed_minor(raw: &str, currency: CurrencyCode) -> Result<SignedMinor, MoneyParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "--" || trimmed == "—" || trimmed == "-" {
        return Err(MoneyParseError::EmptyAmount);
    }

    let mut text = strip_currency_tokens(trimmed);
    text = text.replace([' ', '\u{00a0}', '\u{3000}', ',', '，'], "");
    if text.is_empty() {
        return Err(MoneyParseError::EmptyAmount);
    }

    let mut negative = false;
    let mut dir_hint = None;

    if text.starts_with('(') && text.ends_with(')') && text.len() >= 2 {
        negative = true;
        dir_hint = Some(CashflowDirection::Outflow);
        text = text[1..text.len() - 1].to_string();
    }

    if let Some(stripped) = strip_suffix_ci(&text, "借") {
        negative = true;
        dir_hint = Some(CashflowDirection::Outflow);
        text = stripped;
    } else if let Some(stripped) = strip_suffix_ci(&text, "DR") {
        negative = true;
        dir_hint = Some(CashflowDirection::Outflow);
        text = stripped;
    } else if let Some(stripped) = strip_suffix_ci(&text, "贷") {
        dir_hint = Some(CashflowDirection::Inflow);
        text = stripped;
    } else if let Some(stripped) = strip_suffix_ci(&text, "CR") {
        dir_hint = Some(CashflowDirection::Inflow);
        text = stripped;
    }

    if let Some(rest) = text.strip_prefix('-') {
        negative = true;
        if dir_hint.is_none() {
            dir_hint = Some(CashflowDirection::Outflow);
        }
        text = rest.to_string();
    } else if let Some(rest) = text.strip_prefix('+') {
        if dir_hint.is_none() {
            dir_hint = Some(CashflowDirection::Inflow);
        }
        text = rest.to_string();
    }

    if text.is_empty() || text == "--" {
        return Err(MoneyParseError::EmptyAmount);
    }

    let abs_minor = accumulate_minor(&text, currency.minor_unit_scale())?;
    Ok(SignedMinor {
        abs_minor,
        negative,
        dir_hint,
    })
}

fn strip_currency_tokens(input: &str) -> String {
    const TOKENS: &[&str] = &[
        "HK$", "CNY", "USD", "HKD", "EUR", "GBP", "JPY", "SGD", "AUD", "CAD", "RMB", "¥", "￥",
        "$", "€", "£", "元",
    ];
    let mut text = input.trim().to_string();
    let mut changed = true;
    while changed {
        changed = false;
        let upper = text.to_ascii_uppercase();
        for token in TOKENS {
            let token_upper = token.to_ascii_uppercase();
            if upper.starts_with(&token_upper) {
                text = text[token.len()..].trim().to_string();
                changed = true;
                break;
            }
            if upper.ends_with(&token_upper) {
                let new_len = text.len() - token.len();
                text = text[..new_len].trim().to_string();
                changed = true;
                break;
            }
        }
    }
    text
}

fn strip_suffix_ci(text: &str, suffix: &str) -> Option<String> {
    let upper = text.to_ascii_uppercase();
    let suffix_upper = suffix.to_ascii_uppercase();
    if upper.ends_with(&suffix_upper) {
        let new_len = text.len() - suffix.len();
        Some(text[..new_len].trim().to_string())
    } else {
        None
    }
}

fn accumulate_minor(text: &str, scale: u8) -> Result<i64, MoneyParseError> {
    let mut parts = text.split('.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();
    if parts.next().is_some() {
        return Err(MoneyParseError::InvalidAmount);
    }
    if int_part.is_empty() && frac_part.is_none() {
        return Err(MoneyParseError::EmptyAmount);
    }
    if !int_part.chars().all(|c| c.is_ascii_digit()) {
        return Err(MoneyParseError::InvalidAmount);
    }
    let frac = frac_part.unwrap_or("");
    if frac_part.is_some() && (frac.is_empty() || !frac.chars().all(|c| c.is_ascii_digit())) {
        return Err(MoneyParseError::InvalidAmount);
    }

    let scale_usize = usize::from(scale);
    let mut padded_frac = frac.to_string();
    if padded_frac.len() > scale_usize {
        let extra = &padded_frac[scale_usize..];
        if extra.chars().any(|c| c != '0') {
            return Err(MoneyParseError::FractionalPrecisionExceeded);
        }
        padded_frac.truncate(scale_usize);
    } else {
        while padded_frac.len() < scale_usize {
            padded_frac.push('0');
        }
    }

    let digits = if int_part.is_empty() {
        padded_frac
    } else {
        format!("{int_part}{padded_frac}")
    };
    if digits.is_empty() {
        return Err(MoneyParseError::EmptyAmount);
    }

    let mut total: i64 = 0;
    for ch in digits.chars() {
        let digit = i64::from(ch as u8 - b'0');
        total = total
            .checked_mul(10)
            .and_then(|v| v.checked_add(digit))
            .ok_or(MoneyParseError::IntegerOverflow)?;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_currency_forms() {
        let (m, dir) = parse_money_minor("¥1,234.50", CurrencyCode::CNY).unwrap();
        assert_eq!(m.amount_minor, 123_450);
        assert_eq!(dir, None);

        let (m, dir) = parse_money_minor("(88.00)", CurrencyCode::CNY).unwrap();
        assert_eq!(m.amount_minor, 8_800);
        assert_eq!(dir, Some(CashflowDirection::Outflow));

        let (m, dir) = parse_money_minor("100 借", CurrencyCode::CNY).unwrap();
        assert_eq!(m.amount_minor, 10_000);
        assert_eq!(dir, Some(CashflowDirection::Outflow));

        let (m, _) = parse_money_minor("-0.00", CurrencyCode::CNY).unwrap();
        assert_eq!(m.amount_minor, 0);

        let (m, _) = parse_money_minor("123", CurrencyCode::JPY).unwrap();
        assert_eq!(m.amount_minor, 123);
    }

    #[test]
    fn rejects_precision_scientific_and_empty() {
        assert_eq!(
            parse_money_minor("1.234", CurrencyCode::CNY),
            Err(MoneyParseError::FractionalPrecisionExceeded)
        );
        assert_eq!(
            parse_money_minor("1e5", CurrencyCode::CNY),
            Err(MoneyParseError::InvalidAmount)
        );
        assert_eq!(
            parse_money_minor("--", CurrencyCode::CNY),
            Err(MoneyParseError::EmptyAmount)
        );
        assert_eq!(
            parse_money_minor("", CurrencyCode::CNY),
            Err(MoneyParseError::EmptyAmount)
        );
    }
}
