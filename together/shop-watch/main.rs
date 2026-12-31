//! Says which orders of a shop are paid, from any Bitcoin node: no wallet nor key on the server, no payment missed while it was off, and none
//! that a node could invent.
//!
//! `shop-watch watch <address of a node> <mainnet|testnet4|signet|regtest> <folder>`: goes on until it is stopped
//! `shop-watch orders <network> <folder>`: where each order is, and what was read last
//!
//! Write `<folder>/orders`, a line for each: `order-17 bcrt1q… 1.25`, its name, an address that no other has, and its price. The
//! program writes `<folder>/payments`.

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use bitcoin2050_p2p::client::call_node;
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::session::LocalNode;

#[path = "../shared/calls.rs"]
mod calls;
mod difficulty;
#[path = "../../p2p/get-headers/headers.rs"]
mod headers;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/leftovers.rs"]
mod leftovers;
#[path = "../../p2p/shared/networks.rs"]
mod networks;
#[path = "../../p2p/shared/nodes.rs"]
mod nodes;
mod shop;
#[path = "../../p2p/watch-blocks/watch.rs"]
mod watch;
#[path = "../shared/whole_file.rs"]
mod whole_file;

use calls::EmptyCalls;
use difficulty::check_difficulty;
use headers::Headers;
use leftovers::remove_leftovers;
use networks::network_called;
use nodes::{check_the_address, end_with, node_at, note, print, tell, words_of_the_command};
use shop::Shop;
use watch::{News, Watcher, catch_up, watch};

const PATIENCE: Duration = Duration::from_secs(60);
const PAUSE_BEFORE_CALLING_AGAIN: Duration = Duration::from_secs(5);

const USAGE: &str =
    "usage: shop-watch watch <address of a node> <mainnet|testnet4|signet|regtest> <folder>
       shop-watch orders <network> <folder>";

fn main() -> ExitCode {
    let words = words_of_the_command();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => end_with(error),
    }
}

fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    match words {
        ["watch", address, network, folder] => {
            let shop = Shop { folder: PathBuf::from(folder), network: network_called(network)? };
            check_the_address(address)?;
            shop.states()?; // a mistake in the file is told at once, not at the next block
            watch_for_ever(address, &shop)
        }
        ["orders", network, folder] => {
            let shop = Shop { folder: PathBuf::from(folder), network: network_called(network)? };
            shop.report()?.iter().for_each(print);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

/// Ends for a mistake in the folder alone.
fn watch_for_ever(address: &str, shop: &Shop) -> Result<(), Box<dyn Error>> {
    let mut watcher = watcher_in(shop)?;
    remove_leftovers(&shop.folder)?; // the headers are ours alone: nobody else writes here
    let me = LocalNode::client(UserAgent::new(b"/my-shop:0.1/".to_vec())?);
    note(format_args!("calling {address}"));
    let mut empty_calls = EmptyCalls::default();
    loop {
        let ended = node_at(address)
            .map_err(Box::from)
            .and_then(|node| Ok(call_node(node, shop.network, &me, PATIENCE)?))
            .and_then(|mut node| {
                let mut tell_us = |news| {
                    empty_calls.forget();
                    tell_the_shop(shop, news)?.iter().for_each(note);
                    Ok(())
                };
                catch_up(&mut node, &mut watcher, PATIENCE, &mut tell_us)?;
                shop.begin_at(watcher.height())?; // the first time, no block was told
                watch(&mut node, &mut watcher, PATIENCE, tell_us)
            });
        if let Err(gone) = ended {
            tell(format_args!("{address}: {gone}; {}", empty_calls.advice()));
        }
        thread::sleep(PAUSE_BEFORE_CALLING_AGAIN);
    }
}

/// Follows the chain, and believes no block that cost less than the network asks. It goes on from the last block in `payments`, even if `headers.dat` was
/// lost.
fn watcher_in(shop: &Shop) -> Result<Watcher, Box<dyn Error>> {
    let read_up_to = shop.read_up_to()?;
    let path = shop.headers_path();
    let headers = Headers::open(&path, shop.network)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let headers = headers.with_check(check_difficulty);
    let is_new = read_up_to == 0;
    Ok(if is_new { Watcher::new(headers) } else { Watcher::after(headers, read_up_to) })
}

fn tell_the_shop(shop: &Shop, news: News) -> Result<Vec<String>, Box<dyn Error>> {
    match news {
        News::Block { height, block } => shop.read_block(height, &block),
        News::Replaced { above } => shop.forget_above(above),
        // A payment may be in one of them: better to stop than to miss it.
        News::TooOld { up_to } => Err(format!(
            "this node no longer has the blocks up to {up_to}: call one that keeps them all"
        )
        .into()),
    }
}

#[cfg(test)]
#[path = "../../p2p/shared/test_node.rs"]
mod test_node;
#[cfg(test)]
mod tests;
