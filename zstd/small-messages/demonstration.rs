//! A shop, its warehouse, and somebody who holds the queue between them.

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use bitcoin2050_zstd::{DecoderLimits, Dictionary, decompress};

use crate::messages::{MAX_MESSAGE_BYTES, Receiver, Sender, learn, pair};

const ORDERS: std::ops::Range<u64> = 1_000_000..1_010_000;

/// Both ends, with their files in a folder that goes away at the end.
pub struct Shop {
    pub folder: PathBuf,
    pub sender: Sender,
    pub receiver: Receiver,
}

impl Shop {
    pub fn open(dictionary: &[u8]) -> Result<Self, Box<dyn Error>> {
        let number = getrandom::u64()?;
        let folder = std::env::temp_dir().join(format!("small-messages-{number:016x}"));
        fs::create_dir_all(&folder)?;
        let (sender, receiver) = (folder.join("sender.line"), folder.join("receiver.line"));
        pair(&sender, &receiver)?;
        Ok(Self {
            sender: Sender::new(dictionary, &sender)?,
            receiver: Receiver::new(dictionary, &receiver)?,
            folder,
        })
    }

    /// Gives the number of messages, what they take as they are, and what the queue carries.
    pub fn send_all(
        &mut self,
        messages: &[&[u8]],
    ) -> Result<(usize, usize, usize), Box<dyn Error>> {
        let (mut plain_bytes, mut sent_bytes) = (0, 0);
        for message in messages {
            let sent = self.sender.pack(message)?;
            if self.receiver.open(&sent)? != *message {
                return Err("a message came back different".into());
            }
            plain_bytes += message.len();
            sent_bytes += sent.len();
        }
        self.receiver.keep()?;
        Ok((messages.len(), plain_bytes, sent_bytes))
    }

    /// What the warehouse does with bytes that came from the queue.
    pub fn warehouse(&mut self, sent: &[u8]) -> String {
        match self.receiver.open(sent) {
            Ok(_) => "opened".to_owned(),
            Err(refusal) => format!("refused, {refusal}"),
        }
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a demonstration: worth nothing to anybody
    }
}

/// All that the one who holds the queue can try.
pub fn attacks() -> Result<Vec<String>, Box<dyn Error>> {
    let past: Vec<String> = (0..5_000).map(order_message).collect();
    let dictionary = learn(&past.iter().map(String::as_bytes).collect::<Vec<_>>())?;
    let mut shop = Shop::open(&dictionary)?;

    let orders: Vec<String> = ORDERS.map(order_message).collect();
    let orders: Vec<&[u8]> = orders.iter().map(String::as_bytes).collect();
    let (count, plain_bytes, sent_bytes) = shop.send_all(&orders)?;
    let mut lines = vec![format!("{count} orders: {plain_bytes} bytes of JSON, {sent_bytes} sent")];
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<38}{outcome}"));

    let order = order_message(ORDERS.end);
    let sent = shop.sender.pack(order.as_bytes())?;
    let is_readable = can_be_read(&sent, &order, &dictionary)?;
    show("they read the queue:", if is_readable { "a piece of an order" } else { "noise" });

    let mut changed = sent.clone();
    changed[sent.len() / 2] ^= 1;
    show("they change one bit:", &shop.warehouse(&changed));

    // They know the dictionary, and seal with a key of their own.
    let mut stranger = Shop::open(&dictionary)?;
    stranger.send_all(&orders)?;
    let false_order = stranger.sender.pack(order.as_bytes())?;
    show("they write an order of their own:", &shop.warehouse(&false_order));

    show("the true order comes:", &shop.warehouse(&sent));
    show("they send the same one again:", &shop.warehouse(&sent));
    Ok(lines)
}

/// They look for a piece of the order, then try to open it: whoever holds the queue may well have the dictionary too.
pub fn can_be_read(sent: &[u8], order: &str, dictionary: &[u8]) -> Result<bool, Box<dyn Error>> {
    let limits = DecoderLimits::for_output(MAX_MESSAGE_BYTES);
    let dictionary = Dictionary::parse(dictionary)?;
    let is_opened =
        (0..sent.len()).any(|place| decompress(&sent[place..], &limits, Some(&dictionary)).is_ok());
    Ok(is_opened || order.as_bytes().windows(6).any(|word| holds(sent, word)))
}

fn holds(bytes: &[u8], word: &[u8]) -> bool {
    bytes.windows(word.len()).any(|part| part == word)
}

/// Stands for the messages of your service: about 300 bytes, alike but never the same.
pub fn order_message(number: u64) -> String {
    let scrambled = number.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let cents = scrambled % 100_000;
    let city = ["Lyon", "Lille", "Nantes", "Rennes", "Bordeaux"][(scrambled >> 20) as usize % 5];
    let status = ["created", "paid", "shipped", "delivered"][(scrambled >> 30) as usize % 4];
    format!(
        r#"{{"type":"order.updated","order_id":"{scrambled:016x}","customer":{{"id":{},"city":"{city}","country":"FR"}},"status":"{status}","amount":{{"currency":"EUR","value":"{}.{:02}"}},"items":[{{"sku":"SKU-{:05}","quantity":{}}}],"created_at":"2026-12-26T{:02}:{:02}:{:02}Z","source":"web","version":3}}"#,
        scrambled >> 44,
        cents / 100,
        cents % 100,
        (scrambled >> 8) % 100_000,
        1 + (scrambled >> 16) % 4,
        (scrambled >> 24) % 24,
        (scrambled >> 32) % 60,
        (scrambled >> 40) % 60,
    )
}
