//! A queue, an office that sends jobs, a worker, somebody on the way between them who tries everything, and a thief.

use std::error::Error;
use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use bitcoin2050_private_line::{
    Caller, Door, KnownPeer, OwnKey, PeopleInFolder, Person, new_key_files,
};

use crate::attacker::{Attack, attack};
use crate::on_the_way::Loot;
use crate::service::{PURPOSE, Service, ask, ask_on};

/// The keys and the journal of a queue, in a folder that goes away at the end.
pub struct Workshop {
    pub folder: PathBuf,
    pub address: SocketAddr,
    pub queue: Person,
    /// What the queue says of those who are sent away.
    pub told: Arc<Mutex<Vec<String>>>,
}

pub fn run() -> Result<Vec<String>, Box<dyn Error>> {
    let workshop = Workshop::open("demonstration", &["office"])?;
    let office = workshop.keys_of_a_person("office")?;
    let worker = workshop.keys_of_a_person("ana")?;
    let stranger = workshop.keys("stranger")?;
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<41}{outcome}"));

    for job in ["export 1 60", "invoices 90 30 export", "mail 5 10"] {
        show(&format!("the office sends {job}:"), &workshop.asks(&office, &format!("add {job}")));
    }
    show("ana asks what is next:", &workshop.asks(&worker, "next"));

    let (_, loot) = workshop.attacked(Attack::Listen, &worker, "list")?;
    let was_read = loot.bytes.windows(8).any(|text| text == b"invoices");
    show(
        "somebody listens to the list:",
        if was_read { "they read it" } else { "they read nothing" },
    );
    let (answer, _) = workshop.attacked(Attack::Change, &worker, "done export")?;
    let was_noted = answer == "noted";
    show("they change one bit of a `done`:", if was_noted { "noted" } else { "the call ends" });
    workshop.attacked(Attack::Replay, &office, "add report 7 7")?;
    let count = workshop.asks(&worker, "list").matches("report").count();
    show("they say an `add` again:", &format!("the queue has {count} report"));
    show(
        "they stand in the middle:",
        &workshop.attacked(Attack::Between(PURPOSE), &worker, "next")?.0,
    );
    show("they ask with their own key:", &workshop.asks(&stranger, "next"));

    show("ana says that the export is done:", &workshop.asks(&worker, "done export"));
    show("ana asks what is next:", &workshop.asks(&worker, "next"));

    // The computer of ana is stolen, with the key in it.
    let mut line = worker.call(&workshop.address.to_string(), &workshop.queue)?;
    show("a thief sends a job with the key of ana:", &asked(&mut line, "add wipe 999 1"));
    fs::remove_file(workshop.folder.join("people/ana.public"))?;
    show("we take ana.public away, and they go on:", &asked(&mut line, "next"));
    Ok(lines)
}

/// On a line that stays open.
pub fn asked(line: &mut KnownPeer, question: &str) -> String {
    ask_on(line, question).unwrap_or_else(|error| error.to_string())
}

impl Workshop {
    /// `senders` may send jobs, once they have a key.
    pub fn open(name: &str, senders: &[&str]) -> Result<Self, Box<dyn Error>> {
        Self::open_on(name, senders, "")
    }

    /// With a journal that has lines already.
    pub fn open_on(name: &str, senders: &[&str], journal: &str) -> Result<Self, Box<dyn Error>> {
        let folder =
            std::env::temp_dir().join(format!("job-queue-{:016x}-{name}", getrandom::u64()?));
        fs::create_dir_all(folder.join("people"))?;
        fs::write(folder.join("journal"), journal)?;
        let queue = new_key_files(folder.join("queue"))?;
        let queue = Person { name: "the queue".to_owned(), ..queue };
        let address = SocketAddr::from(([127, 0, 0, 1], 0));
        let mut workshop = Self { folder, address, queue, told: Arc::default() };
        workshop.start(senders)?;
        Ok(workshop)
    }

    fn start(&mut self, senders: &[&str]) -> Result<(), Box<dyn Error>> {
        let own_key = self.folder.join("queue.secret");
        let door = Door::new(
            PURPOSE,
            OwnKey::from_file(&own_key)?,
            PeopleInFolder::new(self.folder.join("people"))?,
        )?;
        let service = Service::open(&self.folder.join("journal"), senders)?;
        let listener = TcpListener::bind(self.address)?;
        self.address = listener.local_addr()?;
        let told = Arc::clone(&self.told);
        let say = move |words| told.lock().unwrap_or_else(PoisonError::into_inner).push(words);
        thread::spawn(move || crate::answer_everybody(&listener, door, service, say));
        Ok(())
    }

    pub fn keys(&self, name: &str) -> Result<Caller, Box<dyn Error>> {
        new_key_files(self.folder.join(name))?;
        Ok(Caller::new(PURPOSE, OwnKey::from_file(self.folder.join(format!("{name}.secret")))?))
    }

    /// Somebody of the list.
    pub fn keys_of_a_person(&self, name: &str) -> Result<Caller, Box<dyn Error>> {
        let key = self.keys(name)?;
        let public = format!("{name}.public");
        fs::copy(self.folder.join(&public), self.folder.join("people").join(&public))?;
        Ok(key)
    }

    /// What the queue answers, or why it does not.
    pub fn asks(&self, caller: &Caller, question: &str) -> String {
        self.asks_at(self.address, caller, question)
    }

    fn asks_at(&self, address: SocketAddr, caller: &Caller, question: &str) -> String {
        ask(&address.to_string(), caller, &self.queue, question)
            .unwrap_or_else(|error| error.to_string())
    }

    /// The worker calls, and the attacker is on the way. Gives what each learned.
    fn attacked(
        &self,
        kind: Attack,
        caller: &Caller,
        question: &str,
    ) -> Result<(String, Loot), Box<dyn Error>> {
        let line = TcpListener::bind("127.0.0.1:0")?;
        let (on_the_way, target) = (line.local_addr()?, self.address);
        let attacker =
            thread::spawn(move || attack(&line, target, kind).map_err(|error| error.to_string()));
        let answer = self.asks_at(on_the_way, caller, question);
        let loot = attacker.join().map_err(|_| "the attacker has stopped")??;
        Ok((answer, loot))
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a demonstration: worth nothing to anybody
    }
}
