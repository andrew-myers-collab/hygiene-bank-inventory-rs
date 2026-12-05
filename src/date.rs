//! Calendar dates without a time of day. A day is the smallest unit.

use std::time::{SystemTime, UNIX_EPOCH};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i64,
    pub month: i64,
    pub day: i64,
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    /// Make a date. Return None when the date does not exist.
    pub fn new(year: i64, month: i64, day: i64) -> Option<Date> {
        if year < 1 || year > 9999 || month < 1 || month > 12 {
            return None;
        }
        if day < 1 || day > days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    /// Read a date in the form YYYY-MM-DD.
    pub fn parse(text: &str) -> Option<Date> {
        let bytes = text.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        for (i, b) in bytes.iter().enumerate() {
            if i != 4 && i != 7 && !b.is_ascii_digit() {
                return None;
            }
        }
        let year: i64 = text[0..4].parse().ok()?;
        let month: i64 = text[5..7].parse().ok()?;
        let day: i64 = text[8..10].parse().ok()?;
        Date::new(year, month, day)
    }

    /// The ISO form YYYY-MM-DD. The store keeps dates in this form.
    pub fn iso(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Short form for reports, for example "Jun 01".
    pub fn short(&self) -> String {
        format!("{} {:02}", MONTHS[(self.month - 1) as usize], self.day)
    }

    /// Long form for reports, for example "Jun 01, 2026".
    pub fn long(&self) -> String {
        format!("{}, {}", self.short(), self.year)
    }

    /// Day number counted from 1970-01-01.
    pub fn day_number(&self) -> i64 {
        let y = if self.month <= 2 { self.year - 1 } else { self.year };
        let era = (if y >= 0 { y } else { y - 399 }) / 400;
        let yoe = y - era * 400;
        let mp = (self.month + 9) % 12;
        let doy = (153 * mp + 2) / 5 + self.day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    /// The date for a day number counted from 1970-01-01.
    pub fn from_day_number(n: i64) -> Date {
        let z = n + 719468;
        let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
        Date { year, month, day }
    }

    pub fn add_days(&self, n: i64) -> Date {
        Date::from_day_number(self.day_number() + n)
    }

    /// Days from `earlier` to this date.
    pub fn days_since(&self, earlier: &Date) -> i64 {
        self.day_number() - earlier.day_number()
    }

    /// Today in UTC. The standard library has no local time zone.
    pub fn today_utc() -> Date {
        let secs = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_secs() as i64,
            Err(_) => 0,
        };
        Date::from_day_number(secs / 86400)
    }
}

#[cfg(test)]
mod tests {
    use super::Date;

    #[test]
    fn parse_and_format() {
        let d = Date::parse("2026-06-01").unwrap();
        assert_eq!(d.iso(), "2026-06-01");
        assert_eq!(d.short(), "Jun 01");
        assert_eq!(d.long(), "Jun 01, 2026");
    }

    #[test]
    fn parse_rejects_bad_text() {
        for bad in ["June", "2026-02-30", "2026-13-01", "2026-6-1", "", "2026/06/01", "0000-01-01"] {
            assert!(Date::parse(bad).is_none(), "{}", bad);
        }
        assert!(Date::parse("2024-02-29").is_some());
    }

    #[test]
    fn day_arithmetic() {
        let d = Date::parse("2026-05-19").unwrap();
        assert_eq!(d.add_days(14).iso(), "2026-06-02");
        assert_eq!(Date::parse("2026-06-01").unwrap().days_since(&d), 13);
        assert_eq!(Date::parse("1970-01-01").unwrap().day_number(), 0);
        assert_eq!(Date::parse("2026-01-01").unwrap().add_days(-1).iso(), "2025-12-31");
        assert_eq!(Date::parse("2024-02-28").unwrap().add_days(1).iso(), "2024-02-29");
    }
}
