//! A server, a follower, and somebody on the way who tries everything.

use std::error::Error;
use std::fs;
use std::io::Read;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use bitcoin2050_private_line::{
    Caller, Door, KnownPeer, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};
use bitcoin2050_zstd::stream::read::Decoder;

use crate::attacker::{Attack, attack};
use crate::on_the_way::Loot;
use crate::prices::{Follower, PURPOSE, PriceSender};

const TICKS: u64 = 1_000;
const TRADES_PER_TICK: u64 = 10;
/// The calls that came before the one that is said again: listened to, and with a bit changed.
const CALLS_BEFORE_THE_REPLAY: usize = 2;
/// The call of Ana, and the same one said again.
const CALLS_OF_THE_REPLAY: usize = 2;
/// A server that did not end a call after this long is broken.
const LONG_ENOUGH: Duration = Duration::from_secs(30);

/// The keys of the demonstration, in a folder that goes away at the end.
pub struct Market {
    folder: PathBuf,
    pub address: SocketAddr,
    pub server: Person,
    /// For each call that the server has ended, whether the follower was let in.
    ended_calls: Receiver<bool>,
}

pub fn run() -> Result<Vec<String>, Box<dyn Error>> {
    let market = Market::open()?;
    let (ana, stranger) = (market.follower("ana")?, market.keys("stranger")?);
    let mut lines = Vec::new();

    let (prices, loot) = market.attacked(Attack::Listen, &ana)?;
    let plain_bytes: usize = all_trades().iter().map(|trade| trade.len() + 1).sum();
    let times = plain_bytes as f64 / loot.bytes.len() as f64;
    lines.push(format!("{} trades: {plain_bytes} bytes", TICKS * TRADES_PER_TICK));
    lines.push(format!("encrypted, on the line: more than {}× less", times.floor()));
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<28}{outcome}"));
    show("ana follows:", &prices);

    let was_read = can_be_opened(&loot.bytes);
    show("somebody listens:", if was_read { "they read the trades" } else { "they read nothing" });
    let (prices, _) = market.attacked(Attack::Change, &ana)?;
    let has_come = prices.ends_with("trades came");
    show("they change one bit:", if has_come { &prices } else { "the call ends, without a price" });

    market.count_let_in(CALLS_BEFORE_THE_REPLAY)?;
    market.attacked(Attack::Replay, &ana)?;
    // One for Ana, and none for the call that was said again.
    let let_in = market.count_let_in(CALLS_OF_THE_REPLAY)?;
    let replays = let_in.checked_sub(1).ok_or("the server did not let Ana in")?;
    show("they say it all again:", &format!("let in {replays} times"));
    show("they stand in the middle:", &market.attacked(Attack::Between(PURPOSE), &ana)?.0);
    show("they call with their key:", &market.follows(market.address, &stranger));
    show("ana follows again:", &market.follows(market.address, &ana));
    Ok(lines)
}

impl Market {
    pub fn open() -> Result<Self, Box<dyn Error>> {
        let folder = std::env::temp_dir().join(format!("live-prices-{:016x}", getrandom::u64()?));
        fs::create_dir_all(folder.join("followers"))?;
        let server = new_key_files(folder.join("server"))?;
        let own_key = folder.join("server.secret");
        let door = Door::new(
            PURPOSE,
            OwnKey::from_file(&own_key)?,
            PeopleInFolder::new(folder.join("followers"))?,
        )?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let (end_of_a_call, ended_calls) = channel();
        thread::spawn(move || {
            serve(&listener, &Arc::new(door), move |_, follower| {
                let was_let_in = follower.is_ok();
                if let Ok(follower) = follower {
                    send_all(follower).ok(); // a follower that leaves is no failure
                }
                end_of_a_call.send(was_let_in).ok(); // the demonstration may be over
            })
        });
        let server = Person { name: "the server".to_owned(), ..server };
        Ok(Self { folder, address, server, ended_calls })
    }

    pub fn keys(&self, name: &str) -> Result<Caller, Box<dyn Error>> {
        new_key_files(self.folder.join(name))?;
        Ok(Caller::new(PURPOSE, OwnKey::from_file(self.secret(name))?))
    }

    pub fn secret(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}.secret"))
    }

    pub fn follower(&self, name: &str) -> Result<Caller, Box<dyn Error>> {
        let key = self.keys(name)?;
        let public = format!("{name}.public");
        fs::copy(self.folder.join(&public), self.followers().join(&public))?;
        Ok(key)
    }

    /// How many of the next `calls` were let in, once the server has ended them all: one that is said again may be let in a little later.
    fn count_let_in(&self, calls: usize) -> Result<usize, Box<dyn Error>> {
        let mut let_in = 0;
        for _ in 0..calls {
            if self.ended_calls.recv_timeout(LONG_ENOUGH)? {
                let_in += 1;
            }
        }
        Ok(let_in)
    }

    /// The public keys of those who may follow.
    pub fn followers(&self) -> PathBuf {
        self.folder.join("followers")
    }

    /// How many trades came, all of them right, or why none did.
    pub fn follows(&self, address: SocketAddr, caller: &Caller) -> String {
        match self.trades(address, caller) {
            Ok(trades) if trades == all_trades() => format!("{} trades came", trades.len()),
            Ok(_) => "other trades came".to_owned(),
            Err(error) => error.to_string(),
        }
    }

    pub fn trades(
        &self,
        address: SocketAddr,
        caller: &Caller,
    ) -> Result<Vec<String>, Box<dyn Error>> {
        let server = caller.call(&address.to_string(), &self.server)?;
        let mut follower = Follower::new(server)?;
        let mut trades = Vec::new();
        while let Some(trade) = follower.next_message()? {
            trades.push(trade);
        }
        Ok(trades)
    }

    /// Ana calls, and the attacker is on the way. Gives what each learned.
    fn attacked(&self, kind: Attack, caller: &Caller) -> Result<(String, Loot), Box<dyn Error>> {
        let line = TcpListener::bind("127.0.0.1:0")?;
        let (on_the_way, target) = (line.local_addr()?, self.address);
        let attacker =
            thread::spawn(move || attack(&line, target, kind).map_err(|error| error.to_string()));
        let outcome = self.follows(on_the_way, caller);
        let loot = attacker.join().map_err(|_| "the attacker has stopped")??;
        Ok((outcome, loot))
    }
}

impl Drop for Market {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a demonstration: worth nothing to anybody
    }
}

fn send_all(follower: KnownPeer) -> Result<(), Box<dyn Error>> {
    let mut sender = PriceSender::new(follower)?;
    for tick in 0..TICKS {
        sender.send(&trades_of(tick))?;
    }
    sender.close()
}

fn all_trades() -> Vec<String> {
    (0..TICKS).flat_map(trades_of).collect()
}

/// What somebody who kept every byte can do: look for the start of a zstd stream, and open it.
pub fn can_be_opened(bytes: &[u8]) -> bool {
    const ZSTD_START: &[u8] = &[0x28, 0xB5, 0x2F, 0xFD];
    const WORD: &[u8] = br#""type":"trade""#;
    let places = (0..bytes.len()).filter(|place| bytes[*place..].starts_with(ZSTD_START));
    places.into_iter().any(|place| {
        let mut opened = Vec::new();
        // An error in the middle leaves what came before it.
        Decoder::new(&bytes[place..]).take(1_000).read_to_end(&mut opened).ok();
        opened.windows(WORD.len()).any(|text| text == WORD)
    })
}

/// Stands for what is ready at each moment in your service.
pub fn trades_of(tick: u64) -> Vec<String> {
    (tick * TRADES_PER_TICK..(tick + 1) * TRADES_PER_TICK).map(trade).collect()
}

fn trade(number: u64) -> String {
    let scrambled = number.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let pair = ["BTC-EUR", "BTC-USD", "BTC-JPY"][(scrambled >> 40) as usize % 3];
    let (price, quantity) = (80_000 + scrambled % 1_000, scrambled >> 20 & 0xFFFF);
    format!(
        r#"{{"type":"trade","sequence":{number},"pair":"{pair}","price":"{price}.{:02}","quantity":"0.{quantity:05}","side":"{}"}}"#,
        (scrambled >> 30) % 100,
        if scrambled >> 50 & 1 == 0 { "buy" } else { "sell" },
    )
}
