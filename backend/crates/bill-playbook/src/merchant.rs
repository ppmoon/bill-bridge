use std::collections::BTreeSet;

use bill_domain::TransactionRow;

const CHANNEL_PREFIXES: &[&str] = &[
    "财付通-",
    "支付宝-",
    "微信支付-",
    "财付通",
    "支付宝",
    "微信支付",
];

/// Normalize a merchant / counterparty for clustering.
/// Lowercase, strip payment-channel prefixes, drop trailing store/order digits and punctuation.
pub fn normalize_merchant(raw: &str) -> String {
    let mut text = raw.trim().to_lowercase();
    if text.contains("apple.com/bill") {
        return "apple".to_string();
    }
    for prefix in CHANNEL_PREFIXES {
        if let Some(stripped) = text.strip_prefix(prefix) {
            text = stripped
                .trim_start_matches(['-', ' ', '_', ':'])
                .to_string();
            break;
        }
    }
    text = strip_trailing_noise(&text);
    collapse_ws(&text)
}

pub fn merchant_key(row: &TransactionRow) -> String {
    let primary = if row.counterparty.trim().is_empty() {
        row.description.as_str()
    } else {
        row.counterparty.as_str()
    };
    normalize_merchant(primary)
}

pub fn merchant_tokens(row: &TransactionRow) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    for raw in [&row.counterparty, &row.description] {
        let normalized = normalize_merchant(raw);
        let mut current = String::new();
        for ch in normalized.chars() {
            if ch.is_alphanumeric() {
                current.push(ch);
            } else if !current.is_empty() {
                tokens.insert(std::mem::take(&mut current));
            }
        }
        if !current.is_empty() {
            tokens.insert(current);
        }
    }
    tokens
}

pub fn tokens_intersect(left: &BTreeSet<String>, right: &BTreeSet<String>) -> bool {
    left.intersection(right).next().is_some()
}

pub fn text_has_refund_keyword(row: &TransactionRow) -> bool {
    let blob = format!("{} {}", row.counterparty, row.description).to_lowercase();
    blob.contains("退款") || blob.contains("冲正") || blob.contains("refund")
}

fn strip_trailing_noise(input: &str) -> String {
    let mut chars: Vec<char> = input.chars().collect();
    while let Some(last) = chars.last().copied() {
        if last.is_ascii_digit() || is_noise_punct(last) || last.is_whitespace() {
            chars.pop();
        } else {
            break;
        }
    }
    chars.into_iter().collect()
}

fn is_noise_punct(ch: char) -> bool {
    matches!(
        ch,
        '-' | '_' | '.' | ',' | '/' | '\\' | '*' | '#' | ':' | ';' | '(' | ')' | '[' | ']'
    )
}

fn collapse_ws(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_channel_prefix_and_store_number() {
        assert_eq!(normalize_merchant("支付宝-星巴克 1024"), "星巴克");
        assert_eq!(normalize_merchant("APPLE.COM/BILL"), "apple");
        assert_eq!(normalize_merchant("微信支付-Netflix"), "netflix");
    }
}
