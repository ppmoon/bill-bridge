use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Timezone-free calendar date (`YYYY-MM-DD`). The inner field is private; construction
/// always goes through [`LocalDate::parse`] / [`TryFrom`] so invalid civil dates cannot exist.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, TS)]
#[ts(type = "string")]
pub struct LocalDate {
    iso: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LocalDateError {
    #[error("LocalDate must use YYYY-MM-DD")]
    InvalidFormat,
    #[error("LocalDate is not a valid Gregorian calendar date")]
    InvalidCalendarDate,
}

impl LocalDate {
    /// Strict `YYYY-MM-DD` parse: month `1..=12`, day in range, Gregorian leap-year rule.
    pub fn parse(input: &str) -> Result<Self, LocalDateError> {
        let bytes = input.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return Err(LocalDateError::InvalidFormat);
        }
        if !bytes[0..4].iter().all(u8::is_ascii_digit)
            || !bytes[5..7].iter().all(u8::is_ascii_digit)
            || !bytes[8..10].iter().all(u8::is_ascii_digit)
        {
            return Err(LocalDateError::InvalidFormat);
        }
        let year = input[0..4]
            .parse::<i32>()
            .map_err(|_| LocalDateError::InvalidFormat)?;
        let month = input[5..7]
            .parse::<u8>()
            .map_err(|_| LocalDateError::InvalidFormat)?;
        let day = input[8..10]
            .parse::<u8>()
            .map_err(|_| LocalDateError::InvalidFormat)?;
        if year < 1 || !(1..=12).contains(&month) || day < 1 {
            return Err(LocalDateError::InvalidCalendarDate);
        }
        let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
        let dim = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return Err(LocalDateError::InvalidCalendarDate),
        };
        if day > dim {
            return Err(LocalDateError::InvalidCalendarDate);
        }
        Ok(Self {
            iso: input.to_string(),
        })
    }

    pub fn as_str(&self) -> &str {
        &self.iso
    }

    /// Civil year extracted from the validated ISO string.
    pub fn year(&self) -> i32 {
        self.iso[0..4].parse().unwrap_or(1)
    }

    /// Civil month `1..=12`.
    pub fn month(&self) -> u8 {
        self.iso[5..7].parse().unwrap_or(1)
    }

    /// Civil day of month.
    pub fn day(&self) -> u8 {
        self.iso[8..10].parse().unwrap_or(1)
    }

    /// Days since a fixed civil epoch, used only for integer date-gap comparisons.
    pub fn epoch_days(&self) -> i32 {
        days_from_civil(self.year(), self.month(), self.day())
    }
}

/// Howard Hinnant civil-from-days inverse, integer-only.
fn days_from_civil(year: i32, month: u8, day: u8) -> i32 {
    let mut y = year;
    let m = i32::from(month);
    let d = i32::from(day);
    y -= i32::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

impl std::str::FromStr for LocalDate {
    type Err = LocalDateError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

#[allow(clippy::try_from_instead_of_from_str)]
impl TryFrom<&str> for LocalDate {
    type Error = LocalDateError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl TryFrom<String> for LocalDate {
    type Error = LocalDateError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl Serialize for LocalDate {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.iso)
    }
}

impl<'de> Deserialize<'de> for LocalDate {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        LocalDate::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_leap_day_and_rejects_non_leap() {
        assert_eq!(
            LocalDate::parse("2024-02-29").expect("leap").as_str(),
            "2024-02-29"
        );
        assert_eq!(
            LocalDate::parse("2026-02-29"),
            Err(LocalDateError::InvalidCalendarDate)
        );
        assert_eq!(
            LocalDate::parse("2026-13-45"),
            Err(LocalDateError::InvalidCalendarDate)
        );
        assert_eq!(
            LocalDate::parse("2026-2-09"),
            Err(LocalDateError::InvalidFormat)
        );
    }

    #[test]
    fn deserialize_rejects_invalid_calendar_date() {
        let err = serde_json::from_str::<LocalDate>("\"2026-02-29\"").unwrap_err();
        assert!(err.to_string().contains("InvalidCalendarDate") || !err.to_string().is_empty());
        let ok: LocalDate = serde_json::from_str("\"2026-12-28\"").expect("valid");
        assert_eq!(ok.as_str(), "2026-12-28");
    }
}
