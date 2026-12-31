//! One balance for each client, whatever the branch that asks. A transfer takes two accounts and puts them back, with its number, in one
//! step: all of it is on the disk, or nothing is.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};
use std::path::Path;

use crate::things::{KeptOpen, Key, NotDone, NotOpened, Thing, Things, key_of};

const MOST_NAME_BYTES: usize = 60;
/// What the folder keeps, as it is written there.
const KEPT: &str = "the ledger of the branches";
/// Ten million euros. More than that in one transfer is a mistake, or for somebody else to decide.
pub const MOST_CENTS: u64 = 1_000_000_000;

/// Money that a branch moves, from an account of its own to any other one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    /// Chosen by the branch, never twice the same: asked again under it, a transfer is done once.
    pub number: String,
    pub from: String,
    pub to: String,
    pub cents: u64,
}

impl Transfer {
    /// `17 ana ben 25000`.
    pub fn text(&self) -> String {
        let Self { number, from, to, cents } = self;
        format!("{number} {from} {to} {cents}")
    }

    pub fn read(text: &str) -> Result<Self, Refusal> {
        let words: Vec<&str> = text.split(' ').collect();
        let [number, from, to, cents] = words[..] else { return Err(Refusal::NotATransfer) };
        let cents = cents.parse().map_err(|_| Refusal::NotATransfer)?;
        let [number, from, to] = [number, from, to].map(str::to_owned);
        let transfer = Self { number, from, to, cents };
        transfer.check()?;
        Ok(transfer)
    }

    fn check(&self) -> Result<(), Refusal> {
        for name in [&self.number, &self.from, &self.to] {
            check_name(name)?;
        }
        if !(1..=MOST_CENTS).contains(&self.cents) {
            return Err(Refusal::NotATransfer);
        }
        if self.from == self.to { Err(Refusal::SameAccount) } else { Ok(()) }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotATransfer,
    /// Of an account, of a branch or of a transfer.
    NotAName(String),
    SameAccount,
    NoSuchAccount(String),
    /// A branch moves the money of its own clients.
    OfAnotherBranch(String),
    AccountIsThere(String),
    OnlyLeft {
        cents: u64,
    },
    /// The number was used for something else: asking again must say the same thing.
    NumberIsUsed(String),
    TooMuchMoney,
    /// The disk: nothing is sure, ask again with the same number.
    Failed(String),
}

impl Display for Refusal {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotATransfer => {
                write!(text, "a transfer is a number, two accounts and an amount")
            }
            Self::NotAName(name) => write!(
                text,
                "{name:?}: a name has letters from a to z, digits, - _ and ., {MOST_NAME_BYTES} at most"
            ),
            Self::SameAccount => write!(text, "the two accounts are the same"),
            Self::NoSuchAccount(name) => write!(text, "there is no account {name}"),
            Self::OfAnotherBranch(name) => write!(text, "{name} is a client of another branch"),
            Self::AccountIsThere(name) => write!(text, "the account {name} is there already"),
            Self::OnlyLeft { cents } => write!(text, "only {} are left", euros(*cents)),
            Self::NumberIsUsed(number) => write!(text, "{number} was used for another transfer"),
            Self::TooMuchMoney => write!(text, "this account would hold too much"),
            Self::Failed(why) => write!(text, "nothing is sure, ask again: {why}"),
        }
    }
}

pub fn euros(cents: u64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

fn check_name(name: &str) -> Result<(), Refusal> {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.".contains(letter);
    let is_a_name = (1..=MOST_NAME_BYTES).contains(&name.len()) && name.chars().all(is_plain);
    if is_a_name { Ok(()) } else { Err(Refusal::NotAName(name.to_owned())) }
}

fn account_key(name: &str) -> Key {
    key_of(format!("account {name}").as_bytes())
}

/// Two branches may use the same number: each has its own.
fn transfer_key(branch: &str, number: &str) -> Key {
    key_of(format!("transfer {branch} {number}").as_bytes())
}

/// What the text of a thing begins with: an account and its branch, or a transfer that was done.
const ACCOUNT: &str = "account ";
const TRANSFER: &str = "transfer ";

pub struct Ledger {
    things: KeptOpen,
}

/// What the whole ledger holds.
#[derive(Debug, PartialEq, Eq)]
pub struct Total {
    pub accounts: u64,
    pub cents: u64,
}

impl Ledger {
    /// The first time makes the folder.
    pub fn open(folder: &Path) -> Result<Self, NotOpened> {
        Ok(Self { things: KeptOpen::new(Things::open_or_make(folder, KEPT)?) })
    }

    /// The ledger must be there: a name with a wrong letter would open an empty one, and all the money would be gone.
    pub fn open_existing(folder: &Path) -> Result<Self, NotOpened> {
        Ok(Self { things: KeptOpen::new(Things::open(folder, KEPT)?) })
    }

    pub fn open_account(&mut self, branch: &str, name: &str, cents: u64) -> Result<(), Refusal> {
        check_name(branch)?;
        check_name(name)?;
        let account = Thing { number: cents, text: format!("{ACCOUNT}{branch}").into_bytes() };
        let made =
            self.things.with(|things| things.change(&[], vec![(account_key(name), account)]));
        match made {
            Ok(_) => Ok(()),
            Err(NotDone::AlreadyThere(_)) => Err(Refusal::AccountIsThere(name.to_owned())),
            Err(NotDone::TooLarge(_)) => Err(Refusal::TooMuchMoney),
            Err(why) => Err(Refusal::Failed(why.to_string())),
        }
    }

    /// Moves the money, or says why not. Gives what is left to the payer. It is on the disk before this comes back. Asked again with the same
    /// number, after an answer that was lost, it gives the same answer and moves nothing.
    pub fn transfer(&mut self, branch: &str, transfer: &Transfer) -> Result<u64, Refusal> {
        transfer.check()?;
        self.things
            .with(|things| Ok(transfer_in(things, branch, transfer)))
            .map_err(|why| Refusal::Failed(why.to_string()))?
    }

    pub fn balance(&mut self, branch: &str, name: &str) -> Result<u64, Refusal> {
        let account = self.things.with(|things| things.get(&account_key(name)));
        let account = account.map_err(|why| Refusal::Failed(why.to_string()))?;
        own_account(account, branch, name).map(|account| account.number)
    }

    /// Every account, added up: what a transfer never changes.
    pub fn total(&mut self) -> Result<Total, Refusal> {
        let mut total = Total { accounts: 0, cents: 0 };
        let add = |_: &Key, thing: Thing| {
            if thing.text.starts_with(ACCOUNT.as_bytes()) {
                total.accounts += 1;
                total.cents += thing.number;
            }
        };
        let added = self.things.with(|things| things.now()?.each(add));
        added.map_err(|why| Refusal::Failed(why.to_string()))?;
        Ok(total)
    }
}

fn own_account(account: Option<Thing>, branch: &str, name: &str) -> Result<Thing, Refusal> {
    let account = account.ok_or_else(|| Refusal::NoSuchAccount(name.to_owned()))?;
    if account.text != format!("{ACCOUNT}{branch}").as_bytes() {
        return Err(Refusal::OfAnotherBranch(name.to_owned()));
    }
    Ok(account)
}

fn transfer_in(things: &mut Things, branch: &str, transfer: &Transfer) -> Result<u64, Refusal> {
    let failed = |why: NotDone| Refusal::Failed(why.to_string());
    let done = transfer_key(branch, &transfer.number);
    let what = format!("{TRANSFER}{}", transfer.text()).into_bytes();
    if let Some(before) = things.get(&done).map_err(failed)? {
        // The answer of the first time, and only to the same question.
        let is_the_same = before.text == what;
        return if is_the_same {
            Ok(before.number)
        } else {
            Err(Refusal::NumberIsUsed(transfer.number.clone()))
        };
    }
    let (from, to) = (account_key(&transfer.from), account_key(&transfer.to));
    let payer = own_account(things.get(&from).map_err(failed)?, branch, &transfer.from)?;
    let payee = things.get(&to).map_err(failed)?;
    let payee = payee.ok_or_else(|| Refusal::NoSuchAccount(transfer.to.clone()))?;
    let left = payer.number.checked_sub(transfer.cents);
    let left = left.ok_or(Refusal::OnlyLeft { cents: payer.number })?;
    let received = payee.number + transfer.cents;
    let step = things.change(
        &[from, to],
        vec![
            (from, Thing { number: left, ..payer }),
            (to, Thing { number: received, ..payee }),
            (done, Thing { number: left, text: what }),
        ],
    );
    match step {
        Ok(_) => Ok(left),
        Err(NotDone::TooLarge(_)) => Err(Refusal::TooMuchMoney),
        Err(why) => Err(failed(why)),
    }
}
