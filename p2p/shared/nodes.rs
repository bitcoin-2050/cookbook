//! What the programs of this page read from their command line, and how they print.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::Display;
use std::io::{self, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

/// The words after the name of the program. One that is no text is shown as it can be, and refused by whoever reads it.
pub fn words_of_the_command() -> Vec<String> {
    let words = std::env::args_os().skip(1);
    words.map(|word| word.to_string_lossy().into_owned()).collect()
}

/// How long one of the addresses of a name has to answer, before the next one is tried.
const TIME_TO_ANSWER: Duration = Duration::from_secs(5);

/// `127.0.0.1:8333`, or a name: `my-node.example:8333`. A name may have several addresses, as `localhost` has `::1` and `127.0.0.1`: this gives the first
/// one where somebody listens now. Ask again at each call, since the node may have moved.
pub fn node_at(address: &str) -> Result<SocketAddr, String> {
    let found = addresses_of(address)?;
    if let [only] = found[..] {
        return Ok(only); // the call itself says whether it answers
    }
    let listens = |one: &&SocketAddr| TcpStream::connect_timeout(one, TIME_TO_ANSWER).is_ok();
    Ok(*found.iter().find(listens).unwrap_or(&found[0]))
}

/// Refuses a mistake in the address when a program starts. It calls nobody: the node may be off for now.
pub fn check_the_address(address: &str) -> Result<(), String> {
    addresses_of(address).map(drop)
}

fn addresses_of(address: &str) -> Result<Vec<SocketAddr>, String> {
    let found = address.to_socket_addrs().map_err(|error| {
        format!("{address}: {error}; give an address and a port, as in 127.0.0.1:8333")
    })?;
    let found: Vec<SocketAddr> = found.collect();
    if found.is_empty() { Err(format!("{address}: no computer has this name")) } else { Ok(found) }
}

/// `1 header`, `2 headers`.
pub fn counted(count: u32, what: &str) -> String {
    if count == 1 { format!("1 {what}") } else { format!("{count} {what}s") }
}

/// Prints a line. Whoever reads us, `head` for example, may have left: the work goes on, and so does the verdict, that is in the code. A disk that is full
/// ends the program with an error.
pub fn print(line: impl Display) {
    stop_if_lost(write_line(&line));
}

/// Prints a line of a list that is long, or that never ends. Whoever reads us, `head` for example, may have enough: that is the end, and not a failure.
pub fn show(line: impl Display) {
    match write_line(&line) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => std::process::exit(0),
        written => stop_if_lost(written),
    }
}

/// A line of the journal of a service. Nobody may be there to read it, and its disk may be full: the service goes on.
pub fn note(line: impl Display) {
    match write_line(&line) {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            tell(format_args!("this line could not be written: {error}"));
        }
        _ => {}
    }
}

fn stop_if_lost(written: io::Result<()>) {
    match written {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
            tell(format_args!("this line could not be written: {error}"));
            std::process::exit(1);
        }
        _ => {}
    }
}

fn write_line(line: &impl Display) -> io::Result<()> {
    writeln!(io::stdout(), "{line}")
}

/// Says what went wrong, in words.
pub fn tell(error: impl Display) {
    // In one piece: two programs that write to the same screen do not mix their lines.
    io::stderr().write_all(format!("{error}\n").as_bytes()).ok(); // nobody may be reading
}

/// Says what went wrong, and gives the code that tells a script about it. What answers `--help` is no failure, and goes where `less` and `grep`
/// read.
pub fn end_with(error: impl Display) -> std::process::ExitCode {
    if std::env::args_os().nth(1).is_some_and(|word| word == "--help" || word == "-h") {
        io::stdout().write_all(format!("{error}\n").as_bytes()).ok(); // whoever asked may have left
        return std::process::ExitCode::SUCCESS;
    }
    tell(error);
    std::process::ExitCode::FAILURE
}
