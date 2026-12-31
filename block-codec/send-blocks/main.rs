//! Copies blocks from one computer to another over a slow line, a third smaller, and goes on where it stopped. The line is encrypted, and
//! each end knows who is at the other.
//!
//! `send-blocks attacks <blocks.hex>`: both ends at once, and somebody on the way who tries everything
//! `send-blocks new-keys <name>`: once for each computer
//! `send-blocks serve <address> <secret key> <folder of the public keys of those who may copy> <blocks.hex>`
//! `send-blocks fetch <address> <secret key> <public key of the other computer> <folder>`
//! `send-blocks check <folder>`: reads the blocks again, months later

use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../../zstd/shared/command.rs"]
mod command;
mod copy;
#[path = "../shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../zstd/shared/new_file.rs"]
mod new_file;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
mod served;
#[path = "../shared/whole_block.rs"]
mod whole_block;

use command::{for_each, run, say, tell};
use copy::{copy_missing, put_the_damaged_aside};
use counted::{blocks as counted, good_ones};
use served::{Blocks, PURPOSE};

const USAGE: &str = "usage: send-blocks attacks <blocks.hex> | new-keys <name>
       send-blocks serve <address> <secret key> <folder of public keys> <blocks.hex>
       send-blocks fetch <address> <secret key> <public key of the other computer> <folder> | check <folder>";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [action, list] if action == "attacks" => {
            demonstration::run(Path::new(list))?.iter().for_each(say);
            Ok(())
        }
        [action, name] if action == "new-keys" => {
            let name = name.to_string_lossy();
            let person = new_key_files(&*name)?;
            say(format!("{name}.secret: keep it here"));
            say(format!("{name}.public: for the other end, {}", fingerprint(&person.key)));
            Ok(())
        }
        [action, address, secret, people, list] if action == "serve" => {
            let blocks = Blocks::open(Path::new(list))?;
            let people = PeopleInFolder::new(Path::new(people))?;
            let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, people)?;
            let address = address.to_string_lossy();
            let listener =
                TcpListener::bind(&*address).map_err(|error| format!("{address}: {error}"))?;
            say(format!("{} on {address}", counted(blocks.count())));
            Ok(serve(&listener, &Arc::new(door), move |caller, peer| match peer {
                Ok(peer) => {
                    let name = peer.person().name.clone();
                    match blocks.give_to(peer) {
                        Ok(count) => say(format!("blocks that {name} took: {count}")),
                        Err(error) => say(format!("{name} left: {error}")),
                    }
                }
                Err(error) => say(format!("{caller}: {error}")),
            })?)
        }
        [action, address, secret, server, folder] if action == "fetch" => {
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let server = read_person(Path::new(server))?;
            let address = address.to_string_lossy();
            let peer = caller.call(&address, &server)?;
            let copied = copy_missing(peer, Path::new(folder))?;
            say(format!(
                "{} here already, {} came: {} bytes sent as {}",
                counted(copied.already_here),
                copied.came,
                copied.block_bytes,
                copied.sent_bytes
            ));
            for_each(copied.refused, |refused| Err(refused.into()))
        }
        [action, folder] if action == "check" => {
            let (good, damaged) = put_the_damaged_aside(Path::new(folder))?;
            say(good_ones(good + damaged.len(), good));
            for hash in &damaged {
                tell(format!("{hash}: the disk has damaged it"));
            }
            if damaged.is_empty() { Ok(()) } else { Err("fetch again: it brings them".into()) }
        }
        _ => Err(USAGE.into()),
    })
}

#[cfg(test)]
mod tests;
