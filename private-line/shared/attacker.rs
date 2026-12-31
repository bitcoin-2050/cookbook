//! Everything that somebody on the way can try against a call of `bitcoin2050-private-line`, for the demonstrations and the tests.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use bitcoin2050_private_line::{Caller, Door, OwnKey, Person, PublicKey, new_key_files};

use crate::on_the_way::{Does, Loot, on_the_line};

/// Whoever was about to call may find no port left to call with: we do not wait for them for ever.
const PATIENCE: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attack {
    /// Reads everything that goes by.
    Listen,
    /// Changes one bit of what the caller says.
    Change,
    /// Keeps the whole call, and says it again later.
    Replay,
    /// Answers the caller in the place of the target, and calls the target in the place of the caller, with a key of their own. The name of
    /// the program is no secret: they have it.
    Between(&'static str),
}

/// Takes the call that is about to come for `target`, and does what it can.
pub fn attack(
    listener: &TcpListener,
    target: SocketAddr,
    attack: Attack,
) -> Result<Loot, Box<dyn Error>> {
    Attacker::ready(attack)?.take(listener, target)
}

/// Somebody who has what the attack needs before the call. To make keys and to sign takes seconds on a small processor, and more when it has
/// other things to do: a caller who waits no longer than that would have hung up.
pub enum Attacker {
    OnTheLine(Does),
    Between(Impostor),
}

impl Attacker {
    pub fn ready(attack: Attack) -> Result<Self, Box<dyn Error>> {
        Ok(match attack {
            Attack::Listen => Self::OnTheLine(Does::Listen),
            Attack::Change => Self::OnTheLine(Does::ChangeABit),
            Attack::Replay => Self::OnTheLine(Does::SayItAgain),
            Attack::Between(program) => Self::Between(Impostor::ready(program)?),
        })
    }

    /// Takes the call that is about to come for `target`.
    pub fn take(self, listener: &TcpListener, target: SocketAddr) -> Result<Loot, Box<dyn Error>> {
        let caller = next_call(listener)?;
        match self {
            Self::OnTheLine(does) => Ok(on_the_line(&caller, target, does)?),
            Self::Between(impostor) => impostor.stand_between(caller, target),
        }
    }
}

fn next_call(listener: &TcpListener) -> Result<TcpStream, Box<dyn Error>> {
    let listener = listener.try_clone()?;
    let (sender, call) = channel();
    thread::spawn(move || sender.send(listener.accept()));
    Ok(call.recv_timeout(PATIENCE).map_err(|_| "nobody has called")??.0)
}

/// Somebody with a key of their own, who answers in the place of another and calls in the place of another.
pub struct Impostor {
    folder: PathBuf,
    own: Person,
    door: Door,
    caller: Caller,
}

impl Impostor {
    fn ready(program: &str) -> Result<Self, Box<dyn Error>> {
        let folder = std::env::temp_dir().join(format!("attacker-{:016x}", getrandom::u64()?));
        std::fs::create_dir_all(&folder)?;
        let own = new_key_files(folder.join("own"))?;
        let own_key = || OwnKey::from_file(folder.join("own.secret"));
        // They let everybody in.
        let everybody =
            |key: &PublicKey| Ok(Some(Person { name: "somebody".to_owned(), key: *key }));
        let door = Door::new(program, own_key()?, everybody)?;
        let caller = Caller::new(program, own_key()?);
        Ok(Self { folder, own, door, caller })
    }

    fn stand_between(self, caller: TcpStream, target: SocketAddr) -> Result<Loot, Box<dyn Error>> {
        let mut lines = vec![match self.door.let_in(caller) {
            Ok(_) => "the caller talks to us".to_owned(),
            Err(reason) => format!("the caller: {reason}"),
        }];
        // They do not know the key of the target either: any other one is refused before the target says a word.
        lines.push(match self.caller.call(&target.to_string(), &self.own) {
            Ok(_) => "the target talks to us".to_owned(),
            Err(reason) => format!("the target: {reason}"),
        });
        std::fs::remove_dir_all(self.folder)?;
        Ok(Loot { lines, ..Loot::default() })
    }
}
