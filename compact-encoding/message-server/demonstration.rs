//! Two web servers that share a value, and somebody on the way who tries everything.

use std::error::Error;
use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};

use crate::attacker::{Attack, Attacker};
use crate::messages::{Answer, Entry, Request};
use crate::on_the_way::Loot;
use crate::talk::{Client, PURPOSE, answer_all};
use crate::values::Values;

const SHOW: &str = "show of 8 pm";

pub fn run() -> Result<Vec<String>, Box<dyn Error>> {
    let cinema = Cinema::open()?;
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<32}{outcome}"));

    // Both have read that nobody has said anything of this show.
    show("web-1 sells the last seat:", &cinema.asks("web-1", cinema.address, set("full", 0))?);
    show("web-2 sells it as well:", &cinema.asks("web-2", cinema.address, set("full", 0))?);
    show("web-2 asks:", &cinema.asks("web-2", cinema.address, get)?);

    let (answer, loot) = cinema.attacked(Attack::Listen, get)?;
    let was_read = loot.bytes.windows(SHOW.len()).any(|text| text == SHOW.as_bytes());
    let read = if was_read { SHOW } else { "nothing" };
    show("somebody listens:", &format!("{answer}, and they read {read}"));

    cinema.attacked(Attack::Change, set("open", 1))?;
    show("they change one bit:", &format!("still {}", cinema.value()?));

    cinema.attacked(Attack::Replay, set("open", 1))?;
    // One change for web-1, and none for the call that was said again.
    show("they say a true call again:", &cinema.value()?);

    show("they answer in our place:", &cinema.attacked(Attack::Between(PURPOSE), get)?.0);
    show("they ask with their own key:", &cinema.asks("stranger", cinema.address, set("free", 2))?);
    Ok(lines)
}

fn get(client: &mut Client) -> Result<Option<Entry>, Box<dyn Error>> {
    client.get(SHOW)
}

/// Over the value whose change is `seen`.
fn set(
    value: &str,
    seen: u64,
) -> impl FnOnce(&mut Client) -> Result<Option<Entry>, Box<dyn Error>> {
    move |client| client.set(SHOW, value, seen).map(Some)
}

/// The keys and the values of the demonstration, in a folder that goes away at the end.
struct Cinema {
    folder: PathBuf,
    address: SocketAddr,
    server: Person,
    values: Arc<Mutex<Values>>,
}

impl Cinema {
    fn open() -> Result<Self, Box<dyn Error>> {
        let folder =
            std::env::temp_dir().join(format!("message-server-{:016x}", getrandom::u64()?));
        fs::create_dir_all(folder.join("people"))?;
        let keys_of = |name: &str| new_key_files(folder.join(name));
        for name in ["web-1", "web-2"] {
            keys_of(name)?;
            let file = format!("{name}.public");
            fs::copy(folder.join(&file), folder.join("people").join(&file))?;
        }
        keys_of("stranger")?;
        let server = Person { name: "our server".to_owned(), ..keys_of("server")? };

        let people = PeopleInFolder::new(folder.join("people"))?;
        let own_key = folder.join("server.secret");
        let list = Arc::new(Door::new(PURPOSE, OwnKey::from_file(&own_key)?, people)?);
        let values = Arc::new(Mutex::new(Values::open(&folder.join("values"))?));
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let (own_list, own_values) = (Arc::clone(&list), Arc::clone(&values));
        thread::spawn(move || {
            serve(&listener, &list, move |_, line| {
                // Those who are refused know it already.
                line.and_then(|line| answer_all(line, &own_list, &own_values, |_| ())).ok();
            })
        });
        Ok(Self { folder, address, server, values })
    }

    /// What this program learns, or why it learns nothing.
    fn asks(
        &self,
        name: &str,
        address: SocketAddr,
        question: impl FnOnce(&mut Client) -> Result<Option<Entry>, Box<dyn Error>>,
    ) -> Result<String, Box<dyn Error>> {
        let caller =
            Caller::new(PURPOSE, OwnKey::from_file(self.folder.join(format!("{name}.secret")))?);
        let mut client = Client::new(&address.to_string(), caller, self.server.clone());
        Ok(question(&mut client)
            .map_or_else(|error| error.to_string(), |entry| shown(entry.as_ref())))
    }

    /// Web-1 asks, and the attacker is on the way.
    fn attacked(
        &self,
        kind: Attack,
        question: impl FnOnce(&mut Client) -> Result<Option<Entry>, Box<dyn Error>>,
    ) -> Result<(String, Loot), Box<dyn Error>> {
        let line = TcpListener::bind("127.0.0.1:0")?;
        let (on_the_way, target) = (line.local_addr()?, self.address);
        // Before web-1 calls: they wait for an answer five seconds, and no more.
        let attacker = Attacker::ready(kind)?;
        let attacker =
            thread::spawn(move || attacker.take(&line, target).map_err(|error| error.to_string()));
        let answer = self.asks("web-1", on_the_way, question)?;
        let loot = attacker.join().map_err(|_| "the attacker has stopped")??;
        Ok((answer, loot))
    }

    /// The truth, without going through the line.
    fn value(&self) -> Result<String, Box<dyn Error>> {
        let mut values = self.values.lock().unwrap_or_else(PoisonError::into_inner);
        match values.answer(Request::Get { name: SHOW.to_owned() })? {
            Answer::Value(entry) => Ok(shown(Some(&entry))),
            _ => Ok(shown(None)),
        }
    }
}

fn shown(entry: Option<&Entry>) -> String {
    match entry {
        Some(Entry { value, change, .. }) => format!("{value}, change {change}"),
        None => "nothing".to_owned(),
    }
}

impl Drop for Cinema {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a demonstration: worth nothing to anybody
    }
}
