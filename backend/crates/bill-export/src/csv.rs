/// CSV formula-injection neutralization plus RFC 4180 quoting.
///
/// After stripping leading whitespace, a first character in `= + - @ \t \r`
/// is prefixed with a single quote so spreadsheet apps cannot execute formulas.
pub(crate) fn neutralize_formula(value: &str) -> String {
    let trimmed = value.trim_start();
    let dangerous = trimmed
        .chars()
        .next()
        .is_some_and(|ch| matches!(ch, '=' | '+' | '-' | '@' | '\t' | '\r'));
    if dangerous {
        format!("'{value}")
    } else {
        value.to_string()
    }
}

pub(crate) fn csv_escape(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        if ch == '"' {
            out.push('"');
        }
        out.push(ch);
    }
    out.push('"');
    out
}

/// Neutralize a text cell, then RFC 4180 quote it.
pub(crate) fn csv_text_cell(value: &str) -> String {
    csv_escape(&neutralize_formula(value))
}

/// Numeric / identifier cells are quoted but never formula-prefixed.
pub(crate) fn csv_raw_cell(value: &str) -> String {
    csv_escape(value)
}

pub(crate) fn csv_row(cells: &[String]) -> String {
    cells.join(",")
}
