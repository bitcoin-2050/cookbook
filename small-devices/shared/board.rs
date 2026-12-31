//! On your computer: a board at the other end of a cable. Its sensors and its radio are played here.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
#[cfg(unix)]
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::cable::{Cable, Kind, Wire};
use crate::sealed::PairingKey;

/// The board may still be starting. Then it is asked again.
const HELLO_LASTS: Duration = Duration::from_millis(500);
/// An emulator takes a few seconds to open its port, and a board to pack an hour of measures.
const PATIENCE: Duration = Duration::from_secs(60);

const MOMENT: Duration = Duration::from_millis(100);

/// The serial port of a board, or the network port of an emulator.
pub struct Port {
    writes: Box<dyn Write + Send>,
    came: Receiver<u8>,
    patience: Duration,
}

impl Port {
    /// `/dev/ttyACM0`, or `127.0.0.1:3456`.
    fn open(name: &str) -> Result<Self, Box<dyn Error>> {
        let named = |error: std::io::Error| format!("{name}: {error}");
        let (reads, writes): (Box<dyn Read + Send>, Box<dyn Write + Send>) = if name.contains(':') {
            let line = connected(name).map_err(named)?;
            line.set_nodelay(true).map_err(named)?;
            (Box::new(line.try_clone().map_err(named)?), Box::new(line))
        } else {
            let line = OpenOptions::new().read(true).write(true).open(name).map_err(named)?;
            set_the_speed(&line).map_err(named)?;
            (Box::new(line.try_clone().map_err(named)?), Box::new(line))
        };
        let (gives, came) = channel();
        thread::spawn(move || {
            for byte in BufReader::new(reads).bytes() {
                let is_heard = byte.is_ok_and(|byte| gives.send(byte).is_ok());
                if !is_heard {
                    break; // the port is closed, or nobody listens any more
                }
            }
        });
        Ok(Self { writes, came, patience: PATIENCE })
    }
}

/// 115,200 bits a second, and the bytes as they are. A system keeps this as long as the port is open.
#[cfg(unix)]
fn set_the_speed(port: &File) -> std::io::Result<()> {
    let done =
        Command::new("stty").args(["115200", "raw", "-echo"]).stdin(port.try_clone()?).status()?;
    if done.success() { Ok(()) } else { Err(std::io::Error::other("this is no serial port")) }
}

/// On Windows, `mode` does it before: `mode COM3 baud=115200 parity=n data=8 stop=1`.
#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "on a Unix system, it may fail")]
fn set_the_speed(_: &File) -> std::io::Result<()> {
    Ok(())
}

/// An emulator opens its port a moment after it starts.
fn connected(address: &str) -> std::io::Result<TcpStream> {
    let start = Instant::now();
    loop {
        match TcpStream::connect(address) {
            // A system that opens and closes many connections says for a moment that it has no address left.
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::ConnectionRefused | ErrorKind::AddrNotAvailable
                ) && start.elapsed() < PATIENCE =>
            {
                thread::sleep(Duration::from_millis(50));
            }
            line => return line,
        }
    }
}

impl Wire for Port {
    type Error = std::io::Error;

    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<()> {
        for byte in bytes {
            let came = self.came.recv_timeout(self.patience);
            *byte = came.map_err(|_| std::io::Error::other("the board says nothing"))?;
        }
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.writes.write_all(bytes)?;
        self.writes.flush()
    }
}

/// The power of the board was cut, and is back.
#[derive(Debug)]
pub struct Restarted;

impl fmt::Display for Restarted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the board has started again")
    }
}

impl Error for Restarted {}

pub struct Board {
    cable: Cable<Port>,
    pub has_a_key: bool,
    greetings: u32,
}

impl Board {
    pub fn plug(name: &str) -> Result<Self, Box<dyn Error>> {
        let mut board = Self { cable: Cable(Port::open(name)?), has_a_key: false, greetings: 0 };
        board.greet()?;
        Ok(board)
    }

    /// Asks whether the board is there, until it answers this question. What it was saying before is dropped.
    pub fn greet(&mut self) -> Result<(), Box<dyn Error>> {
        self.cable.0.patience = HELLO_LASTS;
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            self.greetings += 1;
            let question = self.greetings.to_be_bytes();
            self.say(Kind::Hello, &question)?;
            while let Ok((kind, content)) = self.cable.hear() {
                if content == question {
                    self.has_a_key = kind == Kind::HasAKey;
                    self.cable.0.patience = PATIENCE;
                    return Ok(());
                }
            }
        }
        Err("no board answers on this port".into())
    }

    /// Gives the pairing key, by cable, once. The power may go before the key is written, or just after.
    pub fn pair(&mut self, key: &PairingKey) -> Result<(), Box<dyn Error>> {
        if self.has_a_key {
            return Err("this board has a key already: erase its flash to pair it again".into());
        }
        while !self.has_a_key {
            match self.ask(Kind::Key, key.bytes(), |_| None) {
                Ok(_) => self.has_a_key = true,
                Err(error) if error.is::<Restarted>() => self.greet()?,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// Asks something, plays the radio until the board has done it, and gives what the board says of it. `radio` takes a message, and
    /// gives what the radio hears after it. The error is `Restarted` when the power of the board was cut meanwhile.
    pub fn ask(
        &mut self,
        kind: Kind,
        content: &[u8],
        mut radio: impl FnMut(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        self.say(kind, content)?;
        loop {
            match self.cable.hear().map_err(|error| error.to_string())? {
                (Kind::Done, said) => return Ok(said),
                (Kind::Radio, message) => {
                    let heard = radio(&message).unwrap_or_default();
                    self.say(Kind::Radio, &heard)?;
                }
                (Kind::HasAKey | Kind::HasNoKey, _) => return Err(Restarted.into()),
                (other, _) => return Err(format!("the board says {other:?}").into()),
            }
        }
    }

    fn say(&mut self, kind: Kind, content: &[u8]) -> Result<(), String> {
        self.cable.say(kind, content).map_err(|error| error.to_string())
    }
}

/// A board that is a radio for your computer, and nothing else: `radio-dongle`. It gives all that it hears.
pub struct Dongle(Board);

impl Dongle {
    pub fn plug(name: &str) -> Result<Self, Box<dyn Error>> {
        let mut board = Board::plug(name)?;
        board.ask(Kind::Do, b"", |_| None)?;
        Ok(Self(board))
    }

    /// Until `is_over`, gives each packet that the radio hears to `heard`, and sends at once what it gives back.
    pub fn listen(
        &mut self,
        is_over: &AtomicBool,
        mut heard: impl FnMut(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<(), Box<dyn Error>> {
        while !is_over.load(Ordering::Relaxed) {
            self.0.cable.0.patience = MOMENT;
            let Ok((_, packet)) = self.0.cable.hear() else {
                continue; // nothing on the air
            };
            self.0.say(Kind::Radio, &heard(&packet).unwrap_or_default())?;
        }
        Ok(())
    }
}

/// What a board said by radio, and what it heard after each message.
#[derive(Default)]
pub struct Exchanges {
    pub said: Vec<Vec<u8>>,
    pub heard: Vec<Option<Vec<u8>>>,
}

impl Exchanges {
    pub fn add(&mut self, message: &[u8], heard: Option<Vec<u8>>) -> Option<Vec<u8>> {
        self.said.push(message.to_vec());
        self.heard.push(heard.clone());
        heard
    }

    /// The twin of the board says a message: it must be the same, and hears the same.
    pub fn again(&self, place: usize, message: &[u8]) -> Result<Option<Vec<u8>>, String> {
        if self.said.get(place).map(Vec::as_slice) != Some(message) {
            return Err("the board says something else than the same device on the computer".into());
        }
        Ok(self.heard[place].clone())
    }

    pub fn bytes(&self) -> usize {
        self.said.iter().map(Vec::len).sum()
    }
}
