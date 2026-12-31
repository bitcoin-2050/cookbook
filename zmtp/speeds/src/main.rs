//! One program publishes, and another one hears it all, through a connection of this machine.
//!
//! `zmtp-speeds say <address> <bytes in each> <messages>`: the same bytes for whoever comes, `src/hear.c` included, that does it with libzmq
//! `zmtp-speeds hear <address> <bytes in each> <messages>`: with the crate

use std::error::Error;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::ExitCode;

use bitcoin2050_zmtp::{FrameReader, SocketType, Subscription, encode_message, shake_hands};

const USAGE: &str = "usage: zmtp-speeds <say or hear> <address> <bytes in each> <messages>";
/// Made before anybody comes, and sent again and again: what is measured is the one who hears.
const PREPARED_BYTES: usize = 1 << 20;
const TOPIC: &[u8] = b"readings";
const PARTS_IN_A_MESSAGE: usize = 3;
/// A topic, a number, and what comes with them on the line.
const ADDED_BYTES: usize = 64;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(heard) => {
            println!("{heard}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("zmtp-speeds: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[&str]) -> Result<String, Box<dyn Error>> {
    let [action, address, size, count] = words else { return Err(USAGE.into()) };
    let (size, count): (usize, usize) = (size.parse()?, count.parse()?);
    match *action {
        "say" => {
            let listener = TcpListener::bind(address)?;
            loop {
                let listened = say(&mut listener.accept()?.0, size, count);
                if let Err(error) = listened {
                    eprintln!("this one left: {error}");
                }
            }
        }
        "hear" => hear(address, size, count),
        _ => Err(USAGE.into()),
    }
}

/// To one subscriber, all of them, however slowly it reads.
fn say(subscriber: &mut TcpStream, size: usize, count: usize) -> Result<(), Box<dyn Error>> {
    let in_a_piece = (PREPARED_BYTES / (size + ADDED_BYTES)).max(1);
    let messages: Vec<Vec<u8>> =
        (0_u32..).take(in_a_piece).map(|number| message(size, number)).collect();
    let piece = messages.concat();

    shake_hands(subscriber, SocketType::Pub)?;
    if subscriber.read(&mut [0; 256])? == 0 {
        return Ok(()); // it left before it asked for a topic
    }
    for _ in 0..count / in_a_piece {
        subscriber.write_all(&piece)?;
    }
    subscriber.write_all(&messages[..count % in_a_piece].concat())?;
    while subscriber.read(&mut [0; 256])? > 0 {} // until it has heard them all, and leaves
    Ok(())
}

/// As a node announces a block: a topic, what is said, and a number.
fn message(size: usize, number: u32) -> Vec<u8> {
    let letter = u8::try_from(number % 251).unwrap_or_default();
    encode_message(&[TOPIC, &vec![letter; size], &number.to_le_bytes()])
}

/// Looks at each part, as `hear.c` does: its length and its first byte.
fn hear(address: &str, size: usize, count: usize) -> Result<String, Box<dyn Error>> {
    let mut stream = TcpStream::connect(address)?;
    let publisher = shake_hands(&mut stream, SocketType::Sub)?;
    stream.write_all(&Subscription::Subscribe(Vec::new()).encode(publisher.version))?;
    let mut messages = FrameReader::new(stream, size + ADDED_BYTES);
    let mut sum = 0_u64;
    for _ in 0..count {
        let message = messages.next_message_in_place()?.ok_or("the publisher left")?;
        let parts = message.as_array::<PARTS_IN_A_MESSAGE>().ok_or("a message of other parts")?;
        for part in parts {
            sum += part.len() as u64 + u64::from(part.first().copied().unwrap_or_default());
        }
    }
    Ok(format!("{count} messages, sum {sum}"))
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    fn heard(size: usize, count: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let saying = thread::spawn(move || {
            say(&mut listener.accept().unwrap().0, size, count).map_err(|error| error.to_string())
        });
        let heard = hear(&address, size, count).unwrap();
        saying.join().unwrap().unwrap();
        heard
    }

    /// The topic has 8 letters and begins with `r`, 114. The number has 4 bytes. The second part has the letter of the message, and the number begins
    /// with it too.
    fn expected(size: u64, count: u64) -> u64 {
        (0..count).map(|number| 8 + 114 + size + number % 251 + 4 + number % 256).sum()
    }

    #[test]
    fn passing_every_message_is_heard() {
        assert_eq!(heard(32, 1_000), format!("1000 messages, sum {}", expected(32, 1_000)));
    }

    #[test]
    fn breaking_a_word_that_is_none_of_these_is_told() {
        for words in [&["say", "127.0.0.1:0"][..], &["sing", "127.0.0.1:0", "1", "1"]] {
            assert_eq!(run(words).unwrap_err().to_string(), USAGE);
        }
    }

    #[test]
    fn neutral_the_length_of_the_prepared_piece_changes_nothing() {
        let in_a_piece = PREPARED_BYTES / (32 + ADDED_BYTES);
        for count in [in_a_piece - 1, in_a_piece, in_a_piece + 1] {
            let sum = expected(32, count.min(in_a_piece) as u64)
                + expected(32, count.saturating_sub(in_a_piece) as u64);
            assert_eq!(heard(32, count), format!("{count} messages, sum {sum}"));
        }
    }

    #[test]
    fn inverse_a_message_larger_than_the_piece_goes_through() {
        assert_eq!(
            heard(2_000_000, 3),
            format!("3 messages, sum {}", 3 * (8 + 114 + 2_000_000 + 4))
        );
    }

    #[test]
    fn derived_no_message_at_all_is_an_answer_too() {
        assert_eq!(heard(32, 0), "0 messages, sum 0");
    }
}
