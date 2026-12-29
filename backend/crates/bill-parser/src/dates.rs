use bill_domain::LocalDate;

use crate::error::ParseError;

/// Parse statement dates: `YYYY-MM-DD`, slash/dot variants, Chinese civil dates, and datetimes.
pub fn parse_statement_date(raw: &str) -> Result<LocalDate, ParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ParseError::InvalidDate);
    }

    if let Ok(date) = LocalDate::parse(trimmed) {
        return Ok(date);
    }

    if trimmed.len() >= 10 && trimmed.is_char_boundary(10) {
        let prefix = &trimmed[..10];
        if let Ok(date) = LocalDate::parse(prefix) {
            return Ok(date);
        }
        if prefix.as_bytes().get(4) == Some(&b'/') || prefix.as_bytes().get(4) == Some(&b'.') {
            let iso = format!("{}-{}-{}", &prefix[0..4], &prefix[5..7], &prefix[8..10]);
            if let Ok(date) = LocalDate::parse(&iso) {
                return Ok(date);
            }
        }
    }

    if let Some(date) = parse_chinese_civil(trimmed) {
        return Ok(date);
    }

    if trimmed.len() >= 8 && trimmed.as_bytes()[..8].iter().all(u8::is_ascii_digit) {
        let iso = format!("{}-{}-{}", &trimmed[0..4], &trimmed[4..6], &trimmed[6..8]);
        if let Ok(date) = LocalDate::parse(&iso) {
            return Ok(date);
        }
    }

    Err(ParseError::InvalidDate)
}

fn parse_chinese_civil(raw: &str) -> Option<LocalDate> {
    let year_end = raw.find('年')?;
    let month_end = raw.find('月')?;
    if month_end <= year_end {
        return None;
    }
    let year = raw[..year_end].trim();
    let month = raw[year_end + '年'.len_utf8()..month_end].trim();
    let rest = &raw[month_end + '月'.len_utf8()..];
    let day = rest.split('日').next().unwrap_or(rest).trim();
    if year.len() != 4 || !year.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let month_n: u8 = month.parse().ok()?;
    let day_n: u8 = day.parse().ok()?;
    let iso = format!("{year}-{month_n:02}-{day_n:02}");
    LocalDate::parse(&iso).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_iso_slash_chinese_and_datetime() {
        assert_eq!(
            parse_statement_date("2026-01-15").unwrap().as_str(),
            "2026-01-15"
        );
        assert_eq!(
            parse_statement_date("2026/01/15").unwrap().as_str(),
            "2026-01-15"
        );
        assert_eq!(
            parse_statement_date("2026年1月5日").unwrap().as_str(),
            "2026-01-05"
        );
        assert_eq!(
            parse_statement_date("2026-01-15 12:34:56")
                .unwrap()
                .as_str(),
            "2026-01-15"
        );
        assert!(parse_statement_date("2026-02-29").is_err());
    }
}
