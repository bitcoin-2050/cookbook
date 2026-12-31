//! The till, the warehouse, and somebody on the way who tries everything.

use std::error::Error;
use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};

use crate::attacker::{Attack, attack};
use crate::on_the_way::Loot;
use crate::stock::{PURPOSE, answer, ask};

const ITEM: &str = "blue mug";
const LEFT: &str = "12";

/// The keys and the stock of the demonstration, in a folder that goes away at the end.
struct Shop {
    folder: PathBuf,
    address: SocketAddr,
    warehouse: Person,
    /// How many calls the warehouse answered.
    answered: Arc<AtomicUsize>,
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

    let answered_before = shop.answered.load(Ordering::SeqCst);
    shop.attacked(Attack::Replay, &till)?;
    // One for the till, and none for the call that was said again.
    let replays = shop.answered.load(Ordering::SeqCst) - answered_before - 1;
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
        let (stock, answered) = (folder.join("stock"), Arc::new(AtomicUsize::new(0)));
        let count = Arc::clone(&answered);
        thread::spawn(move || {
            serve(&listener, &Arc::new(door), move |_, till| {
                if till.and_then(|till| answer(till, &stock)).is_ok() {
                    count.fetch_add(1, Ordering::SeqCst);
                }
            })
        });
        let warehouse = Person { name: "the warehouse".to_owned(), ..warehouse };
        Ok(Self { folder, address, warehouse, answered })
    }

    fn keys(&self, name: &str) -> Result<Caller, Box<dyn Error>> {
        new_key_files(self.folder.join(name))?;
        Ok(Caller::new(PURPOSE, OwnKey::from_file(self.folder.join(format!("{name}.secret")))?))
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
