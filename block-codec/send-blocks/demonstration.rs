//! Two computers, blocks to copy, and somebody on the way who tries everything.

use std::error::Error;
use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use bitcoin2050_private_line::{
    Caller, Door, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};

use crate::attacker::{Attack, attack};
use crate::copy::copy_missing;
use crate::counted::blocks as counted;
use crate::served::{Blocks, PURPOSE};

/// The computer that has the blocks, and the keys of all, in a folder that goes away at the end.
pub struct House {
    pub folder: PathBuf,
    pub address: SocketAddr,
    server: Person,
}

pub fn run(list: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let house = House::open(Blocks::open(list)?)?;
    let (friend, stranger) = (house.friend("explorer")?, house.keys("stranger")?);
    let mut lines = Vec::new();
    let mut show = |what: &str, outcome: &str| lines.push(format!("{what:<28}{outcome}"));

    show("the copy:", &house.copies(house.address, &friend, "first"));
    show("the same one again:", &house.copies(house.address, &friend, "first"));
    let changed = house.attacked(Attack::Change, &friend, "changed")?;
    let has_come = changed.ends_with(" came");
    show(
        "somebody changes one bit:",
        if has_come { &changed } else { "the call ends, without a block" },
    );
    show(
        "they stand in the middle:",
        &house.attacked(Attack::Between(PURPOSE), &friend, "between")?,
    );
    show("they call with their key:", &house.copies(house.address, &stranger, "stranger"));
    Ok(lines)
}

impl House {
    pub fn open(blocks: Blocks) -> Result<Self, Box<dyn Error>> {
        let folder = std::env::temp_dir().join(format!("send-blocks-{:016x}", getrandom::u64()?));
        fs::create_dir_all(folder.join("people"))?;
        let server = new_key_files(folder.join("server"))?;
        let own_key = folder.join("server.secret");
        let door = Door::new(
            PURPOSE,
            OwnKey::from_file(&own_key)?,
            PeopleInFolder::new(folder.join("people"))?,
        )?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        thread::spawn(move || {
            serve(&listener, &Arc::new(door), move |_, peer| {
                if let Ok(peer) = peer {
                    blocks.give_to(peer).ok(); // somebody who leaves is no failure
                }
            })
        });
        Ok(Self { folder, address, server: Person { name: "the server".to_owned(), ..server } })
    }

    pub fn keys(&self, name: &str) -> Result<Caller, Box<dyn Error>> {
        new_key_files(self.folder.join(name))?;
        Ok(Caller::new(PURPOSE, OwnKey::from_file(self.folder.join(format!("{name}.secret")))?))
    }

    pub fn friend(&self, name: &str) -> Result<Caller, Box<dyn Error>> {
        let key = self.keys(name)?;
        let public = format!("{name}.public");
        fs::copy(self.folder.join(&public), self.folder.join("people").join(&public))?;
        Ok(key)
    }

    /// What the copy says, or why there is none.
    pub fn copies(&self, address: SocketAddr, caller: &Caller, name: &str) -> String {
        let copied = caller
            .call(&address.to_string(), &self.server)
            .map_err(Into::into)
            .and_then(|peer| copy_missing(peer, &self.folder.join(name)));
        match copied {
            Ok(copied) => {
                format!("{} here already, {} came", counted(copied.already_here), copied.came)
            }
            Err(error) => error.to_string(),
        }
    }

    fn attacked(
        &self,
        kind: Attack,
        caller: &Caller,
        name: &str,
    ) -> Result<String, Box<dyn Error>> {
        let line = TcpListener::bind("127.0.0.1:0")?;
        let (on_the_way, target) = (line.local_addr()?, self.address);
        let attacker =
            thread::spawn(move || attack(&line, target, kind).map_err(|error| error.to_string()));
        let outcome = self.copies(on_the_way, caller, name);
        attacker.join().map_err(|_| "the attacker has stopped")??;
        Ok(outcome)
    }
}

impl Drop for House {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).ok(); // keys of a demonstration: worth nothing to anybody
    }
}
