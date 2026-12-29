#![allow(dead_code)]

use bill_domain::{DocumentId, SessionId, StatementId, StatementLedger};
use bill_parser::{materialize_ledger, ExtractedStatementDraft};
use uuid::Uuid;

pub fn ids() -> (SessionId, StatementId, DocumentId) {
    (Uuid::from_u128(7), Uuid::from_u128(100), Uuid::from_u128(9))
}

pub fn materialize(draft: &ExtractedStatementDraft) -> StatementLedger {
    let (session, statement, document) = ids();
    materialize_ledger(draft, session, statement, document).expect("materialize")
}

/// Minimal uncompressed text PDF writer for synthetic golden fixtures.
pub struct PdfBuilder {
    pages: Vec<Vec<Draw>>,
}

#[derive(Clone)]
struct Draw {
    x: i32,
    y: i32,
    text: String,
}

impl PdfBuilder {
    pub fn new() -> Self {
        Self { pages: Vec::new() }
    }

    pub fn add_page(&mut self) {
        self.pages.push(Vec::new());
    }

    pub fn text(&mut self, x: i32, y: i32, text: &str) {
        if self.pages.is_empty() {
            self.add_page();
        }
        self.pages.last_mut().unwrap().push(Draw {
            x,
            y,
            text: text.to_string(),
        });
    }

    pub fn build(&self) -> Vec<u8> {
        let mut objects: Vec<Vec<u8>> = Vec::new();
        // 1 catalog, 2 pages, then per page: page obj + content obj, then font
        let page_count = self.pages.len();
        let font_id = 3 + page_count * 2;
        let mut kids = String::new();
        for i in 0..page_count {
            let page_id = 3 + i * 2;
            kids.push_str(&format!("{page_id} 0 R "));
        }
        objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        objects.push(format!("<< /Type /Pages /Kids [{kids}] /Count {page_count} >>").into_bytes());
        for (i, draws) in self.pages.iter().enumerate() {
            let page_id = 3 + i * 2;
            let content_id = page_id + 1;
            objects.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {content_id} 0 R /Resources << /Font << /F1 {font_id} 0 R >> >> >>"
                )
                .into_bytes(),
            );
            let mut stream = String::from("BT\n/F1 10 Tf\n");
            for draw in draws {
                stream.push_str(&format!(
                    "1 0 0 1 {} {} Tm ({}) Tj\n",
                    draw.x,
                    draw.y,
                    escape_pdf(&draw.text)
                ));
            }
            stream.push_str("ET\n");
            let body = format!(
                "<< /Length {} >>\nstream\n{}endstream",
                stream.len(),
                stream
            );
            objects.push(body.into_bytes());
        }
        objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());

        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for (idx, obj) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", idx + 1).as_bytes());
            out.extend_from_slice(obj);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref_pos = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for off in offsets.iter().skip(1) {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}

fn escape_pdf(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}

pub fn encrypted_pdf_stub() -> Vec<u8> {
    b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Encrypt 4 0 R /Root 1 0 R >>\n%%EOF\n"
        .to_vec()
}
