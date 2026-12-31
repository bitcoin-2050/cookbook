use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, ChainParameters, HeaderAncestry, UnixTimeSeconds,
    check_proof_of_work,
};
use bitcoin2050_primitives::{BlockHeader, hex};

use super::*;
use crate::branches::{Answer, Branch};

const NOW: UnixTimeSeconds = UnixTimeSeconds::new(1_900_000_000);

fn sample(file: &str) -> Vec<BlockHeader> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample");
    read_headers(&folder.join(file)).unwrap()
}

fn headers() -> Vec<BlockHeader> {
    sample("headers.hex")
}

/// The headers up to block 114, then a block found at the same time as block 115, and that lost.
fn other_branch() -> Vec<BlockHeader> {
    sample("other-branch.hex")
}

fn lost() -> BlockHeader {
    other_branch()[115]
}

fn store() -> HeaderStore {
    HeaderStore::new(&ChainParameters::REGTEST)
}

fn send(store: &mut HeaderStore, headers: &[BlockHeader]) -> Vec<String> {
    let mut news = Vec::new();
    receive_all(store, headers, NOW, &mut |text| news.push(text)).unwrap();
    news
}

#[test]
fn passing_the_branch_with_the_most_work_is_followed_and_says_what_to_undo() {
    let mut store = store();
    assert_eq!(send(&mut store, &other_branch()), [""; 0]);
    assert_eq!(store.tip(), Some((115, lost().block_hash())));

    let news = send(&mut store, &headers());
    assert_eq!(news, ["more work on another branch: undo the blocks after 114"]);
    assert_eq!(store.tip(), Some((122, headers()[122].block_hash())));
}

#[test]
fn breaking_a_header_without_its_work_is_refused_in_words() {
    let mut store = store();
    send(&mut store, &headers());
    let mut wrong = headers()[122];
    while check_proof_of_work(&wrong, ChainParameters::REGTEST.consensus()).is_ok() {
        wrong.nonce += 1;
    }
    let Answer::Refused(why) = store.receive(&wrong, NOW).unwrap() else {
        panic!("it was not refused");
    };
    assert!(why.ends_with("the work was not done"), "{why}");
}

#[test]
fn breaking_a_header_without_its_parent_or_of_tomorrow_is_not_held_against_who_sent_it() {
    let mut store = store();
    assert_eq!(store.receive(&headers()[5], NOW), Ok(Answer::AskForItsParent));
    // The clock of this computer is late: block 1 is in its future.
    let long_ago = UnixTimeSeconds::new(1_300_000_000);
    store.receive(&headers()[0], long_ago).unwrap();
    assert_eq!(store.receive(&headers()[1], long_ago), Ok(Answer::AskAgainLater));
    assert_eq!(store.receive(&headers()[1], NOW), Ok(Answer::Accepted));
}

/// Two miners find a block at the same time: the first one heard stays, until one of the two goes on.
#[test]
fn neutral_a_branch_with_the_same_work_changes_nothing() {
    let mut store = store();
    send(&mut store, &headers()[..=115]);
    let tip = store.tip();
    assert_eq!(store.receive(&lost(), NOW), Ok(Answer::Accepted));
    assert_eq!(store.receive(&lost(), NOW), Ok(Answer::AlreadyKnown));
    assert_eq!(store.tip(), tip);
}

#[test]
fn inverse_the_order_of_the_sources_does_not_change_the_chain() {
    let (mut one, mut other) = (store(), store());
    send(&mut one, &other_branch());
    send(&mut one, &headers());
    send(&mut other, &headers());
    send(&mut other, &other_branch());
    assert_eq!(one.tip(), other.tip());
}

/// The past of a header is that of its own branch, never the one that is followed.
#[test]
fn derived_a_branch_gives_its_own_headers() {
    let mut store = store();
    send(&mut store, &headers());
    store.receive(&lost(), NOW).unwrap();
    let last = lost().block_hash();
    let branch = Branch::ending_at(last, &store);
    // Backwards, then forwards again.
    for height in [115, 114, 3, 115] {
        let expected = if height == 115 { lost() } else { headers()[height] };
        let given = branch.header_at(BlockHeight::new(height as u32));
        assert_eq!(given, Some(AncestorHeader::from(&expected)), "{height}");
    }
    assert_eq!(branch.header_at(BlockHeight::new(116)), None);
}

/// A block of regtest takes two tries: here is one after `parent`, another one for each version.
fn child_of(parent: &BlockHeader, version: i32) -> BlockHeader {
    let (previous_block_hash, time) = (parent.block_hash(), parent.time + 1);
    let mut child = BlockHeader { version, previous_block_hash, time, nonce: 0, ..*parent };
    while check_proof_of_work(&child, ChainParameters::REGTEST.consensus()).is_err() {
        child.nonce += 1;
    }
    child
}

/// The chain goes on for 1,100 blocks. Somebody sends branches that leave it near its start, as many as they want: none is kept.
#[test]
fn breaking_branches_that_leave_the_chain_long_ago_do_not_fill_the_memory() {
    let (mut store, mut chain) = (store(), headers());
    for _ in 0..1_100 {
        chain.push(child_of(chain.last().unwrap(), 4));
    }
    assert_eq!(send(&mut store, &chain), [""; 0]);
    let tip = store.tip();
    for version in 5..55 {
        let false_header = child_of(&chain[100], version);
        assert_eq!(store.receive(&false_header, NOW).unwrap(), Answer::TooFarBehind);
    }
    // One that leaves it this week may still win: it is kept.
    let recent = child_of(&chain[1_200], 5);
    assert_eq!(store.receive(&recent, NOW).unwrap(), Answer::Accepted);
    assert_eq!(store.tip(), tip);
}

/// The first header of the main network alone follows every rule, and has not the work of its chain.
#[test]
fn breaking_a_source_with_too_little_work_leaves_nothing_in_the_store() {
    let first = "0100000000000000000000000000000000000000000000000000000000000000000000003ba3edfd7a7b12\
                 b27ac72c3e67768f617fc81bc3888a51323a9fb8aa4b1e5e4a29ab5f49ffff001d1dac2b7c";
    let first = BlockHeader::decode_exact(&hex::decode(first).unwrap()).unwrap();
    let mut store = HeaderStore::new(&ChainParameters::MAINNET);
    let news = send(&mut store, &[first]);
    let words = "too little work: these headers are not the whole chain, or not the real one";
    assert_eq!(news, [words]);
    assert_eq!(store.tip(), None);
}
