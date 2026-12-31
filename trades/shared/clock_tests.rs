//! The calendar of `clock.rs`, against days that everybody can check.

use crate::clock::{SECONDS_IN_A_DAY, seconds_of, written, written_day, written_to_the_second};

#[test]
fn passing_a_time_is_written_as_people_read_it() {
    assert_eq!(written(0), "1970-01-01 00:00");
    assert_eq!(written(951_826_440), "2000-02-29 12:14");
    assert_eq!(written(1_803_978_840), "2027-03-02 09:14");
    assert_eq!(written_to_the_second(1_803_978_847), "2027-03-02 09:14:07");
}

#[test]
fn breaking_a_day_that_does_not_exist_is_refused() {
    for wrong in
        ["2027-02-30", "2027-13-01", "2027-03-02 25:00", "2027-3-2", "02/03/2027", "", "1969-12-31"]
    {
        let why = seconds_of(wrong).unwrap_err();
        assert_eq!(why, format!("{wrong:?}: a time is written 2027-03-02 09:14, or 2027-03-02"));
    }
}

#[test]
fn inverse_each_day_of_four_centuries_is_read_back() {
    for day in 0..146_097 {
        let seconds = day * SECONDS_IN_A_DAY;
        assert_eq!(seconds_of(&written_day(seconds)), Ok(seconds));
    }
}
