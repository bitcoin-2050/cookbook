use super::false_file::more_than_can_exist;
use super::*;

const SNAPSHOT: &[u8] = include_bytes!("../../sample/utxo.dat");

/// Blocks 1 to 22 made one coin each. Two of them are spent: those of blocks 4 and 8.
#[test]
fn passing_the_oldest_coins_are_counted() {
    let ages = Ages::read(SNAPSHOT, None).unwrap();
    assert_eq!(ages.height(), 122);
    assert_eq!(ages.still_for(100), Part { coin_count: 20, sats: 20 * 5_000_000_000 });
}

#[test]
fn breaking_a_file_cut_short_is_an_error_not_a_smaller_part() {
    let error = Ages::read(&SNAPSHOT[..SNAPSHOT.len() - 1], None).err().unwrap().to_string();
    assert_eq!(error, "snapshot, byte 8961: it ends inside a value");
}

#[test]
fn breaking_more_bitcoins_than_can_exist_are_refused() {
    let error =
        Ages::read(more_than_can_exist(&[0x51]).as_slice(), None).err().unwrap().to_string();
    assert_eq!(error, "these are more bitcoins than can exist: the file is false");
}

#[test]
fn neutral_an_age_of_nothing_is_the_whole() {
    let ages = Ages::read(SNAPSHOT, None).unwrap();
    assert_eq!(ages.still_for(0), ages.everything);
    assert_eq!(ages.everything, Part { coin_count: 126, sats: 610_000_000_000 });
}

fn answer_of(height: u32) -> NodeAnswer {
    let answer = include_str!("../../sample/utxo.json");
    let height = format!("\"base_height\": {height}");
    NodeAnswer::from_json(&answer.replace("\"base_height\": 122", &height)).unwrap()
}

/// The two last miners threw their reward away, and nothing in the file is of their blocks: the answer of the node knows it.
#[test]
fn breaking_blocks_that_leave_no_coin_make_no_age_wrong() {
    let ages = Ages::read(SNAPSHOT, Some(&answer_of(124))).unwrap();
    assert_eq!((ages.height(), ages.known_height), (124, Some(124)));
    let without = Ages::read(SNAPSHOT, None).unwrap();
    assert_eq!((without.height(), without.known_height), (122, None));
    assert_eq!(ages.still_for(100), without.still_for(98));
    assert_eq!(ages.still_for(1), ages.everything);
}

#[test]
fn breaking_an_answer_that_is_not_that_of_the_file_is_refused() {
    let refusal = |snapshot: &[u8], answer: NodeAnswer| {
        Ages::read(snapshot, Some(&answer)).err().unwrap().to_string()
    };
    let expected = "it has a coin of block 122, after its own block 121";
    assert_eq!(refusal(SNAPSHOT, answer_of(121)), expected);
    let older = include_bytes!("../what-moved/block-112.dat");
    let refused = refusal(older, answer_of(122));
    let end = format!("and the answer is about block {}", answer_of(122).block_hash);
    assert!(refused.starts_with("it is of block ") && refused.ends_with(&end), "{refused}");
}

/// The other file of the book was made ten blocks before.
#[test]
fn inverse_an_older_snapshot_gives_its_own_height() {
    let older = Ages::read(&include_bytes!("../what-moved/block-112.dat")[..], None).unwrap();
    assert_eq!(older.height(), 112);
}

/// The bounds count: a coin of block 122 is 0 blocks old, one of block 121 is 1.
#[test]
fn derived_each_age_holds_those_above_it() {
    let ages = Ages::read(SNAPSHOT, None).unwrap();
    let counts = [0, 1, 2, 122, 123, u32::MAX].map(|age| ages.still_for(age).coin_count);
    assert_eq!(counts, [126, 125, 124, 0, 0, 0]);
}
