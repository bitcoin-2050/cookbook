//! The hour of `main.rs`, with the patch on a board at the end of a cable. A second patch, on your computer, has the same key and the same
//! heart: both must say the same, to the last byte.

use crate::board::{Board, Exchanges};
use crate::cable::Kind;
use crate::command::Told;
use crate::simulated::pairing_key;
use crate::{
    AWAY, MEASURES_PER_PACKET, PACKETS_PER_HOUR, Radio, Simulated, explained, heart, paired,
};

/// `port` is where the board is: `/dev/ttyACM0`, or `127.0.0.1:3456` for an emulator.
pub fn one_hour(port: &str) -> Told {
    let key = pairing_key()?;
    let mut board = Board::plug(port)?;
    board.pair(&key)?;
    let (mut twin, mut phone) = paired(&key)?;
    let heart = heart(1, PACKETS_PER_HOUR * MEASURES_PER_PACKET);
    let mut radio = Radio { chance: Simulated::new(5), sent: Vec::new(), damaged: 0 };
    let mut air = Exchanges::default();
    let mut said_by_the_twin = 0;
    for (ten_seconds, measures) in heart.chunks(MEASURES_PER_PACKET).enumerate() {
        let bytes: Vec<u8> = measures.iter().flat_map(|measure| measure.to_le_bytes()).collect();
        let said = board.ask(Kind::Measure, &bytes, |_| None)?;
        if !said.is_empty() {
            return Err(format!("the board says: {}", String::from_utf8_lossy(&said)).into());
        }
        twin.add(measures).map_err(|reason| explained(&reason))?;
        // The chip of a board is smaller than that of a patch: the phone is away for ten minutes.
        if AWAY.contains(&ten_seconds) && ten_seconds < AWAY.start + 60 {
            continue;
        }
        board.ask(Kind::Do, b"", |packet| {
            let answer = radio.exchange(packet.to_vec(), &mut phone);
            air.add(packet, answer)
        })?;
        while let Some(packet) = twin.to_send()? {
            said_by_the_twin += 1;
            let answer = air.again(said_by_the_twin - 1, &packet)?;
            if answer.is_none_or(|answer| twin.hear(&answer).is_err()) {
                break;
            }
        }
    }
    // The last packets, whose receipts were lost.
    for _ in 0..10 {
        board.ask(Kind::Do, b"", |packet| radio.exchange(packet.to_vec(), &mut phone))?;
    }
    let packets = phone.heart().packets.values();
    let received: Vec<i16> = packets.flat_map(|packet| &packet.measures).copied().collect();
    if received != heart {
        return Err("the phone has another heart than the board".into());
    }
    Ok(vec![
        format!("{} measures went through the board", heart.len()),
        format!(
            "{} packets sent, {} bytes each, sealed",
            air.said.len(),
            air.bytes() / air.said.len()
        ),
        "a patch on the computer says the same, to the last byte".to_owned(),
        format!("missing on the phone: {}", phone.missing()),
    ])
}
