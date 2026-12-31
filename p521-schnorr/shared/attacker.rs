//! Somebody on the way between two programs: they hold the line, see every byte, and may change what passes.

use std::error::Error;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::network::Network;

use crate::relay::{line_for, pass_on};

/// Long enough for the one who is attacked to hang up by themselves.
const PATIENCE: Duration = Duration::from_secs(15);
/// What it was saying at this moment still goes by.
const TIME_TO_HEAR_THE_OTHER_SIDE: Duration = Duration::from_millis(300);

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

/// What somebody on the way has after a call.
#[derive(Default)]
pub struct Loot {
    /// Every byte that went by, those of the caller first.
    pub bytes: Vec<u8>,
    /// What the caller said, to say it again another day.
    pub said: Vec<u8>,
    /// What there is to say of it.
    pub lines: Vec<String>,
}

/// Takes one call that was meant for `target`, and does what it can.
pub fn attack(
    listener: &TcpListener,
    target: SocketAddr,
    attack: Attack,
) -> Result<Loot, Box<dyn Error>> {
    if attack == Attack::Between {
        return stand_between(listener, target);
    }
    let (caller, _) = next_call(listener, TcpListener::accept)??;
    let (said, answered) = carry(&caller, target, attack == Attack::Change)?;
    let bytes = [said.as_slice(), &answered].concat();
    let mut lines = vec![
        format!("{} bytes came from the caller, {} went back", said.len(), answered.len()),
        format!("the longest text to read in them: {:?}", longest_text(&bytes)),
    ];
    if attack == Attack::Replay {
        lines.push(say_again(&said, target)?);
    }
    Ok(Loot { bytes, said, lines })
}

/// What `take` makes of the next call, if it comes in time. Whoever was about to call may have stopped: we would wait for ever, since nothing of
/// that reaches us.
fn next_call<Taken: Send + 'static>(
    listener: &TcpListener,
    take: impl FnOnce(&TcpListener) -> Taken + Send + 'static,
) -> io::Result<Taken> {
    let listener = listener.try_clone()?;
    let (sender, taken) = channel();
    thread::spawn(move || sender.send(take(&listener)));
    let nobody = |_| io::Error::new(ErrorKind::TimedOut, "nobody has called");
    taken.recv_timeout(PATIENCE).map_err(nobody)
}

/// Passes the bytes both ways until one side hangs up, and gives a copy of those of each.
fn carry(
    caller: &TcpStream,
    target: SocketAddr,
    changes_a_bit: bool,
) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let target = TcpStream::connect(target)?;
    let (from_caller, to_target) = (caller.try_clone()?, target.try_clone()?);
    let said = thread::spawn(move || copy(from_caller, to_target, changes_a_bit));
    let answered = copy(target, caller.try_clone()?, false);
    Ok((said.join().unwrap_or_default(), answered))
}

fn copy(mut from: TcpStream, mut to: TcpStream, changes_a_bit: bool) -> Vec<u8> {
    let mut copied = Vec::new();
    let mut piece = [0; 16 * 1024];
    // An error is the end of the call, as a hang-up is: what went by until then is what we have.
    while let Ok(count @ 1..) = from.read(&mut piece) {
        let bytes = &mut piece[..count];
        // The first bytes are the key of the caller. What follows is what they say.
        if changes_a_bit && !copied.is_empty() {
            bytes[count / 2] ^= 1;
        }
        copied.extend_from_slice(bytes);
        if to.write_all(bytes).is_err() {
            break;
        }
    }
    to.shutdown(Shutdown::Write).ok(); // it may be closed already
    copied
}

/// Calls the target, and says every byte of the call that was kept.
fn say_again(said: &[u8], target: SocketAddr) -> io::Result<String> {
    let mut target = TcpStream::connect(target)?;
    target.set_read_timeout(Some(PATIENCE))?;
    let written = target.write_all(said).and_then(|()| target.shutdown(Shutdown::Write));
    let mut answer = Vec::new();
    let ended = target.read_to_end(&mut answer);
    let outcome = if written.is_ok() && ended.is_ok() { "hung up" } else { "cut the line" };
    Ok(format!(
        "the same bytes again, in a new call: {} bytes came back, then the other end {outcome}",
        answer.len()
    ))
}

fn stand_between(listener: &TcpListener, target: SocketAddr) -> Result<Loot, Box<dyn Error>> {
    let settings = ConnectionSettings::new(Network::Mainnet, PATIENCE);
    let caller = next_call(listener, move |listener| PeerConnection::accept(listener, &settings))??;
    let mut loot = Loot::default();
    let ended = pass_on(caller, target, &settings, |way, said| {
        loot.lines.push(line_for(way, said));
        loot.bytes.extend(said.to_frame().payload);
    });
    loot.lines.push(match ended {
        Ok(()) => "one side has hung up".to_owned(),
        Err(error) => error.to_string(),
    });
    Ok(loot)
}

/// Who says something, on a line that somebody holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    TheCaller,
    TheOneCalled,
}

/// Carries the calls to `target`, and cuts the first one: at the piece for which `cuts` says yes, given who says it and how many they have said before,
/// this piece is lost, and the line with it once the other side has been heard. After that, the line is good again, or stays cut.
pub fn cut_once(
    listener: &TcpListener,
    target: SocketAddr,
    comes_back: bool,
    cuts: impl Fn(Side, usize) -> bool + Send + Sync,
) -> io::Result<()> {
    let (caller, _) = next_call(listener, TcpListener::accept)??;
    let called = TcpStream::connect(target)?;
    let pass_on = |mut from: &TcpStream, mut to: &TcpStream, side: Side| {
        let mut piece = [0; 16 * 1024];
        let mut said = 0;
        while let Ok(count @ 1..) = from.read(&mut piece) {
            if cuts(side, said) {
                thread::sleep(TIME_TO_HEAR_THE_OTHER_SIDE);
                break;
            }
            if to.write_all(&piece[..count]).is_err() {
                break;
            }
            said += 1;
        }
        // Closed already, if the other side was faster.
        from.shutdown(Shutdown::Both).ok();
        to.shutdown(Shutdown::Both).ok();
    };
    thread::scope(|scope| {
        scope.spawn(|| pass_on(&caller, &called, Side::TheCaller));
        pass_on(&called, &caller, Side::TheOneCalled);
    });
    if !comes_back {
        return Ok(());
    }
    loop {
        let (caller, _) = listener.accept()?;
        thread::spawn(move || carry(&caller, target, false));
    }
}

/// The longest run of letters, digits and signs.
fn longest_text(bytes: &[u8]) -> String {
    let texts = bytes.split(|byte| !(b' '..=b'~').contains(byte));
    let longest = texts.max_by_key(|text| text.len()).unwrap_or_default();
    String::from_utf8_lossy(longest).into_owned()
}
