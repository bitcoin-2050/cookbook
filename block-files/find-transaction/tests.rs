use bitcoin2050_block_files::NetworkMagic;

use super::*;

fn chain() -> NodeChain {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks");
    NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap()
}

fn payment() -> Txid {
    include_str!("../../sample/transaction.txid").trim().parse().unwrap()
}

/// The transaction that pays the miner of a block.
fn first_of(chain: &NodeChain, height: u32) -> Txid {
    let mut reader = chain.reader();
    let block = reader.read_block(chain.block_at(height).unwrap()).unwrap().decode().unwrap();
    block.transaction_identifiers()[0].txid
}

/// What is found, in the order in which it is, and what is not.
fn search(chain: &NodeChain, wanted: &[Txid]) -> (Vec<Place>, HashSet<Txid>) {
    let mut places = Vec::new();
    let missing = find(chain, wanted.iter().copied().collect(), |place| {
        places.push(place);
        Ok(())
    });
    (places, missing.unwrap())
}

#[test]
fn passing_a_payment_is_found_in_its_block() {
    let (places, missing) = search(&chain(), &[payment()]);
    let [place] = places.as_slice() else { panic!("{places:?}") };
    assert_eq!((place.height, place.position), (113, 1));
    assert_eq!(date_of(day_of(place.time)), "2026-12-26");
    assert!(missing.is_empty());
}

/// One reading of the chain for all of them, from the last block back.
#[test]
fn passing_several_are_found_in_one_reading() {
    let chain = chain();
    let wanted = [first_of(&chain, 2), payment(), first_of(&chain, 122)];
    let heights: Vec<u32> = search(&chain, &wanted).0.iter().map(|place| place.height).collect();
    assert_eq!(heights, [122, 113, 2]);
}

#[test]
fn breaking_an_identifier_cut_short_is_refused() {
    let refusal = read_txids(&["fd0bb531".to_owned()]).unwrap_err();
    assert_eq!(refusal, "fd0bb531: a hash has 64 hexadecimal digits, not 8");
    assert_eq!(read_txids(&[]).unwrap_err(), "give one transaction or more to look for");
}

#[test]
fn neutral_an_unknown_transaction_does_not_hide_the_others() {
    let (places, missing) = search(&chain(), &[Txid::default(), payment()]);
    assert_eq!(places.len(), 1);
    assert_eq!(missing, HashSet::from([Txid::default()]));
}

#[test]
fn inverse_the_place_leads_back_to_the_transaction() {
    let chain = chain();
    let (places, _) = search(&chain, &[payment()]);
    let mut reader = chain.reader();
    let block = chain.block_at(places[0].height).unwrap();
    let identifiers = reader.read_block(block).unwrap().decode().unwrap().transaction_identifiers();
    assert_eq!(identifiers[places[0].position].txid, payment());
}

#[test]
fn derived_the_block_named_is_the_one_at_that_height() {
    let chain = chain();
    let (places, _) = search(&chain, &[payment()]);
    assert_eq!(chain.block_at(places[0].height).unwrap().block_hash, places[0].block_hash);
}
