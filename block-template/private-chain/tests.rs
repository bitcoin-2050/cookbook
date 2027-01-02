use std::io::Read;
use std::net::TcpStream;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_block_template::TemplateChain;
use bitcoin2050_primitives::address::{AddressPrefixes, Destination, encode_destination};
use bitcoin2050_primitives::{
    Block, OutPoint, SerializedAmount, Sha256, Transaction, TransactionEncoding, TransactionInput,
    TransactionOutput, Txid, Witness, hex, ripemd160,
};
use serde_json::{Value, json};

use super::*;
use crate::addresses::script_of;
use crate::node::{Parameters, REFUSED, RpcError, UNKNOWN_METHOD, WRONG_PARAMETER, WRONG_TYPE};
use crate::rpc::{NOT_JSON, answer_to};

/// The address of the script `OP_TRUE`, that anybody can spend: nothing to sign.
const ANYONE: &str = "bcrt1qft5p2uhsdcdc3l2ua4ap5qqfg4pjaqlp250x7us7a8qqhrxrxfsqseac85";
const OP_TRUE: u8 = 0x51;
const REWARD_SATS: i64 = 5_000_000_000;
const FEE_SATS: i64 = 1_000;
const NOT_THE_WITNESS: &str = "mempool-script-verify-flag-failed (the witness is not the one of this address: \
                               another script, another key, or no signature), input 0";

fn ask(node: &mut Node, method: &str, parameters: Value) -> Result<Value, RpcError> {
    let Value::Array(parameters) = parameters else {
        panic!("the parameters are a list");
    };
    node.answer(method, &Parameters(parameters))
}

/// A node with as many blocks, whose rewards go to anybody.
fn node_of(blocks: u32) -> Node {
    let mut node = Node::new();
    ask(&mut node, "generatetoaddress", json!([blocks, ANYONE])).unwrap();
    node
}

fn reward_of(node: &Node, height: u32) -> Txid {
    node.chain.at(height).unwrap().block.as_ref().unwrap().transactions[0].txid()
}

/// Spends the first output of `txid`, and pays `sats` to anybody.
fn payment(txid: Txid, sats: i64) -> Transaction {
    Transaction {
        version: 2,
        inputs: vec![TransactionInput {
            previous_output: OutPoint { txid, output_index: 0 },
            script_sig: Vec::new(),
            sequence: 0xffff_fffd,
            witness: Witness::from_items([[OP_TRUE]]),
        }],
        outputs: vec![TransactionOutput {
            value: SerializedAmount(sats),
            script_pubkey: script_of(ANYONE).unwrap().into(),
        }],
        lock_time: 0,
    }
}

fn send(node: &mut Node, transaction: &Transaction) -> Result<Value, RpcError> {
    let bytes = hex::encode(&transaction.encode(TransactionEncoding::WithWitness));
    ask(node, "sendrawtransaction", json!([bytes]))
}

fn coin(node: &mut Node, txid: Txid) -> Value {
    ask(node, "gettxout", json!([txid.to_string(), 0])).unwrap()
}

#[test]
fn passing_a_payment_waits_then_is_confirmed() {
    let mut node = node_of(101);
    let payment = payment(reward_of(&node, 1), REWARD_SATS - FEE_SATS);
    let txid = payment.txid();
    assert_eq!(send(&mut node, &payment).unwrap(), json!(txid.to_string()));
    assert_eq!(ask(&mut node, "getrawmempool", json!([])).unwrap(), json!([txid.to_string()]));
    assert_eq!(coin(&mut node, txid)["confirmations"], 0);
    // A wallet that sends it again gets the same answer.
    assert_eq!(send(&mut node, &payment).unwrap(), json!(txid.to_string()));

    ask(&mut node, "generatetoaddress", json!([3, ANYONE])).unwrap();
    let confirmed = coin(&mut node, txid);
    assert_eq!((&confirmed["confirmations"], &confirmed["value"]), (&json!(3), &json!(49.99999)));
    assert_eq!(ask(&mut node, "getrawmempool", json!([])).unwrap(), json!([]));
    assert_eq!(ask(&mut node, "getblockcount", json!([])).unwrap(), json!(104));
}

#[test]
fn breaking_a_transaction_that_nodes_refuse_is_refused_in_their_words() {
    let mut node = node_of(101);
    let (old, young) = (reward_of(&node, 1), reward_of(&node, 50));
    let refusal = |node: &mut Node, transaction: &Transaction| {
        let error = send(node, transaction).unwrap_err();
        (error.code, error.message)
    };
    let too_soon = refusal(&mut node, &payment(young, REWARD_SATS));
    assert_eq!(too_soon, (REFUSED, "bad-txns-premature-spend-of-coinbase".to_owned()));
    let unknown = refusal(&mut node, &payment(Txid::default(), 1));
    assert_eq!(unknown, (-25, "bad-txns-inputs-missingorspent".to_owned()));
    let mut not_signed = payment(old, REWARD_SATS - FEE_SATS);
    not_signed.inputs[0].witness = Witness::from_items([[0x00_u8]]);
    let not_signed = refusal(&mut node, &not_signed);
    assert_eq!(not_signed, (REFUSED, NOT_THE_WITNESS.to_owned()));
    let too_much = refusal(&mut node, &payment(old, REWARD_SATS + 1));
    assert_eq!(too_much, (REFUSED, "bad-txns-in-belowout".to_owned()));

    // None of them stayed behind, and the good one is taken.
    assert!(node.waiting.count() == 0);
    send(&mut node, &payment(old, REWARD_SATS - FEE_SATS)).unwrap();
}

/// The button of a wallet that makes a payment go faster: the same coin, and more for the miner. The first one leaves, with what spent it.
#[test]
fn passing_a_payment_that_pays_more_takes_the_place_of_the_first() {
    let mut node = node_of(101);
    let first = payment(reward_of(&node, 1), REWARD_SATS - FEE_SATS);
    send(&mut node, &first).unwrap();
    let child = payment(first.txid(), REWARD_SATS - 2 * FEE_SATS);
    send(&mut node, &child).unwrap();
    let faster = payment(reward_of(&node, 1), REWARD_SATS - 3 * FEE_SATS);
    send(&mut node, &faster).unwrap();
    assert_eq!(node.waiting.txids().collect::<Vec<_>>(), [&faster.txid()]);
    assert_eq!(coin(&mut node, child.txid()), Value::Null);
    ask(&mut node, "generatetoaddress", json!([1, ANYONE])).unwrap();
    assert_eq!(coin(&mut node, faster.txid())["confirmations"], 1);
}

/// It must pay more than all those that it takes out, and its own way on top: a tenth of a satoshi for each virtual byte.
#[test]
fn breaking_a_replacement_that_pays_too_little_changes_nothing() {
    let mut node = node_of(101);
    let first = payment(reward_of(&node, 1), REWARD_SATS - FEE_SATS);
    let child = payment(first.txid(), REWARD_SATS - 2 * FEE_SATS);
    send(&mut node, &first).unwrap();
    send(&mut node, &child).unwrap();
    let mut refusal = |replacement: &Transaction| {
        let error = send(&mut node, replacement).unwrap_err();
        assert_eq!(
            (node.waiting.has(&first.txid()), node.waiting.has(&child.txid())),
            (true, true)
        );
        (error.code, error.message.replace(&replacement.txid().to_string(), "it"))
    };
    let of = |fee_sats: i64| payment(first.inputs[0].previous_output.txid, REWARD_SATS - fee_sats);
    let less = "insufficient fee, rejecting replacement it, less fees than conflicting txs";
    assert_eq!(refusal(&of(2 * FEE_SATS - 1)), (REFUSED, less.to_owned()));
    // It takes 96 virtual bytes: ten satoshis.
    let not_enough =
        "insufficient fee, rejecting replacement it, not enough additional fees to relay";
    assert_eq!(refusal(&of(2 * FEE_SATS + 9)), (REFUSED, not_enough.to_owned()));
    let mut not_signed = of(9 * FEE_SATS);
    not_signed.inputs[0].witness = Witness::from_items([[0x00_u8]]);
    assert_eq!(refusal(&not_signed), (REFUSED, NOT_THE_WITNESS.to_owned()));

    // More for the miner in all, and less for the room that it takes: a full block would lose by it.
    let mut wide = of(3 * FEE_SATS);
    let small = TransactionOutput { value: SerializedAmount(1_000), ..wide.outputs[0].clone() };
    wide.outputs[0].value.0 -= 100 * 1_000;
    wide.outputs.extend(vec![small; 100]);
    let words = "replacement-failed, insufficient feerate: does not improve feerate diagram";
    assert_eq!(refusal(&wide), (REFUSED, words.to_owned()));
    let mut of_both = of(9 * FEE_SATS);
    let spends_the_first = payment(first.txid(), 0).inputs.remove(0);
    of_both.inputs.push(spends_the_first);
    let words = format!(
        "bad-txns-spends-conflicting-tx, it spends conflicting transaction {}",
        first.txid()
    );
    assert_eq!(refusal(&of_both), (REFUSED, words));
}

/// What a wallet must know before its first real payment: a block could hold these, and no node would bring them to a miner.
#[test]
fn breaking_a_payment_that_no_node_would_pass_on_is_refused() {
    let mut node = node_of(101);
    let coin = reward_of(&node, 1);
    let mut refusal = |change: &dyn Fn(&mut Transaction)| {
        let mut changed = payment(coin, REWARD_SATS - FEE_SATS);
        change(&mut changed);
        let error = send(&mut node, &changed).unwrap_err();
        (error.code, error.message)
    };
    let refused = |words: &str| (REFUSED, words.to_owned());
    let with_a_coin_of = |sats: i64, script: &str| {
        let script_pubkey = hex::decode(script).unwrap().into();
        let small = TransactionOutput { value: SerializedAmount(sats), script_pubkey };
        move |changed: &mut Transaction| {
            changed.outputs[0].value.0 -= sats;
            changed.outputs.push(small.clone());
        }
    };
    let key = "11".repeat(20);
    let old_address = format!("76a914{key}88ac");
    assert_eq!(refusal(&with_a_coin_of(545, &old_address)), refused("dust"));
    assert_eq!(refusal(&with_a_coin_of(293, &format!("0014{key}"))), refused("dust"));
    assert_eq!(refusal(&with_a_coin_of(1_000, "51")), refused("scriptpubkey"));
    let burnt = "Unspendable output exceeds maximum configured by user (maxburnamount)";
    assert_eq!(refusal(&with_a_coin_of(1_000, "6a0461626364")), (-25, burnt.to_owned()));
    assert_eq!(refusal(&|changed| changed.version = 4), refused("version"));
    let pays = |fee_sats: i64| {
        move |changed: &mut Transaction| changed.outputs[0].value.0 = REWARD_SATS - fee_sats
    };
    assert_eq!(refusal(&pays(9)), refused("min relay fee not met, 9 < 10"));
    let fortune = "Fee exceeds maximum configured by user (e.g. -maxtxfee, maxfeerate)";
    assert_eq!(refusal(&pays(960_001)), (-25, fortune.to_owned()));
    assert_eq!(
        refusal(&|changed| changed.outputs[0].value.0 = -1),
        refused("bad-txns-vout-negative")
    );
    // Two of them are seen before anybody looks for the coin, which nobody knows here.
    let two_and_no_coin = |changed: &mut Transaction| {
        with_a_coin_of(293, &format!("0014{key}"))(changed);
        with_a_coin_of(293, &format!("0014{key}"))(changed);
        changed.inputs[0].previous_output.txid = Txid::default();
    };
    assert_eq!(refusal(&two_and_no_coin), refused("dust"));
    // The reward of a block comes with its block alone.
    let reward = |changed: &mut Transaction| {
        changed.inputs[0].previous_output =
            OutPoint { txid: Txid::default(), output_index: u32::MAX };
        changed.inputs[0].script_sig = vec![1, 1];
    };
    assert_eq!(refusal(&reward), refused("coinbase"));
    let twice = |changed: &mut Transaction| changed.inputs.push(changed.inputs[0].clone());
    assert_eq!(refusal(&twice), refused("bad-txns-inputs-duplicate"));

    // One satoshi more, and each of them passes. The fortune too, when it is wanted.
    let mut last = payment(coin, REWARD_SATS - FEE_SATS);
    with_a_coin_of(546, &old_address)(&mut last);
    send(&mut node, &last).unwrap();
    let wanted = payment(coin, REWARD_SATS - 960_001);
    let bytes = hex::encode(&wanted.encode(TransactionEncoding::WithWitness));
    let refusal = ask(&mut node, "sendrawtransaction", json!([bytes, 1])).unwrap_err();
    let words = "Fee rates larger than or equal to 1BTC/kvB are not accepted";
    assert_eq!((refusal.code, refusal.message.as_str()), (WRONG_PARAMETER, words));
    ask(&mut node, "sendrawtransaction", json!([bytes, 0])).unwrap();
}

/// The chain of the sample up to block 112, and the payments that wait for the next one: they are signed.
fn node_of_the_sample() -> (Node, Vec<Transaction>) {
    let lines = include_str!("../../sample/blocks.hex").lines();
    let mut blocks: Vec<Block> =
        lines.map(|line| Block::decode_exact(&hex::decode(line).unwrap()).unwrap()).collect();
    let mut node = Node::new();
    let next = blocks.swap_remove(113);
    blocks.into_iter().take(113).skip(1).for_each(|block| node.chain.take(block));
    (node, next.transactions.into_iter().skip(1).collect())
}

/// The other S that the same signature may have: `n - S`. A block takes it, and wallets that sign by themselves write it one time out of two.
fn with_a_high_s(signature: &[u8]) -> Vec<u8> {
    const ORDER: &str = "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141";
    let order = hex::decode(ORDER).unwrap();
    // 30, the length, 02, the length of R, R, 02, the length of S, S, and the kind of signature.
    let start_of_s = 6 + usize::from(signature[3]);
    let (low, kind) = (&signature[start_of_s..signature.len() - 1], signature[signature.len() - 1]);
    let low = [&vec![0; 32 - low.len()], low].concat();
    let (mut high, mut borrow) = (vec![0; 32], 0);
    for place in (0..32).rev() {
        let left = i16::from(order[place]) - i16::from(low[place]) - borrow;
        (high[place], borrow) = (left.rem_euclid(256) as u8, i16::from(left < 0));
    }
    let mut changed = signature[..start_of_s].to_vec();
    changed[1] = u8::try_from(start_of_s + 33 - 2).unwrap();
    changed[start_of_s - 1] = 33;
    [changed, vec![0], high, vec![kind]].concat()
}

/// The best known fault of a wallet that signs by itself: a block would hold its payments, and no node brings them to a miner.
#[test]
fn breaking_a_signature_that_a_block_alone_takes_is_refused() {
    let (mut node, payments) = node_of_the_sample();
    let is_signed = |payment: &&Transaction| {
        let witness = payment.inputs[0].witness.to_items();
        witness.len() == 2 && witness[1].len() == 33
    };
    let payment = payments.iter().find(is_signed).unwrap();
    let mut changed = payment.clone();
    changed.inputs[0].witness.edit(|items| items[0] = with_a_high_s(&items[0]));
    let refusal = send(&mut node, &changed).unwrap_err();
    let words = "mempool-script-verify-flag-failed (a signature with a high S: use n - S), input 0";
    assert_eq!(refusal, RpcError { code: REFUSED, message: words.to_owned() });
    send(&mut node, payment).unwrap();
}

/// A coin locked by this script, that nothing has to be signed for, then a payment that opens it with these items.
fn spent_with(node: &mut Node, height: u32, script: &[u8], items: &[&[u8]]) -> Transaction {
    let mut to_the_script = payment(reward_of(node, height), REWARD_SATS - FEE_SATS);
    let program = [&[0, 32], Sha256::digest(script).as_slice()].concat();
    to_the_script.outputs[0].script_pubkey = program.into();
    send(node, &to_the_script).unwrap();
    let mut spending = payment(to_the_script.txid(), REWARD_SATS - 2 * FEE_SATS);
    let items: Vec<Vec<u8>> = items.iter().copied().chain([script]).map(<[u8]>::to_vec).collect();
    spending.inputs[0].witness.edit(|witness| *witness = items);
    spending
}

/// The most common mistake of all: the payment was not signed. For an address in `3…`, or `2…` here, the script itself is missing.
#[test]
fn breaking_a_payment_that_nobody_signed_is_refused() {
    let mut node = node_of(101);
    let mut to_the_script = payment(reward_of(&node, 1), REWARD_SATS - FEE_SATS);
    let hash = ripemd160(&Sha256::digest(&[OP_TRUE]));
    to_the_script.outputs[0].script_pubkey = [&[0xa9, 20][..], &hash, &[0x87]].concat().into();
    send(&mut node, &to_the_script).unwrap();
    let mut spending = payment(to_the_script.txid(), REWARD_SATS - 2 * FEE_SATS);
    spending.inputs[0].witness.edit(Vec::clear);
    let refusal = send(&mut node, &spending).unwrap_err();
    assert_eq!(refusal.message, "bad-txns-nonstandard-inputs");
    // With the script alone, since it asks for no signature.
    spending.inputs[0].script_sig = vec![1, OP_TRUE];
    let mut with_a_witness = spending.clone();
    with_a_witness.inputs[0].witness = Witness::from_items([[1_u8]]);
    let refusal = send(&mut node, &with_a_witness).unwrap_err();
    assert_eq!(refusal.message, "bad-witness-nonstandard");
    send(&mut node, &spending).unwrap();
}

/// A payment pays for the signatures that others must check in it, when they take longer than its bytes.
#[test]
fn breaking_many_signatures_cost_more_than_their_bytes() {
    let mut node = node_of(101);
    let key = [&[33, 2][..], &[7; 32]].concat();
    let one_of_one = [&[0x51], key.as_slice(), &[0x51, 0xae]].concat();
    let mut paying = payment(reward_of(&node, 1), 10_000);
    paying.outputs[0].script_pubkey = one_of_one.into();
    paying.outputs = vec![paying.outputs[0].clone(); 10];
    // Each counts for twenty signatures, four times five virtual bytes each: 4,000 in all, and it has 550.
    let with_a_fee_of = |fee_sats: i64| {
        let mut paying = paying.clone();
        paying.outputs[0].value.0 = REWARD_SATS - 9 * 10_000 - fee_sats;
        paying
    };
    let refusal = send(&mut node, &with_a_fee_of(399)).unwrap_err();
    assert_eq!(refusal.message, "min relay fee not met, 399 < 400");
    send(&mut node, &with_a_fee_of(400)).unwrap();
}

/// A payment that would take the place of a hundred others makes each node work for nothing: one more is too many.
#[test]
fn breaking_a_payment_takes_the_place_of_a_hundred_at_most() {
    let mut node = node_of(201);
    let first: Vec<Transaction> =
        (1..=101).map(|height| payment(reward_of(&node, height), REWARD_SATS - FEE_SATS)).collect();
    for one in &first {
        send(&mut node, one).unwrap();
    }
    let of_all = |count: usize| {
        let mut large = payment(reward_of(&node, 1), REWARD_SATS / 2);
        large.inputs = first[..count].iter().map(|one| one.inputs[0].clone()).collect();
        large.outputs[0].value.0 = i64::try_from(count).unwrap() * REWARD_SATS - 900_000;
        large
    };
    let (too_many, hundred) = (of_all(101), of_all(100));
    let refusal = send(&mut node, &too_many).unwrap_err();
    assert_eq!(refusal.message, "too many potential replacements");
    assert_eq!(node.waiting.count(), 101);
    send(&mut node, &hundred).unwrap();
    assert_eq!(node.waiting.count(), 2);
}

/// Every one of these scripts says yes, and a block would take it.
#[test]
fn breaking_a_script_that_a_block_alone_takes_is_refused() {
    let mut node = node_of(110);
    // `120`, written `7800` where `78` would do, then 1ADD, DROP and 1.
    let long_number = spent_with(&mut node, 1, &[2, 0x78, 0, 0x8b, 0x75, OP_TRUE], &[]);
    let refusal = send(&mut node, &long_number).unwrap_err();
    let words = "mempool-script-verify-flag-failed (a number of the script is too long, or badly written), input 0";
    assert_eq!((refusal.code, refusal.message.as_str()), (REFUSED, words));
    // DROP, and an item that is longer than the scripts of nodes need.
    let long_item = spent_with(&mut node, 2, &[0x75, OP_TRUE], &[&[7; 81]]);
    let refusal = send(&mut node, &long_item).unwrap_err();
    assert_eq!(refusal.message, "bad-witness-nonstandard");
    let mut item = long_item;
    item.inputs[0].witness.edit(|items| items[0].truncate(80));
    send(&mut node, &item).unwrap();
    // A segwit address of a version to come: anybody takes what is there, once a rule says who may.
    let mut to_come = payment(reward_of(&node, 3), REWARD_SATS - FEE_SATS);
    to_come.outputs[0].script_pubkey = [&[0x52, 32][..], &[7; 32]].concat().into();
    send(&mut node, &to_come).unwrap();
    let mut spending = payment(to_come.txid(), REWARD_SATS - 2 * FEE_SATS);
    spending.inputs[0].witness.edit(Vec::clear);
    let refusal = send(&mut node, &spending).unwrap_err();
    assert_eq!(refusal.message, "bad-txns-nonstandard-inputs");
}

/// A version 3 waits with one other at most, of version 3 too (BIP431).
#[test]
fn breaking_a_version_3_stays_among_its_own() {
    let mut node = node_of(110);
    let of_version = |version: i32, spent: Txid, sats: i64| {
        let mut payment = payment(spent, sats);
        payment.version = version;
        payment
    };
    let words = |refusal: Result<Value, RpcError>| refusal.unwrap_err().message;
    let parent = of_version(3, reward_of(&node, 1), REWARD_SATS - 1_000);
    let older = of_version(2, reward_of(&node, 2), REWARD_SATS - 1_000);
    send(&mut node, &parent).unwrap();
    send(&mut node, &older).unwrap();
    let mixed = "TRUC-violation, it spends one that waits, and one of the two alone has version 3";
    for (version, spent) in [(2, parent.txid()), (3, older.txid())] {
        let payment = of_version(version, spent, REWARD_SATS - 2_000);
        assert_eq!(words(send(&mut node, &payment)), mixed);
    }
    let child = of_version(3, parent.txid(), REWARD_SATS - 2_000);
    let mut wide = child.clone();
    let note = [&[0x6a, 0x4d, 0x20, 3][..], &[7; 800]].concat();
    wide.outputs.push(TransactionOutput { value: SerializedAmount(0), script_pubkey: note.into() });
    send(&mut node, &wide).unwrap();
    wide.outputs.push(wide.outputs[1].clone());
    wide.outputs[0].value.0 -= 1_000;
    let large =
        "TRUC-violation, a version 3 that spends one that waits has 1,000 virtual bytes at most";
    assert_eq!(words(send(&mut node, &wide)), large);
    let grandchild = of_version(3, node.waiting.parents_of(&child)[0].txid(), REWARD_SATS - 9_000);
    send(&mut node, &grandchild).unwrap(); // it takes the place of the first child
    let third = of_version(3, grandchild.txid(), REWARD_SATS - 10_000);
    assert_eq!(
        words(send(&mut node, &third)),
        "TRUC-violation, a version 3 spends one that waits, and no more"
    );

    // Once its parent is mined, it waits with nobody any more.
    ask(&mut node, "generatetoaddress", json!([1, ANYONE])).unwrap();
    send(&mut node, &third).unwrap();
}

/// A version 3 has one child. Another one, that spends another output, takes its place when it pays more, as if both spent the same coin.
#[test]
fn passing_the_second_child_of_a_version_3_takes_the_place_of_the_first() {
    let mut node = node_of(101);
    let mut parent = payment(reward_of(&node, 1), REWARD_SATS / 2);
    parent.version = 3;
    parent.outputs[0].value.0 -= FEE_SATS;
    parent.outputs.push(parent.outputs[0].clone());
    send(&mut node, &parent).unwrap();
    let child = |output_index: u32, fee_sats: i64| {
        let mut child = payment(parent.txid(), parent.outputs[0].value.0 - fee_sats);
        child.version = 3;
        child.inputs[0].previous_output.output_index = output_index;
        child
    };
    let first = child(0, FEE_SATS);
    send(&mut node, &first).unwrap();
    let refusal = send(&mut node, &child(1, FEE_SATS)).unwrap_err().message;
    assert!(refusal.starts_with("insufficient fee"), "{refusal}");
    // Of both at once, it is no second child.
    let mut of_both = child(1, 2 * FEE_SATS);
    of_both.inputs.push(payment(first.txid(), 0).inputs.remove(0));
    let refusal = send(&mut node, &of_both).unwrap_err().message;
    assert_eq!(refusal, "TRUC-violation, a version 3 spends one that waits, and no more");
    let second = child(1, 2 * FEE_SATS);
    send(&mut node, &second).unwrap();
    assert!(!node.waiting.has(&first.txid()) && node.waiting.has(&second.txid()));
}

/// A key in clear, or up to three of them, as before addresses. Nodes still pass these on.
#[test]
fn neutral_the_oldest_kinds_of_outputs_are_taken() {
    let mut node = node_of(110);
    let key = [&[33, 2][..], &[7; 32]].concat();
    let one = [key.as_slice(), &[0xac]].concat();
    let two = [&[0x51], key.repeat(2).as_slice(), &[0x52, 0xae]].concat();
    for (height, script, kind) in [(1, one, "pubkey"), (2, two, "multisig")] {
        let mut paying = payment(reward_of(&node, height), REWARD_SATS - FEE_SATS);
        paying.outputs[0].script_pubkey = script.into();
        send(&mut node, &paying).unwrap();
        assert_eq!(coin(&mut node, paying.txid())["scriptPubKey"]["type"], kind);
    }
    let four = [&[0x51], key.repeat(4).as_slice(), &[0x54, 0xae]].concat();
    let mut paying = payment(reward_of(&node, 3), REWARD_SATS - FEE_SATS);
    paying.outputs[0].script_pubkey = four.into();
    assert_eq!(send(&mut node, &paying).unwrap_err().message, "scriptpubkey");
}

/// A note waits as the others do, then no node keeps it among the coins: nobody can spend it.
#[test]
fn neutral_a_note_is_no_coin_once_it_is_mined() {
    let mut node = node_of(101);
    let mut noted = payment(reward_of(&node, 1), REWARD_SATS - FEE_SATS);
    let note = [&[0x6a, 4][..], b"note"].concat();
    let note = TransactionOutput { value: SerializedAmount(0), script_pubkey: note.into() };
    noted.outputs.insert(0, note);
    send(&mut node, &noted).unwrap();
    assert_eq!(coin(&mut node, noted.txid())["confirmations"], 0);
    ask(&mut node, "generatetoaddress", json!([1, ANYONE])).unwrap();
    assert_eq!(coin(&mut node, noted.txid()), Value::Null);
    let other = ask(&mut node, "gettxout", json!([noted.txid().to_string(), 1])).unwrap();
    assert_eq!(other["confirmations"], 1);
    let refusal = send(&mut node, &noted).unwrap_err();
    assert_eq!(refusal.code, -27);
}

/// A shop looks at the chain alone, or at what waits too.
#[test]
fn neutral_the_chain_alone_is_asked_with_false() {
    let mut node = node_of(101);
    let spent = reward_of(&node, 1);
    let waiting = payment(spent, REWARD_SATS - FEE_SATS);
    send(&mut node, &waiting).unwrap();
    let mut is_there = |txid: Txid, with_waiting: Value| {
        !ask(&mut node, "gettxout", json!([txid.to_string(), 0, with_waiting])).unwrap().is_null()
    };
    for (with_waiting, expected) in
        [(json!(false), (true, false)), (json!(true), (false, true)), (json!(null), (false, true))]
    {
        let found = (is_there(spent, with_waiting.clone()), is_there(waiting.txid(), with_waiting));
        assert_eq!(found, expected);
    }
}

#[test]
fn breaking_a_question_that_makes_no_sense_is_an_error() {
    let mut node = Node::new();
    let mut refusal = |method: &str, parameters: Value| {
        let error = ask(&mut node, method, parameters).unwrap_err();
        (error.code, error.message)
    };
    let expected = (UNKNOWN_METHOD, "`stop` is not answered here".to_owned());
    assert_eq!(refusal("stop", json!([])), expected);
    let expected = (WRONG_TYPE, "parameter 1: a number".to_owned());
    assert_eq!(refusal("getblockhash", json!(["1"])), expected);
    let expected = (-1, "parameter 2: a number".to_owned());
    assert_eq!(refusal("gettxout", json!([Txid::default().to_string()])), expected);
    let expected = (WRONG_TYPE, "parameter 3: true or false".to_owned());
    assert_eq!(refusal("gettxout", json!([Txid::default().to_string(), 0, 0])), expected);
    let expected = (-5, "Block not found".to_owned());
    assert_eq!(refusal("getblock", json!([Txid::default().to_string()])), expected);
    let expected = (WRONG_PARAMETER, "Block height out of range".to_owned());
    assert_eq!(refusal("getblockhash", json!([1])), expected);
    let expected = (WRONG_PARAMETER, "1000 blocks at once, at most".to_owned());
    assert_eq!(refusal("generatetoaddress", json!([1_001, ANYONE])), expected);
    let elsewhere = json!([1, "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4"]);
    let words = "Error: Invalid address, `bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4` is an address of another network, not of regtest";
    assert_eq!(refusal("generatetoaddress", elsewhere), (-5, words.to_owned()));

    let (status, answer) = answer_to(b"{", &Mutex::new(node));
    let code = &answer.unwrap()["error"]["code"];
    assert_eq!((status, code), ("500 Internal Server Error", &json!(NOT_JSON)));
}

#[test]
fn neutral_a_refusal_changes_neither_the_chain_nor_what_waits() {
    let mut node = node_of(101);
    let good = payment(reward_of(&node, 1), REWARD_SATS - FEE_SATS);
    send(&mut node, &good).unwrap();
    let before = node.chain.tip();
    // It spends the one that waits, and pays more than it has.
    send(&mut node, &payment(good.txid(), REWARD_SATS * 2)).unwrap_err();
    assert_eq!(node.chain.tip(), before);
    assert_eq!(node.waiting.txids().collect::<Vec<_>>(), [&good.txid()]);
    assert_eq!(coin(&mut node, good.txid())["value"], 49.99999);
}

#[test]
fn inverse_the_block_given_is_the_block_mined() {
    let mut node = node_of(3);
    let hash = ask(&mut node, "getblockhash", json!([2])).unwrap();
    let bytes = ask(&mut node, "getblock", json!([hash, 0])).unwrap();
    let block = Block::decode_exact(&hex::decode(bytes.as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(json!(block.block_hash().to_string()), hash);
    let paid = &block.transactions[0].outputs[0].script_pubkey;
    let paid = Destination::of_script(paid).unwrap();
    assert_eq!(encode_destination(&paid, &AddressPrefixes::REGTEST), ANYONE);
}

/// `block-113.json` is what a node said of this block. Each field that is here is there, with the same value.
#[test]
fn inverse_a_block_is_shown_as_a_node_shows_it() {
    let mut node = Node::new();
    for line in include_str!("../../sample/blocks.hex").lines().skip(1) {
        node.chain.take(Block::decode_exact(&hex::decode(line).unwrap()).unwrap());
    }
    let expected: Value = serde_json::from_str(include_str!("block-113.json")).unwrap();
    let shown = ask(&mut node, "getblock", json!([expected["hash"], 2])).unwrap();
    assert_same("the block", &shown, &expected);
    // By default, the names of the transactions alone.
    let shown = ask(&mut node, "getblock", json!([expected["hash"]])).unwrap();
    assert_eq!(shown["tx"][1], expected["tx"][1]["txid"]);
    let first = ask(&mut node, "getblockhash", json!([0])).unwrap();
    let shown = ask(&mut node, "getblock", json!([first])).unwrap();
    assert_eq!((&shown["nTx"], &shown["mediantime"]), (&json!(1), &json!(1_296_688_602)));
}

fn assert_same(place: &str, shown: &Value, expected: &Value) {
    match (shown, expected) {
        (Value::Object(shown), Value::Object(expected)) => {
            for (name, value) in shown {
                assert_same(&format!("{place}, {name}"), value, &expected[name]);
            }
        }
        (Value::Array(shown), Value::Array(expected)) => {
            assert_eq!(shown.len(), expected.len(), "{place}");
            for (value, expected) in shown.iter().zip(expected) {
                assert_same(place, value, expected);
            }
        }
        // A node writes sixteen digits of a difficulty, and seventeen are needed to say it whole.
        (Value::Number(shown), Value::Number(expected)) => {
            let (shown, expected) = (shown.as_f64().unwrap(), expected.as_f64().unwrap());
            assert!((shown - expected).abs() <= 1e-15 * expected.abs(), "{place}: {shown}");
        }
        _ => assert_eq!(shown, expected, "{place}"),
    }
}

#[test]
fn derived_a_payment_of_a_payment_is_mined_in_the_same_block() {
    let mut node = node_of(101);
    let mut last = payment(reward_of(&node, 1), REWARD_SATS - 500);
    send(&mut node, &last).unwrap();
    for _ in 0..9 {
        last = payment(last.txid(), last.outputs[0].value.0 - 500);
        send(&mut node, &last).unwrap();
    }
    ask(&mut node, "generatetoaddress", json!([1, ANYONE])).unwrap();
    let block = node.chain.at(102).unwrap().block.as_ref().unwrap();
    assert_eq!(block.transactions.len(), 11);
    assert_eq!(block.transactions[0].outputs[0].value.0, REWARD_SATS + 10 * 500);
}

/// A payment for later, by its height or by its time: no block takes it, however many are mined until then.
#[test]
fn breaking_a_dated_payment_is_refused_until_its_day() {
    let mut node = node_of(101);
    let mut dated = payment(reward_of(&node, 1), REWARD_SATS - FEE_SATS);
    let too_early = RpcError { code: REFUSED, message: "non-final".to_owned() };
    for lock_time in [103, 4_000_000_000] {
        dated.lock_time = lock_time;
        assert_eq!(send(&mut node, &dated).unwrap_err(), too_early, "{lock_time}");
    }
    dated.lock_time = 103;
    ask(&mut node, "generatetoaddress", json!([2, ANYONE])).unwrap();
    // The next block is the 104th: past the 103rd.
    send(&mut node, &dated).unwrap();

    // The same for a coin that must reach a certain age.
    let mut young = payment(reward_of(&node, 2), REWARD_SATS - FEE_SATS);
    young.inputs[0].sequence = 200;
    let too_young = RpcError { code: REFUSED, message: "non-BIP68-final".to_owned() };
    assert_eq!(send(&mut node, &young).unwrap_err(), too_young);
}

#[test]
fn breaking_a_payment_mined_already_is_said_so() {
    let mut node = node_of(101);
    let payment = payment(reward_of(&node, 1), REWARD_SATS - FEE_SATS);
    send(&mut node, &payment).unwrap();
    ask(&mut node, "generatetoaddress", json!([1, ANYONE])).unwrap();
    let message = "Transaction outputs already in utxo set".to_owned();
    assert_eq!(send(&mut node, &payment).unwrap_err(), RpcError { code: -27, message });
}

/// A test that mines for years: the blocks go faster than the clock, and the chain follows.
#[test]
fn neutral_fifty_thousand_blocks_at_once_are_mined() {
    let mut node = Node::new();
    for _ in 0..50 {
        ask(&mut node, "generatetoaddress", json!([1_000, ANYONE])).unwrap();
    }
    assert_eq!(node.chain.tip().height, 50_000);
}

fn open(patience: Duration) -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || serve(&listener, node_of(2), patience));
    address
}

/// Somebody who does not wait for ever for an answer that never comes.
fn client_of(address: std::net::SocketAddr) -> TcpStream {
    let client = TcpStream::connect(address).unwrap();
    client.set_read_timeout(Some(2 * PATIENCE)).unwrap();
    client
}

/// As a client asks, headers included.
fn asked(address: std::net::SocketAddr, question: &str) -> (String, Value) {
    let mut client = client_of(address);
    let length = question.len();
    write!(client, "POST / HTTP/1.1\r\nContent-Length: {length}\r\n\r\n{question}").unwrap();
    let mut answer = String::new();
    client.read_to_string(&mut answer).unwrap();
    let (headers, answer) = answer.split_once("\r\n\r\n").unwrap();
    (headers.to_owned(), serde_json::from_str(answer).unwrap())
}

#[test]
fn derived_a_client_gets_its_answer_with_the_identifier_of_its_question() {
    let question = r#"{"jsonrpc":"1.0","id":"shop","method":"getblockcount","params":[]}"#;
    let (headers, answer) = asked(open(PATIENCE), question);
    assert!(headers.starts_with("HTTP/1.1 200 OK\r\n"), "{headers}");
    assert_eq!(answer, json!({ "result": 2, "error": null, "id": "shop" }));
}

/// What the program answers to these bytes, when nothing more comes.
fn answer_to_bytes(address: std::net::SocketAddr, bytes: &[u8]) -> String {
    let mut client = client_of(address);
    client.write_all(bytes).unwrap();
    client.shutdown(std::net::Shutdown::Write).unwrap();
    let mut answer = String::new();
    client.read_to_string(&mut answer).unwrap();
    answer
}

/// Node.js and others send a question in pieces when they have not counted it.
#[test]
fn inverse_a_question_in_pieces_is_the_same_question() {
    let address = open(PATIENCE);
    let question = r#"{"id":7,"method":"getblockcount"}"#;
    let (first, second) = question.split_at(9);
    let pieces = format!("9\r\n{first}\r\n{:X}\r\n{second}\r\n0\r\n\r\n", second.len());
    let request = format!("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n{pieces}");
    let answer = answer_to_bytes(address, request.as_bytes());
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    assert!(answer.ends_with("{\"error\":null,\"id\":7,\"result\":2}\n"), "{answer}");
}

/// Whoever sends too much, or half of a question, does not read that their JSON is wrong.
#[test]
fn breaking_a_question_that_did_not_come_whole_is_not_read() {
    let address = open(PATIENCE);
    let long_header = format!("X: {}\r\nContent-Length: 2\r\n", "x".repeat(20_000));
    for (headers, status, reason) in [
        ("Content-Length: 9000001\r\n", "413 Content Too Large", "this message is too long"),
        (&long_header, "431 Request Header Fields Too Large", "the headers are longer than 16 KB"),
        (
            "Transfer-Encoding: gzip\r\n",
            "400 Bad Request",
            "the pieces of the message are not as HTTP has them",
        ),
    ] {
        let request = format!("POST / HTTP/1.1\r\n{headers}\r\n{{}}");
        let answer = answer_to_bytes(address, request.as_bytes());
        assert!(answer.starts_with(&format!("HTTP/1.1 {status}\r\n")), "{answer}");
        assert!(answer.contains(&format!("\"message\":\"{reason}\"")), "{answer}");
    }
    let cut = b"POST / HTTP/1.1\r\nContent-Length: 100\r\n\r\n{\"method\":\"getblockcount\"}";
    assert_eq!(answer_to_bytes(address, cut), "");
}

/// The two forms that clients write, and lists of questions. The answers are those of a node, down to the word.
#[test]
fn derived_each_question_is_answered_in_its_own_form() {
    let node = Mutex::new(node_of(2));
    let answered = |question: Value| answer_to(question.to_string().as_bytes(), &node);
    let new = |id: u32, method: &str| json!({ "jsonrpc": "2.0", "id": id, "method": method });
    let count = json!({ "jsonrpc": "2.0", "result": 2, "id": 1 });
    assert_eq!(answered(new(1, "getblockcount")), ("200 OK", Some(count.clone())));
    // In the new form, a mistake is no error of HTTP. In the old one, it is.
    let error = json!({ "code": UNKNOWN_METHOD, "message": "`stop` is not answered here" });
    let refused = json!({ "jsonrpc": "2.0", "error": error, "id": 2 });
    assert_eq!(answered(new(2, "stop")), ("200 OK", Some(refused.clone())));
    let old = json!({ "result": null, "error": error, "id": 2 });
    assert_eq!(answered(json!({ "id": 2, "method": "stop" })), ("404 Not Found", Some(old)));

    // A list has a list for its answer. A question without a number is done, and nobody waits for its answer.
    let silent = json!({ "jsonrpc": "2.0", "method": "generatetoaddress", "params": [1, ANYONE] });
    let list = json!([new(1, "getblockcount"), silent, new(2, "stop")]);
    assert_eq!(answered(list), ("200 OK", Some(json!([count, refused]))));
    assert_eq!(answered(json!([silent])), ("204 No Content", None));
    assert_eq!(answered(silent), ("204 No Content", None));
    assert_eq!(answered(new(1, "getblockcount")).1.unwrap()["result"], 5);
    assert_eq!(answered(json!([])), ("200 OK", Some(json!([]))));
}

/// By name, in any order, and some of them left out.
#[test]
fn derived_the_parameters_may_have_their_names() {
    let node = Mutex::new(node_of(101));
    let answered = |method: &str, parameters: Value| {
        let question = json!({ "method": method, "params": parameters });
        answer_to(question.to_string().as_bytes(), &node).1.unwrap()
    };
    let hash = answered("getblockhash", json!({ "height": 1 }))["result"].clone();
    let raw = answered("getblock", json!({ "verbosity": 0, "blockhash": hash }));
    assert_eq!(raw, answered("getblock", json!([hash, 0])));
    let txid = answered("getblock", json!([hash]))["result"]["tx"][0].clone();
    let coin = answered("gettxout", json!({ "n": 0, "txid": txid }));
    assert_eq!(coin["result"]["confirmations"], 101);
    let error = json!({ "code": WRONG_PARAMETER, "message": "Unknown named parameter vout" });
    assert_eq!(answered("gettxout", json!({ "txid": txid, "vout": 0 }))["error"], error);
}

/// Somebody opens connections and says nothing, or a letter now and then: the others are answered at once.
#[test]
fn breaking_slow_clients_make_nobody_wait() {
    // One after the other, the slow one would keep the next one for this long: far more than what a busy computer takes to answer.
    let patience_with_each = Duration::from_secs(3);
    let address = open(patience_with_each);
    asked(address, r#"{"method":"getblockcount"}"#); // the server has begun: its start is no wait
    let mut slow = TcpStream::connect(address).unwrap();
    slow.write_all(b"POST / HTTP/1.1\r\nContent-Length: 1000\r\n\r\n").unwrap();
    let started = Instant::now();
    asked(address, r#"{"method":"getblockcount"}"#);
    assert!(started.elapsed() < patience_with_each * 2 / 3, "{:?}", started.elapsed());
    while slow.write_all(b" ").is_ok() {
        assert!(started.elapsed() < Duration::from_secs(20), "it is still there");
        thread::sleep(Duration::from_millis(50));
    }
}
