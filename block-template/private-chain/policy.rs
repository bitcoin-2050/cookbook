//! What nodes ask of a payment before they keep it and tell the others. A block may hold one that breaks these rules, but no node would ever bring
//! it to a miner: a wallet has to know them.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_block_template::ChunkSource;
use bitcoin2050_block_template::script_checks::verify_transaction_scripts;
use bitcoin2050_mempool_cluster::{DiagramComparison, FeeRateDiagram};
use bitcoin2050_primitives::address::Destination;
use bitcoin2050_primitives::{Transaction, Txid};
use bitcoin2050_script::{
    InputError, ScriptError, SignatureVerifier, SpentOutput, VerificationFlags,
};

use crate::node::{NOT_SENT, REFUSED, RpcError, failure};
use crate::relay;
use crate::waiting::{SMALL_VERSION, Waiting};

const OP_RETURN: u8 = 0x6a;
const DUST: &str = "dust";
const TOO_CHEAP: &str = "min relay fee not met";
const UNKNOWN_INPUT: &str = "bad-txns-nonstandard-inputs";
const BAD_WITNESS: &str = "bad-witness-nonstandard";
/// The names that nodes give, in the order in which they look: first what the transaction shows by itself.
const OF_THE_FORM: [&str; 7] = [
    "version",
    "tx-size",
    "scriptsig-size",
    "scriptsig-not-pushonly",
    "scriptpubkey",
    DUST,
    "tx-size-small",
];
/// Then, once they have the coins that it spends.
const OF_THE_WHOLE: [&str; 6] =
    [UNKNOWN_INPUT, BAD_WITNESS, DUST, "bad-txns-too-many-sigops", TOO_CHEAP, "TRUC-violation"];
/// A payment, and one that takes the place of another, pay a tenth of a satoshi for each virtual byte at least.
const VBYTES_FOR_A_SAT: u64 = 10;
/// A payment of version 3 that spends another one that waits stays below this.
const LARGEST_SMALL_CHILD_VBYTES: u64 = 1_000;
/// Taking out payments that have nothing to do with one another makes a node sort each group again.
const MOST_GROUPS_REPLACED: usize = 100;

/// What `sendrawtransaction` lets pass. A fee beyond is nearly always a mistake.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// `None`: whatever it pays.
    pub sats_per_kilo_vbyte: Option<u64>,
    /// What an output that nobody can spend may hold.
    pub burnt_sats: u64,
}

impl Default for Limits {
    /// A tenth of a bitcoin for each thousand virtual bytes, and nothing burnt.
    fn default() -> Self {
        Self { sats_per_kilo_vbyte: Some(10_000_000), burnt_sats: 0 }
    }
}

/// Money that nobody can ever spend is nearly always a mistake too.
pub fn refuse_a_burn(transaction: &Transaction, limits: Limits) -> Result<(), RpcError> {
    let is_burnt = transaction.outputs.iter().any(|output| {
        output.script_pubkey.first() == Some(&OP_RETURN)
            && output.value.0 > limits.burnt_sats.cast_signed()
    });
    if is_burnt {
        let words = "Unspendable output exceeds maximum configured by user (maxburnamount)";
        return Err(failure(NOT_SENT, words));
    }
    Ok(())
}

/// The form of a transaction, whatever it spends.
pub fn judge_form(transaction: &Transaction) -> Result<(), RpcError> {
    // Nobody looked for its coins yet: only what does not depend on them is asked here.
    let unknown = SpentOutput { amount_sats: 0, script_pubkey: Vec::new() };
    let names = names_given(transaction, &vec![unknown; transaction.inputs.len()]);
    let dust_count = names.iter().filter(|name| *name == DUST).count();
    let is_refused = |name: &&str| match *name {
        DUST => dust_count > 1, // a single one may be spent at once: it is judged with the fee
        name => names.iter().any(|given| given == name),
    };
    let refusal = OF_THE_FORM.into_iter().find(is_refused);
    refusal.map_or(Ok(()), |name| Err(failure(REFUSED, name)))
}

/// Whether it is worth telling to the others: it spends coins of a kind that they know, those that it makes are worth spending, and it pays
/// for its way.
pub fn judge_worth(
    transaction: &Transaction,
    coins: &[SpentOutput],
    fee_sats: u64,
    vbytes: u64,
) -> Result<(), RpcError> {
    let names = names_given(transaction, coins);
    let is_given = |name: &&str| names.iter().any(|given| given == name);
    // Without a fee, it is the fee that is wrong.
    let is_first = |name: &&str| is_given(name) && (*name != DUST || fee_sats > 0);
    match OF_THE_WHOLE.into_iter().find(is_first) {
        None => Ok(()),
        Some(TOO_CHEAP) => {
            let least = vbytes.div_ceil(VBYTES_FOR_A_SAT);
            Err(failure(REFUSED, format!("{TOO_CHEAP}, {fee_sats} < {least}")))
        }
        Some(name) => Err(failure(REFUSED, name)),
    }
}

/// `relay.rs` says why in a sentence, and ends it with the name that nodes give: `its version is 9, … (version)`.
fn names_given(transaction: &Transaction, coins: &[SpentOutput]) -> Vec<String> {
    let mut sentences = relay::refusals(transaction, coins);
    let mut names = Vec::new();
    for (input, coin) in transaction.inputs.iter().zip(coins) {
        sentences.extend(relay::refusal_of_input(input, coin).map(str::to_owned));
        let is_of_a_script =
            matches!(Destination::of_script(&coin.script_pubkey), Some(Destination::ScriptHash(_)));
        if is_of_a_script && input.script_sig.is_empty() {
            names.push(UNKNOWN_INPUT.to_owned()); // the script itself is missing: nodes see it before they run anything
        }
    }
    let name =
        |sentence: &String| Some(sentence.rsplit_once('(')?.1.trim_end_matches(')').to_owned());
    names.extend(sentences.iter().filter_map(name));
    names
}

/// A payment of version 3 promises to stay small, and nearly alone while it waits: nobody can make it expensive to replace (BIP431).
pub fn judge_family(
    transaction: &Transaction,
    vbytes: u64,
    waiting: &Waiting,
) -> Result<(), RpcError> {
    let refused = |why: &str| Err(failure(REFUSED, format!("TRUC-violation, {why}")));
    let parents = waiting.parents_of(transaction);
    let is_small = transaction.version == SMALL_VERSION;
    if parents.iter().any(|parent| (parent.version == SMALL_VERSION) != is_small) {
        return refused("it spends one that waits, and one of the two alone has version 3");
    }
    let [parent, others @ ..] = parents.as_slice() else { return Ok(()) };
    if !is_small {
        return Ok(());
    }
    if !others.is_empty() || !waiting.parents_of(parent).is_empty() {
        return refused("a version 3 spends one that waits, and no more");
    }
    if vbytes > LARGEST_SMALL_CHILD_VBYTES {
        return refused("a version 3 that spends one that waits has 1,000 virtual bytes at most");
    }
    Ok(())
}

/// The scripts, under rules that a block does not have: they keep others from changing a payment on its way, and leave room for rules to come. A
/// signature with a high S is the best known of these faults.
pub fn judge_scripts(
    verifier: &SignatureVerifier,
    transaction: &Transaction,
    coins: &[SpentOutput],
) -> Result<(), RpcError> {
    let rules = VerificationFlags::STANDARD;
    let Err(refusal) = verify_transaction_scripts(verifier, transaction, coins, rules) else {
        return Ok(());
    };
    let why = match refusal.error {
        InputError::Script(ScriptError::WitnessUnexpected) => {
            return Err(failure(REFUSED, BAD_WITNESS));
        }
        InputError::Script(error) => error.explanation().to_owned(),
        InputError::InputIndexOutOfRange { .. } | InputError::SpentOutputCount { .. } => {
            refusal.error.to_string()
        }
    };
    let input = refusal.input_index;
    Err(failure(REFUSED, format!("mempool-script-verify-flag-failed ({why}), input {input}")))
}

/// A fee so high that it must be a mistake.
pub fn refuse_a_fortune(
    transaction: &Transaction,
    fee_sats: u64,
    limits: Limits,
) -> Result<(), RpcError> {
    let vbytes = transaction.virtual_size_vbytes();
    let most = limits.sats_per_kilo_vbyte.map(|sats| sats.saturating_mul(vbytes) / 1_000);
    if most.is_some_and(|most| fee_sats > most) {
        let words = "Fee exceeds maximum configured by user (e.g. -maxtxfee, maxfeerate)";
        return Err(failure(NOT_SENT, words));
    }
    Ok(())
}

/// A payment takes the place of others when it pays more than all of them, its own way through the network on top, and when a miner earns more
/// with it, whatever the room left in the block (BIP 125 for the two first).
pub fn judge_replacement(
    txid: Txid,
    (fee_sats, vbytes): (u64, u64),
    replaced: &[Txid],
    (before, after): (&Waiting, &Waiting),
) -> Result<(), RpcError> {
    if before.group_count(replaced) > MOST_GROUPS_REPLACED {
        return Err(failure(REFUSED, "too many potential replacements"));
    }
    let refused = |why: &str| {
        Err(failure(REFUSED, format!("insufficient fee, rejecting replacement {txid}, {why}")))
    };
    let Some(more_sats) = fee_sats.checked_sub(before.fees_of(replaced)) else {
        return refused("less fees than conflicting txs");
    };
    if more_sats < vbytes.div_ceil(VBYTES_FOR_A_SAT) {
        return refused("not enough additional fees to relay");
    }
    if diagram_of(after)?.compare(&diagram_of(before)?) != DiagramComparison::Better {
        let words = "replacement-failed, insufficient feerate: does not improve feerate diagram";
        return Err(failure(REFUSED, words));
    }
    Ok(())
}

/// What a miner earns with what waits, for each room that a block may have left.
fn diagram_of(waiting: &Waiting) -> Result<FeeRateDiagram, RpcError> {
    let mut rates = Vec::new();
    for chunk in waiting.chunks_in_mining_order() {
        rates.push(chunk.map_err(|error| failure(REFUSED, error))?.fee_and_weight);
    }
    FeeRateDiagram::from_chunk_fee_rates(&rates).map_err(|error| failure(REFUSED, error))
}
