use std::fs;
use std::path::PathBuf;

use bitcoin2050_consensus::Network;
use bitcoin2050_primitives::{BlockHash, Hash256};
use bitcoin2050_swiftsync::Hintsfile;
use bitcoin2050_utxo_store::{
    ApplyError, BlockChanges, BlockTag, CreationRule, PageStore, PageStoreOptions, is_unspendable,
};

use super::*;
use crate::coins::changes_of;

/// A folder for the coins, removed at the end.
struct Coins(PathBuf);

impl Coins {
    fn new(test: &str) -> Self {
        Self(std::env::temp_dir().join(format!("make-hints-{}-{test}", std::process::id())))
    }

    fn followed(&self) -> PageStore {
        follow(&chain(), &self.0, |_| ()).unwrap()
    }

    fn hints(&self) -> Vec<u8> {
        let coins = self.followed();
        hints_of(&chain(), Network::Regtest, &coins, coins.last_commit().tag.height).unwrap()
    }
}

impl Drop for Coins {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn chain() -> NodeChain {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks");
    NodeChain::open(&folder, network_called("regtest").unwrap().0).unwrap()
}

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, impl std::fmt::Display>) -> String {
    outcome.err().unwrap().to_string()
}

#[test]
fn passing_the_hints_count_the_coins_that_are_left() {
    let coins = Coins::new("passing");
    let file = coins.hints();
    let hints = Hintsfile::parse_for_height(&file, 122).unwrap();
    assert_eq!(hints.unspent_output_count().unwrap(), 126);
    // The node of the sample counted its own coins.
    assert!(include_str!("../../sample/coins.json").contains("\"txouts\": 126,"));
}

/// The sample has 122 blocks after the first: hints for more would be hints of nothing.
#[test]
fn breaking_a_chain_shorter_than_asked_makes_no_file() {
    let folder = Coins::new("shorter");
    let coins = folder.followed();
    assert_eq!(
        refusal(hints_of(&chain(), Network::Regtest, &coins, 123)),
        "122 blocks in a hints file for height 123"
    );
}

/// The folder was made with a node of another network.
#[test]
fn breaking_the_coins_of_another_chain_are_refused() {
    let folder = Coins::new("another");
    let elsewhere = BlockHash::from_hash(Hash256::from_bytes([7; 32]));
    let tag = BlockTag::of_block(0, &elsewhere);
    drop(PageStore::open_or_create(&folder.0, tag, PageStoreOptions::default()).unwrap());
    let refusal = refusal(follow(&chain(), &folder.0, |_| ()));
    assert_eq!(refusal, "the coins are those of another chain");
}

/// The last block that the folder knows has lost its place since. Its coins are taken back, and nothing is read again from the start.
#[test]
fn inverse_a_block_that_lost_is_taken_back() {
    let (folder, chain) = (Coins::new("lost"), chain());
    let lost = &chain.stale_blocks()[0];
    let (parent_height, _) = chain.find(&lost.previous_block_hash).unwrap();
    let start = BlockTag::of_block(0, &chain.block_at(0).unwrap().block_hash);
    let (mut coins, _) =
        PageStore::open_or_create(&folder.0, start, PageStoreOptions::default()).unwrap();
    let before = chain.blocks().skip(1).take_while(|(height, _)| *height <= parent_height);
    for (height, block) in before.chain([(parent_height + 1, lost)]) {
        let changes = changes_of(&mut chain.reader(), block, height).unwrap();
        coins.apply_block_at(&changes, BlockTag::of_block(height, &block.block_hash)).unwrap();
    }
    coins.flush().unwrap();
    drop(coins);

    let mut steps = Vec::new();
    drop(follow(&chain, &folder.0, |step| steps.push(step)).unwrap());
    let height = parent_height + 1;
    assert_eq!(steps, [Step::WentBack { height, block_hash: lost.block_hash }]);
    assert_eq!(folder.hints(), Coins::new("lost-fresh").hints());
}

/// Two blocks of 2010, 91,842 and 91,880, make the same coin as an older one, which nobody had spent. It took its place.
#[test]
fn neutral_the_two_old_blocks_that_repeat_a_coin_are_followed() {
    let (folder, chain) = (Coins::new("repeated"), chain());
    let mut coins = folder.followed();
    let last = chain.blocks().next_back().unwrap().1;
    for height in [91_842, 91_880] {
        let again = changes_of(&mut chain.reader(), last, height).unwrap();
        coins.apply_block_at(&again, BlockTag::of_block(height, &last.block_hash)).unwrap();
    }
    // Anywhere else, it is an error.
    let again = changes_of(&mut chain.reader(), last, 91_843).unwrap();
    let error = coins.apply_block_at(&again, BlockTag::of_block(91_843, &last.block_hash));
    assert!(matches!(error, Err(ApplyError::DuplicateCoin { .. })), "{error:?}");
}

#[test]
fn neutral_a_folder_that_serves_again_gives_the_same_bytes() {
    let coins = Coins::new("again");
    let first = coins.hints();
    assert_eq!(coins.hints(), first);
    assert_eq!(Coins::new("fresh").hints(), first);
}

/// Read back, the hints say of each output of each block whether its coin is still there.
#[test]
fn inverse_the_hints_of_a_block_name_its_unspent_outputs() {
    let folder = Coins::new("inverse");
    let file = folder.hints();
    let hints = Hintsfile::parse_for_height(&file, 122).unwrap();
    let chain = chain();
    let coins = folder.followed();
    let mut reader = chain.reader();
    let mut spent = 0;
    for (height, block) in chain.blocks().skip(1) {
        let decoded = reader.read_block(block).unwrap().decode().unwrap();
        let changes = BlockChanges::of_block(&decoded, height, CreationRule::MustBeNew).unwrap();
        let unspent = hints.block_unspent_indices(height).unwrap();
        let created = changes.transactions.iter().flat_map(|each| &each.created);
        // An output that nobody can ever spend, such as one that holds data, has no number.
        let created = created.filter(|creation| !is_unspendable(&creation.coin.script_pubkey));
        for (index, creation) in (0..).zip(created) {
            let is_there = coins.coin(&creation.outpoint).unwrap().is_some();
            assert_eq!(unspent.contains(index), is_there, "output {index} of block {height}");
            spent += u32::from(!is_there);
        }
    }
    assert!(spent > 0);
}

#[test]
fn derived_the_file_is_small() {
    assert!(Coins::new("derived").hints().len() < 1_000);
}
