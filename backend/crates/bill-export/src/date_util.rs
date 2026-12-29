use bill_domain::LocalDate;

use crate::error::ExportError;

/// Next civil day after `date`, used for Beancount `balance` assertions.
pub(crate) fn next_civil_date(date: &LocalDate) -> Result<LocalDate, ExportError> {
    let mut year = date.year();
    let mut month = date.month();
    let mut day = date.day().saturating_add(1);
    let dim = days_in_month(year, month);
    if day > dim {
        day = 1;
        month = month.saturating_add(1);
        if month > 12 {
            month = 1;
            year = year.saturating_add(1);
        }
    }
    let iso = format!("{year:04}-{month:02}-{day:02}");
    LocalDate::parse(&iso).map_err(|_| ExportError::InvalidDate)
}

fn days_in_month(year: i32, month: u8) -> u8 {
    let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    }
}
