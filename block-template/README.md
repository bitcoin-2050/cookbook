# Which job first, which block next: six programs with block-template

Which job first, when some need others, when each has its worth and its time, and when new ones arrive all day long? The crate [`bitcoin2050-block-template`](https://github.com/bitcoin-2050/block-template) answers in some millionths of a second, for any jobs: those of a print shop, of a server or of an antenna. First comes the group of jobs that earns the most for its time, those that they need included. However many need one another, it is the best one, and not a guess.

It was made for the next block of Bitcoin: it chooses the transactions that pay the most, builds the block around them, and checks it as nodes will. With it you can write a pool, a miner, or a small Bitcoin that lives in memory and never touches the real one.

**Its speed**: on ARM, ten more jobs find their place in the order in 12 millionths of a second, and the best block among 100,000 transactions that wait, their signatures verified as they came, is ready in 6 thousandths. What the order itself brings: in an evening of forty shops, what the jobs are worth comes 2.1× sooner than from a heap of those that are ready. [All the measures](#how-fast), and [those of the crate](https://github.com/bitcoin-2050/block-template).

**Against a quantum computer**: the calls of [job-queue](#give-each-worker-the-best-job) take their secret from ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519, and are signed with SHRINCS, that rests on SHA-256 alone. The five other programs make blocks of Bitcoin, whose payments are signed on a curve, secp256k1: such a computer would forge them.

## Before you start

**You want one of them alone?** [`cookbook take job-queue`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute at most, and a C compiler:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-block-template
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `job-queue`, `private-chain`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

Mind the license: this crate is under the GNU AGPL. If you give others a program built with it, or let them use it over a network, you owe them its source.

## What do you have?

| You have | Take |
| --- | --- |
| jobs that need one another, and workers | [job-queue](#give-each-worker-the-best-job) |
| a wallet or a shop to test | [private-chain](#test-your-application-on-a-bitcoin-of-your-own) |
| to understand mining, or to teach it | [mine-by-hand](#mine-a-block-by-hand) |
| a pool, and a hundred miners to pay | [pool-payouts](#pay-a-hundred-miners-in-one-block) |
| a program that needs a chain to read | [chain-simulator](#mine-a-chain-in-memory-without-a-node) |
| a node on regtest, and blocks to make | [mine-next-block](#mine-the-next-block-of-a-node-on-regtest) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| send 20,000 jobs that need one another to a queue, give each of them, and hear that it is done | **88 ms**, instead of 0.34 s with a table of SQLite, from Python | **0.18 s**, instead of 0.45 s with a table of SQLite, from Python |
| mine 50,000 blocks in memory, for tests | 1.34 s | 4.44 s |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py block-template`. It builds what it needs.

## Give each worker the best job

![Three computers share the work of the night; each one asks what to do next, and the job that the others wait for goes first.](job-queue/cover.svg)

**The situation.** Every night, your shop makes two hundred invoices, shrinks the photos of the day, sends its mail and counts its sales. The invoices need the export of the orders, and so do the statistics. Three computers share the work: one in the office, two rented elsewhere. In a list, the mail would leave before the invoices because it is quick, and one evening of a slow computer would hold everybody up. Here each computer asks what to do next, and gets the best job of that moment.

**How it works.** A job has a name, what it is worth, the seconds that it takes, and the names of those that it needs. The export is worth nearly nothing by itself, but the invoices wait for it: together, they earn more in a minute than the mail, so the export goes first. It is the same when a film waits for two thousand shots. Most programs keep a heap of the jobs that are ready, and take the one that earns the most: it answers sooner still, but an export comes last there, and all that waits for it later yet.

The computers call the queue over the internet. Each has a key, and the queue has the list of those who may ask: nobody else gets a job, reads one, or says that one is done. The office sends the jobs, and the others take them: a computer that is stolen commands nobody.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM and X25519, or take the secrets from one of the two computers during the call. The signatures rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![Workers ask what to do next, and get the job that is worth the most, those that it needs first; a stranger gets nothing.](job-queue/drawing.svg)

### Try it

Without anything after its name, the program plays the queue, the office, a worker, somebody on the line who tries everything, and a thief:

```sh
job-queue
```

```text
the office sends export 1 60:            noted
the office sends invoices 90 30 export:  noted
the office sends mail 5 10:              noted
ana asks what is next:                   export
somebody listens to the list:            they read nothing
they change one bit of a `done`:         the call ends
they say an `add` again:                 the queue has 1 report
they stand in the middle:                another key answers, or a program of another name, or somebody stands in the middle
they ask with their own key:             the other end does not let us in: is our public key in its list, and are the two clocks right?
ana says that the export is done:        noted
ana asks what is next:                   invoices
a thief sends a job with the key of ana: the other end says no: ana takes jobs, and may not send or cancel any
we take ana.public away, and they go on: the other end says no: this key is no longer in the list
```

Then for real. Each side makes its keys, and the queue has a folder with the public key of all those who may ask:

```sh
mkdir -p night/people
job-queue new-keys night/queue
job-queue new-keys night/office
job-queue new-keys night/ana
cp night/office.public night/ana.public night/people
job-queue serve 127.0.0.1:7400 night/queue.secret night/people night/journal office
```

The last word says who may send jobs and cancel them: `office`, or `office,ben` for two. The others take jobs, and say what became of them.

In a second terminal, the office sends jobs, and a worker asks. Both give the public key of the queue, to be sure that it is the right one that answers:

```sh
job-queue ask 127.0.0.1:7400 night/office.secret night/queue.public add export 1 60
job-queue ask 127.0.0.1:7400 night/office.secret night/queue.public add invoices 90 30 export
job-queue ask 127.0.0.1:7400 night/office.secret night/queue.public add mail 5 10
job-queue ask 127.0.0.1:7400 night/ana.secret night/queue.public next
```

The answer is `export`. Once it is done, `done export` in place of `next` says so, and only then does somebody get the invoices. The other questions: `again export` says that a job failed, and `list` says what runs, at whose place, what waits, and who sent it. The office may also take one out, `cancel mail`.

### On your computers

**1. Install the program** on each one. [Rust](https://rustup.rs) builds it, then it goes where programs live:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-block-template --bin job-queue
sudo cp ~/.cargo/bin/job-queue /usr/local/bin/
```

**2. Make the keys.** On each computer, `job-queue new-keys <its name>`. The file `.secret` stays there. The file `.public` goes to the other side, by mail for instance: read the digits that the program shows to each other by telephone, since somebody may change a mail on its way.

**3. Start the queue** on the one that the others can reach. The last word is asked for on purpose: without it, the queue answers its own computer alone.

```sh
job-queue serve 0.0.0.0:7400 queue.secret people journal office --from-anywhere
```

**4. Start a worker** on each of the others. This is a whole one, [worker.sh](job-queue/worker.sh): a file, that you start with `sh worker.sh`. `run-job` is yours, and gets the name of the job:

```sh
queue() { job-queue ask queue.example:7400 ana.secret queue.public "$@"; }
while true; do
    if ! job=$(queue next); then
        sleep 10 # nothing is ready, or the queue does not answer
        continue
    fi
    if ./run-job "$job"; then
        for pause in 0 5 15 30 60; do # the queue may be away for a moment: do not do it again for this
            sleep $pause
            queue done "$job" && break
        done
    else
        queue again "$job"
        sleep 60 # it may be the disk, or the network: give it some time
    fi
done
```

**To let somebody go**, remove their file from the folder `people`. It counts from their next question on, on a line that they have open too.

### When a key is stolen

A computer that works is stolen, `ana`, with its key in it. The thief can take jobs in its place, and say that they are done when they are not. They cannot send a job to your other computers, cancel one, end that of another one, nor read what was said before. They hold sixteen lines at most of the 256, so your computers still come in, and the queue writes `ana has 16 lines open, and gets no more`.

1. Remove `people/ana.public`. The thief is sent away at their next word, and what ran at their place goes to somebody else once its time is over.
2. Look at what this key did. Each line of the journal begins with who asked: `grep -E '^ana(/[^ ]*)? / ' journal`. A job that it said was done, and that you doubt, is sent again under another name.
3. Give the computer that takes its place a new key, and put it in `people`, under the same name if you like.

The key of the office is worth more: it sends work to all the others. Keep it on a computer that does nothing else. If that one is stolen, do the same, then `list` says who sent each job that waits, and the new key of the office cancels those that you did not send.

### In your project

**In one command:** [`cookbook add job-queue`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-template bitcoin2050-mempool-cluster bitcoin2050-primitives
```

**2. Copy [queue.rs](job-queue/queue.rs) and [order.rs](../mempool-cluster/shared/order.rs) in your folder `src`.** They know nothing of the network. The graph that nodes use for their transactions keeps the order, and works again only on the jobs that a change touches. It links 64 at the most: a larger family is put in order by `order.rs`.

```rust
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::iter;

use bitcoin2050_block_template::graph::{ClusterLimits, TransactionGraph};
use bitcoin2050_mempool_cluster::{
    FeeAndWeight, MAX_CLUSTER_TRANSACTIONS, MAX_TRANSACTION_FEE_SATS, MAX_TRANSACTION_WEIGHT_UNITS,
};
use bitcoin2050_primitives::{Hash256, Txid};

use crate::order::{Group, MOST, Thing, best_order};
```

```rust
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
```

**3. Call it** from your program.

At the top of the `main.rs` of the program that does its own jobs:

```rust,ignore
mod order;
mod queue;

use queue::Queue;
```

Here it does its own jobs, one after the other. `do_it(job)` is yours, and gives a `()`; `now()` is yours, and gives a `u64`, a clock that counts seconds, from any start:

```rust,ignore
let mut queue = Queue::new();
// A name, what it is worth, the seconds that it takes, then the names of those that it needs. And who sends it.
queue.add("export 1 60", "me")?;
queue.add("invoices 90 30 export", "me")?;
queue.add("mail 5 10", "me")?;
while let Some(job) = queue.next("me", now())? {
    do_it(&job);
    queue.finish(&job, "me")?;
}
```

A job that failed goes back with `give_back`, and is tried again last.

**4. For workers on other computers**, on the one that has the jobs, copy [service.rs](job-queue/service.rs), [journal.rs](job-queue/journal.rs), [queue.rs](job-queue/queue.rs) and [order.rs](../mempool-cluster/shared/order.rs). They need one crate more, which makes the calls:

```sh
cargo add bitcoin2050-private-line --features fast-signatures
```

At the top of the `main.rs` of the house:

```rust,ignore
mod journal;
mod order;
mod queue;
mod service;

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use bitcoin2050_private_line::{Door, OwnKey, PeopleInFolder, serve};

use service::{House, PURPOSE, Service};
```

`people` is the folder of the keys of the workers and of those who send jobs, `office` here:

```rust,ignore
let people = PeopleInFolder::new(Path::new("people"))?;
let door = Arc::new(Door::new(PURPOSE, OwnKey::from_file("queue.secret")?, people)?);
let house = House::new(Arc::clone(&door), Service::open(Path::new("jobs.journal"), &["office"])?);
let started = Instant::now();
let listener = TcpListener::bind("0.0.0.0:7700")?;
serve(&listener, &door, move |address, caller| match caller {
    Ok(peer) => {
        let clock = || started.elapsed().as_secs();
        if let Err(error) = house.converse(peer, clock, |said| println!("{address}: {said}")) {
            eprintln!("the journal cannot be written: {error}");
            std::process::exit(1); // what was noted is on the disk: the next start goes on from there
        }
    }
    Err(refusal) => println!("{address}: {refusal}"),
})?;
```

**5. On each worker**, copy the same four files, [service.rs](job-queue/service.rs), [journal.rs](job-queue/journal.rs), [queue.rs](job-queue/queue.rs) and [order.rs](../mempool-cluster/shared/order.rs), with the same crate more:

```sh
cargo add bitcoin2050-private-line --features fast-signatures
```

At the top of the `main.rs` of the worker:

```rust,ignore
mod journal;
mod order;
mod queue;
mod service;

use std::path::Path;

use bitcoin2050_private_line::{Caller, OwnKey, read_person};

use service::{PURPOSE, ask};
```

`ask` says one of the words of the command, `next` or `done` for a worker, and gives the answer:

```rust,ignore
let caller = Caller::new(PURPOSE, OwnKey::from_file("worker-1.secret")?);
let queue = read_person(Path::new("queue.public"))?;
println!("{}", ask("203.0.113.7:7700", &caller, &queue, "next")?);
```

All of them are in [main.rs](job-queue/main.rs).

### Good to know

- Whoever listens sees that two computers talk and how much they say, and not what, nor who calls. A quantum computer would see no more: see [what it would see](../private-line/README.md#what-a-quantum-computer-would-see).
- Beside `ana.secret` comes `ana.day-….secret`: the keys that a program signs once or twice a day, in a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and in five to seven times as long without it. Keep both files out of your copies.
- What a job is worth is a whole number, in the unit that you like, 0 included. What it takes is in seconds, from 1 to 4,194,303, more than 48 days.
- **A worker that dies loses nothing.** It has three times the time of its job, and a minute: then the job goes to the next one who asks. A worker whose line was cut asks again, and gets the same job.
- **A job that fails holds nobody up.** After `again`, it is tried once more when nothing else is ready.
- Two jobs are worth the same for the time that they take? The shorter one goes first, and of two that are alike, the one that came first. No job has an hour when it must be done: give a worth above all the others to one that is urgent.
- **The queue may stop.** What was sent, who has what and what is done is in the file `journal`, written before the answer leaves. When the queue starts again, each worker still has its job, with all its time, and its `done` is heard.
- A worker that was only slow, and lost its job to another one, reads `` `export` does not run at ana `` when it says `done`. The job is then done twice: make them so that it does no harm, and give each one the time that it takes on a bad day.
- A cut of power in the middle of a line costs this line alone, and nobody was told that it was noted.
- A disk that changes a byte of the journal is told. Each line ends with a sum, and a queue that finds a wrong one does not start: `line 7 of the journal: the disk has changed it`. Put your copy of the journal back, or take out the lines of this job and send it again.
- One queue at a time has this journal, and a second one is refused: that is what the empty file `journal.lock` is for.
- Each job has its own name. For one of every night, put the date in it: `export-2026-12-27`.
- One question at a time, on one line. The end of the line that many programs add behind it changes nothing.
- Any number of jobs can wait, any number of them can need the same one, and one can need them all: each counts in the rank of those that it waits for. When two thousand are linked together, a question takes a thousandth of a second.
- Several workers under one key each say who they are, in one word: `next kitchen`, then `done export kitchen`. The queue calls this one `ana/kitchen`, and no person can have such a name.
- What is done stays known by its name, since a new job may need it. A hundred thousand jobs, two hundred a night for a year and a half, take 110 MB of memory and 15 MB of journal, and slow nobody down. To begin again, stop the queue when nothing waits, and put the journal aside.
- The room is limited, and not the time? What goes in a radio pass, on a phone or on a disk is chosen by [offline-pack](../mempool-cluster/README.md#choose-what-to-carry-offline).
- No job needs another one? Then the order is that of their worth for their time, and a heap, `BinaryHeap` in Rust, gives it sooner and without this crate.
- To see what somebody on the line can do to your own calls, take [attack-a-call](../private-line/README.md#attack-your-own-call). For a list that does not change, [mempool-cluster](../mempool-cluster/README.md) is enough.

## Test your application on a Bitcoin of your own

![The tests of a shop see a payment arrive and get its sixth block, on a small Bitcoin in memory where a block comes when you ask.](private-chain/cover.svg)

**The situation.** Your shop takes bitcoins, and its tests must see a payment arrive, then get its sixth block. On the real network, that is an hour and real money. With a node for tests, it is one more program to install on each computer of the team, and to clean between two tests. This one is a whole chain in memory: it starts at once, mines a block when you ask, takes and refuses payments as a node does, and forgets everything when it stops.

![Your application talks to a Bitcoin in memory, which mines a block whenever you like.](private-chain/drawing.svg)

### Try it

Start it, then ask from a second terminal:

```sh
private-chain 18443
```

```sh
curl -d '{"method":"generatetoaddress","params":[101,"bcrt1qft5p2uhsdcdc3l2ua4ap5qqfg4pjaqlp250x7us7a8qqhrxrxfsqseac85"]}' http://127.0.0.1:18443/
curl -d '{"method":"getblockcount"}' http://127.0.0.1:18443/
```

The second one answers `{"error":null,"id":null,"result":101}`. Give the address of your own wallet in place of this one: after 101 blocks, it has a first reward to spend.

### In your tests

**In one command:** [`cookbook add private-chain`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Install it,** on your computer and on the machine that plays your tests:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-block-template --bin private-chain
```

**2. Give its address to your application** in place of that of the node: `127.0.0.1:18443`, with any user and any password.

**3. Write the test** as a story: mine 101 blocks to your wallet, send a payment with `sendrawtransaction`, look at it with `gettxout`, mine six blocks, look again. Then the button that makes a payment go faster: send it once more with a higher fee, and the first one leaves. Start the program again for the next test, and the chain is new.

**In Rust, without a network**, copy [node.rs](private-chain/node.rs), [policy.rs](private-chain/policy.rs), [in_json.rs](private-chain/in_json.rs), [memory_chain.rs](shared/memory_chain.rs), [waiting.rs](shared/waiting.rs), [addresses.rs](shared/addresses.rs) and [relay.rs](../script/shared/relay.rs) in a new folder, `tests/shop`. Cargo takes each file of `tests` itself for a program of its own, and these seven belong to one: your tests, in `tests/shop/main.rs`. Write `mod node;`, `mod policy;`, `mod in_json;`, `mod memory_chain;`, `mod waiting;`, `mod addresses;` and `mod relay;` at its top, and add their crates:

```sh
cargo add --dev bitcoin2050-block-template bitcoin2050-mempool-cluster bitcoin2050-validation
cargo add --dev bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-script serde_json
```

`Node::new()` is a whole Bitcoin, and `answer` its only door. This is a test:

```rust,ignore
use serde_json::json;

use node::{Node, Parameters};

#[test]
fn a_shop_sees_the_blocks_come() {
    let mut node = Node::new();
    let address = "bcrt1qft5p2uhsdcdc3l2ua4ap5qqfg4pjaqlp250x7us7a8qqhrxrxfsqseac85";
    let mine = Parameters(vec![json!(101), json!(address)]);
    assert!(node.answer("generatetoaddress", &mine).is_ok());
    let height = node.answer("getblockcount", &Parameters(Vec::new()));
    assert!(height.is_ok_and(|height| height == json!(101)));
}
```

[main.rs](private-chain/main.rs) puts the same node behind a port. Your application asks something that it does not know? Add the question to `answer`, in `node.rs`.

A payment is judged by preparing the next block with it, then by what nodes ask on top before they keep one and tell the others: its fee, coins that are worth spending, a form that they know, and signatures written in the one way that they pass on. This second part is what a wallet must know: a block could hold a payment with a high S, and nobody would ever bring it to a miner.

```rust
/// Judges a transaction that was just added to those that wait. They were good already: if the next block is not, this one is at fault. The
/// order is that of nodes, which run the scripts once all the rest is right.
fn judge(
    &self,
    transaction: &Transaction,
    (coins, fee_sats): (&[SpentOutput], u64),
    replaced: Option<(&Waiting, &[Txid])>,
) -> Result<(), RpcError> {
    let txid = transaction.txid();
    let refusal = self.refusal_with(&txid);
    if let Some(words) = refusal.as_ref().filter(|words| !words.starts_with(SCRIPT_FAILED)) {
        return Err(failure(REFUSED, words));
    }
    let vbytes = self.waiting.vbytes_of(&txid);
    policy::judge_worth(transaction, coins, fee_sats, vbytes)?;
    let before = replaced.map_or(&self.waiting, |(before, _)| before);
    policy::judge_family(transaction, vbytes, before)?;
    if let Some((before, replaced)) = replaced {
        let waiting = (before, &self.waiting);
        policy::judge_replacement(txid, (fee_sats, vbytes), replaced, waiting)?;
    }
    policy::judge_scripts(&self.verifier, transaction, coins)?;
    // Whoever passes the rules of nodes passes those of a block.
    refusal.map_or(Ok(()), |words| Err(failure(REFUSED, words)))
}
```

### Good to know

- What a node refuses is refused, with the number and the first words that nodes use: `bad-txns-inputs-missingorspent` for a coin already spent, `dust` for one too small to be worth spending, `min relay fee not met`, `non-final` for a payment dated later, `mempool-script-verify-flag-failed` for a signature that is wrong or that no node passes on. The details behind these words are not those of a node: compare the start alone.
- A payment that spends the same coin as one that waits takes its place, when it pays more than that one and all that came after it. If not, it is `insufficient fee`. One of version 3 has one child at most while it waits, and a second child takes the place of the first in the same way.
- `gettxout <transaction> <output>` counts what waits, as on a node, and `false` as a third word asks the chain alone. `getblock <hash>` gives the names of the transactions, `getblock <hash> 2` all that they hold, and `getblock <hash> 0` the block in hexadecimal.
- What waits must fit in the next block. When it is full, the program says so: mine one.
- It answers nine questions. For the others, it says that it does not, and you add yours. They come one by one or in a list, with their parameters in order or by name, in the form of JSON-RPC 2.0 or in the one before: each has its answer in the same form.
- When a payment has two faults, the word that it gives may be that of the other one. Money for a script that nobody can read to its end is refused with `scriptpubkey`, where a node says that it would be burnt.
- **It listens to this machine alone, and takes any password.** Its coins are worth nothing, and nobody else should reach it.
- Several clients may ask at the same time, and a slow one makes nobody wait. A question may also come in pieces, `Transfer-Encoding: chunked`: Node.js sends that way what it has not counted.

## Mine a block by hand

![Thirty students look for the number that makes a block, and see what happens to the one who takes a bitcoin too many.](mine-by-hand/cover.svg)

**The situation.** You teach, and tomorrow thirty students ask what a miner does all day. Words do not help: they have to look for a number themselves, wait, find it, and see what happens to somebody who takes one bitcoin too many. The chain is a small one, that starts again each time.

![You look for a hash that starts with zeros, and give the block; a cheat is refused.](mine-by-hand/drawing.svg)

### Try it

```sh
mine-by-hand
```

Type `mine 16` to look for a hash that starts with sixteen zero bits, `send` to give the block to the network, then `cheat reward` to take one bitcoin too many:

```text
24461 tries; it takes 65536 on average
block 1, after 0f9188f13cb7b2c71f2a335e3a4fc328bf5beb436012afca590b1a11466e2206
reward: 50 bitcoins
merkle root: b922b18ca7aebb6065bff792ae43b4c7aee9a245afd77ef0f46aa1d9dd4403f9
nonce 24461 gives 0000cc015d6a9d88c5590c1e59e19eaff2a3ae7f4f969b9251dfbc261821bd2a, 16 zero bits
accepted: 0000cc015d6a9d88c5590c1e59e19eaff2a3ae7f4f969b9251dfbc261821bd2a is block 1
refused: bad-cb-amount
the coinbase claims 5100000000 sat, not 5000000000 sat at most
```

### For a lesson

1. `look` shows the block. `nonce 5`, `nonce 6`: each number gives another hash, and nobody can guess which one is good.
2. `mine 8`, then `mine 16`, then `mine 20`: each zero asked for doubles the work.
3. `text hello from the class` writes in the block, for ever, and all the work starts again.
4. `cheat transaction`, `cheat time`, `cheat parent`: each cheat is refused, for a reason of its own.
5. `send`, and `look` again: the next block holds the hash of yours. To change yours, all those after it would have to be mined again.

### In your project

**In one command:** [`cookbook add mine-by-hand`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-template bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-script
```

**2. Copy [miner.rs](mine-by-hand/miner.rs) and [memory_chain.rs](shared/memory_chain.rs) in your folder `src`.** The verdict on a block comes from one call, the same that a pool makes on a block that somebody else prepared. It looks at everything but the work, so that a miner knows that a block is good before spending electricity on it:

```rust
use bitcoin2050_block_template::script_checks::ScriptExecutionCache;
use bitcoin2050_block_template::{
    AssemblerOptions, BlockTemplate, ChunkSource, MiningChunk, MissingEntry, TemplateBuilder,
    TemplateChain, TemplateError, TemplateRequest,
};
use bitcoin2050_consensus::{UnixTimeSeconds, check_proof_of_work};
use bitcoin2050_primitives::{Block, BlockHash};
use bitcoin2050_script::SignatureVerifier;

use crate::memory_chain::{FIRST_HEADER, MemoryChain};
```

```rust
/// What nodes say of `block`, but for its proof of work: the reason that they give, then the same in words.
fn verdict(&self, block: &Block) -> Result<(), String> {
    let builder = TemplateBuilder::new(&self.chain, &self.verifier, &self.scripts);
    if let Err(refusal) = builder.check_block(block, clock(&self.chain)) {
        let reason = refusal.reject_reason().unwrap_or_default();
        return Err(format!("{reason}\n{refusal}"));
    }
    Ok(())
}
```

At the top of your `main.rs`:

```rust,ignore
mod memory_chain;
mod miner;

use std::io::stdin;

use miner::Miner;
```

**3. Call it** for each line that somebody types. A page of your site or a window could do the same:

```rust,ignore
let mut miner = Miner::start()?;
for line in stdin().lines() {
    println!("{}", miner.answer(&line?).unwrap_or_else(|refusal| refusal));
}
```

The whole program is in [main.rs](mine-by-hand/main.rs).

### Good to know

- A hash is read from its last byte: that is why the zeros are in front.
- The program goes to 24 zeros. A real block has more than 75 today.
- The clock of the program always starts at the same time, so that thirty students who type the same words see the same blocks.

## Pay a hundred miners in one block

![A hundred people mine a block together, and the block itself pays each one; no wallet holds the money of all.](pool-payouts/cover.svg)

**The situation.** A hundred people mine together, because one alone would wait for years. They find a block. In most pools, the reward goes to the wallet of the pool, which pays each one later: for a day, one person holds the money of a hundred, and one theft takes it all. Here the block itself pays the hundred addresses, each for what they did. The pool holds nothing but the parts that are too small to be sent, under 10,000 satoshis each.

![The reward of a block goes straight to those who mined it, each for their part.](pool-payouts/drawing.svg)

### Try it

Give what each one did, a file of what was owed before, which need not exist yet, and the address of the pool:

```sh
pool-payouts block-template/pool-payouts/miners.csv owed.csv bcrt1qft5p2uhsdcdc3l2ua4ap5qqfg4pjaqlp250x7us7a8qqhrxrxfsqseac85
```

```text
bcrt1pj4js0pyup4wrukyc42cusp0cezys6p8whxxr45zrjmqdrn8h8euqn4q7mu 2266631959 sat
bcrt1qfdr2ygycnrmuupp67r6hda4w44yjaf54zmplxm 747697755 sat
bcrt1qxavnep9kzlht483qlswjqpgttxkjjn6rgah4su 390910492 sat
…
4 miners are still owed 11330 sat in all, and owed.csv.next says who
50011378 sat for the pool, of 5000000000 sat
```

Four of them did too little: a coin of so few satoshis costs too much to spend. The pool keeps theirs, writes it in `owed.csv.next`, and pays them in a later block, once it is enough. **When the block is found**, this file takes the place of the first one:

```sh
mv owed.csv.next owed.csv
```

### In your project

**In one command:** [`cookbook add pool-payouts`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-template bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-script
```

**2. Copy [payouts.rs](pool-payouts/payouts.rs) and [memory_chain.rs](shared/memory_chain.rs) in your folder `src`.** The second one is a chain to try with. A hundred addresses take room, and a full block has none left. So it says who will be paid before the transactions are chosen, then shares the reward:

```rust
use std::collections::BTreeMap;
use std::error::Error;

use bitcoin2050_block_template::units::Sats;
use bitcoin2050_block_template::{
    AssemblerOptions, BlockTemplate, ChunkSource, Payout, TemplateBuilder, TemplateChain,
    TemplateRequest,
};
use bitcoin2050_consensus::UnixTimeSeconds;
```

```rust
/// Prepares the next block of `builder`'s chain, and shares its reward. `owed` is what the pool owed before it. Give those who left among the
/// `miners` too, with a work of 0, as long as something is owed to them: who is not there is not paid.
pub fn shared_block<Chain: TemplateChain>(
    builder: &TemplateBuilder<'_, Chain>,
    transactions: &impl ChunkSource,
    miners: &[Miner],
    owed: &Owed,
    pool_script: &[u8],
    now: UnixTimeSeconds,
) -> Result<(BlockTemplate, Shares), Box<dyn Error>> {
    let request = TemplateRequest {
        now,
        coinbase_output_script: pool_script,
        // Before the transactions are chosen: a full block would have no room left for a hundred addresses.
        options: AssemblerOptions::DEFAULT.with_room_for(miners.iter().map(|miner| &miner.script)),
    };
    let mut template = builder.build(transactions, &request)?.template;

    let shares = share(template.coinbase_value.value(), miners, owed)?;
    let mut payouts =
        vec![Payout { script: pool_script.to_vec(), amount: Sats::new(shares.pool_sats) }];
    for (miner, &sats) in miners.iter().zip(&shares.sats).filter(|(_, sats)| **sats > 0) {
        payouts.push(Payout { script: miner.script.clone(), amount: Sats::new(sats) });
    }
    template.pay(&payouts)?;
    builder.check(&template, now)?; // as nodes will, before anybody works on it
    Ok((template, shares))
}
```

At the top of your `main.rs`:

```rust,ignore
mod memory_chain;
mod payouts;

use bitcoin2050_block_template::script_checks::ScriptExecutionCache;
use bitcoin2050_block_template::{ChunkSource, MiningChunk, MissingEntry, TemplateBuilder};
use bitcoin2050_consensus::UnixTimeSeconds;
use bitcoin2050_script::SignatureVerifier;

use memory_chain::MemoryChain;
use payouts::{Miner, Owed, shared_block};
```

**3. Call it.** Here the chain is a new one, and no transaction waits. In your pool, give your own: [mine-next-block](#mine-the-next-block-of-a-node-on-regtest), below, takes both from a node.

```rust,ignore
struct NoTransaction;

impl ChunkSource for NoTransaction {
    fn chunks_in_mining_order(&self) -> impl Iterator<Item = Result<MiningChunk, MissingEntry>> {
        std::iter::empty()
    }
}
```

A script is what an address stands for, as bytes. `ana` is a `Vec<u8>`, `ben` is a `Vec<u8>` and `pool` is a `Vec<u8>`, the scripts of the three:

```rust,ignore
let miners = [
    Miner { address: "the address of ana".to_owned(), script: ana, work: 900 },
    Miner { address: "the address of ben".to_owned(), script: ben, work: 100 },
];
let owed = Owed::new(); // what the last block that you found left, by address
let chain = MemoryChain::new();
let (verifier, scripts) = (SignatureVerifier::new(), ScriptExecutionCache::new());
let builder = TemplateBuilder::new(&chain, &verifier, &scripts);
let now = UnixTimeSeconds::new(1_800_000_000); // in your pool, the clock
let (template, shares) = shared_block(&builder, &NoTransaction, &miners, &owed, &pool, now)?;
for (miner, sats) in miners.iter().zip(&shares.sats) {
    println!("{} {sats} satoshis", miner.address);
}
```

`template` is the block to mine. `shares.owed` takes the place of `owed` once this block is found, and only then: every template that you make before starts from the old one. The whole program is in [main.rs](pool-payouts/main.rs).

### Good to know

- **Not one satoshi more, nor one less.** With one too many, the block is refused, and with one missing, that one is lost for ever. `pay` refuses both.
- Each miner sees in the block that they mine what it pays them, before they work on it.
- The pool takes one percent, and what the divisions leave: `POOL_FEE_THOUSANDTHS` and `LEAST_PAID_SATS` are yours to change.
- The addresses are those of the test network `regtest`. For the real money, change `NETWORK` in [addresses.rs](shared/addresses.rs): the address of another network is refused, since the money would be lost there.
- The file may start with a line `address,work` or not. A miner is never taken for a title. Saved by a spreadsheet as "CSV UTF-8", with commas or with semicolons, it is read as well.
- Somebody who no longer works is paid from `owed.csv` once 10,000 satoshis are owed to them, and stays in this file until then.

## Mine a chain in memory, without a node

![Your program needs blocks to read; a small chain is made for your tests in a second, in place of the 700 GB of the real one.](chain-simulator/cover.svg)

**The situation.** You write an explorer, an index or a parser, and it needs blocks to read. Not the real ones, which take 700 GB: a few hundred, always there, with transactions that spend one another, that your tests make in a second.

![A whole chain is made in memory, with transactions that spend one another.](chain-simulator/drawing.svg)

### Try it

As many blocks with transactions as you ask, after the hundred empty ones that every chain needs before its first reward can be spent:

```sh
chain-simulator 20 chain.hex
```

```text
120 blocks, 200 transactions
```

The file has a block a line, in hexadecimal. A node takes them too, started with `-regtest` on an empty folder: give it each line, in order, with `submitblock`.

### In your project

**In one command:** [`cookbook add chain-simulator`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-template bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-script
```

**2. Copy [simulator.rs](chain-simulator/simulator.rs), [memory_chain.rs](shared/memory_chain.rs) and [waiting.rs](shared/waiting.rs) in your folder `src`.** This is a whole miner. A transaction that nodes would refuse makes the whole block bad: the builder names it, and the miner goes on without it.

```rust
use bitcoin2050_block_template::script_checks::ScriptExecutionCache;
use bitcoin2050_block_template::{
    AssemblerOptions, TemplateBuilder, TemplateChain, TemplateError, TemplateRequest,
};
use bitcoin2050_consensus::{UnixTimeSeconds, check_proof_of_work};
use bitcoin2050_primitives::{
    Block, OutPoint, SerializedAmount, Transaction, TransactionEncoding, TransactionInput,
    TransactionOutput, Witness, hex,
};
use bitcoin2050_script::{SignatureVerifier, SpentOutput};

use crate::memory_chain::MemoryChain;
use crate::waiting::Waiting;
```

```rust
/// The next block of `chain`, whose reward goes to `payout`. A transaction that a node would refuse makes the whole
/// block be refused: it is taken out of those that wait, and the block is made again.
pub fn mine(
    &self,
    chain: &MemoryChain,
    waiting: &mut Waiting,
    payout: &[u8],
    time: u32,
) -> Result<Block, Box<dyn Error>> {
    let builder = TemplateBuilder::new(chain, &self.verifier, &self.scripts);
    let request = TemplateRequest {
        now: UnixTimeSeconds::new(time.into()),
        coinbase_output_script: payout,
        options: AssemblerOptions::DEFAULT,
    };
    let template = loop {
        match builder.build(waiting, &request) {
            Ok(built) => break built.template,
            Err(TemplateError::Invalid(refusal)) => {
                let at_fault = builder.refused_transaction(waiting, &request, &refusal)?;
                let txid = at_fault.ok_or_else(|| refusal.to_string())?;
                eprintln!("transaction {txid} is taken out: {refusal}");
                waiting.remove(&[txid])?;
            }
            Err(other) => return Err(other.into()),
        }
    };
    let mut block = template.to_block();
    // On regtest, one nonce out of two is good.
    while check_proof_of_work(&block.header, chain.network()).is_err() {
        block.header.nonce += 1;
    }
    Ok(block)
}
```

At the top of your `main.rs`:

```rust,ignore
mod memory_chain;
mod simulator;
mod waiting;

use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_primitives::{TransactionEncoding, hex};

use simulator::simulate;
```

**3. Call it.** The first number is how many blocks have transactions, and the second one the time of the last block:

```rust,ignore
let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
for block in simulate(20, now.try_into()?)? {
    println!("{}", hex::encode(&block.encode(TransactionEncoding::WithWitness)));
}
```

For transactions of your own, change `add_a_chain_of_payments`: it says what waits before each block. The whole program is in [main.rs](chain-simulator/main.rs).

### Good to know

- The same number of blocks and the same time give the same chain, to the last byte: your tests can compare.
- The first block of the network, the same for everybody, is not in the file: a node has it already. A program that starts from nothing, as [validate-blocks](../validation/README.md#check-a-chain-that-somebody-gives-you), wants it on the first line: `(head -1 sample/blocks.hex; cat chain.hex) > whole.hex`.
- All of it is in memory, and 100,000 blocks is the most.
- A block with its transactions takes 1.3 KB in the file: 50,000 make 66 MB, and a slow disk may take longer to write them than the program to mine them.
- The coins go to a script that anybody can spend, so that nothing has to be signed.

## Mine the next block of a node, on regtest

![Your test needs a block of its own, with one payment left out; you build it, and the node takes it.](mine-next-block/cover.svg)

**The situation.** You test a wallet with a node on `regtest`, and the node mines whenever you ask. But your test needs a block of its own: one that leaves a transaction out, that pays three addresses, or that arrives late. So the block must be yours. This program asks the node for what waits, builds the block, mines it, and gives it back.

![The transactions that wait in a test node go in a block, which is mined and given back.](mine-next-block/drawing.svg)

### Try it

You need a node on `regtest` with 101 blocks or more. After your address, write the command with which you ask your node, up to its options:

```sh
mine-next-block <your address> <the command that asks your node, with its options>
```

On a node where one payment waits, it says:

```text
1 transaction waits after block 107
1 transaction chosen, 1410 sat of fees
block 127e18900697f92087b7807619ccaf4897d3c5a4558fcad95b32dbdf778a16e5 accepted at height 108
```

### In your project

**In one command:** [`cookbook add mine-next-block`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-template bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-script serde_json
```

**2. Copy [node_chain.rs](mine-next-block/node_chain.rs) and [waiting.rs](shared/waiting.rs) in your folder `src`.** A block asks little of a chain: its last block, its last headers, and the coins that nobody spent. `TemplateChain` is that list, and here a node answers. Write it for whatever has them, your own database for example. One trap: a coin that a waiting transaction spends is still a coin of the chain, and must be found.

```rust
use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;

use bitcoin2050_block_template::{ChainTip, Coin, TemplateChain};
use bitcoin2050_consensus::{AncestorHeader, BlockHeight, HeaderAncestry, NetworkParameters};
use bitcoin2050_primitives::{BlockHeader, OutPoint, Transaction, hex};
use bitcoin2050_script::SpentOutput;
use serde_json::Value;

use crate::waiting::Waiting;
```

```rust
impl TemplateChain for NodeChain<'_> {
    fn network(&self) -> &'static NetworkParameters {
        &NetworkParameters::REGTEST
    }

    fn tip(&self) -> ChainTip {
        self.tip
    }

    fn version_at(&self, height: BlockHeight) -> Option<i32> {
        self.header(height).map(|header| header.version)
    }

    fn unspent_coin(&self, outpoint: &OutPoint) -> Option<Coin> {
        let (txid, index) = (outpoint.txid.to_string(), outpoint.output_index.to_string());
        // `false`: what the waiting transactions spend is still unspent in the chain.
        let answer = (self.ask)(&["gettxout", &txid, &index, "false"]).ok()?;
        let coin: Value = serde_json::from_str(&answer).ok()?;
        let confirmations = u32::try_from(coin["confirmations"].as_u64()?).ok()?;
        Some(Coin {
            height: self.tip.height + 1 - confirmations,
            is_coinbase: coin["coinbase"].as_bool()?,
            amount_sats: sats_of(&coin["value"])?,
            script_pubkey: hex::decode(coin["scriptPubKey"]["hex"].as_str()?).ok()?.into(),
        })
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod node_chain;
mod waiting;

use std::error::Error;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_block_template::script_checks::ScriptExecutionCache;
use bitcoin2050_block_template::{AssemblerOptions, TemplateBuilder, TemplateRequest};
use bitcoin2050_consensus::{UnixTimeSeconds, check_proof_of_work};
use bitcoin2050_primitives::{TransactionEncoding, hex};
use bitcoin2050_script::SignatureVerifier;

use node_chain::{NodeChain, read_waiting};
```

**3. Call it.** The node is asked by its own command, with the words that you would type:

```rust,ignore
/// The answer of the node, as it wrote it.
fn ask(question: &[&str]) -> Result<String, Box<dyn Error>> {
    let output = Command::new("bitcoin").args(["rpc", "-regtest"]).args(question).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
```

What you change for your test goes between the two first lines: take a transaction out of `waiting`, or give another script than `payout`. `payout` is a `Vec<u8>`, the script of the address that the block pays:

```rust,ignore
let chain = NodeChain::read(&ask)?;
let waiting = read_waiting(&ask, &chain)?;
let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
let request = TemplateRequest {
    now: UnixTimeSeconds::new(now.try_into()?),
    coinbase_output_script: &payout,
    options: AssemblerOptions::DEFAULT,
};
let (verifier, scripts) = (SignatureVerifier::new(), ScriptExecutionCache::new());
let template = TemplateBuilder::new(&chain, &verifier, &scripts).build(&waiting, &request)?.template;
let mut block = template.to_block();
while check_proof_of_work(&block.header, &bitcoin2050_consensus::NetworkParameters::REGTEST).is_err() {
    block.header.nonce += 1;
}
let block = hex::encode(&block.encode(TransactionEncoding::WithWitness));
println!("{}", ask(&["submitblock", &block])?);
```

A large block is too long for the words of a command: [main.rs](mine-next-block/main.rs), the whole program, gives it with `-stdin`.

### Good to know

- On regtest, one number out of two is good. On the real network, no processor finds one: there, the block goes to mining machines.
- The block is checked here before it goes to the node. If it is not good, you know why, in the words of nodes.
- The node may receive a transaction between two questions: it will be in the next block.
- The block goes to your command through its input, with the option `-stdin`: a full one is too long for a command line. Your node is in Docker? Write `docker exec -i`: without `-i`, the block does not go in.
