use std::io::{self, Read};

use bitcoin2050_consensus::ChainParameters;

use super::*;

const BLOCKS: &str = include_str!("../../sample/blocks.hex");

fn lines() -> Vec<String> {
    BLOCKS.lines().map(str::to_owned).collect()
}

/// The last height, and the number of coins that are left.
fn verdict_on(lines: &[String]) -> Result<(u32, usize), String> {
    let chain = validate(lines.join("\n").as_bytes(), &ChainParameters::REGTEST)?;
    Ok((chain.height, chain.coins.coin_count()))
}

/// The last two digits of a block, those of its last lock time.
fn changed(line: &str) -> String {
    let end = if line.ends_with('0') { '1' } else { '0' };
    format!("{}{end}", &line[..line.len() - 1])
}

/// The first three blocks of a signet of one's own, whose challenge is `51`: a node made them with `-signetchallenge=51`.
const OWN_SIGNET: [&str; 3] = [
    "0100000000000000000000000000000000000000000000000000000000000000000000003ba3edfd7a7b12b27ac72c3e67768f617fc81bc3888a51323a9fb8aa4b1e5e4a008f4d5fae77031e8ad222030101000000010000000000000000000000000000000000000000000000000000000000000000ffffffff4d04ffff001d0104455468652054696d65732030332f4a616e2f32303039204368616e63656c6c6f72206f6e206272696e6b206f66207365636f6e64206261696c6f757420666f722062616e6b73ffffffff0100f2052a01000000434104678afdb0fe5548271967f1a67130b7105cd6a828e03909a67962e0ea1f61deb649f6bc3f4cef38c4f35504e51ec112de5c384df7ba0b8d578a4c702b6bf11d5fac00000000",
    "00000020f61eee3b63a380a477a063af32b2bbc97c9ff9f01f2c4225e973988108000000beb62fc002597b8b5f8b92d6cef6644edfb93f2185e6272d86ef2b5768addc0ec2ae356bae77031e1dc7010001020000000001010000000000000000000000000000000000000000000000000000000000000000ffffffff025100feffffff0200f2052a01000000160014751e76e8199196d454941c45d1b3a323f1433bd60000000000000000266a24aa21a9ede2f61c3f71d1defd3fa999dfa36953755c690689799962b48bebd836974e8cf90120000000000000000000000000000000000000000000000000000000000000000000000000",
    "00000020d882a980f1bbf03e0721a8474dbc1ca7b559ff98f8303cb2b6a1275df20100003fe1ec6f3de694dd30569beeedb1d38461350011f216998eb0983a3ea967f55ec3ae356bae77031e6973300001020000000001010000000000000000000000000000000000000000000000000000000000000000ffffffff025200feffffff0200f2052a01000000160014751e76e8199196d454941c45d1b3a323f1433bd60000000000000000266a24aa21a9ede2f61c3f71d1defd3fa999dfa36953755c690689799962b48bebd836974e8cf90120000000000000000000000000000000000000000000000000000000000000000001000000",
];

/// A signet of one's own starts as the public one does, and answers to another challenge.
#[test]
fn passing_a_signet_of_ones_own_is_judged_by_its_challenge() {
    let verdict_under = |network: &str| {
        let (_, parameters) = network_called(network)?;
        validate(OWN_SIGNET.join("\n").as_bytes(), parameters).map(|chain| chain.height)
    };
    assert_eq!(verdict_under("signet:51"), Ok(2));
    for another in ["signet", "signet:6a", "signet:00"] {
        let refusal = verdict_under(another).unwrap_err();
        assert!(refusal.contains("at height 1: the signet solution fails"), "{another}: {refusal}");
    }
    for nothing in ["signet:", "signet:5", "signet:zz"] {
        assert!(verdict_under(nothing).unwrap_err().starts_with(nothing));
    }
}

#[test]
fn passing_the_blocks_of_the_sample_are_a_valid_chain() {
    let (height, coin_count) = verdict_on(&lines()).unwrap();
    let counted = include_str!("../../sample/coins.json");
    assert_eq!(height, 122);
    assert!(counted.contains(&format!("\"txouts\": {coin_count},")), "{coin_count}");
}

#[test]
fn breaking_a_block_changed_missing_or_out_of_place_is_refused() {
    let mut damaged = lines();
    damaged[113] = changed(&damaged[113]);
    let error = verdict_on(&damaged).unwrap_err();
    assert!(error.contains(" at height 113: ") && error.ends_with("(bad-txnmrklroot)"), "{error}");

    for height in [60, 70] {
        let mut missing = lines();
        missing.remove(height);
        let error = verdict_on(&missing).unwrap_err();
        assert!(error.contains(&format!(" at height {height}: it does not follow ")), "{error}");
    }
}

#[test]
fn breaking_a_chain_without_its_first_block_is_refused() {
    let error = verdict_on(&lines()[1..]).unwrap_err();
    assert_eq!(
        error,
        "block 07a213f4bb79a157faffd82fd85728a7a80790fb0c0f2b5083e6472827ff3b2d given as the genesis block, which is 0f9188f13cb7b2c71f2a335e3a4fc328bf5beb436012afca590b1a11466e2206"
    );
    assert_eq!(verdict_on(&[]).unwrap_err(), "there is no block");
}

#[test]
fn breaking_a_line_that_is_no_block_is_numbered() {
    let mut wrong = lines();
    wrong[2].replace_range(2..3, "x");
    assert_eq!(verdict_on(&wrong).unwrap_err(), "line 3: character 3 is not a hexadecimal digit");
    wrong[2] = "00ff".to_owned();
    assert!(verdict_on(&wrong).unwrap_err().starts_with("line 3: "));
}

/// Nobody has to have the memory for what a stranger wrote on one line.
#[test]
fn breaking_a_line_longer_than_any_block_is_not_read_whole() {
    let endless = BufReader::new(io::repeat(b'0').take(100 << 20));
    let refused = validate(endless, &ChainParameters::REGTEST).err();
    assert_eq!(refused.as_deref(), Some("line 1: longer than any block"));
}

#[test]
fn neutral_empty_lines_and_the_ends_of_lines_of_windows_change_nothing() {
    let edited = format!("\n{}\n\n", lines().join("\r\n\r\n"));
    let chain = validate(edited.as_bytes(), &ChainParameters::REGTEST).unwrap();
    assert_eq!((chain.height, chain.coins.coin_count()), (122, 126));
}

#[test]
fn neutral_the_first_block_alone_leaves_no_coin() {
    assert_eq!(verdict_on(&lines()[..1]), Ok((0, 0)));
}

#[test]
fn inverse_a_chain_cut_anywhere_is_valid_up_to_there() {
    for length in [2, 50, 101, 122] {
        assert_eq!(verdict_on(&lines()[..length]).unwrap().0, length as u32 - 1);
    }
}

/// Without a payment, each block leaves one coin: its subsidy.
#[test]
fn derived_blocks_without_payments_leave_one_coin_each() {
    assert_eq!(verdict_on(&lines()[..=110]), Ok((110, 110)));
}
