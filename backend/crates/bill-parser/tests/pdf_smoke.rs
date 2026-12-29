mod common;

use bill_parser::{extract_pdf_table, extract_text_spans, parse_text_pdf, ParseError};
use common::PdfBuilder;

#[test]
fn extracts_positioned_spans_from_synthetic_pdf() {
    let mut pdf = PdfBuilder::new();
    pdf.add_page();
    pdf.text(40, 800, "Date");
    pdf.text(140, 800, "Description");
    pdf.text(320, 800, "Amount");
    pdf.text(420, 800, "Balance");
    pdf.text(40, 780, "2026-01-02");
    pdf.text(140, 780, "Coffee");
    pdf.text(320, 780, "18.00");
    pdf.text(420, 780, "9982.00");
    let bytes = pdf.build();
    let (spans, geoms) = extract_text_spans(&bytes).expect("spans");
    assert!(!spans.is_empty());
    assert_eq!(geoms[0].width_cp, 59_500);
    assert!(spans.iter().any(|s| s.text == "Coffee"));
    let coffee = spans.iter().find(|s| s.text == "Coffee").unwrap();
    assert_eq!(coffee.x0_cp, 14_000);
    assert_eq!(coffee.y0_cp, 78_000);
}

#[test]
fn encrypted_pdf_fails_closed() {
    let err = parse_text_pdf(&common::encrypted_pdf_stub()).unwrap_err();
    assert_eq!(err, ParseError::PdfEncryptedUnsupported);
    assert_eq!(err.code(), "PDF_ENCRYPTED_UNSUPPORTED");
}

#[test]
fn table_extracts_header_and_row() {
    let mut pdf = PdfBuilder::new();
    pdf.add_page();
    pdf.text(40, 800, "Date");
    pdf.text(140, 800, "Description");
    pdf.text(320, 800, "Debit");
    pdf.text(400, 800, "Credit");
    pdf.text(480, 800, "Balance");
    pdf.text(40, 780, "2026-01-02");
    pdf.text(140, 780, "Coffee");
    pdf.text(320, 780, "18.00");
    pdf.text(480, 780, "9982.00");
    let draft = parse_text_pdf(&pdf.build()).expect("draft");
    assert_eq!(draft.rows.len(), 1);
    assert_eq!(draft.rows[0].raw_description, "Coffee");
    let _ = extract_pdf_table;
}
