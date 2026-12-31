//! Puts things that need one another in the order that brings the most, the soonest, however many they are.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;

use bitcoin2050_mempool_cluster::{
    DependencyGraph, FallbackOrder, FeeAndWeight, Linearizer, MAX_CLUSTER_TRANSACTIONS, WorkCap,
};

/// A task, a file, a step: what it brings, what it takes, and those that must come before it.
#[derive(Debug, Clone, Default)]
pub struct Thing {
    /// Euros, clicks, failures caught: 0 or more.
    pub brings: i64,
    /// Days, kilobytes, seconds: 1 or more.
    pub takes: i64,
    /// The places in the list of those that it needs.
    pub needs: Vec<usize>,
}

/// Things to take together: stopped in the middle, they are worth less than another choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Their places in the list, each after those that it needs.
    pub members: Vec<usize>,
    pub brings: i64,
    pub takes: i64,
}

/// The groups to take one after the other, the best first. Everything has its place in one of them.
///
/// However many things there are, and however they are linked, nothing else that you could take until the end of a group would bring more.
pub fn best_order(things: &[Thing]) -> Result<Vec<Group>, NoOrder> {
    check(things)?;
    let mut groups = Vec::new();
    for family in families(things)? {
        groups.extend(groups_of_family(things, family, MAX_CLUSTER_TRANSACTIONS));
    }
    // Stable: the groups of one family stay in their order.
    groups.sort_by(|left, right| compare_rates(right, left));
    Ok(groups)
}

/// What to take when there is room for `room` in all: the best first, and nothing without what it needs. Give their places in this
/// order to whatever copies or starts them: each comes after those that it needs.
pub fn best_that_fit(things: &[Thing], room: i64) -> Result<Vec<usize>, NoOrder> {
    Ok(those_that_fit(things, &best_order(things)?, room))
}

/// The same, when you have the groups of `best_order` already.
pub fn those_that_fit(things: &[Thing], groups: &[Group], room: i64) -> Vec<usize> {
    let mut rank = vec![0; things.len()];
    for (position, &place) in groups.iter().flat_map(|group| &group.members).enumerate() {
        rank[place] = position;
    }
    let mut is_in = vec![false; things.len()];
    let (mut chosen, mut left) = (Vec::new(), room);
    let mut take = |wanted: &[usize]| {
        let lacking = lacking(things, wanted, &is_in, &rank);
        let takes: i64 = lacking.iter().map(|&place| things[place].takes).sum();
        if takes > left {
            return false;
        }
        left -= takes;
        for place in lacking {
            is_in[place] = true;
            chosen.push(place);
        }
        true
    };
    for group in groups.iter().filter(|group| group.brings > 0) {
        if !take(&group.members) {
            // Too large as a whole: what fits of it still goes in.
            for &member in group.members.iter().filter(|&&member| things[member].brings > 0) {
                take(&[member]);
            }
        }
    }
    chosen
}

/// The most that one thing may bring, or take: four million millions.
pub const MOST: i64 = 1 << 42;

/// Why a list has no order. The numbers are places in the list.
#[derive(Debug, PartialEq, Eq)]
pub enum NoOrder {
    BringsTooMuchOrLess(usize),
    TakesTooMuchOrNothing(usize),
    NeedsWhatIsNotThere(usize),
    NeedsItself(usize),
    /// The sum of what they bring, or of what they take, is more than can be counted: never a false one.
    TooMuchInAll,
    /// Each needs the next one, and the last needs the first.
    Circle(Vec<usize>),
}

impl NoOrder {
    /// The first thing to look at, when it is not the whole list.
    pub fn place(&self) -> Option<usize> {
        match self {
            Self::BringsTooMuchOrLess(place)
            | Self::TakesTooMuchOrNothing(place)
            | Self::NeedsWhatIsNotThere(place)
            | Self::NeedsItself(place) => Some(*place),
            Self::TooMuchInAll => None,
            Self::Circle(places) => places.first().copied(),
        }
    }

    /// The refusal, with your names in the place of the numbers.
    pub fn in_words(&self, name: impl Fn(usize) -> String) -> String {
        match self {
            Self::BringsTooMuchOrLess(place) => {
                format!("{}: what it brings goes from 0 to {MOST}", name(*place))
            }
            Self::TakesTooMuchOrNothing(place) => {
                format!("{}: what it takes goes from 1 to {MOST}", name(*place))
            }
            Self::NeedsWhatIsNotThere(place) => {
                format!("{} needs what is not in the list", name(*place))
            }
            Self::NeedsItself(place) => format!("{} needs itself", name(*place)),
            Self::TooMuchInAll => {
                "all together, they bring or take too much: count in a larger unit".to_owned()
            }
            Self::Circle(places) => {
                let first = places.iter().take(1);
                let names: Vec<String> =
                    places.iter().chain(first).map(|&place| name(place)).collect();
                format!("none can come first: {}", names.join(" needs "))
            }
        }
    }
}

impl fmt::Display for NoOrder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.in_words(|place| format!("the thing {place} of the list")))
    }
}

impl std::error::Error for NoOrder {}

fn check(things: &[Thing]) -> Result<(), NoOrder> {
    for (place, thing) in things.iter().enumerate() {
        if !(0..=MOST).contains(&thing.brings) {
            return Err(NoOrder::BringsTooMuchOrLess(place));
        }
        if !(1..=MOST).contains(&thing.takes) {
            return Err(NoOrder::TakesTooMuchOrNothing(place));
        }
        if thing.needs.iter().any(|&need| need >= things.len()) {
            return Err(NoOrder::NeedsWhatIsNotThere(place));
        }
        if thing.needs.contains(&place) {
            return Err(NoOrder::NeedsItself(place));
        }
    }
    let (mut brings, mut takes) = (0_i64, 0_i64);
    for thing in things {
        let sums = brings.checked_add(thing.brings).zip(takes.checked_add(thing.takes));
        (brings, takes) = sums.ok_or(NoOrder::TooMuchInAll)?;
    }
    Ok(())
}

/// The crate puts `together` things in order at once, from 2 to 64. A larger family is cut in two where its best order can be cut, and each
/// part again. One that has to be taken whole may stay larger: its members are in a good order, and it ends when it has to.
pub fn groups_of_family(things: &[Thing], family: Vec<usize>, together: usize) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut to_order = vec![family];
    while let Some(mut part) = to_order.pop() {
        let is_small = part.len() <= together;
        let order = is_small.then(|| best_order_of_a_few(things, &part)).flatten();
        if let Some(order) = order {
            part = order;
        } else if let Some((best, rest)) = cut_in_two(things, &part) {
            to_order.extend([rest, best]); // the last one is taken first
            continue;
        } else {
            while improve(things, &mut part, together) {}
        }
        groups.extend(cut_in_groups(things, &part));
    }
    groups
}

/// Those that bring more for what they take than `family` does on average, each with all that it needs, then the others. `None` when no part
/// of it does better than the whole.
///
/// What a thing brings above the average is money, and what lacks is a debt. Each one that has money pays the debts of those that it needs, as
/// far as it can. In the end, those that still have money, and all that they need, are the best part (Picard, 1976).
fn cut_in_two(things: &[Thing], family: &[usize]) -> Option<(Vec<usize>, Vec<usize>)> {
    let Group { brings, takes, .. } = Group::of(things, family.to_vec());
    let above_average = |place: &usize| {
        let Thing { brings: its_own, takes: its_time, .. } = things[*place];
        i128::from(its_own) * i128::from(takes) - i128::from(its_time) * i128::from(brings)
    };
    let mut payments = Payments::new(family.iter().map(above_average).collect());
    let position_of: HashMap<usize, usize> = family.iter().copied().zip(0..).collect();
    for (position, &place) in family.iter().enumerate() {
        for need in things[place].needs.iter().filter_map(|need| position_of.get(need)) {
            payments.link(position, *need);
        }
    }
    let is_in_best = payments.settled();
    let (mut best, mut rest) = (Vec::new(), Vec::new());
    for (&place, is_in_best) in family.iter().zip(is_in_best) {
        if is_in_best { best.push(place) } else { rest.push(place) }
    }
    (!best.is_empty()).then_some((best, rest))
}

/// Who pays whom. This is a flow of the greatest amount, found as Dinic does (1970).
struct Payments {
    /// Money above zero, a debt below.
    balance: Vec<i128>,
    links_of: Vec<Vec<usize>>,
    /// Two for each need: the first goes to what is needed, and the second, right after, comes back from it.
    links: Vec<Link>,
}

struct Link {
    to: usize,
    /// What may still go this way: anything to what is needed, and back no more than what came.
    room: i128,
}

/// Far above the sum of all the money, and far below what would overflow.
const NO_LIMIT: i128 = i128::MAX / 4;

impl Payments {
    fn new(balance: Vec<i128>) -> Self {
        Self { links_of: vec![Vec::new(); balance.len()], balance, links: Vec::new() }
    }

    fn link(&mut self, from: usize, to: usize) {
        self.links_of[from].push(self.links.len());
        self.links_of[to].push(self.links.len() + 1);
        self.links.extend([Link { to, room: NO_LIMIT }, Link { to: from, room: 0 }]);
    }

    /// Pays all that can be paid, and says who has money left, or is needed by one who has.
    fn settled(mut self) -> Vec<bool> {
        loop {
            let (steps, is_a_debt_reached) = self.steps_from_money();
            if !is_a_debt_reached {
                return steps.iter().map(Option::is_some).collect();
            }
            // The links that were tried from each: they are not tried again before the steps are counted again.
            let mut tried = vec![0; self.balance.len()];
            for payer in 0..self.balance.len() {
                while self.balance[payer] > 0 && self.pay_a_debt(payer, &steps, &mut tried) {}
            }
        }
    }

    /// How many links there are from the nearest one that has money to each, and whether a debt is among those that are reached.
    fn steps_from_money(&self) -> (Vec<Option<usize>>, bool) {
        let mut steps: Vec<Option<usize>> =
            self.balance.iter().map(|&balance| (balance > 0).then_some(0)).collect();
        let mut to_visit: VecDeque<usize> =
            (0..steps.len()).filter(|&place| steps[place].is_some()).collect();
        let mut is_a_debt_reached = false;
        while let Some(place) = to_visit.pop_front() {
            is_a_debt_reached |= self.balance[place] < 0;
            for link in self.links_of[place].iter().map(|&link| &self.links[link]) {
                if link.room > 0 && steps[link.to].is_none() {
                    steps[link.to] = steps[place].map(|steps| steps + 1);
                    to_visit.push_back(link.to);
                }
            }
        }
        (steps, is_a_debt_reached)
    }

    /// Goes from `payer` to a debt, one step further at each link, and pays what it can of it. `false` when no way leads to one.
    fn pay_a_debt(&mut self, payer: usize, steps: &[Option<usize>], tried: &mut [usize]) -> bool {
        let (mut here, mut way): (usize, Vec<usize>) = (payer, Vec::new());
        while self.balance[here] >= 0 {
            let Some(&link) = self.links_of[here].get(tried[here]) else {
                let Some(back) = way.pop() else { return false };
                here = self.links[back ^ 1].to;
                tried[here] += 1;
                continue;
            };
            let Link { to, room } = self.links[link];
            if room > 0 && steps[to] == steps[here].map(|steps| steps + 1) {
                way.push(link);
                here = to;
            } else {
                tried[here] += 1;
            }
        }
        let most = way.iter().map(|&link| self.links[link].room).min().unwrap_or(0);
        let amount = most.min(self.balance[payer]).min(-self.balance[here]);
        self.balance[payer] -= amount;
        self.balance[here] += amount;
        for link in way {
            self.links[link].room -= amount;
            self.links[link ^ 1].room += amount;
        }
        true
    }
}

/// The things that are linked, directly or not: each family in an order that is possible.
fn families(things: &[Thing]) -> Result<Vec<Vec<usize>>, NoOrder> {
    let needed_by = needed_by(things);
    let mut is_placed = vec![false; things.len()];
    let mut families = Vec::new();
    for first in 0..things.len() {
        if is_placed[first] {
            continue;
        }
        let linked = reached(&[first], |place, next| {
            next.extend(things[place].needs.iter().chain(&needed_by[place]));
        });
        let mut waiting: Vec<usize> = linked.into_iter().collect();
        waiting.sort_unstable();
        // Those that wait for nothing, then those that waited for them alone, and so on.
        let mut family = Vec::new();
        while !waiting.is_empty() {
            let is_ready = |place: &usize| things[*place].needs.iter().all(|&need| is_placed[need]);
            let (ready, not_yet): (Vec<usize>, Vec<usize>) =
                waiting.iter().partition(|place| is_ready(place));
            if ready.is_empty() {
                return Err(NoOrder::Circle(circle_among(things, &not_yet)));
            }
            for &place in &ready {
                is_placed[place] = true;
            }
            family.extend(ready);
            waiting = not_yet;
        }
        families.push(family);
    }
    Ok(families)
}

/// For each thing, those that need it.
fn needed_by(things: &[Thing]) -> Vec<Vec<usize>> {
    let mut needed_by = vec![Vec::new(); things.len()];
    for (place, thing) in things.iter().enumerate() {
        for &need in &thing.needs {
            needed_by[need].push(place);
        }
    }
    needed_by
}

/// Each of `waiting` needs another one of them: going from need to need, one comes back.
fn circle_among(things: &[Thing], waiting: &[usize]) -> Vec<usize> {
    let mut way = Vec::new();
    let mut place = waiting.first().copied();
    while let Some(here) = place {
        if let Some(start) = way.iter().position(|&before| before == here) {
            return way.split_off(start);
        }
        way.push(here);
        place = things[here].needs.iter().copied().find(|need| waiting.contains(need));
    }
    way
}

/// `wanted`, and all that they need, without what `is_in` already: each after those that it needs, as `rank` says.
fn lacking(things: &[Thing], wanted: &[usize], is_in: &[bool], rank: &[usize]) -> Vec<usize> {
    // What is in has all its needs already.
    let reached = reached(wanted, |place, next| {
        next.extend(things[place].needs.iter().filter(|&&need| !is_in[need]));
    });
    let mut lacking: Vec<usize> = reached.into_iter().filter(|&place| !is_in[place]).collect();
    lacking.sort_unstable_by_key(|&place| rank[place]);
    lacking
}

/// `starts`, and all that is found from there, going from link to link.
fn reached(starts: &[usize], links_of: impl Fn(usize, &mut Vec<usize>)) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut to_visit = starts.to_vec();
    while let Some(place) = to_visit.pop() {
        if found.insert(place) {
            links_of(place, &mut to_visit);
        }
    }
    found
}

/// Puts each stretch of `length` things in its best order. Whether one of them brings sooner than before.
fn improve(things: &[Thing], order: &mut [usize], length: usize) -> bool {
    let mut is_better = false;
    let mut start = 0;
    loop {
        let end = order.len().min(start + length);
        let stretch = &mut order[start..end];
        let brought = brought_over_time(things, stretch);
        let best = best_order_of_a_few(things, stretch);
        if let Some(best) = best.filter(|best| brought_over_time(things, best) > brought) {
            stretch.copy_from_slice(&best);
            is_better = true;
        }
        if end == order.len() {
            return is_better;
        }
        start += length / 2;
    }
}

/// What the things have brought, added up over the time that is left after each: the sooner they bring, the more it is.
fn brought_over_time(things: &[Thing], order: &[usize]) -> i128 {
    let (mut left, mut sum) = (0, 0);
    for &place in order.iter().rev() {
        sum += i128::from(things[place].brings) * left;
        left += i128::from(things[place].takes);
    }
    sum
}

/// The best order of 64 things at most. What they need besides is there already. `None` when the crate does not take them: for a node, nothing
/// takes more than 4,194,303.
fn best_order_of_a_few(things: &[Thing], few: &[usize]) -> Option<Vec<usize>> {
    let position_of: HashMap<usize, usize> = few.iter().copied().zip(0..).collect();
    let needs: Vec<Vec<usize>> = few
        .iter()
        .map(|&place| things[place].needs.iter())
        .map(|needs| needs.filter_map(|need| position_of.get(need).copied()).collect())
        .collect();
    let mut list: Vec<(FeeAndWeight, &[usize])> = Vec::new();
    for (&place, needs) in few.iter().zip(&needs) {
        let Thing { brings, takes, .. } = things[place];
        list.push((FeeAndWeight::transaction(brings, takes).ok()?, needs));
    }
    let graph = DependencyGraph::of_list(&list).ok()?;
    // The crate gives up on lists made to be long to order, for the sake of a node. Here, up to 64 things, the best is always worth the wait.
    let mut orderer = Linearizer::with_work_cap(WorkCap::Unlimited);
    let best = orderer.linearize(&graph, &FallbackOrder::by_position()).ok()?;
    Some(best.mempool_order.iter().map(|position| few[position.index()]).collect())
}

/// A thing that brings more for what it takes than those before it goes with them.
fn cut_in_groups(things: &[Thing], order: &[usize]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for &place in order {
        let mut group = Group::of(things, vec![place]);
        while let Some(before) =
            groups.pop_if(|before| compare_rates(&group, before) == Ordering::Greater)
        {
            group = Group {
                members: [before.members, group.members].concat(),
                brings: before.brings + group.brings,
                takes: before.takes + group.takes,
            };
        }
        groups.push(group);
    }
    groups
}

impl Group {
    fn of(things: &[Thing], members: Vec<usize>) -> Self {
        let brings = members.iter().map(|&place| things[place].brings).sum();
        let takes = members.iter().map(|&place| things[place].takes).sum();
        Self { members, brings, takes }
    }
}

/// What each brings for what it takes.
fn compare_rates(left: &Group, right: &Group) -> Ordering {
    let product = |brings: i64, takes: i64| i128::from(brings) * i128::from(takes);
    product(left.brings, right.takes).cmp(&product(right.brings, left.takes))
}
