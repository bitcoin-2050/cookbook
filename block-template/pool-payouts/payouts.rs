//! A block whose reward goes straight to those who worked for it.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeMap;
use std::error::Error;

use bitcoin2050_block_template::units::Sats;
use bitcoin2050_block_template::{
    AssemblerOptions, BlockTemplate, ChunkSource, Payout, TemplateBuilder, TemplateChain,
    TemplateRequest,
};
use bitcoin2050_consensus::UnixTimeSeconds;

/// What the pool takes, in thousandths of the reward.
const POOL_FEE_THOUSANDTHS: u64 = 10;
/// Twenty-one million bitcoins, that nobody can owe.
const MOST_SATS: u64 = 2_100_000_000_000_000;
/// Below this, spending the coin would cost a good part of it: the pool keeps it for the miner until there is more.
pub const LEAST_PAID_SATS: u64 = 10_000;

pub struct Miner {
    pub address: String,
    /// The script of the address: what the block pays.
    pub script: Vec<u8>,
    pub work: u64,
}

/// What the pool still owes to each address, in satoshis.
pub type Owed = BTreeMap<String, u64>;

/// How a reward is shared.
#[derive(Debug, PartialEq, Eq)]
pub struct Shares {
    /// What the block pays to each miner, in their order. 0 for who waits.
    pub sats: Vec<u64>,
    /// The fee, and what the pool keeps for those who wait.
    pub pool_sats: u64,
    /// What the pool owes once this block is found.
    pub owed: Owed,
}

/// Prepares the next block of `builder`'s chain, and shares its reward. `owed` is what the pool owed before it. Give those who left among the
/// `miners` too, with a work of 0, as long as something is owed to them: who is not there is not paid.
pub fn shared_block<Chain: TemplateChain>(
    builder: &TemplateBuilder<'_, Chain>,
    transactions: &impl ChunkSource,
    miners: &[Miner],
    owed: &Owed,
    pool_script: &[u8],
    now: UnixTimeSeconds,
) -> Result<(BlockTemplate, Shares), Box<dyn Error>> {
    let request = TemplateRequest {
        now,
        coinbase_output_script: pool_script,
        // Before the transactions are chosen: a full block would have no room left for a hundred addresses.
        options: AssemblerOptions::DEFAULT.with_room_for(miners.iter().map(|miner| &miner.script)),
    };
    let mut template = builder.build(transactions, &request)?.template;

    let shares = share(template.coinbase_value.value(), miners, owed)?;
    let mut payouts =
        vec![Payout { script: pool_script.to_vec(), amount: Sats::new(shares.pool_sats) }];
    for (miner, &sats) in miners.iter().zip(&shares.sats).filter(|(_, sats)| **sats > 0) {
        payouts.push(Payout { script: miner.script.clone(), amount: Sats::new(sats) });
    }
    template.pay(&payouts)?;
    builder.check(&template, now)?; // as nodes will, before anybody works on it
    Ok((template, shares))
}

/// Not a satoshi more than the reward, and not one less: the block would be refused, or the rest lost for ever.
pub fn share(reward_sats: u64, miners: &[Miner], owed_before: &Owed) -> Result<Shares, String> {
    let work_in_all: u128 = miners.iter().map(|miner| u128::from(miner.work)).sum();
    if work_in_all == 0 {
        return Err("nobody worked".to_owned());
    }
    let mut owed_in_all = 0_u64;
    for (address, sats) in owed_before {
        owed_in_all = owed_in_all.saturating_add(*sats);
        if owed_in_all > MOST_SATS {
            return Err(format!(
                "{sats} sat owed to {address}: this makes more than all the bitcoins, so the list of what is owed is damaged"
            ));
        }
    }
    let for_miners = reward_sats - reward_sats * POOL_FEE_THOUSANDTHS / 1_000;
    let mut owed = owed_before.clone();
    for miner in miners {
        let exact = u128::from(for_miners) * u128::from(miner.work) / work_in_all;
        let due = u64::try_from(exact).map_err(|_| "a share is too large")?;
        *owed.entry(miner.address.clone()).or_default() += due;
    }

    // Whoever has enough is paid, as long as the reward goes: what was owed before comes out of the part of the pool.
    let mut pool_sats = reward_sats;
    let mut sats = Vec::new();
    for miner in miners {
        let due = owed.get(&miner.address).copied().unwrap_or(0);
        if due < LEAST_PAID_SATS || due > pool_sats {
            sats.push(0);
            continue;
        }
        pool_sats -= due;
        sats.push(due);
        owed.remove(&miner.address);
    }
    owed.retain(|_, sats| *sats > 0);
    Ok(Shares { sats, pool_sats, owed })
}
