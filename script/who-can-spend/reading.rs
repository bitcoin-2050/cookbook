//! Reads a script before anybody gives it anything. When it asks a question about an item that is not there yet, both answers are
//! followed: no way out is forgotten.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::BTreeSet;

use crate::answers::{Answers, Asked, Item, Stop, Test, hash_with, is_written_as_a_signature};
use crate::numbers::{
    NUMBER_BYTES, answer, bytes_of, calculate, is_true, length_of, number_in, numbers_taken,
};
use crate::words::Word;

/// More than anybody reads: a search that takes a few seconds.
const MOST_WAYS: usize = 15_000;
const MOST_STEPS: usize = 3_000_000;
/// The longest number of a wait (BIP65).
const WAIT_BYTES: usize = 5;
/// The most items that a script holds, and the most keys of a CHECKMULTISIG.
const MOST_ITEMS: usize = 1_000;
const MOST_KEYS: usize = 20;

/// A way to the end of a script: how many items it takes, and what they must be.
#[derive(Debug, Clone, Default)]
pub struct Path {
    pub given: usize,
    pub asked: Vec<Asked>,
}

pub struct Reading {
    pub paths: Vec<Path>,
    /// The operations used in a form that is not followed: a way may be hidden behind each.
    pub not_followed: BTreeSet<&'static str>,
    /// What the script takes for a key, and is none.
    pub wrong_keys: BTreeSet<Vec<u8>>,
    /// Whether every way was followed, and not the first ones alone.
    pub is_complete: bool,
}

pub fn read(words: &[Word], answers: &Answers) -> Reading {
    let mut reading = Reading {
        paths: vec![],
        not_followed: BTreeSet::new(),
        wrong_keys: BTreeSet::new(),
        is_complete: true,
    };
    let mut waiting = vec![Reader::new(answers)];
    let mut steps = 0;
    while let Some(mut reader) = waiting.pop() {
        steps += 1;
        if steps > MOST_STEPS || reading.paths.len() + waiting.len() > MOST_WAYS {
            reading.is_complete = false;
            break;
        }
        let Some(word) = words.get(reader.place) else {
            reading.paths.extend(reader.end());
            continue;
        };
        reader.place += 1;
        match (reader.step(word, &mut reading.wrong_keys), word) {
            (Ok(readers), _) => waiting.extend(readers),
            (Err(Stop::NotFollowed), Word::Operation(name)) => {
                reading.not_followed.insert(name);
            }
            (Err(Stop::TooMany), _) => reading.is_complete = false,
            (Err(_), _) => {}
        }
    }
    reading
}

/// Somebody who reads the script, on one of the ways.
#[derive(Clone)]
struct Reader<'answers> {
    answers: &'answers Answers,
    /// The next word.
    place: usize,
    stack: Vec<Item>,
    /// Where TOALTSTACK puts things.
    aside: Vec<Item>,
    /// For each IF that is open, whether what comes now is run.
    branches: Vec<bool>,
    path: Path,
}

/// The reader after a question, once for each answer that can be.
type Answered<'answers> = Vec<(Reader<'answers>, bool)>;

impl<'answers> Reader<'answers> {
    fn new(answers: &'answers Answers) -> Self {
        let (stack, aside, branches) = (vec![], vec![], vec![]);
        Self { answers, place: 0, stack, aside, branches, path: Path::default() }
    }

    /// Reads one word. There may be several readers after it, or none.
    fn step(mut self, word: &Word, wrong_keys: &mut BTreeSet<Vec<u8>>) -> Result<Vec<Self>, Stop> {
        let is_run = self.branches.iter().all(|is_run| *is_run);
        let name = match word {
            Word::Operation(name) => *name,
            Word::Data { bytes, .. } => {
                self.stack.extend(is_run.then(|| Item::Known(bytes.clone())));
                return Ok(vec![self]);
            }
        };
        match name {
            "IF" | "NOTIF" if !is_run => self.branches.push(false),
            "ELSE" => {
                let branch = self.branches.last_mut().ok_or(Stop::Closed)?;
                *branch = !*branch;
            }
            "ENDIF" => _ = self.branches.pop(),
            _ if !is_run => {}
            _ if self.moves(name)? || self.works_out(name)? => {}
            _ => return self.asks(name, wrong_keys),
        }
        Ok(vec![self])
    }

    /// The operations that move items, without a look at them. False for another operation.
    fn moves(&mut self, name: &str) -> Result<bool, Stop> {
        match name {
            "DROP" => _ = self.pop(),
            "2DROP" => _ = (self.pop(), self.pop()),
            "DUP" => self.copy(1, 1),
            "2DUP" => self.copy(2, 2),
            "3DUP" => self.copy(3, 3),
            "OVER" => self.copy(2, 1),
            "2OVER" => self.copy(4, 2),
            "SWAP" => self.bring(2, 1),
            "ROT" => self.bring(3, 1),
            "2SWAP" => self.bring(4, 2),
            "2ROT" => self.bring(6, 2),
            "NIP" => {
                self.bring(2, 1);
                self.pop();
            }
            "TUCK" => {
                self.bring(2, 1);
                self.copy(2, 1);
            }
            "PICK" | "ROLL" => {
                let below = self.pop_count(MOST_ITEMS)?;
                if name == "PICK" { self.copy(below + 1, 1) } else { self.bring(below + 1, 1) }
            }
            "TOALTSTACK" => {
                let item = self.pop();
                self.aside.push(item);
            }
            "FROMALTSTACK" => {
                let item = self.aside.pop().ok_or(Stop::Closed)?;
                self.stack.push(item);
            }
            "NOP" | "NOP1" | "NOP4" | "NOP5" | "NOP6" | "NOP7" | "NOP8" | "NOP9" | "NOP10" => {}
            "RETURN" | "VER" | "RESERVED" | "RESERVED1" | "RESERVED2" | "CHECKSIGADD" => {
                return Err(Stop::Closed);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The operations that leave a number, a size or a hash. False for another operation.
    fn works_out(&mut self, name: &'static str) -> Result<bool, Stop> {
        let result = match name {
            "SIZE" => match self.top() {
                Item::Known(bytes) => Item::Known(bytes_of(length_of(bytes))),
                Item::Given(given) => Item::SizeOf(*given),
                Item::HashOf(..) | Item::SizeOf(_) => return Err(Stop::NotFollowed),
            },
            "RIPEMD160" | "SHA1" | "SHA256" | "HASH160" | "HASH256" => match self.pop() {
                Item::Known(bytes) => Item::Known(hash_with(&[name], &bytes)),
                Item::Given(given) => Item::HashOf(given, vec![name]),
                Item::HashOf(given, before) => Item::HashOf(given, [before, vec![name]].concat()),
                Item::SizeOf(_) => return Err(Stop::NotFollowed),
            },
            // The payment answers, once the way is known.
            "CHECKLOCKTIMEVERIFY" | "CHECKSEQUENCEVERIFY" => {
                let wait = self.pop_known()?;
                number_in(&wait, WAIT_BYTES).ok_or(Stop::Closed)?;
                Item::Known(wait)
            }
            "1ADD" | "1SUB" | "NEGATE" | "ABS" | "ADD" | "SUB" | "MIN" | "MAX" => {
                let (numbers, _) = self.pop_numbers(name)?;
                let numbers: Option<Vec<i64>> = numbers.into_iter().collect();
                let result = calculate(name, &numbers.ok_or(Stop::NotFollowed)?);
                Item::Known(bytes_of(result.ok_or(Stop::NotFollowed)?))
            }
            _ => return Ok(false),
        };
        self.stack.push(result);
        Ok(true)
    }

    /// The operations that end with a yes or a no.
    fn asks(
        mut self,
        name: &'static str,
        wrong_keys: &mut BTreeSet<Vec<u8>>,
    ) -> Result<Vec<Self>, Stop> {
        if name == "IFDUP" {
            self.copy(1, 1);
        }
        let answered = match name {
            "IF" | "NOTIF" | "IFDUP" | "VERIFY" => self.truth(),
            "EQUAL" | "EQUALVERIFY" => self.equal()?,
            "CHECKSIG" | "CHECKSIGVERIFY" => self.check_signature(wrong_keys)?,
            "CHECKMULTISIG" | "CHECKMULTISIGVERIFY" => self.check_signatures(wrong_keys)?,
            _ => self.compare(name.strip_suffix("VERIFY").unwrap_or(name))?,
        };
        let goes_on = |(mut reader, is_yes): (Self, bool)| {
            match name {
                "IF" => reader.branches.push(is_yes),
                "NOTIF" => reader.branches.push(!is_yes),
                "IFDUP" if is_yes => reader.copy(1, 1),
                "IFDUP" => {}
                _ if name.ends_with("VERIFY") => return is_yes.then_some(reader),
                _ => reader.stack.push(Item::Known(bytes_of(is_yes.into()))),
            }
            Some(reader)
        };
        Ok(answered.into_iter().filter_map(goes_on).collect())
    }

    /// Is the item on the top true?
    fn truth(mut self) -> Answered<'answers> {
        match self.pop() {
            Item::Known(bytes) => vec![(self, is_true(&bytes))],
            Item::Given(given) => self.ask(given, &Test::IsTrue),
            Item::SizeOf(given) => self.ask(given, &Test::size("0NOTEQUAL", vec![None])),
            // Nobody finds what gives a hash of zeros.
            Item::HashOf(..) => vec![(self, true)],
        }
    }

    fn equal(mut self) -> Result<Answered<'answers>, Stop> {
        let (one, other) = (self.pop(), self.pop());
        if one == other {
            return Ok(vec![(self, true)]);
        }
        let ((Item::Known(bytes), item) | (item, Item::Known(bytes))) = (one, other) else {
            return Err(Stop::NotFollowed);
        };
        Ok(match item {
            Item::Known(_) => vec![(self, false)],
            Item::Given(given) => self.ask(given, &Test::Is(bytes)),
            // A hash of 20 bytes is never equal to one of 32.
            Item::HashOf(_, operations) if hash_with(&operations, &[]).len() != bytes.len() => {
                vec![(self, false)]
            }
            Item::HashOf(given, operations) => {
                self.ask(given, &Test::HashesTo { operations, hash: bytes })
            }
            // A size is written in as few bytes as it can.
            Item::SizeOf(given) => match number_in(&bytes, NUMBER_BYTES) {
                Some(size) if bytes_of(size) == bytes => {
                    self.ask(given, &Test::size("NUMEQUAL", vec![None, Some(size)]))
                }
                _ => vec![(self, false)],
            },
        })
    }

    /// An operation that compares numbers. One of them at most may be given.
    fn compare(mut self, operation: &'static str) -> Result<Answered<'answers>, Stop> {
        let (numbers, unknown) = self.pop_numbers(operation)?;
        let known: Option<Vec<i64>> = numbers.iter().copied().collect();
        if let Some(known) = known {
            let is_yes = answer(operation, &known).ok_or(Stop::NotFollowed)?;
            return Ok(vec![(self, is_yes)]);
        }
        match unknown[..] {
            [Item::Given(given)] => Ok(self.ask(given, &Test::number(operation, numbers))),
            [Item::SizeOf(given)] => Ok(self.ask(given, &Test::size(operation, numbers))),
            _ => Err(Stop::NotFollowed),
        }
    }

    fn check_signature(
        mut self,
        wrong_keys: &mut BTreeSet<Vec<u8>>,
    ) -> Result<Answered<'answers>, Stop> {
        let (key, signature) = (self.pop(), self.pop());
        let may_sign = self.may_sign(&key, wrong_keys);
        match signature {
            Item::Known(bytes) if bytes.is_empty() => Ok(vec![(self, false)]),
            // What an operation left there: a DROP was forgotten, and a block refuses it.
            Item::Known(bytes) if !is_written_as_a_signature(&bytes) => Err(Stop::Closed),
            Item::Given(given) => {
                let mut answered = self.ask(given, &Test::IsSignedBy(key));
                answered.retain(|(_, is_yes)| may_sign || !is_yes);
                Ok(answered)
            }
            _ => Err(Stop::NotFollowed),
        }
    }

    /// Each group of people that is enough, then nobody. The signatures come in the order of the keys.
    fn check_signatures(
        mut self,
        wrong_keys: &mut BTreeSet<Vec<u8>>,
    ) -> Result<Answered<'answers>, Stop> {
        let key_count = self.pop_count(MOST_KEYS)?;
        let keys = self.pop_several(key_count);
        let signature_count = self.pop_count(key_count)?;
        let signatures = self.pop_several(signature_count);
        match self.pop() {
            Item::Known(bytes) if bytes.is_empty() => {}
            // One more item, that has to be empty (BIP147).
            Item::Given(given) => {
                let is_empty = |(reader, is_yes): (Self, bool)| is_yes.then_some(reader);
                let mut answered = self.ask(given, &Test::Is(vec![])).into_iter();
                self = answered.find_map(is_empty).ok_or(Stop::Closed)?;
            }
            _ => return Err(Stop::NotFollowed),
        }
        let keys: Vec<Item> =
            keys.into_iter().filter(|key| self.may_sign(key, wrong_keys)).collect();
        // Without a signature it says no, and nothing is simpler to give.
        let nobody = (signature_count > 0).then(|| (self.clone(), false));

        let mut groups = vec![(self, 0)];
        for (index, signature) in signatures.iter().enumerate() {
            let after = signature_count - index - 1;
            let mut larger = Vec::new();
            for (reader, next) in groups {
                let last = keys.len().saturating_sub(after);
                for (place, key) in keys.iter().enumerate().take(last).skip(next) {
                    let Item::Given(given) = signature else { return Err(Stop::NotFollowed) };
                    let signed = Test::IsSignedBy(key.clone());
                    let answered = reader.clone().ask(*given, &signed).into_iter();
                    let signed = answered.filter(|(_, is_yes)| *is_yes);
                    larger.extend(signed.map(|(reader, _)| (reader, place + 1)));
                }
            }
            if larger.len() > MOST_WAYS {
                return Err(Stop::TooMany);
            }
            groups = larger;
        }
        let enough = groups.into_iter().map(|(reader, _)| (reader, true));
        Ok(enough.chain(nobody).collect())
    }

    /// Whether somebody can have the secret of this key.
    fn may_sign(&self, key: &Item, wrong_keys: &mut BTreeSet<Vec<u8>>) -> bool {
        match key {
            Item::Known(bytes) if !self.answers.is_a_key(bytes) => {
                wrong_keys.insert(bytes.clone());
                false
            }
            Item::Known(_) | Item::Given(_) => true,
            Item::SizeOf(_) | Item::HashOf(..) => false,
        }
    }

    /// The end of the script. One item must be left, a yes. When nothing is, anybody adds it.
    fn end(self) -> Vec<Path> {
        if self.stack.len() > 1 {
            return vec![];
        }
        let answered = self.truth().into_iter();
        answered.filter(|(_, is_yes)| *is_yes).map(|(reader, _)| reader.path).collect()
    }

    /// Follows both answers, but for one that no item can give after what was asked before.
    fn ask(self, given: usize, test: &Test) -> Answered<'answers> {
        let known =
            self.path.asked.iter().find(|asked| asked.given == given && asked.test == *test);
        if let Some(answer) = known.map(|asked| asked.answer) {
            return vec![(self, answer)];
        }
        let with = |answer| {
            let mut reader = self.clone();
            reader.path.asked.push(Asked { given, test: test.clone(), answer });
            let item = self.answers.item(given, &reader.path.asked);
            (item != Err(Stop::Closed)).then_some((reader, answer))
        };
        [with(true), with(false)].into_iter().flatten().collect()
    }

    /// Takes from the items that are given what the stack does not have.
    fn reach(&mut self, depth: usize) {
        while self.stack.len() < depth {
            self.stack.insert(0, Item::Given(self.path.given));
            self.path.given += 1;
        }
    }

    fn top(&mut self) -> &Item {
        self.reach(1);
        &self.stack[self.stack.len() - 1]
    }

    fn pop(&mut self) -> Item {
        self.reach(1);
        self.stack.remove(self.stack.len() - 1)
    }

    /// As many items, in the order in which they were put.
    fn pop_several(&mut self, count: usize) -> Vec<Item> {
        self.reach(count);
        self.stack.split_off(self.stack.len() - count)
    }

    fn pop_known(&mut self) -> Result<Vec<u8>, Stop> {
        match self.pop() {
            Item::Known(bytes) => Ok(bytes),
            _ => Err(Stop::NotFollowed),
        }
    }

    fn pop_count(&mut self, most: usize) -> Result<usize, Stop> {
        let number = number_in(&self.pop_known()?, NUMBER_BYTES).ok_or(Stop::Closed)?;
        usize::try_from(number).ok().filter(|count| *count <= most).ok_or(Stop::Closed)
    }

    /// The numbers of an operation, and the items that are not known yet.
    fn pop_numbers(&mut self, operation: &str) -> Result<(Vec<Option<i64>>, Vec<Item>), Stop> {
        let count = numbers_taken(operation).ok_or(Stop::NotFollowed)?;
        let mut numbers = Vec::new();
        let mut unknown = Vec::new();
        for item in self.pop_several(count) {
            match item {
                Item::Known(bytes) => {
                    numbers.push(Some(number_in(&bytes, NUMBER_BYTES).ok_or(Stop::Closed)?));
                }
                // Too long for a number.
                Item::HashOf(..) => return Err(Stop::Closed),
                item => {
                    numbers.push(None);
                    unknown.push(item);
                }
            }
        }
        Ok((numbers, unknown))
    }

    /// Copies the first `count` of the last `depth` items on the top.
    fn copy(&mut self, depth: usize, count: usize) {
        self.reach(depth);
        let start = self.stack.len() - depth;
        self.stack.extend_from_within(start..start + count);
    }

    /// Moves them there.
    fn bring(&mut self, depth: usize, count: usize) {
        self.copy(depth, count);
        let start = self.stack.len() - count - depth;
        self.stack.drain(start..start + count);
    }
}
