//! For programs that send nothing in secret: they stay on this machine, unless you say otherwise.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::io::ErrorKind;
use std::net::ToSocketAddrs;

/// The word that lifts the rule, before all the others.
const OPEN: &str = "--unprotected";

/// The words of the command without this one, and whether an address may be that of another machine.
pub fn reach<'words>(words: &'words [&'words str]) -> (&'words [&'words str], Reach) {
    match words {
        [OPEN, rest @ ..] => (rest, Reach::Anywhere),
        _ => (words, Reach::ThisMachine),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    ThisMachine,
    Anywhere,
}

impl Reach {
    /// Gives the address back, once every number that it leads to is allowed.
    pub fn check(self, address: &str) -> Result<&str, String> {
        let numbers = address.to_socket_addrs().map_err(|error| match error.kind() {
            ErrorKind::InvalidInput => {
                format!("{address}: give an address and a port, as in 127.0.0.1:7100")
            }
            _ => format!("{address}: {error}"),
        })?;
        let is_here = numbers.into_iter().all(|number| number.ip().is_loopback());
        if self == Self::ThisMachine && !is_here {
            return Err(format!(
                "{address}: this goes out of the machine, for anybody to read. Take 127.0.0.1, or say {OPEN} first"
            ));
        }
        Ok(address)
    }
}
