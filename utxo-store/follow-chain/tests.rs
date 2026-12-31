use bitcoin2050_utxo_store::{BlockTag, EngineError, PageStore, PageStoreOptions};

#[cfg(unix)]
use super::test_folder::see_each_file_that_is_closed;
use super::test_folder::{
    TestFolder, leave_a_start_that_was_killed, lose_the_last_steps, see_each_damage,
};
use super::*;

fn followed(folder: &TestFolder) -> PageStore {
    follow(&chain(), &folder.0, |_| ()).unwrap()
}

fn chain() -> NodeChain {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks");
    NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap()
}

fn total_sats(store: &PageStore) -> u64 {
    let mut total = 0;
    let walk = store.coin_walk_snapshot().unwrap();
    walk.for_each_coin_in_key_order(|_, coin| {
        total += coin.amount_sats;
        Ok(())
    })
    .unwrap();
    total
}

#[test]
fn passing_the_coins_are_those_that_the_node_counts() {
    let folder = TestFolder::new("passing");
    let store = followed(&folder);
    let counted = include_str!("../../sample/coins.json");
    assert!(counted.contains(&format!("\"txouts\": {},", store.coin_count())));
    assert!(counted.contains(&format!("\"total_amount\": {}.", total_sats(&store) / 100_000_000)));
}

#[test]
fn neutral_a_second_run_changes_nothing() {
    let folder = TestFolder::new("neutral");
    let first = followed(&folder);
    let expected = (first.coin_count(), first.last_commit().tag);
    drop(first);
    let second = followed(&folder);
    assert_eq!((second.coin_count(), second.last_commit().tag), expected);
}

#[test]
fn inverse_a_first_run_that_was_killed_starts_again() {
    let folder = TestFolder::new("killed");
    leave_a_start_that_was_killed(&folder.0);
    assert_eq!(followed(&folder).last_commit().tag.height, 122);
}

/// The store followed the block that lost, then the program starts again on the chain that won.
#[test]
fn inverse_a_block_that_lost_is_undone_before_going_on() {
    let folder = TestFolder::new("inverse");
    let chain = chain();
    let lost = &chain.stale_blocks()[0];
    let (parent_height, _) = chain.find(&lost.previous_block_hash).unwrap();
    let start = BlockTag::of_block(0, &chain.block_at(0).unwrap().block_hash);
    let options = PageStoreOptions::default();
    let (mut store, _) = PageStore::open_or_create(&folder.0, start, options).unwrap();
    for (height, block) in chain.blocks().skip(1).take_while(|(height, _)| *height <= parent_height)
    {
        let changes = coins::changes_of(&mut chain.reader(), block, height).unwrap();
        store.apply_block_at(&changes, BlockTag::of_block(height, &block.block_hash)).unwrap();
    }
    let height = parent_height + 1;
    let changes = coins::changes_of(&mut chain.reader(), lost, height).unwrap();
    store.apply_block_at(&changes, BlockTag::of_block(height, &lost.block_hash)).unwrap();
    store.flush().unwrap();
    drop(store);

    let mut told = Vec::new();
    let store = follow(&chain, &folder.0, |step| told.push(step)).unwrap();
    assert_eq!(told, [Step::WentBack { height, block_hash: lost.block_hash }]);
    let fresh_folder = TestFolder::new("inverse-fresh");
    let fresh = followed(&fresh_folder);
    assert_eq!(store.last_commit().tag, fresh.last_commit().tag);
    assert_eq!(total_sats(&store), total_sats(&fresh));
}

#[test]
fn breaking_the_coins_of_another_chain_are_refused() {
    let folder = TestFolder::new("breaking");
    let elsewhere = BlockTag { height: 0, block_hash: [7; 32] };
    let options = PageStoreOptions::default();
    drop(PageStore::open_or_create(&folder.0, elsewhere, options).unwrap());
    let error = follow(&chain(), &folder.0, |_| ()).err().unwrap();
    assert_eq!(error.to_string(), "the coins are those of another chain");
}

/// The disk loses the end of the folder: the next run finds the same coins again, from the blocks of the node.
#[test]
fn breaking_a_damaged_folder_is_repaired_from_the_blocks() {
    let folder = TestFolder::new("damaged");
    let store = followed(&folder);
    let expected = (store.coin_count(), total_sats(&store));
    drop(store);
    lose_the_last_steps(&folder.0);
    let refused = PageStore::open(&folder.0, PageStoreOptions::default()).err();
    assert!(matches!(refused, Some(EngineError::JournalDamaged { .. })), "{refused:?}");
    let store = followed(&folder);
    assert_eq!((store.coin_count(), total_sats(&store)), expected);
}

#[test]
fn breaking_each_file_that_is_damaged_is_told() {
    let folder = TestFolder::new("each-damage");
    let expected = followed(&folder).coin_count().try_into().unwrap();
    see_each_damage(&folder.0, expected, &["remove this folder", "remove this one"], |copy| {
        let store = follow(&chain(), copy, |_| ()).map_err(|error| error.to_string())?;
        Ok(store.coin_count().try_into().unwrap())
    });
}

#[cfg(unix)]
#[test]
fn neutral_a_file_that_may_not_be_read_is_not_a_damage() {
    let folder = TestFolder::new("closed");
    drop(followed(&folder));
    see_each_file_that_is_closed(&folder.0, || {
        follow(&chain(), &folder.0, |_| ()).map(|_| 0).map_err(|error| error.to_string())
    });
}

#[test]
fn breaking_a_folder_in_use_and_an_unknown_network_are_refused() {
    let folder = TestFolder::new("busy");
    let store = followed(&folder);
    let error = follow(&chain(), &folder.0, |_| ()).err().unwrap();
    assert_eq!(error.to_string(), "another program has this folder open");
    drop(store);
    let refused = network_called("main").err();
    assert_eq!(refused.unwrap(), "main: a network is mainnet, testnet4, signet or regtest");
}

/// 122 blocks after the first, 50 bitcoins each: fees only move coins from one hand to another.
#[test]
fn derived_the_coins_add_up_to_the_subsidies() {
    let folder = TestFolder::new("derived");
    let store = followed(&folder);
    assert_eq!(total_sats(&store), 122 * 5_000_000_000);
}
