//! Makes the hints of a chain: which outputs of each block are still unspent at its end.
//!
//! `make-hints <folder blocks of the node> <network> <folder of its own> <new file>`: the coins that are left are counted in the folder,
//! which serves again the next time, even when the last blocks have lost their place meanwhile.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use bitcoin2050_block_files::NodeChain;

#[path = "../../utxo-store/follow-chain/coins.rs"]
mod coins;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod hints;
#[path = "../shared/networks.rs"]
mod networks;
#[path = "../shared/new_file.rs"]
mod new_file;
use coins::{Step, follow};
use counted::counted;
use hints::hints_of;
use networks::network_called;
use new_file::write_new;

fn main() -> ExitCode {
    command::run(|words| {
        let [blocks, network, folder, file] = words else {
            return Err("usage: make-hints <folder blocks of the node> <network> \
                        <folder of its own> <new file>"
                .into());
        };
        let (magic, parameters) = network_called(network)?;
        let chain = NodeChain::open(Path::new(blocks), magic)?;
        let coins = follow(&chain, Path::new(folder), tell)
            .map_err(|error| format!("{folder}: {error}"))?;
        let last_height = coins.last_commit().tag.height;
        let hints = hints_of(&chain, parameters.network(), &coins, last_height)?;
        write_new(file, &hints)?;
        writeln!(
            command::screen(),
            "{file}: {} bytes, for {}",
            hints.len(),
            counted(last_height, "block")
        )?;
        Ok(ExitCode::SUCCESS)
    })
}

/// The first time, the whole chain is read, and that is long on the main network: this says how far it is.
fn tell(step: Step) {
    let told = match step {
        Step::At { height } => writeln!(io::stderr(), "block {height}"),
        Step::WentBack { height, .. } => {
            writeln!(io::stderr(), "block {height} has lost its place: its coins are taken back")
        }
    };
    told.ok(); // nobody may be there to read it
}

#[cfg(test)]
mod tests;
