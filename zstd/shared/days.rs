//! The date and the time, in universal time, without another crate.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::time::{SystemTime, UNIX_EPOCH};

const SECONDS_PER_DAY: u64 = 86_400;

/// Since 1970.
pub fn seconds_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Since 1970.
pub fn today() -> u64 {
    seconds_now() / SECONDS_PER_DAY
}

/// `2026-12-26-030059`: names made of it are in the order of time.
pub fn date_and_time_of(seconds: u64) -> String {
    let (day, hour, minute, second) = day_and_clock_of(seconds);
    format!("{}-{hour:02}{minute:02}{second:02}", date_of(day))
}

/// `2026-12-26T03:00:59Z`, as in a log (RFC 3339). These too are in the order of time.
pub fn timestamp_of(seconds: u64) -> String {
    let (day, hour, minute, second) = day_and_clock_of(seconds);
    format!("{}T{hour:02}:{minute:02}:{second:02}Z", date_of(day))
}

fn day_and_clock_of(seconds: u64) -> (u64, u64, u64, u64) {
    let (day, second) = (seconds / SECONDS_PER_DAY, seconds % SECONDS_PER_DAY);
    (day, second / 3_600, second / 60 % 60, second % 60)
}

/// `2026-12-26`. The years start in March here, so that the day added every four years is the last one.
pub fn date_of(day: u64) -> String {
    const DAYS_PER_400_YEARS: u64 = 146_097;
    const DAYS_FROM_MARCH_0000_TO_1970: u64 = 719_468;
    let day = day + DAYS_FROM_MARCH_0000_TO_1970;
    let day_of_era = day % DAYS_PER_400_YEARS;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day_of_month = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 };
    let year = day / DAYS_PER_400_YEARS * 400 + year_of_era + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}
