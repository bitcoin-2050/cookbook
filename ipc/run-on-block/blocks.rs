//! Follows the blocks of a node, through its stops and its starts.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::path::Path;
use std::thread;
use std::time::Duration;

use bitcoin2050_ipc::node_client::NodeConnection;
use bitcoin2050_ipc::rpc::client::ClientError;

/// How long the node may take to answer. A node that is frozen closes nothing: only this tells.
const PATIENCE: Duration = Duration::from_secs(10);
/// The node answers after a minute even without a block, which shows that it is still there.
const LONGEST_WAIT_MS: f64 = 60_000.0;
pub const PAUSE_BEFORE_CALLING_AGAIN: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum News {
    /// The node is there, and this is its last block.
    Up {
        height: i32,
        hash: String,
    },
    Block {
        height: i32,
        hash: String,
    },
    /// The node is gone, for this reason. It is called again until it comes back.
    Down {
        reason: String,
    },
}

/// Follows the node behind this socket for ever, and gives what happens to `tell`.
pub fn watch(socket: &Path, mut tell: impl FnMut(&News)) -> ! {
    let mut is_down = false;
    loop {
        let ended = follow(socket, |news| {
            is_down = false;
            tell(news);
        });
        // A node that is away for an hour is one piece of news, and not one each second.
        if !is_down {
            let reason = ended.map_or_else(|error| error.to_string(), |()| "it stops".to_owned());
            tell(&News::Down { reason });
            is_down = true;
        }
        thread::sleep(PAUSE_BEFORE_CALLING_AGAIN);
    }
}

/// Tells each new block, until the node stops.
fn follow(socket: &Path, mut tell: impl FnMut(&News)) -> Result<(), ClientError> {
    let node = NodeConnection::connect_within(socket, "run-on-block", PATIENCE)?;
    let mining = node.make_mining()?;
    // Of no block: the node answers at once with its last one.
    let mut known_hash = vec![0; 32];
    let mut is_first = true;
    while let Some(block) = mining.wait_tip_changed(&known_hash, Some(LONGEST_WAIT_MS))? {
        if block.hash == known_hash {
            continue; // a minute without a block
        }
        let (height, hash) = (block.height, block.shown_hash());
        tell(&if is_first { News::Up { height, hash } } else { News::Block { height, hash } });
        (known_hash, is_first) = (block.hash, false);
    }
    Ok(())
}
