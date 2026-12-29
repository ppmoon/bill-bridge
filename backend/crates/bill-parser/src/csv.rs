use bill_domain::{CashflowDirection, CurrencyCode, SourceAnchor};

use crate::dates::parse_statement_date;
use crate::draft::{ExtractedRawRow, ExtractedStatementDraft};
use crate::error::ParseError;
use crate::money::parse_money_minor;

/// Built-in CSV dialect, or generic column mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsvDialect {
    Wechat,
    Alipay,
    BankGeneric,
}

/// How a signed amount or dedicated direction column maps onto [`CashflowDirection`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectionConvention {
    /// Negative / `支出` / debit column is outflow.
    SignedOrLabel,
    /// Debit column is outflow, credit column is inflow.
    DebitCredit,
}

/// Generic CSV column mapper used when no WeChat/Alipay template matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvColumnMap {
    pub date: usize,
    pub description: Option<usize>,
    pub merchant: Option<usize>,
    pub amount: Option<usize>,
    pub debit: Option<usize>,
    pub credit: Option<usize>,
    pub balance: Option<usize>,
    pub direction: Option<usize>,
    pub convention: DirectionConvention,
    pub currency: CurrencyCode,
}

/// Decode UTF-8 / UTF-8 BOM / GB18030 CSV bytes, then parse.
pub fn parse_csv_bytes(
    bytes: &[u8],
    dialect: Option<CsvDialect>,
) -> Result<ExtractedStatementDraft, ParseError> {
    let text = decode_csv_bytes(bytes)?;
    parse_csv(&text, dialect)
}

pub fn parse_csv(
    text: &str,
    dialect: Option<CsvDialect>,
) -> Result<ExtractedStatementDraft, ParseError> {
    let records = parse_rfc4180(text)?;
    let dialect = dialect.unwrap_or_else(|| detect_dialect(&records));
    match dialect {
        CsvDialect::Wechat => parse_wechat(&records),
        CsvDialect::Alipay => parse_alipay(&records),
        CsvDialect::BankGeneric => parse_bank_generic(&records),
    }
}

pub fn parse_generic_csv(
    text: &str,
    map: &CsvColumnMap,
) -> Result<ExtractedStatementDraft, ParseError> {
    let records = parse_rfc4180(text)?;
    let header_idx = find_generic_header(&records, map).unwrap_or(0);
    materialize_mapped_rows(&records, header_idx, map, None)
}

pub fn decode_csv_bytes(bytes: &[u8]) -> Result<String, ParseError> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return std::str::from_utf8(&bytes[3..])
            .map(str::to_string)
            .map_err(|_| ParseError::UnsupportedEncoding);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok(text.to_string());
    }
    let (decoded, _, had_errors) = encoding_rs::GB18030.decode(bytes);
    if had_errors {
        return Err(ParseError::UnsupportedEncoding);
    }
    Ok(decoded.into_owned())
}

fn detect_dialect(records: &[Vec<String>]) -> CsvDialect {
    for record in records.iter().take(40) {
        let joined = normalize_header_row(record);
        if is_wechat_header(&joined) {
            return CsvDialect::Wechat;
        }
        if is_alipay_header(&joined) {
            return CsvDialect::Alipay;
        }
    }
    CsvDialect::BankGeneric
}

fn parse_wechat(records: &[Vec<String>]) -> Result<ExtractedStatementDraft, ParseError> {
    let header_idx = records
        .iter()
        .position(|r| is_wechat_header(&normalize_header_row(r)))
        .ok_or(ParseError::CsvHeaderNotFound)?;
    let header = &records[header_idx];
    let cols = WechatCols::from_header(header)?;
    let mut draft = ExtractedStatementDraft::empty(CurrencyCode::CNY);
    draft.detected_institution = Some("微信支付".into());
    draft.has_printed_balance_column = false;

    for (offset, record) in records.iter().enumerate().skip(header_idx + 1) {
        if is_footer_record(record) {
            break;
        }
        if record.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let date = cell(record, cols.time);
        if parse_statement_date(date).is_err() {
            continue;
        }
        let direction_raw = cell(record, cols.direction).trim();
        let status = cell(record, cols.status);
        let amount_raw = cell(record, cols.amount);
        let exclude = should_exclude_wallet_row(direction_raw, status);
        let mut warnings = Vec::new();
        if parse_money_minor(amount_raw, CurrencyCode::CNY).is_err() {
            warnings.push(format!("unparsed amount: {amount_raw}"));
        }
        draft.rows.push(ExtractedRawRow {
            temp_index: u32::try_from(draft.rows.len()).unwrap_or(u32::MAX),
            raw_date: date.to_string(),
            raw_counterparty: cell(record, cols.counterparty).to_string(),
            raw_description: join_desc(cell(record, cols.kind), cell(record, cols.goods)),
            raw_amount: amount_raw.to_string(),
            raw_direction_hint: Some(direction_raw.to_string()),
            raw_printed_balance: None,
            raw_external_ref_id: nonempty(cell(record, cols.tx_id)),
            source_anchor: csv_anchor(offset + 1, record),
            parse_warnings: warnings,
            exclude_from_totals: exclude,
            notes: if exclude {
                format!("wallet status excluded: {status} / {direction_raw}")
            } else {
                String::new()
            },
        });
    }
    if draft.rows.is_empty() {
        return Err(ParseError::NoTransactionRows);
    }
    Ok(draft)
}

fn parse_alipay(records: &[Vec<String>]) -> Result<ExtractedStatementDraft, ParseError> {
    let header_idx = records
        .iter()
        .position(|r| is_alipay_header(&normalize_header_row(r)))
        .ok_or(ParseError::CsvHeaderNotFound)?;
    let header = &records[header_idx];
    let cols = AlipayCols::from_header(header)?;
    let mut draft = ExtractedStatementDraft::empty(CurrencyCode::CNY);
    draft.detected_institution = Some("支付宝".into());
    draft.has_printed_balance_column = false;

    for (offset, record) in records.iter().enumerate().skip(header_idx + 1) {
        if is_footer_record(record) {
            break;
        }
        if record.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let date = cell(record, cols.time);
        if parse_statement_date(date).is_err() {
            continue;
        }
        let direction_raw = cell(record, cols.direction).trim();
        let status = cell(record, cols.status);
        let amount_raw = cell(record, cols.amount);
        let exclude = should_exclude_wallet_row(direction_raw, status);
        draft.rows.push(ExtractedRawRow {
            temp_index: u32::try_from(draft.rows.len()).unwrap_or(u32::MAX),
            raw_date: date.to_string(),
            raw_counterparty: cell(record, cols.counterparty).to_string(),
            raw_description: join_desc(cell(record, cols.kind), cell(record, cols.goods)),
            raw_amount: amount_raw.to_string(),
            raw_direction_hint: Some(direction_raw.to_string()),
            raw_printed_balance: None,
            raw_external_ref_id: nonempty(cell(record, cols.tx_id)),
            source_anchor: csv_anchor(offset + 1, record),
            parse_warnings: Vec::new(),
            exclude_from_totals: exclude,
            notes: if exclude {
                format!("wallet status excluded: {status} / {direction_raw}")
            } else {
                String::new()
            },
        });
    }
    if draft.rows.is_empty() {
        return Err(ParseError::NoTransactionRows);
    }
    Ok(draft)
}

fn parse_bank_generic(records: &[Vec<String>]) -> Result<ExtractedStatementDraft, ParseError> {
    let header_idx = records
        .iter()
        .position(|r| generic_header_score(r) >= 2)
        .ok_or(ParseError::CsvHeaderNotFound)?;
    let map = infer_generic_map(&records[header_idx])?;
    materialize_mapped_rows(records, header_idx, &map, Some("bank"))
}

fn materialize_mapped_rows(
    records: &[Vec<String>],
    header_idx: usize,
    map: &CsvColumnMap,
    institution: Option<&str>,
) -> Result<ExtractedStatementDraft, ParseError> {
    let mut draft = ExtractedStatementDraft::empty(map.currency);
    draft.detected_institution = institution.map(str::to_string);
    draft.has_printed_balance_column = map.balance.is_some();

    for (offset, record) in records.iter().enumerate().skip(header_idx + 1) {
        if is_footer_record(record) {
            break;
        }
        if record.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let date = cell(record, map.date);
        if parse_statement_date(date).is_err() {
            continue;
        }
        let (amount_raw, dir_hint) = mapped_amount_and_direction(record, map);
        let balance = map.balance.map(|i| cell(record, i).to_string());
        if let Some(bal) = balance.as_ref() {
            if !bal.trim().is_empty() {
                draft.closing_balance_raw = Some(bal.clone());
            }
        }
        draft.rows.push(ExtractedRawRow {
            temp_index: u32::try_from(draft.rows.len()).unwrap_or(u32::MAX),
            raw_date: date.to_string(),
            raw_counterparty: map
                .merchant
                .map(|i| cell(record, i).to_string())
                .unwrap_or_default(),
            raw_description: map
                .description
                .map(|i| cell(record, i).to_string())
                .unwrap_or_default(),
            raw_amount: amount_raw,
            raw_direction_hint: dir_hint,
            raw_printed_balance: balance.filter(|s| !s.trim().is_empty()),
            raw_external_ref_id: None,
            source_anchor: csv_anchor(offset + 1, record),
            parse_warnings: Vec::new(),
            exclude_from_totals: false,
            notes: String::new(),
        });
    }
    if draft.rows.is_empty() {
        return Err(ParseError::NoTransactionRows);
    }
    if !draft.has_printed_balance_column {
        draft.opening_balance_raw = None;
        draft.closing_balance_raw = None;
    }
    Ok(draft)
}

fn mapped_amount_and_direction(record: &[String], map: &CsvColumnMap) -> (String, Option<String>) {
    if let (Some(debit_i), Some(credit_i)) = (map.debit, map.credit) {
        let debit = cell(record, debit_i).trim();
        let credit = cell(record, credit_i).trim();
        if !debit.is_empty() && debit != "0" && debit != "0.00" {
            return (debit.to_string(), Some("outflow".into()));
        }
        if !credit.is_empty() {
            return (credit.to_string(), Some("inflow".into()));
        }
    }
    let amount = map
        .amount
        .map(|i| cell(record, i).to_string())
        .unwrap_or_default();
    let dir = map.direction.map(|i| cell(record, i).to_string());
    (amount, dir)
}

fn infer_generic_map(header: &[String]) -> Result<CsvColumnMap, ParseError> {
    let mut date = None;
    let mut description = None;
    let mut merchant = None;
    let mut amount = None;
    let mut debit = None;
    let mut credit = None;
    let mut balance = None;
    let mut direction = None;
    for (idx, col) in header.iter().enumerate() {
        let key = normalize_header_cell(col);
        if date.is_none() && is_date_header(&key) {
            date = Some(idx);
        } else if description.is_none() && is_desc_header(&key) {
            description = Some(idx);
        } else if merchant.is_none() && is_merchant_header(&key) {
            merchant = Some(idx);
        } else if debit.is_none() && is_debit_header(&key) {
            debit = Some(idx);
        } else if credit.is_none() && is_credit_header(&key) {
            credit = Some(idx);
        } else if amount.is_none() && is_amount_header(&key) {
            amount = Some(idx);
        } else if balance.is_none() && is_balance_header(&key) {
            balance = Some(idx);
        } else if direction.is_none() && is_direction_header(&key) {
            direction = Some(idx);
        }
    }
    let date = date.ok_or(ParseError::CsvHeaderNotFound)?;
    if amount.is_none() && (debit.is_none() || credit.is_none()) {
        return Err(ParseError::CsvHeaderNotFound);
    }
    Ok(CsvColumnMap {
        date,
        description,
        merchant,
        amount,
        debit,
        credit,
        balance,
        direction,
        convention: if debit.is_some() && credit.is_some() {
            DirectionConvention::DebitCredit
        } else {
            DirectionConvention::SignedOrLabel
        },
        currency: CurrencyCode::CNY,
    })
}

fn find_generic_header(records: &[Vec<String>], map: &CsvColumnMap) -> Option<usize> {
    records.iter().position(|r| r.len() > map.date)
}

struct WechatCols {
    time: usize,
    kind: usize,
    counterparty: usize,
    goods: usize,
    direction: usize,
    amount: usize,
    status: usize,
    tx_id: usize,
}

impl WechatCols {
    fn from_header(header: &[String]) -> Result<Self, ParseError> {
        Ok(Self {
            time: find_col(header, &["交易时间"])?,
            kind: find_col(header, &["交易类型"]).unwrap_or(1),
            counterparty: find_col(header, &["交易对方"])?,
            goods: find_col(header, &["商品"]).unwrap_or(3),
            direction: find_col(header, &["收/支"])?,
            amount: find_col(header, &["金额(元)", "金额"])?,
            status: find_col(header, &["当前状态"]).unwrap_or(usize::MAX),
            tx_id: find_col(header, &["交易单号"]).unwrap_or(usize::MAX),
        })
    }
}

struct AlipayCols {
    time: usize,
    kind: usize,
    counterparty: usize,
    goods: usize,
    direction: usize,
    amount: usize,
    status: usize,
    tx_id: usize,
}

impl AlipayCols {
    fn from_header(header: &[String]) -> Result<Self, ParseError> {
        Ok(Self {
            time: find_col(header, &["交易时间"])?,
            kind: find_col(header, &["交易分类"]).unwrap_or(1),
            counterparty: find_col(header, &["交易对方"])?,
            goods: find_col(header, &["商品说明", "商品"]).unwrap_or(4),
            direction: find_col(header, &["收/支"])?,
            amount: find_col(header, &["金额"])?,
            status: find_col(header, &["交易状态"]).unwrap_or(usize::MAX),
            tx_id: find_col(header, &["交易订单号", "交易号"]).unwrap_or(usize::MAX),
        })
    }
}

fn find_col(header: &[String], names: &[&str]) -> Result<usize, ParseError> {
    header
        .iter()
        .position(|c| {
            let n = normalize_header_cell(c);
            names.iter().any(|name| n.contains(name))
        })
        .ok_or(ParseError::CsvHeaderNotFound)
}

fn is_wechat_header(joined: &str) -> bool {
    joined.contains("交易时间")
        && joined.contains("交易类型")
        && joined.contains("交易对方")
        && joined.contains("收/支")
        && (joined.contains("金额(元)") || joined.contains("金额"))
}

fn is_alipay_header(joined: &str) -> bool {
    joined.contains("交易时间")
        && joined.contains("交易分类")
        && joined.contains("交易对方")
        && joined.contains("收/支")
        && joined.contains("金额")
}

fn generic_header_score(record: &[String]) -> u8 {
    let joined = normalize_header_row(record);
    let mut score = 0;
    if is_date_header(&joined) {
        score += 1;
    }
    if is_amount_header(&joined) || (is_debit_header(&joined) && is_credit_header(&joined)) {
        score += 1;
    }
    if is_desc_header(&joined) || is_merchant_header(&joined) {
        score += 1;
    }
    score
}

fn is_date_header(key: &str) -> bool {
    key.contains("日期") || key.contains("时间") || key.to_ascii_lowercase().contains("date")
}

fn is_desc_header(key: &str) -> bool {
    key.contains("摘要")
        || key.contains("说明")
        || key.to_ascii_lowercase().contains("description")
        || key.to_ascii_lowercase().contains("memo")
}

fn is_merchant_header(key: &str) -> bool {
    key.contains("交易对手")
        || key.contains("对方")
        || key.contains("商户")
        || key.to_ascii_lowercase().contains("merchant")
        || key.to_ascii_lowercase().contains("payee")
}

fn is_amount_header(key: &str) -> bool {
    (key.contains("金额") || key.to_ascii_lowercase().contains("amount")) && !is_balance_header(key)
}

fn is_debit_header(key: &str) -> bool {
    key.contains("支出") || key.contains("借方") || key.to_ascii_lowercase().contains("debit")
}

fn is_credit_header(key: &str) -> bool {
    key.contains("收入") || key.contains("贷方") || key.to_ascii_lowercase().contains("credit")
}

fn is_balance_header(key: &str) -> bool {
    key.contains("余额") || key.to_ascii_lowercase().contains("balance")
}

fn is_direction_header(key: &str) -> bool {
    key.contains("收/支") || key.contains("借贷") || key.to_ascii_lowercase().contains("direction")
}

fn is_footer_record(record: &[String]) -> bool {
    let first = record.first().map(|s| s.trim()).unwrap_or("");
    if first.starts_with("---") || first.contains("------") {
        return true;
    }
    let joined = record.join("");
    if joined.contains("合计") || joined.contains("总计") {
        return true;
    }
    if first.starts_with('共') && first.contains('笔') {
        return true;
    }
    let compact: String = first.chars().filter(|c| !c.is_whitespace()).collect();
    compact.starts_with('共') && compact.contains('笔')
}

fn should_exclude_wallet_row(direction: &str, status: &str) -> bool {
    direction.contains("不计收支")
        || status.contains("交易关闭")
        || status.contains("退款失败")
        || status.contains("已关闭")
}

pub fn direction_from_hint(hint: Option<&str>) -> Option<CashflowDirection> {
    let raw = hint?.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    if raw.contains("收入")
        || raw.contains('入')
        || lower.contains("inflow")
        || lower.contains("credit")
        || raw.contains('贷')
        || raw == "+"
    {
        return Some(CashflowDirection::Inflow);
    }
    if raw.contains("支出")
        || raw.contains('出')
        || lower.contains("outflow")
        || lower.contains("debit")
        || raw.contains('借')
        || raw == "-"
    {
        return Some(CashflowDirection::Outflow);
    }
    None
}

fn csv_anchor(line_number: usize, record: &[String]) -> SourceAnchor {
    let preview: String = record.join(",").chars().take(120).collect();
    SourceAnchor::CsvLineRef {
        line_number: u32::try_from(line_number).unwrap_or(u32::MAX).max(1),
        sanitized_preview: preview,
    }
}

fn cell(record: &[String], idx: usize) -> &str {
    record.get(idx).map(String::as_str).unwrap_or("")
}

fn nonempty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "/" {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn join_desc(kind: &str, goods: &str) -> String {
    match (kind.trim(), goods.trim()) {
        ("", g) => g.to_string(),
        (k, "") => k.to_string(),
        (k, g) if k == g => k.to_string(),
        (k, g) => format!("{k} {g}"),
    }
}

fn normalize_header_row(record: &[String]) -> String {
    record
        .iter()
        .map(|c| normalize_header_cell(c))
        .collect::<Vec<_>>()
        .join(",")
}

fn normalize_header_cell(cell: &str) -> String {
    cell.trim()
        .trim_matches('\u{feff}')
        .replace([' ', '\t'], "")
}

/// RFC 4180 parser that keeps quoted newlines inside fields.
pub fn parse_rfc4180(input: &str) -> Result<Vec<Vec<String>>, ParseError> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut chars = input.chars().peekable();
    let mut in_quotes = false;
    let mut saw_any = false;

    while let Some(ch) = chars.next() {
        saw_any = true;
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' => in_quotes = true,
            ',' => {
                record.push(std::mem::take(&mut field));
            }
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            _ => field.push(ch),
        }
    }
    if in_quotes {
        return Err(ParseError::MalformedCsv);
    }
    if saw_any && (!field.is_empty() || !record.is_empty()) {
        record.push(field);
        records.push(record);
    }
    Ok(records)
}
