//! A Bitcoin in memory, that answers the questions of an application as a node does.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fmt::Display;
use std::mem;
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_block_template::graph::TransactionGraphError;
use bitcoin2050_block_template::script_checks::ScriptExecutionCache;
use bitcoin2050_block_template::{
    AssemblerOptions, BlockTemplate, TemplateBuilder, TemplateChain, TemplateError, TemplateRequest,
};
use bitcoin2050_consensus::{
    BlockHeight, HeaderContext, UnixTimeSeconds, check_proof_of_work, is_final_lock_time,
    median_time_past,
};
use bitcoin2050_primitives::{
    Block, BlockHash, OutPoint, SerializedAmount, Transaction, TransactionEncoding, Txid, hex,
};
use bitcoin2050_script::{SignatureVerifier, SpentOutput};
use bitcoin2050_validation::check::{TransactionRole, check_transaction};
use serde_json::{Value, json};

use crate::addresses::script_of;
use crate::in_json::{self, Detail, Place};
use crate::memory_chain::{KnownBlock, MemoryChain};
use crate::policy::{self, Limits};
use crate::waiting::Waiting;

const MOST_BLOCKS_AT_ONCE: u64 = 1_000;
const SATS_PER_BITCOIN: u64 = 100_000_000;
/// How the refusal of a block for one of its scripts begins.
const SCRIPT_FAILED: &str = "block-script-verify";
/// The first block of the network, which every node has from the start.
const FIRST_BLOCK: &str = concat!(
    "0100000000000000000000000000000000000000000000000000000000000000000000003ba3edfd7a7b12b27ac72c3e",
    "67768f617fc81bc3888a51323a9fb8aa4b1e5e4adae5494dffff7f200200000001010000000100000000000000000000",
    "00000000000000000000000000000000000000000000ffffffff4d04ffff001d0104455468652054696d65732030332f",
    "4a616e2f32303039204368616e63656c6c6f72206f6e206272696e6b206f66207365636f6e64206261696c6f75742066",
    "6f722062616e6b73ffffffff0100f2052a01000000434104678afdb0fe5548271967f1a67130b7105cd6a828e03909a6",
    "7962e0ea1f61deb649f6bc3f4cef38c4f35504e51ec112de5c384df7ba0b8d578a4c702b6bf11d5fac00000000",
);

/// The numbers that nodes give to these errors.
const MISSING_PARAMETER: i32 = -1;
pub const WRONG_TYPE: i32 = -3;
const WRONG_ADDRESS_OR_KEY: i32 = -5;
pub const WRONG_PARAMETER: i32 = -8;
const NOT_DECODED: i32 = -22;
pub const NOT_SENT: i32 = -25;
pub const REFUSED: i32 = -26;
const ALREADY_IN_A_BLOCK: i32 = -27;
pub const UNKNOWN_METHOD: i32 = -32601;
const INTERNAL: i32 = -32603;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
}

pub fn failure(code: i32, message: impl Display) -> RpcError {
    RpcError { code, message: message.to_string() }
}

pub struct Node {
    pub chain: MemoryChain,
    pub waiting: Waiting,
    verifier: SignatureVerifier,
    /// The transactions whose scripts passed when they arrived: a block does not run them again.
    scripts: ScriptExecutionCache,
}

impl Node {
    pub fn new() -> Self {
        Self {
            chain: MemoryChain::new(),
            waiting: Waiting::default(),
            verifier: SignatureVerifier::new(),
            scripts: ScriptExecutionCache::new(),
        }
    }

    /// Add here the questions that your application asks, and the names of their parameters in `names_of`.
    pub fn answer(&mut self, method: &str, parameters: &Parameters) -> Result<Value, RpcError> {
        let tip = self.chain.tip();
        match method {
            "getblockcount" => Ok(json!(tip.height)),
            "getbestblockhash" => Ok(json!(tip.block_hash.to_string())),
            "getblockchaininfo" => Ok(json!({
                "chain": "regtest", "blocks": tip.height, "headers": tip.height,
                "bestblockhash": tip.block_hash.to_string(),
            })),
            "getblockhash" => {
                let known = self.chain.at(parameters.number(0)?);
                let known =
                    known.ok_or_else(|| failure(WRONG_PARAMETER, "Block height out of range"))?;
                Ok(json!(known.hash.to_string()))
            }
            "getblock" => self.block(parameters),
            "getrawmempool" => {
                Ok(json!(self.waiting.txids().map(Txid::to_string).collect::<Vec<_>>()))
            }
            "gettxout" => self.coin(parameters),
            "generatetoaddress" => self.generate(parameters),
            "sendrawtransaction" => {
                let bytes = hex::decode(parameters.text(0)?);
                let bytes = bytes.map_err(|error| not_decoded(&error))?;
                Ok(json!(self.accept(bytes, parameters.limits()?)?.to_string()))
            }
            _ => Err(failure(UNKNOWN_METHOD, format!("`{method}` is not answered here"))),
        }
    }

    /// The block in JSON, with the names of its transactions, or all of them when the second parameter is 2. In hexadecimal when it is 0.
    fn block(&self, parameters: &Parameters) -> Result<Value, RpcError> {
        let hash = parameters.text(0)?.parse::<BlockHash>();
        let hash = hash.map_err(|error| failure(WRONG_PARAMETER, error))?;
        let mut known = (0..).zip(self.chain.blocks());
        let found = known.find(|(_, known)| known.hash == hash);
        let (height, known) =
            found.ok_or_else(|| failure(WRONG_ADDRESS_OR_KEY, "Block not found"))?;
        let block = whole_block(known)?;
        let detail = match parameters.0.get(1) {
            None | Some(Value::Null | Value::Bool(true)) => Detail::Names,
            Some(Value::Bool(false)) => return Ok(in_hexadecimal(&block)),
            Some(_) => match parameters.number(1)? {
                0 => return Ok(in_hexadecimal(&block)),
                1 => Detail::Names,
                _ => Detail::Whole,
            },
        };
        let place = Place {
            height,
            tip_height: self.chain.tip().height,
            median_time: self.median_time_after(height)?,
            next: self.chain.at(height + 1).map(|next| next.hash),
        };
        Ok(in_json::block(&block, &place, detail))
    }

    /// A coin that nobody spent; `null` when there is none. What waits counts too, unless the third parameter is `false`: then it is the
    /// chain alone that answers.
    fn coin(&self, parameters: &Parameters) -> Result<Value, RpcError> {
        let txid = parameters.text(0)?.parse::<Txid>();
        let txid = txid.map_err(|error| failure(WRONG_PARAMETER, error))?;
        let outpoint = OutPoint { txid, output_index: parameters.number(1)? };
        let is_with_waiting = parameters.yes_or_no(2)?.unwrap_or(true);
        if is_with_waiting && self.waiting.spends(&outpoint) {
            return Ok(Value::Null);
        }
        let tip = self.chain.tip();
        let in_json = |confirmations: u32, (sats, script, is_coinbase): (u64, &[u8], bool)| {
            json!({
                "bestblock": tip.block_hash.to_string(),
                "confirmations": confirmations,
                "value": in_json::bitcoins(sats),
                "scriptPubKey": in_json::script(script),
                "coinbase": is_coinbase,
            })
        };
        if let Some(coin) = self.chain.unspent_coin(&outpoint) {
            let values = (coin.amount_sats, &*coin.script_pubkey, coin.is_coinbase);
            return Ok(in_json(tip.height + 1 - coin.height, values));
        }
        let waiting = self.waiting.output(&outpoint).filter(|_| is_with_waiting);
        Ok(waiting.map_or(Value::Null, |output| {
            in_json(0, (output.amount_sats, &output.script_pubkey, false))
        }))
    }

    fn generate(&mut self, parameters: &Parameters) -> Result<Value, RpcError> {
        let count: u64 = parameters.number(0)?.into();
        if count > MOST_BLOCKS_AT_ONCE {
            let message = format!("{MOST_BLOCKS_AT_ONCE} blocks at once, at most");
            return Err(failure(WRONG_PARAMETER, message));
        }
        let payout = script_of(parameters.text(1)?);
        let wrong = |why| format!("Error: Invalid address, {why}");
        let payout = payout.map_err(|error| failure(WRONG_ADDRESS_OR_KEY, wrong(error)))?;
        let mut hashes = Vec::new();
        for _ in 0..count {
            let block = self.mine(&payout)?;
            hashes.push(block.block_hash().to_string());
            self.waiting.forget(&block).map_err(|error| failure(INTERNAL, error))?;
            self.chain.take(block);
        }
        Ok(json!(hashes))
    }

    fn mine(&self, payout: &[u8]) -> Result<Block, RpcError> {
        let template = self.template(payout).map_err(|error| failure(INTERNAL, error))?;
        let mut block = template.to_block();
        // On regtest, one nonce out of two is good.
        while check_proof_of_work(&block.header, self.chain.network()).is_err() {
            block.header.nonce += 1;
        }
        Ok(block)
    }

    fn template(&self, payout: &[u8]) -> Result<BlockTemplate, TemplateError> {
        let request = TemplateRequest {
            now: self.clock(),
            coinbase_output_script: payout,
            // Those that pay too little were refused when they came, in the words of nodes.
            options: AssemblerOptions {
                min_fee_rate_sats_per_kilo_vbyte: 0,
                ..AssemblerOptions::DEFAULT
            },
        };
        let builder = TemplateBuilder::new(&self.chain, &self.verifier, &self.scripts);
        Ok(builder.build(&self.waiting, &request)?.template)
    }

    /// The clock of the computer, or the time of the last block when that is later. Six blocks may have the same second, and no more: whoever
    /// mines fifty thousand of them at once goes faster than the clock.
    fn clock(&self) -> UnixTimeSeconds {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let last = self.chain.blocks().last().map_or(0, |last| i64::from(last.header.time));
        UnixTimeSeconds::new(now.cast_signed().max(last))
    }

    /// Takes a transaction as a node does, and says why not in its words. One that spends the same coins as others takes their place when it
    /// pays enough.
    fn accept(&mut self, bytes: Vec<u8>, limits: Limits) -> Result<Txid, RpcError> {
        let transaction = Transaction::decode_exact(&bytes);
        let transaction = transaction.map_err(|error| not_decoded(&error))?;
        let txid = transaction.txid();
        policy::refuse_a_burn(&transaction, limits)?;
        self.refuse_a_mined_one(&transaction)?;
        if self.waiting.has(&txid) {
            return Ok(txid); // a wallet that sends it again gets the same answer
        }
        refuse_a_senseless_one(&transaction)?;
        policy::judge_form(&transaction)?;
        self.refuse_a_date_to_come(&transaction)?;

        let (spent, fee_sats) = self.coins_spent_by(&transaction)?;
        let replaced = self.waiting.in_the_way_of(&transaction);
        let mut coins = transaction.inputs.iter().map(|input| &input.previous_output);
        if let Some(coin) = coins.find(|coin| replaced.contains(&coin.txid)) {
            let words = "bad-txns-spends-conflicting-tx";
            let words = format!("{words}, {txid} spends conflicting transaction {}", coin.txid);
            return Err(failure(REFUSED, words));
        }

        // It is tried without those that it replaces. They come back when it is not good enough.
        let before = self.leave_out(&replaced)?;
        let added = self.waiting.add(bytes, &spent);
        let outcome =
            added.map_err(|error| failure(REFUSED, words_of(&*error))).and_then(|_txid| {
                let coins = (spent.as_slice(), fee_sats);
                self.judge(&transaction, coins, before.as_ref().zip(Some(&*replaced)))?;
                policy::refuse_a_fortune(&transaction, fee_sats, limits)
            });
        if let Err(refusal) = outcome {
            match before {
                Some(before) => self.waiting = before,
                None => {
                    self.waiting.remove(&[txid]).map_err(|error| failure(INTERNAL, error))?;
                }
            }
            return Err(refusal);
        }
        self.remember_the_scripts_of(&transaction)?;
        Ok(txid)
    }

    /// Takes these out of those that wait, and gives what there was before. Nothing when there is none to take out.
    fn leave_out(&mut self, replaced: &[Txid]) -> Result<Option<Waiting>, RpcError> {
        if replaced.is_empty() {
            return Ok(None);
        }
        let others = self.waiting.without(replaced);
        let others = others.map_err(|error| failure(INTERNAL, error))?;
        Ok(Some(mem::replace(&mut self.waiting, others)))
    }

    /// Judges a transaction that was just added to those that wait. They were good already: if the next block is not, this one is at fault. The
    /// order is that of nodes, which run the scripts once all the rest is right.
    fn judge(
        &self,
        transaction: &Transaction,
        (coins, fee_sats): (&[SpentOutput], u64),
        replaced: Option<(&Waiting, &[Txid])>,
    ) -> Result<(), RpcError> {
        let txid = transaction.txid();
        let refusal = self.refusal_with(&txid);
        if let Some(words) = refusal.as_ref().filter(|words| !words.starts_with(SCRIPT_FAILED)) {
            return Err(failure(REFUSED, words));
        }
        let vbytes = self.waiting.vbytes_of(&txid);
        policy::judge_worth(transaction, coins, fee_sats, vbytes)?;
        let before = replaced.map_or(&self.waiting, |(before, _)| before);
        policy::judge_family(transaction, vbytes, before)?;
        if let Some((before, replaced)) = replaced {
            let waiting = (before, &self.waiting);
            policy::judge_replacement(txid, (fee_sats, vbytes), replaced, waiting)?;
        }
        policy::judge_scripts(&self.verifier, transaction, coins)?;
        // Whoever passes the rules of nodes passes those of a block.
        refusal.map_or(Ok(()), |words| Err(failure(REFUSED, words)))
    }

    /// The scripts passed: a block does not run them again.
    fn remember_the_scripts_of(&mut self, transaction: &Transaction) -> Result<(), RpcError> {
        let builder = TemplateBuilder::new(&self.chain, &self.verifier, &self.scripts);
        let rules = builder.script_rules().map_err(|error| failure(INTERNAL, error))?;
        self.scripts.insert(transaction.wtxid(), rules);
        Ok(())
    }

    fn refuse_a_mined_one(&self, transaction: &Transaction) -> Result<(), RpcError> {
        let txid = transaction.txid();
        let mut outputs = (0..).zip(&transaction.outputs);
        let is_mined = outputs.any(|(output_index, _)| {
            self.chain.unspent_coin(&OutPoint { txid, output_index }).is_some()
        });
        if is_mined {
            return Err(failure(ALREADY_IN_A_BLOCK, "Transaction outputs already in utxo set"));
        }
        Ok(())
    }

    /// A transaction may say before which height or which time no block takes it. The time is the middle one of the last eleven blocks.
    fn refuse_a_date_to_come(&self, transaction: &Transaction) -> Result<(), RpcError> {
        let tip_height = self.chain.tip().height;
        let median_time = self.median_time_after(tip_height)?;
        let is_final = is_final_lock_time(
            transaction.lock_time,
            transaction.inputs.iter().map(|input| input.sequence),
            BlockHeight::new(tip_height + 1),
            UnixTimeSeconds::new(median_time.into()),
        );
        if is_final { Ok(()) } else { Err(failure(REFUSED, "non-final")) }
    }

    /// The middle time of the block at `height` and of the ten before it.
    fn median_time_after(&self, height: u32) -> Result<u32, RpcError> {
        let context = HeaderContext {
            network: self.chain.network(),
            parent_height: BlockHeight::new(height),
            ancestry: &self.chain,
            current_time: self.clock(),
        };
        median_time_past(&context).map_err(|error| failure(INTERNAL, error))
    }

    /// What each input spends, a coin of the chain or what another one that waits pays, and what is left to the miner.
    fn coins_spent_by(
        &self,
        transaction: &Transaction,
    ) -> Result<(Vec<SpentOutput>, u64), RpcError> {
        let mut spent = Vec::new();
        for input in &transaction.inputs {
            let outpoint = &input.previous_output;
            let coin = self.waiting.output(outpoint).or_else(|| {
                let coin = self.chain.unspent_coin(outpoint)?;
                let script_pubkey = coin.script_pubkey.to_vec();
                Some(SpentOutput { amount_sats: coin.amount_sats, script_pubkey })
            });
            let missing = || failure(NOT_SENT, "bad-txns-inputs-missingorspent");
            spent.push(coin.ok_or_else(missing)?);
        }
        let received: u64 = spent.iter().map(|coin| coin.amount_sats).sum();
        let paid: u64 =
            transaction.outputs.iter().map(|output| output.value.0.unsigned_abs()).sum();
        let left = received.checked_sub(paid);
        Ok((spent, left.ok_or_else(|| failure(REFUSED, "bad-txns-in-belowout"))?))
    }

    /// Why the next block cannot hold `newcomer`, which was just added to those that wait.
    fn refusal_with(&self, newcomer: &Txid) -> Option<String> {
        match self.template(&[]) {
            Ok(template) => {
                let mut chosen = template.transactions.iter();
                let is_there = chosen.any(|entry| entry.identifiers.txid == *newcomer);
                (!is_there).then(|| "the next block is full: mine one first".to_owned())
            }
            Err(TemplateError::Invalid(refusal)) => {
                let reason = refusal.reject_reason();
                Some(reason.map_or_else(|| refusal.to_string(), |reason| of_a_transaction(&reason)))
            }
            Err(other) => Some(other.to_string()),
        }
    }
}

/// Nodes have another word for this fault of a block when they see it in a transaction alone.
fn of_a_transaction(reason: &str) -> String {
    if reason == "bad-txns-nonfinal" { "non-BIP68-final".to_owned() } else { reason.to_owned() }
}

fn not_decoded(error: &dyn Display) -> RpcError {
    let words = "TX decode failed. Make sure the tx has at least one input.";
    failure(NOT_DECODED, format!("{words} ({error})"))
}

/// What no chain can hold, whatever it spends: no output, an amount below zero, the same coin twice. Or the reward of a block, which comes with
/// its block alone.
fn refuse_a_senseless_one(transaction: &Transaction) -> Result<(), RpcError> {
    if transaction.is_coinbase() {
        return Err(failure(REFUSED, "coinbase"));
    }
    let identifiers = transaction.identifiers();
    // The height matters for the reward of a miner alone.
    check_transaction(transaction, &identifiers, 0, TransactionRole::Spending)
        .map(|_changes| ())
        .map_err(|fault| failure(REFUSED, fault.reject_reason()))
}

fn words_of(error: &(dyn Error + 'static)) -> String {
    match error.downcast_ref() {
        Some(TransactionGraphError::ClusterTooLarge { .. }) => "too-large-cluster".to_owned(),
        _ => error.to_string(),
    }
}

fn whole_block(known: &KnownBlock) -> Result<Block, RpcError> {
    if let Some(block) = &known.block {
        return Ok(block.clone());
    }
    let first = hex::decode(FIRST_BLOCK).map_err(|error| failure(INTERNAL, error))?;
    Block::decode_exact(&first).map_err(|error| failure(INTERNAL, error))
}

fn in_hexadecimal(block: &Block) -> Value {
    json!(hex::encode(&block.encode(TransactionEncoding::WithWitness)))
}

/// The parameters of a question, in their order.
pub struct Parameters(pub Vec<Value>);

/// What nodes call the parameters of each question, for a client that gives them by name. One has two names.
fn names_of(method: &str) -> &'static [&'static str] {
    match method {
        "getblockhash" => &["height"],
        "getblock" => &["blockhash", "verbosity|verbose"],
        "gettxout" => &["txid", "n", "include_mempool"],
        "generatetoaddress" => &["nblocks", "address", "maxtries"],
        "sendrawtransaction" => &["hexstring", "maxfeerate", "maxburnamount"],
        _ => &[],
    }
}

impl Parameters {
    /// A list, or an object that gives each one by its name.
    pub fn of(method: &str, given: &Value) -> Result<Self, RpcError> {
        let named = match given {
            Value::Array(list) => return Ok(Self(list.clone())),
            Value::Object(named) => named,
            _ => return Ok(Self(Vec::new())),
        };
        let names = names_of(method);
        let mut list = Vec::new();
        for (name, value) in named {
            let place = names.iter().position(|known| known.split('|').any(|known| known == name));
            let unknown = || failure(WRONG_PARAMETER, format!("Unknown named parameter {name}"));
            let place = place.ok_or_else(unknown)?;
            if list.len() <= place {
                list.resize(place + 1, Value::Null);
            }
            list[place] = value.clone();
        }
        Ok(Self(list))
    }

    /// What stands there; a wrong kind of thing is an error, and so is nothing.
    fn read<'value, Read>(
        &'value self,
        place: usize,
        kind: &str,
        read: impl Fn(&'value Value) -> Option<Read>,
    ) -> Result<Read, RpcError> {
        let words = || format!("parameter {}: {kind}", place + 1);
        let value = self.0.get(place).ok_or_else(|| failure(MISSING_PARAMETER, words()))?;
        read(value).ok_or_else(|| failure(WRONG_TYPE, words()))
    }

    fn text(&self, place: usize) -> Result<&str, RpcError> {
        self.read(place, "a text", Value::as_str)
    }

    fn number(&self, place: usize) -> Result<u32, RpcError> {
        let number = self.read(place, "a number", Value::as_i64)?;
        u32::try_from(number)
            .map_err(|_| failure(WRONG_PARAMETER, format!("{number} is out of range")))
    }

    /// Nothing when it was left out.
    fn yes_or_no(&self, place: usize) -> Result<Option<bool>, RpcError> {
        if self.is_left_out(place) {
            return Ok(None);
        }
        self.read(place, "true or false", Value::as_bool).map(Some)
    }

    /// The two last parameters of `sendrawtransaction`, in bitcoins. A rate of 0 lets everything pass.
    fn limits(&self) -> Result<Limits, RpcError> {
        let mut limits = Limits::default();
        if !self.is_left_out(1) {
            let rate = self.read(1, "bitcoins for a thousand virtual bytes", sats_of)?;
            if rate >= SATS_PER_BITCOIN {
                let words = "Fee rates larger than or equal to 1BTC/kvB are not accepted";
                return Err(failure(WRONG_PARAMETER, words));
            }
            limits.sats_per_kilo_vbyte = Some(rate).filter(|rate| *rate > 0);
        }
        if !self.is_left_out(2) {
            limits.burnt_sats = self.read(2, "bitcoins", sats_of)?;
        }
        Ok(limits)
    }

    fn is_left_out(&self, place: usize) -> bool {
        self.0.get(place).is_none_or(Value::is_null)
    }
}

/// An amount in bitcoins, as a number or as a text: nodes take both.
fn sats_of(bitcoins: &Value) -> Option<u64> {
    let text = match bitcoins {
        Value::String(text) => text.clone(),
        other => format!("{:.8}", other.as_f64()?),
    };
    let sats = text.parse::<SerializedAmount>().ok()?;
    u64::try_from(sats.0).ok()
}
