use bitcoin2050_block_template::BlockTemplate;

use super::*;
use crate::payouts::{Shares, share};

#[cfg(unix)]
#[path = "../../zstd/shared/one_piece.rs"]
mod one_piece;

const MINERS: &str = include_str!("miners.csv");
const POOL: &str = "bcrt1pj4js0pyup4wrukyc42cusp0cezys6p8whxxr45zrjmqdrn8h8euqn4q7mu";
const NOW: UnixTimeSeconds = UnixTimeSeconds::new(1_800_000_000);

fn paid_block(miners: &[Miner], owed: &Owed) -> (BlockTemplate, Shares) {
    let (chain, verifier) = (MemoryChain::new(), SignatureVerifier::new());
    let scripts = ScriptExecutionCache::new();
    let builder = TemplateBuilder::new(&chain, &verifier, &scripts);
    let pool_script = script_of(POOL).unwrap();
    shared_block(&builder, &NoTransaction, miners, owed, &pool_script, NOW).unwrap()
}

fn miners_of(works: &[u64]) -> Vec<Miner> {
    let mut miners = read_miners(MINERS).unwrap();
    miners.truncate(works.len());
    for (miner, work) in miners.iter_mut().zip(works) {
        miner.work = *work;
    }
    miners
}

/// What the pool owes to these miners, in their order.
fn owed_to(miners: &[Miner], sats: &[u64]) -> Owed {
    miners.iter().map(|miner| miner.address.clone()).zip(sats.iter().copied()).collect()
}

#[test]
fn passing_each_miner_is_paid_for_its_work() {
    let miners = read_miners(MINERS).unwrap();
    let (template, shares) = paid_block(&miners, &Owed::new());
    let outputs = &template.to_block().transactions[0].outputs;
    // The pool, the ninety-six miners who have enough, and the output that commits to the witnesses.
    assert_eq!(outputs.len(), 1 + 96 + 1);
    assert_eq!(outputs[1].script_pubkey, *miners[0].script);
    assert_eq!(outputs[1].value.0, shares.sats[0].cast_signed());

    let shares = share(1_000_000, &miners_of(&[3, 1]), &Owed::new()).unwrap();
    assert_eq!((shares.sats, shares.pool_sats), (vec![742_500, 247_500], 10_000));
}

/// Without its line of titles, the file has as many miners: the first one is paid as the others are.
#[test]
fn passing_the_line_of_titles_may_be_missing() {
    let without_titles = MINERS.split_once('\n').unwrap().1;
    let (with, without) = (read_miners(MINERS).unwrap(), read_miners(without_titles).unwrap());
    assert_eq!((with.len(), without.len()), (100, 100));
    assert_eq!(with[0].address, without[0].address);
    let other_titles = MINERS.replacen("address,work", "miner,shares", 1);
    let refusal = read_miners(&other_titles).err().unwrap();
    assert_eq!(refusal, "line 1: `shares` is not a whole number");
}

#[test]
fn breaking_a_list_that_would_lose_money_is_refused() {
    let refusal = |line: &str| read_miners(&format!("address,work\n{line}")).err().unwrap();
    assert_eq!(refusal(POOL), "line 2: `address,work` is expected");
    assert_eq!(refusal(&format!("{POOL},much")), "line 2: `much` is not a whole number");
    assert_eq!(refusal(&format!("{POOL},-1")), "line 2: `-1` is not a whole number");
    let twice = format!("{POOL},1\n{POOL},2");
    assert_eq!(refusal(&twice), format!("line 3: `{POOL}` is there twice"));
    let elsewhere = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
    assert_eq!(
        refusal(&format!("{elsewhere},1")),
        format!("line 2: `{elsewhere}` is an address of another network, not of regtest")
    );
    let refusal = share(5_000_000_000, &miners_of(&[0, 0]), &Owed::new()).unwrap_err();
    assert_eq!(refusal, "nobody worked");
}

/// The disk has damaged the list: added to a share, this debt went round to nothing, and somebody lost what they had earned.
#[test]
fn breaking_a_debt_larger_than_all_the_money_is_refused() {
    let miners = miners_of(&[1, 1]);
    let refusal = |sats: &[u64]| share(5_000_000_000, &miners, &owed_to(&miners, sats));
    for sats in [[u64::MAX, 1], [2_100_000_000_000_001, 0]] {
        let words = format!(
            "{} sat owed to {}: this makes more than all the bitcoins, so the list of what is owed is damaged",
            sats[0], miners[0].address
        );
        assert_eq!(refusal(&sats).unwrap_err(), words);
    }
    let shares = refusal(&[2_100_000_000_000_000, 0]).unwrap();
    assert_eq!((shares.sats, shares.pool_sats), (vec![0, 2_475_000_000], 2_525_000_000));
    assert_eq!(shares.owed, owed_to(&miners[..1], &[2_100_002_475_000_000]));
}

/// An address may be written in capitals, as in a QR code: it is the same miner, and what the pool owes to it is found again.
#[test]
fn breaking_one_address_in_two_spellings_is_one_miner() {
    let capitals = POOL.to_uppercase();
    let refusal = read_miners(&format!("{POOL},1\n{capitals},2")).err().unwrap();
    assert_eq!(refusal, format!("line 2: `{capitals}` is there twice"));
    assert_eq!(read_miners(&format!("{capitals},2")).unwrap()[0].address, POOL);
}

/// 8,910 satoshis are too few to send. The pool keeps them, writes it down, and pays them with the next ones.
#[test]
fn neutral_who_did_not_work_enough_waits_and_is_paid_later() {
    let miners = miners_of(&[991, 9]);
    let first = share(1_000_000, &miners, &Owed::new()).unwrap();
    assert_eq!((first.sats, first.pool_sats), (vec![981_090, 0], 18_910));
    assert_eq!(first.owed, owed_to(&miners[1..], &[8_910]));
    let second = share(1_000_000, &miners, &first.owed).unwrap();
    assert_eq!((second.sats, second.pool_sats), (vec![981_090, 17_820], 1_090));
    assert_eq!(second.owed, Owed::new());
}

/// Whoever left is still owed what they had, and the pool never pays more than the block gives.
#[test]
fn neutral_what_is_owed_is_never_forgotten() {
    let miners = miners_of(&[1, 1, 1]);
    let gone = owed_to(&miners[2..], &[9_999]);
    assert_eq!(share(1_000_000, &miners[..2], &gone).unwrap().owed, gone);

    let too_much = owed_to(&miners, &[600_000, 600_000, 0]);
    let shares = share(1_000_000, &miners, &too_much).unwrap();
    assert_eq!((shares.sats, shares.pool_sats), (vec![930_000, 0, 0], 70_000));
    assert_eq!(shares.owed, owed_to(&miners[1..], &[930_000, 330_000]));
}

/// Whoever may write in the folder leads what we write over a file of ours: the name that it has until it is whole is easy to guess.
#[cfg(unix)]
#[test]
fn breaking_a_link_beside_the_file_is_not_followed() {
    let folder = std::env::temp_dir().join(format!("pool-payouts-link-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let (path, thesis) = (folder.join("owed.csv"), folder.join("thesis"));
    fs::write(&thesis, "years of work").unwrap();
    let unfinished = format!("{}.{}.unfinished", path.display(), std::process::id());
    std::os::unix::fs::symlink(&thesis, unfinished).unwrap();
    write_owed(path.to_str().unwrap(), &Owed::new()).unwrap();
    assert_eq!(fs::read_to_string(&thesis).unwrap(), "years of work");
    assert!(!path.is_symlink());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
    fs::remove_dir_all(&folder).unwrap();
}

/// Somebody left with 50,000 satoshis that no block had room for. They work no more, and the next block pays them.
#[test]
fn passing_who_left_with_enough_is_paid_in_the_next_block() {
    let mut miners = miners_of(&[3, 1, 0, 0]);
    let gone = miners.split_off(2);
    let mut owed = owed_to(&gone, &[50_000, 9_999]);
    let file = std::env::temp_dir().join(format!("pool-payouts-left-{}.csv", std::process::id()));
    let file = file.to_str().unwrap();
    owed.extend(owed_to(&miners[..1], &[7])); // who works still is there once
    write_owed(file, &owed).unwrap();
    let (owed, owed_miners) = read_owed(file).unwrap();
    fs::remove_file(file).unwrap();
    add_those_who_left(&mut miners, owed_miners, &owed);
    let (template, shares) = paid_block(&miners, &owed);
    assert_eq!((shares.sats.len(), shares.sats[2]), (3, 50_000));
    assert_eq!(shares.owed, owed_to(&gone[1..], &[9_999]));
    let last = &template.coinbase.outputs[3];
    assert_eq!((last.value.0, last.script_pubkey == *miners[2].script), (50_000, true));
}

/// Saved by Excel as "CSV UTF-8", in a country where a comma is in the numbers.
#[test]
fn neutral_the_table_of_a_spreadsheet_is_the_same_table() {
    let miners = |table: &str| -> Vec<(String, u64)> {
        let miners = read_miners(table).unwrap().into_iter();
        miners.map(|miner| (miner.address, miner.work)).collect()
    };
    let saved = format!("\u{feff}{}", MINERS.replace(',', ";").replace('\n', "\r\n"));
    assert_eq!(miners(&saved), miners(MINERS));
    assert_eq!(miners(&format!("\u{feff}{POOL},5")), [(POOL.to_owned(), 5)]);
}

#[test]
fn inverse_the_outputs_add_up_to_the_reward() {
    for count in [1, 2, 7, 100] {
        let mut miners = read_miners(MINERS).unwrap();
        miners.truncate(count);
        let owed = owed_to(&miners, &[5_000; 100]);
        let (template, _) = paid_block(&miners, &owed);
        let paid: i64 = template.coinbase.outputs.iter().map(|output| output.value.0).sum();
        assert_eq!(paid, template.coinbase_value.value().cast_signed(), "{count}");
    }
}

/// What everybody received and is still owed, after ten blocks: the work of each, and nothing lost on the way.
#[test]
fn derived_ten_blocks_pay_what_each_one_earned() {
    let miners = miners_of(&[5_000, 40, 7]);
    let (mut owed, mut received) = (Owed::new(), [0; 3]);
    for _ in 0..10 {
        let shares = share(1_000_000, &miners, &owed).unwrap();
        for (total, sats) in received.iter_mut().zip(&shares.sats) {
            *total += sats;
        }
        owed = shares.owed;
    }
    for (miner, received) in miners.iter().zip(received) {
        let earned = 10 * (990_000 * miner.work / 5_047);
        assert_eq!(received + owed.get(&miner.address).copied().unwrap_or(0), earned);
    }
}

#[test]
fn inverse_what_is_owed_is_read_as_it_was_written() {
    let file = std::env::temp_dir().join(format!("pool-payouts-{}.csv", std::process::id()));
    let file = file.to_str().unwrap();
    assert_eq!(read_owed(file).unwrap().0, Owed::new()); // the first time, there is no file
    let owed = owed_to(&miners_of(&[1, 1, 1]), &[1, 9_999, 330_000]);
    write_owed(file, &owed).unwrap();
    assert_eq!(read_owed(file).unwrap().0, owed);
    fs::remove_file(file).unwrap();
}

#[test]
fn derived_the_room_kept_grows_with_the_miners() {
    let weight_of = |count: usize| {
        let mut miners = read_miners(MINERS).unwrap();
        miners.truncate(count);
        paid_block(&miners, &Owed::new()).0.selection_weight.value()
    };
    // An output of a miner weighs from 124 to 172 units.
    assert!(weight_of(100) >= weight_of(1) + 99 * 124);
}

/// Two programs that write in one log: no line is in the middle of another.
#[cfg(unix)]
#[test]
fn derived_an_error_leaves_in_one_piece() {
    let first = one_piece::first_piece_of(|| {
        command_line::ended("till", Err("prices.csv: line 7 has no price".into()))
    });
    assert_eq!(first, "till: prices.csv: line 7 has no price\n");
}
