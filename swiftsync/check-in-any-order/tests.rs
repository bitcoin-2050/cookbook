use bitcoin2050_block_files::NetworkMagic;
use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_primitives::{BlockView, TransactionEncoding, Witness};
use bitcoin2050_swiftsync::{HintsfileWriter, UnspentIndices};
use coins::check_integrity;

use super::*;

const REGTEST: &ChainParameters = &ChainParameters::REGTEST;

fn chain() -> NodeChain {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks");
    NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap()
}

/// Up to block 110 no payment was made: what is unspent is the first output of each block.
const LAST_HEIGHT: u32 = 110;

fn hints_with(lie_at: Option<u32>) -> Vec<u8> {
    let mut writer = HintsfileWriter::new(LAST_HEIGHT);
    for height in 1..=LAST_HEIGHT {
        let unspent = if lie_at == Some(height) { vec![] } else { vec![0] };
        writer.add_block(&UnspentIndices::new(unspent).unwrap()).unwrap();
    }
    writer.finish().unwrap()
}

/// The words of a refusal.
fn refusal<Answer>(outcome: Result<Answer, impl std::fmt::Display>) -> String {
    outcome.err().unwrap().to_string()
}

/// Somebody changed one bit of the address that the reward of a block pays. No sum sees it: the coin has another owner, and
/// is unspent all the same.
#[test]
fn breaking_a_reward_that_pays_somebody_else_is_found() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks");
    let folder = std::env::temp_dir().join(format!("check-in-any-order-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for file in ["blk00000.dat", "rev00000.dat", "xor.dat"] {
        std::fs::copy(sample.join(file), folder.join(file)).unwrap();
    }
    let whole = chain();
    let block = whole.block_at(50).unwrap();
    let mut reader = whole.reader();
    let read = reader.read_block(block).unwrap();
    let bytes = read.bytes.to_vec();
    let coinbase = read.decode().unwrap().to_owned_block().transactions.remove(0);
    let paid = coinbase.outputs[0].script_pubkey.to_vec();
    let in_block = bytes.windows(paid.len()).position(|window| window == paid).unwrap();
    let in_file = usize::try_from(block.location.block_offset_bytes()).unwrap() + in_block;
    let mut file = std::fs::read(folder.join("blk00000.dat")).unwrap();
    file[in_file + paid.len() - 1] ^= 1;
    std::fs::write(folder.join("blk00000.dat"), file).unwrap();

    let changed = NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap();
    let error = check(&changed, REGTEST, &hints_with(None), 4).unwrap_err();
    std::fs::remove_dir_all(&folder).unwrap();

    assert_eq!(error.to_string(), "block 50: its transactions are not those of its header");
}

/// The payment of block 113, with one bit of its signature changed, then without any signature.
#[test]
fn breaking_a_damaged_signature_and_one_taken_out_are_found() {
    let chain = chain();
    let mut reader = chain.reader();
    let stored = reader.read_block(chain.block_at(113).unwrap()).unwrap();
    let block = stored.decode().unwrap();
    let signature = block.transactions[1].inputs()[0].witness().items().next().unwrap();
    let mut bytes = stored.bytes.to_vec();
    let place = bytes.windows(signature.len()).position(|window| window == signature).unwrap();
    bytes[place + 20] ^= 1;
    let check = |bytes: &[u8], height, parameters| {
        let block = BlockView::decode_exact(bytes).unwrap();
        check_integrity(&block, height, parameters).map_err(|error| error.to_string())
    };
    let refused = check(&bytes, 113, REGTEST).unwrap_err();
    assert_eq!(refused, "block 113: its signatures are not those that it commits to");

    let mut stripped = block.to_owned_block();
    let inputs = stripped.transactions.iter_mut().flat_map(|each| &mut each.inputs);
    inputs.for_each(|input| input.witness = Witness::default());
    let stripped = stripped.encode(TransactionEncoding::WithWitness);
    let refused = check(&stripped, 481_824, &ChainParameters::MAINNET).unwrap_err();
    assert_eq!(refused, "block 481824: its signatures were taken out");
    // One block earlier the rule had not begun, and the main network has such blocks.
    assert_eq!(check(&stripped, 481_823, &ChainParameters::MAINNET), Ok(()));
}

/// Nothing follows the coin of the first block, which nobody can spend. A change in it is told all the same, and so is another network.
#[test]
fn breaking_the_first_block_is_looked_at_too() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample/blocks");
    let folder = std::env::temp_dir().join(format!("any-order-first-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for file in ["rev00000.dat", "xor.dat"] {
        std::fs::copy(sample.join(file), folder.join(file)).unwrap();
    }
    let mut file = std::fs::read(sample.join("blk00000.dat")).unwrap();
    let first = chain().block_at(0).unwrap().location;
    file[usize::try_from(first.block_offset_bytes()).unwrap() + 200] ^= 1;
    std::fs::write(folder.join("blk00000.dat"), file).unwrap();
    let changed = NodeChain::open(&folder, NetworkMagic::REGTEST).unwrap();
    let error = refusal(check(&changed, REGTEST, &hints_with(None), 2));
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(error, "block 0: its transactions are not those of its header");

    let error = refusal(check(&chain(), &ChainParameters::SIGNET, &hints_with(None), 2));
    assert!(error.ends_with(" is not the first of this network"), "{error}");
}

fn verdict(hints: &[u8], threads: usize) -> Result<Unspent, String> {
    check(&chain(), REGTEST, hints, threads).map_err(|error| error.to_string())
}

/// One coin of 50 bitcoins for each block.
const RIGHT: Unspent = Unspent { up_to: LAST_HEIGHT, count: 110, amount_sats: 110 * 5_000_000_000 };

#[test]
fn passing_the_coins_of_the_chain_are_all_accounted_for() {
    assert_eq!(verdict(&hints_with(None), 4), Ok(RIGHT));
}

#[test]
fn breaking_one_false_hint_is_found() {
    for height in [1, 57, LAST_HEIGHT] {
        let error = verdict(&hints_with(Some(height)), 4).unwrap_err();
        assert_eq!(error, "a hint, a coin or the chain is wrong", "block {height}");
    }
}

#[test]
fn breaking_hints_of_another_chain_or_cut_are_refused() {
    let mut longer = HintsfileWriter::new(500);
    for _ in 0..500 {
        longer.add_block(&UnspentIndices::default()).unwrap();
    }
    assert_eq!(verdict(&longer.finish().unwrap(), 1).unwrap_err(), "the hints go past the chain");
    let whole = hints_with(None);
    assert_eq!(
        refusal(verdict(&whole[..whole.len() - 1], 1)),
        "hints file: byte 338: input ends early, 1 byte needed, 0 available"
    );
}

#[test]
fn neutral_the_number_of_threads_does_not_change_the_answer() {
    for threads in [1, 2, 16] {
        assert_eq!(verdict(&hints_with(None), threads), Ok(RIGHT));
    }
}

/// Hints for a part of the chain say where the coins were then.
#[test]
fn inverse_hints_that_stop_earlier_tell_the_coins_of_that_day() {
    let mut writer = HintsfileWriter::new(40);
    for _ in 0..40 {
        writer.add_block(&UnspentIndices::new(vec![0]).unwrap()).unwrap();
    }
    let earlier = Unspent { up_to: 40, count: 40, amount_sats: 40 * 5_000_000_000 };
    assert_eq!(verdict(&writer.finish().unwrap(), 3), Ok(earlier));
}

/// Somebody gives hints that are right, and that stop at the block 110 of 122: what follows was not looked at, and it is said.
#[test]
fn breaking_hints_that_stop_before_the_chain_are_not_a_yes() {
    let refusal = refuse_a_rest(&chain(), LAST_HEIGHT).unwrap_err();
    let words =
        "the hints stop at block 110, and the chain at block 122: what is between was not checked";
    assert_eq!(refusal, words);
    assert_eq!(refuse_a_rest(&chain(), 122), Ok(()));
}

#[test]
fn derived_a_block_whose_hints_are_too_many_is_named() {
    let mut writer = HintsfileWriter::new(1);
    writer.add_block(&UnspentIndices::new(vec![0, 40]).unwrap()).unwrap();
    let error = verdict(&writer.finish().unwrap(), 1).unwrap_err();
    assert_eq!(error, "block 1: hints for 41 outputs, and it has 1");
}
