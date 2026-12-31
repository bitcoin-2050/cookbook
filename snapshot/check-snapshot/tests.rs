use std::fs;
use std::path::PathBuf;

use super::test_folder::TestFolder;
use super::*;

const ANSWER: &str = include_str!("../../sample/utxo.json");

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/utxo.dat")
}

fn answer() -> NodeAnswer {
    NodeAnswer::from_json(ANSWER).unwrap()
}

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, Box<dyn Error>>) -> String {
    outcome.err().unwrap().to_string()
}

#[test]
fn passing_the_snapshot_of_the_sample_is_true() {
    let verified = check(&sample(), Some(&answer())).unwrap();
    assert_eq!((verified.coin_count, name_of(verified.network)), (126, "regtest"));
}

/// Any byte: the hash covers every coin.
#[test]
fn breaking_one_byte_changed_is_found() {
    let folder = TestFolder::new("changed");
    let path = folder.0.join("utxo.dat");
    let whole = fs::read(sample()).unwrap();
    for position in (60..whole.len()).step_by(whole.len() / 20) {
        let mut changed = whole.clone();
        changed[position] ^= 1;
        fs::write(&path, changed).unwrap();
        let error = refusal(check(&path, Some(&answer())));
        // The hash of the coins, or a coin that cannot be read.
        let starts = ["one coin at least is false: ", "snapshot"];
        assert!(starts.iter().any(|start| error.starts_with(start)), "byte {position}: {error}");
    }
}

#[test]
fn breaking_another_hash_or_an_answer_without_it_is_refused() {
    let hash = answer().coins_hash.to_string();
    let other = NodeAnswer::from_json(&ANSWER.replace(&hash, &"ab".repeat(32))).unwrap();
    assert_eq!(
        refusal(check(&sample(), Some(&other))),
        "one coin at least is false: they add up to 46ffdfac…, and not to abababab…"
    );
    let fewer = NodeAnswer { coin_count: 125, ..answer() };
    let expected = "it announces 126 coins, and 125 are expected";
    assert_eq!(refusal(check(&sample(), Some(&fewer))), expected);
    assert_eq!(refusal(NodeAnswer::from_json("{}")), "the answer has no base_height");
    assert!(refusal(NodeAnswer::from_json("utxo")).starts_with("this is not JSON: "));
}

/// Nobody but its own node knows the block of the sample.
#[test]
fn breaking_without_an_answer_only_the_blocks_that_every_node_knows_will_do() {
    let error = refusal(check(&sample(), None));
    assert!(error.contains("give the answer of a node that you trust"), "{error}");
    assert!(error.ends_with("(without it: block 110, 200, 299)"), "{error}");
}

/// `curl … | check-snapshot /dev/stdin`: what a pipe gave once, it does not give again.
#[cfg(unix)]
#[test]
fn neutral_a_file_that_comes_through_a_pipe_is_checked_too() {
    let folder = TestFolder::new("pipe");
    let pipe = folder.0.join("pipe");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let writer = std::thread::spawn({
        let pipe = pipe.clone();
        move || fs::write(pipe, fs::read(sample()).unwrap())
    });
    assert_eq!(check(&pipe, Some(&answer())).unwrap().coin_count, 126);
    writer.join().unwrap().unwrap();
}

#[test]
fn breaking_a_file_that_is_too_short_is_told() {
    let folder = TestFolder::new("short");
    let path = folder.0.join("utxo.dat");
    fs::write(&path, &fs::read(sample()).unwrap()[..50]).unwrap();
    assert_eq!(refusal(check(&path, Some(&answer()))), "this is too short for a snapshot");
    // Windows opens no folder at all.
    let folder = refusal(check(&folder.0, Some(&answer())));
    let expected = if cfg!(unix) { "Is a directory" } else { "denied" };
    assert!(folder.contains(expected), "{folder}");
}

/// On one line, in another order, and inside the answer of the HTTP interface.
#[test]
fn neutral_the_answer_is_read_however_it_is_written() {
    let one_line = ANSWER.replace('\n', "");
    let in_result = format!("{{\"id\":1,\"error\":null,\"result\":{one_line}}}");
    for text in [&one_line, &in_result] {
        assert_eq!(NodeAnswer::from_json(text).unwrap(), answer());
    }
}

#[test]
fn inverse_the_block_of_the_file_is_that_of_the_answer() {
    let verified = check(&sample(), Some(&answer())).unwrap();
    assert_eq!(verified.base_block_hash, answer().block_hash);
}

#[test]
fn derived_the_count_is_the_one_the_node_wrote() {
    assert!(ANSWER.contains("\"coins_written\": 126,"));
    assert_eq!(check(&sample(), Some(&answer())).unwrap().coin_count, 126);
}
