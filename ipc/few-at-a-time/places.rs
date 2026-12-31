//! A few places, for whoever asks on this machine: the others wait in the order in which they came.
//!
//! It has both sides: `Places` for the program that gives them, and `take` for those that need one.

#![allow(dead_code, reason = "most programs take one side")]

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bitcoin2050_ipc::rpc::ExceptionInfo;
use bitcoin2050_ipc::rpc::client::{ClientConnection, ClientError};
use bitcoin2050_ipc::rpc::server::{Cancellation, Capability, IncomingCall};
use bitcoin2050_ipc::schema::{Execution, InterfaceId, Method};
use bitcoin2050_ipc::wire::{DataField, PointerField, StructSize};
use rustix::io::{FdFlags, fcntl_setfd};

use crate::socket::{Caller, Door, in_words, is_full, refuse_a_bad_place, serve};

/// Any numbers will do, as long as both sides have the same ones.
const PLACES: InterfaceId = InterfaceId(0xb7c1_04d2_5e88_0002);
const PLACE: InterfaceId = InterfaceId(0xb7c1_04d2_5e88_0003);
/// Gives a place, once there is one.
const TAKE: Method =
    Method { interface: PLACES, ordinal: 0, name: "take", execution: Execution::OnItsOwnThread };
/// Says how many are taken, and how many wait.
const LOOK: Method =
    Method { interface: PLACES, ordinal: 1, name: "look", execution: Execution::OnEventLoop };
/// Never answers: who holds a place hears at once when the server goes away.
const HOLD: Method =
    Method { interface: PLACE, ordinal: 0, name: "hold", execution: Execution::OnItsOwnThread };

/// A question has two numbers and a text, an answer has a text or a place.
const MESSAGE: StructSize = StructSize::new(2, 1);
/// 1 for a program that had a place before the server was started again.
const HAS_ONE_ALREADY: DataField<u64> = DataField::new(0, 0);
/// Since when the program waits, in milliseconds since 1970: it keeps its turn when the server is started again.
const WAITS_SINCE: DataField<u64> = DataField::new(1, 0);
const TEXT: PointerField = PointerField::new(0);
const GIVEN: PointerField = PointerField::new(0);

/// A server that starts may follow another one, and some programs may be at work since: they say so first, and nobody else has a place before.
const TIME_TO_COME_BACK: Duration = Duration::from_secs(2);
const TIME_BETWEEN_CALLS: Duration = Duration::from_millis(100);
/// A server that has not started yet is waited for that long. One that went away while we were in its queue is waited for until it is back, and one
/// that has no room for us until it has some.
const PATIENCE_WITH_THE_SERVER: Duration = Duration::from_secs(10);

/// The places of one name, `video` for example.
#[derive(Debug, Default)]
struct Group {
    places: usize,
    taken: usize,
    /// Those who wait, the first to come first.
    waiting: BTreeSet<Turn>,
}

/// Since when somebody waits, and a number that nobody else has.
type Turn = (u64, u64);

struct Shared {
    groups: Mutex<Groups>,
    changed: Condvar,
    opens_at: Instant,
}

#[derive(Default)]
struct Groups {
    by_name: BTreeMap<String, Group>,
    next_number: u64,
}

/// What each program that calls is given.
#[derive(Clone)]
pub struct Places(Arc<Shared>);

impl Places {
    /// `video=3` and `backup=1`: three videos at a time, and one backup.
    pub fn of(words: &[&str]) -> Result<Self, String> {
        let mut by_name = BTreeMap::new();
        for word in words {
            let said = word.split_once('=').and_then(|(name, count)| {
                let places = count.parse().ok().filter(|places| *places > 0)?;
                (!name.is_empty()).then_some((name.to_owned(), places))
            });
            let (name, places) = said.ok_or_else(|| format!("{word}: say it as video=3"))?;
            if by_name.insert(name, Group { places, ..Group::default() }).is_some() {
                return Err(format!("{word}: this name comes twice"));
            }
        }
        if by_name.is_empty() {
            return Err("how many places? Say it as video=3".to_owned());
        }
        Ok(Self(Arc::new(Shared {
            groups: Mutex::new(Groups { by_name, next_number: 0 }),
            changed: Condvar::new(),
            opens_at: Instant::now() + TIME_TO_COME_BACK,
        })))
    }

    pub fn serve(self, door: &Door) -> ! {
        serve(door, "few-at-a-time", || Arc::new(self.clone()))
    }

    /// Waits for a place. Nothing for somebody who left the queue.
    fn take(&self, name: &str, since: u64, caller: &Cancellation) -> Result<Option<Given>, String> {
        let mut groups = self.0.lock();
        let turn = (since, groups.next_number);
        groups.next_number += 1;
        groups.group(name)?.waiting.insert(turn);

        let shared = Arc::clone(&self.0);
        caller.add_waker(Arc::new(move || {
            drop(shared.lock()); // whoever waits has looked, or will look after this
            shared.changed.notify_all();
        }));
        loop {
            let group = groups.group(name)?;
            if caller.is_canceled() {
                group.waiting.remove(&turn);
                self.0.changed.notify_all();
                return Ok(None);
            }
            let left_until_open = self.0.opens_at.saturating_duration_since(Instant::now());
            let is_first = group.waiting.first() == Some(&turn);
            if is_first && group.taken < group.places && left_until_open.is_zero() {
                group.waiting.remove(&turn);
                group.taken += 1;
                self.0.changed.notify_all(); // the next one may have a place too
                return Ok(Some(Given { shared: Arc::clone(&self.0), name: name.to_owned() }));
            }
            groups = if left_until_open.is_zero() {
                self.0.changed.wait(groups).unwrap_or_else(PoisonError::into_inner)
            } else {
                let waited = self.0.changed.wait_timeout(groups, left_until_open);
                waited.unwrap_or_else(PoisonError::into_inner).0
            };
        }
    }

    /// For somebody whose work goes on since before the restart: they have a place, even if there is one too many for a while.
    fn take_back(&self, name: &str) -> Result<Given, String> {
        self.0.lock().group(name)?.taken += 1;
        Ok(Given { shared: Arc::clone(&self.0), name: name.to_owned() })
    }

    fn look(&self) -> String {
        let groups = self.0.lock();
        let lines = groups.by_name.iter().map(|(name, group)| {
            let Group { places, taken, waiting } = group;
            format!("{name}: taken {taken} of {places}, waiting {}", waiting.len())
        });
        lines.collect::<Vec<_>>().join("\n")
    }
}

impl Shared {
    /// A thread that stopped left the counts right: each is changed in one step.
    fn lock(&self) -> MutexGuard<'_, Groups> {
        self.groups.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Groups {
    fn group(&mut self, name: &str) -> Result<&mut Group, String> {
        let known: Vec<String> = self.by_name.keys().cloned().collect();
        let group = self.by_name.get_mut(name);
        group.ok_or_else(|| format!("nothing is called {name} here: {}", known.join(", ")))
    }
}

/// The place of one program. It comes back when this disappears: the program let it go, ended, or was killed, and its line is closed.
struct Given {
    shared: Arc<Shared>,
    name: String,
}

impl Drop for Given {
    fn drop(&mut self) {
        if let Ok(group) = self.shared.lock().group(&self.name) {
            group.taken -= 1;
        }
        self.shared.changed.notify_all();
    }
}

impl Capability for Places {
    fn interface(&self) -> InterfaceId {
        PLACES
    }

    fn method(&self, ordinal: u16) -> Option<Method> {
        [TAKE, LOOK].into_iter().find(|method| method.ordinal == ordinal)
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        if call.method() == LOOK {
            let root = call.results().init_root(MESSAGE)?;
            return Ok(call.results().set_text(root, TEXT, &self.look())?);
        }
        let params = call.params();
        let name = params.pointer(TEXT).text()?;
        let given = if params.get(HAS_ONE_ALREADY) == 1 {
            self.take_back(name).map(Some)
        } else {
            self.take(name, params.get(WAITS_SINCE), call.cancellation())
        };
        let given = given.map_err(ExceptionInfo::failed)?;
        let given = given.ok_or_else(|| ExceptionInfo::failed("you have left"))?;
        let root = call.results().init_root(MESSAGE)?;
        Ok(call.results().set_capability(root, GIVEN, Arc::new(given))?)
    }
}

impl Capability for Given {
    fn interface(&self) -> InterfaceId {
        PLACE
    }

    fn method(&self, ordinal: u16) -> Option<Method> {
        (ordinal == HOLD.ordinal).then_some(HOLD)
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        let (caller, left) = (call.cancellation(), Arc::new((Mutex::new(()), Condvar::new())));
        let waker = Arc::clone(&left);
        caller.add_waker(Arc::new(move || {
            drop(waker.0.lock());
            waker.1.notify_all();
        }));
        let held = left.0.lock().unwrap_or_else(PoisonError::into_inner);
        let ended = left.1.wait_while(held, |()| !caller.is_canceled());
        drop(ended);
        Err(ExceptionInfo::failed("you have left"))
    }
}

/// In the program that works: a place, for as long as you keep this.
pub struct Place {
    /// The line of the moment: another one is opened when the server is started again.
    line: Arc<Line>,
}

type Line = Mutex<Option<Arc<ClientConnection>>>;

impl Drop for Place {
    fn drop(&mut self) {
        let line = self.line.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(line) = line {
            line.close(); // the server takes the place back
        }
    }
}

/// Waits for a place called `name`, however long it takes.
///
/// The commands that you start from then on hold the line too: if somebody kills your program and not its command, the place stays taken until
/// the command ends.
pub fn take(socket: &Path, name: &str) -> Result<Place, String> {
    take_within(socket, name, PATIENCE_WITH_THE_SERVER)
}

/// The same, where a server that was never there is waited for no longer than `patience`.
pub fn take_within(socket: &Path, name: &str, patience: Duration) -> Result<Place, String> {
    let (started, claim) = (Instant::now(), Claim::waiting_from_now());
    let mut has_queued = false;
    let (caller, given) = loop {
        refuse_a_bad_place(socket)?; // each time: the service may make its folder when it starts
        let caller = match call_with_our_commands(socket) {
            Ok(caller) => caller,
            Err(refusal)
                if has_queued || started.elapsed() < patience || is_full(socket, &refusal) =>
            {
                thread::sleep(TIME_BETWEEN_CALLS);
                continue;
            }
            Err(refusal) => return Err(format!("{}: {}", socket.display(), in_words(refusal))),
        };
        match ask(&caller, name, claim) {
            // It was stopped while we waited in its queue: we go in the one of the next server.
            Err(ClientError::Disconnected(_) | ClientError::Socket(_)) => {
                has_queued = true;
                thread::sleep(TIME_BETWEEN_CALLS);
            }
            given => break (caller, given.map_err(in_words)?),
        }
    };
    let line: Arc<Line> = Arc::new(Mutex::new(Some(Arc::clone(&caller.connection))));
    let place = Place { line: Arc::clone(&line) };
    let (socket, name) = (socket.to_owned(), name.to_owned());
    thread::spawn(move || keep(&line, (caller, given), &socket, &name));
    Ok(place)
}

/// The system closes what a program has open when it starts another one, unless it is told not to.
fn call_with_our_commands(socket: &Path) -> Result<Caller, ClientError> {
    let line = UnixStream::connect(socket).map_err(ClientError::Socket)?;
    let kept_open = fcntl_setfd(&line, FdFlags::empty());
    kept_open.map_err(|error| ClientError::Socket(error.into()))?;
    Caller::over(line, None)
}

/// What a program says when it asks for a place.
#[derive(Debug, Clone, Copy)]
pub enum Claim {
    Waiting {
        since_ms: u64,
    },
    /// It had a place before the server was started again, and is at work.
    Working,
}

impl Claim {
    pub fn waiting_from_now() -> Self {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Self::Waiting { since_ms: since.as_millis().try_into().unwrap_or(u64::MAX) }
    }
}

pub fn ask(caller: &Caller, name: &str, claim: Claim) -> Result<Held, ClientError> {
    let answer = caller.service.call(TAKE, |params| {
        let root = params.init_root(MESSAGE)?;
        match claim {
            Claim::Waiting { since_ms } => params.set(root, WAITS_SINCE, since_ms)?,
            Claim::Working => params.set(root, HAS_ONE_ALREADY, 1)?,
        }
        params.set_text(root, TEXT, name)
    })?;
    let held = answer.capability(GIVEN)?;
    held.ok_or_else(|| ClientError::Protocol("no place was given".to_owned()))
}

pub type Held = bitcoin2050_ipc::rpc::client::RemoteCapability;

/// Says to the next server that we have a place, each time that one goes away, until the place is dropped.
fn keep(line: &Line, mut held: (Caller, Held), socket: &Path, name: &str) {
    loop {
        let _gone = held.1.call(HOLD, |params| params.init_root(MESSAGE).map(|_| ()));
        let Some(next) = come_back(line, socket, name) else {
            return;
        };
        held = next;
    }
}

/// `None` once the place was dropped.
fn come_back(line: &Line, socket: &Path, name: &str) -> Option<(Caller, Held)> {
    loop {
        let mut line = line.lock().unwrap_or_else(PoisonError::into_inner);
        line.as_ref()?;
        let next = Caller::new(socket, Some(PATIENCE_WITH_THE_SERVER)).ok();
        let given = next.and_then(|next| Some((ask(&next, name, Claim::Working).ok()?, next)));
        if let Some((given, next)) = given {
            next.connection.set_patience(None);
            *line = Some(Arc::clone(&next.connection));
            return Some((next, given));
        }
        drop(line);
        thread::sleep(TIME_BETWEEN_CALLS);
    }
}

/// How many are taken, and how many wait, a line for each name.
pub fn look(caller: &Caller) -> Result<String, ClientError> {
    let answer = caller.service.call(LOOK, |params| params.init_root(MESSAGE).map(|_| ()))?;
    answer.read(|results| Ok(results.pointer(TEXT).text()?.to_owned()))
}
