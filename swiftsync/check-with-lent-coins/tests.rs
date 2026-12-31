use bitcoin2050_primitives::BlockHash;
use bitcoin2050_swiftsync::{
    CoinbaseOutputs, GetSpentCoins, HintsfileGenerator, SpentCoinsMessage, StoreAtTarget,
    decode_block_undo,
};
use bitcoin2050_utxo_store::{BlockChanges, CreationRule, ReferenceStore, UtxoStore};

use super::*;

const REGTEST: &ChainParameters = &ChainParameters::REGTEST;
const RIGHT: Checked = Checked { blocks: 122, unspent: 126 };
const WRONG: &str = "a coin lent, a hint or the chain is wrong";

fn chain() -> NodeChain {
    open(concat!(env!("CARGO_MANIFEST_DIR"), "/../sample/blocks"), "regtest").unwrap().0
}

/// The hints of the whole sample, made as the recipe `make-hints` does.
fn hints(chain: &NodeChain) -> Vec<u8> {
    let mut reader = chain.reader();
    let mut changes_of = |height| {
        let block = chain.block_at(height).unwrap();
        let decoded = reader.read_block(block).unwrap().decode().unwrap();
        let changes = BlockChanges::of_block(&decoded, height, CreationRule::MustBeNew).unwrap();
        (changes, CoinbaseOutputs::of_block(REGTEST.network(), height, &block.block_hash))
    };
    let mut unspent = ReferenceStore::new();
    for height in 1..=122 {
        unspent.apply_block(&changes_of(height).0).unwrap();
    }
    let unspent = StoreAtTarget(&unspent);
    let mut generator = HintsfileGenerator::new(122, &unspent);
    for height in 1..=122 {
        let (changes, coinbase) = changes_of(height);
        generator.add_block(height, &changes, coinbase).unwrap();
    }
    generator.finish().unwrap().bytes
}

/// What the files of the lender say, without a call.
fn answer_of(chain: &NodeChain, request: &GetSpentCoins) -> SpentCoinsMessage {
    let mut undos = chain.undo_reader();
    let block = chain.find(&request.block_hash).unwrap().1;
    let spent = decode_block_undo(undos.read_undo(block).unwrap().bytes).unwrap();
    SpentCoinsMessage::of_block_undo(request.block_hash, &spent, request.cutoff)
}

/// The verdict, when each answer goes through `change`.
fn verdict_with(mut change: impl FnMut(&mut SpentCoinsMessage)) -> Result<Checked, String> {
    let chain = chain();
    let borrow = |request: &GetSpentCoins| {
        let mut answer = answer_of(&chain, request);
        change(&mut answer);
        Ok(answer)
    };
    check(&chain, REGTEST, &hints(&chain), borrow).map_err(|error| error.to_string())
}

/// Through true calls: the truth, three lies, a stranger, and somebody in the place of the lender.
#[test]
fn passing_the_truth_goes_through_and_nothing_else_does() {
    let hints = hints(&chain());
    let told = attacks::play(chain(), REGTEST, &hints).unwrap();
    let answers: Vec<&str> = told.iter().map(|line| &line[28..]).collect();
    assert_eq!(answers[0], "122 blocks are right, 126 coins unspent");
    assert_eq!(answers[1], WRONG);
    assert!(answers[2].ends_with(": the coins lent are not those it spends"), "{}", answers[2]);
    assert_eq!(answers[3], "block 1: the coins lent are not those it spends");
    assert!(answers[4].starts_with("the other end does not let us in"), "{}", answers[4]);
    assert!(answers[5].starts_with("another key answers, "), "{}", answers[5]);
}

/// One satoshi, one letter of an address, one block: each lie about one coin, the rest being true.
#[test]
fn breaking_every_lie_is_found() {
    let lies: [fn(&mut SpentCoinsMessage); 3] = [
        |answer| answer.coins[0].coin.amount_sats += 1,
        |answer| {
            let mut script = answer.coins[0].coin.script_pubkey.to_vec();
            *script.last_mut().unwrap() ^= 1;
            answer.coins[0].coin.script_pubkey = script.into();
        },
        |answer| answer.coins[0].coin.height -= 1,
    ];
    for lie in lies {
        let mut is_told = false;
        let verdict = verdict_with(|answer| {
            if !is_told && !answer.coins.is_empty() {
                lie(answer);
                is_told = true;
            }
        });
        assert!(is_told);
        assert_eq!(verdict, Err(WRONG.to_owned()));
    }
}

/// The coins are true, and for another block, that spends as many: it is said at once, and with its height.
#[test]
fn breaking_the_answer_to_another_block_is_refused_at_its_block() {
    let mut question = 0;
    let verdict = verdict_with(|answer| {
        question += 1;
        if question == 70 {
            answer.block_hash = BlockHash::default();
        }
    });
    let words = "block 70: the coins lent are not those it spends";
    assert_eq!(verdict, Err(words.to_owned()));
}

#[test]
fn neutral_an_honest_answer_left_alone_is_right() {
    assert_eq!(verdict_with(|_| ()), Ok(RIGHT));
}

/// A false hint, with true coins, is no better.
#[test]
fn inverse_false_hints_are_not_believed_either() {
    let chain = chain();
    let whole = hints(&chain);
    let mut seen = 0;
    for position in (0..whole.len()).step_by(7) {
        let mut changed = whole.clone();
        changed[position] ^= 1;
        let borrow = |request: &GetSpentCoins| Ok(answer_of(&chain, request));
        seen += u32::from(check(&chain, REGTEST, &changed, borrow).is_err());
    }
    assert_eq!(seen as usize, whole.len().div_ceil(7));
}

/// One question for each block, whether it spends something or not.
#[test]
fn derived_one_question_for_each_block() {
    let mut questions = 0;
    verdict_with(|_| questions += 1).unwrap();
    assert_eq!(questions, 122);
}
