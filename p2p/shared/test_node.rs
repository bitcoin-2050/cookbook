//! For the tests: a node whose chain the test holds, and the blocks of the sample.

use std::error::Error;
use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_p2p::client::call_node;
use bitcoin2050_p2p::connection::{ConnectionError, ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::message::{HeadersMessage, NetworkMessage, ServiceFlags, UserAgent};
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::{LocalNode, answer_routine_message, complete_handshake};
use bitcoin2050_p2p::v2_transport::Role;
use bitcoin2050_primitives::{Block, BlockHash, hex};

const PATIENCE: Duration = Duration::from_secs(60);
const TURN: Duration = Duration::from_millis(20);

pub fn sample() -> Vec<Block> {
    let lines = include_str!("../../sample/blocks.hex").lines();
    lines.map(|line| Block::decode_exact(&hex::decode(line).unwrap()).unwrap()).collect()
}

/// The transactions of a block, after another parent.
pub fn on_another_branch(block: &Block, parent: BlockHash) -> Block {
    let mut block = block.clone();
    block.header.previous_block_hash = parent;
    block.header.time += 1;
    while bitcoin2050_p2p::proof_of_work::check_proof_of_work(&block.header, Network::Regtest)
        .is_err()
    {
        block.header.nonce += 1;
    }
    block
}

/// A node whose chain the test holds. It announces the last block alone when others come, as nodes do.
pub struct Node {
    address: SocketAddr,
    chain: Arc<Mutex<Vec<Block>>>,
}

impl Node {
    pub fn with(chain: &[Block], services: ServiceFlags) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let chain = Arc::new(Mutex::new(chain.to_vec()));
        let served = Arc::clone(&chain);
        thread::spawn(move || {
            loop {
                // How a caller leaves is no matter here.
                let _ = serve_one(&listener, &served, services);
            }
        });
        Self { address, chain }
    }

    pub fn has(&self, chain: &[Block]) {
        *self.chain.lock().unwrap() = chain.to_vec();
    }

    pub fn call(&self) -> PeerConnection {
        call(self.address)
    }
}

pub fn call(address: SocketAddr) -> PeerConnection {
    let me = LocalNode::client(UserAgent::new(b"/watcher:0.1/".to_vec()).unwrap());
    call_node(address, Network::Regtest, &me, PATIENCE).unwrap()
}

fn serve_one(
    listener: &TcpListener,
    chain: &Mutex<Vec<Block>>,
    services: ServiceFlags,
) -> Result<(), Box<dyn Error>> {
    let settings = ConnectionSettings::new(Network::Regtest, PATIENCE);
    let mut caller = PeerConnection::accept(listener, &settings)?;
    let software = UserAgent::new(b"/node:1.0/".to_vec())?;
    let me = LocalNode { services, ..LocalNode::client(software) };
    complete_handshake(&mut caller, &me, Role::Responder, PATIENCE)?;
    let mut told = chain.lock().unwrap().len();
    loop {
        let blocks = chain.lock().unwrap().clone();
        if blocks.len() > told {
            let last = blocks.last().ok_or("no block")?.header;
            caller.send(&NetworkMessage::Headers(HeadersMessage::new(vec![last])?))?;
            told = blocks.len();
        }
        caller.set_deadline(Some(Instant::now() + TURN));
        let received = caller.receive();
        caller.set_deadline(None);
        match received {
            Ok(NetworkMessage::GetHeaders(request)) => {
                let known = request.locator.hashes();
                let shared = blocks.iter().rposition(|block| known.contains(&block.block_hash()));
                let after = blocks.iter().skip(shared.map_or(0, |place| place + 1));
                let headers = HeadersMessage::new(after.map(|block| block.header).collect())?;
                caller.send(&NetworkMessage::Headers(headers))?;
            }
            Ok(NetworkMessage::GetData(request)) => {
                let wanted = BlockHash::from_hash(request.entries()[0].hash);
                if let Some(block) = blocks.iter().find(|block| block.block_hash() == wanted) {
                    caller.send(&NetworkMessage::Block(Box::new(block.clone())))?;
                }
            }
            Ok(other) => drop(answer_routine_message(&mut caller, other)?),
            Err(ConnectionError::DeadlinePassed) => {}
            Err(error) => return Err(error.into()),
        }
    }
}
