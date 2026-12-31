use bitcoin2050_primitives::{BlockView, Txid, hex};
use bitcoin2050_utxo_store::{BlockChanges, BlockTag, CreationRule, PageStore, PageStoreOptions};

#[cfg(unix)]
use super::test_folder::see_each_file_that_is_closed;
use super::test_folder::{TestFolder, lose_the_last_steps};
use super::*;

/// The folder that `follow-chain` keeps, after this block of the sample.
fn folder_after(name: &str, last_height: u32) -> TestFolder {
    let folder = TestFolder::new(name);
    let start = BlockTag { height: 0, block_hash: [0; 32] };
    let options = PageStoreOptions::default();
    let (mut store, _) = PageStore::open_or_create(&folder.0, start, options).unwrap();
    let blocks = include_str!("../../sample/blocks.hex").lines();
    for (height, line) in (0..=last_height).zip(blocks).skip(1) {
        let bytes = hex::decode(line).unwrap();
        let block = BlockView::decode_exact(&bytes).unwrap();
        let changes = BlockChanges::of_block(&block, height, CreationRule::MustBeNew).unwrap();
        store.apply_block_at(&changes, BlockTag::of_block(height, &block.block_hash())).unwrap();
    }
    store.flush().unwrap();
    folder
}

fn answer(folder: &TestFolder, coin: OutPoint) -> String {
    describe(&Coins::open(&folder.0).unwrap(), coin).unwrap()
}

/// The coin that the payment of the sample, in block 113, spends.
fn spent_coin() -> OutPoint {
    let bytes = hex::decode(include_str!("../../sample/transaction.hex").trim()).unwrap();
    let payment = bitcoin2050_primitives::Transaction::decode_exact(&bytes).unwrap();
    payment.inputs[0].previous_output
}

#[test]
fn passing_a_coin_is_there_until_a_block_spends_it() {
    let before = answer(&folder_after("before", 112), spent_coin());
    assert!(before.starts_with("unspent at block 112: "), "{before}");
    let after = answer(&folder_after("after", 113), spent_coin());
    assert_eq!(after, "not there at block 113: spent, or never made");
}

#[test]
fn breaking_each_refusal_says_what_to_do() {
    let folder = TestFolder::new("empty");
    std::fs::create_dir_all(&folder.0).unwrap();
    let refusal = |folder: &TestFolder| Coins::open(&folder.0).err().unwrap();
    assert_eq!(refusal(&folder), "there are no coins in this folder");
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 0);

    let folder = folder_after("busy", 5);
    let follower = Coins::open(&folder.0).unwrap();
    assert!(refusal(&folder).starts_with("another program follows the chain in this folder"));
    drop(follower);
    lose_the_last_steps(&folder.0);
    let damaged = refusal(&folder);
    assert!(damaged.ends_with(". Run follow-chain on this folder: it repairs it"), "{damaged}");
}

/// Somebody else has the folder for a moment: each of them waits for its turn, and has its answer.
#[test]
fn passing_a_folder_that_is_in_use_is_opened_in_turn() {
    let folder = folder_after("turns", 112);
    let answers: Vec<String> = std::thread::scope(|scope| {
        let readers: Vec<_> =
            (0..20).map(|_| scope.spawn(|| answer(&folder, spent_coin()))).collect();
        readers.into_iter().map(|reader| reader.join().unwrap()).collect()
    });
    assert!(answers.iter().all(|answer| answer.starts_with("unspent at block 112: ")));
}

#[cfg(unix)]
#[test]
fn neutral_a_file_that_may_not_be_read_is_not_a_damage() {
    let folder = folder_after("closed", 5);
    see_each_file_that_is_closed(&folder.0, || Coins::open(&folder.0).map(|_| 0));
}

#[test]
fn breaking_a_coin_named_wrong_is_refused() {
    let txid = spent_coin().txid.to_string();
    assert_eq!(coin_named(&txid, "0").unwrap().txid, spent_coin().txid);
    // Copied from a page, it often brings a space.
    assert_eq!(coin_named(&format!(" {txid}\n"), "0").unwrap().txid, spent_coin().txid);
    let refused = coin_named(&txid, "-1").unwrap_err();
    assert_eq!(refused, "-1: give the number of an output, from 0");
    assert!(coin_named(&txid[1..], "0").unwrap_err().starts_with(&txid[1..]));
}

#[test]
fn neutral_a_coin_that_never_was_is_not_there() {
    let never = OutPoint { txid: Txid::default(), output_index: 0 };
    assert!(answer(&folder_after("never", 5), never).starts_with("not there"));
}

/// The same 32 bytes read the other way are another transaction: hence `parse`.
#[test]
fn inverse_an_identifier_read_backwards_is_another_coin() {
    let mut backwards = *spent_coin().txid.as_hash().as_bytes();
    backwards.reverse();
    let hash = bitcoin2050_primitives::Hash256::from_bytes(backwards);
    let coin = OutPoint { txid: Txid::from_hash(hash), ..spent_coin() };
    assert!(answer(&folder_after("backwards", 112), coin).starts_with("not there"));
}

#[test]
fn derived_the_amount_is_shown_in_bitcoins() {
    let answer = answer(&folder_after("amount", 112), spent_coin());
    assert!(answer.contains(" BTC, made by block "), "{answer}");
}
