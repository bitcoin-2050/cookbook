//! The day of a block, for people.

#![allow(dead_code, reason = "each program takes what it needs")]

const SECONDS_IN_A_DAY: u32 = 86_400;
const SECONDS_IN_AN_HOUR: u32 = 3_600;
const SECONDS_IN_A_MINUTE: u32 = 60;

/// How many days passed since 1 January 1970, in universal time.
pub fn day_of(time: u32) -> u32 {
    time / SECONDS_IN_A_DAY
}

/// `2026-12-29T04:00Z`, as ISO 8601 writes it. The `Z` says that it is universal time: in Los Angeles, it was eight in the evening of the day before.
pub fn minute_of(time: u32) -> String {
    let second_of_the_day = time % SECONDS_IN_A_DAY;
    let hour = second_of_the_day / SECONDS_IN_AN_HOUR;
    let minute = second_of_the_day % SECONDS_IN_AN_HOUR / SECONDS_IN_A_MINUTE;
    format!("{}T{hour:02}:{minute:02}Z", date_of(day_of(time)))
}

/// `2026-12-26` for the day 20,813 after 1 January 1970.
pub fn date_of(day_number: u32) -> String {
    let (mut year, mut left) = (1970, day_number);
    while left >= days_in_year(year) {
        left -= days_in_year(year);
        year += 1;
    }
    let mut month = 1;
    for days_in_month in months_of(year) {
        if left < days_in_month {
            break;
        }
        left -= days_in_month;
        month += 1;
    }
    format!("{year}-{month:02}-{:02}", left + 1)
}

fn days_in_year(year: u32) -> u32 {
    months_of(year).iter().sum()
}

fn months_of(year: u32) -> [u32; 12] {
    let is_leap = year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let february = if is_leap { 29 } else { 28 };
    [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
}
