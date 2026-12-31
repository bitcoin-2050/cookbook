use bitcoin2050_zstd::DecodeError;

use super::*;
use test_folder::{TestFolder, refusal};

#[path = "../shared/test_folder.rs"]
mod test_folder;

fn learned(folder: &TestFolder, order: fn(u64) -> String) -> Records {
    learn_from(folder, order).unwrap();
    Records::open(folder).unwrap()
}

/// Another shop, whose records look like nothing else.
fn parcel(number: u64) -> String {
    format!("parcel {number} left the warehouse of Lille for the customer {}", number * 7_919 % 997)
}

#[test]
fn passing_records_of_both_years_open() {
    let folder = TestFolder::new("dictionary-passing");
    let old = learned(&folder, order_of_2025).pack(order_of_2025(7_000).as_bytes()).unwrap();
    let mut records = learned(&folder, order_of_2026);
    let new = records.pack(order_of_2026(7_000).as_bytes()).unwrap();
    assert_eq!(records.open_record(&old).unwrap(), order_of_2025(7_000).as_bytes());
    assert_eq!(records.open_record(&new).unwrap(), order_of_2026(7_000).as_bytes());
}

#[test]
fn breaking_a_dictionary_thrown_away_is_missed() {
    let folder = TestFolder::new("dictionary-breaking");
    let old = learned(&folder, order_of_2025).pack(order_of_2025(7_000).as_bytes()).unwrap();
    learned(&folder, order_of_2026);
    fs::remove_file(folder.join("0001.dictionary")).unwrap();
    let error = Records::open(&folder).unwrap().open_record(&old).unwrap_err();
    assert!(matches!(error, DecodeError::DictionaryRequired { .. }), "{error}");

    fs::remove_file(folder.join("0002.dictionary")).unwrap();
    let expected = format!("{}: no dictionary here", folder.display());
    assert_eq!(refusal(Records::open(&folder).map(|_| ())), expected);
}

/// It said that they held "no d-mer", without the name of the file, and made the folder.
#[test]
fn breaking_records_that_teach_nothing_are_told_in_plain_words() {
    let folder = TestFolder::new("dictionary-nothing");
    let place = folder.join("dictionaries");
    let expected =
        "the samples are too short to learn from: the longest has 7 bytes, and 8 are the least";
    assert_eq!(refusal(learn(&place, &[b"".as_slice(), b"1234567"])), expected);
    assert!(folder.names().is_empty());
    learn(&place, &[b"12345678"]).unwrap();
}

/// The oldest was no longer needed. Counting the files would give the next one the name of the last.
#[test]
fn breaking_a_new_dictionary_never_takes_the_name_of_another() {
    let folder = TestFolder::new("dictionary-names");
    learned(&folder, order_of_2025);
    let kept = learned(&folder, order_of_2026).pack(order_of_2026(7_000).as_bytes()).unwrap();
    fs::remove_file(folder.join("0001.dictionary")).unwrap();
    let records = learned(&folder, parcel);
    assert_eq!(folder.names(), ["0002.dictionary", "0003.dictionary"]);
    assert_eq!(records.open_record(&kept).unwrap(), order_of_2026(7_000).as_bytes());
}

/// It was packed without a word, and refused the day somebody asked for it.
#[test]
fn breaking_a_record_that_would_not_open_again_is_refused_at_once() {
    let folder = TestFolder::new("dictionary-size");
    let mut records = learned(&folder, order_of_2025);
    let longest = vec![b'x'; usize::try_from(records::MAX_RECORD_BYTES).unwrap()];
    let packed = records.pack(&longest).unwrap();
    assert!(records.open_record(&packed).unwrap() == longest);
    let refused = records.pack(&[&longest[..], b"x"].concat()).unwrap_err();
    assert_eq!(refused, "a record of 65537 bytes, 65536 at most");
}

/// A shop that goes back to its records of before. It said that they would take the first dictionary, and they took the last.
#[test]
fn inverse_a_dictionary_learned_again_serves_the_new_records() {
    let folder = TestFolder::new("dictionary-again");
    let old = learned(&folder, order_of_2025).pack(order_of_2025(7_000).as_bytes()).unwrap();
    let new = learned(&folder, order_of_2026).pack(order_of_2026(7_000).as_bytes()).unwrap();
    let mut records = learned(&folder, order_of_2025);
    assert_eq!(folder.names(), ["0002.dictionary", "0003.dictionary"]);
    assert_eq!(records.pack(order_of_2025(7_000).as_bytes()).unwrap(), old);
    assert_eq!(records.open_record(&old).unwrap(), order_of_2025(7_000).as_bytes());
    assert_eq!(records.open_record(&new).unwrap(), order_of_2026(7_000).as_bytes());
}

/// One bit of the last dictionary, and the records packed with it from then on were lost the day its good copy came back.
#[test]
fn breaking_a_dictionary_that_the_disk_has_damaged_packs_nothing() {
    let folder = TestFolder::new("dictionary-damaged");
    learned(&folder, order_of_2025);
    let path = folder.join("0001.dictionary");
    let whole = fs::read(&path).unwrap();
    let last_bytes = whole.len() - 16..whole.len();
    for place in (0..whole.len()).step_by(whole.len() / 50).chain(last_bytes) {
        let mut damaged = whole.clone();
        damaged[place] ^= 1 << (place % 8);
        fs::write(&path, damaged).unwrap();
        let refused = refusal(Records::open(&folder).map(|_| ()));
        let words = "0001.dictionary: the disk has damaged this dictionary: put its copy back";
        assert!(refused.contains(words), "{place}: {refused}");
    }
    fs::write(&path, &whole).unwrap();
    assert!(Records::open(&folder).is_ok());
}

/// It had no check, and thirty million records need it.
#[test]
fn neutral_a_dictionary_of_before_still_opens_its_records() {
    let folder = TestFolder::new("dictionary-before");
    learned(&folder, order_of_2025);
    let path = folder.join("0001.dictionary");
    let mut before = fs::read(&path).unwrap();
    before.truncate(before.len() - 16);
    fs::write(&path, before).unwrap();
    let mut records = Records::open(&folder).unwrap();
    let packed = records.pack(b"an order").unwrap();
    assert_eq!(records.open_record(&packed).unwrap(), b"an order");
}

#[test]
fn neutral_a_new_dictionary_does_not_touch_the_old_one() {
    let folder = TestFolder::new("dictionary-neutral");
    learned(&folder, order_of_2025);
    let first = fs::read(folder.join("0001.dictionary")).unwrap();
    learned(&folder, order_of_2026);
    assert!(fs::read(folder.join("0001.dictionary")).unwrap() == first);
    // The same records again teach nothing new: two dictionaries of one number would be refused.
    learned(&folder, order_of_2026);
    assert_eq!(folder.names().len(), 2);
}

#[test]
fn inverse_a_program_started_again_opens_what_it_wrote() {
    let folder = TestFolder::new("dictionary-inverse");
    let packed = learned(&folder, order_of_2025).pack(order_of_2025(7_000).as_bytes()).unwrap();
    let started_again = Records::open(&folder).unwrap();
    assert_eq!(started_again.open_record(&packed).unwrap(), order_of_2025(7_000).as_bytes());
}

#[test]
fn derived_the_new_dictionary_is_worth_the_change() {
    let folder = TestFolder::new("dictionary-derived");
    let before =
        learned(&folder, order_of_2025).pack(order_of_2026(7_000).as_bytes()).unwrap().len();
    let after =
        learned(&folder, order_of_2026).pack(order_of_2026(7_000).as_bytes()).unwrap().len();
    assert!(after * 2 < before, "{after} instead of {before}");
}

/// A dictionary made of a single one was taken without a word, and all the next ones took it.
#[test]
fn breaking_too_few_records_to_learn_from_are_told() {
    for few in [1, 999] {
        let expected = format!(
            "records in it: {few}. Learn again from a thousand or more, that look like those to come"
        );
        assert_eq!(advice_for(few), Some(expected));
    }
    assert_eq!(advice_for(1_000), None);
}
