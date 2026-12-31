use std::net::SocketAddr;
use std::sync::mpsc::{Receiver, channel};
use std::thread::JoinHandle;

use bitcoin2050_p2p::command::CommandName;
use bitcoin2050_p2p::connection::ConnectionError;
use bitcoin2050_p2p::message::{MessageFrame, NetworkMessage, PingNonce};
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::transport::TransportKind;
use bitcoin2050_primitives::{Block, hex};

use super::*;
use crate::relay::Way;
use next_call::next_call;

#[path = "../shared/next_call.rs"]
mod next_call;

fn settings() -> ConnectionSettings {
    ConnectionSettings::new(Network::Regtest, PATIENCE)
}

type Heard = (Way, String);

/// A caller and a node, with the program between them. What it saw comes out as it goes.
struct Table {
    caller: PeerConnection,
    node: PeerConnection,
    seen: Receiver<Heard>,
    ended: JoinHandle<Result<(), ConnectionError>>,
}

/// The first message goes through, since the node is called only then.
fn sit_down(kind: TransportKind) -> Table {
    let [door, node_door] = [0, 1].map(|_| TcpListener::bind("127.0.0.1:0").unwrap());
    let (address, node_address) = (door.local_addr().unwrap(), node_door.local_addr().unwrap());
    let (sender, seen) = channel();
    let ended = thread::spawn(move || {
        let caller = PeerConnection::accept(&door, &settings())?;
        pass_on(caller, node_address, &settings(), |way, said| {
            // The test may be over.
            let _ = sender.send((way, said.command().to_string()));
        })
    });
    let mut caller = PeerConnection::connect(address, &settings(), kind).unwrap();
    // In the older protocol, a call starts with this one.
    let me = bitcoin2050_p2p::message::UserAgent::new(b"/caller:1/".to_vec()).unwrap();
    let hello = bitcoin2050_p2p::session::LocalNode::client(me).version_message(address).unwrap();
    caller.send(&NetworkMessage::Version(hello.clone())).unwrap();
    let node = thread::spawn(move || {
        let mut node = next_call(node_door, settings());
        assert_eq!(node.receive().unwrap(), NetworkMessage::Version(hello));
        node
    });
    caller.flush().unwrap();
    let node = node.join().unwrap();
    assert_eq!(seen.recv().unwrap(), (Way::ToTheNode, "version".to_owned()));
    Table { caller, node, seen, ended }
}

#[test]
fn passing_both_sides_hear_each_other_and_everything_is_seen() {
    let mut table = sit_down(TransportKind::V2Encrypted);
    table.caller.send(&NetworkMessage::Ping(PingNonce(7))).unwrap();
    assert_eq!(table.node.receive().unwrap(), NetworkMessage::Ping(PingNonce(7)));
    table.node.send(&NetworkMessage::Pong(PingNonce(7))).unwrap();
    assert_eq!(table.caller.receive().unwrap(), NetworkMessage::Pong(PingNonce(7)));
    assert_eq!(table.seen.recv().unwrap(), (Way::ToTheNode, "ping".to_owned()));
    assert_eq!(table.seen.recv().unwrap(), (Way::ToTheCaller, "pong".to_owned()));
}

#[test]
fn breaking_a_node_that_is_not_there_ends_the_call_with_the_reason() {
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = door.local_addr().unwrap();
    let ended = thread::spawn(move || {
        let caller = PeerConnection::accept(&door, &settings()).unwrap();
        let nobody = SocketAddr::from(([127, 0, 0, 1], 1));
        pass_on(caller, nobody, &settings(), |_, _| {}).unwrap_err()
    });
    let mut caller =
        PeerConnection::connect(address, &settings(), TransportKind::V2Encrypted).unwrap();
    caller.send(&NetworkMessage::Verack).unwrap();
    caller.flush().unwrap();
    let refused = std::io::ErrorKind::ConnectionRefused;
    let error = ended.join().unwrap();
    assert!(matches!(error, ConnectionError::Socket { kind, .. } if kind == refused), "{error}");
}

#[test]
fn neutral_the_node_hears_the_protocol_that_the_caller_speaks() {
    for kind in [TransportKind::V1Plaintext, TransportKind::V2Encrypted] {
        assert_eq!(sit_down(kind).node.transport_kind(), kind);
    }
}

/// A node that knows the older protocol alone hangs up on the first bytes of the other one. A wallet calls it again in the older one, and so do
/// we: with us in between, the call goes on as it would without us.
#[test]
fn neutral_a_node_of_the_older_protocol_is_reached_too() {
    let [door, node_door] = [0, 1].map(|_| TcpListener::bind("127.0.0.1:0").unwrap());
    let (address, node_address) = (door.local_addr().unwrap(), node_door.local_addr().unwrap());
    thread::spawn(move || {
        let caller = PeerConnection::accept(&door, &settings()).unwrap();
        pass_on(caller, node_address, &settings(), |_, _| {})
    });
    let node = thread::spawn(move || {
        let (mut encrypted, _) = node_door.accept().unwrap();
        std::io::Read::read_exact(&mut encrypted, &mut [0; 24]).unwrap();
        drop(encrypted);
        let mut node = next_call(node_door, settings());
        assert!(matches!(node.receive().unwrap(), NetworkMessage::Version(_)));
        node.send(&NetworkMessage::Verack).unwrap();
        node.transport_kind()
    });
    let kind = TransportKind::V2Encrypted;
    let mut caller = PeerConnection::connect(address, &settings(), kind).unwrap();
    let me = bitcoin2050_p2p::message::UserAgent::new(b"/caller:1/".to_vec()).unwrap();
    let hello = bitcoin2050_p2p::session::LocalNode::client(me).version_message(address).unwrap();
    caller.send(&NetworkMessage::Version(hello)).unwrap();
    assert_eq!(caller.receive(), Ok(NetworkMessage::Verack));
    assert_eq!(node.join().unwrap(), TransportKind::V1Plaintext);
}

#[test]
fn inverse_when_one_side_leaves_the_other_is_let_go() {
    let mut table = sit_down(TransportKind::V2Encrypted);
    table.node.shutdown().unwrap();
    assert!(table.caller.receive().is_err());
    table.ended.join().unwrap().unwrap();
}

/// A message takes several turns to arrive when it is large, and unknown ones go through too.
#[test]
fn derived_a_large_message_arrives_as_it_was_sent() {
    let mut table = sit_down(TransportKind::V2Encrypted);
    let payload: Vec<u8> = (0..=255).cycle().take(3_900_000).collect();
    let command = CommandName::from_text("my-own").unwrap();
    let message = NetworkMessage::Unknown(MessageFrame { command, payload });
    let sent = message.clone();
    let mut caller = table.caller;
    let sending = thread::spawn(move || {
        caller.send(&sent).unwrap();
        caller
    });
    assert!(table.node.receive().unwrap() == message);
    let _caller = sending.join().unwrap();
    assert_eq!(line_for(Way::ToTheNode, &message), "-> my-own: 3900000 bytes");
}

/// What one side says before it hangs up reaches the other.
#[test]
fn derived_the_last_words_of_the_caller_reach_the_node() {
    let mut table = sit_down(TransportKind::V2Encrypted);
    for number in 0..500 {
        table.caller.send(&NetworkMessage::Ping(PingNonce(number))).unwrap();
    }
    table.caller.shutdown().unwrap();
    for number in 0..500 {
        assert_eq!(table.node.receive().unwrap(), NetworkMessage::Ping(PingNonce(number)));
    }
    assert_eq!(table.node.receive().unwrap_err(), ConnectionError::PeerClosed);
}

#[test]
fn neutral_only_this_computer_may_call_unless_more_is_asked() {
    let refusal = run("0.0.0.0:0", "127.0.0.1:1", "regtest", None).unwrap_err();
    assert!(refusal.starts_with("0.0.0.0:0: other computers could call here"), "{refusal}");
}

/// The first block of a network has one transaction, and `1 transactions` was shown.
#[test]
fn derived_one_transaction_is_shown_as_one() {
    let blocks = include_str!("../../sample/blocks.hex");
    let first = hex::decode(blocks.lines().next().unwrap()).unwrap();
    let block = Block::decode_exact(&first).unwrap();
    let line = format!("<- block: {}, 1 transaction", block.block_hash());
    assert_eq!(line_for(Way::ToTheCaller, &NetworkMessage::Block(Box::new(block))), line);
}
