//! A shop, its server, and a thief who hears every message. The connections are true ones, on this machine.

use std::error::Error;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::server::{Inbox, Receiver, serve};
use crate::webhooks::{Headers, ID_HEADER, SIGNATURE_HEADER, Secrets, TIME_HEADER, new_secret};

const ONE_DAY_SECONDS: u64 = 24 * 60 * 60;

/// What the server answers to each message, a line for each.
pub fn play() -> Result<Vec<String>, Box<dyn Error>> {
    let folder = std::env::temp_dir().join(format!("signed-webhooks-{:016x}", getrandom::u64()?));
    let told = play_in(&folder);
    fs::remove_dir_all(&folder)?;
    told
}

fn play_in(folder: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let secret = new_secret()?;
    let receiver = Receiver { secrets: Secrets::from_text(&secret)?, inbox: Inbox::open(folder)? };
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    thread::spawn(move || serve(&listener, &Arc::new(receiver), |_| ()));

    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let shop = Secrets::from_text(&secret)?;
    let thief = Secrets::from_text(&new_secret()?)?;
    let paid = br#"{"order": 41, "paid": true}"#;
    let changed = br#"{"order": 42, "paid": true}"#;
    let recorded = shop.sign("msg_1", paid, now);
    let yesterday = shop.sign("msg_0", paid, now - ONE_DAY_SECONDS);
    let new_date = Headers { time: now.to_string(), ..yesterday.clone() };

    let mut told = Vec::new();
    for (what, headers, body) in [
        ("the shop: order 41 is paid", &recorded, paid),
        ("the thief sends it again", &recorded, paid),
        ("the thief writes 42 in it", &recorded, changed),
        ("the thief has another secret", &thief.sign("msg_2", changed, now), changed),
        ("the thief kept one of yesterday", &yesterday, paid),
        ("the thief gives it a new date", &new_date, paid),
        ("the shop: order 42 is paid", &shop.sign("msg_3", changed, now), changed),
    ] {
        told.push(format!("{what:<34}{}", send(address, headers, body)?));
    }
    Ok(told)
}

/// Sends a message as any web client does, and gives back the first line of the answer.
fn send(address: SocketAddr, headers: &Headers, body: &[u8]) -> io::Result<String> {
    let mut server = TcpStream::connect(address)?;
    let Headers { id, time, signature } = headers;
    let request = format!(
        "POST / HTTP/1.1\r\nHost: {address}\r\nContent-Length: {}\r\n{ID_HEADER}: {id}\r\n\
         {TIME_HEADER}: {time}\r\n{SIGNATURE_HEADER}: {signature}\r\n\r\n",
        body.len()
    );
    server.write_all(&[request.as_bytes(), body].concat())?;
    let mut answer = String::new();
    BufReader::new(server).read_line(&mut answer)?;
    Ok(answer.trim_end().trim_start_matches("HTTP/1.1 ").to_owned())
}
