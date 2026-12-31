use serde_json::Value;

use super::*;
use crate::node_chain::add;

/// After every block of the sample.
const NOW: UnixTimeSeconds = UnixTimeSeconds::new(1_900_000_000);
const PAYOUT: &[u8] = &[0x51];
/// The blocks that the node of the tests has: the payments of block 113 wait.
const TIP_HEIGHT: usize = 112;

fn blocks() -> Vec<Block> {
    let lines = include_str!("../../sample/blocks.hex").lines();
    lines.map(|line| Block::decode_exact(&hex::decode(line).unwrap()).unwrap()).collect()
}

fn waiting() -> Vec<bitcoin2050_primitives::Transaction> {
    blocks()[TIP_HEIGHT + 1].transactions[1..].to_vec()
}

/// A node that answers from the sample.
fn answer(question: &[&str]) -> Result<String, Box<dyn Error>> {
    let mut chain = blocks();
    chain.truncate(TIP_HEIGHT + 1);
    Ok(match question {
        ["getblockcount"] => TIP_HEIGHT.to_string(),
        ["getblockhash", height] => chain[height.parse::<usize>()?].block_hash().to_string(),
        ["getblockheader", hash, "false"] => {
            let block = chain.iter().find(|block| block.block_hash().to_string() == *hash);
            hex::encode(&block.ok_or("no such block")?.header.encode())
        }
        ["getrawmempool", "true"] => {
            let listed = waiting().into_iter().map(|transaction| {
                (transaction.txid().to_string(), serde_json::json!({ "ancestorcount": 1 }))
            });
            Value::Object(listed.collect()).to_string()
        }
        ["getrawtransaction", txid] => {
            let found = waiting().into_iter().find(|each| each.txid().to_string() == *txid);
            hex::encode(
                &found.ok_or("no such transaction")?.encode(TransactionEncoding::WithWitness),
            )
        }
        ["gettxout", txid, index, "false"] => coin_of(&chain, txid, index.parse()?)?,
        other => return Err(format!("a question that nobody expected: {other:?}").into()),
    })
}

fn coin_of(chain: &[Block], txid: &str, index: usize) -> Result<String, Box<dyn Error>> {
    for (height, block) in chain.iter().enumerate() {
        for (position, transaction) in block.transactions.iter().enumerate() {
            if transaction.txid().to_string() == txid {
                let output = transaction.outputs.get(index).ok_or("no such output")?;
                let coin = serde_json::json!({
                    "confirmations": TIP_HEIGHT + 1 - height,
                    "value": serde_json::from_str::<Value>(&output.value.to_string().replace(" BTC", ""))?,
                    "scriptPubKey": { "hex": hex::encode(&output.script_pubkey) },
                    "coinbase": position == 0,
                });
                return Ok(coin.to_string());
            }
        }
    }
    Err("no such transaction".into())
}

fn template() -> BlockTemplate {
    let chain = NodeChain::read(&answer).unwrap();
    let waiting = read_waiting(&answer, &chain).unwrap();
    prepare(&chain, &waiting, PAYOUT, NOW).unwrap()
}

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, impl std::fmt::Display>) -> String {
    outcome.err().unwrap().to_string()
}

#[test]
fn passing_the_block_holds_the_waiting_transactions_and_its_proof() {
    let block = mine(&template(), &NetworkParameters::REGTEST).unwrap();
    assert_eq!(block.transactions.len(), 1 + waiting().len());
    assert!(check_proof_of_work(&block.header, &NetworkParameters::REGTEST).is_ok());
    assert_eq!(block.header.previous_block_hash, blocks()[TIP_HEIGHT].block_hash());
}

/// One satoshi more than what it spends once left: the signature is that of another transaction.
#[test]
fn breaking_a_transaction_changed_gives_no_block() {
    let chain = NodeChain::read(&answer).unwrap();
    let mut changed = waiting().remove(0);
    changed.outputs[0].value.0 -= 1;
    let mut waiting = Waiting::default();
    add(&mut waiting, &chain, changed.encode(TransactionEncoding::WithWitness)).unwrap();
    assert_eq!(
        refusal(prepare(&chain, &waiting, PAYOUT, NOW)),
        "invalid template: transaction 1, input 0: invalid input: script error EVAL_FALSE"
    );
}

#[test]
fn breaking_a_node_that_does_not_answer_is_an_error() {
    let silent = |_: &[&str]| -> Result<String, Box<dyn Error>> { Err("nobody is there".into()) };
    assert_eq!(NodeChain::read(&silent).err().unwrap().to_string(), "nobody is there");
    let error = refusal(ask_with("no-such-program", &[], &["getblockcount"]));
    assert!(error.starts_with("no-such-program: "), "{error}");
}

/// The node is off, or the password is wrong: its own words are said, and not taken for an answer.
#[cfg(unix)]
#[test]
fn breaking_a_command_that_fails_says_why() {
    let command = ["-c".to_owned(), "echo 'could not connect' >&2; exit 1".to_owned()];
    let error = refusal(ask_with("sh", &command, &["getblockcount"]));
    assert_eq!(error, "getblockcount: could not connect");
}

/// The block was a word of the command, and a system refuses a long one: a block of 500 KB on a Mac, of 64 KB on Linux, of 16 KB on Windows.
#[cfg(unix)]
#[test]
fn passing_the_largest_block_reaches_the_node() {
    const LARGEST_BLOCK_BYTES: usize = 4_000_000;
    let block = "00".repeat(LARGEST_BLOCK_BYTES);
    let node = ["-c".to_owned(), "echo \"$* $(wc -c | tr -d ' ')\"".to_owned(), "node".to_owned()];
    let answer = give("sh", &node, &block).unwrap();
    assert_eq!(answer, format!("-stdin submitblock {}", block.len()));
}

/// A command that does not read what it is given ends before the block is written: it is its own words that say why.
#[cfg(unix)]
#[test]
fn breaking_a_command_that_reads_nothing_says_why() {
    let command = ["-c".to_owned(), "echo 'invalid option -stdin' >&2; exit 1".to_owned()];
    let error = refusal(give("sh", &command, &"00".repeat(1_000_000)));
    assert_eq!(error, "submitblock: invalid option -stdin");
}

#[test]
fn neutral_without_a_transaction_the_block_has_its_coinbase_alone() {
    let chain = NodeChain::read(&answer).unwrap();
    let template = prepare(&chain, &Waiting::default(), PAYOUT, NOW).unwrap();
    assert_eq!(template.to_block().transactions.len(), 1);
    assert_eq!(template.coinbase_value.value(), 5_000_000_000);
}

/// The node of the sample made its own block of the same transactions: its miner earned as much.
#[test]
fn inverse_the_fees_are_those_that_the_node_counted() {
    let of_the_node = &blocks()[TIP_HEIGHT + 1].transactions[0];
    let earned: i64 = of_the_node.outputs.iter().map(|output| output.value.0).sum();
    assert_eq!(template().coinbase_value.value(), u64::try_from(earned).unwrap());
}

#[test]
fn derived_the_coinbase_pays_the_script_asked_for() {
    let block = template().to_block();
    assert_eq!(block.transactions[0].outputs[0].script_pubkey, *PAYOUT);
}
