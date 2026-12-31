//! Several people on this computer, for a demonstration: each has a key, a port and their own copy of the folder of the people. Somebody can
//! stand on the way between two of them, and a stranger can call.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::error::Error;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, ErrorKind, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::attacker::{Attack, Loot, Side, attack, cut_once};
use crate::known_peer::{call, new_keys, read_secret_key};
use crate::meeting::{Members, Patience};
use shares::own_share_of;

#[path = "shares.rs"]
mod shares;

/// The folder goes away at the end: the keys of a demonstration are worth nothing to anybody.
pub struct Town {
    pub folder: PathBuf,
    names: Vec<String>,
    /// That of the programs of this town.
    pub patience: Patience,
    pub ports: BTreeMap<String, SocketAddr>,
    /// What the programs told while they waited.
    told: Mutex<Vec<String>>,
    /// For whoever keeps the last word back: how many programs told these words, and say it next.
    last_word: Option<(&'static str, Arc<AtomicUsize>)>,
}

/// A test starts tens of programs, and a computer may play several tests: there are enough for 240 programs.
const PORTS_OF_A_PROGRAM: u16 = 50;

/// Systems take those from 32768 on, or from 49152, for the calls that go out: one of them could be gone before its program starts.
pub const PORTS: Range<u16> = 20_000..32_000;

/// Another program that plays the same thing takes other ones: whoever has the first port of fifty, for UDP that nobody uses here, has them all until
/// it ends.
struct OwnPorts {
    left: Range<u16>,
    taken: Vec<UdpSocket>,
}

fn free_port() -> Result<SocketAddr, Box<dyn Error>> {
    static OWN: Mutex<OwnPorts> = Mutex::new(OwnPorts { left: 0..0, taken: Vec::new() });
    let mut own = OWN.lock().map_err(|_| "a thread stopped while it took a port")?;
    loop {
        for port in own.left.by_ref() {
            let address = SocketAddr::from(([127, 0, 0, 1], port));
            if is_free(address) {
                return Ok(address);
            }
        }
        let mut every_fifty = PORTS.step_by(PORTS_OF_A_PROGRAM.into());
        let of_nobody = |first| Some((first, UdpSocket::bind(("127.0.0.1", first)).ok()?));
        let (first, socket) = every_fifty.find_map(of_nobody).ok_or("no port is free")?;
        own.left = first + 1..first + PORTS_OF_A_PROGRAM;
        own.taken.push(socket);
    }
}

/// Nobody listens there. To listen there ourselves for a moment would do, but on macOS a program that another thread starts at this very moment gets
/// our listener too, and keeps the port. Windows does not do that, and takes seconds to say that nobody answers.
fn is_free(address: SocketAddr) -> bool {
    if cfg!(windows) {
        return TcpListener::bind(address).is_ok();
    }
    TcpStream::connect(address).is_err_and(|error| error.kind() == ErrorKind::ConnectionRefused)
}

/// Under a name that nobody knows in advance, and for this account alone: on a server, the temporary folder is that of all the accounts, and one of
/// them would have put its links there.
fn new_folder() -> io::Result<PathBuf> {
    let digits = RandomState::new().build_hasher().finish();
    let folder = std::env::temp_dir().join(format!("town-{digits:016x}"));
    let mut town = fs::DirBuilder::new();
    town.recursive(false); // one that is there is somebody else's
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut town, 0o700);
    town.create(&folder)?;
    Ok(folder)
}

impl Town {
    /// Whoever is not there does not come: a few seconds are enough to see it, for who looks at a demonstration. Those who are there have the time that
    /// they need: on a disk that has other things to do, a file takes seconds to be written.
    pub const SHORT: Patience =
        Patience { to_come: Duration::from_secs(7), to_answer: Duration::from_secs(60) };

    /// For a call that is cut and comes back: nobody waits so long but on a computer that does a hundred other things.
    pub const LONG: Patience = Patience { to_come: Duration::from_secs(100), ..Self::SHORT };

    /// For whoever runs their program again while the others wait for them. The others may have left, if nobody missed anything.
    pub const BACK: Patience = Patience { to_come: Duration::from_secs(40), ..Self::SHORT };

    pub fn new(names: &[&str]) -> Result<Self, Box<dyn Error>> {
        let folder = new_folder()?;
        for name in names {
            fs::create_dir(folder.join(format!("of-{name}")))?;
            new_keys(&folder.join(name).to_string_lossy())?;
        }
        for (holder, name) in
            names.iter().flat_map(|holder| names.iter().map(move |name| (holder, name)))
        {
            let public = format!("{name}.public");
            fs::copy(folder.join(&public), folder.join(format!("of-{holder}")).join(&public))?;
        }
        let names = names.iter().map(|name| (*name).to_owned()).collect();
        let (ports, told) = (BTreeMap::new(), Mutex::default());
        let mut town = Self { folder, names, patience: Self::SHORT, ports, told, last_word: None };
        town.take_new_ports()?;
        Ok(town)
    }

    /// Before each meeting: a program that was called keeps its port until it ends, and here it does not end.
    pub fn take_new_ports(&mut self) -> Result<(), Box<dyn Error>> {
        for name in &self.names {
            self.ports.insert(name.clone(), free_port()?);
        }
        for name in &self.names {
            self.write_addresses(name, &self.ports)?;
        }
        Ok(())
    }

    fn write_addresses(
        &self,
        holder: &str,
        ports: &BTreeMap<String, SocketAddr>,
    ) -> Result<(), Box<dyn Error>> {
        let lines: String = ports.iter().map(|(name, port)| format!("{name} {port}\n")).collect();
        Ok(fs::write(self.people(holder).join("addresses"), lines)?)
    }

    pub fn secret(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}.secret"))
    }

    /// The folder of the people, as this one has it.
    pub fn people(&self, name: &str) -> PathBuf {
        self.folder.join(format!("of-{name}"))
    }

    pub fn members(&self) -> Result<Members, Box<dyn Error>> {
        Members::read(&self.people(&self.names[0]))
    }

    pub fn tell(&self, line: &str) {
        if let Ok(mut told) = self.told.lock() {
            told.push(line.to_owned());
        }
        let last_word = self.last_word.as_ref().filter(|(words, _)| line.contains(words));
        if let Some((_, how_many)) = last_word {
            thread::sleep(Duration::from_millis(500)); // what was said before is there by now, on a slow computer too
            how_many.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// What was told since the last time.
    pub fn take_told(&self) -> Vec<String> {
        self.told.lock().map(|mut told| std::mem::take(&mut *told)).unwrap_or_default()
    }

    /// Somebody holds the line of `caller` to `called`, for one call.
    pub fn stand_on_the_way(
        &self,
        caller: &str,
        called: &str,
        kind: Attack,
    ) -> Result<JoinHandle<Loot>, Box<dyn Error>> {
        let (line, target) = self.line_between(caller, called)?;
        Ok(thread::spawn(move || {
            wait_until_they_listen(target);
            attack(&line, target, kind).unwrap_or_default()
        }))
    }

    /// The line of `caller` to `called` is cut once, where `cuts` says, and is good again after that if it `comes_back`.
    pub fn cut_the_line(
        &self,
        caller: &str,
        called: &str,
        comes_back: bool,
        cuts: impl Fn(Side, usize) -> bool + Send + Sync + 'static,
    ) -> Result<(), Box<dyn Error>> {
        let (line, target) = self.line_between(caller, called)?;
        thread::spawn(move || {
            wait_until_they_listen(target);
            cut_once(&line, target, comes_back, cuts).ok(); // it ends with the program
        });
        Ok(())
    }

    /// Whoever holds the line knows the program. When these `people` told `words`, they say the last word: that of `called` is kept back, and that of `caller`
    /// goes by.
    pub fn cut_the_last_word(
        &mut self,
        (caller, called): (&str, &str),
        people: usize,
        words: &'static str,
        comes_back: bool,
    ) -> Result<(), Box<dyn Error>> {
        let how_many = Arc::new(AtomicUsize::new(0));
        self.last_word = Some((words, Arc::clone(&how_many)));
        let told_by = move |people| how_many.load(Ordering::Relaxed) >= people;
        self.cut_the_line(caller, called, comes_back, move |side, _| {
            let is_last = side == Side::TheOneCalled && told_by(1);
            while is_last && !told_by(people) {
                thread::sleep(Duration::from_millis(20));
            }
            is_last
        })
    }

    /// From now on, `caller` calls somebody else when they want `called`. Gives where, and who should have answered.
    fn line_between(
        &self,
        caller: &str,
        called: &str,
    ) -> Result<(TcpListener, SocketAddr), Box<dyn Error>> {
        let line = TcpListener::bind("127.0.0.1:0")?;
        let mut ports = self.ports.clone();
        ports.insert(called.to_owned(), line.local_addr()?);
        self.write_addresses(caller, &ports)?;
        Ok((line, self.ports[called]))
    }

    /// Says to `called` every byte of a call that was recorded.
    pub fn say_again(&self, called: &str, said: Vec<u8>) -> JoinHandle<()> {
        let target = self.ports[called];
        thread::spawn(move || {
            let mut line = wait_until_they_listen(target);
            // They may hang up in the middle: it is what we are here to see.
            line.write_all(&said).and_then(|()| line.shutdown(Shutdown::Write)).ok();
        })
    }

    /// Somebody who has a key of their own, and knows the address and the program, calls.
    pub fn stranger_calls(
        &self,
        called: &str,
        purpose: &str,
    ) -> Result<JoinHandle<String>, Box<dyn Error>> {
        let name = self.folder.join("stranger");
        if !self.secret("stranger").exists() {
            new_keys(&name.to_string_lossy())?;
        }
        let key = read_secret_key(&self.secret("stranger"))?;
        let members = self.members()?;
        let person = members.people.iter().find(|person| person.name == called).cloned();
        let (person, purpose) = (person.ok_or("nobody has this name")?, purpose.to_owned());
        let target = self.ports[called];
        Ok(thread::spawn(move || {
            wait_until_they_listen(target);
            match call(&target.to_string(), &purpose, &key, &person) {
                Ok(_) => "came in".to_owned(),
                Err(error) => error.to_string(),
            }
        }))
    }
}

/// The one who is called comes later than the attacker.
fn wait_until_they_listen(target: SocketAddr) -> TcpStream {
    /// Windows tries again by itself for two seconds when nobody listens. On one computer, whoever listens is there at once.
    const TIME_TO_ANSWER: Duration = Duration::from_millis(200);
    loop {
        if let Ok(line) = TcpStream::connect_timeout(&target, TIME_TO_ANSWER) {
            return line;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

impl Drop for Town {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok();
    }
}

/// Plays a program that stops at once, as in a power cut, when it tells something that has these words. Gives its answer if it ended before.
pub fn until_it_tells<Answer>(
    words: &str,
    program: impl FnOnce(&dyn Fn(&str)) -> Answer,
) -> Option<Answer> {
    let told = |line: &str| {
        if line.contains(words) {
            std::panic::resume_unwind(Box::new(())); // without a word on the screen
        }
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| program(&told))).ok()
}

/// For a test: plays `work` for each of the first `messages` of each side, all at once, in several programs.
pub fn at_each_message(messages: usize, work: impl Fn(Side, usize) + Sync) {
    /// A town is about twenty open files.
    const PROGRAMS: usize = 5;
    let Some(share) = own_share_of(PROGRAMS) else {
        return;
    };
    let sides = [Side::TheCaller, Side::TheOneCalled].into_iter();
    let places = sides.flat_map(|side| (0..messages).map(move |place| (side, place)));
    thread::scope(|scope| {
        for (side, place) in places.skip(share).step_by(PROGRAMS) {
            let work = &work;
            scope.spawn(move || work(side, place));
        }
    });
}

/// Everybody works at the same time, each for themselves.
pub fn all_at_once<Answer: Send>(
    names: &[&str],
    work: impl Fn(&str) -> Answer + Sync,
) -> Vec<Answer> {
    let work = &work;
    thread::scope(|scope| {
        let working: Vec<_> = names.iter().map(|name| scope.spawn(move || work(name))).collect();
        // One who panics has not worked: it is not for us to hide it.
        let answer_of = |one: thread::ScopedJoinHandle<'_, Answer>| {
            one.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        };
        working.into_iter().map(answer_of).collect()
    })
}
