use std::sync::OnceLock;

use aho_corasick::AhoCorasick;
use regex::Regex;

use crate::checksum::{gb11643_valid, luhn_valid};
use crate::types::{RedactionAuditSummary, TextRedactionPolicy};

const ID_PLACEHOLDER: &str = "[ID_REDACTED]";
const EMAIL_PLACEHOLDER: &str = "[EMAIL_REDACTED]";
const KEYWORD_PLACEHOLDER: &str = "[REDACTED]";

/// Mask PII in decoded text/CSV without introducing `,`, quotes, or newlines.
pub fn redact_text_preserving_columns(
    input: &str,
    policy: &TextRedactionPolicy,
) -> (String, RedactionAuditSummary) {
    let mut chars: Vec<char> = input.chars().collect();
    let mut occupied = vec![false; chars.len()];
    let mut audit = RedactionAuditSummary::default();

    if policy.mask_id_number {
        mask_id_numbers(&mut chars, &mut occupied, &mut audit);
    }
    if policy.mask_bank_card {
        mask_bank_cards(
            &mut chars,
            &mut occupied,
            policy.bank_card_keep_last,
            &mut audit,
        );
    }
    if policy.mask_phone {
        mask_phones(&mut chars, &mut occupied, &mut audit);
    }
    if policy.mask_email {
        mask_emails(&mut chars, &mut occupied, &mut audit);
    }
    mask_keywords(
        &mut chars,
        &mut occupied,
        &policy.custom_keywords,
        &mut audit,
    );

    (chars.into_iter().collect(), audit)
}

fn mask_id_numbers(
    chars: &mut Vec<char>,
    occupied: &mut Vec<bool>,
    audit: &mut RedactionAuditSummary,
) {
    let mut replacements = Vec::new();
    let chars_len = chars.len();
    for start in 0..chars_len {
        if start + 18 > chars_len {
            break;
        }
        if occupied[start..start + 18].iter().any(|flag| *flag) {
            continue;
        }
        if !boundary_ok_chars(chars, start, start + 18) {
            continue;
        }
        let candidate: String = chars[start..start + 18].iter().collect();
        if gb11643_valid(&candidate) {
            replacements.push((start, start + 18, ID_PLACEHOLDER.to_string()));
        }
    }
    apply_replacements(chars, occupied, replacements, &mut audit.id_numbers_masked);
}

fn mask_bank_cards(
    chars: &mut Vec<char>,
    occupied: &mut Vec<bool>,
    keep_last: u8,
    audit: &mut RedactionAuditSummary,
) {
    let mut replacements = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if occupied[i] || !chars[i].is_ascii_digit() || !left_digit_boundary(chars, i) {
            i += 1;
            continue;
        }
        if let Some((end, digits)) = take_card_candidate(chars, occupied, i) {
            if (13..=19).contains(&digits.len()) && luhn_valid(&digits) {
                let masked = mask_card_digits(&digits, keep_last);
                replacements.push((i, end, masked));
                i = end;
                continue;
            }
        }
        i += 1;
    }
    apply_replacements(chars, occupied, replacements, &mut audit.bank_cards_masked);
}

fn take_card_candidate(
    chars: &[char],
    occupied: &[bool],
    start: usize,
) -> Option<(usize, Vec<u8>)> {
    let mut digits = Vec::new();
    let mut i = start;
    let mut last_was_sep = false;
    while i < chars.len() {
        if occupied[i] {
            break;
        }
        let ch = chars[i];
        if ch.is_ascii_digit() {
            digits.push(ch as u8);
            last_was_sep = false;
            i += 1;
            if digits.len() > 19 {
                return None;
            }
            continue;
        }
        if (ch == ' ' || ch == '-') && !digits.is_empty() && !last_was_sep {
            last_was_sep = true;
            i += 1;
            continue;
        }
        break;
    }
    if last_was_sep {
        i -= 1;
    }
    if digits.len() < 13 {
        return None;
    }
    if i < chars.len() && chars[i].is_ascii_digit() {
        return None;
    }
    Some((i, digits))
}

fn mask_card_digits(digits: &[u8], keep_last: u8) -> String {
    let keep = usize::from(keep_last).min(digits.len());
    if keep == 0 {
        return "*".repeat(digits.len().max(4));
    }
    let last: String = digits[digits.len() - keep..]
        .iter()
        .map(|d| *d as char)
        .collect();
    format!("****{last}")
}

fn mask_phones(chars: &mut Vec<char>, occupied: &mut Vec<bool>, audit: &mut RedactionAuditSummary) {
    let mut replacements = Vec::new();
    let mut i = 0;
    while i + 11 <= chars.len() {
        if occupied[i..i + 11].iter().any(|flag| *flag) || !left_digit_boundary(chars, i) {
            i += 1;
            continue;
        }
        if chars[i..i + 11].iter().all(|ch| ch.is_ascii_digit())
            && chars[i] == '1'
            && matches!(chars[i + 1], '3'..='9')
            && (i + 11 == chars.len() || !chars[i + 11].is_ascii_digit())
        {
            let last4: String = chars[i + 7..i + 11].iter().collect();
            replacements.push((i, i + 11, format!("1** **** {last4}")));
            i += 11;
            continue;
        }
        i += 1;
    }
    apply_replacements(chars, occupied, replacements, &mut audit.phones_masked);
}

fn mask_emails(chars: &mut Vec<char>, occupied: &mut Vec<bool>, audit: &mut RedactionAuditSummary) {
    let text: String = chars.iter().collect();
    let mut replacements = Vec::new();
    for mat in email_regex().find_iter(&text) {
        let start = byte_to_char_index(chars, mat.start());
        let end = byte_to_char_index(chars, mat.end());
        if occupied[start..end].iter().any(|flag| *flag) {
            continue;
        }
        replacements.push((start, end, EMAIL_PLACEHOLDER.to_string()));
    }
    apply_replacements(chars, occupied, replacements, &mut audit.emails_masked);
}

fn mask_keywords(
    chars: &mut Vec<char>,
    occupied: &mut Vec<bool>,
    keywords: &[String],
    audit: &mut RedactionAuditSummary,
) {
    let filtered: Vec<&str> = keywords
        .iter()
        .map(String::as_str)
        .filter(|kw| kw.chars().count() >= 2)
        .filter(|kw| !kw.contains([',', '\n', '\r', '"']))
        .collect();
    if filtered.is_empty() {
        return;
    }
    let Ok(ac) = AhoCorasick::new(&filtered) else {
        return;
    };
    let text: String = chars.iter().collect();
    let mut replacements = Vec::new();
    for mat in ac.find_iter(&text) {
        let start = byte_to_char_index(chars, mat.start());
        let end = byte_to_char_index(chars, mat.end());
        if occupied[start..end].iter().any(|flag| *flag) {
            continue;
        }
        replacements.push((start, end, KEYWORD_PLACEHOLDER.to_string()));
    }
    apply_replacements(chars, occupied, replacements, &mut audit.keywords_masked);
}

fn apply_replacements(
    chars: &mut Vec<char>,
    occupied: &mut Vec<bool>,
    mut replacements: Vec<(usize, usize, String)>,
    counter: &mut u32,
) {
    replacements.sort_by_key(|(start, _, _)| *start);
    replacements.dedup_by(|a, b| a.0 < b.1 && b.0 < a.1);
    for (start, end, replacement) in replacements.into_iter().rev() {
        if start >= end || end > chars.len() {
            continue;
        }
        if occupied[start..end].iter().any(|flag| *flag) {
            continue;
        }
        let new_chars: Vec<char> = replacement.chars().collect();
        chars.splice(start..end, new_chars.iter().copied());
        occupied.splice(start..end, std::iter::repeat_n(true, new_chars.len()));
        *counter = counter.saturating_add(1);
    }
}

fn left_digit_boundary(chars: &[char], index: usize) -> bool {
    index == 0 || !chars[index - 1].is_ascii_digit()
}

fn boundary_ok_chars(chars: &[char], start: usize, end: usize) -> bool {
    left_digit_boundary(chars, start) && (end == chars.len() || !chars[end].is_ascii_digit())
}

fn byte_to_char_index(chars: &[char], byte_offset: usize) -> usize {
    let mut offset = 0;
    for (i, ch) in chars.iter().enumerate() {
        if offset == byte_offset {
            return i;
        }
        offset += ch.len_utf8();
        if offset > byte_offset {
            return i;
        }
    }
    chars.len()
}

fn email_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b[A-Z0-9._%+\-]+@[A-Z0-9.\-]+\.[A-Z]{2,}\b").expect("email regex")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checksum::gb11643_check_digit;

    fn policy() -> TextRedactionPolicy {
        TextRedactionPolicy::default()
    }

    #[test]
    fn masks_luhn_card_and_keeps_last_four() {
        let input = "卡号 4111 1111 1111 1111 金额 12.30";
        let (out, audit) = redact_text_preserving_columns(input, &policy());
        assert!(out.contains("****1111"));
        assert!(!out.contains("4111 1111 1111 1111"));
        assert!(out.contains("12.30"));
        assert_eq!(audit.bank_cards_masked, 1);
    }

    #[test]
    fn does_not_mask_non_luhn_transaction_id_or_dates() {
        let input = "流水 1234567890123456 日期 2026-01-15 金额 1234.56";
        let (out, audit) = redact_text_preserving_columns(input, &policy());
        assert_eq!(out, input);
        assert_eq!(audit.bank_cards_masked, 0);
    }

    #[test]
    fn masks_valid_chinese_id_only() {
        let body = "11010119900307851";
        let check = gb11643_check_digit(body).unwrap();
        let id = format!("{body}{check}");
        let input = format!("证件 {id} 订单 202601011234567890 金额 88.00");
        let (out, audit) = redact_text_preserving_columns(&input, &policy());
        assert!(out.contains(ID_PLACEHOLDER));
        assert!(!out.contains(&id));
        assert!(out.contains("202601011234567890"));
        assert!(out.contains("88.00"));
        assert_eq!(audit.id_numbers_masked, 1);
    }

    #[test]
    fn masks_phone_email_and_keywords() {
        let policy = TextRedactionPolicy {
            custom_keywords: vec!["张三".into(), "A".into(), "".into()],
            ..TextRedactionPolicy::default()
        };
        let input = "联系 13800138000 邮箱 user@example.com 姓名 张三 日期 2026-02-01";
        let (out, audit) = redact_text_preserving_columns(input, &policy);
        assert!(out.contains("1** **** 8000"));
        assert!(out.contains(EMAIL_PLACEHOLDER));
        assert!(out.contains(KEYWORD_PLACEHOLDER));
        assert!(!out.contains("13800138000"));
        assert!(!out.contains("user@example.com"));
        assert!(!out.contains("张三"));
        assert!(out.contains("2026-02-01"));
        assert_eq!(audit.phones_masked, 1);
        assert_eq!(audit.emails_masked, 1);
        assert_eq!(audit.keywords_masked, 1);
    }

    #[test]
    fn csv_structure_is_preserved() {
        let input = "日期,卡号,金额\n2026-01-01,4111111111111111,19.90\n";
        let (out, _) = redact_text_preserving_columns(input, &policy());
        assert_eq!(out.matches(',').count(), input.matches(',').count());
        assert_eq!(out.matches('\n').count(), input.matches('\n').count());
        assert!(!out.contains('"') || input.contains('"'));
        assert!(out.contains("2026-01-01"));
        assert!(out.contains("19.90"));
        assert!(out.contains("****1111"));
    }
}
