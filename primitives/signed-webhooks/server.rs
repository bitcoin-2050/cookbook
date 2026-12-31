//! The web server around the check: it takes a message, answers, and keeps what is good in a folder.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::webhooks::{Headers, ID_HEADER, SIGNATURE_HEADER, Secrets, TIME_HEADER};

use crate::held_file;

const MAX_HEADERS_BYTES: u64 = 16 * 1024;
/// More than most services send. GitHub goes up to 25 MB.
pub const MAX_BODY_BYTES: u64 = 1_000_000;
/// What a client has for its whole message, however slowly it sends.
const PATIENCE: Duration = Duration::from_secs(10);
const PAUSE_AFTER_A_FAILED_CALL: Duration = Duration::from_millis(100);

/// The messages that came, a file for each: the work to do, and the memory of what was taken already. In your product, a table
/// where the number of a message is unique.
pub struct Inbox {
    folder: Mutex<PathBuf>,
    held: File,
}

impl Drop for Inbox {
    fn drop(&mut self) {
        // Closing is not enough: a program that another thread is starting has a copy of the file for an instant.
        self.held.unlock().ok();
    }
}

impl Inbox {
    /// One server for a folder: two of them could take the same message at the same moment.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let named = |error: io::Error| {
            io::Error::new(error.kind(), format!("{}: {error}", folder.display()))
        };
        let mut maker = fs::DirBuilder::new();
        maker.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut maker, 0o700); // what people bought is nobody else's business
        maker.create(folder).map_err(named)?;
        let held = open_ours(&folder.join("inbox.lock"), OpenOptions::new().write(true));
        let held = held.map_err(named)?;
        held.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => {
                named(io::Error::new(ErrorKind::WouldBlock, "another server has this folder"))
            }
            TryLockError::Error(error) => named(error),
        })?;
        Ok(Self { folder: Mutex::new(folder.to_path_buf()), held })
    }

    /// Keeps the message on the disk, for good. `false` when it is there already.
    fn keep(&self, id: &str, body: &[u8]) -> io::Result<bool> {
        let folder = self.folder.lock().map_err(|_| io::Error::other("a thread stopped"))?;
        let path = folder.join(file_name_of(id));
        if path.exists() {
            return Ok(false);
        }
        // It has its name once it is whole: a power cut leaves no half of a message, and the sender sends it again.
        let unfinished = folder.join("unfinished");
        fs::remove_file(&unfinished).ok(); // what a power cut left, or a link: it is never followed
        let mut file = File::create_new(&unfinished)?;
        file.write_all(body)?;
        file.sync_all()?;
        held_file::rename(&unfinished, path)?;
        // The new name is on the disk once the folder is. Windows does it by itself.
        if cfg!(unix) {
            File::open(&*folder)?.sync_all()?;
        }
        Ok(true)
    }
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

/// `id-+Order-41.message` for `Order-41`. The disks of Windows and macOS take `Order` and `order` for one name, so a capital letter has a
/// sign before it. And Windows gives `nul`, whatever follows it, to no file: hence the start.
fn file_name_of(id: &str) -> String {
    let mut name = "id-".to_owned();
    for letter in id.chars() {
        if letter.is_ascii_uppercase() {
            name.push('+');
        }
        name.push(letter);
    }
    name + ".message"
}

pub struct Receiver {
    pub secrets: Secrets,
    pub inbox: Inbox,
}

/// Takes the messages for ever, a thread for each client: a slow one makes nobody wait. `tell` hears what was answered.
pub fn serve(listener: &TcpListener, receiver: &Arc<Receiver>, tell: fn(&str)) -> ! {
    loop {
        let client = match listener.accept() {
            Ok((client, _)) => client,
            Err(error) => {
                let _ = writeln!(io::stderr(), "a call has failed: {error}");
                thread::sleep(PAUSE_AFTER_A_FAILED_CALL);
                continue;
            }
        };
        let receiver = Arc::clone(receiver);
        thread::spawn(move || {
            tell(&match receiver.answer(&client, PATIENCE) {
                Ok(status) => status,
                Err(error) => format!("the client left: {error}"),
            });
        });
    }
}

impl Receiver {
    /// Reads one request, and gives back what was answered.
    pub fn answer(&self, client: &TcpStream, patience: Duration) -> io::Result<String> {
        client.set_write_timeout(Some(patience))?;
        let mut request =
            BufReader::new(Until { connection: client, end: Instant::now() + patience });
        let status = match read_headers(&mut request)? {
            None => "431 the headers of this message are too long".to_owned(),
            Some((_, None)) => "411 the length of the message is missing".to_owned(),
            Some((_, Some(length))) if length > MAX_BODY_BYTES => {
                "413 this message is too long".to_owned()
            }
            Some((headers, Some(length))) => {
                let mut body = Vec::new();
                request.by_ref().take(length).read_to_end(&mut body)?;
                // The line fell in the middle of the message: its signature is not wrong, and the sender sends it again.
                if (body.len() as u64) < length {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                self.take(&headers, &body)
            }
        };
        let text = format!("{status}\n");
        let mut output = client;
        write!(output, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n", text.len())?;
        write!(output, "Connection: close\r\n\r\n{text}")?;
        // What is left of a message refused is read, as long as its time lasts: a client that still sends when we hang up loses the answer. One who
        // hangs up at once had it.
        if client.shutdown(Shutdown::Write).is_ok() {
            io::copy(&mut request, &mut io::sink()).ok();
        }
        Ok(status)
    }

    /// Nothing is done with a message before it is checked.
    pub fn take(&self, headers: &Headers, body: &[u8]) -> String {
        let now_seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        if let Err(refusal) = self.secrets.check(headers, body, now_seconds.as_secs()) {
            return format!("401 {refusal}");
        }
        match self.inbox.keep(&headers.id, body) {
            Ok(true) => "200 taken".to_owned(),
            // A sender that missed our answer asks again: `200` stops it.
            Ok(false) => "200 here already, nothing is done twice".to_owned(),
            Err(error) => {
                let _ = writeln!(io::stderr(), "{}: {error}", headers.id);
                "500 it could not be kept, send it again".to_owned()
            }
        }
    }
}

/// A connection that is read until a time, and not one byte later: a letter every nine seconds keeps nobody.
struct Until<'connection> {
    connection: &'connection TcpStream,
    end: Instant,
}

impl Read for Until<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        // Some systems refuse it once the other side has closed: there is nothing to wait for then.
        self.connection.set_read_timeout(Some(left)).ok();
        self.connection.read(buffer)
    }
}

/// The headers of the message, and the length of what follows them. Nothing when they are too long.
fn read_headers(request: &mut impl BufRead) -> io::Result<Option<(Headers, Option<u64>)>> {
    let (mut headers, mut length) = (Headers::default(), None);
    let mut source = request.take(MAX_HEADERS_BYTES);
    loop {
        let mut line = String::new();
        source.read_line(&mut line)?;
        if !line.ends_with('\n') {
            let is_too_long = source.limit() == 0;
            return if is_too_long { Ok(None) } else { Err(io::ErrorKind::UnexpectedEof.into()) };
        }
        let line = line.trim_end();
        if line.is_empty() {
            return Ok(Some((headers, length)));
        }
        let (name, value) = line.split_once(':').unwrap_or_default();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().ok(),
            ID_HEADER => value.trim().clone_into(&mut headers.id),
            TIME_HEADER => value.trim().clone_into(&mut headers.time),
            SIGNATURE_HEADER => value.trim().clone_into(&mut headers.signature),
            _ => {}
        }
    }
}
