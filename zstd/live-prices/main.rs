//! Sends short messages as they come, to those that you chose: one compressed stream, where each message uses those before it, in a call
//! that nobody else reads.
//!
//! `live-prices`: a server, a follower, and somebody on the way who tries everything
//! `live-prices new-keys <name>`: once for the server, and once for each follower
//! `live-prices serve <address> <secret key> <folder of the public keys of followers>`
//! `live-prices follow <address> <secret key> <public key of the server>`

use std::error::Error;
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use bitcoin2050_private_line::{
    Caller, Door, KnownPeer, OwnKey, PeopleInFolder, fingerprint, new_key_files, read_person, serve,
};

#[path = "../../private-line/shared/attacker.rs"]
mod attacker;
#[path = "../shared/command.rs"]
mod command;
mod demonstration;
#[path = "../../private-line/shared/on_the_way.rs"]
mod on_the_way;
mod prices;

use command::{Outcome, output, run, say};
use demonstration::trades_of;
use prices::{Follower, MOST_CALLS_EACH, PURPOSE, Places, PriceSender};

const PAUSE: Duration = Duration::from_millis(100);
const USAGE: &str = "usage: live-prices, to see the attacks
       live-prices new-keys <name>
       live-prices serve <address> <secret key> <folder of the public keys of followers>
       live-prices follow <address> <secret key> <public key of the server>";

fn main() -> ExitCode {
    run(USAGE, |arguments| match arguments {
        [] => {
            demonstration::run()?.iter().for_each(say);
            Ok(())
        }
        [action, name] if action == "new-keys" => {
            let name = name.to_string_lossy();
            let person = new_key_files(&*name)?;
            say(format!("{name}.secret: keep it here"));
            say(format!("{name}.public: for the other end, {}", fingerprint(&person.key)));
            Ok(())
        }
        [action, address, secret, followers] if action == "serve" => {
            let followers = PeopleInFolder::new(Path::new(followers))?;
            let door = Door::new(PURPOSE, OwnKey::from_file(secret)?, followers)?;
            let address = address.to_string_lossy();
            let listener =
                TcpListener::bind(&*address).map_err(|error| format!("{address}: {error}"))?;
            say(format!("waiting for followers on {address}"));
            Ok(serve_prices(&listener, door)?)
        }
        [action, address, secret, server] if action == "follow" => {
            let caller = Caller::new(PURPOSE, OwnKey::from_file(secret)?);
            let server = read_person(Path::new(server))?;
            let address = address.to_string_lossy();
            let server = caller.call(&address, &server)?;
            print_prices(Follower::new(server)?)
        }
        _ => Err(USAGE.into()),
    })
}

fn serve_prices(listener: &TcpListener, door: Door) -> std::io::Result<()> {
    let (door, places) = (Arc::new(door), Places::default());
    let same_door = Arc::clone(&door);
    serve(listener, &same_door, move |caller, follower| match follower {
        Ok(mut follower) => {
            let name = follower.person().name.clone();
            let Some(_place) = places.take(follower.person()) else {
                say(format!("{name} has {MOST_CALLS_EACH} calls already, and wants one more"));
                let advice = format!("this key has {MOST_CALLS_EACH} calls already: end one first");
                follower.decline(&advice).ok(); // or they have left
                return;
            };
            say(format!("{name} follows"));
            let error = send_prices(follower, &door);
            say(format!("{name} no longer follows: {error}"));
        }
        Err(error) => say(format!("{caller}: {error}")),
    })
}

/// For as long as the follower stays, and as its key is in the folder. It gives why this ended.
fn send_prices(follower: KnownPeer, door: &Door) -> Box<dyn Error> {
    let person = follower.person().clone();
    let mut sender = match PriceSender::new(follower) {
        Ok(sender) => sender,
        Err(error) => return error,
    };
    for tick in 0.. {
        match door.still_lets_in(&person) {
            Ok(true) => {}
            Ok(false) => return "its key is no longer in the folder".into(),
            Err(error) => return error.into(),
        }
        if let Err(error) = sender.send(&trades_of(tick)) {
            return error;
        }
        thread::sleep(PAUSE);
    }
    "there is nothing more to send".into()
}

fn print_prices(mut follower: Follower) -> Outcome {
    let mut output = output();
    while let Some(message) = follower.next_message()? {
        writeln!(output, "{message}")?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
