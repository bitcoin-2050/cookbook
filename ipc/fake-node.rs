//! For the tests: a node on the other end of a pair of sockets. Its template is block 113 of the sample without its
//! coinbase, and it judges by itself what the miner sends.

#![allow(dead_code, clippy::pedantic, reason = "the tests of each recipe use a part of it")]

use std::collections::VecDeque;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};
use std::thread;

use bitcoin2050_consensus::Network;
use bitcoin2050_ipc::node_client::{ConnectStyle, NodeConnection};
use bitcoin2050_ipc::rpc::ExceptionInfo;
use bitcoin2050_ipc::rpc::server::{
    Capability, IncomingCall, ServerSettings, method_not_implemented, serve_connection,
};
use bitcoin2050_ipc::schema::common::block_ref;
use bitcoin2050_ipc::schema::init::{CONSTRUCT, INIT, MAKE_MINING, MAKE_RPC, construct_struct};
use bitcoin2050_ipc::schema::mining::{
    BLOCK_TEMPLATE, CREATE_NEW_BLOCK, DESTROY, GET_BLOCK_HEADER, GET_COINBASE_MERKLE_PATH,
    GET_COINBASE_TX, GET_TX_FEES, IS_INITIAL_BLOCK_DOWNLOAD, IS_TEST_CHAIN, MINING,
    SUBMIT_SOLUTION, WAIT_NEXT, WAIT_TIP_CHANGED, coinbase_tx, create_new_block_params,
    submit_solution_params,
};
use bitcoin2050_ipc::schema::rpc_interface::{RPC, execute_rpc_params};
use bitcoin2050_ipc::schema::{InterfaceId, pointer_result, verdict_results};
use bitcoin2050_ipc::wire::{PointerField, StructSize, WireError};
use bitcoin2050_primitives::{
    Block, Hash256, MerkleRoot, Transaction, TransactionEncoding, TransactionOutput, hex,
};
use bitcoin2050_validation::check::{BlockPlace, check_block_at};

/// Of a block with payments, in the sample.
const HEIGHT: u32 = 113;

/// What the node wants in the coinbase.
pub(crate) struct Coinbase {
    prefix: Vec<u8>,
    witness: Vec<u8>,
    pub(crate) reward_sats: i64,
    pub(crate) required_outputs: Vec<Vec<u8>>,
    sequence: u32,
    version: u32,
    lock_time: u32,
}

/// Its answers, for a test to change, and the blocks that it took.
pub(crate) struct FakeNode {
    pub(crate) header: Vec<u8>,
    pub(crate) coinbase: Coinbase,
    pub(crate) path: Vec<Vec<u8>>,
    pub(crate) fees: Vec<i64>,
    pub(crate) has_template: bool,
    pub(crate) is_test_chain: bool,
    /// Its last block is old. It then makes whoever asks for a block wait, unless they ask not to.
    pub(crate) is_catching_up: bool,
    /// For each `waitNext`: whether it gives a template.
    pub(crate) waits: VecDeque<bool>,
    /// The header and the fees of the templates after the first one. Those that have none here are as the first.
    pub(crate) later: Vec<(Vec<u8>, Vec<i64>)>,
    /// For each `waitTipChanged`: the height and the hash it gives.
    pub(crate) tips: VecDeque<Option<(i32, Vec<u8>)>>,
    /// For each command, by its name: the whole answer in JSON.
    pub(crate) commands: Vec<(&'static str, String)>,
    /// The commands received, each with its address.
    pub(crate) commanded: Mutex<Vec<(String, String)>>,
    /// What it says of every good block, when it takes none.
    pub(crate) refusal: Option<&'static str>,
    transactions: Vec<Transaction>,
    pub(crate) taken: Mutex<Vec<Block>>,
    asked: Mutex<Asked>,
}

/// How many waits were answered.
#[derive(Default)]
struct Asked {
    waits: usize,
    /// Templates given after the first one.
    given: usize,
    tips: usize,
}

fn block_of_the_sample() -> Block {
    let line = include_str!("../sample/blocks.hex").lines().nth(HEIGHT as usize).unwrap();
    Block::decode_exact(&hex::decode(line).unwrap()).unwrap()
}

fn encoded(output: &TransactionOutput) -> Vec<u8> {
    let mut bytes = output.value.0.to_le_bytes().to_vec();
    bytes.push(u8::try_from(output.script_pubkey.len()).unwrap());
    bytes.extend_from_slice(&output.script_pubkey);
    bytes
}

/// The hashes beside the first transaction, from the bottom of the tree to its top.
fn path_of_the_first(transactions: &[Transaction]) -> Vec<Vec<u8>> {
    let mut level: Vec<[u8; 32]> = Vec::new();
    for transaction in transactions {
        level.push(*transaction.txid().as_hash().as_bytes());
    }
    let mut path = Vec::new();
    while level.len() > 1 {
        path.push(level[1].to_vec());
        let mut above = Vec::new();
        for pair in level.chunks(2) {
            let (left, right) = (pair[0], pair[pair.len() - 1]);
            above.push(*Hash256::double_sha256(&[left, right].concat()).as_bytes());
        }
        level = above;
    }
    path
}

impl FakeNode {
    fn on_the_sample() -> FakeNode {
        let mut block = block_of_the_sample();
        let coinbase = block.transactions.remove(0);
        let (reward, required) = coinbase.outputs.split_first().unwrap();
        block.header.merkle_root = MerkleRoot::default();
        block.header.nonce = 0;
        let mut with_coinbase = vec![coinbase.clone()];
        with_coinbase.extend_from_slice(&block.transactions);
        FakeNode {
            header: block.header.encode(),
            path: path_of_the_first(&with_coinbase),
            // The height, and nothing else.
            coinbase: Coinbase {
                prefix: coinbase.inputs[0].script_sig.clone(),
                witness: coinbase.inputs[0].witness.to_items()[0].clone(),
                reward_sats: reward.value.0,
                required_outputs: required.iter().map(encoded).collect(),
                sequence: coinbase.inputs[0].sequence,
                version: coinbase.version.cast_unsigned(),
                lock_time: coinbase.lock_time,
            },
            fees: vec![100; block.transactions.len()],
            has_template: true,
            is_test_chain: true,
            is_catching_up: false,
            waits: VecDeque::new(),
            later: Vec::new(),
            tips: VecDeque::new(),
            commands: Vec::new(),
            commanded: Mutex::default(),
            refusal: None,
            transactions: block.transactions,
            taken: Mutex::default(),
            asked: Mutex::default(),
        }
    }

    pub(crate) fn good() -> Arc<FakeNode> {
        Arc::new(FakeNode::on_the_sample())
    }

    pub(crate) fn changed(change: impl FnOnce(&mut FakeNode)) -> Arc<FakeNode> {
        let mut node = FakeNode::on_the_sample();
        change(&mut node);
        Arc::new(node)
    }

    /// The reason to refuse the block of `call`, or nothing once it is taken.
    fn judge(&self, call: &IncomingCall<'_>) -> Result<Option<&'static str>, WireError> {
        let params = call.params();
        let bytes = params.pointer(submit_solution_params::COINBASE);
        let Ok(coinbase) = Transaction::decode_exact(bytes.data_or_empty()?) else {
            return Ok(Some("the coinbase does not read"));
        };
        let mut transactions = vec![coinbase];
        transactions.extend_from_slice(&self.transactions);
        let mut block = Block { header: block_of_the_sample().header, transactions };
        block.header.version = params.get(submit_solution_params::VERSION).cast_signed();
        block.header.time = params.get(submit_solution_params::TIMESTAMP);
        block.header.nonce = params.get(submit_solution_params::NONCE);
        block.header.merkle_root = block.compute_merkle_root().root();
        let place = BlockPlace::new(Network::Regtest, HEIGHT);
        let bytes = block.encode(TransactionEncoding::WithWitness);
        if let Err(fault) = check_block_at(place, &bytes, None) {
            return Ok(Some(fault.reject_reason().unwrap_or("it does not read")));
        }
        if self.refusal.is_none() {
            self.taken.lock().unwrap().push(block);
        }
        Ok(self.refusal)
    }
}

/// A client of `node`, which is served by a thread of its own until the client leaves.
pub(crate) fn connect(node: &Arc<FakeNode>) -> NodeConnection {
    let (client_side, server_side) = UnixStream::pair().unwrap();
    let init = Arc::new(Init(Arc::clone(node)));
    thread::spawn(move || {
        serve_connection(server_side, init, ServerSettings::new("fake-node")).unwrap();
    });
    NodeConnection::over(client_side, "miner", ConnectStyle::Libmultiprocess).unwrap()
}

/// Takes so many callers at this door, one after the other.
pub(crate) fn serve_from(listener: &UnixListener, node: &Arc<FakeNode>, callers: usize) {
    for stream in listener.incoming().take(callers) {
        let init = Arc::new(Init(Arc::clone(node)));
        serve_connection(stream.unwrap(), init, ServerSettings::new("fake-node")).unwrap();
    }
}

/// Serves `node` on `socket`, from now on, to so many callers, one after the other. Then the socket disappears.
pub(crate) fn serve_on(socket: &std::path::Path, node: Arc<FakeNode>, callers: usize) {
    let listener = UnixListener::bind(socket).unwrap();
    let socket = socket.to_owned();
    thread::spawn(move || {
        serve_from(&listener, &node, callers);
        // The test may be over, and have cleaned up.
        let _ = std::fs::remove_file(socket);
    });
}

struct Init(Arc<FakeNode>);
struct Commands(Arc<FakeNode>);
struct Mining(Arc<FakeNode>);
struct Template {
    node: Arc<FakeNode>,
    /// 0 for the first one.
    number: usize,
}

fn failed(error: WireError) -> ExceptionInfo {
    ExceptionInfo::failed(error.to_string())
}

fn unknown(call: &IncomingCall<'_>) -> ExceptionInfo {
    let method = call.method();
    ExceptionInfo::unimplemented(method_not_implemented(method.interface, method.ordinal))
}

/// Answers with `object`, or with nothing in its place.
fn give(
    call: &mut IncomingCall<'_>,
    (size, field): (StructSize, PointerField),
    object: Option<Arc<dyn Capability>>,
) -> Result<(), ExceptionInfo> {
    let results = call.results();
    let root = results.init_root(size).map_err(failed)?;
    match object {
        Some(object) => results.set_capability(root, field, object).map_err(failed),
        None => Ok(()),
    }
}

fn say(call: &mut IncomingCall<'_>, answer: bool) -> Result<(), ExceptionInfo> {
    let results = call.results();
    let root = results.init_root(verdict_results::SIZE).map_err(failed)?;
    results.set(root, verdict_results::RESULT, answer).map_err(failed)
}

const RESULT: (StructSize, PointerField) = (pointer_result::SIZE, pointer_result::RESULT);

impl Capability for Init {
    fn interface(&self) -> InterfaceId {
        INIT
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        if call.method() == CONSTRUCT {
            let threads = call.thread_map();
            let place = (construct_struct::SIZE, construct_struct::THREAD_MAP);
            return give(call, place, Some(threads));
        }
        if call.method() == MAKE_MINING {
            return give(call, RESULT, Some(Arc::new(Mining(Arc::clone(&self.0)))));
        }
        if call.method() == MAKE_RPC {
            return give(call, RESULT, Some(Arc::new(Commands(Arc::clone(&self.0)))));
        }
        Err(unknown(call))
    }
}

impl Capability for Commands {
    fn interface(&self) -> InterfaceId {
        RPC
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        let params = call.params();
        let request = params.pointer(execute_rpc_params::REQUEST).text()?.to_owned();
        let address = params.pointer(execute_rpc_params::URI).text()?.to_owned();
        let named = |name: &str| request.contains(&format!("\"{name}\""));
        let answer = self.0.commands.iter().find(|(name, _)| named(name));
        let unknown = r#"{"result":null,"error":{"code":-32601,"message":"Method not found"}}"#;
        let answer = answer.map_or(unknown, |(_, answer)| answer).to_owned();
        self.0.commanded.lock().unwrap().push((address, request));
        let root = call.results().init_root(pointer_result::SIZE)?;
        Ok(call.results().set_text(root, pointer_result::RESULT, &answer)?)
    }
}

impl Mining {
    fn next_tip(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        let mut asked = self.0.asked.lock().unwrap();
        let tip = self.0.tips.get(asked.tips).cloned();
        asked.tips += 1;
        let tip = tip.ok_or_else(|| ExceptionInfo::failed("no tip is left"))?;
        let results = call.results();
        let write = || -> Result<(), WireError> {
            let root = results.init_root(pointer_result::SIZE)?;
            if let Some((height, hash)) = tip {
                let slot = results.init_struct(root, pointer_result::RESULT, block_ref::SIZE)?;
                results.set(slot, block_ref::HEIGHT, height)?;
                results.set_data(slot, block_ref::HASH, &hash)?;
            }
            Ok(())
        };
        write().map_err(failed)
    }
}

impl Capability for Mining {
    fn interface(&self) -> InterfaceId {
        MINING
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        if call.method() == WAIT_TIP_CHANGED {
            return self.next_tip(call);
        }
        if call.method() == IS_TEST_CHAIN {
            return say(call, self.0.is_test_chain);
        }
        if call.method() == IS_INITIAL_BLOCK_DOWNLOAD {
            return say(call, self.0.is_catching_up);
        }
        if call.method() != CREATE_NEW_BLOCK {
            return Err(unknown(call));
        }
        if self.0.is_catching_up && call.params().get(create_new_block_params::COOLDOWN) {
            return Err(ExceptionInfo::failed("this caller would wait for ever"));
        }
        let template = Template { node: Arc::clone(&self.0), number: 0 };
        if self.0.has_template {
            return give(call, RESULT, Some(Arc::new(template)));
        }
        give(call, RESULT, None)
    }
}

impl Template {
    fn next(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        let mut asked = self.node.asked.lock().unwrap();
        let is_better = self.node.waits.get(asked.waits).copied();
        asked.waits += 1;
        match is_better {
            Some(true) => {
                asked.given += 1;
                let next = Template { node: Arc::clone(&self.node), number: asked.given };
                give(call, RESULT, Some(Arc::new(next)))
            }
            Some(false) => give(call, RESULT, None),
            None => Err(ExceptionInfo::failed("no block is left")),
        }
    }

    fn write_answer(&self, call: &mut IncomingCall<'_>) -> Result<bool, WireError> {
        let (method, node) = (call.method(), &self.node);
        let later = self.number.checked_sub(1).and_then(|place| node.later.get(place));
        let (header, fees) =
            later.map_or((&node.header, &node.fees), |(header, fees)| (header, fees));
        if method == SUBMIT_SOLUTION {
            let reason = node.judge(call)?;
            let results = call.results();
            let root = results.init_root(verdict_results::SIZE)?;
            results.set(root, verdict_results::RESULT, reason.is_none())?;
            results.set_text(root, verdict_results::REASON, reason.unwrap_or_default())?;
            results.set_text(root, verdict_results::DEBUG, "")?;
            return Ok(true);
        }
        let results = call.results();
        let root = results.init_root(pointer_result::SIZE)?;
        if method == GET_BLOCK_HEADER {
            results.set_data(root, pointer_result::RESULT, header)?;
        } else if method == GET_TX_FEES {
            results.set_eight_byte_list(root, pointer_result::RESULT, fees)?;
        } else if method == GET_COINBASE_MERKLE_PATH {
            results.set_data_list(root, pointer_result::RESULT, &node.path)?;
        } else if method == GET_COINBASE_TX {
            let slot = results.init_struct(root, pointer_result::RESULT, coinbase_tx::SIZE)?;
            let coinbase = &node.coinbase;
            results.set(slot, coinbase_tx::VERSION, coinbase.version)?;
            results.set(slot, coinbase_tx::SEQUENCE, coinbase.sequence)?;
            results.set(slot, coinbase_tx::LOCK_TIME, coinbase.lock_time)?;
            let reward = coinbase_tx::BLOCK_REWARD_REMAINING_SATS;
            results.set(slot, reward, coinbase.reward_sats)?;
            results.set_data(slot, coinbase_tx::SCRIPT_SIG_PREFIX, &coinbase.prefix)?;
            results.set_data(slot, coinbase_tx::WITNESS, &coinbase.witness)?;
            let required = coinbase_tx::REQUIRED_OUTPUTS;
            results.set_data_list(slot, required, &coinbase.required_outputs)?;
        } else {
            return Ok(method == DESTROY);
        }
        Ok(true)
    }
}

impl Capability for Template {
    fn interface(&self) -> InterfaceId {
        BLOCK_TEMPLATE
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        if call.method() == WAIT_NEXT {
            return self.next(call);
        }
        match self.write_answer(call) {
            Ok(true) => Ok(()),
            Ok(false) => Err(unknown(call)),
            Err(error) => Err(failed(error)),
        }
    }
}
