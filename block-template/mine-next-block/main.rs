//! Prepares the next block from the transactions that wait in a node, mines it and gives it back to the node.
//!
//! `mine-next-block <address to pay> <command>...`: the command that asks the node, with its options, up to the name of the
//! question. The node must be on regtest, where a processor finds a block at once.

use std::error::Error;
use std::io::Write;
use std::process::{Command, ExitCode, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_block_template::script_checks::ScriptExecutionCache;
use bitcoin2050_block_template::{
    AssemblerOptions, BlockTemplate, TemplateBuilder, TemplateChain, TemplateRequest,
};
use bitcoin2050_consensus::{NetworkParameters, UnixTimeSeconds, check_proof_of_work};
use bitcoin2050_primitives::{Block, TransactionEncoding, hex};
use bitcoin2050_script::SignatureVerifier;

#[path = "../shared/addresses.rs"]
mod addresses;
#[path = "../shared/command_line.rs"]
mod command_line;
#[path = "../shared/waiting.rs"]
mod waiting;
use addresses::script_of;
use waiting::Waiting;

#[path = "../../compact-encoding/shared/counted.rs"]
mod counted;
mod node_chain;
use counted::counted;
use node_chain::{NodeChain, read_waiting};

fn main() -> ExitCode {
    command_line::ended("mine-next-block", run())
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments = command_line::arguments()?;
    let [address, program, options @ ..] = arguments.as_slice() else {
        let usage =
            "usage: mine-next-block <address> <the command that asks your node, with its options>";
        return Err(usage.into());
    };
    let payout = script_of(address)?;
    let ask = |question: &[&str]| ask_with(program, options, question);

    let chain = NodeChain::read(&ask)?;
    let waiting = read_waiting(&ask, &chain)?;
    let mut output = command_line::screen();
    let wait = if waiting.count() == 1 { "waits" } else { "wait" };
    let height = chain.tip.height;
    writeln!(output, "{} {wait} after block {height}", transactions(waiting.count()))?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let template = prepare(&chain, &waiting, &payout, UnixTimeSeconds::new(now.try_into()?))?;
    let chosen = transactions(template.transactions.len());
    writeln!(output, "{chosen} chosen, {} of fees", template.fees)?;

    let block = mine(&template, chain.network()).ok_or("no nonce works: start again")?;
    let bytes = hex::encode(&block.encode(TransactionEncoding::WithWitness));
    let refusal = give(program, options, &bytes)?;
    if !refusal.is_empty() {
        return Err(format!("the node refused the block: {refusal}").into());
    }
    let height = template.height.value();
    Ok(writeln!(output, "block {} accepted at height {height}", block.block_hash())?)
}

/// Asks the node, and gives its answer as it wrote it.
fn ask_with(
    program: &str,
    options: &[String],
    question: &[&str],
) -> Result<String, Box<dyn Error>> {
    let output = Command::new(program).args(options).args(question).output();
    let output = output.map_err(|error| format!("{program}: {error}"))?;
    answer_in(&output, question.first().unwrap_or(&""))
}

/// Gives the block to the node. As a word of the command, it would be too long for the system: from 500 KB on a Mac, and far less elsewhere. With
/// `-stdin`, the command reads its last word in its input.
fn give(program: &str, options: &[String], block: &str) -> Result<String, Box<dyn Error>> {
    let mut command = Command::new(program);
    command.args(options).args(["-stdin", "submitblock"]);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut running = command.spawn().map_err(|error| format!("{program}: {error}"))?;
    let given = running.stdin.take().map_or(Ok(()), |mut input| input.write_all(block.as_bytes()));
    // A command that did not want the block says why: its words come before those of the system.
    let answer = answer_in(&running.wait_with_output()?, "submitblock")?;
    given.map_err(|error| format!("{program} did not read the block to its end: {error}"))?;
    Ok(answer)
}

fn answer_in(output: &Output, question: &str) -> Result<String, Box<dyn Error>> {
    if !output.status.success() {
        let words = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{question}: {}", words.trim()).into());
    }
    Ok(str::from_utf8(&output.stdout)?.trim().to_owned())
}

/// `1 transaction`, `2 transactions`.
fn transactions(count: usize) -> String {
    counted(count, "transaction")
}

/// The next block, checked as nodes will.
fn prepare(
    chain: &NodeChain<'_>,
    waiting: &Waiting,
    payout: &[u8],
    now: UnixTimeSeconds,
) -> Result<BlockTemplate, Box<dyn Error>> {
    let (verifier, scripts) = (SignatureVerifier::new(), ScriptExecutionCache::new());
    let request =
        TemplateRequest { now, coinbase_output_script: payout, options: AssemblerOptions::DEFAULT };
    Ok(TemplateBuilder::new(chain, &verifier, &scripts).build(waiting, &request)?.template)
}

fn mine(template: &BlockTemplate, network: &NetworkParameters) -> Option<Block> {
    let mut block = template.to_block();
    (0..=u32::MAX).find(|nonce| {
        block.header.nonce = *nonce;
        check_proof_of_work(&block.header, network).is_ok()
    })?;
    Some(block)
}

#[cfg(test)]
mod tests;
