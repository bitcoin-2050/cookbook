//! Stands between a caller and the program that they call, and passes on what each says.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bitcoin2050_p2p::connection::{ConnectionError, ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::message::NetworkMessage;

use crate::counted::counted;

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
    // The first message tells which protocol the caller speaks: the node hears the same one.
    let first = caller.receive()?;
    let mut node = PeerConnection::connect(node, settings, caller.transport_kind())?;
    see(Way::ToTheNode, &first);
    node.send(&first)?;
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
        other => format!("{} bytes", other.payload_size_bytes()),
    };
    format!("{arrow} {}: {details}", message.command())
}
