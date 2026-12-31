//! What a way out of a script asks of the items that it is given, and the simplest item that does it.

#![allow(dead_code, reason = "each program takes what it needs")]

use bitcoin2050_primitives::{Hash256, Sha256, ripemd160, sha1};
use bitcoin2050_script::SignatureVerifier;

use crate::numbers::{NUMBER_BYTES, answer, bytes_of, is_true, length_of, number_in};

/// The longest item that a script is given.
const LONGEST_ITEM_BYTES: usize = 520;
/// How long signatures are, the most usual size first. Those of 73 bytes are for a miner alone.
const USUAL_SIGNATURE_BYTES: [usize; 4] = [71, 72, 70, 73];
/// One that is so short takes years of work to find.
const SHORT_SIGNATURE_BYTES: std::ops::Range<usize> = 9..70;
/// A shorter secret is found by trying them all.
const SHORTEST_SECRET_BYTES: usize = 16;
const USUAL_SECRET_BYTES: usize = 32;
/// The marks of a list and of a number in a signature (DER), and its last byte: it covers the whole payment.
const DER_LIST: u8 = 0x30;
const DER_NUMBER: u8 = 0x02;
const COVERS_ALL: u8 = 1;
/// The first bit of a number says that it is negative, and a zero in front says that it is not.
const DER_MINUS: u8 = 0x80;

/// What lies on the stack while a script is read, before anybody gives anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// Written in the script, or worked out from it.
    Known(Vec<u8>),
    /// By its place: the script takes the item 0 first.
    Given(usize),
    SizeOf(usize),
    /// A given item, through each of these operations.
    HashOf(usize, Vec<&'static str>),
}

/// A question of the script about one given item, and the answer that this way needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub given: usize,
    pub test: Test,
    pub answer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Test {
    /// Is it these bytes?
    Is(Vec<u8>),
    IsTrue,
    /// The answer of an operation on numbers. The one that is missing is the item itself, or its size.
    Counts {
        operation: &'static str,
        numbers: Vec<Option<i64>>,
        of: Measure,
    },
    HashesTo {
        operations: Vec<&'static str>,
        hash: Vec<u8>,
    },
    /// Is it a good signature by this key?
    IsSignedBy(Item),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    Number,
    Size,
}

/// Why a way is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// Nobody can ever take it.
    Closed,
    /// Somebody may take it, and this program cannot tell who.
    NotFollowed,
    /// There are more ways than anybody reads.
    TooMany,
}

/// Finds what to give.
pub struct Answers {
    pub verifier: SignatureVerifier,
    /// Whoever wants to spend tries these behind each hash: what the script holds, and the simplest items.
    public_items: Vec<Vec<u8>>,
    /// The keys and the secrets that the reader told.
    told: Vec<Vec<u8>>,
    /// Where the script takes any key, anybody gives their own.
    key_of_anybody: Vec<u8>,
}

impl Answers {
    pub fn new(in_the_script: impl Iterator<Item = Vec<u8>>, told: &[Vec<u8>]) -> Self {
        let single_bytes = (0..=u8::MAX).map(|byte| vec![byte]);
        let zeros = (0..=64).map(|size_bytes| vec![0; size_bytes]);
        let mut answers = Self {
            verifier: SignatureVerifier::new(),
            public_items: in_the_script.chain(single_bytes).chain(zeros).collect(),
            told: told.to_vec(),
            key_of_anybody: vec![],
        };
        answers.key_of_anybody = answers.some_key(b"anybody");
        answers
    }

    /// Whether these bytes are a key: a point of the curve. One mistyped letter makes something else, half of the time.
    pub fn is_a_key(&self, bytes: &[u8]) -> bool {
        self.verifier.is_public_key(bytes)
    }

    /// A key that nobody holds, always the same one for a seed.
    fn some_key(&self, seed: &[u8]) -> Vec<u8> {
        let mut key = [&[2], Sha256::digest(seed).as_slice()].concat();
        while !self.is_a_key(&key) {
            key = [&[2], Sha256::digest(&key).as_slice()].concat();
        }
        key
    }

    /// What is behind a hash, when anybody can find it.
    pub fn public_origin(&self, operations: &[&str], hash: &[u8]) -> Option<&Vec<u8>> {
        self.public_items.iter().find(|item| hash_with(operations, item) == hash)
    }

    /// The same, or what the reader told.
    pub fn origin(&self, operations: &[&str], hash: &[u8]) -> Option<&Vec<u8>> {
        let told = || self.told.iter().find(|item| hash_with(operations, item) == hash);
        self.public_origin(operations, hash).or_else(told)
    }

    /// The simplest item that does all that a way asks of it: the nodes pass that one on, when they pass one on at all.
    pub fn item(&self, given: usize, asked: &[Asked]) -> Result<Vec<u8>, Stop> {
        let wanted = Wanted::new(given, asked);
        if !wanted.signed_by.is_empty() {
            return self.signature(&wanted, asked);
        }
        if let Some(bytes) = wanted.written {
            return self.checked(&wanted, bytes);
        }
        if let [(operations, hash), ..] = wanted.hashes[..] {
            return match self.origin(operations, hash) {
                Some(origin) => self.checked(&wanted, origin),
                None => self.behind(operations, hash, &wanted, asked),
            };
        }
        if wanted.is_a_signing_key {
            return self.checked(&wanted, &self.key_of_anybody).map_err(|_| Stop::NotFollowed);
        }
        let own_key = wanted.is_a_key.then(|| self.key_of_anybody.clone());
        let mut items = own_key.into_iter().chain(wanted.items_to_try());
        items.find(|item| wanted.agrees_with(item)).ok_or(Stop::Closed)
    }

    /// The only item that can be there, if it does the rest.
    fn checked(&self, wanted: &Wanted, item: &[u8]) -> Result<Vec<u8>, Stop> {
        let is_good = wanted.agrees_with(item) && (!wanted.is_a_signing_key || self.is_a_key(item));
        if is_good { Ok(item.to_vec()) } else { Err(Stop::Closed) }
    }

    /// Not a signature: a sign that this key signs, written as signatures are.
    fn signature(&self, wanted: &Wanted, asked: &[Asked]) -> Result<Vec<u8>, Stop> {
        let key = match wanted.signed_by[..] {
            // Nobody writes a key that is a signature.
            _ if wanted.is_a_signing_key => return Err(Stop::Closed),
            _ if wanted.written.is_some() || !wanted.hashes.is_empty() => {
                return Err(Stop::NotFollowed);
            }
            [Item::Known(key)] => key.clone(),
            [Item::Given(key)] => self.item(*key, asked)?,
            // A signature has one signer.
            [Item::Known(_), Item::Known(_), ..] => return Err(Stop::Closed),
            _ => return Err(Stop::NotFollowed),
        };
        let made = |size_bytes| written_as_a_signature(&key, size_bytes);
        let mut usual = USUAL_SIGNATURE_BYTES.into_iter().map(made);
        if let Some(signature) = usual.find(|signature| wanted.agrees_with(signature)) {
            return Ok(signature);
        }
        let mut short = SHORT_SIGNATURE_BYTES.map(made);
        let is_a_short_one_good = short.any(|signature| wanted.agrees_with(&signature));
        Err(if is_a_short_one_good { Stop::NotFollowed } else { Stop::Closed })
    }

    /// What somebody has behind a hash, and nobody finds: another key or secret takes its place. `Vault::take` changes the hash.
    fn behind(
        &self,
        operations: &[&'static str],
        hash: &[u8],
        wanted: &Wanted,
        asked: &[Asked],
    ) -> Result<Vec<u8>, Stop> {
        if wanted.hashes.iter().any(|(others, other)| *others == operations && *other != hash) {
            return Err(Stop::Closed);
        }
        let is_behind_it = |asked: &Asked| asked.answer && asked.test.is_hash(operations, hash);
        let is_used_as_a_key =
            asked.iter().any(|it| is_behind_it(it) && Wanted::new(it.given, asked).is_a_key);
        let secret = |size_bytes| Sha256::digest(hash).into_iter().cycle().take(size_bytes);
        let sizes =
            [USUAL_SECRET_BYTES].into_iter().chain(SHORTEST_SECRET_BYTES..=LONGEST_ITEM_BYTES);
        let key = is_used_as_a_key.then(|| self.some_key(hash));
        let secrets = sizes.filter(|_| !is_used_as_a_key).map(|size| secret(size).collect());
        let agrees = |item: &Vec<u8>| {
            wanted.asked.iter().all(|asked| is_behind_it(asked) || asked.agrees_with(item))
        };
        key.into_iter().chain(secrets).find(agrees).ok_or(Stop::NotFollowed)
    }
}

/// All that a way asks of one item.
struct Wanted<'way> {
    asked: Vec<&'way Asked>,
    /// The very bytes that it must be.
    written: Option<&'way [u8]>,
    /// The hashes that it must give, through their operations.
    hashes: Vec<(&'way [&'static str], &'way [u8])>,
    /// The keys that must have signed it.
    signed_by: Vec<&'way Item>,
    /// Used as a key, by a signature that is there or not.
    is_a_key: bool,
    /// Used as the key of a good signature.
    is_a_signing_key: bool,
}

impl<'way> Wanted<'way> {
    fn new(given: usize, all: &'way [Asked]) -> Self {
        let is_its_key = |asked: &&Asked| asked.test == Test::IsSignedBy(Item::Given(given));
        let mut wanted = Self {
            asked: all.iter().filter(|asked| asked.given == given).collect(),
            written: None,
            hashes: vec![],
            signed_by: vec![],
            is_a_key: all.iter().any(|asked| is_its_key(&asked)),
            is_a_signing_key: all.iter().filter(is_its_key).any(|asked| asked.answer),
        };
        for asked in wanted.asked.iter().filter(|asked| asked.answer) {
            match &asked.test {
                Test::Is(bytes) => wanted.written = Some(bytes),
                Test::HashesTo { operations, hash } => wanted.hashes.push((operations, hash)),
                Test::IsSignedBy(key) => wanted.signed_by.push(key),
                Test::IsTrue | Test::Counts { .. } => {}
            }
        }
        wanted
    }

    fn agrees_with(&self, item: &[u8]) -> bool {
        self.asked.iter().all(|asked| asked.agrees_with(item))
    }

    /// An item of each kind that the questions tell apart, the simplest first. When none of these does it, nothing does.
    fn items_to_try(&self) -> impl Iterator<Item = Vec<u8>> {
        let mut numbers = vec![0, 1, -1];
        let mut is_measured = false;
        for asked in &self.asked {
            let others: Vec<i64> = match &asked.test {
                Test::Counts { numbers, .. } => numbers.iter().flatten().copied().collect(),
                Test::Is(bytes) => number_in(bytes, NUMBER_BYTES).into_iter().collect(),
                _ => vec![],
            };
            is_measured |= matches!(asked.test, Test::Counts { of: Measure::Size, .. });
            // The answer changes at one of these numbers, or next to it.
            numbers.extend(others.iter().flat_map(|number| [number - 1, *number, number + 1]));
        }
        let sizes = if is_measured { 1..=LONGEST_ITEM_BYTES } else { 1..=2 };
        // Each of these sets one item aside: there is one more of each size.
        let sets_aside =
            |asked: &&&Asked| matches!(asked.test, Test::Is(_) | Test::HashesTo { .. });
        let set_aside = self.asked.iter().filter(sets_aside).count();
        let kinds = 1..=u8::try_from(set_aside + 1).unwrap_or(u8::MAX).min(0x7f);
        let long_numbers = numbers.clone().into_iter().flat_map(|number| {
            (1..=NUMBER_BYTES).filter_map(move |size_bytes| with_zeros(number, size_bytes))
        });

        let short = [vec![], vec![1]].into_iter().chain(numbers.into_iter().map(bytes_of));
        let of_each_size = sizes.clone().flat_map(move |size_bytes| {
            kinds.clone().flat_map(move |kind| {
                let positive = vec![kind; size_bytes];
                let mut negative = positive.clone();
                negative[size_bytes - 1] |= 0x80;
                [positive, negative]
            })
        });
        let signatures = (SHORT_SIGNATURE_BYTES.start..=73).flat_map(|size_bytes| {
            [b"one", b"two"].map(|signer| written_as_a_signature(signer, size_bytes))
        });
        let zeros = sizes.flat_map(|size_bytes| {
            let mut minus_zero = vec![0; size_bytes];
            minus_zero[size_bytes - 1] = 0x80;
            [vec![0; size_bytes], minus_zero]
        });
        short.chain(of_each_size).chain(signatures).chain(zeros).chain(long_numbers)
    }
}

impl Asked {
    /// Whether this item gives the answer. A good signature, that nobody can write here, always does.
    fn agrees_with(&self, item: &[u8]) -> bool {
        let given = match &self.test {
            Test::Is(bytes) => item == bytes,
            Test::IsTrue => is_true(item),
            Test::HashesTo { operations, hash } => hash_with(operations, item) == *hash,
            // An empty one, or one that is for something else: a block refuses anything that is not written as a signature.
            Test::IsSignedBy(_) => {
                return self.answer || item.is_empty() || is_written_as_a_signature(item);
            }
            Test::Counts { operation, numbers, of } => {
                let number = match of {
                    Measure::Size => Some(length_of(item)),
                    Measure::Number => number_in(item, NUMBER_BYTES),
                };
                let Some(number) = number else { return false };
                let numbers: Vec<i64> =
                    numbers.iter().map(|other| other.unwrap_or(number)).collect();
                answer(operation, &numbers) == Some(true)
            }
        };
        given == self.answer
    }
}

impl Test {
    pub fn number(operation: &'static str, numbers: Vec<Option<i64>>) -> Self {
        Self::Counts { operation, numbers, of: Measure::Number }
    }

    pub fn size(operation: &'static str, numbers: Vec<Option<i64>>) -> Self {
        Self::Counts { operation, numbers, of: Measure::Size }
    }

    pub fn is_hash(&self, operations: &[&str], hash: &[u8]) -> bool {
        matches!(self, Test::HashesTo { operations: others, hash: other } if others == operations && other == hash)
    }
}

pub fn hash_with(operations: &[&str], item: &[u8]) -> Vec<u8> {
    operations.iter().fold(item.to_vec(), |item, operation| match *operation {
        "RIPEMD160" => ripemd160(&item).to_vec(),
        "SHA1" => sha1(&item).to_vec(),
        "SHA256" => Sha256::digest(&item).to_vec(),
        "HASH160" => ripemd160(&Sha256::digest(&item)).to_vec(),
        _ => Hash256::double_sha256(&item).as_bytes().to_vec(),
    })
}

/// A number written longer than it needs: a miner takes it, and nodes do not.
fn with_zeros(number: i64, size_bytes: usize) -> Option<Vec<u8>> {
    let mut bytes = bytes_of(number.abs());
    let is_longer = bytes.len() < size_bytes;
    bytes.resize(size_bytes, 0);
    if let Some(last) = bytes.last_mut().filter(|_| number < 0) {
        *last |= 0x80;
    }
    is_longer.then_some(bytes)
}

/// The two numbers of a signature, made up from the name of the signer, in so many bytes: from 9 to 73.
pub fn written_as_a_signature(signer: &[u8], size_bytes: usize) -> Vec<u8> {
    let number = |size_bytes: usize| {
        let mut digits = Sha256::digest(signer).to_vec();
        digits.truncate(size_bytes);
        // Above zero, and low: the nodes want the smaller S (BIP146).
        digits[0] = digits[0] & 0x3f | 1;
        if size_bytes > digits.len() {
            digits[0] |= DER_MINUS;
            digits.insert(0, 0);
        }
        [&[DER_NUMBER, size_bytes as u8], digits.as_slice()].concat()
    };
    let digits_bytes = size_bytes - 7;
    let numbers = [number(digits_bytes.div_ceil(2)), number(digits_bytes / 2)].concat();
    [&[DER_LIST, numbers.len() as u8], numbers.as_slice(), &[COVERS_ALL]].concat()
}

/// Two numbers, and one byte (BIP66).
pub fn is_written_as_a_signature(item: &[u8]) -> bool {
    let number = |bytes: &[u8]| -> Option<usize> {
        let &[DER_NUMBER, size_bytes, ref rest @ ..] = bytes else { return None };
        let digits = rest.get(..size_bytes.into())?;
        let is_a_number = match *digits {
            [] => false,
            [0, next, ..] => next & DER_MINUS != 0,
            [first, ..] => first & DER_MINUS == 0,
        };
        is_a_number.then_some(2 + digits.len())
    };
    let [DER_LIST, size_bytes, numbers @ .., _] = item else { return false };
    let first = number(numbers).unwrap_or(numbers.len());
    let second = number(&numbers[first..]);
    usize::from(*size_bytes) == numbers.len()
        && item.len() <= 73
        && second.is_some_and(|second| first + second == numbers.len())
}
