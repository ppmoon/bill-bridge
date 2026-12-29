use encoding_rs::GB18030;

use crate::error::RedactionError;
use crate::raw::RawDocumentBytes;
use crate::types::TextEncoding;

const UTF8_BOM: &[u8] = &[0xef, 0xbb, 0xbf];
/// Spec: accept GB18030 only when replacement characters stay strictly below 1%.
const MAX_REPLACEMENT_PERCENT: u32 = 1;

/// Deterministic decoding: UTF-8 BOM → strict UTF-8 → GB18030.
pub fn detect_and_decode_text(
    raw: &RawDocumentBytes,
) -> Result<(String, TextEncoding), RedactionError> {
    decode_text_bytes(raw.as_slice())
}

pub fn decode_text_bytes(bytes: &[u8]) -> Result<(String, TextEncoding), RedactionError> {
    if bytes.starts_with(UTF8_BOM) {
        let body = &bytes[UTF8_BOM.len()..];
        let text = std::str::from_utf8(body).map_err(|_| RedactionError::UnsupportedEncoding)?;
        return Ok((text.to_string(), TextEncoding::Utf8Bom));
    }

    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok((text.to_string(), TextEncoding::Utf8));
    }

    let (cow, _used, had_errors) = GB18030.decode(bytes);
    if !had_errors {
        return Ok((cow.into_owned(), TextEncoding::Gb18030));
    }

    if replacement_ratio_ok(&cow) {
        return Ok((cow.into_owned(), TextEncoding::Gb18030));
    }

    Err(RedactionError::UnsupportedEncoding)
}

fn replacement_ratio_ok(text: &str) -> bool {
    let mut total = 0u32;
    let mut replacements = 0u32;
    for ch in text.chars() {
        total = total.saturating_add(1);
        if ch == '\u{FFFD}' {
            replacements = replacements.saturating_add(1);
        }
    }
    if total == 0 {
        return true;
    }
    replacements.saturating_mul(100) < total.saturating_mul(MAX_REPLACEMENT_PERCENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_plain_and_bom() {
        let (text, enc) = decode_text_bytes("金额,12.00".as_bytes()).unwrap();
        assert_eq!(text, "金额,12.00");
        assert_eq!(enc, TextEncoding::Utf8);

        let mut bom = UTF8_BOM.to_vec();
        bom.extend_from_slice("交易时间".as_bytes());
        let (text, enc) = decode_text_bytes(&bom).unwrap();
        assert_eq!(text, "交易时间");
        assert_eq!(enc, TextEncoding::Utf8Bom);
    }

    #[test]
    fn gb18030_wechat_style_bytes() {
        let (encoded, _, _) = GB18030.encode("交易时间,金额\n2026-01-02,8.50\n");
        assert!(std::str::from_utf8(&encoded).is_err());
        let (text, enc) = decode_text_bytes(&encoded).unwrap();
        assert_eq!(enc, TextEncoding::Gb18030);
        assert!(text.contains("交易时间"));
        assert!(text.contains("8.50"));
    }

    #[test]
    fn bom_with_invalid_utf8_fails() {
        let mut bytes = UTF8_BOM.to_vec();
        bytes.extend_from_slice(&[0xff, 0xfe, 0xfd]);
        assert_eq!(
            decode_text_bytes(&bytes),
            Err(RedactionError::UnsupportedEncoding)
        );
    }

    #[test]
    fn heavily_corrupted_bytes_fail() {
        let bytes = vec![0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
        assert_eq!(
            decode_text_bytes(&bytes),
            Err(RedactionError::UnsupportedEncoding)
        );
    }
}
