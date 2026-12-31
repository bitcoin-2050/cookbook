//! Many ways in few lines: where people may take the place of one another, what counts is how many of them it takes.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::vault::{Signer, Way};

/// Up to there, each way has its line: it is easier to read aloud.
const MOST_LINES: usize = 10;

/// So many of these people, and so many of those: any of them will do.
pub type People = Vec<(usize, Vec<Signer>)>;

/// The people of a way, or of all those that ask as many of each kind, with a way that says what else they need.
pub fn grouped(ways: &[Way]) -> Vec<(People, &Way)> {
    // The same secrets, and the same time: only the people change.
    let needs_of = |way: &Way| Way { signers: BTreeSet::new(), ..way.clone() };
    let mut alike: BTreeMap<Way, Vec<&Way>> = BTreeMap::new();
    for way in ways {
        alike.entry(needs_of(way)).or_default().push(way);
    }
    let mut groups = Vec::new();
    for way in ways {
        let same = &alike[&needs_of(way)];
        if same.len() <= MOST_LINES {
            groups.push((vec![(way.signers.len(), way.signers.iter().copied().collect())], way));
        } else if same[0] == way {
            groups.extend(groups_of(same).into_iter().map(|people| (people, way)));
        }
    }
    groups
}

/// Whoever may take the place of somebody else in every way is of the same kind. Then a way says how many it asks of each kind, and nothing else.
fn groups_of(ways: &[&Way]) -> BTreeSet<People> {
    let everybody: BTreeSet<Signer> = ways.iter().flat_map(|way| &way.signers).copied().collect();
    let everybody: Vec<Signer> = everybody.into_iter().collect();
    // A bit for each person.
    let bits_of = |way: &&Way| {
        let numbers = (0..).zip(&everybody).filter(|(_, person)| way.signers.contains(person));
        numbers.fold(0_u64, |bits, (number, _)| bits | 1 << number)
    };
    let sets: HashSet<u64> = ways.iter().map(bits_of).collect();

    let mut kinds: Vec<Vec<usize>> = Vec::new();
    for person in 0..everybody.len() {
        let kind = kinds.iter_mut().find(|kind| are_alike(kind[0], person, &sets));
        match kind {
            Some(kind) => kind.push(person),
            None => kinds.push(vec![person]),
        }
    }
    let people_of = |set: &u64| {
        let count =
            |kind: &Vec<usize>| kind.iter().filter(|person| set >> **person & 1 == 1).count();
        let named = |kind: &Vec<usize>| kind.iter().map(|person| everybody[*person]).collect();
        let asked = kinds.iter().filter(|kind| count(kind) > 0);
        asked.map(|kind| (count(kind), named(kind))).collect()
    };
    sets.iter().map(people_of).collect()
}

/// Whether each set is still one of the list when these two change places.
fn are_alike(one: usize, other: usize, sets: &HashSet<u64>) -> bool {
    let both = 1 << one | 1 << other;
    let has_one_of_them = |set: &&u64| **set >> one & 1 != **set >> other & 1;
    sets.iter().filter(has_one_of_them).all(|set| sets.contains(&(set ^ both)))
}
