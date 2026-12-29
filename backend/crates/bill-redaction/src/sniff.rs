use crate::error::RedactionError;
use crate::raw::RawDocumentBytes;
use crate::types::{DetectedFormat, SniffedKind};

const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
const JPEG_MAGIC: &[u8] = &[0xff, 0xd8, 0xff];
const PDF_MAGIC: &[u8] = b"%PDF-";

/// Sniff PDF / PNG / JPEG / CSV-Text from magic bytes. Encrypted PDFs fail closed.
pub fn sniff_format(raw: &RawDocumentBytes) -> Result<SniffedKind, RedactionError> {
    let bytes = raw.as_slice();
    if bytes.starts_with(PNG_MAGIC) {
        return Ok(SniffedKind::Png);
    }
    if bytes.starts_with(JPEG_MAGIC) {
        return Ok(SniffedKind::Jpeg);
    }
    if looks_like_pdf(bytes) {
        if pdf_is_encrypted(bytes) {
            return Err(RedactionError::PdfEncryptedUnsupported);
        }
        return Ok(SniffedKind::Pdf);
    }
    if looks_like_text(bytes) {
        return Ok(SniffedKind::CsvText);
    }
    Err(RedactionError::UnsupportedFormat)
}

pub fn detected_format_for(kind: SniffedKind, decoded_text: Option<&str>) -> DetectedFormat {
    match kind {
        SniffedKind::Pdf => DetectedFormat::TextPdf,
        SniffedKind::Png | SniffedKind::Jpeg => DetectedFormat::ImageScreenshot,
        SniffedKind::CsvText => classify_csv(decoded_text.unwrap_or("")),
    }
}

fn looks_like_pdf(bytes: &[u8]) -> bool {
    let start = skip_leading_ws(bytes);
    start.starts_with(PDF_MAGIC)
}

fn skip_leading_ws(bytes: &[u8]) -> &[u8] {
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    &bytes[i..]
}

/// Scan for a PDF `/Encrypt` name token. `/EncryptMetadata` is ignored.
pub fn pdf_is_encrypted(bytes: &[u8]) -> bool {
    let needle = b"/Encrypt";
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        if bytes[i..].starts_with(needle) {
            let after = i + needle.len();
            let boundary_ok = after == bytes.len() || !is_pdf_name_char(bytes[after]);
            if boundary_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn is_pdf_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-' | b'_')
}

fn looks_like_text(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    if bytes.contains(&0) {
        return false;
    }
    true
}

fn classify_csv(text: &str) -> DetectedFormat {
    let sample: String = text.chars().take(4_000).collect();
    if sample.contains("微信支付") || (sample.contains("交易时间") && sample.contains("交易类型"))
    {
        DetectedFormat::CsvWechat
    } else if sample.contains("支付宝") || sample.contains("交易分类") {
        DetectedFormat::CsvAlipay
    } else {
        DetectedFormat::CsvBankGeneric
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniff_png_jpeg_pdf_and_csv() {
        let png = RawDocumentBytes::new(PNG_MAGIC.to_vec());
        assert_eq!(sniff_format(&png).unwrap(), SniffedKind::Png);

        let jpeg = RawDocumentBytes::new(vec![0xff, 0xd8, 0xff, 0xe0, 0x00]);
        assert_eq!(sniff_format(&jpeg).unwrap(), SniffedKind::Jpeg);

        let pdf =
            RawDocumentBytes::new(b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\n".to_vec());
        assert_eq!(sniff_format(&pdf).unwrap(), SniffedKind::Pdf);

        let csv = RawDocumentBytes::new("日期,金额\n2026-01-01,12.00\n".as_bytes().to_vec());
        assert_eq!(sniff_format(&csv).unwrap(), SniffedKind::CsvText);
    }

    #[test]
    fn encrypted_pdf_is_rejected() {
        let pdf = RawDocumentBytes::new(
            b"%PDF-1.7\ntrailer\n<< /Encrypt 4 0 R /Root 1 0 R >>\n%%EOF\n".to_vec(),
        );
        assert_eq!(
            sniff_format(&pdf),
            Err(RedactionError::PdfEncryptedUnsupported)
        );
        assert_eq!(
            RedactionError::PdfEncryptedUnsupported.code(),
            "PDF_ENCRYPTED_UNSUPPORTED"
        );
        assert_eq!(RedactionError::PdfEncryptedUnsupported.http_status(), 422);
    }

    #[test]
    fn encrypt_metadata_alone_is_not_encryption() {
        let pdf = b"%PDF-1.4\n<< /EncryptMetadata false >>\n";
        assert!(!pdf_is_encrypted(pdf));
    }
}
