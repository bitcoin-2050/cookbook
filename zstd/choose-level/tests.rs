use super::*;
use test_folder::refusal;

#[path = "../shared/test_folder.rs"]
mod test_folder;

fn log() -> Vec<u8> {
    let numbers = (0..20_000_u64).map(|line| line.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40);
    numbers.flat_map(|number| format!("GET /{number} 200\n").into_bytes()).collect()
}

fn measured(level: i32, packed_bytes: usize, compress_mb_per_second: f64) -> Measure {
    Measure { level, packed_bytes, compress_mb_per_second, open_mb_per_second: 2_000.0 }
}

#[test]
fn passing_each_level_is_measured() {
    for level in LEVELS {
        let measure = measure(&log(), level).unwrap();
        assert_eq!(measure.level, level);
        assert!(measure.packed_bytes < log().len());
        assert!(measure.compress_mb_per_second > 0.0 && measure.open_mb_per_second > 0.0);
    }
}

/// With a log of numbered lines, a level in the middle may be the smallest of all.
#[test]
fn passing_the_smallest_that_is_fast_enough_is_chosen() {
    let measures = [measured(1, 300, 500.0), measured(9, 100, 90.0), measured(19, 150, 7.0)];
    let chosen = |speed| smallest_as_fast_as(&measures, speed).map(|measure| measure.level);
    assert_eq!((chosen(5.0), chosen(100.0), chosen(900.0)), (Some(9), Some(1), None));
}

#[test]
fn breaking_a_level_that_does_not_exist_is_refused() {
    let error = refusal(measure(&log(), 23));
    assert!(error.contains("23") && error.contains("22"), "{error}");
    let empty = std::env::temp_dir().join(format!("choose-level-empty-{}", std::process::id()));
    fs::write(&empty, "").unwrap();
    let error = refusal(try_levels(&empty));
    fs::remove_file(&empty).unwrap();
    assert!(
        error.ends_with(": it is empty: give a file like those that you will write"),
        "{error}"
    );
    let error = refusal(try_levels(Path::new("absent.log")));
    assert!(error.starts_with("absent.log: "), "{error}");
}

#[test]
fn neutral_the_size_is_the_same_at_each_measure() {
    let sizes = [1, 1, 1].map(|level| measure(&log(), level).unwrap().packed_bytes);
    assert!(sizes[0] == sizes[1] && sizes[1] == sizes[2]);
}

#[test]
fn inverse_an_empty_file_is_measured_too() {
    let measure = measure(b"", 3).unwrap();
    assert!(measure.packed_bytes < 20);
    assert!(line_of(&measure, 0).starts_with("    3"));
}

#[test]
fn derived_the_columns_stay_under_their_titles() {
    let measure = Measure { open_mb_per_second: 9_876.5, ..measured(-5, 123_456_789, 1_234.4) };
    let expected = "   -5   123456789        12.3%  1234 MB/s  9876 MB/s";
    assert_eq!(line_of(&measure, 1_000_000_000), expected);
}
