use super::*;
use replacement::Replacement;

/// A parent of 200 virtual bytes that pays 1 satoshi for each, its child, and one that has nothing to do with them.
const MEMPOOL: &str = r#"{
    "aa": {"weight": 800, "fees": {"base": 0.00000200}, "depends": []},
    "bb": {"weight": 400, "fees": {"base": 0.00005000}, "depends": ["aa"]},
    "cc": {"weight": 600, "fees": {"base": 0.00000900}, "depends": []}
}"#;

fn waiting() -> Waiting {
    Waiting::from_answer(MEMPOOL.as_bytes()).unwrap()
}

fn replacement(txid: &str, virtual_bytes: Option<i64>) -> Result<Replacement, Box<dyn Error>> {
    let waiting = waiting();
    replacement_of(&waiting.transactions, waiting.place_of(txid)?, virtual_bytes)
}

#[test]
fn passing_the_new_version_pays_for_all_that_leaves_and_for_its_way() {
    let of_the_child = Replacement { fee_sats: 5_100, replaced: 1, replaced_sats: 5_000 };
    assert_eq!(replacement("bb", None).unwrap(), of_the_child);
    // The child spends what will not exist any more: it leaves with its parent.
    let of_the_parent = Replacement { fee_sats: 5_400, replaced: 2, replaced_sats: 5_200 };
    assert_eq!(replacement("aa", None).unwrap(), of_the_parent);
}

#[test]
fn breaking_what_cannot_be_answered_is_refused() {
    let refusal = |txid, size| replacement(txid, size).unwrap_err().to_string();
    assert_eq!(refusal("dd", None), "dd: this transaction does not wait");
    // A megabyte at the rate of the old version costs more than a tenth of a bitcoin.
    assert_eq!(refusal("bb", Some(1_000_000)), "no reasonable fee is enough");
    assert_eq!(refusal("bb", Some(0)), "no transaction has this size");
    assert_eq!(refusal("bb", Some(-1)), "no transaction has this size");
    let words = run(&["mempool.json".into()]).unwrap_err().to_string();
    assert_eq!(words, "usage: replace-a-transaction <mempool.json> <txid> [virtual bytes]");
}

#[test]
fn neutral_transactions_that_are_not_linked_change_nothing() {
    let alone = MEMPOOL.split(",\n    \"cc\"").next().unwrap().to_owned() + "}";
    let alone = Waiting::from_answer(alone.as_bytes()).unwrap();
    assert_eq!(alone.txids, ["aa", "bb"]);
    let answer = replacement_of(&alone.transactions, 1, None).unwrap();
    assert_eq!(answer, replacement("bb", None).unwrap());
}

#[test]
fn inverse_a_smaller_version_pays_less_and_a_larger_one_more() {
    let fee = |size| replacement("cc", Some(size)).unwrap().fee_sats;
    assert_eq!(fee(100), 1_000);
    assert_eq!(fee(150), 1_050);
    // Twice as large, it has to pay twice as much, or miners with little room would earn less.
    assert_eq!(fee(300), 1_800);
}

#[test]
fn derived_one_satoshi_less_and_miners_or_nodes_would_lose() {
    for size in 50..400 {
        let fee_sats = replacement("cc", Some(size)).unwrap().fee_sats;
        let is_enough = |fee_sats: i64| {
            let pays_for_its_way = fee_sats >= 900 + size;
            let has_as_good_a_rate = fee_sats * 600 >= 900 * size * 4;
            pays_for_its_way && has_as_good_a_rate
        };
        assert!(is_enough(fee_sats) && !is_enough(fee_sats - 1), "{size}");
    }
}

/// An older node lets more transactions hang together than the crate puts in order at once.
#[test]
fn derived_a_hundred_payments_that_hang_together_have_an_answer() {
    let mut transactions = waiting().transactions;
    for _ in 0..100 {
        let mut child = transactions[1].clone();
        child.brings = 40;
        transactions.push(child);
    }
    let expected = Replacement { fee_sats: 5_100, replaced: 1, replaced_sats: 5_000 };
    assert_eq!(replacement_of(&transactions, 1, None).unwrap(), expected);
}
