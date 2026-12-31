//! The month of `main.rs`, with the meter on a board at the end of a cable. A second meter, on your computer, has the same key and the same
//! month: both must say the same, to the last byte.

use crate::board::{Board, Exchanges};
use crate::cable::Kind;
use crate::command::Told;
use crate::simulated::{Simulated, pairing_key};
use crate::{DECEMBER, FIRST_INDEX, consumed_in, month_of_a_house, numbers, paired};

/// `port` is where the board is: `/dev/ttyACM0`, or `127.0.0.1:3456` for an emulator.
pub fn one_month(port: &str) -> Told {
    let key = pairing_key()?;
    let mut board = Board::plug(port)?;
    board.pair(&key)?;
    let (mut twin, mut server) = paired(&key)?;
    let quarters = month_of_a_house(1);
    let last_index = FIRST_INDEX + consumed_in(&quarters);

    let numbers = [i64::from(DECEMBER), FIRST_INDEX, last_index].into_iter();
    let numbers = numbers.chain(quarters.iter().copied().map(i64::from));
    board.ask(Kind::Measure, &numbers::large_to_bytes(numbers), |_| None)?;
    let mut line = Simulated::new(6);
    let mut modem = Exchanges::default();
    board.ask(Kind::Do, b"", |message| {
        let is_cut = line.below(100) < 30;
        let answer = if is_cut { None } else { server.receive(message).ok() };
        modem.add(message, answer)
    })?;

    twin.close_month(DECEMBER, FIRST_INDEX, last_index, &quarters)?;
    let mut place = 0;
    while let Some(message) = twin.next_message()? {
        if let Some(answer) = modem.again(place, &message)? {
            twin.hear(&answer)?;
        }
        place += 1;
    }
    let month = server.month()?;
    if month.quarters != quarters || place != modem.said.len() {
        return Err("the server has another month than the meter".into());
    }
    let lost = modem.heard.iter().filter(|heard| heard.is_none()).count();
    let pieces = modem.said.len() - lost;
    let sent: usize = modem
        .said
        .iter()
        .zip(&modem.heard)
        .filter_map(|(message, heard)| heard.as_ref().map(|_| message.len()))
        .sum();
    Ok(vec![
        format!("{} quarters of an hour went through the board", quarters.len()),
        format!("sent: {sent} bytes in {pieces} pieces, sealed, and {lost} of them again"),
        "a meter on the computer says the same, to the last byte".to_owned(),
        format!("month {}: the quarters add up to {} Wh", month.number, month.consumed),
    ])
}
