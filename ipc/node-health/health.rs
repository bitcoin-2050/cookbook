//! How a Bitcoin node is, and a page that says it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bitcoin2050_ipc::node_client::{NodeConnection, RpcClient};
use serde_json::{Value, json};

use crate::counted::counted;

/// How long the node may take to answer: one that is frozen closes nothing.
const PATIENCE: Duration = Duration::from_secs(10);
/// A block takes ten minutes, and more than two hours once in three years.
pub const LONGEST_TIME_WITHOUT_A_BLOCK: Duration = Duration::from_secs(2 * 3600);
const LARGEST_REQUEST_BYTES: u64 = 64 * 1024;
/// Visitors are programs of this machine, which say at once what they want: a line that says nothing for longer keeps nobody waiting.
const TIME_TO_ASK: Duration = Duration::from_secs(2);
/// A thread for each. Whoever watches your machines is one visitor a minute.
const MOST_VISITORS: usize = 100;
const PAUSE_BEFORE_LOOKING_AGAIN: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Health {
    pub height: u64,
    /// Since the time that its miner wrote in the last block.
    pub block_age: Duration,
    pub is_catching_up: bool,
    pub peers: u64,
    pub waiting_transactions: u64,
}

impl Health {
    /// What is worth waking somebody up for.
    pub fn check(&self) -> Result<(), String> {
        if self.is_catching_up {
            return Err(format!("the node is catching up, at height {}", self.height));
        }
        if self.peers == 0 {
            return Err("the node is alone: no peer".to_owned());
        }
        if self.block_age > LONGEST_TIME_WITHOUT_A_BLOCK {
            return Err(format!("no block for {} minutes", self.block_age.as_secs() / 60));
        }
        Ok(())
    }
}

/// Asks the node now, on a connection of its own: what is shown is never old.
pub fn look(socket: &Path) -> Result<Health, Box<dyn Error>> {
    let node = NodeConnection::connect_within(socket, "node-health", PATIENCE)
        .map_err(|error| format!("the node does not answer: {error}"))?;
    ask(&node.make_rpc()?)
}

pub fn ask(node: &RpcClient) -> Result<Health, Box<dyn Error>> {
    let chain = command(node, "getblockchaininfo")?;
    let network = command(node, "getnetworkinfo")?;
    let mempool = command(node, "getmempoolinfo")?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
    Ok(Health {
        height: number(&chain, "blocks")?,
        block_age: now.saturating_sub(Duration::from_secs(number(&chain, "time")?)),
        is_catching_up: chain["initialblockdownload"].as_bool().unwrap_or(false),
        peers: number(&network, "connections")?,
        waiting_transactions: number(&mempool, "size")?,
    })
}

fn command(node: &RpcClient, name: &str) -> Result<Value, Box<dyn Error>> {
    let request = json!({"jsonrpc": "2.0", "id": 1, "method": name, "params": []});
    let mut answer: Value = serde_json::from_str(&node.execute(&request.to_string(), "/", "")?)?;
    match answer["error"]["message"].as_str() {
        Some(reason) => Err(format!("the node refuses {name}: {reason}").into()),
        None => Ok(answer["result"].take()),
    }
}

fn number(answer: &Value, name: &str) -> Result<u64, String> {
    answer[name].as_u64().ok_or_else(|| format!("the node gave no {name}"))
}

/// Answers for ever, a thread for each visitor: a node that is slow holds one of them, and not all.
pub fn serve(listener: &TcpListener, socket: &Path) -> ! {
    let visitors = Arc::new(AtomicUsize::new(0));
    loop {
        // The next ones wait at the door, in their order. Hung up on, whoever watches the node would think that it is dead.
        while visitors.load(Ordering::Relaxed) >= MOST_VISITORS {
            thread::sleep(PAUSE_BEFORE_LOOKING_AGAIN);
        }
        let Ok((visitor, _address)) = listener.accept() else {
            thread::sleep(PAUSE_BEFORE_LOOKING_AGAIN);
            continue;
        };
        visitors.fetch_add(1, Ordering::Relaxed);
        let (socket, visitors) = (socket.to_owned(), Arc::clone(&visitors));
        thread::spawn(move || {
            let _ = answer(&visitor, &socket); // an error is a visitor who left
            visitors.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

fn answer(mut visitor: &TcpStream, socket: &Path) -> io::Result<()> {
    visitor.set_write_timeout(Some(PATIENCE))?;
    let mut connection = Until { connection: visitor, end: Instant::now() + TIME_TO_ASK };
    let mut request = BufReader::new(connection.by_ref().take(LARGEST_REQUEST_BYTES));
    let mut first_line = String::new();
    request.read_line(&mut first_line)?;
    let (status, kind, body) = match first_line.split(' ').nth(1) {
        Some("/health") => match look(socket).map_err(|error| error.to_string()) {
            Ok(health) => match health.check() {
                Ok(()) => ("200 OK", "text/plain", "the node is well\n".to_owned()),
                Err(trouble) => unwell(&trouble),
            },
            Err(trouble) => unwell(&trouble),
        },
        Some("/") => ("200 OK", "text/html", page(&look(socket))),
        _ => ("404 Not Found", "text/plain", "there is / and /health\n".to_owned()),
    };
    write!(visitor, "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\n")?;
    write!(visitor, "Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
    // What is left of the request is read, however long it is. Closed on it, the connection would be cut, and the visitor would lose
    // the answer.
    visitor.shutdown(Shutdown::Write)?;
    connection.end = Instant::now() + TIME_TO_ASK;
    io::copy(&mut connection, &mut io::sink())?;
    Ok(())
}

fn unwell(trouble: &str) -> (&'static str, &'static str, String) {
    ("503 Service Unavailable", "text/plain", format!("{trouble}\n"))
}

/// The page asks again by itself.
fn page(looked: &Result<Health, Box<dyn Error>>) -> String {
    let lines = match looked {
        Ok(health) => format!(
            "<h1>{}</h1><p>Height {}, {} ago<p>{}<p>{} {wait}",
            health.check().err().unwrap_or_else(|| "The node is well".to_owned()),
            health.height,
            counted(health.block_age.as_secs() / 60, "minute"),
            counted(health.peers, "peer"),
            counted(health.waiting_transactions, "transaction"),
            wait = if health.waiting_transactions == 1 { "waits" } else { "wait" },
        ),
        Err(error) => format!("<h1>{}</h1>", as_text(&error.to_string())),
    };
    format!("<!doctype html><meta http-equiv=refresh content=10><title>Node</title>{lines}\n")
}

/// Words that come from elsewhere are shown, and do nothing.
fn as_text(words: &str) -> String {
    words.replace('&', "&amp;").replace('<', "&lt;")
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
