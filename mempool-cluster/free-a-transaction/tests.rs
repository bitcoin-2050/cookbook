use child::{CHILD_WEIGHT_UNITS, LEAST_SATS, MOST_SATS};
use mempool::next_block;
use order::Thing;

use super::*;

/// Three alone, from the best paid to the least, and room for two and a child.
const MEMPOOL: &str = r#"{
    "aa": {"weight": 600, "fees": {"base": 0.00006000}, "depends": []},
    "bb": {"weight": 600, "fees": {"base": 0.00003000}, "depends": []},
    "cc": {"weight": 600, "fees": {"base": 0.00000100}, "depends": []}
}"#;
const ROOM: i64 = 600 + 600 + CHILD_WEIGHT_UNITS;

fn waiting() -> Waiting {
    Waiting::from_answer(MEMPOOL.as_bytes()).unwrap()
}

fn answer_for(txid: &str, room: i64) -> Answer {
    let waiting = waiting();
    let place = waiting.place_of(txid).unwrap();
    fee_of_the_child(&waiting.transactions, place, room).unwrap()
}

fn paid_for(txid: &str, room: i64) -> i64 {
    match answer_for(txid, room) {
        Answer::Pay(fee_sats) => fee_sats,
        other => panic!("{other:?}"),
    }
}

#[test]
fn passing_the_child_pays_what_both_need_to_pass_the_others() {
    let fee_sats = paid_for("cc", ROOM);
    // Together they pay as much for their weight as `bb`, which they leave behind.
    let together = (100 + fee_sats) as f64 / (600 + CHILD_WEIGHT_UNITS) as f64;
    assert!((together - 5.0).abs() < 0.01, "{fee_sats}");
}

#[test]
fn breaking_what_cannot_be_answered_is_refused() {
    let words = waiting().place_of("dd").unwrap_err();
    assert_eq!(words, "dd: this transaction does not wait");
    let words = run(&["mempool.json".into()]).unwrap_err().to_string();
    assert_eq!(words, "usage: free-a-transaction <mempool.json> <txid> [weight units]");
    // The block is too small for both, whatever the child pays.
    assert_eq!(answer_for("cc", 600), Answer::NoReasonableFee);
}

/// `count` in all, that hang together by the first one, and one more that has nothing to do with them. The last of the family pays nothing.
fn family_of(count: usize, takes: i64) -> Vec<Thing> {
    let mut family = vec![Thing { brings: 10_000, takes, needs: vec![] }];
    family.extend((2..count).map(|_| Thing { brings: 10_000, takes, needs: vec![0] }));
    family.push(Thing { brings: 0, takes, needs: vec![0] });
    family.push(Thing { brings: 10_000, takes, needs: vec![] });
    family
}

/// Nodes let 64 hang together. The child would be one more, and they would refuse it, whatever it pays.
#[test]
fn breaking_a_family_that_is_full_takes_no_child() {
    let room_without_the_last = |family: &[Thing]| {
        family.iter().map(|each| each.takes).sum::<i64>() - family[0].takes + CHILD_WEIGHT_UNITS
    };
    let answer = |count: usize, takes: i64| {
        let family = family_of(count, takes);
        fee_of_the_child(&family, count - 1, room_without_the_last(&family)).unwrap()
    };
    assert!(matches!(answer(63, 600), Answer::Pay(_)));
    assert_eq!(answer(64, 600), Answer::GroupIsFull { count: 64, virtual_bytes: 9_600 });
    // Two large ones and a child are 101,000 virtual bytes, or a little more.
    let largest = (MOST_VIRTUAL_BYTES_TOGETHER * 4 - CHILD_WEIGHT_UNITS) / 2;
    assert!(matches!(answer(2, largest), Answer::Pay(_)));
    let full = Answer::GroupIsFull { count: 2, virtual_bytes: 100_891 };
    assert_eq!(answer(2, largest + 1), full);
}

/// The answer of the program, for a file as the one of a node.
#[test]
fn breaking_a_family_that_is_full_is_told_in_words() {
    let children: String = (1..64)
        .map(|n| format!(r#","b{n}":{{"weight":400,"fees":{{"base":0.000001}},"depends":["aa"]}}"#))
        .collect();
    let mempool =
        format!(r#"{{"aa":{{"weight":800,"fees":{{"base":0.000001}},"depends":[]}}{children}}}"#);
    let file = std::env::temp_dir().join(format!("full-family-{}.json", std::process::id()));
    std::fs::write(&file, mempool).unwrap();
    let error = run(&[file.clone().into(), "b7".into(), "5000".into()]).unwrap_err().to_string();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(
        error,
        "no child can help: 64 transactions hang together with it, itself included, in 6500 virtual bytes. \
         Nodes refuse more than 64, or more than 101000 virtual bytes. Wait until some are mined"
    );
}

#[test]
fn neutral_a_transaction_that_gets_in_alone_needs_no_child() {
    assert_eq!(answer_for("aa", ROOM), Answer::NoChildNeeded);
    assert_eq!(answer_for("cc", 1_800), Answer::NoChildNeeded);
}

#[test]
fn inverse_one_satoshi_less_leaves_it_out() {
    let transactions = waiting().transactions;
    let fee_sats = paid_for("cc", ROOM);
    for (brings, is_in) in [(fee_sats, true), (fee_sats - 1, false), (MOST_SATS, true)] {
        let mut with_child = transactions.clone();
        with_child.push(Thing { brings, takes: CHILD_WEIGHT_UNITS, needs: vec![2] });
        assert_eq!(next_block(&with_child, ROOM).unwrap().contains(&2), is_in, "{brings}");
    }
}

#[test]
fn derived_a_child_that_waits_already_counts() {
    let with_child = MEMPOOL.trim_end_matches("\n}").to_owned()
        + r#", "dd": {"weight": 400, "fees": {"base": 0.00009}, "depends": ["cc"]}}"#;
    let waiting = Waiting::from_answer(with_child.as_bytes()).unwrap();
    let place = waiting.place_of("cc").unwrap();
    let answer = fee_of_the_child(&waiting.transactions, place, ROOM).unwrap();
    assert_eq!(answer, Answer::NoChildNeeded);
}

/// Nobody is in the way but for a few satoshis: nodes still want the child to pay for its own way.
#[test]
fn derived_the_child_pays_what_nodes_ask_to_pass_it_on() {
    let alone = [
        Thing { brings: 0, takes: 600, needs: vec![] },
        Thing { brings: 1, takes: 600, needs: vec![] },
    ];
    let answer = fee_of_the_child(&alone, 0, 600 + CHILD_WEIGHT_UNITS).unwrap();
    assert_eq!(answer, Answer::Pay(LEAST_SATS));
}
