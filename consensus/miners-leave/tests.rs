use super::*;

/// Four columns, with a space between them.
const LINE_LETTERS: usize = 11 + 1 + 10 + 1 + 11 + 1 + 11;
/// A block of 2025.
const BITS: u32 = 0x1702_1369;

fn minutes(percentage: f64) -> Vec<f64> {
    let periods = simulate(BITS, percentage).unwrap();
    periods.iter().map(|period| period.seconds_per_block / MINUTE).collect()
}

#[test]
fn passing_when_half_of_the_miners_leave_blocks_take_twice_as_long_for_one_period() {
    let minutes = minutes(50.0);
    assert!((minutes[0] - 20.0).abs() < 0.01, "{minutes:?}");
    assert!((minutes[1] - 10.0).abs() < 0.02, "{minutes:?}");
}

#[test]
fn breaking_a_percentage_or_a_difficulty_that_mean_nothing_are_refused() {
    for percentage in [0.0, 0.9, -50.0, 10_001.0, f64::NAN, f64::INFINITY] {
        let error = simulate(BITS, percentage).unwrap_err();
        assert_eq!(error.to_string(), "give a percentage from 1 to 10000", "{percentage}");
    }
    let error = simulate(0, 50.0).unwrap_err().to_string();
    assert!(error.contains("0x00000000"), "{error}");
}

#[test]
fn neutral_when_nobody_moves_blocks_still_take_ten_minutes() {
    let minutes = minutes(100.0);
    assert_eq!(minutes.len(), 1);
    assert!((minutes[0] - 10.0).abs() < 0.02, "{minutes:?}");
}

#[test]
fn inverse_when_they_come_blocks_are_faster_then_as_before() {
    let minutes = minutes(200.0);
    assert!((minutes[0] - 5.0).abs() < 0.01, "{minutes:?}");
    assert!((minutes[1] - 10.0).abs() < 0.02, "{minutes:?}");
}

/// The rule divides the difficulty by four at most each time: with one miner out of twenty, it needs three steps.
#[test]
fn derived_one_change_never_does_more_than_four_times() {
    let periods = simulate(BITS, 5.0).unwrap();
    let steps: Vec<f64> = periods
        .windows(2)
        .map(|pair| difficulty_of(pair[0].bits) / difficulty_of(pair[1].bits))
        .collect();
    assert_eq!(steps.len(), 3);
    assert!((steps[0] - 4.0).abs() < 0.001 && (steps[1] - 4.0).abs() < 0.001, "{steps:?}");
    assert!((steps[2] - 1.25).abs() < 0.001, "{steps:?}");
}

/// The hardest difficulty that a header can write has fifty digits: the table keeps its columns.
#[test]
fn derived_a_difficulty_fits_in_its_column() {
    let shown = [0.5, 1.0, 1_234.0, 1.3559e14, 1.3559e15, 9.99e20, 1e21, 2.7e67].map(short);
    let expected =
        ["0.50", "1.00", "1.23 k", "135.59 T", "1.36 P", "999.00 E", "1.00e21", "2.70e67"];
    assert_eq!(shown, expected);
    for bits in [0x0101_0000, 0x1702_1369, 0x1d00_ffff] {
        assert_eq!(line_of(&simulate(bits, 50.0).unwrap()[0]).len(), LINE_LETTERS, "{bits:x}");
    }
}

/// The first blocks of the chain had the least difficulty that there is. With fewer miners, blocks stay slow: the simulation says so, and
/// ends.
#[test]
fn neutral_a_difficulty_that_cannot_go_lower_stays() {
    let periods = simulate(0x1d00_ffff, 5.0).unwrap();
    assert_eq!(periods.len(), 1);
    assert!(!periods[0].is_as_usual());
    assert_eq!(line_of(&periods[0]), "          0       1.00   200.0 min  280.0 days");
    // One step above the least: it goes down to it, and stays there.
    let periods = simulate(0x1c7f_ff80, 5.0).unwrap();
    let steps: Vec<u32> = periods.iter().map(|period| period.bits).collect();
    assert_eq!(steps, [0x1c7f_ff80, 0x1d00_ffff]);
}
