//! Gift cards: each has a code, is paid with in as many times as you like, and never gives more than it holds.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::fmt::{self, Display};
use std::path::Path;

use crate::things::{Key, NotDone, NotOpened, Thing, Things, key_of};

/// Without I, L, O and U, which are read wrong at a till. 32 letters: 5 bits each.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 160 bits: nobody finds a card by trying codes, and a quantum computer would have the work of 80 bits to do with a copy of the folder.
const CODE_LETTERS: usize = 32;
/// Those of cards that are printed already, or typed by hand: 80 bits, that hold against the computers of today alone.
const LETTERS_OF_A_SHORT_CODE: usize = 16;
/// 1,000.00: more than that on one card is a typing error. If you sell larger ones, change it here.
pub const MOST_CENTS: u64 = 100_000;
/// What the folder keeps, as it is written there.
pub const KEPT: &str = "gift cards";

/// The cards that still hold something. The folder has the SHA-256 of each code and not the code: who copies it can spend nothing.
pub struct Cards {
    pub things: Things,
}

/// What was done, and its number: print both on the receipt of the customer.
#[derive(Debug, PartialEq, Eq)]
pub struct Receipt {
    pub number: u64,
    pub cents_left: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    NoSuchCard,
    OnlyLeft {
        cents: u64,
    },
    SoldAlready,
    /// Several cards for one payment, and one of them is there twice.
    SameCardTwice,
    NotACode,
    NotAnAmount,
    NoRandomNumbers,
    /// The disk: nothing is certain, open the folder again.
    Failed(String),
}

impl Cards {
    /// The first sale makes the folder.
    pub fn open_or_make(folder: &Path) -> Result<Self, NotOpened> {
        Ok(Self { things: Things::open_or_make(folder, KEPT)? })
    }

    pub fn open(folder: &Path) -> Result<Self, NotOpened> {
        Ok(Self { things: Things::open(folder, KEPT)? })
    }

    /// Sells a card. The code is from `new_code`, or printed on the card already.
    pub fn sell(&mut self, code: &str, cents: u64) -> Result<Receipt, Refusal> {
        if !is_amount(cents) {
            return Err(Refusal::NotAnAmount);
        }
        self.change(&[], (key_of_code(code)?, cents))
    }

    /// What is left on a card. After a cut of the power, it also tells whether the last payment was done.
    pub fn balance(&self, code: &str) -> Result<u64, Refusal> {
        let card = self.things.get(&key_of_code(code)?)?;
        Ok(card.ok_or(Refusal::NoSuchCard)?.number)
    }

    /// Pays with a card: takes it, and puts it back with what is left. Both are done, or neither.
    pub fn pay(&mut self, code: &str, cents: u64) -> Result<Receipt, Refusal> {
        if !is_amount(cents) {
            return Err(Refusal::NotAnAmount);
        }
        let held = self.balance(code)?;
        let left = held.checked_sub(cents).ok_or(Refusal::OnlyLeft { cents: held })?;
        let key = key_of_code(code)?;
        self.change(&[key], (key, left))
    }

    /// Pays with several cards, each one used up before the next. Every card changes in the same step, or none does.
    pub fn pay_with_several(&mut self, codes: &[&str], cents: u64) -> Result<Receipt, Refusal> {
        if !is_amount(cents) {
            return Err(Refusal::NotAnAmount);
        }
        let (mut taken, mut put) = (Vec::new(), Vec::new());
        let (mut held_in_all, mut unpaid) = (0, cents);
        for code in codes {
            let key = key_of_code(code)?;
            if taken.contains(&key) {
                return Err(Refusal::SameCardTwice);
            }
            let held = self.balance(code)?;
            held_in_all += held;
            let paid = held.min(unpaid);
            unpaid -= paid;
            taken.push(key);
            // An empty card is not put back.
            if held > paid {
                put.push((key, Thing { number: held - paid, text: Vec::new() }));
            }
        }
        if unpaid > 0 {
            return Err(Refusal::OnlyLeft { cents: held_in_all });
        }
        let number = self.things.change(&taken, put)?;
        Ok(Receipt { number, cents_left: held_in_all - cents })
    }

    /// How many cards still hold something, and how much in all: what the shop owes.
    pub fn owed(&self) -> Result<(usize, u64), Refusal> {
        let mut cents = 0;
        self.things.now()?.each(|_, card| cents += card.number)?;
        Ok((self.things.count(), cents))
    }

    fn change(&mut self, taken: &[Key], (key, cents): (Key, u64)) -> Result<Receipt, Refusal> {
        let card = Thing { number: cents, text: Vec::new() };
        // An empty card is not put back.
        let put = if cents > 0 { vec![(key, card)] } else { Vec::new() };
        let number = self.things.change(taken, put)?;
        Ok(Receipt { number, cents_left: cents })
    }
}

/// Eight groups of letters and digits, `K7QM-3F0T-9XBA-52WE-…`: print it as a QR code too, for the till to read.
pub fn new_code() -> Result<String, Refusal> {
    let mut random = [0_u8; CODE_LETTERS];
    getrandom::fill(&mut random).map_err(|_| Refusal::NoRandomNumbers)?;
    let letters: Vec<char> =
        random.iter().map(|byte| char::from(LETTERS[usize::from(*byte) % LETTERS.len()])).collect();
    let groups: Vec<String> = letters.chunks(4).map(|group| group.iter().collect()).collect();
    Ok(groups.join("-"))
}

/// What a card is sold with, or a payment takes.
pub fn is_amount(cents: u64) -> bool {
    (1..=MOST_CENTS).contains(&cents)
}

/// Where a card is in the folder. The same for `k7qm 3f0t 9xba 52we`, as somebody types it.
pub fn key_of_code(code: &str) -> Result<Key, Refusal> {
    let letters = code.chars().filter(|letter| !matches!(letter, '-' | ' '));
    let letters: String = letters.map(|letter| as_printed(letter.to_ascii_uppercase())).collect();
    let is_code = [CODE_LETTERS, LETTERS_OF_A_SHORT_CODE].contains(&letters.len())
        && letters.bytes().all(|byte| LETTERS.contains(&byte));
    if is_code { Ok(key_of(letters.as_bytes())) } else { Err(Refusal::NotACode) }
}

/// The letter that was printed, when somebody types one that no code has for one that looks like it.
fn as_printed(typed: char) -> char {
    match typed {
        'I' | 'L' => '1',
        'O' => '0',
        'U' => 'V',
        letter => letter,
    }
}

impl From<NotDone> for Refusal {
    fn from(error: NotDone) -> Self {
        match error {
            NotDone::NotThere(_) => Self::NoSuchCard,
            NotDone::AlreadyThere(_) => Self::SoldAlready,
            other => Self::Failed(other.to_string()),
        }
    }
}

impl Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchCard => formatter.write_str("no such card, or it is empty"),
            Self::OnlyLeft { cents: 1 } => formatter.write_str("only 1 cent is left"),
            Self::OnlyLeft { cents } => write!(formatter, "only {cents} cents are left"),
            Self::SoldAlready => formatter.write_str("this card is sold already"),
            Self::SameCardTwice => formatter.write_str("the same card is there twice"),
            Self::NotACode => write!(
                formatter,
                "a code has {CODE_LETTERS} letters and digits, or {LETTERS_OF_A_SHORT_CODE}: read it again"
            ),
            Self::NotAnAmount => write!(formatter, "an amount goes from 1 to {MOST_CENTS} cents"),
            Self::NoRandomNumbers => formatter.write_str("the system gives no random numbers"),
            Self::Failed(reason) => write!(formatter, "nothing is sure, try again: {reason}"),
        }
    }
}

impl std::error::Error for Refusal {}
