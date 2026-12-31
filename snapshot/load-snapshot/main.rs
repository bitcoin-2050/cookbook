//! Puts the coins of a snapshot in a folder where each is found at once. The recipe is in `load.rs`.
//!
//! `load-snapshot <snapshot> <new folder> [answer of the node]`. Then `follow-chain` and `is-it-spent`, of the page of `utxo-store`, take
//! the folder.

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
#[path = "../../block-files/shared/given_files.rs"]
mod given_files;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod load;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
#[path = "../shared/trusted.rs"]
mod trusted;
use counted::counted;

use load::{anchor_of, load};
use trusted::NodeAnswer;

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let (snapshot, folder, answer) = match words.as_slice() {
        [snapshot, folder] => (snapshot, folder, None),
        [snapshot, folder, answer] => {
            (snapshot, folder, Some(NodeAnswer::from_file(Path::new(answer))?))
        }
        _ => return Err("usage: load-snapshot <snapshot> <new folder> [answer of the node]".into()),
    };
    let anchor = anchor_of(Path::new(snapshot), answer.as_ref())
        .map_err(|error| format!("{snapshot}: {error}"))?;
    let count = load(Path::new(snapshot), &anchor, Path::new(folder))?;
    command::say(format!(
        "{folder}: {} after block {}",
        counted(count, "coin"),
        anchor.base_height()
    ))
}

#[cfg(test)]
mod tests;
