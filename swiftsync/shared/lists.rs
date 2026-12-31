//! Two lists of anything, compared in any order, in a hundred bytes: a sum for each, and at the end both are equal or not.

#![allow(dead_code, reason = "each program of this page takes what it needs")]

use bitcoin2050_swiftsync::{
    Aggregate, Aggregates, CoinDigest, ListHasher, SaltError, SharedSecret,
};

/// Makes the prints of the things. Both lists must go through the same one: its secret is drawn when it is made, and never leaves it, so
/// nobody can prepare two lists that differ and look the same.
#[derive(Clone)]
pub struct Printer(ListHasher);

impl Printer {
    pub fn new() -> Result<Self, SaltError> {
        Ok(Self(ListHasher::new(&SharedSecret::from_operating_system()?)))
    }

    /// For two lists on two machines: both take the same secret, that nobody else reads.
    pub fn with_secret(secret: &SharedSecret) -> Self {
        Self(ListHasher::new(secret))
    }

    /// The print of a thing, whatever its bytes say: a row of a table, a serial number, a payment.
    pub fn print_of(&self, thing: &[u8]) -> CoinDigest {
        self.0.digest_of_bytes(thing)
    }
}

/// The two sums. Which list is `here` and which one is `there` does not matter, as long as it stays so.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sums(Aggregates);

impl Sums {
    pub fn add_here(&mut self, print: &CoinDigest) {
        self.0.add_output(print);
    }

    pub fn add_there(&mut self, print: &CoinDigest) {
        self.0.add_input(print);
    }

    /// What another thread has added up.
    pub fn add(&mut self, other: Self) {
        self.0 = self.0.combined_with(other.0);
    }

    /// Whether both lists hold the same things, each as many times.
    pub fn are_equal(&self) -> bool {
        self.0.are_equal()
    }
}

/// The sum of one list alone: 32 bytes, to compare with those of another machine that has the same secret.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sum(Aggregate);

impl Sum {
    pub fn add(&mut self, print: &CoinDigest) {
        self.0.add(print);
    }

    /// Takes back a thing that was added: a sum is kept as the things come and go, and nothing is ever read again.
    pub fn take_back(&mut self, print: &CoinDigest) {
        let mut alone = Aggregate::default();
        alone.add(print);
        self.0 = self.0.without(alone);
    }

    /// The place of a thing among 256 drawers, the same on every machine that has the secret.
    pub fn drawer_of(print: &CoinDigest) -> u8 {
        let mut alone = Self::default();
        alone.add(print);
        let [first, ..] = alone.0.to_bytes();
        first
    }

    /// With what another thread has added up.
    pub fn with(self, other: Self) -> Self {
        Self(self.0.combined_with(other.0))
    }

    /// In hexadecimal. Without the secret, nobody learns from it what is in the list, only whether the list changed since the sum of another day.
    pub fn in_words(&self) -> String {
        self.0.to_bytes().iter().map(|byte| format!("{byte:02x}")).collect()
    }
}
