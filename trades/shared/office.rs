//! A server of private calls on this computer, those who may call it, and somebody on the way: for the demonstrations and the tests.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::error::Error;
use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::thread;

use bitcoin2050_private_line::{
    CallError, Caller, Door, KnownPeer, OwnKey, PeopleInFolder, Person, new_key_files, serve,
};

use crate::attacker::{Attack, attack};
use crate::on_the_way::Loot;
use crate::stage::Stage;

const LOCAL: &str = "127.0.0.1:0";
/// The folder of the public keys of those who may call.
pub const PEOPLE: &str = "people";

pub struct Office {
    pub stage: Stage,
    pub address: SocketAddr,
    pub person: Person,
    purpose: &'static str,
}

impl Office {
    /// Answers the calls on a thread of its own, until the end of the program.
    pub fn open(
        stage: Stage,
        purpose: &'static str,
        answer: impl Fn(Result<KnownPeer, CallError>) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let opened = || -> Result<(SocketAddr, Person), Box<dyn Error>> {
            fs::create_dir_all(stage.at(PEOPLE))?;
            let person = new_key_files(stage.at("office"))?;
            let people = PeopleInFolder::new(stage.at(PEOPLE))?;
            let door = Door::new(purpose, OwnKey::from_file(stage.at("office.secret"))?, people)?;
            let listener = TcpListener::bind(LOCAL)?;
            let address = listener.local_addr()?;
            thread::spawn(move || {
                serve(&listener, &Arc::new(door), move |_, caller| answer(caller))
            });
            Ok((address, person))
        };
        let (address, person) = opened().map_err(|error| error.to_string())?;
        Ok(Self { stage, address, person, purpose })
    }

    /// Makes keys for somebody whom the office knows.
    pub fn friend(&self, name: &str) -> Result<Caller, String> {
        let caller = self.stranger(name)?;
        let public = format!("{name}.public");
        let copied = fs::copy(self.stage.at(&public), self.stage.at(PEOPLE).join(&public));
        copied.map_err(|error| error.to_string())?;
        Ok(caller)
    }

    /// Makes keys for somebody whom the office does not know.
    pub fn stranger(&self, name: &str) -> Result<Caller, String> {
        new_key_files(self.stage.at(name)).map_err(|error| error.to_string())?;
        let own_key = OwnKey::from_file(self.stage.at(&format!("{name}.secret")));
        Ok(Caller::new(self.purpose, own_key.map_err(|error| error.to_string())?))
    }

    pub fn call(&self, caller: &Caller, address: SocketAddr) -> Result<KnownPeer, String> {
        caller.call(&address.to_string(), &self.person).map_err(|error| error.to_string())
    }

    /// Somebody stands on the way of the next call, that `work` makes at the address it is given. What `work` says, and what they have.
    pub fn attacked<Answer>(
        &self,
        kind: Attack,
        work: impl FnOnce(SocketAddr) -> Answer,
    ) -> Result<(Answer, Loot), String> {
        let line = TcpListener::bind(LOCAL).map_err(|error| error.to_string())?;
        let on_the_way = line.local_addr().map_err(|error| error.to_string())?;
        let target = self.address;
        let attacker =
            thread::spawn(move || attack(&line, target, kind).map_err(|error| error.to_string()));
        let answer = work(on_the_way);
        let loot = attacker.join().map_err(|_| "the attacker has stopped".to_owned())??;
        Ok((answer, loot))
    }

    /// Stands in the middle with a key of their own, as a server and as a caller.
    pub fn in_the_middle(&self) -> Attack {
        Attack::Between(self.purpose)
    }
}

/// Whether somebody who has these bytes can read this text in them.
pub fn is_read(loot: &Loot, text: &str) -> bool {
    loot.bytes.windows(text.len()).any(|bytes| bytes == text.as_bytes())
}
