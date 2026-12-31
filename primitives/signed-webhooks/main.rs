//! Signs the messages that your server sends to others, and refuses those that somebody else made up, changed or sends again.
//!
//! `signed-webhooks attacks` shows a thief at work. `signed-webhooks new-secret <file>` draws the secret to share.
//! `signed-webhooks receive <secret> <folder> <address>` is a small web server, and `signed-webhooks sign <secret> <message>` gives the
//! headers to send with a message. `signed-webhooks github` and `stripe` check the messages of these two.

use std::error::Error;
use std::fs;
use std::io::Write;
use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{SystemTime, SystemTimeError, UNIX_EPOCH};

use bitcoin2050_primitives::hex;

mod attacks;
#[path = "../shared/command.rs"]
mod command;
#[path = "../../zstd/shared/held_file.rs"]
mod held_file;
mod server;
mod services;
mod webhooks;
use command::{read_secret_text, write_new};
use server::{Inbox, Receiver, serve};
use services::{is_from_github, is_from_stripe};
use webhooks::{Headers, ID_HEADER, SIGNATURE_HEADER, Secrets, TIME_HEADER, new_secret};

fn main() -> ExitCode {
    command::run(|words| {
        let said = match words {
            ["attacks"] => attacks::play()?.join("\n"),
            ["new-secret", file] => {
                write_new(file, &format!("{}\n", new_secret()?))?;
                format!("{file}: keep it here, and give it to the other side")
            }
            ["sign", secrets, message] => sign(&read_secrets(secrets)?, &read_message(message)?)?,
            ["github", secret, signature, message] => {
                let (secret, body) = (secret_text(secret)?, read_message(message)?);
                verdict(is_from_github(&secret, signature, &body))?
            }
            ["stripe", secret, signature, message] => {
                let (secret, body) = (secret_text(secret)?, read_message(message)?);
                verdict(is_from_stripe(&secret, signature, &body, now()?))?
            }
            ["receive", secrets, folder, address] => {
                let listener = TcpListener::bind(private(address)?)
                    .map_err(|error| format!("{address}: {error}"))?;
                let inbox = Inbox::open(Path::new(folder))?;
                let receiver = Receiver { secrets: read_secrets(secrets)?, inbox };
                writeln!(command::screen(), "send messages to http://{}/", listener.local_addr()?)?;
                serve(&listener, &Arc::new(receiver), |answer| {
                    let _ = writeln!(command::screen(), "{answer}"); // a closed screen stops no server
                })
            }
            _ => {
                return Err("usage: signed-webhooks attacks | new-secret <file> \
                            | sign <secret> <message> | receive <secret> <folder> <address> \
                            | github <secret> <x-hub-signature-256> <message> \
                            | stripe <secret> <stripe-signature> <message>"
                    .into());
            }
        };
        writeln!(command::screen(), "{said}")?;
        Ok(ExitCode::SUCCESS)
    })
}

/// This server speaks without encryption: only a program of this machine may call it, the web server that has the certificate.
fn private(address: &str) -> Result<SocketAddr, String> {
    let read: SocketAddr =
        address.parse().map_err(|_| format!("{address}: give 127.0.0.1:8080"))?;
    if read.ip().is_loopback() {
        return Ok(read);
    }
    Err(format!(
        "{address}: anybody on the way would read the messages. Stay on 127.0.0.1, behind Nginx or Caddy"
    ))
}

fn read_message(file: &str) -> Result<Vec<u8>, String> {
    fs::read(file).map_err(|error| format!("{file}: {error}"))
}

/// Without the end of the line that an editor adds: it is not a part of the secret.
fn secret_text(file: &str) -> Result<String, String> {
    let text = read_secret_text(file)?;
    let secret = text.trim_end();
    if secret.is_empty() {
        return Err(format!("{file}: the secret is empty"));
    }
    Ok(secret.to_owned())
}

fn verdict(is_right: bool) -> Result<String, String> {
    let refused = "refused: this message is not from them, or not of now".to_owned();
    if is_right { Ok("this message is theirs".to_owned()) } else { Err(refused) }
}

fn now() -> Result<u64, SystemTimeError> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

fn read_secrets(file: &str) -> Result<Secrets, String> {
    let text = read_secret_text(file)?;
    Secrets::from_text(&text).map_err(|error| format!("{file}: {error}"))
}

fn sign(secrets: &Secrets, body: &[u8]) -> Result<String, Box<dyn Error>> {
    let mut number = [0; 16];
    getrandom::fill(&mut number)?;
    let id = format!("msg_{}", hex::encode(&number));
    let Headers { id, time, signature } = secrets.sign(&id, body, now()?);
    Ok(format!("{ID_HEADER}: {id}\n{TIME_HEADER}: {time}\n{SIGNATURE_HEADER}: {signature}"))
}

#[cfg(test)]
mod tests;
