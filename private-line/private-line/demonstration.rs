//! The till, the warehouse, and somebody on the way who tries everything.

use std::error::Error;
use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};

use crate::attacker::{Attack, attack};
use crate::on_the_way::Loot;
use crate::stock::{PURPOSE, answer, ask};

const ITEM: &str = "blue mug";
const LEFT: &str = "12";
/// The calls that came before the one that is said again: the till alone, listened to, and with a bit changed.
const CALLS_BEFORE_THE_REPLAY: usize = 3;
/// The call of the till, and the same one said again.
const CALLS_OF_THE_REPLAY: usize = 2;
/// A warehouse that did not end a call after this long is broken.
const LONG_ENOUGH: Duration = Duration::from_secs(30);

/// The keys and the stock of the demonstration, in a folder that goes away at the end.
struct Shop {
    folder: PathBuf,
    address: SocketAddr,
    warehouse: Person,
    /// For each call that the warehouse has ended, whether it answered.
    ended_calls: Receiver<bool>,
}

pub fn run() -> Result<Vec<String>, Box<dyn Error>> {
    let shop = Shop::open()?;
    let till = shop.keys("till")?;
    fs::copy(shop.folder.join("till.public"), shop.folder.join("people/till.public"))?;
    let stranger = shop.keys("stranger")?;
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<28}{outcome}"));

    show("the till asks:", &shop.asks(shop.address, &till));

    let (answer, loot) = shop.attacked(Attack::Listen, &till)?;
    let was_read = loot.bytes.windows(ITEM.len()).any(|text| text == ITEM.as_bytes());
    show(
        "somebody listens:",
        &format!("{answer}, and they read {}", if was_read { ITEM } else { "nothing" }),
    );

    let (answer, _) = shop.attacked(Attack::Change, &till)?;
    let was_answered = answer == LEFT;
    show(
        "they change one bit:",
        if was_answered { &answer } else { "the call ends, without an answer" },
    );

    shop.count_answered(CALLS_BEFORE_THE_REPLAY)?;
    shop.attacked(Attack::Replay, &till)?;
    // One for the till, and none for the call that was said again.
    let answered = shop.count_answered(CALLS_OF_THE_REPLAY)?;
    let replays = answered.checked_sub(1).ok_or("the warehouse did not answer the till")?;
    show("they say it all again:", &format!("answered {replays} times"));

    show("they stand in the middle:", &shop.attacked(Attack::Between(PURPOSE), &till)?.0);
    show("they call with their key:", &shop.asks(shop.address, &stranger));
    show("the till asks again:", &shop.asks(shop.address, &till));
    Ok(lines)
}

impl Shop {
    fn open() -> Result<Self, Box<dyn Error>> {
        let folder = std::env::temp_dir().join(format!("private-line-{:016x}", getrandom::u64()?));
        fs::create_dir_all(folder.join("people"))?;
        fs::write(folder.join("stock"), format!("red mug: 7\n{ITEM}: {LEFT}\n"))?;
        let warehouse = new_key_files(folder.join("warehouse"))?;
        let own_key = folder.join("warehouse.secret");
        let door = Door::new(
            PURPOSE,
            OwnKey::from_file(&own_key)?,
            PeopleInFolder::new(folder.join("people"))?,
        )?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let stock = folder.join("stock");
        let (end_of_a_call, ended_calls) = channel();
        thread::spawn(move || {
            serve(&listener, &Arc::new(door), move |_, till| {
                let was_answered = till.and_then(|till| answer(till, &stock)).is_ok();
                end_of_a_call.send(was_answered).ok(); // the demonstration may be over
            })
        });
        let warehouse = Person { name: "the warehouse".to_owned(), ..warehouse };
        Ok(Self { folder, address, warehouse, ended_calls })
    }

    fn keys(&self, name: &str) -> Result<Caller, Box<dyn Error>> {
        new_key_files(self.folder.join(name))?;
        Ok(Caller::new(PURPOSE, OwnKey::from_file(self.folder.join(format!("{name}.secret")))?))
    }

    /// How many of the next `calls` the warehouse answered, once it has ended them all: the caller has its answer a little before.
    fn count_answered(&self, calls: usize) -> Result<usize, Box<dyn Error>> {
        let mut answered = 0;
        for _ in 0..calls {
            if self.ended_calls.recv_timeout(LONG_ENOUGH)? {
                answered += 1;
            }
        }
        Ok(answered)
    }

    /// What the caller learns, or why it learns nothing.
    fn asks(&self, address: SocketAddr, caller: &Caller) -> String {
        ask(&address.to_string(), caller, &self.warehouse, ITEM)
            .unwrap_or_else(|error| error.to_string())
    }

    /// The till calls, and the attacker is on the way. Gives what each learned.
    fn attacked(&self, kind: Attack, caller: &Caller) -> Result<(String, Loot), Box<dyn Error>> {
        let line = TcpListener::bind("127.0.0.1:0")?;
        let (on_the_way, target) = (line.local_addr()?, self.address);
        let attacker =
            thread::spawn(move || attack(&line, target, kind).map_err(|error| error.to_string()));
        let answer = self.asks(on_the_way, caller);
        let loot = attacker.join().map_err(|_| "the attacker has stopped")??;
        Ok((answer, loot))
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a demonstration: worth nothing to anybody
    }
}
