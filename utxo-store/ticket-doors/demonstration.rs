//! An evening in a few seconds: a hall, two doors, a copied ticket, and somebody on the Wi-Fi who tries everything.

use std::error::Error;
use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};

use crate::attacker::{Attack, attack};
use crate::doors::{Order, PURPOSE, Scanner, UNANSWERED, answer_door};
use crate::hall::Hall;
use crate::on_the_way::Loot;
use crate::things::Things;

const TICKET: &str = "K7QM3F0T";
const OTHER_TICKET: &str = "9XBA52WE";

pub fn run() -> Result<Vec<String>, Box<dyn Error>> {
    let evening = Evening::begin()?;
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<38}{outcome}"));

    show("ana, at the north door:", &evening.enter("north", evening.address, TICKET)?);
    let copy = evening.enter("south", evening.address, TICKET)?;
    let copy = copy.split(" for ").next().unwrap_or_default();
    show("a copy of her ticket, at the south:", copy);

    let (answer, loot) = evening.attacked(Attack::Listen, OTHER_TICKET)?;
    let was_read =
        loot.bytes.windows(OTHER_TICKET.len()).any(|text| text == OTHER_TICKET.as_bytes());
    let read = if was_read { OTHER_TICKET } else { "nothing" };
    show("somebody listens to the Wi-Fi:", &format!("{answer}, and they read {read}"));

    evening.leave_all()?;
    let (answer, _) = evening.attacked(Attack::Change, TICKET)?;
    let is_open = answer == "welcome";
    show("they change one bit:", if is_open { "welcome" } else { "the door stays closed" });

    evening.attacked(Attack::Replay, TICKET)?;
    evening.leave_all()?;
    // The recorded call was sent again after the true one: did it let a second person in?
    let inside = evening.hall.list()?.len();
    show("they send a true scan again:", &format!("{inside} let in"));

    show(
        "they answer in place of the hall:",
        &evening.attacked(Attack::Between(PURPOSE), TICKET)?.0,
    );
    show(
        "they come with a door of their own:",
        &evening.enter("stranger", evening.address, TICKET)?,
    );
    Ok(lines)
}

/// Keys, tickets and a hall that answers, in a folder that goes away at the end.
struct Evening {
    folder: PathBuf,
    address: SocketAddr,
    person: Person,
    hall: Arc<Hall>,
}

impl Evening {
    fn begin() -> Result<Self, Box<dyn Error>> {
        let folder = std::env::temp_dir().join(format!("ticket-doors-{:016x}", getrandom::u64()?));
        fs::create_dir_all(folder.join("doors"))?;
        let keys_of = |name: &str| new_key_files(folder.join(name));
        for door in ["north", "south"] {
            keys_of(door)?;
            let file = format!("{door}.public");
            fs::copy(folder.join(&file), folder.join("doors").join(&file))?;
        }
        keys_of("stranger")?;
        let person = Person { name: "the hall".to_owned(), ..keys_of("hall")? };

        let hall = Hall::open(&folder.join("inside"), &format!("{TICKET}\n{OTHER_TICKET}\n"))?;
        let hall = Arc::new(hall);
        let list = PeopleInFolder::new(folder.join("doors"))?;
        let list =
            Arc::new(Door::new(PURPOSE, OwnKey::from_file(folder.join("hall.secret"))?, list)?);
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let (served, served_list) = (Arc::clone(&hall), Arc::clone(&list));
        thread::spawn(move || {
            serve(&listener, &list, move |_, line| {
                // Those who are refused know it already.
                line.and_then(|line| answer_door(line, &served_list, &served, |_| ())).ok();
            })
        });
        Ok(Self { folder, address, person, hall })
    }

    /// What this door shows for a ticket. `address` is that of the hall, or of somebody on the way.
    fn enter(
        &self,
        door: &str,
        address: SocketAddr,
        ticket: &str,
    ) -> Result<String, Box<dyn Error>> {
        let caller =
            Caller::new(PURPOSE, OwnKey::from_file(self.folder.join(format!("{door}.secret")))?);
        let unanswered =
            Things::open_or_make(&self.folder.join(format!("{door}-scans")), UNANSWERED)?;
        let hall = self.person.clone();
        let mut scanner = Scanner::new(&address.to_string(), caller, hall, unanswered);
        let verdict = scanner.ask(Order::Enter, ticket);
        Ok(verdict.map_or_else(|error| error.to_string(), |verdict| verdict.text))
    }

    fn leave_all(&self) -> Result<(), Box<dyn Error>> {
        for ticket in self.hall.list()? {
            self.hall.leave(&ticket, [0; 16])?;
        }
        Ok(())
    }

    /// The north door reads a ticket, and the attacker is on the way.
    fn attacked(&self, kind: Attack, ticket: &str) -> Result<(String, Loot), Box<dyn Error>> {
        let line = TcpListener::bind("127.0.0.1:0")?;
        let (on_the_way, hall) = (line.local_addr()?, self.address);
        let attacker =
            thread::spawn(move || attack(&line, hall, kind).map_err(|error| error.to_string()));
        let answer = self.enter("north", on_the_way, ticket)?;
        let loot = attacker.join().map_err(|_| "the attacker has stopped")??;
        Ok((answer, loot))
    }
}

impl Drop for Evening {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a demonstration: worth nothing to anybody
    }
}
