use std::fs;
use std::path::{MAIN_SEPARATOR, PathBuf};

use bitcoin2050_consensus::check_proof_of_work;
use bitcoin2050_primitives::{BlockHeader, hex};

use super::*;

const NOW: UnixTimeSeconds = UnixTimeSeconds::new(1_900_000_000);

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/headers.hex")
}

fn headers() -> Vec<BlockHeader> {
    read_headers(&sample()).unwrap()
}

fn check(headers: Vec<BlockHeader>) -> Result<CheckedChain, String> {
    CheckedChain::check(headers, &ChainParameters::REGTEST, NOW)
}

/// A folder of files, one for each source, removed at the end.
struct Sources(PathBuf);

impl Sources {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let folder =
            std::env::temp_dir().join(format!("check-headers-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for (file, text) in files {
            fs::write(folder.join(file), text).unwrap();
        }
        Self(folder)
    }

    /// What the program says of these files, without the folder in front of each name.
    fn follow(&self, files: &[&str]) -> (String, Result<(), String>) {
        self.follow_on(&ChainParameters::REGTEST, files)
    }

    fn follow_on(&self, network: &ChainParameters, files: &[&str]) -> (String, Result<(), String>) {
        let files: Vec<String> =
            files.iter().map(|file| self.0.join(file).to_str().unwrap().to_owned()).collect();
        let mut output = Vec::new();
        let outcome = follow_the_most_work(&files, network, NOW, &mut output);
        let output = String::from_utf8(output).unwrap();
        let folder = format!("{}{MAIN_SEPARATOR}", self.0.display());
        (output.replace(&folder, ""), outcome.map_err(|error| error.to_string()))
    }
}

impl Drop for Sources {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passing_the_chain_of_the_sample_is_accepted_to_its_end() {
    let chain = check(headers()).unwrap();
    let last_line = include_str!("../../sample/chain.txt").lines().last().unwrap();
    let height = chain.height();
    assert_eq!(format!("{height} {}", chain.hash_at(height).unwrap()), last_line);
}

/// A source that lies, one that is empty, and one that is not there: the good one is followed all the same.
#[test]
fn passing_the_good_source_is_followed_whatever_the_others_send() {
    let good = fs::read_to_string(sample()).unwrap();
    let cut = good.replacen('\n', "\nnot a header\n", 1);
    let sources = Sources::new("good", &[("good", &good), ("cut", &cut), ("empty", "")]);
    let (output, outcome) = sources.follow(&["cut", "empty", "missing", "good"]);
    let tip = headers().last().unwrap().block_hash();
    let expected = [
        "cut: refused: cut, line 2: not a header in hexadecimal".to_owned(),
        "empty: refused: no header".to_owned(),
        format!("missing: refused: missing: {}", fs::read("missing").unwrap_err()),
        "good: height 122, 246 hashes of work".to_owned(),
        format!("follow good: its last block is {tip}"),
    ];
    assert_eq!(output.lines().collect::<Vec<_>>(), expected);
    assert_eq!(outcome, Ok(()));
    let (_, outcome) = sources.follow(&["cut", "empty"]);
    assert_eq!(outcome.unwrap_err(), "no file has a chain to follow");
}

#[test]
fn breaking_a_header_out_of_place_or_without_its_work_is_refused() {
    let mut without_one = headers();
    without_one.remove(50);
    assert_eq!(check(without_one).unwrap_err(), "header 50 does not follow header 49");

    // Another nonce, until the hash is too high.
    let mut without_work = headers();
    let last = without_work.last_mut().unwrap();
    while check_proof_of_work(last, ChainParameters::REGTEST.consensus()).is_ok() {
        last.nonce += 1;
    }
    let error = check(without_work).unwrap_err();
    assert!(error.starts_with("header 122: its hash "), "{error}");
    assert!(error.ends_with("of its difficulty 0x207fffff: the work was not done"), "{error}");
}

#[test]
fn breaking_the_chain_of_another_network_is_refused() {
    let error = CheckedChain::check(headers(), &ChainParameters::MAINNET, NOW).unwrap_err();
    assert_eq!(error, "the first header is not that of this network");
    assert_eq!(
        parameters_of("moonnet").unwrap_err(),
        "no network is called `moonnet`: it is mainnet, testnet4, signet or regtest"
    );
}

/// The first block of the main network, alone: every rule is followed, and nobody should follow it.
#[test]
fn breaking_a_chain_with_too_little_work_is_not_followed() {
    let first = "0100000000000000000000000000000000000000000000000000000000000000000000003ba3edfd7a7b12\
                 b27ac72c3e67768f617fc81bc3888a51323a9fb8aa4b1e5e4a29ab5f49ffff001d1dac2b7c";
    let sources = Sources::new("alone", &[("alone", first)]);
    let (output, outcome) = sources.follow_on(&ChainParameters::MAINNET, &["alone"]);
    let words = "alone: height 0, 4295032833 hashes of work, too few: not the whole chain\n";
    assert_eq!(output, words);
    assert_eq!(outcome.unwrap_err(), "no file has a chain to follow");

    let first = BlockHeader::decode_exact(&hex::decode(first).unwrap()).unwrap();
    let chain = CheckedChain::check(vec![first], &ChainParameters::MAINNET, NOW).unwrap();
    assert!(!chain.is_whole);
    let error = CheckedChain::check_whole(vec![first], &ChainParameters::MAINNET, NOW).unwrap_err();
    assert_eq!(error, "these headers are not the whole chain, or not the real one");
}

#[test]
fn neutral_the_hour_does_not_change_the_answer_once_the_blocks_are_past() {
    let later = UnixTimeSeconds::new(NOW.seconds() + 1_000_000);
    let chain = CheckedChain::check(headers(), &ChainParameters::REGTEST, later).unwrap();
    assert_eq!(chain, check(headers()).unwrap());
}

#[test]
fn neutral_an_empty_line_at_the_end_is_no_fault() {
    let text = fs::read_to_string(sample()).unwrap() + "\n\r\n";
    let sources = Sources::new("lines", &[("headers", &text)]);
    assert_eq!(read_headers(&sources.0.join("headers")).unwrap(), headers());
}

#[test]
fn inverse_a_shorter_chain_has_less_work_and_is_not_followed() {
    let good = fs::read_to_string(sample()).unwrap();
    let short: String = good.lines().take(100).map(|line| format!("{line}\n")).collect();
    let sources = Sources::new("short", &[("whole", &good), ("short", &short)]);
    for order in [["whole", "short"], ["short", "whole"]] {
        assert!(sources.follow(&order).0.contains("follow whole: "));
    }
}

#[test]
fn derived_the_work_is_the_sum_of_that_of_each_block() {
    // A block of regtest takes two hashes on average.
    assert_eq!(check(headers()).unwrap().work.hashes(), 2 * 123);
}
