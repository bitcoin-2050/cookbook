//! A depot, a bus that comes home, and somebody on the Wi-Fi of the yard who tries everything.

use std::error::Error;
use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};

use crate::answer_a_bus;
use crate::attacker::{Attack, attack};
use crate::night::{Depot, OnBoard, PURPOSE, come_home};
use crate::on_the_way::Loot;

/// A card that the bus saw today: whoever listens looks for it.
pub const CARD: &str = "04a1b2c3d4e5f680";
/// The memory of the validator: the fares and one pack of blocked cards fit with their tables, the second pack does not.
pub const ROOM_BYTES: i64 = 150;

/// The keys, the catalogue and the journals of the demonstration, in a folder that goes away at the end.
pub struct Yard {
    pub folder: PathBuf,
    pub address: SocketAddr,
    pub depot: Person,
}

pub fn run() -> Result<Vec<String>, Box<dyn Error>> {
    let yard = Yard::open("demonstration")?;
    let bus = yard.keys("bus-4012", true)?;
    let stranger = yard.keys("stranger", false)?;
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<28}{outcome}"));

    show("the bus comes home:", &yard.comes_home(yard.address, &bus, 5));

    let (home, loot) = yard.attacked(Attack::Listen, &bus, 6)?;
    let was_read = loot.bytes.windows(CARD.len()).any(|text| text == CARD.as_bytes());
    show(
        "somebody listens:",
        &format!("{home}, and they read {}", if was_read { CARD } else { "no card" }),
    );

    let (home, _) = yard.attacked(Attack::Change, &bus, 7)?;
    let kept = yard.lines_kept("bus-4012");
    let outcome = if home.starts_with("the depot has") { home } else { "the call ends".to_owned() };
    show("they change one bit:", &format!("{outcome}; the journal keeps its {kept} lines"));

    yard.attacked(Attack::Replay, &bus, 8)?;
    // The bus itself brought validations 7 and 8: what was said again must add nothing to them.
    let more = yard.lines_kept("bus-4012").saturating_sub(8);
    show("they say it all again:", &format!("{more} lines more in the journal"));

    show("they stand in the middle:", &yard.attacked(Attack::Between(PURPOSE), &bus, 8)?.0);
    show("a stranger calls:", &yard.comes_home(yard.address, &stranger, 8));
    show("the bus comes home again:", &yard.comes_home(yard.address, &bus, 9));
    Ok(lines)
}

impl Yard {
    pub fn open(name: &str) -> Result<Self, Box<dyn Error>> {
        let folder =
            std::env::temp_dir().join(format!("night-sync-{name}-{:016x}", getrandom::u64()?));
        fs::create_dir_all(folder.join("buses"))?;
        fs::create_dir_all(folder.join("catalogue/packs"))?;
        let packs = [
            ("fares", 5000, "zones", "single 190\nday 480\nmonth 6500\n"),
            ("zones", 0, "", "zone 1: stops 1-40\nzone 2: stops 41-90\n"),
            ("table-a", 0, "", "range 04a1 keys v2\n"),
            ("blocked-a-1", 9000, "table-a", "04a1b2c3d4e50001\n04a1b2c3d4e50002\n"),
            (
                "blocked-a-2",
                300,
                "table-a",
                "04a1b2c3d4e50003\n04a1b2c3d4e50004\n04a1b2c3d4e50005\n",
            ),
        ];
        let mut catalogue = vec!["name,worth,needs".to_owned()];
        for (name, worth, needs, content) in packs {
            catalogue.push(format!("{name},{worth},{needs}"));
            fs::write(folder.join(format!("catalogue/packs/{name}.txt")), content)?;
        }
        fs::write(folder.join("catalogue/catalogue.csv"), catalogue.join("\n") + "\n")?;
        let depot_person = new_key_files(folder.join("depot"))?;
        let door = Door::new(
            PURPOSE,
            OwnKey::from_file(folder.join("depot.secret"))?,
            PeopleInFolder::new(folder.join("buses"))?,
        )?;
        let depot = Arc::new(Depot::open(&folder.join("journals"), &folder.join("catalogue"))?);
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        thread::spawn(move || {
            serve(&listener, &Arc::new(door), move |address, bus| {
                answer_a_bus(&depot, address, bus);
            })
        });
        Ok(Self { folder, address, depot: Person { name: "the depot".to_owned(), ..depot_person } })
    }

    /// Keys for somebody, whom the depot knows or not.
    pub fn keys(&self, name: &str, is_known: bool) -> Result<Caller, Box<dyn Error>> {
        new_key_files(self.folder.join(name))?;
        if is_known {
            let public = format!("{name}.public");
            fs::copy(self.folder.join(&public), self.folder.join("buses").join(&public))?;
        }
        Ok(Caller::new(PURPOSE, OwnKey::from_file(self.folder.join(format!("{name}.secret")))?))
    }

    /// The first validations of a day: a number, a time, a card, a line, a stop, and whether the door opened.
    pub fn day(count: u64) -> String {
        let lines: Vec<String> = (1..=count)
            .map(|number| {
                format!(
                    "{number},{},{CARD},12,{:02},ok\n",
                    1_798_430_400 + number * 37,
                    number % 40
                )
            })
            .collect();
        lines.concat()
    }

    /// The bus calls with the `validations` first lines of its day. What it has at the end, or why it has nothing new.
    pub fn comes_home(&self, address: SocketAddr, bus: &Caller, validations: u64) -> String {
        let home = || {
            let on_board = OnBoard::open(&self.folder.join("on-board"))?;
            let line =
                bus.call(&address.to_string(), &self.depot).map_err(|error| error.to_string())?;
            come_home(line, &Self::day(validations), ROOM_BYTES, &on_board)
        };
        match home() {
            Ok(home) => format!(
                "the depot has {} validations, {} packs on board, {} bytes",
                home.depot_has_up_to,
                home.packs.len(),
                home.bytes
            ),
            Err(reason) => reason,
        }
    }

    /// The bus calls, and the attacker is on the way. What each has at the end.
    pub fn attacked(
        &self,
        kind: Attack,
        bus: &Caller,
        validations: u64,
    ) -> Result<(String, Loot), Box<dyn Error>> {
        let line = TcpListener::bind("127.0.0.1:0")?;
        let (on_the_way, target) = (line.local_addr()?, self.address);
        let attacker =
            thread::spawn(move || attack(&line, target, kind).map_err(|error| error.to_string()));
        let home = self.comes_home(on_the_way, bus, validations);
        let loot = attacker.join().map_err(|_| "the attacker has stopped")??;
        Ok((home, loot))
    }

    /// How many validations of this bus the depot keeps.
    pub fn lines_kept(&self, bus: &str) -> usize {
        fs::read_to_string(self.folder.join(format!("journals/{bus}.csv")))
            .map_or(0, |text| text.lines().count())
    }
}

impl Drop for Yard {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a demonstration: worth nothing to anybody
    }
}
