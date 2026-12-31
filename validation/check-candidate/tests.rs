use bitcoin2050_primitives::{
    Block, BlockHeader, ByteReader, Hash256, OutPoint, SerializedAmount, TransactionEncoding,
    TransactionOutput,
};
use sample_node::{
    Refused, SampleNode, blocks, empty_block_after, lost_block, mined_again, too_rich, write_height,
};

use super::*;

#[path = "../shared/sample_node.rs"]
mod sample_node;

fn ledger(node: &SampleNode) -> Ledger {
    let network = network_called("regtest").unwrap();
    Ledger::open(&node.blocks(), network, &node.own()).unwrap()
}

/// The name that nodes give to a refusal, before its sentence.
fn refusal_of(ledger: &Ledger, candidate: Vec<u8>) -> (u32, String) {
    match judge(ledger, candidate).unwrap() {
        Verdict::Refused { height, why } => (height, why.split(": ").next().unwrap().to_owned()),
        good => panic!("{good:?}"),
    }
}

#[test]
fn passing_the_last_blocks_of_the_node_are_valid_where_they_are() {
    let node = SampleNode::of_the_sample();
    let ledger = ledger(&node);
    // Forward and back: each one is judged with the coins of its time.
    for height in [122, 1, 100, 113, 122] {
        let verdict = judge(&ledger, blocks()[height].clone()).unwrap();
        assert_eq!(verdict, Verdict::Valid { height: height as u32 });
    }
}

/// What a pool gets wrong, one thing at a time, with the work done: the electricity would be lost.
#[test]
fn breaking_each_fault_has_the_name_that_nodes_give() {
    let node = SampleNode::of_the_sample();
    let ledger = ledger(&node);
    let last = &blocks()[122];
    let refused = |candidate: Vec<u8>, name: &str| {
        assert_eq!(refusal_of(&ledger, candidate), (122, name.to_owned()));
    };
    refused(too_rich(last), "bad-cb-amount");
    refused(
        mined_again(last, |block| write_height(&mut block.transactions[0], 121, 0)),
        "bad-cb-height",
    );
    refused(mined_again(last, |block| block.header.time = 1_300_000_000), "time-too-old");
    refused(mined_again(last, |block| block.header.time = u32::MAX), "time-too-new");

    let mut another_witness = last.clone();
    let place = another_witness.len() - 20;
    another_witness[place] ^= 1;
    refused(another_witness, "bad-witness-merkle-match");
    let mut without_work = last.clone();
    while refusal_of_work(&without_work).is_none() {
        without_work[76] = without_work[76].wrapping_add(1); // the nonce
    }
    assert_eq!(refusal_of(&ledger, without_work.clone()), (122, "high-hash".to_owned()));
    // The sentence is for a person: no name that only a log needs.
    let Verdict::Refused { why, .. } = judge(&ledger, without_work).unwrap() else { panic!() };
    assert!(why.starts_with("high-hash: its hash "), "{why}");
    refused([last.as_slice(), &[0]].concat(), "not a block");
    refused(last[..last.len() - 1].to_vec(), "not a block");

    // A coin that nobody made.
    let stranger = mined_again(&empty_block_after(&blocks()[112], 113, 1), |block| {
        let mut payment = block.transactions[0].clone();
        payment.inputs[0].previous_output = OutPoint { txid: payment.txid(), output_index: 40 };
        payment.outputs[0].value.0 = 1;
        block.transactions.push(payment);
    });
    let expected = (113, "bad-txns-inputs-missingorspent".to_owned());
    assert_eq!(refusal_of(&ledger, stranger), expected);
}

/// The most classic fault of a pool: the same coin is spent twice in one block, by the same payment or by another. And an amount below zero.
#[test]
fn breaking_a_coin_spent_twice_in_the_block_has_its_name() {
    let node = SampleNode::of_the_sample();
    let ledger = ledger(&node);
    let twice = mined_again(&blocks()[113], |block| {
        block.transactions.push(block.transactions[1].clone());
        commit_to_the_witnesses(block);
    });
    let expected = (113, "bad-txns-inputs-missingorspent".to_owned());
    assert_eq!(refusal_of(&ledger, twice), expected);

    let one_after_the_other = mined_again(&blocks()[113], |block| {
        let mut second = block.transactions[1].clone();
        second.lock_time = 0;
        block.transactions.insert(2, second);
        commit_to_the_witnesses(block);
    });
    assert_eq!(refusal_of(&ledger, one_after_the_other), expected);

    let below_zero = mined_again(&blocks()[113], |block| {
        block.transactions[1].outputs[0].value.0 = -1;
        commit_to_the_witnesses(block);
    });
    assert_eq!(refusal_of(&ledger, below_zero), (113, "bad-txns-vout-negative".to_owned()));
}

/// The coinbase says what the witnesses of the block are (BIP 141): the last output that starts with these six bytes.
fn commit_to_the_witnesses(block: &mut Block) {
    const START: [u8; 6] = [0x6a, 0x24, 0xaa, 0x21, 0xa9, 0xed];
    let root = block.compute_witness_merkle_root();
    let reserved = block.transactions[0].inputs[0].witness.items().next().unwrap();
    let commitment = Hash256::double_sha256(&[root.as_hash().as_bytes(), reserved].concat());
    let outputs = block.transactions[0].outputs.iter_mut().rev();
    let mut commitments = outputs.filter(|output| output.script_pubkey.starts_with(&START));
    let script = [START.as_slice(), commitment.as_bytes()].concat();
    commitments.next().unwrap().script_pubkey = script.into();
}

fn refusal_of_work(block: &[u8]) -> Option<()> {
    use bitcoin2050_consensus::{ChainParameters, check_proof_of_work};
    let header = BlockHeader::decode(&mut ByteReader::new(block)).unwrap();
    check_proof_of_work(&header, ChainParameters::REGTEST.consensus()).is_err().then_some(())
}

#[test]
fn breaking_a_block_that_follows_nothing_known_is_not_judged() {
    let node = SampleNode::of_the_sample();
    let ledger = ledger(&node);
    let mut orphan = blocks()[122].clone();
    orphan[4] ^= 1;
    let parent = BlockHeader::decode(&mut ByteReader::new(&orphan)).unwrap().previous_block_hash;
    let error = judge(&ledger, orphan).unwrap_err().to_string();
    let words = "is not in the files of the node";
    assert_eq!(error, format!("prev-blk-not-found: the block before it, {parent}, {words}"));
    let error = judge(&ledger, vec![]).unwrap_err().to_string();
    assert!(error.starts_with("this is not a block: "), "{error}");
}

/// Its parent breaks a rule, and is in the files all the same.
#[test]
fn breaking_a_block_after_a_bad_one_has_the_name_that_nodes_give() {
    let (node, refused) = (SampleNode::new(), Refused::branch_of_two());
    node.receive(&refused.blocks());
    let error = judge(&ledger(&node), refused.after_the_bad_one).unwrap_err().to_string();
    let words = "bad-prevblk: the block before it is not valid: bad-cb-amount: ";
    assert!(error.starts_with(words), "{error}");
}

/// The files stop at a damaged place: the block is not said to be unknown.
#[test]
fn breaking_files_that_are_damaged_are_no_verdict_on_the_block() {
    let node = SampleNode::new();
    node.receive(&blocks()[..=59]);
    let file = node.blocks().join("blk00000.dat");
    let mut bytes = std::fs::read(&file).unwrap();
    bytes.extend((0..30_000_u32).map(|place| (place * place % 251) as u8 | 1));
    std::fs::write(&file, bytes).unwrap();
    let error = judge(&ledger(&node), blocks()[122].clone()).unwrap_err().to_string();
    assert!(error.starts_with("damaged file: blk00000.dat at byte "), "{error}");
}

/// The software of a pool leaves out the witness of its coinbase, and `submitblock` writes it. The block is good, and it is told what it lacks.
#[test]
fn neutral_a_coinbase_without_its_witness_is_judged_as_submitblock_does() {
    let node = SampleNode::of_the_sample();
    let ledger = ledger(&node);
    let without_it = |block: &[u8]| {
        let mut block = Block::decode_exact(block).unwrap();
        block.transactions[0].inputs[0].witness.edit(Vec::clear);
        block.encode(TransactionEncoding::WithWitness)
    };
    let verdict = judge(&ledger, without_it(&blocks()[113])).unwrap();
    assert_eq!(verdict, Verdict::ValidOnceSubmitted { height: 113 });
    // What else is wrong keeps its name.
    let rich = without_it(&too_rich(&blocks()[113]));
    assert_eq!(refusal_of(&ledger, rich), (113, "bad-cb-amount".to_owned()));
    let another_witness = without_it(&mined_again(&blocks()[113], |block| {
        block.transactions[1].inputs[0].witness.edit(|items| items.push(vec![7]));
    }));
    let expected = (113, "bad-witness-merkle-match".to_owned());
    assert_eq!(refusal_of(&ledger, another_witness), expected);
    // A witness of another size is not left out: it is wrong.
    let short = mined_again(&blocks()[113], |block| {
        block.transactions[0].inputs[0].witness.edit(|items| items[0] = vec![0; 31]);
    });
    assert_eq!(refusal_of(&ledger, short), (113, "bad-witness-nonce-size".to_owned()));
}

/// A block found at the same time as another one, and that lost, breaks no rule.
#[test]
fn neutral_a_block_that_lost_is_as_valid() {
    let node = SampleNode::of_the_sample();
    let verdict = judge(&ledger(&node), lost_block()).unwrap();
    assert_eq!(verdict, Verdict::Valid { height: 115 });
}

/// The coins of the ledger are those of the chain, and not of what was judged: the same block is as good the second time.
#[test]
fn neutral_judging_a_block_changes_nothing_in_the_ledger() {
    let node = SampleNode::of_the_sample();
    let ledger = ledger(&node);
    for _ in 0..3 {
        let verdict = judge(&ledger, blocks()[122].clone()).unwrap();
        assert_eq!(verdict, Verdict::Valid { height: 122 });
        assert_eq!(refusal_of(&ledger, too_rich(&blocks()[122])).1, "bad-cb-amount");
    }
}

#[test]
fn inverse_mined_again_without_a_change_it_is_still_valid() {
    let node = SampleNode::of_the_sample();
    let verdict = judge(&ledger(&node), mined_again(&blocks()[122], |_| {})).unwrap();
    assert_eq!(verdict, Verdict::Valid { height: 122 });
}

/// The same block seven places earlier: its payments are dated, and their day has not come there.
#[test]
fn derived_the_verdict_depends_on_the_place() {
    let node = SampleNode::of_the_sample();
    let too_early = mined_again(&blocks()[113], |changed| {
        let before = Block::decode_exact(&blocks()[105]).unwrap();
        changed.header.previous_block_hash = before.header.block_hash();
        write_height(&mut changed.transactions[0], 106, 0);
    });
    assert_eq!(refusal_of(&ledger(&node), too_early), (106, "bad-txns-nonfinal".to_owned()));
}

/// Two blocks came at the same height. The node keeps both, took one, and wrote nowhere what the other one spent. A candidate may follow either: what was
/// judged after the rival changes nothing for those of the next days.
#[test]
fn neutral_a_block_that_the_node_never_took_changes_nothing_for_the_next_ones() {
    let node = SampleNode::of_the_sample();
    // The one that the node took has payments, and this one none.
    let rival = empty_block_after(&blocks()[112], 113, 7);
    node.receive_one_more(&rival);
    let ledger = ledger(&node);
    let after_the_rival = empty_block_after(&rival, 114, 7);
    for _ in 0..2 {
        let verdict = judge(&ledger, after_the_rival.clone()).unwrap();
        assert_eq!(verdict, Verdict::Valid { height: 114 });
        let daily = judge(&ledger, blocks()[122].clone()).unwrap();
        assert_eq!(daily, Verdict::Valid { height: 122 });
    }
    assert_eq!(judge(&ledger, blocks()[100].clone()).unwrap(), Verdict::Valid { height: 100 });
}

/// A payment that the rival holds cannot come again in a candidate after it.
#[test]
fn derived_a_block_that_the_node_never_took_counts_for_the_one_after_it() {
    let node = SampleNode::of_the_sample();
    let payment = Block::decode_exact(&blocks()[113]).unwrap().transactions[1].clone();
    let with_the_payment = |block: Vec<u8>| {
        mined_again(&block, |block| {
            block.transactions.push(payment.clone());
            block.transactions[0].outputs.push(TransactionOutput {
                value: SerializedAmount(0),
                script_pubkey: [&[0x6a, 0x24, 0xaa, 0x21, 0xa9, 0xed][..], &[0; 32]]
                    .concat()
                    .into(),
            });
            block.transactions[0].inputs[0].witness.edit(|items| items.push(vec![0; 32]));
            commit_to_the_witnesses(block);
        })
    };
    // The block 113 has more payments than this rival: its record is not the one of the rival.
    let rival = with_the_payment(empty_block_after(&blocks()[112], 113, 7));
    node.receive_one_more(&rival);
    let ledger = ledger(&node);
    let again = with_the_payment(empty_block_after(&rival, 114, 7));
    let expected = (114, "bad-txns-BIP30".to_owned());
    assert_eq!(refusal_of(&ledger, again), expected);
    let empty = judge(&ledger, empty_block_after(&rival, 114, 8)).unwrap();
    assert_eq!(empty, Verdict::Valid { height: 114 });
    assert_eq!(judge(&ledger, blocks()[122].clone()).unwrap(), Verdict::Valid { height: 122 });
}

/// The node refused this rival, and keeps it in its files.
#[test]
fn breaking_a_block_after_a_bad_one_that_the_node_never_took_says_why() {
    let node = SampleNode::of_the_sample();
    let bad = too_rich(&empty_block_after(&blocks()[112], 113, 7));
    node.receive_one_more(&bad);
    let ledger = ledger(&node);
    let error = judge(&ledger, empty_block_after(&bad, 114, 7)).unwrap_err().to_string();
    let words = "bad-prevblk: the block before it is not valid: bad-cb-amount: ";
    assert!(error.starts_with(words), "{error}");
    assert_eq!(judge(&ledger, blocks()[122].clone()).unwrap(), Verdict::Valid { height: 122 });
}
