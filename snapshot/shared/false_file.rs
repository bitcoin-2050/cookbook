//! For the tests: a whole snapshot that holds more bitcoins than can exist.

use bitcoin2050_primitives::BlockHash;
use bitcoin2050_snapshot::{
    Coin, Network, OutPoint, SnapshotCoin, SnapshotMetadata, write_sorted_snapshot,
};

const COIN_COUNT: u32 = 9_000;

/// 9,000 coins of 21 million bitcoins, all of one owner. Their sum does not fit in 64 bits.
pub fn more_than_can_exist(script: &[u8]) -> Vec<u8> {
    let coin = |number| SnapshotCoin {
        outpoint: OutPoint { txid: [7; 32], output_index: number },
        coin: Coin {
            height: 1,
            is_coinbase: false,
            amount_sats: 2_100_000_000_000_000,
            script_pubkey: script.to_vec().into(),
        },
    };
    let mut coins: Vec<SnapshotCoin> = (0..COIN_COUNT).map(coin).collect();
    let metadata = SnapshotMetadata {
        network: Network::Regtest,
        base_block_hash: BlockHash::default(),
        coin_count: COIN_COUNT.into(),
    };
    write_sorted_snapshot(Vec::new(), &metadata, &mut coins).unwrap()
}
