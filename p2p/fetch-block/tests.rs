use std::net::{SocketAddr, TcpListener};
use std::sync::mpsc::channel;
use std::thread::JoinHandle;

use bitcoin2050_p2p::connection::ConnectionSettings;
use bitcoin2050_p2p::message::{NetworkMessage, UserAgent};
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::{LocalNode, answer_routine_message, complete_handshake};
use bitcoin2050_p2p::v2_transport::Role;
use bitcoin2050_primitives::{BlockHash, hex};

use super::*;
use next_call::next_call;

#[path = "../shared/next_call.rs"]
mod next_call;

/// The call and the greetings are in it too, and the thread of the node that answers them may begin late on a busy computer.
const TIME_TO_SAY_NOTHING: Duration = Duration::from_secs(2);

/// `localhost` leads to `::1` first, and a node that listens on `127.0.0.1` alone was said to refuse the connection.
#[test]
fn breaking_a_name_with_two_addresses_leads_to_the_one_that_listens() {
    use std::net::ToSocketAddrs;

    let addresses: Vec<SocketAddr> = ("localhost", 0).to_socket_addrs().unwrap().collect();
    for address in addresses {
        // A system without IPv6 has the name, and nobody can listen there.
        let Ok(listener) = TcpListener::bind(address) else { continue };
        let listening = listener.local_addr().unwrap();
        assert_eq!(node_at(&format!("localhost:{}", listening.port())), Ok(listening));
    }
    assert!(node_at("localhost").unwrap_err().contains("give an address and a port"));
}

fn block_at(height: usize) -> Block {
    let line = include_str!("../../sample/blocks.hex").lines().nth(height).unwrap();
    Block::decode_exact(&hex::decode(line).unwrap()).unwrap()
}

/// A node that answers `answer` to every request, or nothing.
fn node_that_has(answer: Option<Block>) -> (SocketAddr, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (says, is_there) = channel();
    let node = std::thread::spawn(move || {
        says.send(()).unwrap();
        let settings = ConnectionSettings::new(Network::Regtest, PATIENCE);
        let mut caller = next_call(listener, settings);
        let me = LocalNode::client(UserAgent::new(b"/node:1.0/".to_vec()).unwrap());
        complete_handshake(&mut caller, &me, Role::Responder, PATIENCE).unwrap();
        while let Ok(message) = caller.receive() {
            match (message, &answer) {
                (NetworkMessage::GetData(_), Some(block)) => {
                    caller.send(&NetworkMessage::Block(Box::new(block.clone()))).unwrap();
                }
                (NetworkMessage::GetData(_), None) => {}
                (other, _) => {
                    answer_routine_message(&mut caller, other).unwrap();
                }
            }
        }
    });
    is_there.recv().unwrap();
    (address, node)
}

fn ask(answer: Option<Block>, hash: BlockHash, patience: Duration) -> Result<Block, String> {
    let (address, node) = node_that_has(answer);
    let block = block_from(address, Network::Regtest, hash, patience);
    let block = block.map_err(|error| error.to_string());
    node.join().unwrap();
    block
}

#[test]
fn passing_the_block_asked_for_is_given() {
    let block = block_at(113);
    assert_eq!(ask(Some(block.clone()), block.block_hash(), PATIENCE), Ok(block));
}

#[test]
fn breaking_another_block_and_silence_are_errors() {
    let wanted = block_at(113).block_hash();
    let error = ask(Some(block_at(50)), wanted, PATIENCE).unwrap_err();
    assert!(error.starts_with(&format!("expected block {wanted}")), "{error}");
    let error = ask(None, wanted, TIME_TO_SAY_NOTHING).unwrap_err();
    assert_eq!(error, "the block did not come in time: the peer may not have it");
}

#[test]
fn neutral_the_first_block_is_a_block_like_another() {
    let first = block_at(0);
    assert_eq!(ask(Some(first.clone()), first.block_hash(), PATIENCE), Ok(first));
}

#[test]
fn inverse_the_hash_of_the_block_given_is_the_one_asked_for() {
    let hash = block_at(80).block_hash();
    assert_eq!(ask(Some(block_at(80)), hash, PATIENCE).unwrap().block_hash(), hash);
}

/// The hash alone does not cover the witnesses: the coinbase does, and they are checked too.
#[test]
fn derived_a_block_whose_witness_was_changed_is_refused() {
    let mut block = block_at(113);
    let hash = block.block_hash();
    block.transactions[0].inputs[0].witness.edit(|items| items[0][0] ^= 1);
    assert_eq!(block.block_hash(), hash);
    assert!(ask(Some(block), hash, PATIENCE).is_err());
}

#[test]
fn breaking_a_command_with_a_mistake_says_which() {
    let hash = "00".repeat(32);
    let refusal = |address, network, hash| run(address, network, hash).unwrap_err();
    let networks = "main: a network is mainnet, testnet4, signet or regtest";
    assert_eq!(refusal("127.0.0.1:1", "main", &hash), networks);
    assert!(refusal("127.0.0.1", "regtest", &hash).starts_with("127.0.0.1: "));
    assert!(refusal("127.0.0.1:1", "regtest", "abc").starts_with("abc: "));
    let closed = refusal("localhost:1", "regtest", &hash);
    assert!(closed.starts_with("localhost:1: the connection could not be opened"), "{closed}");
}
