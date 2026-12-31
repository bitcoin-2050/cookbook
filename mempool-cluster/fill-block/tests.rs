use super::*;

const MEMPOOL: &str = include_str!("../../sample/mempool.json");

fn waiting() -> Waiting {
    Waiting::from_answer(MEMPOOL.as_bytes()).unwrap()
}

/// The parent that pays little, and its child that pays a lot.
fn family(waiting: &Waiting) -> (usize, usize) {
    let child = waiting.transactions.iter().position(|each| !each.needs.is_empty()).unwrap();
    (waiting.transactions[child].needs[0], child)
}

fn refusal(answer: &str) -> String {
    Waiting::from_answer(answer.as_bytes()).err().unwrap().to_string()
}

/// One that pays little, and `count` that spend it and pay well.
fn linked(count: usize) -> String {
    let children: String = (0..count)
        .map(|n| format!(r#","b{n}":{{"weight":400,"fees":{{"base":0.0001}},"depends":["aa"]}}"#))
        .collect();
    format!(r#"{{"aa":{{"weight":800,"fees":{{"base":0.000001}},"depends":[]}}{children}}}"#)
}

#[test]
fn passing_every_transaction_fits_in_a_whole_block() {
    let waiting = waiting();
    let block = next_block(&waiting.transactions, USUAL_ROOM_WEIGHT_UNITS).unwrap();
    assert_eq!(block.len(), waiting.transactions.len());
    let place_of = |wanted: usize| block.iter().position(|&place| place == wanted).unwrap();
    let (parent, child) = family(&waiting);
    assert!(place_of(parent) < place_of(child), "a parent comes before its child");
}

/// An older node lets more transactions hang together than the crate puts in order at once.
#[test]
fn passing_the_mempool_of_an_older_node_fills_a_block_too() {
    for count in [64, 200] {
        let waiting = Waiting::from_answer(linked(count).as_bytes()).unwrap();
        let block = next_block(&waiting.transactions, 800 + 400 * 50).unwrap();
        assert_eq!(block.len(), 51, "{count}");
        assert_eq!(waiting.txids[block[0]], "aa");
    }
}

#[test]
fn breaking_an_answer_that_is_not_a_mempool_is_refused() {
    assert_eq!(refusal("[]"), "this is not a list of transactions");
    let orphan = r#"{"aa":{"weight":400,"fees":{"base":0.00001},"depends":["bb"]}}"#;
    assert_eq!(
        refusal(orphan),
        "aa: it spends one that does not wait. Ask for `getrawmempool true`"
    );
    let names_alone = r#"{"aa":{}}"#;
    assert_eq!(refusal(names_alone), "aa: no fee. Ask for `getrawmempool true`");
}

/// Five thousand fees of 20 million bitcoins each: their sum went round, or stopped at the largest number, without a word.
#[test]
fn breaking_fees_that_no_sum_can_count_are_refused() {
    let answer = |count: usize, bitcoins: f64| {
        let each =
            |n| format!(r#""{n:04x}":{{"weight":400,"fees":{{"base":{bitcoins}}},"depends":[]}}"#);
        format!("{{{}}}", (0..count).map(each).collect::<Vec<_>>().join(","))
    };
    let expected = "the fees of this list add up to more bitcoins than there are";
    assert_eq!(refusal(&answer(5_000, 20_000_000.0)), expected);
    assert_eq!(refusal(&answer(2, 10_500_000.1)), expected);
    let all_of_them = Waiting::from_answer(answer(2, 10_500_000.0).as_bytes()).unwrap();
    assert_eq!(next_block(&all_of_them.transactions, 800).unwrap().len(), 2);
}

/// What the node said is in the file, and the person reads it.
#[test]
fn breaking_the_refusal_of_a_node_is_shown() {
    for nothing in ["", "\n"] {
        assert_eq!(refusal(nothing), "this file is empty: a node says nothing to a wrong password");
    }
    let loading = r#"{"result":null,"error":{"code":-28,"message":"Loading block index…"},"id":1}"#;
    assert_eq!(refusal(loading), "the node answered: Loading block index…");
    let cut =
        "this is not the whole answer of a node: EOF while parsing an object at line 1 column 5";
    assert_eq!(refusal(r#"{"aa""#), cut);
    let names = "this is a list of names alone. Ask for `getrawmempool true`";
    assert_eq!(refusal(r#"["aa","bb"]"#), names);
    assert_eq!(refusal(r#"{"result":["aa"],"error":null}"#), names);
}

#[test]
fn breaking_arguments_that_are_missing_or_wrong_are_refused() {
    let words = run(&[]).unwrap_err().to_string();
    assert_eq!(words, "usage: fill-block <mempool.json> [weight units]");
    for room in ["a lot", "-5", ""] {
        let words = run(&["mempool.json".into(), room.into()]).unwrap_err().to_string();
        assert_eq!(words, "the room of the block: a number of weight units is expected");
    }
}

#[test]
fn neutral_no_transaction_waits_and_none_is_taken() {
    let waiting = Waiting::from_answer(b"{}").unwrap();
    assert!(next_block(&waiting.transactions, USUAL_ROOM_WEIGHT_UNITS).unwrap().is_empty());
    // The whole reply of the node, with the list in it.
    let reply = format!(r#"{{"result":{MEMPOOL},"error":null,"id":1}}"#);
    assert_eq!(Waiting::from_answer(reply.as_bytes()).unwrap().txids, self::waiting().txids);
}

/// `0 satoshis for 0 weight units` told nothing to somebody who gave the wrong file.
#[test]
fn neutral_a_file_without_a_transaction_is_said_to_have_none() {
    let path = std::env::temp_dir().join(format!("fill-block-{}.json", std::process::id()));
    let said = ["{}", r#"{"result":{},"error":null,"id":1}"#].map(|answer| {
        std::fs::write(&path, answer).unwrap();
        run(&[path.clone().into()]).unwrap()
    });
    std::fs::remove_file(&path).unwrap();
    assert_eq!(said, ["no transaction waits in this file: the block is empty"; 2]);
}

#[test]
fn inverse_less_room_never_earns_more() {
    let waiting = waiting();
    let mut before = i64::MAX;
    for room in (0..8_000).rev().step_by(400) {
        let block = next_block(&waiting.transactions, room).unwrap();
        let chosen = || block.iter().map(|&place| &waiting.transactions[place]);
        let fees: i64 = chosen().map(|each| each.brings).sum();
        assert!(fees <= before && chosen().map(|each| each.takes).sum::<i64>() <= room);
        before = fees;
    }
}

/// Alone, the parent pays one satoshi for each virtual byte, the least of all: its child takes it along first.
#[test]
fn derived_a_child_brings_its_parent_before_transactions_that_pay_more() {
    let waiting = waiting();
    let (parent, child) = family(&waiting);
    let block = next_block(&waiting.transactions, USUAL_ROOM_WEIGHT_UNITS).unwrap();
    assert_eq!(block[..2], [parent, child]);
}
