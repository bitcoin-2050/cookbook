//! Keeps every new block of the network in a folder, a third smaller than it came, for years: a node that stops, or a computer that
//! was off, leaves no hole.
//!
//! `archive-new-blocks watch <address of a node> <mainnet|testnet4|signet|regtest> <folder>`: goes on until it is stopped
//! `archive-new-blocks check <folder>`: reads every block, and says whether one is missing between the others
//! `archive-new-blocks read <folder> <height> <new file>`: the block as it came

use std::error::Error;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use bitcoin2050_p2p::client::call_node;
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::LocalNode;
use bitcoin2050_primitives::TransactionEncoding;

mod archive;
#[path = "../shared/calls.rs"]
mod calls;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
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
#[path = "../../p2p/watch-blocks/watch.rs"]
mod watch;
#[path = "../shared/whole_file.rs"]
mod whole_file;
use counted::counted;

use archive::Archive;
use calls::EmptyCalls;
use headers::Headers;
use leftovers::remove_leftovers;
use networks::network_called;
use nodes::{check_the_address, end_with, node_at, note, print, tell, words_of_the_command};
use watch::{News, Watcher, watch};

const PATIENCE: Duration = Duration::from_secs(60);
const PAUSE_BEFORE_CALLING_AGAIN: Duration = Duration::from_secs(5);

const USAGE: &str =
    "usage: archive-new-blocks watch <address of a node> <mainnet|testnet4|signet|regtest> <folder>
       archive-new-blocks check <folder>
       archive-new-blocks read <folder> <height> <new file>";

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
            check_the_address(address)?;
            watch_for_ever(address, network_called(network)?, Path::new(folder))
        }
        ["check", folder] => {
            match Archive::in_folder(Path::new(folder)).check()? {
                Some((first, count)) => {
                    print(format_args!(
                        "{} from height {first} on, none missing",
                        counted(count, "block")
                    ));
                }
                None => print(format_args!("{folder}: no block yet")),
            }
            Ok(())
        }
        ["read", folder, height, file] => {
            let height = height.parse().map_err(|error| format!("{height}: {error}"))?;
            let block = Archive::in_folder(Path::new(folder)).read(height)?;
            let bytes = block.encode(TransactionEncoding::WithWitness);
            let written = File::create_new(file).and_then(|mut file| file.write_all(&bytes));
            written.map_err(|error| format!("{file}: {error}"))?;
            print(format_args!("{file}: {} bytes, block {}", bytes.len(), block.block_hash()));
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

/// Ends for a mistake in the folder alone.
fn watch_for_ever(address: &str, network: Network, folder: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let archive = Archive::in_folder(folder);
    let mut watcher = watcher_in(folder, network, &archive)?;
    remove_leftovers(folder)?; // the headers are ours alone: nobody else writes here
    let me = LocalNode::client(UserAgent::new(b"/my-archive:0.1/".to_vec())?);
    note(format_args!("calling {address}"));
    let mut empty_calls = EmptyCalls::default();
    loop {
        let ended = node_at(address)
            .map_err(Box::from)
            .and_then(|node| Ok(call_node(node, network, &me, PATIENCE)?))
            .and_then(|mut node| {
                watch(&mut node, &mut watcher, PATIENCE, |news| {
                    empty_calls.forget();
                    note(keep_news(&archive, news)?);
                    Ok(())
                })
            });
        if let Err(gone) = ended {
            tell(format_args!("{address}: {gone}; {}", empty_calls.advice()));
        }
        thread::sleep(PAUSE_BEFORE_CALLING_AGAIN);
    }
}

/// Goes on from the last block that the archive has, even if `headers.dat` was lost.
fn watcher_in(
    folder: &Path,
    network: Network,
    archive: &Archive,
) -> Result<Watcher, Box<dyn Error>> {
    let path = folder.join("headers.dat");
    let headers =
        Headers::open(&path, network).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(match archive.last_height()? {
        Some(last) => Watcher::after(headers, last),
        None => Watcher::new(headers),
    })
}

/// An error here, a full disk for example, ends the call: the same block is told again at the next one.
fn keep_news(archive: &Archive, news: News) -> Result<String, Box<dyn Error>> {
    match news {
        News::Block { height, block } => {
            let (before, after) = archive.keep(height, &block)?;
            Ok(format!("{height}.block: {after} bytes instead of {before}"))
        }
        News::Replaced { above } => Ok(format!("another branch follows block {above}")),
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
