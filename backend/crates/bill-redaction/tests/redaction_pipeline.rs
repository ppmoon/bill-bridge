use bill_domain::{RedactionStatus, SessionId};
use bill_redaction::{
    decode_text_bytes, detect_and_decode_text, forbidden_metadata_remaining, gb11643_check_digit,
    import_document, inject_png_chunk, luhn_valid, png_chunk_types, redact_text_preserving_columns,
    sniff_format, strip_png_metadata, verify_and_strip_png, verify_black_rects, ConfirmImageInput,
    ConfirmTextInput, PixelRect, RawDocumentBytes, RedactionError, SniffedKind, TextEncoding,
    TextRedactionPolicy,
};
use uuid::Uuid;

fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(rgba).expect("png pixels");
    }
    out
}

fn solid_rgba(width: u32, height: u32, pixel: [u8; 4]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..(width * height) {
        rgba.extend_from_slice(&pixel);
    }
    rgba
}

fn paint_rect(rgba: &mut [u8], width: u32, rect: PixelRect, pixel: [u8; 4]) {
    for y in rect.y..rect.y + rect.h {
        for x in rect.x..rect.x + rect.w {
            let i = ((y * width + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&pixel);
        }
    }
}

#[test]
fn encoding_utf8_bom_and_gb18030() {
    let (text, enc) = decode_text_bytes("hello,账单".as_bytes()).unwrap();
    assert_eq!(enc, TextEncoding::Utf8);
    assert_eq!(text, "hello,账单");

    let mut bom = vec![0xef, 0xbb, 0xbf];
    bom.extend_from_slice("BOM文本".as_bytes());
    let raw = RawDocumentBytes::new(bom);
    let (text, enc) = detect_and_decode_text(&raw).unwrap();
    assert_eq!(enc, TextEncoding::Utf8Bom);
    assert_eq!(text, "BOM文本");

    let (gb, _, _) = encoding_rs::GB18030.encode("微信支付账单,金额\n");
    let (text, enc) = decode_text_bytes(&gb).unwrap();
    assert_eq!(enc, TextEncoding::Gb18030);
    assert!(text.contains("微信支付账单"));
}

#[test]
fn luhn_and_gb11643_positive_and_negative() {
    assert!(luhn_valid(b"4111111111111111"));
    assert!(!luhn_valid(b"4111111111111112"));

    let body = "11010119900307851";
    let check = gb11643_check_digit(body).unwrap();
    let id = format!("{body}{check}");
    assert!(bill_redaction::gb11643_valid(&id));
    assert!(!bill_redaction::gb11643_valid("110101199003078510"));
}

#[test]
fn masking_does_not_corrupt_dates_or_amounts() {
    let body = "11010119900307851";
    let id = format!("{body}{}", gb11643_check_digit(body).unwrap());
    let csv = format!(
        "日期,摘要,金额,卡号,证件,手机\n\
         2026-01-15,咖啡,19.90,4111-1111-1111-1111,{id},13912345678\n\
         2026-01-16,流水,100.00,9988776655443322,202601011234567890,订单A\n"
    );
    let (out, audit) = redact_text_preserving_columns(&csv, &TextRedactionPolicy::default());
    assert!(out.contains("2026-01-15"));
    assert!(out.contains("2026-01-16"));
    assert!(out.contains("19.90"));
    assert!(out.contains("100.00"));
    assert!(out.contains("****1111"));
    assert!(out.contains("[ID_REDACTED]"));
    assert!(out.contains("1** **** 5678"));
    assert!(out.contains("9988776655443322"));
    assert!(out.contains("202601011234567890"));
    assert_eq!(out.matches(',').count(), csv.matches(',').count());
    assert_eq!(audit.bank_cards_masked, 1);
    assert_eq!(audit.id_numbers_masked, 1);
    assert_eq!(audit.phones_masked, 1);
}

#[test]
fn aho_corasick_masks_custom_keywords() {
    let policy = TextRedactionPolicy {
        custom_keywords: vec!["李四".into(), "AcmeCorp".into()],
        ..TextRedactionPolicy::default()
    };
    let (out, audit) = redact_text_preserving_columns("付款给 李四 / AcmeCorp 金额 3.00", &policy);
    assert!(!out.contains("李四"));
    assert!(!out.contains("AcmeCorp"));
    assert!(out.contains("[REDACTED]"));
    assert!(out.contains("3.00"));
    assert_eq!(audit.keywords_masked, 2);
}

#[test]
fn encrypted_pdf_returns_typed_error() {
    let raw =
        RawDocumentBytes::new(b"%PDF-1.6\ntrailer\n<< /Size 4 /Encrypt 8 0 R >>\n%%EOF\n".to_vec());
    let err = sniff_format(&raw).unwrap_err();
    assert_eq!(err, RedactionError::PdfEncryptedUnsupported);
    assert_eq!(err.code(), "PDF_ENCRYPTED_UNSUPPORTED");
    assert_eq!(err.http_status(), 422);
}

#[test]
fn png_metadata_stripping_removes_privacy_chunks() {
    let png = encode_rgba_png(4, 4, &solid_rgba(4, 4, [10, 20, 30, 255]));
    let mut injected = png;
    for (kind, data) in [
        (*b"tEXt", b"Comment\0secret".as_slice()),
        (*b"iTXt", b"XML\0\0\0\0\0secret".as_slice()),
        (*b"zTXt", b"k\0\0abcd".as_slice()),
        (*b"eXIf", b"Exif\0\0GPS".as_slice()),
        (*b"tIME", &[0x07, 0xea, 1, 2, 3, 4, 5][..]),
        (*b"pHYs", &[0, 0, 0, 1, 0, 0, 0, 1, 1][..]),
        (*b"cHRM", &[0u8; 32][..]),
        (*b"iCCP", b"icc\0\0xxxx".as_slice()),
    ] {
        injected = inject_png_chunk(&injected, &kind, data).unwrap();
    }
    let before = png_chunk_types(&injected).unwrap();
    assert!(before.iter().any(|k| k == b"tEXt"));
    let stripped = strip_png_metadata(&injected).unwrap();
    assert!(forbidden_metadata_remaining(&stripped).unwrap().is_empty());
    let after = png_chunk_types(&stripped).unwrap();
    for banned in [
        b"tEXt", b"iTXt", b"zTXt", b"eXIf", b"tIME", b"pHYs", b"cHRM", b"iCCP",
    ] {
        assert!(!after.iter().any(|k| k == banned));
    }
}

#[test]
fn black_pixel_verification_pass_and_fail() {
    let width = 8;
    let height = 8;
    let rect = PixelRect::new(2, 2, 3, 3);
    let mut rgba = solid_rgba(width, height, [200, 10, 10, 255]);
    paint_rect(&mut rgba, width, rect, [0, 0, 0, 255]);
    let png = encode_rgba_png(width, height, &rgba);
    verify_black_rects(&png, &[rect], 0, false).unwrap();
    verify_and_strip_png(&png, &[rect], 0).unwrap();

    let mut leaky = rgba.clone();
    let i = ((3 * width + 3) * 4) as usize;
    leaky[i] = 1;
    let leaky_png = encode_rgba_png(width, height, &leaky);
    let err = verify_black_rects(&leaky_png, &[rect], 0, false).unwrap_err();
    assert!(matches!(
        err,
        RedactionError::RedactionVerificationFailed { page_index: 0, .. }
    ));
}

#[test]
fn confirm_text_and_image_zeroize_raw_bytes() {
    let session = SessionId::nil();
    let csv = "日期,金额\n2026-01-01,12.00\n卡号,4111111111111111\n";
    let mut doc = import_document(session, "bill.csv", csv.as_bytes().to_vec()).unwrap();
    assert!(doc.raw_bytes_present());
    doc.apply_auto_rules().unwrap();
    let (hash, masked) = {
        let artifact = doc
            .confirm_text_redaction(ConfirmTextInput {
                policy: TextRedactionPolicy::default(),
            })
            .unwrap();
        (
            artifact.sanitized_hash.clone(),
            artifact.payload.masked_text().unwrap().to_string(),
        )
    };
    assert_eq!(doc.status, RedactionStatus::RedactedConfirmed);
    assert!(!doc.raw_bytes_present());
    assert_eq!(hash.len(), 64);
    assert!(masked.contains("****1111"));

    let width = 6;
    let height = 6;
    let rect = PixelRect::new(0, 0, 6, 2);
    let mut rgba = solid_rgba(width, height, [9, 9, 9, 255]);
    paint_rect(&mut rgba, width, rect, [0, 0, 0, 255]);
    let png = encode_rgba_png(width, height, &rgba);
    let mut image = import_document(session, "shot.png", png.clone()).unwrap();
    assert_eq!(
        sniff_format(&RawDocumentBytes::new(png.clone())).unwrap(),
        SniffedKind::Png
    );
    image
        .open_canvas(vec![bill_redaction::PageFrame {
            page_index: 0,
            width_px: width,
            height_px: height,
            regions: vec![bill_redaction::RedactionRegion {
                region_id: Uuid::nil(),
                kind: bill_redaction::RedactionRegionKind::HeaderPreset,
                bbox_norm: [0, 0, 10_000, 3_333],
            }],
        }])
        .unwrap();
    image
        .confirm_image_redaction(ConfirmImageInput {
            frames: vec![png],
            pages: image.pages.clone(),
        })
        .unwrap();
    assert!(!image.raw_bytes_present());
    assert_eq!(image.status, RedactionStatus::RedactedConfirmed);
}

#[test]
fn raw_document_bytes_wipe_zeros_buffer() {
    let mut raw = RawDocumentBytes::new(b"sensitive-card-4111111111111111".to_vec());
    raw.wipe();
    assert!(raw.as_slice().iter().all(|b| *b == 0));
}

#[test]
fn jpeg_magic_is_sniffed() {
    let raw = RawDocumentBytes::new(vec![0xff, 0xd8, 0xff, 0xe1, 0x00, 0x10]);
    assert_eq!(sniff_format(&raw).unwrap(), SniffedKind::Jpeg);
}
