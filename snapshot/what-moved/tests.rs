use bitcoin2050_primitives::SerializedAmount;
use bitcoin2050_snapshot::{
    ReadProgress, SnapshotCoin, SnapshotMetadata, SnapshotReader, write_sorted_snapshot,
};

use super::false_file::more_than_can_exist;
use super::*;

const NEWER: &[u8] = include_bytes!("../../sample/utxo.dat");
const OLDER: &[u8] = include_bytes!("block-112.dat");

/// What is printed, and how it ends.
fn moves(older: &[u8], newer: &[u8]) -> (Vec<String>, Result<(), String>) {
    let mut output = Vec::new();
    let outcome = Side::open("older", older).and_then(|older| {
        let newer = Side::open("newer", newer)?;
        write_moves(older, newer, &mut output).map_err(|error| error.to_string())
    });
    (String::from_utf8(output).unwrap().lines().map(str::to_owned).collect(), outcome)
}

fn moved(older: &[u8], newer: &[u8]) -> Result<Vec<String>, String> {
    let (lines, outcome) = moves(older, newer);
    outcome.map(|()| lines)
}

#[test]
fn passing_what_went_and_what_came_is_listed() {
    let lines = moved(OLDER, NEWER).unwrap();
    let end = "5 spent, 16 made: the newest was of block 112, and is of block 122";
    assert_eq!(lines.last().unwrap(), end);
    let made =
        "+ 22ca7ea347ee7ec0707a3c44ce5b247b75ab50e0a77f6acb705e69eae182d9bd:0 0.50000000 BTC";
    assert!(lines.iter().any(|line| line == made), "{lines:?}");
    assert_eq!(lines.iter().filter(|line| line.starts_with("- ")).count(), 5);
}

#[test]
fn breaking_the_damaged_file_is_named() {
    let cut = &NEWER[..NEWER.len() - 1];
    let expected = "newer: snapshot, byte 8961: it ends inside a value";
    assert_eq!(moved(OLDER, cut).unwrap_err(), expected);
    let error = moved(b"coins of last year", NEWER).unwrap_err();
    assert!(error.starts_with("older: "), "{error}");
}

/// Byte 7 to 10 say the network: the same file, of another one.
#[test]
fn breaking_two_networks_are_not_compared() {
    let mut elsewhere = NEWER.to_vec();
    elsewhere[7..11].copy_from_slice(&[0xf9, 0xbe, 0xb4, 0xd9]);
    assert_eq!(moved(OLDER, &elsewhere).unwrap_err(), "these snapshots are of two networks");
}

#[test]
fn neutral_nothing_moved_between_a_file_and_itself() {
    let nothing = "0 spent, 0 made: the newest was of block 122, and is of block 122";
    assert_eq!(moved(NEWER, NEWER).unwrap(), [nothing]);
}

/// The two files were given in the wrong order: what came goes, and the end says so.
#[test]
fn inverse_the_other_way_round_what_came_goes_and_it_is_said() {
    let turned = |line: &String| match line.split_at_checked(1) {
        Some(("+", rest)) => format!("-{rest}"),
        Some(("-", rest)) => format!("+{rest}"),
        _ => "16 spent, 5 made: the newest was of block 122, and is of block 112".to_owned(),
    };
    let expected: Vec<String> = moved(OLDER, NEWER).unwrap().iter().map(turned).collect();
    let (lines, outcome) = moves(NEWER, OLDER);
    assert_eq!(lines, expected);
    assert_eq!(outcome.unwrap_err(), "older has the newest coin: should it come last?");
}

/// Two test networks that somebody started again from nothing: every coin of one seems spent, and nothing of this is true.
#[test]
fn breaking_two_chains_are_not_taken_for_two_days_of_one() {
    let elsewhere = more_than_can_exist(&[0x51]);
    let mut reader = SnapshotReader::open(elsewhere.as_slice()).unwrap();
    let metadata = SnapshotMetadata { coin_count: 2, ..*reader.metadata() };
    let (mut coins, mut entry) = (Vec::new(), SnapshotCoin::empty());
    for _ in 0..2 {
        reader.read_coin(&mut entry).unwrap();
        coins.push(entry.clone());
    }
    let elsewhere = write_sorted_snapshot(Vec::new(), &metadata, &mut coins).unwrap();
    for (older, newer) in [(NEWER, elsewhere.as_slice()), (&elsewhere, NEWER)] {
        let refusal = moves(older, newer).1.unwrap_err();
        assert_eq!(refusal, "no coin is in both: these are two chains");
    }
}

/// The older file was made on a branch that lost its last block since. Its coins seemed spent, those of the other block seemed made, and all was well.
#[test]
fn breaking_two_branches_are_not_taken_for_two_days_of_one() {
    let mut reader = SnapshotReader::open(OLDER).unwrap();
    let metadata = *reader.metadata();
    let (mut coins, mut entry) = (Vec::new(), SnapshotCoin::empty());
    while reader.read_coin(&mut entry).unwrap() == ReadProgress::CoinRead {
        coins.push(entry.clone());
    }
    let newest = coins.iter_mut().max_by_key(|entry| entry.coin.height).unwrap();
    newest.outpoint.txid[0] ^= 1;
    let lost = write_sorted_snapshot(Vec::new(), &metadata, &mut coins).unwrap();
    let expected = "newer has a coin of block 112 that older lacks, and this one goes up to block 112: these are two branches";
    assert_eq!(moves(&lost, NEWER).1.unwrap_err(), expected);
}

/// A snapshot without a coin, against the other: one file ends long before.
#[test]
fn inverse_everything_comes_after_nothing_and_goes_before_it() {
    let metadata = *SnapshotReader::open(NEWER).unwrap().metadata();
    let metadata = SnapshotMetadata { coin_count: 0, ..metadata };
    let nothing = write_sorted_snapshot(Vec::new(), &metadata, &mut []).unwrap();
    let last = |older, newer| moves(older, newer).0.pop().unwrap();
    assert!(last(&nothing, NEWER).starts_with("0 spent, 126 made: "));
    assert!(last(NEWER, &nothing).starts_with("126 spent, 0 made: "));
}

/// Ten blocks went by, each with its 50 bitcoins.
#[test]
fn derived_the_difference_is_what_was_mined_meanwhile() {
    let sats = |sign: &str| -> i64 {
        let lines = moved(OLDER, NEWER).unwrap();
        let amounts = lines.iter().filter(|line| line.starts_with(sign));
        amounts
            .map(|line| line.split(' ').nth(2).unwrap().parse::<SerializedAmount>().unwrap().0)
            .sum()
    };
    assert_eq!(sats("+ ") - sats("- "), 10 * 5_000_000_000);
}
