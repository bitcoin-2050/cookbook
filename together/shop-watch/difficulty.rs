//! Whether each block cost the work that the network asks for. Without this, a node, or somebody on the way to it, could make three blocks in a
//! second, with the payment that they like in one of them.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, ChainParameters, HeaderAncestry, HeaderContext, U256,
    UnixTimeSeconds, check_header,
};
use bitcoin2050_p2p::header_chain::HeaderChain;
use bitcoin2050_p2p::network::Network;

/// Checks the headers above this height against every rule of the network, and the work of the whole chain.
pub fn check_difficulty(chain: &HeaderChain, above: u32) -> Result<(), Box<dyn Error>> {
    let network = match chain.network() {
        Network::Mainnet => ChainParameters::MAINNET,
        Network::Testnet3 => ChainParameters::TESTNET3,
        Network::Testnet4 => ChainParameters::TESTNET4,
        Network::Signet => ChainParameters::SIGNET,
        Network::Regtest => ChainParameters::REGTEST,
        Network::Own(_) => {
            return Err("the rules of a network of your own are not known here".into());
        }
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    for height in above + 1..=chain.tip_height() {
        let header = chain.header_at(height).ok_or("a header is missing")?;
        let context = HeaderContext {
            network: network.consensus(),
            parent_height: BlockHeight::new(height - 1),
            ancestry: &Ancestry(chain),
            current_time: UnixTimeSeconds::new(now.try_into()?),
        };
        check_header(header, &context)
            .map_err(|error| format!("block {height}: {}", error.explanation()))?;
    }
    // A whole chain that somebody made alone follows the rules too. It does not have the work of thousands of miners.
    if U256::from(chain.work_above(0)) < network.minimum_chain_work() {
        return Err(
            "this node gives a chain with too little work: it is not that of the network".into()
        );
    }
    Ok(())
}

struct Ancestry<'chain>(&'chain HeaderChain);

impl HeaderAncestry for Ancestry<'_> {
    fn header_at(&self, height: BlockHeight) -> Option<AncestorHeader> {
        self.0.header_at(height.value()).map(AncestorHeader::from)
    }
}
