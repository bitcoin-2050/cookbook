//! Ben, who may send a snapshot, a few files that are not true, and strangers.

use std::error::Error;
use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};
use bitcoin2050_snapshot::{ReadProgress, SnapshotCoin, SnapshotReader, write_sorted_snapshot};

use crate::attacker::{Attack, attack};
use crate::line::{PURPOSE, send, take};
use crate::receive::{LOCK, receive};
use crate::trusted::NodeAnswer;

const SNAPSHOT: &[u8] = include_bytes!("../../sample/utxo.dat");
const ANSWER: &str = include_str!("../../sample/utxo.json");
const OF_ANOTHER_DAY: &[u8] = include_bytes!("../what-moved/block-112.dat");

pub fn run() -> Result<Vec<String>, Box<dyn Error>> {
    let server = Server::start()?;
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: String| lines.push(format!("{what:<42}{outcome}"));

    let richer = with_one_richer_coin()?;
    show("a web site made one coin richer:", server.keep_from_a_web_site(&richer));
    show("ben sends the same false file:", server.from("ben", server.address, &richer)?);
    show(
        "ben sends the true file of another day:",
        server.from("ben", server.address, OF_ANOTHER_DAY)?,
    );
    let endless = [SNAPSHOT, &[0; 1_000]].concat();
    show("ben sends a file that does not end:", server.from("ben", server.address, &endless)?);
    show("a stranger sends the true file:", server.from("stranger", server.address, SNAPSHOT)?);
    show("somebody answers in place of the server:", server.attacked(Attack::Between(PURPOSE))?);
    server.attacked(Attack::Change)?;
    show("somebody changes one bit on the way:", format!("{} kept", server.kept()?));
    show("ben sends the true file:", server.from("ben", server.address, SNAPSHOT)?);
    show("in the folder:", format!("{} kept", server.kept()?));
    Ok(lines)
}

/// The work of somebody who knows the format: a whole file, where one coin has one satoshi more.
pub fn with_one_richer_coin() -> Result<Vec<u8>, Box<dyn Error>> {
    let mut reader = SnapshotReader::open(SNAPSHOT)?;
    let metadata = *reader.metadata();
    let mut coins = Vec::new();
    let mut entry = SnapshotCoin::empty();
    while reader.read_coin(&mut entry)? == ReadProgress::CoinRead {
        coins.push(entry.clone());
    }
    coins[0].coin.amount_sats += 1;
    Ok(write_sorted_snapshot(Vec::new(), &metadata, &mut coins)?)
}

/// A server that takes snapshots from ben, in a folder that goes away at the end.
struct Server {
    folder: PathBuf,
    address: SocketAddr,
    person: Person,
    answer: NodeAnswer,
}

impl Server {
    fn start() -> Result<Self, Box<dyn Error>> {
        let folder =
            std::env::temp_dir().join(format!("receive-snapshot-{:016x}", getrandom::u64()?));
        for inside in ["people", "snapshots"] {
            fs::create_dir_all(folder.join(inside))?;
        }
        let keys_of = |name: &str| new_key_files(folder.join(name));
        keys_of("ben")?;
        fs::copy(folder.join("ben.public"), folder.join("people/ben.public"))?;
        keys_of("stranger")?;
        let person = Person { name: "the server".to_owned(), ..keys_of("server")? };
        let answer = NodeAnswer::from_json(ANSWER)?;

        let own_key = folder.join("server.secret");
        let door = Door::new(
            PURPOSE,
            OwnKey::from_file(&own_key)?,
            PeopleInFolder::new(folder.join("people"))?,
        )?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let snapshots = folder.join("snapshots");
        thread::spawn(move || {
            serve(&listener, &Arc::new(door), move |_, sender| {
                // Those who are refused know it already.
                sender.ok().and_then(|sender| take(sender, Some(&answer), &snapshots).ok());
            })
        });
        Ok(Self { folder, address, person, answer })
    }

    fn keep_from_a_web_site(&self, file: &[u8]) -> String {
        let kept = receive(file, Some(&self.answer), &self.folder.join("snapshots"));
        kept.map_or_else(|error| error.to_string(), |kept| format!("{} coins", kept.coin_count))
    }

    /// What the sender learns.
    fn from(&self, name: &str, address: SocketAddr, file: &[u8]) -> Result<String, Box<dyn Error>> {
        let caller =
            Caller::new(PURPOSE, OwnKey::from_file(self.folder.join(format!("{name}.secret")))?);
        let sent = send(&address.to_string(), &caller, &self.person, file);
        Ok(sent.unwrap_or_else(|error| error.to_string()))
    }

    /// Ben sends the true file, and somebody is on the way.
    fn attacked(&self, kind: Attack) -> Result<String, Box<dyn Error>> {
        let line = TcpListener::bind("127.0.0.1:0")?;
        let (on_the_way, server) = (line.local_addr()?, self.address);
        let attacker = thread::spawn(move || attack(&line, server, kind).is_ok());
        let told = self.from("ben", on_the_way, SNAPSHOT)?;
        attacker.join().map_err(|_| "the attacker has stopped")?;
        Ok(told)
    }

    fn kept(&self) -> Result<usize, Box<dyn Error>> {
        let found = fs::read_dir(self.folder.join("snapshots"))?;
        Ok(found.flatten().filter(|file| file.file_name() != LOCK).count())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a demonstration: worth nothing to anybody
    }
}
