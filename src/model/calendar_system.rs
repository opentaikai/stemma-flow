//! Calendar systems and conversion through a fixed-day pivot.
//!
//! Dates are converted through a Rata Die (days since 1 January 1 CE), which
//! lets the parser, calculator and picker share one arithmetic core. The
//! GEDCOM-standard calendars (Gregorian, Julian, Hebrew, French Republican)
//! carry an escape prefix in canonical text; Persian and Islamic are available
//! for conversion but are not stored in GEDCOM fields.

use std::fmt;

use calendrical_calculations::gregorian;
use calendrical_calculations::hebrew::BookHebrew;
use calendrical_calculations::islamic;
use calendrical_calculations::julian;
use calendrical_calculations::persian;
use calendrical_calculations::rata_die::RataDie;
use chrono::{Datelike, NaiveDate, Weekday};

/// A supported calendar system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Calendar {
    Gregorian,
    Julian,
    Hebrew,
    FrenchRepublican,
    Persian,
    Islamic,
}

/// Why a calendar date could not be converted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarError {
    InvalidDate,
    OutOfRange,
}

impl fmt::Display for CalendarError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDate => formatter.write_str("date does not exist in this calendar"),
            Self::OutOfRange => formatter.write_str("date is outside the supported range"),
        }
    }
}

impl std::error::Error for CalendarError {}

/// A date in one calendar, with optional month and day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarParts {
    pub calendar: Calendar,
    pub year: i32,
    pub month: Option<u32>,
    pub day: Option<u32>,
}

impl CalendarParts {
    /// Returns the full date when both month and day are known.
    pub fn full(self) -> Option<CalendarDate> {
        Some(CalendarDate {
            calendar: self.calendar,
            year: self.year,
            month: self.month?,
            day: self.day?,
        })
    }

    /// Formats the partial or full date as canonical GEDCOM text.
    pub fn format(self) -> String {
        let body = match (self.month, self.day) {
            (Some(month), Some(day)) => match self.calendar.month_token(self.year, month) {
                Some(token) => format!("{day} {token} {}", self.year),
                None => self.year.to_string(),
            },
            (Some(month), None) => match self.calendar.month_token(self.year, month) {
                Some(token) => format!("{token} {}", self.year),
                None => self.year.to_string(),
            },
            _ => self.year.to_string(),
        };
        match self.calendar.gedcom_escape() {
            Some(escape) => format!("{escape} {body}"),
            None => body,
        }
    }
}

/// A complete date in one calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarDate {
    pub calendar: Calendar,
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl CalendarDate {
    /// Converts the date to a fixed-day number.
    pub fn to_fixed(self) -> Result<RataDie, CalendarError> {
        if !self.calendar.is_valid(self.year, self.month, self.day) {
            return Err(CalendarError::InvalidDate);
        }
        let fixed = match self.calendar {
            Calendar::Gregorian => {
                gregorian::fixed_from_gregorian(self.year, self.month as u8, self.day as u8)
            }
            Calendar::Julian => {
                julian::fixed_from_julian(self.year, self.month as u8, self.day as u8)
            }
            Calendar::Hebrew => {
                let book = BookHebrew::from_civil_date(self.year, self.month as u8, self.day as u8);
                BookHebrew::fixed_from_book_hebrew(book)
            }
            Calendar::FrenchRepublican => {
                // Decimal noon keeps the conversion clear of the Paris midnight
                // offset between the Republican and Gregorian day boundaries.
                let date = calendrier::DateTime::from_ymd_hms(
                    i64::from(self.year),
                    i64::from(self.month),
                    i64::from(self.day),
                    5,
                    0,
                    0,
                );
                let naive = NaiveDate::try_from(date).map_err(|()| CalendarError::OutOfRange)?;
                RataDie::new(i64::from(naive.num_days_from_ce()))
            }
            Calendar::Persian => {
                persian::fixed_from_fast_persian(self.year, self.month as u8, self.day as u8)
            }
            Calendar::Islamic => islamic::fixed_from_tabular_islamic(
                self.year,
                self.month as u8,
                self.day as u8,
                islamic::ISLAMIC_EPOCH_FRIDAY,
            ),
        };
        Ok(fixed)
    }

    /// Builds a date in `calendar` from a fixed-day number.
    pub fn from_fixed(calendar: Calendar, fixed: RataDie) -> Result<Self, CalendarError> {
        let (year, month, day) = match calendar {
            Calendar::Gregorian => {
                gregorian::gregorian_from_fixed(fixed).map_err(|_| CalendarError::OutOfRange)?
            }
            Calendar::Julian => {
                julian::julian_from_fixed(fixed).map_err(|_| CalendarError::OutOfRange)?
            }
            Calendar::Hebrew => BookHebrew::book_hebrew_from_fixed(fixed).to_civil_date(),
            Calendar::FrenchRepublican => {
                let days =
                    i32::try_from(fixed.to_i64_date()).map_err(|_| CalendarError::OutOfRange)?;
                let naive =
                    NaiveDate::from_num_days_from_ce_opt(days).ok_or(CalendarError::OutOfRange)?;
                let noon = naive
                    .and_hms_opt(12, 0, 0)
                    .ok_or(CalendarError::OutOfRange)?;
                let date =
                    calendrier::DateTime::try_from(noon).map_err(|()| CalendarError::OutOfRange)?;
                let year = i32::try_from(date.year()).map_err(|_| CalendarError::OutOfRange)?;
                let month =
                    u32::try_from(date.num_month()).map_err(|_| CalendarError::OutOfRange)?;
                let day = u32::try_from(date.day()).map_err(|_| CalendarError::OutOfRange)?;
                (year, month as u8, day as u8)
            }
            Calendar::Persian => {
                persian::fast_persian_from_fixed(fixed).map_err(|_| CalendarError::OutOfRange)?
            }
            Calendar::Islamic => {
                islamic::tabular_islamic_from_fixed(fixed, islamic::ISLAMIC_EPOCH_FRIDAY)
            }
        };
        let date = Self {
            calendar,
            year,
            month: u32::from(month),
            day: u32::from(day),
        };
        if !calendar.is_valid(date.year, date.month, date.day) {
            return Err(CalendarError::InvalidDate);
        }
        Ok(date)
    }

    /// Converts this date into another calendar.
    pub fn convert_to(self, target: Calendar) -> Result<Self, CalendarError> {
        Self::from_fixed(target, self.to_fixed()?)
    }

    /// Today's local date expressed in `calendar`.
    pub fn today(calendar: Calendar) -> Result<Self, CalendarError> {
        let fixed = RataDie::new(i64::from(
            chrono::Local::now().date_naive().num_days_from_ce(),
        ));
        Self::from_fixed(calendar, fixed)
    }

    /// Weekday of the absolute day.
    pub fn weekday(self) -> Option<Weekday> {
        let days = i32::try_from(self.to_fixed().ok()?.to_i64_date()).ok()?;
        NaiveDate::from_num_days_from_ce_opt(days).map(|date| date.weekday())
    }

    /// Formats the date as canonical GEDCOM text when the calendar has an escape.
    pub fn format(self) -> String {
        CalendarParts {
            calendar: self.calendar,
            year: self.year,
            month: Some(self.month),
            day: Some(self.day),
        }
        .format()
    }
}

impl Calendar {
    /// Calendars in display order.
    pub const ALL: [Self; 6] = [
        Self::Gregorian,
        Self::Julian,
        Self::Hebrew,
        Self::FrenchRepublican,
        Self::Persian,
        Self::Islamic,
    ];

    /// The GEDCOM calendar escape for calendars that GEDCOM can store.
    pub fn gedcom_escape(self) -> Option<&'static str> {
        match self {
            Self::Gregorian => None,
            Self::Julian => Some("@#DJULIAN@"),
            Self::Hebrew => Some("@#DHEBREW@"),
            Self::FrenchRepublican => Some("@#DFRENCH R@"),
            Self::Persian | Self::Islamic => None,
        }
    }

    /// Parses a GEDCOM calendar escape.
    pub fn from_escape(escape: &str) -> Option<Self> {
        match escape.to_ascii_uppercase().as_str() {
            "@#DGREGORIAN@" => Some(Self::Gregorian),
            "@#DJULIAN@" => Some(Self::Julian),
            "@#DHEBREW@" => Some(Self::Hebrew),
            "@#DFRENCH R@" => Some(Self::FrenchRepublican),
            _ => None,
        }
    }

    /// Number of months in `year`.
    pub fn months_in_year(self, year: i32) -> u32 {
        match self {
            Self::Hebrew if BookHebrew::is_hebrew_leap_year(year) => 13,
            Self::Hebrew => 12,
            Self::FrenchRepublican => 13,
            _ => 12,
        }
    }

    /// Days in `month` of `year`, or `None` when the month does not exist.
    pub fn days_in_month(self, year: i32, month: u32) -> Option<u32> {
        if month == 0 || month > self.months_in_year(year) {
            return None;
        }
        let days = match self {
            Self::Gregorian => gregorian_days_in_month(year, month),
            Self::Julian => julian_days_in_month(year, month),
            Self::Hebrew => {
                let book = BookHebrew::from_civil_date(year, month as u8, 1);
                u32::from(BookHebrew::last_day_of_book_hebrew_month(
                    book.year, book.month,
                ))
            }
            Self::FrenchRepublican => {
                if month <= 12 {
                    30
                } else {
                    u32::try_from(calendrier::years::get_day_count(i64::from(year)) - 360)
                        .unwrap_or(0)
                }
            }
            Self::Persian => match month {
                1..=6 => 31,
                7..=11 => 30,
                12 if persian::is_leap_year(year) => 30,
                12 => 29,
                _ => 0,
            },
            Self::Islamic => match month {
                12 if islamic_leap_year(year) => 30,
                12 => 29,
                month if month % 2 == 1 => 30,
                _ => 29,
            },
        };
        (days > 0).then_some(days)
    }

    /// Whether the date exists in this calendar.
    pub fn is_valid(self, year: i32, month: u32, day: u32) -> bool {
        year > 0
            && day > 0
            && self
                .days_in_month(year, month)
                .is_some_and(|days| day <= days)
    }

    /// Month tokens in this calendar for `year` (Hebrew changes in leap years).
    pub fn month_tokens(self, year: i32) -> &'static [&'static str] {
        match self {
            Self::Gregorian | Self::Julian => &GREGORIAN_MONTHS,
            Self::Hebrew if BookHebrew::is_hebrew_leap_year(year) => &HEBREW_LEAP_MONTHS,
            Self::Hebrew => &HEBREW_COMMON_MONTHS,
            Self::FrenchRepublican => &FRENCH_MONTHS,
            Self::Persian => &PERSIAN_MONTHS,
            Self::Islamic => &ISLAMIC_MONTHS,
        }
    }

    /// Parses a month token in `year`.
    pub fn month_from_token(self, year: i32, token: &str) -> Option<u32> {
        let token = token.to_ascii_uppercase();
        self.month_tokens(year)
            .iter()
            .position(|candidate| *candidate == token)
            .map(|index| index as u32 + 1)
    }

    /// Token for a month number in `year`.
    pub fn month_token(self, year: i32, month: u32) -> Option<&'static str> {
        self.month_tokens(year)
            .get(month.checked_sub(1)? as usize)
            .copied()
    }
}

const GREGORIAN_MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];
const HEBREW_COMMON_MONTHS: [&str; 12] = [
    "TSH", "CSH", "KSL", "TVT", "SHV", "ADR", "NSN", "IYR", "SVN", "TMZ", "AV", "ELL",
];
const HEBREW_LEAP_MONTHS: [&str; 13] = [
    "TSH", "CSH", "KSL", "TVT", "SHV", "ADR", "ADS", "NSN", "IYR", "SVN", "TMZ", "AV", "ELL",
];
const FRENCH_MONTHS: [&str; 13] = [
    "VEND", "BRUM", "FRIM", "NIVO", "PLUV", "VENT", "GERM", "FLOR", "PRAI", "MESS", "THER", "FRUC",
    "COMP",
];
const PERSIAN_MONTHS: [&str; 12] = [
    "FAR", "ORD", "KHO", "TIR", "MOR", "SHA", "MEH", "ABA", "AZA", "DEY", "BAH", "ESF",
];
const ISLAMIC_MONTHS: [&str; 12] = [
    "MUH", "SAF", "RAB", "RAI", "JUM", "JUM2", "RAJ", "SHA", "RAM", "SHAW", "DHU", "DHU2",
];

fn gregorian_days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if gregorian::is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn julian_days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if julian::is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn islamic_leap_year(year: i32) -> bool {
    (11 * i64::from(year) + 14).rem_euclid(30) < 11
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(calendar: Calendar, year: i32, month: u32, day: u32) -> CalendarDate {
        CalendarDate {
            calendar,
            year,
            month,
            day,
        }
    }

    #[test]
    fn known_conversions_match_reference_dates() {
        assert_eq!(
            date(Calendar::Julian, 1700, 1, 1)
                .convert_to(Calendar::Gregorian)
                .expect("julian conversion"),
            date(Calendar::Gregorian, 1700, 1, 11)
        );
        assert_eq!(
            date(Calendar::Hebrew, 5784, 1, 1)
                .convert_to(Calendar::Gregorian)
                .expect("hebrew conversion"),
            date(Calendar::Gregorian, 2023, 9, 16)
        );
        assert_eq!(
            date(Calendar::FrenchRepublican, 2, 1, 1)
                .convert_to(Calendar::Gregorian)
                .expect("french conversion"),
            date(Calendar::Gregorian, 1793, 9, 22)
        );
        assert_eq!(
            date(Calendar::Persian, 1403, 1, 1)
                .convert_to(Calendar::Gregorian)
                .expect("persian conversion"),
            date(Calendar::Gregorian, 2024, 3, 20)
        );
    }

    #[test]
    fn round_trips_every_calendar() {
        let gregorian = date(Calendar::Gregorian, 1850, 1, 12);
        for calendar in Calendar::ALL {
            let converted = gregorian.convert_to(calendar).expect("conversion");
            assert_eq!(
                converted.convert_to(Calendar::Gregorian).expect("back"),
                gregorian,
                "{calendar:?}"
            );
        }
    }

    #[test]
    fn leap_rules_are_calendar_specific() {
        assert_eq!(Calendar::Gregorian.days_in_month(1700, 2), Some(28));
        assert_eq!(Calendar::Julian.days_in_month(1700, 2), Some(29));
        assert_eq!(Calendar::Hebrew.months_in_year(5784), 13);
        assert_eq!(Calendar::Hebrew.months_in_year(5785), 12);
        assert_eq!(Calendar::FrenchRepublican.days_in_month(2, 13), Some(5));
        assert_eq!(Calendar::Persian.days_in_month(1403, 12), Some(30));
    }

    #[test]
    fn invalid_dates_are_rejected() {
        assert!(!Calendar::Gregorian.is_valid(1850, 2, 29));
        assert!(!Calendar::Hebrew.is_valid(5785, 13, 1));
        assert!(!Calendar::FrenchRepublican.is_valid(2, 13, 6));
        assert!(!Calendar::Islamic.is_valid(1446, 12, 30));
    }
}
