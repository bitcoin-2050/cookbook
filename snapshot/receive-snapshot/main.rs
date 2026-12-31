//! Takes a snapshot from anybody, and keeps it if it is true. The recipe is in `receive.rs`, and in `line.rs` for two computers of yours.
//!
//! `receive-snapshot`: a few files that are not true, and strangers, to see what happens
//! `… | receive-snapshot keep <folder> [answer of the node]`: from a web site, with `curl` in front
//! `receive-snapshot new-keys <name>`, then `serve <address> <secret key> <folder of those who may send> <folder> [answer]` on one
//! computer, and `send <address> <secret key> <public key of the server> <snapshot>` on the other

use std::error::Error;
use std::fs::File;
use std::io;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod line;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
mod receive;
#[cfg(test)]
#[path = "../shared/test_folder.rs"]
mod test_folder;
#[path = "../shared/trusted.rs"]
mod trusted;
use counted::counted;

use line::{PURPOSE, send, take};
use receive::{Kept, receive};
use trusted::{NodeAnswer, name_of};

const USAGE: &str = "usage: receive-snapshot [keep <folder> [answer of the node] | new-keys <name> | serve <address> <secret key> \
                     <folder of those who may send> <folder> [answer of the node] | send <address> <secret key> <public key of the \
                     server> <snapshot>]";

fn main() -> ExitCode {
    command::end(run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let words = command::words()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => command::say(demonstration::run()?.join("\n")),
        ["keep", folder, answer @ ..] => {
            let answer = answer_in(answer)?;
            let kept = receive(io::stdin().lock(), answer.as_ref(), Path::new(folder))?;
            command::say(shown(&kept))
        }
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            command::say(format!("{name}.secret: keep it on its computer"))?;
            command::say(format!("{name}.public: {}", fingerprint(&person.key)))
        }
        ["serve", address, secret, people, folder, answer @ ..] => {
            let answer = answer_in(answer)?;
            let own_key = Path::new(secret);
            let door = Door::new(
                PURPOSE,
                OwnKey::from_file(own_key)?,
                PeopleInFolder::new(Path::new(people))?,
            )?;
            let listener =
                TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
            command::say(format!("waiting for snapshots on {address}"))?;
            Ok(serve_senders(&listener, door, PathBuf::from(folder), answer)?)
        }
        ["send", address, secret, server, snapshot] => {
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let server = read_person(Path::new(server))?;
            let file = File::open(snapshot).map_err(|error| format!("{snapshot}: {error}"))?;
            command::say(send(address, &caller, &server, file)?)
        }
        _ => Err(USAGE.into()),
    }
}

fn answer_in(words: &[&str]) -> Result<Option<NodeAnswer>, Box<dyn Error>> {
    match words {
        [] => Ok(None),
        [file] => NodeAnswer::from_file(Path::new(file)).map(Some),
        _ => Err(USAGE.into()),
    }
}

/// For ever, a thread for each sender.
fn serve_senders(
    listener: &TcpListener,
    door: Door,
    folder: PathBuf,
    answer: Option<NodeAnswer>,
) -> io::Result<()> {
    serve(listener, &Arc::new(door), move |from, sender| {
        let told = sender.map_err(|error| format!("{from}: {error}")).and_then(|sender| {
            let name = sender.person().name.clone();
            match take(sender, answer.as_ref(), &folder) {
                Ok(kept) => Ok(format!("{name}: {}", shown(&kept))),
                Err(error) => Err(format!("{name}: {error}")),
            }
        });
        command::say(told.unwrap_or_else(|refusal| refusal)).ok(); // whoever reads us may have left
    })
}

fn shown(kept: &Kept) -> String {
    let Kept { path, network, coin_count } = kept;
    format!(
        "{}: {} of {}, all true",
        path.display(),
        counted(*coin_count, "coin"),
        name_of(*network)
    )
}

#[cfg(test)]
mod tests;
