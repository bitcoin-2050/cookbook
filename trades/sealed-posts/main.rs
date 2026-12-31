//! sealed-posts: a dossier that six towns keep, that two of them may lose, and that none of them can read.
//!
//! sealed-posts                               plays six posts, a fire, a theft, and a post that lies
//! sealed-posts new-keys <name>               the keys of a call: once for the headquarters, once for each post
//! sealed-posts new-safe <safe>               the two keys of the headquarters: one opens the dossiers, one signs their cards
//! sealed-posts post     <address> <post.secret> <folder of the headquarters> <folder of the pieces>
//! sealed-posts put-away <safe> <hq.secret> <posts.txt> <name> <version> <file> <card>
//! sealed-posts check    <safe> <hq.secret> <posts.txt> <card>
//! sealed-posts mend     <safe> <hq.secret> <posts.txt> <card>
//! sealed-posts find     <safe> <hq.secret> <posts.txt> <name> <card>        the headquarters burned: its card, from the posts
//! sealed-posts bring-back <safe> <hq.secret> <posts.txt> <card> <file>

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

mod card;
#[path = "../../shrincs/shared/command.rs"]
mod command;
#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod demonstration;
#[path = "../../shrincs/shared/files.rs"]
mod files;
mod headquarters;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../shrincs/shared/keys.rs"]
mod keys;
mod post;
#[path = "../shared/stage.rs"]
mod stage;
#[cfg(test)]
mod tests;

use card::Card;
use files::{Readers, named, read, read_small, refuse_if_others_read, refuse_if_there, write_new};
use headquarters::{Address, Found, Headquarters, KEY_BYTES, Report};
use keys::{make_keys, read_public_key, read_secret_key, structure_of_keys};
use post::{PURPOSE, Post};

const MOST_CARD_BYTES: usize = 32 << 20;
/// What opens the dossiers, in the folder of the safe.
const SEALING_KEY: &str = "sealing.key";
const SIGNING_KEY: &str = "signing.secret";
const SIGNING_PUBLIC: &str = "signing.public";
const USAGE: &str = "usage: sealed-posts
       sealed-posts new-keys <name>
       sealed-posts new-safe <safe>
       sealed-posts post       <address> <post.secret> <folder of the headquarters> <folder of the pieces>
       sealed-posts put-away   <safe> <hq.secret> <posts.txt> <name> <version> <file> <card>
       sealed-posts check      <safe> <hq.secret> <posts.txt> <card>
       sealed-posts mend       <safe> <hq.secret> <posts.txt> <card>
       sealed-posts find       <safe> <hq.secret> <posts.txt> <name> <card>
       sealed-posts bring-back <safe> <hq.secret> <posts.txt> <card> <file>";

fn main() -> ExitCode {
    command::answer(run)
}

fn run(arguments: &[OsString]) -> Result<String, Box<dyn Error>> {
    let words: Option<Vec<&str>> = arguments.iter().map(|word| word.to_str()).collect();
    let words = words.ok_or("a name on this line is not in UTF-8")?;
    match words[..] {
        [] => Ok(demonstration::play()?.join("\n")),
        ["new-keys", name] => {
            let person = new_key_files(name)?;
            let mark = fingerprint(&person.key);
            Ok(format!("{name}.secret: keep it here\n{name}.public: for the other end, {mark}"))
        }
        ["new-safe", safe] => {
            make_safe(Path::new(safe))?;
            Ok(format!("{safe}: keep a copy of it far from here, or a fire takes the dossiers"))
        }
        ["post", address, secret, people, folder] => {
            serve_as_a_post(address, secret, people, folder)
        }
        [verb, safe, secret, posts, ref rest @ ..] => {
            let safe = Path::new(safe);
            let posts = read_posts(posts)?;
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let headquarters = Headquarters::new(caller, posts, safe)?;
            from_the_headquarters(verb, safe, &headquarters, rest)
        }
        _ => Err(USAGE.into()),
    }
}

fn from_the_headquarters(
    verb: &str,
    safe: &Path,
    headquarters: &Headquarters,
    words: &[&str],
) -> Result<String, Box<dyn Error>> {
    match (verb, words) {
        ("put-away", [name, version, file, card]) => {
            let version =
                version.parse().map_err(|_| format!("{version}: a version is a number"))?;
            refuse_if_there(Path::new(card))?; // now, and not after an hour of sending
            let signing_key = read_secret_key(&safe.join(SIGNING_KEY), structure_of_keys()?)?;
            let sealing_key = read_sealing_key(safe)?;
            let (signed, report) = headquarters.put_away(
                Path::new(file),
                (name, version),
                &sealing_key,
                &signing_key,
            )?;
            write_new(Path::new(card), Readers::OwnerOnly, |out| out.write_all(signed.as_bytes()))?;
            if report.is_whole() {
                return Ok(told(&report));
            }
            let advice = "`mend` makes the others once every post answers";
            Err(format!("{}\n{card} is written: {advice}", told(&report)).into())
        }
        ("check", [card]) => {
            let report = headquarters.check(&read_card(safe, card)?.0)?;
            whole_or_told(&report)
        }
        ("mend", [card]) => {
            let (card, signed) = read_card(safe, card)?;
            let public = read_public_key(&safe.join(SIGNING_PUBLIC))?;
            whole_or_told(&headquarters.mend(&card, &signed, &public)?)
        }
        ("find", [name, card]) => {
            let public = read_public_key(&safe.join(SIGNING_PUBLIC))?;
            let Found { card: found, signed, mut lines } = headquarters.find_card(name, &public)?;
            write_new(Path::new(card), Readers::OwnerOnly, |out| out.write_all(signed.as_bytes()))?;
            if !lines.is_empty() {
                lines.push("a newer card may be there: ask again when they answer".to_owned());
            }
            lines.push(format!("{name}, version {}, {} bytes", found.version, found.size_bytes));
            Ok(lines.join("\n"))
        }
        ("bring-back", [card, file]) => {
            let (card, _) = read_card(safe, card)?;
            let report =
                headquarters.bring_back(&card, &read_sealing_key(safe)?, Path::new(file))?;
            let mut lines = report.lines;
            lines.push(format!("{file}: {} bytes, as they were put away", card.size_bytes));
            Ok(lines.join("\n"))
        }
        _ => Err(USAGE.into()),
    }
}

fn make_safe(safe: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(safe).map_err(|error| named(safe, &error))?;
    let mut key = [0; KEY_BYTES];
    getrandom::fill(&mut key)?;
    write_new(&safe.join(SEALING_KEY), Readers::OwnerOnly, |file| file.write_all(&key))?;
    make_keys(&safe.join(SIGNING_KEY), &safe.join(SIGNING_PUBLIC))
}

fn read_sealing_key(safe: &Path) -> Result<[u8; KEY_BYTES], String> {
    let path = safe.join(SEALING_KEY);
    refuse_if_others_read(&path, "key")?;
    read(&path)?.try_into().map_err(|_| named(&path, &"this key is damaged"))
}

fn read_card(safe: &Path, path: &str) -> Result<(Card, String), String> {
    let public = read_public_key(&safe.join(SIGNING_PUBLIC))?;
    let signed = read_small(Path::new(path), MOST_CARD_BYTES)?;
    let signed = String::from_utf8_lossy(&signed).into_owned();
    let card = Card::read(&signed, &public).map_err(|why| format!("{path}: {why}"))?;
    Ok((card, signed))
}

/// A line for each post, in an order that never changes: `127.0.0.1:34840 post-1.public`.
fn read_posts(path: &str) -> Result<Vec<Address>, Box<dyn Error>> {
    let text = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let mut posts = Vec::new();
    for (number, line) in (1..).zip(text.lines()) {
        let words = line.split_once(' ');
        let (address, public) =
            words.ok_or_else(|| format!("{path}, line {number}: an address, then a public key"))?;
        posts.push(Address { address: address.to_owned(), post: read_person(public)? });
    }
    Ok(posts)
}

fn serve_as_a_post(
    address: &str,
    secret: &str,
    people: &str,
    folder: &str,
) -> Result<String, Box<dyn Error>> {
    let post = Post::open(Path::new(folder))?;
    let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, PeopleInFolder::new(people)?)?;
    let listener = TcpListener::bind(address).map_err(|error| format!("{address}: {error}"))?;
    command::note(format_args!("the post waits on {address}"));
    serve(&listener, &Arc::new(door), move |caller, headquarters| {
        if let Err(why) = headquarters.and_then(|mut one| post.answer(&mut one)) {
            command::note(format_args!("{caller}: {why}"));
        }
    })?;
    Ok("no call comes any more".to_owned())
}

/// A script hears that something is wrong.
fn whole_or_told(report: &Report) -> Result<String, Box<dyn Error>> {
    if report.is_whole() { Ok(told(report)) } else { Err(told(report).into()) }
}

fn told(report: &Report) -> String {
    let mut lines = [&report.mended[..], &report.lines].concat();
    lines.push(format!("good copies of the rarest piece: {}", report.fewest_copies));
    lines.join("\n")
}
