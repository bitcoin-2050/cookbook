//! Hints may stop before the chain does: whoever gives them chooses where.

use bitcoin2050_block_files::NodeChain;

/// Refuses to call a chain right when only its start was checked.
pub fn refuse_a_rest(chain: &NodeChain, checked_up_to: u32) -> Result<(), String> {
    let last = chain.blocks().next_back().map_or(0, |(height, _)| height);
    if checked_up_to >= last {
        return Ok(());
    }
    Err(format!(
        "the hints stop at block {checked_up_to}, and the chain at block {last}: what is between was not checked"
    ))
}
