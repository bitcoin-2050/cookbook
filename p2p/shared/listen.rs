//! Opens a port for this computer alone, unless more was asked.

use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener, ToSocketAddrs};

/// What to add to the command to let other computers in.
pub const FROM_ANYWHERE: &str = "--from-anywhere";

/// Listens on `address`. One that other computers reach needs the option: these programs answer whoever calls.
pub fn listen(address: &str, option: Option<&str>) -> Result<TcpListener, String> {
    let in_address = |reason: &dyn std::fmt::Display| format!("{address}: {reason}");
    if let Some(unknown) = option.filter(|option| *option != FROM_ANYWHERE) {
        return Err(format!("{unknown}: the only option is {FROM_ANYWHERE}"));
    }
    let found = address.to_socket_addrs().map_err(|error| match error.kind() {
        ErrorKind::InvalidInput => in_address(&"give an address and a port, as in 127.0.0.1:7100"),
        _ => in_address(&error),
    });
    let found: Vec<SocketAddr> = found?.collect();
    let is_for_us_alone = found.iter().all(|address| address.ip().is_loopback());
    if !is_for_us_alone && option.is_none() {
        return Err(in_address(&format!(
            "other computers could call here: listen on 127.0.0.1, or add {FROM_ANYWHERE}"
        )));
    }
    TcpListener::bind(found.as_slice()).map_err(|error| in_address(&error))
}
