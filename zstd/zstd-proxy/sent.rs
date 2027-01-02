//! What a browser sends with its request, a form or a file, kept on the disk until it is whole: the server hears of it only then. One that stopped
//! half way would pass for a shorter one, since many servers take what has come, and one that lasts an hour would keep a place there for an hour.

use std::collections::hash_map::RandomState;
use std::env;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufReader, ErrorKind, Seek, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::command::tell;
use crate::http::Head;
use crate::pass_on;
use crate::web::{LONGEST_SILENCE, Refused, Visitor};

/// For all the browsers together. One more byte, and whoever sends it is told to come back later.
pub(crate) const MOST_WAITING_BYTES: u64 = if cfg!(test) { 20_000_000 } else { 2 << 30 };
pub(crate) static WAITING_BYTES: AtomicU64 = AtomicU64::new(0);

pub(crate) struct Sent {
    file: File,
    bytes: u64,
}

impl Sent {
    /// The headers then say the length, that many servers want, whether the browser had counted or not.
    pub(crate) fn with(
        request: &mut Head,
        from_browser: &mut BufReader<&Visitor>,
    ) -> io::Result<Self> {
        let mut browser = *from_browser.get_ref();
        browser.give_time(LONGEST_SILENCE);
        if request.has_word("expect", "100-continue") && from_browser.buffer().is_empty() {
            browser.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        }
        let mut sent =
            Self { file: file_without_a_name().map_err(|error| not_kept(&error))?, bytes: 0 };
        let body = request.body(from_browser).ok_or(ErrorKind::InvalidData)?;
        pass_on(body, browser, |piece| {
            sent.make_room_for(piece.len() as u64)?;
            sent.file.write_all(piece).map_err(|error| not_kept(&error))
        })?;
        sent.file.rewind().map_err(|error| not_kept(&error))?;
        request.remove("Expect");
        request.remove("Transfer-Encoding");
        request.set("Content-Length", &sent.bytes.to_string());
        Ok(sent)
    }

    fn make_room_for(&mut self, bytes: u64) -> io::Result<()> {
        self.bytes += bytes;
        if WAITING_BYTES.fetch_add(bytes, Ordering::Relaxed) + bytes > MOST_WAITING_BYTES {
            let reason = "too many files are on their way, come back later".to_owned();
            let refused = Refused { status: "503 Service Unavailable", reason };
            return Err(io::Error::new(ErrorKind::QuotaExceeded, refused));
        }
        Ok(())
    }

    pub(crate) fn give_to(mut self, mut server: &TcpStream) -> io::Result<()> {
        io::copy(&mut self.file, &mut server).map(drop)
    }
}

impl Drop for Sent {
    fn drop(&mut self) {
        WAITING_BYTES.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

/// Our disk is full, for example. The visitor hears that it is not their fault, and you why.
fn not_kept(error: &io::Error) -> io::Error {
    tell(format!(
        "a file that a visitor sends is not kept in {}: {error}",
        env::temp_dir().display()
    ));
    let reason = "this server cannot take a file now, come back later".to_owned();
    io::Error::new(error.kind(), Refused { status: "500 Internal Server Error", reason })
}

/// It goes with us, however we stop. For the time of its name, nobody else on this computer may read it.
fn file_without_a_name() -> io::Result<File> {
    let number = RandomState::new().build_hasher().finish();
    let path = env::temp_dir().join(format!("zstd-proxy-{number:016x}"));
    let mut options = File::options();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(&path)?;
    fs::remove_file(&path)?;
    Ok(file)
}
