//! Two branches, one ledger, and everybody who would like to move money that is not theirs.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};

use bitcoin2050_private_line::Caller;

use crate::attacker::Attack;
use crate::branch::{PURPOSE, answer_a_branch, ask, ask_balance};
use crate::ledger::{Ledger, Transfer, euros};
use crate::office::{Office, is_read};
use crate::stage::Stage;

/// What somebody on the way looks for in the bytes that go by.
const LISTENED: &str = "19 ben ana 5000";

/// The ledger, and the office that answers for it.
pub struct Bank {
    pub ledger: Arc<Mutex<Ledger>>,
    pub office: Office,
}

impl Bank {
    /// Ana and Ben are clients of the north, Chloe of the south. Each has a thousand euros.
    pub fn open() -> Result<Self, String> {
        let stage = Stage::new("branch-ledger")?;
        let mut ledger = Ledger::open(&stage.at("ledger")).map_err(|error| error.to_string())?;
        for (branch, account) in [("north", "ana"), ("north", "ben"), ("south", "chloe")] {
            ledger.open_account(branch, account, 100_000).map_err(|why| why.to_string())?;
        }
        let ledger = Arc::new(Mutex::new(ledger));
        let served = Arc::clone(&ledger);
        let office = Office::open(stage, PURPOSE, move |branch| {
            // A call that is cut or refused is over: the branch asks again.
            branch.and_then(|mut branch| answer_a_branch(&served, &mut branch)).ok();
        })?;
        Ok(Self { ledger, office })
    }

    pub fn pay(&self, address: SocketAddr, branch: &Caller, transfer: &str) -> Result<u64, String> {
        let transfer = Transfer::read(transfer).map_err(|why| why.to_string())?;
        let mut line = self.office.call(branch, address)?;
        ask(&mut line, &transfer).map_err(|error| error.to_string())
    }

    pub fn balance(&self, branch: &Caller, account: &str) -> Result<u64, String> {
        let mut line = self.office.call(branch, self.office.address)?;
        ask_balance(&mut line, account).map_err(|error| error.to_string())
    }

    pub fn total(&self) -> Result<String, String> {
        let mut ledger = self.ledger.lock().unwrap_or_else(PoisonError::into_inner);
        let total = ledger.total().map_err(|why| why.to_string())?;
        Ok(format!("{} accounts, {}", total.accounts, euros(total.cents)))
    }
}

pub fn play() -> Result<Vec<String>, String> {
    let bank = Bank::open()?;
    let (north, south) = (bank.office.friend("north")?, bank.office.friend("south")?);
    let here = bank.office.address;
    let mut said = Vec::new();
    let mut show = |what: &str, outcome: String| said.push(format!("{what:<49}{outcome}"));
    let told = |left: Result<u64, String>| {
        left.map_or_else(|why| why, |left| format!("done, {} left", euros(left)))
    };

    show("before:", bank.total()?);
    show(
        "north pays 250.00 from ana to chloe:",
        told(bank.pay(here, &north, "17 ana chloe 25000")),
    );
    show(
        "the answer was lost, north asks again:",
        told(bank.pay(here, &north, "17 ana chloe 25000")),
    );
    show("the same number for 900.00:", told(bank.pay(here, &north, "17 ana chloe 90000")));
    show("south takes 100.00 from ana:", told(bank.pay(here, &south, "1 ana chloe 10000")));
    show("north pays 2000.00 from ben:", told(bank.pay(here, &north, "18 ben ana 200000")));

    let (paid, loot) = bank
        .office
        .attacked(Attack::Listen, |on_the_way| bank.pay(on_the_way, &north, LISTENED))?;
    let read = if is_read(&loot, LISTENED) { LISTENED } else { "nothing" };
    show(
        "somebody listens to 50.00 from ben to ana:",
        format!("{}, and they read {read}", told(paid)),
    );
    let (_, _) = bank
        .office
        .attacked(Attack::Replay, |on_the_way| bank.pay(on_the_way, &north, "20 ben ana 5000"))?;
    show("they say it all again:", format!("ben has {}", euros(bank.balance(&north, "ben")?)));
    let (paid, _) = bank
        .office
        .attacked(Attack::Change, |on_the_way| bank.pay(on_the_way, &north, "21 ben ana 5000"))?;
    let outcome = if paid.is_ok() { "IT IS TAKEN" } else { "the call ends" };
    show(
        "they change one bit:",
        format!("{outcome}, ben has {}", euros(bank.balance(&north, "ben")?)),
    );
    let stranger = bank.office.stranger("stranger")?;
    let refused = bank.pay(here, &stranger, "1 ana ben 100").err().unwrap_or("PAID".to_owned());
    show("a stranger calls:", refused);
    show("after:", bank.total()?);
    Ok(said)
}
