use bitcoin2050_primitives::{SerializedAmount, hex};

use super::*;

const BLOCKS: &str = include_str!("../../sample/blocks.hex");

fn earlier() -> Earlier {
    let transactions = BLOCKS.lines().flat_map(|line| transactions_in(line).unwrap());
    transactions.map(|each| (each.txid(), each)).collect()
}

fn payment() -> Transaction {
    let line = include_str!("../../sample/transaction.hex");
    transactions_in(line).unwrap().remove(0)
}

fn refusal(transaction: &Transaction, earlier: &Earlier) -> String {
    fee_of(transaction, earlier).unwrap_err().to_string()
}

/// The coinbase of a block takes the subsidy and the fees: two ways to the same number.
#[test]
fn passing_the_fees_of_a_block_are_what_its_miner_took() {
    let block = transactions_in(BLOCKS.lines().nth(113).unwrap()).unwrap();
    let all = earlier();
    let fees_sats: i64 = block[1..].iter().map(|each| fee_of(each, &all).unwrap().0).sum();
    let taken_sats: i64 = block[0].outputs.iter().map(|output| output.value.0).sum();
    assert!(fees_sats > 0);
    assert_eq!(taken_sats, 5_000_000_000 + fees_sats);
}

#[test]
fn breaking_what_has_no_fee_is_refused_with_its_reason() {
    let parent = payment().inputs[0].previous_output.txid;
    assert_eq!(refusal(&payment(), &Earlier::new()), format!("transaction {parent} is missing"));

    let mut greedy = payment();
    greedy.outputs[0].value.0 += 2_100_000_000_000;
    assert_eq!(refusal(&greedy, &earlier()), "it pays more than it spends: no block can hold it");

    let mut astray = payment();
    astray.inputs[0].previous_output.output_index = 40;
    assert_eq!(refusal(&astray, &earlier()), "it spends an output that does not exist");

    let coinbase = transactions_in(BLOCKS.lines().nth(113).unwrap()).unwrap().remove(0);
    assert_eq!(
        refusal(&coinbase, &earlier()),
        "it is the first of its block: it takes the fees, and pays none"
    );
}

#[test]
fn neutral_the_parents_come_as_blocks_or_one_by_one() {
    use bitcoin2050_primitives::TransactionEncoding;
    let mut one_by_one = Earlier::new();
    for transaction in earlier().values() {
        let line = hex::encode(&transaction.encode(TransactionEncoding::WithWitness));
        one_by_one.extend(transactions_in(&line).unwrap().into_iter().map(|one| (one.txid(), one)));
    }
    assert_eq!(fee_of(&payment(), &one_by_one).unwrap(), fee_of(&payment(), &earlier()).unwrap());
}

#[test]
fn inverse_giving_the_fee_back_to_the_receiver_leaves_none() {
    let mut generous = payment();
    generous.outputs[0].value.0 += fee_of(&generous, &earlier()).unwrap().0;
    assert_eq!(fee_of(&generous, &earlier()).unwrap(), SerializedAmount(0));
}

#[test]
fn derived_the_rate_is_what_the_wallet_of_the_sample_asks() {
    let fee = fee_of(&payment(), &earlier()).unwrap();
    let rate = rate_of(fee, &payment());
    assert!((9.9..10.5).contains(&rate), "{rate}");
}

#[test]
fn breaking_a_line_that_is_no_transaction_is_named_with_its_file() {
    let file = std::env::temp_dir().join(format!("fee-of-{}", std::process::id()));
    let whole = include_str!("../../sample/transaction.hex").trim();
    fs::write(&file, format!("{whole}\n\n{}\n", &whole[1..])).unwrap();
    let name = file.display().to_string();
    let error = read_transactions(&name).unwrap_err();
    fs::remove_file(&file).unwrap();
    assert_eq!(
        error,
        format!("{name}, line 3: 1173 hexadecimal digits: two are needed for each byte")
    );
}
