use bill_redaction::{
    decode_text_bytes, gb11643_check_digit, gb11643_valid, luhn_valid,
    redact_text_preserving_columns, TextEncoding, TextRedactionPolicy,
};
use proptest::prelude::*;

fn csv_quote_pairs_balanced(text: &str) -> bool {
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        }
    }
    !in_quotes
}

fn column_count(line: &str) -> usize {
    let mut cols = 1;
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if ch == ',' && !in_quotes {
            cols += 1;
        }
    }
    cols
}

fn luhn_digit(body: &[u8]) -> u8 {
    let mut digits = body.to_vec();
    digits.push(b'0');
    for candidate in 0..10 {
        digits[body.len()] = b'0' + candidate;
        if luhn_valid(&digits) {
            return b'0' + candidate;
        }
    }
    b'0'
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn utf8_roundtrip_and_mask_invariants(
        year in 2020u32..2027,
        month in 1u32..13,
        day in 1u32..29,
        amount_major in 0u32..10_000,
        amount_minor in 0u32..100,
        txn in 1_000_000_000_000_000u64..9_000_000_000_000_000u64,
        phone_tail in 0u32..100_000_000,
        keyword in "[\\u4e00-\\u9fff]{2,4}",
    ) {
        let date = format!("{year:04}-{month:02}-{day:02}");
        let amount = format!("{amount_major}.{amount_minor:02}");
        let mut txn_digits: Vec<u8> = format!("{txn:016}").into_bytes();
        if luhn_valid(&txn_digits) {
            txn_digits[15] = if txn_digits[15] == b'0' { b'1' } else { b'0' };
        }
        prop_assume!(!luhn_valid(&txn_digits));
        let txn_str = String::from_utf8(txn_digits).unwrap();

        let pan_body = b"411111111111111";
        let pan = format!("{}{}", std::str::from_utf8(pan_body).unwrap(), luhn_digit(pan_body) as char);
        prop_assert!(luhn_valid(pan.as_bytes()));

        let phone = format!("139{phone_tail:08}");
        let body = "11010119900307851";
        let id = format!("{body}{}", gb11643_check_digit(body).unwrap());
        prop_assert!(gb11643_valid(&id));

        let csv = format!(
            "日期,金额,流水,卡号,证件,手机,姓名\n{date},{amount},{txn_str},{pan},{id},{phone},{keyword}\n"
        );
        let (decoded, enc) = decode_text_bytes(csv.as_bytes()).unwrap();
        prop_assert_eq!(enc, TextEncoding::Utf8);

        let policy = TextRedactionPolicy {
            custom_keywords: vec![keyword.clone()],
            ..TextRedactionPolicy::default()
        };
        let (masked, _) = redact_text_preserving_columns(&decoded, &policy);

        prop_assert!(masked.contains(&date));
        prop_assert!(masked.contains(&amount));
        prop_assert!(masked.contains(&txn_str));
        prop_assert!(!masked.contains(&pan));
        prop_assert!(!masked.contains(&id));
        prop_assert!(!masked.contains(&phone));
        prop_assert!(!masked.contains(&keyword));
        prop_assert!(csv_quote_pairs_balanced(&masked));
        for (before, after) in decoded.lines().zip(masked.lines()) {
            prop_assert_eq!(column_count(before), column_count(after));
        }
    }

    #[test]
    fn gb18030_detects_non_utf8_chinese(amount in 1u32..9999) {
        let text = format!("交易时间,金额\n2026-03-01,{amount}.00\n");
        let (encoded, _, _) = encoding_rs::GB18030.encode(&text);
        prop_assume!(std::str::from_utf8(&encoded).is_err());
        let (decoded, enc) = decode_text_bytes(&encoded).unwrap();
        prop_assert_eq!(enc, TextEncoding::Gb18030);
        prop_assert!(decoded.contains("交易时间"));
        let amount_text = format!("{amount}.00");
        prop_assert!(decoded.contains(&amount_text));
    }
}
