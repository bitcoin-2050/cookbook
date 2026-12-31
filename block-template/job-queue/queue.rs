//! Jobs that need one another, in the order that earns the most for the time that they take.

#![allow(dead_code, reason = "each program takes what it needs")]

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::iter;

use bitcoin2050_block_template::graph::{ClusterLimits, TransactionGraph};
use bitcoin2050_mempool_cluster::{
    FeeAndWeight, MAX_CLUSTER_TRANSACTIONS, MAX_TRANSACTION_FEE_SATS, MAX_TRANSACTION_WEIGHT_UNITS,
};
use bitcoin2050_primitives::{Hash256, Txid};

use crate::order::{Group, MOST, Thing, best_order};

/// A worker that keeps a job for three times the time that it takes, and a minute, has left: somebody else gets the job.
const PATIENCE_TIMES: u64 = 3;
const PATIENCE_SECONDS: u64 = 60;
const LONGEST_NAME_BYTES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Waiting,
    /// Its worker left, or could not do it.
    GivenBack,
    Running {
        worker: String,
        until: u64,
    },
    Done,
}

struct Job {
    name: String,
    /// Who sent it.
    sender: String,
    worth: i64,
    seconds: i64,
    needs: Vec<Txid>,
    needed_by: Vec<Txid>,
    state: State,
}

/// Where a group of jobs stands: first the one that earns the most for its time, then the shortest, then the one that came first.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Rank {
    worth: i64,
    seconds: i64,
    first: Txid,
}

impl Ord for Rank {
    fn cmp(&self, other: &Self) -> Ordering {
        // Two fractions are compared without a division.
        let ours = i128::from(self.worth) * i128::from(other.seconds);
        let theirs = i128::from(other.worth) * i128::from(self.seconds);
        let earns_more_first = theirs.cmp(&ours);
        earns_more_first.then(self.seconds.cmp(&other.seconds)).then(self.first.cmp(&other.first))
    }
}

impl PartialOrd for Rank {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The graph links 64 jobs at the most. A larger family is here, and not in the graph.
#[derive(Default)]
struct LargeFamilies {
    groups: BTreeMap<Rank, Vec<Txid>>,
    /// The rank of the group of each job.
    ranks: HashMap<Txid, Rank>,
    /// Their families have changed, and are put in order when somebody asks.
    changed: Vec<Txid>,
}

impl LargeFamilies {
    /// Takes the job out, and its group with it: the others of the group are to be put in order again.
    fn remove(&mut self, id: &Txid) {
        if let Some(rank) = self.ranks.remove(id) {
            self.groups.remove(&rank); // another job of the group may have taken it away
        }
    }
}

/// The times are in seconds, from any start: the caller has the clock.
pub struct Queue {
    /// Keeps the jobs that wait in their best order, whatever arrives and leaves.
    graph: TransactionGraph,
    large: LargeFamilies,
    /// Every job, whatever became of it.
    jobs: HashMap<Txid, Job>,
    /// The identifier of each of them, by its name.
    ids: HashMap<String, Txid>,
    /// The job of each worker: one at a time.
    running: HashMap<String, Txid>,
    /// How many jobs came, those that were cancelled included.
    arrivals: u64,
    /// Those whose worker left. Their turn had come: they pass before all that waits.
    abandoned: VecDeque<Txid>,
    /// Those that a worker tried in vain. They pass after all that waits: one that always fails must not hold up the others.
    failed: VecDeque<Txid>,
}

/// The graph knows jobs by an identifier of 32 bytes, made for transactions. Here it is the place of the job among those that came: of two
/// that are worth the same, the graph takes the lower one, so the first who came goes first, and nobody waits for ever.
fn id_of_arrival(place: u64) -> Txid {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(&place.to_be_bytes());
    Txid::from_hash(Hash256::from_bytes(bytes))
}

impl Queue {
    pub fn new() -> Self {
        // The usual limit on the weight is made for transactions, and is no limit on seconds.
        let limits = ClusterLimits::new(MAX_CLUSTER_TRANSACTIONS, i64::MAX);
        Self {
            graph: TransactionGraph::with_limits(limits),
            large: LargeFamilies::default(),
            jobs: HashMap::new(),
            ids: HashMap::new(),
            running: HashMap::new(),
            arrivals: 0,
            abandoned: VecDeque::new(),
            failed: VecDeque::new(),
        }
    }

    /// `name worth seconds [need]…`, and who sends it.
    pub fn add(&mut self, line: &str, sender: &str) -> Result<(), String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [name, worth, seconds, names_of_needs @ ..] = words.as_slice() else {
            return Err("a name, a worth and seconds are expected".to_owned());
        };
        if name.len() > LONGEST_NAME_BYTES || name.contains(char::is_control) {
            return Err(format!("a name has {LONGEST_NAME_BYTES} bytes at most, that people read"));
        }
        if self.ids.contains_key(*name) {
            return Err(format!("`{name}` was sent already: each job has its own name"));
        }
        let worth_and_time = worth_and_time(name, worth, seconds)?;
        let mut needs = Vec::new();
        for need in names_of_needs {
            let Some(id) = self.ids.get(*need) else {
                return Err(format!("`{name}` needs `{need}`, which nobody sent"));
            };
            needs.push(*id);
        }
        // A job that waits brings those that it needs along: only they count in the order.
        let still_waiting: Vec<Txid> =
            needs.iter().copied().filter(|need| self.is(need, &State::Waiting)).collect();
        let id = id_of_arrival(self.arrivals + 1);
        // The graph has no place for one more in this family, or no longer has the jobs that it needs.
        if self.graph.add_transaction(id, worth_and_time, &still_waiting).is_err() {
            self.large.changed.push(id);
        }
        self.arrivals += 1;
        self.ids.insert((*name).to_owned(), id);
        for need in &needs {
            self.jobs.entry(*need).and_modify(|job| job.needed_by.push(id));
        }
        let job = Job {
            name: (*name).to_owned(),
            sender: sender.to_owned(),
            worth: worth_and_time.fee_sats(),
            seconds: worth_and_time.weight_units(),
            needs,
            needed_by: Vec::new(),
            state: State::Waiting,
        };
        self.jobs.insert(id, job);
        Ok(())
    }

    /// The best job whose needs are all done. A worker that asks again before it says `done` gets the same one: its answer may have been lost
    /// on the way.
    pub fn next(&mut self, worker: &str, now: u64) -> Result<Option<String>, String> {
        self.take_back_from_those_who_left(now);
        let its_own = self.running.get(worker).and_then(|id| self.jobs.get(id));
        if let Some(job) = its_own {
            return Ok(Some(job.name.clone()));
        }
        let abandoned = self.abandoned.pop_front();
        let best = match abandoned {
            Some(id) => Some(id),
            None => self.first_that_is_ready()?,
        };
        let Some(id) = best.or_else(|| self.failed.pop_front()) else {
            return Ok(None);
        };
        if self.is(&id, &State::Waiting) {
            self.take_out_of_the_order(id)?;
        }
        self.give(id, worker, now)?;
        Ok(self.jobs.get(&id).map(|job| job.name.clone()))
    }

    fn give(&mut self, id: Txid, worker: &str, now: u64) -> Result<(), String> {
        let job = self.jobs.get_mut(&id).ok_or("a job was lost")?;
        let until = now + PATIENCE_TIMES * job.seconds.cast_unsigned() + PATIENCE_SECONDS;
        job.state = State::Running { worker: worker.to_owned(), until };
        // In a journal, somebody gets a second job when they had left the first one for too long.
        let left = self.running.insert(worker.to_owned(), id);
        if let Some(left) = left.filter(|left| self.jobs.contains_key(left)) {
            self.change(&left, State::GivenBack);
            self.abandoned.push_back(left);
        }
        Ok(())
    }

    /// What needs this job is then ranked without the time that it takes.
    fn take_out_of_the_order(&mut self, id: Txid) -> Result<(), String> {
        if self.large.ranks.contains_key(&id) {
            self.large.changed.extend(self.linked_to(&id));
            self.large.remove(&id);
        }
        self.graph.remove_transactions(&[id]).map_err(|error| error.to_string())?;
        Ok(())
    }

    fn first_that_is_ready(&mut self) -> Result<Option<Txid>, String> {
        self.order_the_large_families()?;
        let is_ready = |id: &&Txid| {
            let needs = self.jobs.get(*id).map(|job| job.needs.as_slice());
            needs.is_some_and(|needs| needs.iter().all(|need| self.is(need, &State::Done)))
        };
        Ok(self.waiting_in_order().flatten().find(is_ready).copied())
    }

    /// The groups that wait, the best first: those of the graph, with those of the large families in their place among them.
    fn waiting_in_order(&self) -> impl Iterator<Item = &[Txid]> {
        let of_the_graph = self.graph.chunks_in_mining_order().filter_map(|key| {
            let group = self.graph.cluster(key.cluster())?.chunks().get(key.chunk_index())?;
            let (worth, seconds) =
                (key.fee_and_weight().fee_sats(), key.fee_and_weight().weight_units());
            Some((
                Rank { worth, seconds, first: *group.transactions.first()? },
                &group.transactions,
            ))
        });
        let (mut small, mut large) = (of_the_graph.peekable(), self.large.groups.iter().peekable());
        iter::from_fn(move || {
            let is_large_next = match (small.peek(), large.peek()) {
                (Some((small, _)), Some((large, _))) => *large < small,
                (_, large) => large.is_some(),
            };
            let next = if is_large_next {
                large.next().map(|(_, jobs)| jobs)
            } else {
                small.next().map(|(_, jobs)| jobs)
            };
            next.map(Vec::as_slice)
        })
    }

    /// Only those that changed, however many there are.
    fn order_the_large_families(&mut self) -> Result<(), String> {
        let mut seen: HashSet<Txid> = HashSet::new();
        for id in std::mem::take(&mut self.large.changed) {
            if seen.contains(&id) || !self.is(&id, &State::Waiting) {
                continue;
            }
            let family = self.family_of(id);
            seen.extend(&family);
            for member in &family {
                self.large.remove(member);
            }
            self.graph.remove_transactions(&family).map_err(|error| error.to_string())?;
            if family.len() <= MAX_CLUSTER_TRANSACTIONS {
                self.give_to_the_graph(&family)?;
            } else {
                self.order_together(&family);
            }
        }
        Ok(())
    }

    fn give_to_the_graph(&mut self, family: &[Txid]) -> Result<(), String> {
        for id in family {
            let Some(job) = self.jobs.get(id) else { continue };
            let needs: Vec<Txid> =
                job.needs.iter().copied().filter(|need| self.is(need, &State::Waiting)).collect();
            let worth_and_time = FeeAndWeight::transaction(job.worth, job.seconds);
            let worth_and_time = worth_and_time.map_err(|error| error.to_string())?;
            let added = self.graph.add_transaction(*id, worth_and_time, &needs);
            added.map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn order_together(&mut self, family: &[Txid]) {
        let places: HashMap<Txid, usize> = family.iter().copied().zip(0..).collect();
        let place_of = |need: &Txid| places.get(need).copied();
        let things: Vec<Thing> = family
            .iter()
            .filter_map(|id| self.jobs.get(id))
            .map(|job| Thing {
                brings: job.worth.min(MOST),
                takes: job.seconds,
                needs: job.needs.iter().filter_map(place_of).collect(),
            })
            .collect();
        // Nobody can send a circle. When the sum is too large to count, each job stands alone.
        let alone = |place: usize| {
            let Thing { brings, takes, .. } = things[place];
            Group { members: vec![place], brings, takes }
        };
        let groups = best_order(&things).unwrap_or_else(|_| (0..things.len()).map(alone).collect());
        for Group { members, brings: worth, takes: seconds } in groups {
            let jobs: Vec<Txid> = members.into_iter().map(|place| family[place]).collect();
            let Some(first) = jobs.first().copied() else { continue };
            let rank = Rank { worth, seconds, first };
            self.large.ranks.extend(jobs.iter().map(|id| (*id, rank)));
            self.large.groups.insert(rank, jobs);
        }
    }

    /// All that waits and that is linked to this job, from one to the next, in the order that they came.
    fn family_of(&self, id: Txid) -> Vec<Txid> {
        let mut found = BTreeSet::from([id]);
        let mut to_see = vec![id];
        while let Some(id) = to_see.pop() {
            for other in self.linked_to(&id) {
                if found.insert(other) {
                    to_see.push(other);
                }
            }
        }
        found.into_iter().collect()
    }

    /// Those that wait among the jobs that it needs, and among those that need it.
    fn linked_to(&self, id: &Txid) -> Vec<Txid> {
        let Some(job) = self.jobs.get(id) else { return Vec::new() };
        let linked = job.needs.iter().chain(&job.needed_by);
        linked.copied().filter(|other| self.is(other, &State::Waiting)).collect()
    }

    pub fn finish(&mut self, name: &str, worker: &str) -> Result<(), String> {
        self.refuse_if_elsewhere(name, worker)?;
        self.was_done(name)
    }

    /// The worker could not do it: somebody tries again once nothing else is ready.
    pub fn give_back(&mut self, name: &str, worker: &str) -> Result<(), String> {
        self.refuse_if_elsewhere(name, worker)?;
        self.was_given_back(name)
    }

    /// Takes out a job that nobody runs and that no other one needs.
    pub fn cancel(&mut self, name: &str) -> Result<(), String> {
        let waits = |id: &&Txid| self.is(id, &State::Waiting) || self.is(id, &State::GivenBack);
        let id = self.ids.get(name).filter(waits);
        let id = *id.ok_or_else(|| format!("`{name}` does not wait"))?;
        let needed_by = self.jobs.get(&id).and_then(|job| job.needed_by.first());
        if let Some(other) = needed_by.and_then(|id| self.jobs.get(id)) {
            return Err(format!("`{name}` is needed by `{}`: cancel that one first", other.name));
        }
        self.was_cancelled(name)
    }

    /// Below, what a journal tells of the time before the queue stopped, one after the other. A worker had the job.
    pub fn was_given(&mut self, name: &str, worker: &str) -> Result<(), String> {
        let id = self.taken_out_of_the_line(name)?;
        self.give(id, worker, 0)
    }

    /// Its worker could not do it.
    pub fn was_given_back(&mut self, name: &str) -> Result<(), String> {
        let id = self.taken_out_of_the_line(name)?;
        self.change(&id, State::GivenBack);
        self.failed.push_back(id);
        Ok(())
    }

    pub fn was_done(&mut self, name: &str) -> Result<(), String> {
        let id = self.taken_out_of_the_line(name)?;
        self.change(&id, State::Done);
        Ok(())
    }

    pub fn was_cancelled(&mut self, name: &str) -> Result<(), String> {
        let id = self.taken_out_of_the_line(name)?;
        self.ids.remove(name);
        for need in self.jobs.remove(&id).map(|job| job.needs).unwrap_or_default() {
            self.jobs.entry(need).and_modify(|job| job.needed_by.retain(|other| *other != id));
        }
        Ok(())
    }

    /// Wherever the job was among those that somebody may get, or at the place of its worker.
    fn taken_out_of_the_line(&mut self, name: &str) -> Result<Txid, String> {
        let id = self.ids.get(name).copied();
        let job = id.and_then(|id| Some((id, self.jobs.get(&id)?)));
        let (id, job) = job.ok_or_else(|| format!("`{name}` was never sent"))?;
        match &job.state {
            State::Waiting => self.take_out_of_the_order(id)?,
            State::Running { worker, .. } => _ = self.running.remove(worker),
            State::GivenBack | State::Done => {}
        }
        self.abandoned.retain(|other| *other != id);
        self.failed.retain(|other| *other != id);
        Ok(id)
    }

    fn change(&mut self, id: &Txid, state: State) {
        if let Some(job) = self.jobs.get_mut(id) {
            job.state = state;
        }
    }

    /// What runs and at whose place, then what waits, the best first, and who sent each. One that needs another goes after it, whatever its rank.
    pub fn list(&mut self, now: u64) -> Result<Vec<String>, String> {
        self.order_the_large_families()?;
        let mut running: Vec<String> = Vec::new();
        for job in self.running.values().filter_map(|id| self.jobs.get(id)) {
            if let State::Running { worker, until } = &job.state {
                let left = until.saturating_sub(now);
                let Job { name, sender, .. } = job;
                running.push(format!("{name} runs at {worker}, {left} s left, sent by {sender}"));
            }
        }
        running.sort();
        let waiting = self.waiting_in_order().flatten();
        let waiting = self.abandoned.iter().chain(waiting).chain(&self.failed);
        let waiting = waiting.filter_map(|id| self.jobs.get(id));
        let waiting = waiting.map(|job| format!("{} waits, sent by {}", job.name, job.sender));
        Ok(running.into_iter().chain(waiting).collect())
    }

    fn take_back_from_those_who_left(&mut self, now: u64) {
        let mut late: Vec<(u64, Txid, String)> = Vec::new();
        for (worker, id) in &self.running {
            match self.jobs.get(id).map(|job| &job.state) {
                Some(State::Running { until, .. }) if *until < now => {
                    late.push((*until, *id, worker.clone()));
                }
                _ => {}
            }
        }
        late.sort_unstable();
        for (_, id, worker) in late {
            self.running.remove(&worker);
            self.change(&id, State::GivenBack);
            self.abandoned.push_back(id);
        }
    }

    /// Nobody ends the job of another one.
    fn refuse_if_elsewhere(&self, name: &str, worker: &str) -> Result<(), String> {
        let its_own = self.running.get(worker);
        if its_own.is_none() || its_own != self.ids.get(name) {
            return Err(format!("`{name}` does not run at {worker}"));
        }
        Ok(())
    }

    fn is(&self, id: &Txid, state: &State) -> bool {
        self.jobs.get(id).is_some_and(|job| job.state == *state)
    }
}

fn worth_and_time(name: &str, worth: &str, seconds: &str) -> Result<FeeAndWeight, String> {
    let whole =
        |text: &str, most: i64| text.parse().ok().filter(|count| (0..=most).contains(count));
    let worth = whole(worth, MAX_TRANSACTION_FEE_SATS).ok_or_else(|| {
        format!("`{name}`: its worth is a whole number, from 0 to {MAX_TRANSACTION_FEE_SATS}")
    })?;
    let seconds = whole(seconds, MAX_TRANSACTION_WEIGHT_UNITS).filter(|seconds| *seconds > 0);
    let seconds = seconds.ok_or_else(|| {
        format!(
            "`{name}`: it takes from 1 to {MAX_TRANSACTION_WEIGHT_UNITS} seconds, a whole number"
        )
    })?;
    FeeAndWeight::transaction(worth, seconds).map_err(|error| format!("`{name}`: {error}"))
}
