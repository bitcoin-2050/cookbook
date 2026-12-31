//! Stands between a caller and the program that they call, and passes on what each says.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bitcoin2050_p2p::connection::{ConnectionError, ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::message::NetworkMessage;
use bitcoin2050_p2p::transport::TransportKind;

/// How long to listen to one side before the other. A message waits so long at most.
const TURN: Duration = Duration::from_millis(5);
const MOST_MESSAGES_IN_A_TURN: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Way {
    ToTheNode,
    ToTheCaller,
}

/// Carries every message of one call, and shows it to `see` before it goes on. There are two connections, one with each side, and each
/// has its own keys: that is why this program reads what both encrypt.
pub fn pass_on(
    mut caller: PeerConnection,
    node: SocketAddr,
    settings: &ConnectionSettings,
    mut see: impl FnMut(Way, &NetworkMessage),
) -> Result<(), ConnectionError> {
    // The first message tells which protocol the caller speaks.
    let first = caller.receive()?;
    see(Way::ToTheNode, &first);
    let mut node = reach(node, settings, caller.transport_kind(), &first)?;
    let is_heard = |outcome: Result<(), ConnectionError>| match outcome {
        Err(ConnectionError::PeerClosed) => Ok(()), // it left first
        other => other,
    };
    loop {
        if !pass_what_comes(&mut caller, &mut node, |said| see(Way::ToTheNode, said))? {
            // What the caller said last has still to reach the node.
            return is_heard(node.shutdown());
        }
        if !pass_what_comes(&mut node, &mut caller, |said| see(Way::ToTheCaller, said))? {
            return is_heard(caller.shutdown());
        }
    }
}

/// Calls the node in the protocol of the caller, and says the first message. A node that knows the older protocol alone hangs up on the other
/// one, before it gives a key: it is called again in the older one, as any wallet does.
fn reach(
    node: SocketAddr,
    settings: &ConnectionSettings,
    kind: TransportKind,
    first: &NetworkMessage,
) -> Result<PeerConnection, ConnectionError> {
    let mut connection = PeerConnection::connect(node, settings, kind)?;
    let heard = connection.send(first).and_then(|()| connection.flush());
    match heard {
        Err(error)
            if kind == TransportKind::V2Encrypted
                && connection.session_id().is_none()
                && is_a_hang_up(&error) =>
        {
            let mut older = PeerConnection::connect(node, settings, TransportKind::V1Plaintext)?;
            older.send(first)?;
            Ok(older)
        }
        Err(error) => Err(error),
        Ok(()) => Ok(connection),
    }
}

/// Each system has its own word for it.
fn is_a_hang_up(error: &ConnectionError) -> bool {
    let words = [ErrorKind::ConnectionReset, ErrorKind::ConnectionAborted, ErrorKind::BrokenPipe];
    match error {
        ConnectionError::PeerClosed => true,
        ConnectionError::Socket { kind, .. } => words.contains(kind),
        _ => false,
    }
}

/// Whether the side that we listen to is still there.
fn pass_what_comes(
    from: &mut PeerConnection,
    to: &mut PeerConnection,
    mut see: impl FnMut(&NetworkMessage),
) -> Result<bool, ConnectionError> {
    from.set_deadline(Some(Instant::now() + TURN));
    for _ in 0..MOST_MESSAGES_IN_A_TURN {
        match from.receive() {
            Ok(message) => {
                see(&message);
                to.send(&message)?;
            }
            // Even in the middle of a message: the next turn goes on from there.
            Err(ConnectionError::DeadlinePassed) => break,
            Err(ConnectionError::PeerClosed) => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    from.set_deadline(None);
    Ok(true)
}

/// The name of a message, and what matters in the most common ones.
pub fn line_for(way: Way, message: &NetworkMessage) -> String {
    let arrow = match way {
        Way::ToTheNode => "->",
        Way::ToTheCaller => "<-",
    };
    let details = match message {
        NetworkMessage::Version(version) => {
            format!("{}, height {}", version.user_agent.to_display_text(), version.start_height)
        }
        NetworkMessage::Headers(headers) => counted(headers.headers().len(), "header"),
        NetworkMessage::Inventory(list) | NetworkMessage::GetData(list) => {
            list.entries().iter().map(|entry| entry.hash.to_string()).collect::<Vec<_>>().join(" ")
        }
        NetworkMessage::Block(block) => {
            let transactions = counted(block.transactions.len(), "transaction");
            format!("{}, {transactions}", block.block_hash())
        }
        other => counted(other.payload_size_bytes(), "byte"),
    };
    format!("{arrow} {}: {details}", message.command())
}

fn counted(count: usize, what: &str) -> String {
    if count == 1 { format!("1 {what}") } else { format!("{count} {what}s") }
}
