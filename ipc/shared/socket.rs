//! A socket for the programs of one machine and of one person: a file, that only you can open. What answers behind it, and what calls it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{self, File, OpenOptions, Permissions, TryLockError};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_ipc::rpc::client::{ClientConnection, ClientError, PendingCall, RemoteCapability};
use bitcoin2050_ipc::rpc::server::{Capability, ServerSettings, serve_connection};
use bitcoin2050_ipc::rpc::{ExceptionInfo, ExceptionKind};
use rustix::process::{Resource, Rlimit, geteuid, getrlimit, setrlimit};

const FOR_ME_ALONE: u32 = 0o600;
/// The group, or everybody.
const OTHERS_MAY_WRITE: u32 = 0o022;
/// In a folder that has this right, as `/tmp`, nobody moves what belongs to another one.
const EACH_KEEPS_THEIR_OWN: u32 = 0o1000;
/// The programs that are answered at once. The others wait at the door until one of these leaves.
const MOST_CALLERS: u64 = 1_000;
const FILES_OF_A_CALLER: u64 = 2;
/// For the program itself: its screen, its socket, the file that it serves.
const OTHER_FILES: u64 = 24;
const TIME_BETWEEN_CALLS: Duration = Duration::from_millis(100);
/// Whoever calls may look at the lock, for an instant: see `is_full`.
const TIME_TO_LOOK_AT_THE_LOCK: Duration = Duration::from_millis(100);
const TIME_BETWEEN_TRIES: Duration = Duration::from_millis(10);

/// Where a service answers.
pub struct Door {
    listener: UnixListener,
    /// Locked as long as we run: a second program that wants the same socket is refused.
    held: File,
}

impl Drop for Door {
    fn drop(&mut self) {
        // Closing is not enough: a program that another thread is starting has a copy of the file for an instant.
        self.held.unlock().ok();
    }
}

/// Listens on `socket`, in a folder where nobody else can write.
pub fn open_door(socket: &Path) -> Result<Door, String> {
    let named = |error: std::io::Error| format!("{}: {error}", socket.display());
    refuse_a_bad_place(socket)?;
    if fs::symlink_metadata(socket).is_ok_and(|found| !found.file_type().is_socket()) {
        return Err(format!("{}: there is a file already", socket.display()));
    }

    let lock = lock_of(socket);
    let held = open_ours(&lock, OpenOptions::new().write(true));
    let held = held.map_err(|error| format!("{}: {error}", lock.display()))?;
    let started = Instant::now();
    while let Err(refusal) = held.try_lock() {
        match refusal {
            TryLockError::Error(error) => return Err(named(error)),
            TryLockError::WouldBlock if started.elapsed() < TIME_TO_LOOK_AT_THE_LOCK => {
                thread::sleep(TIME_BETWEEN_TRIES);
            }
            TryLockError::WouldBlock => {
                return Err(format!("{}: another program answers there", socket.display()));
            }
        }
    }
    // Nobody else holds the lock: a socket that is there is that of a program that was killed.
    match fs::remove_file(socket) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(named(error)),
        _ => {}
    }
    let listener = UnixListener::bind(socket).map_err(named)?;
    fs::set_permissions(socket, Permissions::from_mode(FOR_ME_ALONE)).map_err(named)?;
    Ok(Door { listener, held })
}

/// For both sides: whoever answers, and whoever calls.
pub fn refuse_a_bad_place(socket: &Path) -> Result<(), String> {
    refuse_a_long_name(socket)?;
    let folder = socket.parent().filter(|folder| !folder.as_os_str().is_empty());
    match folder.unwrap_or(Path::new(".")).canonicalize() {
        // Nobody can answer there yet: whoever goes on is told so.
        Err(_) => Ok(()),
        Ok(folder) => refuse_a_folder_of_others(&folder).map_err(|(open, advice)| {
            let reason = "others can write there, and could answer in the place of your service";
            format!("{}: {reason}: {advice}", open.display())
        }),
    }
}

/// Who can write in a folder can put a socket of their own in the place of ours; and in one above it, another folder in the place of this one.
fn refuse_a_folder_of_others(folder: &Path) -> Result<(), (&Path, String)> {
    for above in folder.ancestors() {
        let Ok(found) = fs::metadata(above) else { continue };
        let is_open = found.mode() & OTHERS_MAY_WRITE != 0;
        let keeps_ours = above != folder && found.mode() & EACH_KEEPS_THEIR_OWN != 0;
        if !is_open || keeps_ours {
            continue;
        }
        let is_ours = found.uid() == geteuid().as_raw();
        let close_it = format!("chmod go-w \"{}\"", above.display());
        let advice = if is_ours { close_it } else { "take a folder of your own".to_owned() };
        return Err((above, advice));
    }
    Ok(())
}

/// The words of the system for it name a constant of the C language.
fn refuse_a_long_name(socket: &Path) -> Result<(), String> {
    SocketAddr::from_pathname(socket).map(|_| ()).map_err(|_| {
        let words = "too long for a socket: its name has some hundred letters at most";
        format!("{}: {words}, folders included", socket.display())
    })
}

/// Opens a file of ours, or makes it. Everybody knows its name: somebody may put a link there, and we would write in a file of their choice.
fn open_ours(path: &Path, options: &OpenOptions) -> io::Result<File> {
    match options.clone().create_new(true).open(path) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            if path.is_symlink() {
                return Err(io::Error::other("a link is in the place of this file"));
            }
            options.open(path)
        }
        new => new,
    }
}

fn lock_of(socket: &Path) -> PathBuf {
    let mut lock = socket.to_owned().into_os_string();
    lock.push(".lock");
    lock.into()
}

/// Answers for ever, a thread for each program that calls. `service` gives what each of them is served.
pub fn serve(door: &Door, name: &str, service: impl Fn() -> Arc<dyn Capability>) -> ! {
    let room = Arc::new(Room { free: Mutex::new(room_for_callers()), changed: Condvar::new() });
    loop {
        // Before somebody comes in: at the door, the system keeps those who wait in their order.
        let place = Room::enter(&room);
        let Ok((stream, _address)) = door.listener.accept() else {
            thread::sleep(TIME_BETWEEN_CALLS);
            continue;
        };
        let (service, settings) = (service(), ServerSettings::new(name));
        let answer = move || {
            let _ = serve_connection(stream, service, settings); // an error is a program that left in the middle of a word
            drop(place);
        };
        if thread::Builder::new().spawn(answer).is_err() {
            thread::sleep(TIME_BETWEEN_CALLS); // the system has no more threads: whoever called calls again
        }
    }
}

/// How many programs may be inside at once. A system gives few files to a program that asks for nothing, 256 on a Mac.
fn room_for_callers() -> u64 {
    let wanted = MOST_CALLERS * FILES_OF_A_CALLER + OTHER_FILES;
    let limit = getrlimit(Resource::Nofile);
    let allowed = limit.maximum.map_or(wanted, |maximum| maximum.min(wanted));
    if limit.current.is_some_and(|current| current < allowed) {
        let more = Rlimit { current: Some(allowed), maximum: limit.maximum };
        setrlimit(Resource::Nofile, more).ok(); // or we do with what we have
    }
    let files = getrlimit(Resource::Nofile).current.unwrap_or(wanted);
    (files.saturating_sub(OTHER_FILES) / FILES_OF_A_CALLER).clamp(1, MOST_CALLERS)
}

struct Room {
    free: Mutex<u64>,
    changed: Condvar,
}

/// The place of one program that calls, until this goes.
struct Inside(Arc<Room>);

impl Room {
    fn enter(room: &Arc<Self>) -> Inside {
        let free = room.free.lock().unwrap_or_else(PoisonError::into_inner);
        let free = room.changed.wait_while(free, |free| *free == 0);
        *free.unwrap_or_else(PoisonError::into_inner) -= 1;
        Inside(Arc::clone(room))
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.changed.notify_one();
    }
}

/// What a program calls. The line ends when this goes.
pub struct Caller {
    pub connection: Arc<ClientConnection>,
    pub service: RemoteCapability,
}

impl Caller {
    /// `patience` is how long an answer may take: a program that is frozen says nothing, and closes nothing.
    pub fn new(socket: &Path, patience: Option<Duration>) -> Result<Self, String> {
        let named = |error: ClientError| format!("{}: {}", socket.display(), in_words(error));
        let started = Instant::now();
        loop {
            refuse_a_bad_place(socket)?;
            let refusal = match Self::call(socket, patience) {
                Ok(caller) => return Ok(caller),
                Err(refusal) => refusal,
            };
            if !is_full(socket, &refusal) {
                return Err(named(refusal));
            }
            // The service is there, and has more callers than it can take: one of them will leave.
            if patience.is_some_and(|patience| started.elapsed() > patience) {
                return Err(named(ClientError::TimedOut));
            }
            thread::sleep(TIME_BETWEEN_CALLS);
        }
    }

    fn call(socket: &Path, patience: Option<Duration>) -> Result<Self, ClientError> {
        Self::over(UnixStream::connect(socket).map_err(ClientError::Socket)?, patience)
    }

    /// On a line that is open.
    pub fn over(line: UnixStream, patience: Option<Duration>) -> Result<Self, ClientError> {
        let connection = ClientConnection::over(line)?;
        connection.set_patience(patience);
        let answer = connection.bootstrap().and_then(PendingCall::wait)?;
        let service = answer.content_capability()?;
        let service = service.ok_or_else(|| ClientError::Protocol("nothing there".to_owned()))?;
        Ok(Self { connection, service })
    }
}

impl Drop for Caller {
    fn drop(&mut self) {
        self.connection.close();
    }
}

/// A line that is refused, or cut at once, says that the service is gone, or that it has more callers than it can take. In the second case, a program
/// holds the lock of the door.
pub fn is_full(socket: &Path, refusal: &ClientError) -> bool {
    let is_cut = match refusal {
        ClientError::Disconnected(_) => true,
        ClientError::Socket(error) => {
            use ErrorKind::{BrokenPipe, ConnectionRefused, ConnectionReset};
            matches!(error.kind(), ConnectionRefused | ConnectionReset | BrokenPipe)
        }
        _ => false,
    };
    let lock = || File::open(lock_of(socket)).map(|lock| lock.try_lock_shared());
    is_cut && matches!(lock(), Ok(Err(TryLockError::WouldBlock)))
}

/// What the other side refused, as it said it, or why it did not answer.
pub fn in_words(error: ClientError) -> String {
    match error {
        ClientError::Remote(ExceptionInfo { kind: ExceptionKind::Unimplemented, .. }) => {
            "another kind of program answers there".to_owned()
        }
        ClientError::Remote(refusal) => refusal.reason,
        ClientError::Socket(error) => error.to_string(),
        ClientError::Disconnected(_) => "it has stopped".to_owned(),
        ClientError::TimedOut => {
            "no answer: it is frozen, or too many programs call it at once".to_owned()
        }
        ClientError::Protocol(reason) => reason,
        other @ ClientError::Wire(_) => other.to_string(),
    }
}
