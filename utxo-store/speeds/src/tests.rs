use std::path::PathBuf;

use super::*;
use rows::ROWS_IN_A_ROUND;

const STORES: [&str; 3] = ["crate", "rocksdb", "rocksdb-batches"];

struct Place(PathBuf);

impl Place {
    fn new(test: &str) -> Self {
        let name = format!("utxo-store-speeds-{}-{test}", std::process::id());
        let place = Self(std::env::temp_dir().join(name));
        fs::create_dir_all(&place.0).unwrap();
        place
    }

    fn play(&self, store: &str, action: &[&str]) -> Outcome<String> {
        let folder = self.0.join(store);
        let (action, more) = action.split_first().unwrap();
        run(&[&[*action, store, folder.to_str().unwrap()], more].concat())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The times would be worth nothing otherwise.
#[test]
fn passing_every_store_holds_the_same_after_the_same_work() {
    let place = Place::new("same");
    let said = STORES.map(|store| {
        place.play(store, &["load", "600000"]).unwrap();
        let loaded = place.play(store, &["sum"]).unwrap();
        place.play(store, &["renew", "3"]).unwrap();
        place.play(store, &["renew", "2"]).unwrap();
        [loaded, place.play(store, &["sum"]).unwrap()]
    });
    let rows = Rows { count: 600_000 };
    let sum: u64 = (0..rows.count).map(|place| rows.row(place).number).sum();
    let renewed = sum + ROWS_IN_A_ROUND * (1 + 2 + 3 + 4 + 5);
    let expected = [sum, renewed].map(|sum| format!("600000 rows, sum {sum}"));
    assert_eq!(said, [expected.clone(), expected.clone(), expected]);
}

#[test]
fn breaking_a_row_that_is_not_there_is_not_renewed() {
    let place = Place::new("missing");
    for (store, reason) in [("crate", " is not there"), ("rocksdb", "a row is not there")] {
        place.play(store, &["load", "10000"]).unwrap();
        fs::write(place.0.join(store).with_extension("count"), "20000 0").unwrap();
        let refused = place.play(store, &["renew", "1"]).unwrap_err().to_string();
        assert!(refused.ends_with(reason), "{refused}");
    }
    assert_eq!(run(&["load", "sled", "x", "1"]).unwrap_err().to_string(), USAGE);
}

#[test]
fn neutral_a_table_smaller_than_a_round_is_renewed_too() {
    let place = Place::new("small");
    for store in STORES {
        place.play(store, &["load", "10"]).unwrap();
        assert_eq!(place.play(store, &["renew", "4"]).unwrap(), "4 rounds, after 0");
        assert!(place.play(store, &["sum"]).unwrap().starts_with("10 rows, "));
    }
}

#[test]
fn inverse_the_parts_together_are_all_the_rows() {
    for count in [1, 500_000, 500_001, 1_700_000] {
        let places: Vec<u64> = Rows { count }.parts().into_iter().flatten().collect();
        assert!(places.iter().copied().eq(0..count), "{count}");
    }
}

#[test]
fn derived_the_keys_are_in_order_and_no_row_comes_twice_in_a_round() {
    let rows = Rows { count: 100_000 };
    let keys: Vec<_> = (0..rows.count).map(|place| rows.row(place).key).collect();
    assert!(keys.is_sorted_by(|one, next| one < next));
    let mut renewed: Vec<_> = rows.round(7).rows.iter().map(|row| row.key).collect();
    renewed.sort_unstable();
    renewed.dedup();
    assert_eq!(renewed.len() as u64, ROWS_IN_A_ROUND);
}

/// Rows that stand side by side are read from the disk together: it would be another work, and an easier one.
#[test]
fn derived_the_rows_of_a_round_are_all_over_the_table() {
    for count in [1_000_000, 2_000_000, 10_000_000, 20_000_000] {
        let rows = Rows { count };
        let mut keys: Vec<_> = rows.round(3).rows.iter().map(|row| row.key).collect();
        keys.sort_unstable();
        let place = |key: &[u8; 32]| u64::from_be_bytes(*key.first_chunk().unwrap());
        let closest = keys.windows(2).map(|two| place(&two[1]) - place(&two[0])).min().unwrap();
        assert!(closest > u64::MAX / ROWS_IN_A_ROUND / 10, "{count}: {closest}");
    }
}
