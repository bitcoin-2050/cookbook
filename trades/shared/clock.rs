//! The hour of this computer, and an hour as people write it: `2027-03-02 09:14`, in UTC, the same for everybody.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::time::{SystemTime, UNIX_EPOCH};

const SECONDS_IN_A_MINUTE: u64 = 60;
const SECONDS_IN_AN_HOUR: u64 = 3_600;
pub const SECONDS_IN_A_DAY: u64 = 86_400;
/// Days between the first of March of the year 0, where the count is simplest, and the first of January 1970.
const DAYS_BEFORE_1970: u64 = 719_468;
/// The calendar repeats itself every 400 years.
const YEARS_IN_AN_ERA: u64 = 400;
const DAYS_IN_AN_ERA: u64 = 146_097;

/// Seconds since 1970. A clock that is before that day is not set.
pub fn now_seconds() -> Result<u64, String> {
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH);
    since_1970
        .map(|time| time.as_secs())
        .map_err(|_| "the clock of this computer is not set".to_owned())
}

/// `2027-03-02 09:14`.
pub fn written(seconds: u64) -> String {
    let in_the_day = seconds % SECONDS_IN_A_DAY;
    let hours = in_the_day / SECONDS_IN_AN_HOUR;
    let minutes = in_the_day % SECONDS_IN_AN_HOUR / SECONDS_IN_A_MINUTE;
    format!("{} {hours:02}:{minutes:02}", written_day(seconds))
}

/// `2027-03-02 09:14:07`.
pub fn written_to_the_second(seconds: u64) -> String {
    format!("{}:{:02}", written(seconds), seconds % SECONDS_IN_A_MINUTE)
}

/// `2027-03-02`.
pub fn written_day(seconds: u64) -> String {
    let days = seconds / SECONDS_IN_A_DAY + DAYS_BEFORE_1970;
    let (era, day_of_era) = (days / DAYS_IN_AN_ERA, days % DAYS_IN_AN_ERA);
    // A year has a day more every 4 years, not every 100, and again every 400.
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // From March on, the months have 153 days by five.
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 };
    let year = era * YEARS_IN_AN_ERA + year_of_era + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The seconds of `2027-03-02 09:14`, or of the beginning of `2027-03-02`.
pub fn seconds_of(written_time: &str) -> Result<u64, String> {
    let refused = || format!("{written_time:?}: a time is written 2027-03-02 09:14, or 2027-03-02");
    let (day, hour) = written_time.split_once(' ').unwrap_or((written_time, "00:00"));
    let number = |digits: &str| digits.parse::<u64>().map_err(|_| refused());
    let [year, month, day] = day.split('-').collect::<Vec<_>>()[..] else { return Err(refused()) };
    let (hours, minutes) = hour.split_once(':').ok_or_else(refused)?;
    let (year, month, day) = (number(year)?, number(month)?, number(day)?);
    let (hours, minutes) = (number(hours)?, number(minutes)?);
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(refused());
    }
    let year = year - u64::from(month <= 2);
    let year_of_era = year % YEARS_IN_AN_ERA;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = year / YEARS_IN_AN_ERA * DAYS_IN_AN_ERA + day_of_era - DAYS_BEFORE_1970;
    let seconds =
        days * SECONDS_IN_A_DAY + hours * SECONDS_IN_AN_HOUR + minutes * SECONDS_IN_A_MINUTE;
    // The thirtieth of February, or the hour 25, comes back as another time.
    let again = written(seconds);
    let is_the_same = again == written_time || again.strip_suffix(" 00:00") == Some(written_time);
    if is_the_same { Ok(seconds) } else { Err(refused()) }
}
