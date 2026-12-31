//! A miner and its chain: the block that it works on, the numbers that it tries, and what nodes say of the result.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_block_template::script_checks::ScriptExecutionCache;
use bitcoin2050_block_template::{
    AssemblerOptions, BlockTemplate, ChunkSource, MiningChunk, MissingEntry, TemplateBuilder,
    TemplateChain, TemplateError, TemplateRequest,
};
use bitcoin2050_consensus::{UnixTimeSeconds, check_proof_of_work};
use bitcoin2050_primitives::{Block, BlockHash};
use bitcoin2050_script::SignatureVerifier;

use crate::memory_chain::{FIRST_HEADER, MemoryChain};

/// The clock of the program: the same at each start, so that the same words give the same blocks.
const START: i64 = 1_800_000_000;
const SECONDS_BETWEEN_BLOCKS: i64 = 600;
/// The reward goes to whoever wants it: there is nothing to win here.
const MY_SCRIPT: [u8; 1] = [0x51];
/// The place where a miner writes what it likes is that long, at most (rule of the network).
const MOST_TEXT_BYTES: usize = 100;
/// Beyond, you would wait for minutes.
const MOST_ZEROS: u32 = 24;
const ONE_BITCOIN_SATS: i64 = 100_000_000;

const HELP: &str = "\
look           the block that you work on
nonce NUMBER   try one number
mine ZEROS     try them all, until the hash starts with that many zero bits
text WORDS     write something in the block, for ever
send           give it to the network
cheat WHAT     change it first: reward, transaction, height, time or parent
quit";

pub struct Miner {
    chain: MemoryChain,
    /// The block with all its fields apart, then as nodes see it.
    template: BlockTemplate,
    pub block: Block,
    verifier: SignatureVerifier,
    scripts: ScriptExecutionCache,
}

impl Miner {
    pub fn start() -> Result<Miner, TemplateError> {
        let (chain, verifier) = (MemoryChain::new(), SignatureVerifier::new());
        let scripts = ScriptExecutionCache::new();
        let template = next_template(&chain, &verifier, &scripts)?;
        let block = template.to_block();
        Ok(Miner { chain, template, block, verifier, scripts })
    }

    pub fn answer(&mut self, line: &str) -> Result<String, String> {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match (word, rest.trim()) {
            ("help", _) => Ok(HELP.to_owned()),
            ("look", _) => Ok(self.look()),
            ("nonce", number) => {
                self.block.header.nonce =
                    number.parse().map_err(|_| format!("`{number}` is not a nonce"))?;
                Ok(self.look())
            }
            ("mine", zeros) => match zeros.parse() {
                Ok(zeros) if zeros <= MOST_ZEROS => Ok(self.mine(zeros)),
                _ => Err(format!("a number of zeros, {MOST_ZEROS} at most")),
            },
            ("text", words) => self.write(words),
            ("send", _) => self.send(),
            ("cheat", what) => self.cheat(what),
            _ => Err(format!("`{word}`? Try `help`.")),
        }
    }

    pub fn look(&self) -> String {
        let header = &self.block.header;
        let reward_sats = self.block.transactions[0].outputs[0].value.0;
        format!(
            "block {}, after {}\nreward: {} bitcoins\nmerkle root: {}\nnonce {} gives {}, {} zero bits",
            self.template.height.value(),
            header.previous_block_hash,
            reward_sats / ONE_BITCOIN_SATS,
            header.merkle_root,
            header.nonce,
            self.block.block_hash(),
            zero_bits(&self.block.block_hash())
        )
    }

    fn mine(&mut self, zeros: u32) -> String {
        let mut tries = 0_u64;
        while zero_bits(&self.block.block_hash()) < zeros {
            tries += 1;
            self.block.header.nonce = self.block.header.nonce.wrapping_add(1);
        }
        let average = 1_u64 << zeros;
        let word = if tries == 1 { "try" } else { "tries" };
        format!("{tries} {word}; it takes {average} on average\n{}", self.look())
    }

    /// Any change in a transaction changes the Merkle root, and every nonce can be tried again.
    fn write(&mut self, words: &str) -> Result<String, String> {
        let mut template = self.template.clone();
        let text = &mut template.coinbase.inputs[0].script_sig;
        text.extend_from_slice(words.as_bytes());
        if text.len() > MOST_TEXT_BYTES {
            return Err(format!("{} bytes, and {MOST_TEXT_BYTES} at most", text.len()));
        }
        self.block = template.to_block();
        Ok(self.look())
    }

    /// The verdict on a copy of the block, changed.
    pub fn cheat(&self, what: &str) -> Result<String, String> {
        let mut template = self.template.clone();
        match what {
            "reward" => template.coinbase.outputs[0].value.0 += ONE_BITCOIN_SATS,
            // The script of the first transaction starts with the height, in two bytes here: 32,767.
            "height" => template.coinbase.inputs[0].script_sig = vec![0x02, 0xff, 0x7f],
            _ => {}
        }
        let mut block = template.to_block();
        match what {
            "reward" | "height" => {}
            "transaction" => block.transactions[0].outputs[0].value.0 -= 1,
            "time" => block.header.time = FIRST_HEADER.time,
            "parent" => block.header.previous_block_hash = BlockHash::default(),
            _ => return Err("reward, transaction, height, time or parent".to_owned()),
        }
        Ok(match self.verdict(&block) {
            Ok(()) => "nobody minds".to_owned(),
            Err(refusal) => format!("refused: {refusal}"),
        })
    }

    /// What nodes say of `block`, but for its proof of work: the reason that they give, then the same in words.
    fn verdict(&self, block: &Block) -> Result<(), String> {
        let builder = TemplateBuilder::new(&self.chain, &self.verifier, &self.scripts);
        if let Err(refusal) = builder.check_block(block, clock(&self.chain)) {
            let reason = refusal.reject_reason().unwrap_or_default();
            return Err(format!("{reason}\n{refusal}"));
        }
        Ok(())
    }

    fn send(&mut self) -> Result<String, String> {
        if check_proof_of_work(&self.block.header, self.chain.network()).is_err() {
            return Err("refused: high-hash\nthere is no work in it: find another nonce".to_owned());
        }
        self.verdict(&self.block).map_err(|refusal| format!("refused: {refusal}"))?;
        let hash = self.block.block_hash();
        self.chain.take(self.block.clone());
        let next = next_template(&self.chain, &self.verifier, &self.scripts);
        self.template = next.map_err(|error| error.to_string())?;
        self.block = self.template.to_block();
        Ok(format!("accepted: {hash} is block {}", self.chain.tip().height))
    }
}

fn next_template(
    chain: &MemoryChain,
    verifier: &SignatureVerifier,
    scripts: &ScriptExecutionCache,
) -> Result<BlockTemplate, TemplateError> {
    let request = TemplateRequest {
        now: clock(chain),
        coinbase_output_script: &MY_SCRIPT,
        options: AssemblerOptions::DEFAULT,
    };
    let built = TemplateBuilder::new(chain, verifier, scripts).build(&NoTransaction, &request)?;
    Ok(built.template)
}

/// Ten minutes for each block, whatever the time that you take.
fn clock(chain: &MemoryChain) -> UnixTimeSeconds {
    let height = i64::from(chain.tip().height);
    UnixTimeSeconds::new(START + height * SECONDS_BETWEEN_BLOCKS)
}

/// A hash is shown, and compared, from its last byte.
pub fn zero_bits(hash: &BlockHash) -> u32 {
    let mut zeros = 0;
    for byte in hash.as_hash().as_bytes().iter().rev() {
        zeros += byte.leading_zeros();
        if *byte != 0 {
            break;
        }
    }
    zeros
}

/// Nobody pays anybody here.
struct NoTransaction;

impl ChunkSource for NoTransaction {
    fn chunks_in_mining_order(&self) -> impl Iterator<Item = Result<MiningChunk, MissingEntry>> {
        std::iter::empty()
    }
}
