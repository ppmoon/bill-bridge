use bill_domain::{CurrencyCode, SourceAnchor};

use crate::draft::{ExtractedRawRow, ExtractedStatementDraft};
use crate::error::ParseError;
use crate::pdf::{extract_text_spans, PdfPageGeom, TextSpan};

const HEADER_SCAN_ROWS: usize = 20;

/// Parse a text PDF into an unverified statement draft.
pub fn parse_text_pdf(bytes: &[u8]) -> Result<ExtractedStatementDraft, ParseError> {
    let (spans, geoms) = extract_text_spans(bytes)?;
    extract_pdf_table_with_geom(&spans, &geoms)
}

/// Cluster positioned spans into a statement table (docs/05 §2.1).
pub fn extract_pdf_table(spans: &[TextSpan]) -> Result<ExtractedStatementDraft, ParseError> {
    extract_pdf_table_with_geom(spans, &[])
}

pub fn extract_pdf_table_with_geom(
    spans: &[TextSpan],
    geoms: &[PdfPageGeom],
) -> Result<ExtractedStatementDraft, ParseError> {
    if spans.is_empty() {
        return Err(ParseError::NoTransactionRows);
    }
    let rows = cluster_rows(spans);
    let header_idx = find_header_row(&rows).ok_or(ParseError::MalformedPdf)?;
    let columns = infer_columns(&rows[header_idx], &rows[header_idx + 1..]);
    let mut draft = ExtractedStatementDraft::empty(CurrencyCode::CNY);
    draft.detected_institution = Some("bank-pdf".into());
    draft.has_printed_balance_column = columns.balance.is_some();

    extract_balances_from_preamble(&rows[..header_idx], &mut draft);

    let mut pending: Option<ExtractedRawRow> = None;
    for row in rows.iter().skip(header_idx + 1) {
        if is_header_row(row) {
            continue;
        }
        if is_summary_row(row) {
            continue;
        }
        let cells = assign_cells(row, &columns);
        if is_wrapped_continuation(&cells) {
            if let Some(parent) = pending.as_mut() {
                if !parent.raw_description.is_empty() {
                    parent.raw_description.push(' ');
                }
                parent.raw_description.push_str(cells.description.trim());
                parent.source_anchor = union_anchor(&parent.source_anchor, row, geoms);
            }
            continue;
        }
        if cells.date.trim().is_empty() && cells.amount_text().is_empty() {
            continue;
        }
        if let Some(done) = pending.take() {
            draft.rows.push(done);
        }
        let amount = cells.amount_text();
        let dir = cells.direction_hint();
        pending = Some(ExtractedRawRow {
            temp_index: u32::try_from(draft.rows.len()).unwrap_or(u32::MAX),
            raw_date: cells.date,
            raw_counterparty: cells.counterparty,
            raw_description: cells.description,
            raw_amount: amount,
            raw_direction_hint: dir,
            raw_printed_balance: nonempty(&cells.balance),
            raw_external_ref_id: None,
            source_anchor: row_anchor(row, geoms),
            parse_warnings: Vec::new(),
            exclude_from_totals: false,
            notes: String::new(),
        });
    }
    if let Some(done) = pending.take() {
        draft.rows.push(done);
    }
    if let Some(last) = draft.rows.last() {
        if draft.closing_balance_raw.is_none() {
            draft.closing_balance_raw = last.raw_printed_balance.clone();
        }
    }
    if draft.opening_balance_raw.is_none() {
        infer_opening_from_first_row(&mut draft);
    }
    if draft.rows.is_empty() {
        return Err(ParseError::NoTransactionRows);
    }
    Ok(draft)
}

#[derive(Debug, Clone)]
struct PhysicalRow {
    page_index: u32,
    spans: Vec<TextSpan>,
}

impl PhysicalRow {
    fn text(&self) -> String {
        self.spans
            .iter()
            .map(|s| s.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn y_center(&self) -> i32 {
        if self.spans.is_empty() {
            return 0;
        }
        let sum: i32 = self.spans.iter().map(TextSpan::y_center).sum();
        sum / i32::try_from(self.spans.len()).unwrap_or(1)
    }
}

#[derive(Debug, Clone, Default)]
struct ColumnBands {
    date: Option<(i32, i32)>,
    description: Option<(i32, i32)>,
    debit: Option<(i32, i32)>,
    credit: Option<(i32, i32)>,
    amount: Option<(i32, i32)>,
    balance: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Default)]
struct RowCells {
    date: String,
    description: String,
    counterparty: String,
    debit: String,
    credit: String,
    amount: String,
    balance: String,
}

impl RowCells {
    fn amount_text(&self) -> String {
        if !self.amount.trim().is_empty() {
            self.amount.clone()
        } else if !self.debit.trim().is_empty() {
            self.debit.clone()
        } else {
            self.credit.clone()
        }
    }

    fn direction_hint(&self) -> Option<String> {
        if !self.debit.trim().is_empty() && self.credit.trim().is_empty() {
            Some("outflow".into())
        } else if !self.credit.trim().is_empty() && self.debit.trim().is_empty() {
            Some("inflow".into())
        } else {
            None
        }
    }
}

fn cluster_rows(spans: &[TextSpan]) -> Vec<PhysicalRow> {
    let mut heights: Vec<i32> = spans.iter().map(|s| s.font_height_cp.max(1)).collect();
    heights.sort_unstable();
    let h_med = heights[heights.len() / 2];
    let y_tol = h_med.saturating_mul(45) / 100;

    let mut ordered = spans.to_vec();
    // PDF user space is bottom-up; emit rows top-to-bottom for reading order.
    ordered.sort_by(|a, b| {
        a.page_index
            .cmp(&b.page_index)
            .then(b.y_center().cmp(&a.y_center()))
            .then(a.x0_cp.cmp(&b.x0_cp))
    });

    let mut rows: Vec<PhysicalRow> = Vec::new();
    for span in ordered {
        if let Some(current) = rows.last_mut() {
            if current.page_index == span.page_index
                && (span.y_center() - current.y_center()).abs() <= y_tol
            {
                current.spans.push(span);
                current.spans.sort_by_key(|s| s.x0_cp);
                continue;
            }
        }
        rows.push(PhysicalRow {
            page_index: span.page_index,
            spans: vec![span],
        });
    }
    rows
}

fn find_header_row(rows: &[PhysicalRow]) -> Option<usize> {
    rows.iter()
        .take(HEADER_SCAN_ROWS)
        .position(|row| header_hits(row) >= 3)
}

fn is_header_row(row: &PhysicalRow) -> bool {
    header_hits(row) >= 3
}

fn header_hits(row: &PhysicalRow) -> u8 {
    let text = row.text();
    let lower = text.to_ascii_lowercase();
    let mut hits = 0;
    if text.contains("日期") || lower.contains("date") {
        hits += 1;
    }
    if text.contains("摘要")
        || text.contains("交易对手")
        || lower.contains("description")
        || text.contains("说明")
    {
        hits += 1;
    }
    if text.contains("收入") || text.contains('贷') || lower.contains("credit") {
        hits += 1;
    }
    if text.contains("支出") || text.contains('借') || lower.contains("debit") {
        hits += 1;
    }
    if text.contains("金额") || lower.contains("amount") {
        hits += 1;
    }
    if text.contains("余额") || lower.contains("balance") {
        hits += 1;
    }
    hits
}

fn infer_columns(header: &PhysicalRow, data_rows: &[PhysicalRow]) -> ColumnBands {
    let mut bands = ColumnBands::default();
    let mut labeled: Vec<(i32, i32, ColumnKind)> = Vec::new();
    for span in &header.spans {
        if let Some(kind) = classify_header_span(&span.text) {
            labeled.push((span.x0_cp, span.x1_cp, kind));
        }
    }
    labeled.sort_by_key(|item| item.0);
    for (idx, (x0, x1, kind)) in labeled.iter().enumerate() {
        let left = if idx == 0 {
            i32::MIN / 4
        } else {
            (labeled[idx - 1].1 + *x0) / 2
        };
        let right = if idx + 1 == labeled.len() {
            i32::MAX / 4
        } else {
            (*x1 + labeled[idx + 1].0) / 2
        };
        let band = Some((left, right));
        match kind {
            ColumnKind::Date => bands.date = band,
            ColumnKind::Description => bands.description = band,
            ColumnKind::Debit => bands.debit = band,
            ColumnKind::Credit => bands.credit = band,
            ColumnKind::Amount => bands.amount = band,
            ColumnKind::Balance => bands.balance = band,
        }
    }
    refine_bands_from_data(&mut bands, data_rows);
    bands
}

#[derive(Clone, Copy)]
enum ColumnKind {
    Date,
    Description,
    Debit,
    Credit,
    Amount,
    Balance,
}

fn classify_header_span(text: &str) -> Option<ColumnKind> {
    let lower = text.to_ascii_lowercase();
    if text.contains("日期") || lower.contains("date") {
        Some(ColumnKind::Date)
    } else if text.contains("余额") || lower.contains("balance") {
        Some(ColumnKind::Balance)
    } else if text.contains("收入") || text.contains('贷') || lower.contains("credit") {
        Some(ColumnKind::Credit)
    } else if text.contains("支出") || text.contains('借') || lower.contains("debit") {
        Some(ColumnKind::Debit)
    } else if text.contains("金额") || lower.contains("amount") {
        Some(ColumnKind::Amount)
    } else if text.contains("摘要")
        || text.contains("交易对手")
        || lower.contains("description")
        || text.contains("说明")
    {
        Some(ColumnKind::Description)
    } else {
        None
    }
}

fn refine_bands_from_data(bands: &mut ColumnBands, data_rows: &[PhysicalRow]) {
    let _ = (bands, data_rows);
}

fn assign_cells(row: &PhysicalRow, columns: &ColumnBands) -> RowCells {
    let mut cells = RowCells::default();
    for span in &row.spans {
        let mid = span.x_mid();
        if in_band(mid, columns.date) {
            push_cell(&mut cells.date, &span.text);
        } else if in_band(mid, columns.balance) {
            push_cell(&mut cells.balance, &span.text);
        } else if in_band(mid, columns.debit) {
            push_cell(&mut cells.debit, &span.text);
        } else if in_band(mid, columns.credit) {
            push_cell(&mut cells.credit, &span.text);
        } else if in_band(mid, columns.amount) {
            push_cell(&mut cells.amount, &span.text);
        } else if in_band(mid, columns.description) || columns.description.is_none() {
            push_cell(&mut cells.description, &span.text);
        }
    }
    cells
}

fn in_band(x: i32, band: Option<(i32, i32)>) -> bool {
    band.map(|(l, r)| x >= l && x < r).unwrap_or(false)
}

fn push_cell(dst: &mut String, text: &str) {
    if !dst.is_empty() {
        dst.push(' ');
    }
    dst.push_str(text);
}

fn is_wrapped_continuation(cells: &RowCells) -> bool {
    cells.date.trim().is_empty()
        && cells.amount_text().trim().is_empty()
        && cells.balance.trim().is_empty()
        && !cells.description.trim().is_empty()
}

fn is_summary_row(row: &PhysicalRow) -> bool {
    let text = row.text();
    let lower = text.to_ascii_lowercase();
    text.contains("本页小计")
        || text.contains("合计")
        || text.contains("总计")
        || lower.contains("total")
        || text.contains("小计")
}

fn extract_balances_from_preamble(rows: &[PhysicalRow], draft: &mut ExtractedStatementDraft) {
    for row in rows {
        let text = row.text();
        if let Some(value) = capture_after(&text, &["期初余额", "Opening Balance", "opening"]) {
            draft.opening_balance_raw = Some(value);
        }
        if let Some(value) = capture_after(&text, &["期末余额", "Closing Balance", "closing"]) {
            draft.closing_balance_raw = Some(value);
        }
    }
}

fn capture_after(text: &str, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(idx) = text.find(key) {
            let rest = text[idx + key.len()..].trim();
            let token = rest
                .split_whitespace()
                .find(|t| t.chars().any(|c| c.is_ascii_digit()))?;
            return Some(token.trim_matches(|c| c == ':' || c == '：').to_string());
        }
    }
    None
}

fn infer_opening_from_first_row(draft: &mut ExtractedStatementDraft) {
    let Some(first) = draft.rows.first() else {
        return;
    };
    let Some(balance_raw) = first.raw_printed_balance.as_ref() else {
        return;
    };
    let Ok(printed) = crate::money::parse_money_total(balance_raw, draft.detected_currency) else {
        return;
    };
    let Ok((amount, hint)) =
        crate::money::parse_money_minor(&first.raw_amount, draft.detected_currency)
    else {
        return;
    };
    let dir = crate::csv::direction_from_hint(first.raw_direction_hint.as_deref())
        .or(hint)
        .unwrap_or(bill_domain::CashflowDirection::Outflow);
    let opening = printed
        .amount_minor
        .saturating_sub(amount.signed_delta(dir));
    draft.opening_balance_raw = Some(format_minor_plain(opening, draft.detected_currency));
}

fn format_minor_plain(amount_minor: i128, currency: CurrencyCode) -> String {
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

fn row_anchor(row: &PhysicalRow, geoms: &[PdfPageGeom]) -> SourceAnchor {
    let (x0, y0, x1, y1) = union_box(&row.spans);
    SourceAnchor::PdfImageBox {
        page_index: row.page_index,
        bbox_norm: normalize_bbox(row.page_index, x0, y0, x1, y1, geoms),
    }
}

fn union_anchor(existing: &SourceAnchor, row: &PhysicalRow, geoms: &[PdfPageGeom]) -> SourceAnchor {
    let next = row_anchor(row, geoms);
    match (existing, next) {
        (
            SourceAnchor::PdfImageBox {
                page_index,
                bbox_norm: a,
            },
            SourceAnchor::PdfImageBox {
                page_index: p2,
                bbox_norm: b,
            },
        ) if *page_index == p2 => SourceAnchor::PdfImageBox {
            page_index: *page_index,
            bbox_norm: [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ],
        },
        (_, other) => other,
    }
}

fn union_box(spans: &[TextSpan]) -> (i32, i32, i32, i32) {
    let mut x0 = i32::MAX;
    let mut y0 = i32::MAX;
    let mut x1 = i32::MIN;
    let mut y1 = i32::MIN;
    for span in spans {
        x0 = x0.min(span.x0_cp);
        y0 = y0.min(span.y0_cp);
        x1 = x1.max(span.x1_cp);
        y1 = y1.max(span.y1_cp);
    }
    (x0, y0, x1, y1)
}

fn normalize_bbox(
    page_index: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    geoms: &[PdfPageGeom],
) -> [u16; 4] {
    let geom = geoms.iter().find(|g| g.page_index == page_index);
    let width = geom.map(|g| g.width_cp).unwrap_or(59_500).max(1);
    let height = geom.map(|g| g.height_cp).unwrap_or(84_200).max(1);
    // PDF origin is bottom-left; SourceAnchor uses top-left 0..=10000.
    let nx0 = scale_norm(x0, width);
    let nx1 = scale_norm(x1, width);
    let top = height.saturating_sub(y1);
    let bot = height.saturating_sub(y0);
    let ny0 = scale_norm(top, height);
    let ny1 = scale_norm(bot, height);
    [nx0.min(nx1), ny0.min(ny1), nx0.max(nx1), ny0.max(ny1)]
}

fn scale_norm(value: i32, full: i32) -> u16 {
    let clamped = value.clamp(0, full);
    let scaled = i64::from(clamped).saturating_mul(10_000) / i64::from(full);
    u16::try_from(scaled.clamp(0, 10_000)).unwrap_or(10_000)
}

fn nonempty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
