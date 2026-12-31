//! Asks somebody for the coins that a block spent, and answers. The messages are those that BIP 455, a draft, describes for nodes.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;

use bitcoin2050_block_files::NodeChain;
use bitcoin2050_private_line::{CallError, KnownPeer, MOST_BYTES};
use bitcoin2050_swiftsync::{GetSpentCoins, SpentCoinsMessage, decode_block_undo};

/// The name of this program in each call: a call to it is worth nothing in another one.
pub const PURPOSE: &str = "check-with-lent-coins v1";
/// Above what the coins of any block take. A lender who sends more is let go.
const MOST_ANSWER_BYTES: usize = 64 << 20;

/// Answers one borrower, block after block, from the files `rev*.dat` of the node. Gives the number of blocks, once they hang up.
pub fn lend(borrower: &mut KnownPeer, chain: &NodeChain) -> Result<u32, Box<dyn Error>> {
    let mut undos = chain.undo_reader();
    let mut block_count = 0;
    loop {
        let request = match borrower.hear("coins") {
            Err(CallError::HungUp) => return Ok(block_count),
            request => GetSpentCoins::decode(&request?)?,
        };
        let Some((_, block)) = chain.find(&request.block_hash) else {
            borrower.decline("this block is not on my chain")?;
            continue;
        };
        let spent = decode_block_undo(undos.read_undo(block)?.bytes)?;
        let answer = SpentCoinsMessage::of_block_undo(request.block_hash, &spent, request.cutoff);
        // The coins of a full block do not fit in one message.
        for piece in answer.encode()?.chunks(MOST_BYTES) {
            borrower.say("piece", piece)?;
        }
        borrower.say("end", b"")?;
        block_count += 1;
    }
}

/// The coins of one block, as the lender gives them: whether they are true is another question.
pub fn borrow(
    lender: &mut KnownPeer,
    request: &GetSpentCoins,
) -> Result<SpentCoinsMessage, Box<dyn Error>> {
    lender.say("coins", &request.encode())?;
    let mut answer = Vec::new();
    loop {
        match lender.hear_any()? {
            (word, piece) if word == "piece" => answer.extend(piece),
            (word, _) if word == "end" => return Ok(SpentCoinsMessage::decode(&answer)?),
            (word, _) => return Err(format!("the lender said {word:?}").into()),
        }
        if answer.len() > MOST_ANSWER_BYTES {
            return Err("the lender sends more coins than a block can spend".into());
        }
    }
}
