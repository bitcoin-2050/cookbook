//! Somebody on the way between two programs: they hold the line, see every byte, and may change what passes.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::network::Network;

use crate::on_the_way::{Does, Loot, on_the_line};
use crate::relay::{line_for, pass_on};

/// Long enough for the one who is attacked to hang up by themselves.
const PATIENCE: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attack {
    /// Reads everything that goes by.
    Listen,
    /// Changes one bit of what the caller says.
    Change,
    /// Keeps the whole call, and says it again later.
    Replay,
    /// Makes an encrypted call with each side, and passes on what they say.
    Between,
}

impl Attack {
    pub fn called(name: &str) -> Result<Self, String> {
        match name {
            "listen" => Ok(Self::Listen),
            "change" => Ok(Self::Change),
            "replay" => Ok(Self::Replay),
            "between" => Ok(Self::Between),
            other => Err(format!("{other}: an attack is listen, change, replay or between")),
        }
    }
}

/// Takes the call that is about to come for `target`, and does what it can.
pub fn attack(
    listener: &TcpListener,
    target: SocketAddr,
    attack: Attack,
) -> Result<Loot, Box<dyn Error>> {
    attack_call(next_call_within(PATIENCE, listener, attack)?, target, attack)
}

/// The same for the next call, whenever it comes.
pub fn attack_next(
    listener: &TcpListener,
    target: SocketAddr,
    attack: Attack,
) -> Result<Loot, Box<dyn Error>> {
    attack_call(Call::next(listener, attack)?, target, attack)
}

/// The line of somebody who thinks that they talk to another.
pub enum Call {
    InBytes(TcpStream),
    /// They made the keys of this call with us.
    InWords(Box<PeerConnection>),
}

impl Call {
    fn next(listener: &TcpListener, attack: Attack) -> Result<Self, String> {
        let settings = ConnectionSettings::new(Network::Mainnet, PATIENCE);
        if attack == Attack::Between {
            let caller = PeerConnection::accept(listener, &settings);
            return caller.map(|caller| Self::InWords(caller.into())).map_err(|e| e.to_string());
        }
        listener.accept().map(|(caller, _)| Self::InBytes(caller)).map_err(|e| e.to_string())
    }
}

/// The next call, if it comes in this time. Whoever was about to call may find no port left to call with: we would wait for ever, since nothing
/// of that reaches us.
pub fn next_call_within(
    time: Duration,
    listener: &TcpListener,
    attack: Attack,
) -> Result<Call, Box<dyn Error>> {
    let listener = listener.try_clone()?;
    let (sender, call) = channel();
    thread::spawn(move || sender.send(Call::next(&listener, attack)));
    Ok(call.recv_timeout(time).map_err(|_| "nobody has called")??)
}

fn attack_call(call: Call, target: SocketAddr, attack: Attack) -> Result<Loot, Box<dyn Error>> {
    let caller = match call {
        Call::InWords(caller) => return Ok(stand_between(*caller, target)),
        Call::InBytes(caller) => caller,
    };
    let does = match attack {
        Attack::Change => Does::ChangeABit,
        Attack::Replay => Does::SayItAgain,
        Attack::Listen | Attack::Between => Does::Listen,
    };
    Ok(on_the_line(&caller, target, does)?)
}

fn stand_between(caller: PeerConnection, target: SocketAddr) -> Loot {
    let settings = ConnectionSettings::new(Network::Mainnet, PATIENCE);
    let mut loot = Loot::default();
    let ended = pass_on(caller, target, &settings, |way, said| {
        loot.lines.push(line_for(way, said));
        loot.bytes.extend(said.to_frame().payload);
    });
    loot.lines.push(match ended {
        Ok(()) => "one side has hung up".to_owned(),
        Err(error) => error.to_string(),
    });
    loot
}
