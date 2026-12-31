//! Gets the headers of the whole chain from a node, checks them, and keeps them in a file. Run it again to add the new
//! ones: only those are asked for.
//!
//! `get-headers <address of a node> <mainnet|testnet4|signet|regtest> <file>`

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use bitcoin2050_p2p::client::call_node;
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::session::LocalNode;

mod headers;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/nodes.rs"]
mod nodes;

use headers::Headers;
use networks::network_called;
use nodes::{counted, end_with, node_at, print, words_of_the_command};

const PATIENCE: Duration = Duration::from_secs(60);

fn main() -> ExitCode {
    let words = words_of_the_command();
    let [address, network, file] = words.as_slice() else {
        return end_with("usage: get-headers <address of a node> <network> <file>");
    };
    match run(address, network, Path::new(file)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => end_with(error),
    }
}

fn run(address: &str, network: &str, file: &Path) -> Result<(), Box<dyn Error>> {
    let (node, network) = (node_at(address)?, network_called(network)?);
    let mut headers =
        Headers::open(file, network).map_err(|error| format!("{}: {error}", file.display()))?;
    let me = LocalNode::client(UserAgent::new(b"/my-headers:0.1/".to_vec())?);
    let mut node =
        call_node(node, network, &me, PATIENCE).map_err(|error| format!("{address}: {error}"))?;
    let update = headers.sync(&mut node).map_err(|error| format!("{address}: {error}"))?;
    let height = headers.chain.tip_height();
    headers.keep_up_to(height).map_err(|error| format!("{}: {error}", file.display()))?;

    if update.replaced > 0 {
        let lost = counted(update.replaced, "header");
        print(format_args!("another branch won, and takes the place of {lost}"));
    }
    print(counted(height - update.shared_height, "new header"));
    print(format_args!("height {}, {}", headers.kept_height(), headers.chain.tip_hash()));
    Ok(())
}

#[cfg(test)]
mod tests;
