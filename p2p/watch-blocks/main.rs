//! Shows each new block, with what its miner earned, for months: it says when the node is gone, calls it again, and shows the blocks
//! that came meanwhile, even while it was off itself.
//!
//! `watch-blocks <address of a node> <mainnet|testnet4|signet|regtest> <file of headers> [<height of the last block that you have>]`
//!
//! The height is for the day when the file was lost: the blocks after that one are shown.

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use bitcoin2050_p2p::client::call_node;
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::LocalNode;
use bitcoin2050_primitives::{Block, SerializedAmount};

#[path = "../get-headers/headers.rs"]
mod headers;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/nodes.rs"]
mod nodes;
mod watch;

use headers::Headers;
use networks::network_called;
use nodes::{check_the_address, end_with, node_at, show, tell, words_of_the_command};
use watch::{News, Watcher, watch};

const PATIENCE: Duration = Duration::from_secs(60);
const USAGE: &str = "usage: watch-blocks <address of a node> <network> <file of headers> [<height of the last block that you have>]";
/// Between two calls of a node that is away.
const SHORTEST_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
/// All the bitcoins that there will ever be, in satoshis.
const MOST_SATS: i64 = 21_000_000 * 100_000_000;

fn main() -> ExitCode {
    let words = words_of_the_command();
    let (address, network, file, height) = match words.as_slice() {
        [address, network, file] => (address, network, file, None),
        [address, network, file, height] => (address, network, file, Some(height.as_str())),
        _ => return end_with(USAGE),
    };
    match run(address, network, Path::new(file), height) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => end_with(error),
    }
}

/// Ends for a mistake in the command or in the file alone.
fn run(
    address: &str,
    network: &str,
    file: &Path,
    height: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    let network = network_called(network)?;
    check_the_address(address)?;
    let mut watcher = watcher_in(file, network, height)?;
    let me = LocalNode::client(UserAgent::new(b"/my-monitor:0.1/".to_vec())?);
    let mut pause = SHORTEST_PAUSE;
    loop {
        let started = Instant::now();
        if let Err(gone) = call_and_watch(address, network, &me, &mut watcher) {
            tell(format_args!("{address}: {gone}; calling again"));
        }
        pause = next_pause(pause, started.elapsed());
        std::thread::sleep(pause);
    }
}

/// Without the file, only the height says which blocks came meanwhile.
fn watcher_in(
    file: &Path,
    network: Network,
    height: Option<&str>,
) -> Result<Watcher, Box<dyn Error>> {
    let height = height.map(|typed| typed.parse().map_err(|error| format!("{typed}: {error}")));
    let height = height.transpose()?;
    let headers =
        Headers::open(file, network).map_err(|error| format!("{}: {error}", file.display()))?;
    Ok(match height {
        Some(height) => Watcher::after(headers, height),
        None => Watcher::new(headers),
    })
}

fn call_and_watch(
    address: &str,
    network: Network,
    me: &LocalNode,
    watcher: &mut Watcher,
) -> Result<(), Box<dyn Error>> {
    // The name is looked up at each call: the node may have moved.
    let mut node = call_node(node_at(address)?, network, me, PATIENCE)?;
    if let Some(version) = node.peer_version() {
        let software = version.user_agent.to_display_text();
        show(format_args!("{software}, height {}", version.start_height));
    }
    watch(&mut node, watcher, PATIENCE, |news| {
        show(line_for(&news));
        Ok(())
    })
}

fn line_for(news: &News) -> String {
    match news {
        News::Block { height, block } => {
            let earned = earned(block)
                .map_or_else(|| "an impossible amount".to_owned(), |earned| earned.to_string());
            let (hash, count) = (block.block_hash(), block.transactions.len());
            format!("{height} {hash}, transactions: {count}, for its miner: {earned}")
        }
        News::Replaced { above } => {
            format!("the blocks above {above} lost their place: another branch follows")
        }
        News::TooOld { up_to } => {
            format!("this node no longer has the blocks up to {up_to}: they are not shown")
        }
    }
}

/// What the miner of a block was paid. `None` when it is more than all the bitcoins: a node may send anything.
fn earned(block: &Block) -> Option<SerializedAmount> {
    let outputs = block.transactions.first().map(|coinbase| &coinbase.outputs)?;
    let sum = outputs.iter().try_fold(0_i64, |sum, output| sum.checked_add(output.value.0))?;
    (0..=MOST_SATS).contains(&sum).then_some(SerializedAmount(sum))
}

/// How long to wait before the next call: longer and longer while the calls fail at once, so that a node that is off, or that refuses us, is
/// not called without end. After a call that has lasted, the first pause is short again.
fn next_pause(last_pause: Duration, call_lasted: Duration) -> Duration {
    if call_lasted > LONGEST_PAUSE { SHORTEST_PAUSE } else { (2 * last_pause).min(LONGEST_PAUSE) }
}

#[cfg(test)]
#[path = "../shared/test_node.rs"]
mod test_node;
#[cfg(test)]
mod tests;
