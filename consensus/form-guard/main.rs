//! A contact form that costs a second or two of computing to send: nothing for a person, a lot for who sends thousands.
//!
//! `form-guard serve <port> <folder>`: each message becomes a file of the folder. It listens to this machine alone: Nginx or Caddy goes
//! in front of it, with the https of your site. `form-guard send <host:port> <message>` does what the page does.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
#[path = "../../utxo-store/shared/http_message.rs"]
mod http_message;

mod guard;
use guard::Guard;

mod server;
use server::{Keep, PATIENCE, send, serve};

fn main() -> ExitCode {
    command_line::ended("form-guard", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["serve", port, folder] => {
            let port: u16 = port.parse().map_err(|_| format!("`{port}` is not a port"))?;
            fs::create_dir_all(folder).map_err(|error| format!("{folder}: {error}"))?;
            let listener = TcpListener::bind(("127.0.0.1", port))
                .map_err(|error| format!("port {port}: {error}"))?;
            writeln!(command_line::screen(), "open http://{}/", listener.local_addr()?)?;

            let folder = Path::new(folder).to_owned();
            let keep: Arc<Keep> = Arc::new(move |message: &str| keep_in(&folder, message));
            serve(&listener, Guard::new()?, &keep, PATIENCE)
        }
        ["send", server, message] => {
            Ok(writeln!(command_line::screen(), "{}", send(server, message)?)?)
        }
        _ => Err("usage: form-guard serve <port> <folder> | send <host:port> <message>".into()),
    }
}

/// How many messages came since the start: two of one instant have two names.
static MESSAGES: AtomicU64 = AtomicU64::new(0);

/// Writes the message in a file of its own, called by its time, that nobody else on the machine reads. Its text may be anything: it is
/// never a name.
fn keep_in(folder: &Path, message: &str) -> io::Result<()> {
    let named =
        |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", folder.display()));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(io::Error::other)?;
    let number = MESSAGES.fetch_add(1, Ordering::Relaxed);
    let name = format!("{}-{:09}-{number}.txt", now.as_secs(), now.subsec_nanos());
    let unfinished = folder.join(format!("{name}.unfinished"));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&unfinished).map_err(named)?;
    let written = file.write_all(message.as_bytes()).and_then(|()| file.sync_all());
    written.and_then(|()| held_file::rename(&unfinished, folder.join(name))).map_err(|error| {
        fs::remove_file(&unfinished).ok(); // a full disk needs no half of a message
        named(error)
    })
}

#[cfg(test)]
mod tests;
