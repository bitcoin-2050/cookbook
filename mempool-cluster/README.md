# Choose what goes first: seven programs with mempool-cluster

You have more to do than time, or more to carry than room, and some things need others before them. These programs find what to take first, and where to stop, so that nothing else you could have done by then would be worth more: the tasks of a project, the tests of a build, the pages of a guide on a telephone. Behind them is the crate [`bitcoin2050-mempool-cluster`](https://github.com/bitcoin-2050/mempool-cluster), written for the miners of Bitcoin, who choose among transactions in the same way: the last three programs are for them, and for who pays them.

**Its speed**: 3,000 tasks that need one another are in their best order in 17 ms on ARM, and 19 ms on x86-64. The answer is exact, however many they are: at the end of each of its lines, nothing else that you could have done by then would be worth more. We found no other crate that does this work, and so there is none beside it in [the measures](#how-fast). Nothing in your list needs anything else? Then sort it by what each thing brings for what it takes: the order is the same, and a sort gives it sooner.

**Against a quantum computer**: nothing here is secret or signed, so nothing rests on what such a computer breaks.

## Before you start

**You want one of them alone?** [`cookbook take order-tasks`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-mempool-cluster
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `order-tasks`, `fail-fast`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook.

## What do you have?

| You have | Take |
| --- | --- |
| a project, and a date when it may stop | [order-tasks](#know-which-task-to-do-first) |
| two plans, and one team | [compare-plans](#choose-between-two-plans) |
| a build that takes half an hour to say that it failed | [fail-fast](#see-a-failed-build-sooner) |
| more contents than a telephone holds, or than a cache keeps | [offline-pack](#choose-what-to-carry-offline) |
| a block to fill | [fill-block](#fill-a-block-from-the-transactions-that-wait) |
| a transaction that nobody mines | [free-a-transaction](#free-a-transaction-that-is-stuck) |
| a transaction to send again, with a better fee | [replace-a-transaction](#replace-a-transaction-that-waits) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| put 3,000 tasks in order | 17 ms | 19 ms |

Each time is the middle one of five. For those of your computer: `python3 speed.py mempool-cluster`. It builds what it needs.

## Write your list

The first four programs read a list that you keep in any spreadsheet and save as CSV. Under a line of titles, each line has four cells: a name, what it brings, what it takes, and the names of those that it needs, with `;` between them:

```text
task,worth,days,needs
accounts,0,5,
catalogue,200,4,
cart,300,6,accounts;catalogue
```

- Whole numbers only. Something that takes half a day? Count in hours. Prices with cents? Count in cents. `1 000` is read as 1000. What a thing brings may be 0. What it takes is 1 at least: something that takes no time at all is a part of another line.
- Where decimals have a comma, as in French or in German, a spreadsheet puts `;` between the cells, and several needs in quotes: `cart;300;6;"accounts;catalogue"`. This is read too.
- Something is behind you? Write `done` in the third cell, or `Done`, as some spreadsheets do by themselves: those that need it may start.
- The lines are in any order. A mistake is told with its line.
- A name may have a `;` or a `,` in it, between quotes: `"paint; left wing"`. It can be needed by others, written in the same way.

## Know which task to do first

![Alone, with fifty days of work and savings for two months, the shop sells on day 23 when its tasks are done in the right order.](order-tasks/cover.svg)

**The situation.** You open a shop on line, alone, with savings for two months and fifty days of work on your list. The payment page should bring 900 euros a month, a dark mode 60. The accounts bring nothing by themselves, and the payment page needs them. Do things as they come to mind, and the money may run out with six of them started and nothing to sell. You want an order with good days to stop, when the shop earns the most that it could by then, and you want to know these days in advance.

![Tasks that need one another are put in the order that brings the most, the soonest.](order-tasks/drawing.svg)

### Try it

```sh
order-tasks mempool-cluster/order-tasks/tasks.csv
```

```text
day  23, worth 1400: catalogue, accounts, cart, payment
day  24, worth 1460: legal page
day  27, worth 1610: newsletter
day  32, worth 1860: invoices
day  34, worth 1920: dark mode
day  41, worth 2100: reviews
day  50, worth 2260: search
```

Stop at the end of any line: nothing else that you could have done by that day would be worth more. The tasks of one line go together, and most of their worth comes with the last of them: do not stop in the middle.

There are two of you? Say so, and it tells who does what:

```sh
order-tasks mempool-cluster/order-tasks/tasks.csv 2
```

```text
day   0 to   4, person 1: catalogue
day   0 to   5, person 2: accounts
day   4 to   5, person 1: legal page
day   5 to  11, person 1: cart
…
day  11 to  19, person 1: payment
…
```

### In your project

**In one command:** [`cookbook add order-tasks`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

For a tool of your own, that takes the tasks from your tracker or your database:

**1. Add the crate.**

```sh
cargo add bitcoin2050-mempool-cluster
```

**2. Copy [order.rs](shared/order.rs), [plan.rs](order-tasks/plan.rs) and [list.rs](shared/list.rs) in your folder `src`.** The last one reads a CSV. The first one puts any list in order, and the four programs of this page share it. This is all that you need to know of it:

```rust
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
```

The second one counts the days:

```rust
use crate::order::{NoOrder, Thing, best_order};

/// A good day to stop: nothing else that you could have done by then would be worth more.
#[derive(Debug, PartialEq, Eq)]
pub struct Milestone {
    pub day: i64,
    pub worth: i64,
    /// Their places in the list, in the order to do them.
    pub tasks: Vec<usize>,
}

pub fn milestones(tasks: &[Thing]) -> Result<Vec<Milestone>, NoOrder> {
    let (mut day, mut worth) = (0, 0);
    let mut milestones = Vec::new();
    for group in best_order(tasks)? {
        day += group.takes;
        worth += group.brings;
        milestones.push(Milestone { day, worth, tasks: group.members });
    }
    Ok(milestones)
}
```

At the top of your `main.rs`:

```rust,ignore
mod list;
mod order;
mod plan;

use std::path::Path;

use list::List;
use plan::milestones;
```

**3. Call it.** Here the tasks come from a CSV. Yours are in a database? Fill a `Vec<Thing>`:

```rust,ignore
let list = List::read(Path::new("tasks.csv"))?;
for milestone in milestones(&list.things).map_err(|error| list.in_words(&error))? {
    let tasks = list.names_of(&milestone.tasks).join(", ");
    println!("day {}, worth {}: {tasks}", milestone.day, milestone.worth);
}
```

The whole program is in [main.rs](order-tasks/main.rs).

### Good to know

- Your date is fixed, and falls between two lines? [offline-pack](#choose-what-to-carry-offline) looks for the tasks that are worth the most by that day, each after those that it needs. Give it the same list, and say that you count in days: `offline-pack mempool-cluster/order-tasks/tasks.csv 30 days`. It answers `29 days, worth 1710 out of 2260: nothing else that fits is worth more`.
- Both in one project? Take one with `cookbook add`, copy the file of the other beside its `order.rs`, [plan.rs](order-tasks/plan.rs) or [pack.rs](offline-pack/pack.rs), and name it in the `lib.rs` that is there, with `pub mod plan;` or `pub mod pack;`: without this line, nothing reads the file. They then share the same `Thing`. Added twice, each program has its own, and the compiler does not take one for the other.
- One task has a date of its own, before the end of the project? The program does not know it. Make a list of what must be done by then, with what it needs, and do that first.
- What it says of the end of each line is exact, however many tasks there are, and however they hang together. The crate puts up to 64 linked tasks in their best order. When there are more, because all of them need the accounts for example, `order.rs` first cuts the list in two, where the best order can be cut, and each part again. A payment at the end of a hundred steps that bring nothing is not put off.
- Five thousand tasks that hang together, with a few needs each, take less than half a second. With a hundred needs each, half a million in all, count two or three.
- With several people, each one who is free takes the first task that can start. It is a sound plan, and not always the shortest.
- After a power cut, the same program says which servers to start first: write the people who wait for each, and the minutes that it takes.

## Choose between two plans

![Two plans for one team: the program says that plan B is ahead from day 4, and plan A from day 26.](compare-plans/cover.svg)

**The situation.** Your team can do one of two things for the shop. Plan A starts with a new platform, twenty days that bring nothing, and earns more in the end. Plan B improves what is there, a little every week. The money is sure for a month, and after that nobody knows. In the meeting, each side shows its total. What you need is the day when A passes B.

![Two plans, each in its best order: which one is ahead if you stop on a given day.](compare-plans/drawing.svg)

### Try it

```sh
compare-plans mempool-cluster/compare-plans/plan-a.csv mempool-cluster/compare-plans/plan-b.csv
```

```text
mempool-cluster/compare-plans/plan-a.csv: worth 270 on day 43, when all is done
mempool-cluster/compare-plans/plan-b.csv: worth 150 on day 36, when all is done
from day 4, mempool-cluster/compare-plans/plan-b.csv is ahead
from day 26, mempool-cluster/compare-plans/plan-a.csv is ahead
```

The money lasts until day 26 for certain: take A. If it may stop before, take B.

### In your project

**In one command:** [`cookbook add compare-plans`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-mempool-cluster
```

**2. Copy [order.rs](shared/order.rs), [compare.rs](compare-plans/compare.rs) and [list.rs](shared/list.rs) in your folder `src`.** The last one reads a CSV. Each plan is first put in its best order, so that neither loses because its list was badly sorted:

```rust
use std::cmp::Ordering;

use crate::order::{NoOrder, Thing, best_order};

/// What a plan is worth from this day on, until the next task is finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finished {
    pub day: i64,
    pub worth: i64,
}

/// The plan day by day, once its tasks are in their best order: neither of the two loses because its list was badly sorted.
pub fn day_by_day(tasks: &[Thing]) -> Result<Vec<Finished>, NoOrder> {
    let (mut day, mut worth) = (0, 0);
    let mut finished = Vec::new();
    for task in best_order(tasks)?.into_iter().flat_map(|group| group.members) {
        // A task counts on the day it is finished, and not before.
        day += tasks[task].takes;
        worth += tasks[task].brings;
        finished.push(Finished { day, worth });
    }
    Ok(finished)
}
```

At the top of your `main.rs`:

```rust,ignore
mod compare;
mod list;
mod order;

use std::cmp::Ordering;
use std::path::Path;

use compare::{day_by_day, leaders};
use list::List;
```

**3. Call it.** `leaders` gives the days when the lead changes:

```rust,ignore
let (first, second) = (List::read(Path::new("a.csv"))?, List::read(Path::new("b.csv"))?);
let plan_of_first = day_by_day(&first.things).map_err(|error| first.in_words(&error))?;
let plan_of_second = day_by_day(&second.things).map_err(|error| second.in_words(&error))?;
for (day, ahead) in leaders(&plan_of_first, &plan_of_second) {
    match ahead {
        Ordering::Greater => println!("from day {day}, the first is ahead"),
        Ordering::Less => println!("from day {day}, the second is ahead"),
        Ordering::Equal => println!("from day {day}, they are worth the same"),
    }
}
```

Your tasks are in a database? Fill a `Vec<Thing>` instead of reading a list. The whole program is in [main.rs](compare-plans/main.rs).

### Good to know

- Both plans must count in the same units, and leave out what is already done, or write `done` for it.
- The days are those of one team that does one task after the other.
- The worth is that of the finished work on a given day, not what it has earned since.
- Each plan is in the order that `order-tasks` gives. It is worth the most that it can at the end of each line there. On a day between two of them, another order may have finished something more: if your date falls there, look at both lists too.

## See a failed build sooner

![The same steps of a build in another order show a failure after nine minutes, instead of twenty-six.](fail-fast/cover.svg)

**The situation.** Eight of you work on one program, and each change goes through a build: the format, the compiler, four kinds of tests. One build in three fails. In the order of today, whoever broke it learns it after 26 minutes on average, and has started something else. The step that fails the most, `unit tests`, comes after the browser tests, that take ten minutes. Put the same steps in a better order, and the bad news comes after nine minutes.

**How it works.** What a step brings is the failures that it catches, and what it takes is its seconds. The quick ones that often fail go first, after what they need. Where steps hang together, the program tries their orders, until no other one shows a failure sooner, on average.

![The steps of a build are put in the order that shows a failure the soonest.](fail-fast/drawing.svg)

### Try it

List your steps in the order of today, with how many of the last thousand builds each one broke, and its seconds:

```sh
fail-fast mempool-cluster/fail-fast/steps.csv
```

```text
checkout
format
licences
build
lint
unit tests
database
integration tests
documentation
package
browser tests
load tests
a failure shows after 518 seconds, instead of 1553
```

### For your build

There is nothing to change in your program. You run this one from time to time:

1. **Install it**: `cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-mempool-cluster --bin fail-fast`.
2. **Count.** Your build service keeps a list of the runs that failed, and the step that stopped each of them. Count them by step, over the same number of runs for all. A step that nothing ever reached, because another one fails before, looks better than it is: count it again after the change.
3. **Write what each step needs.** `browser tests` need `package`, that needs `build`. This is what keeps the new order possible.
4. **Move the steps** in the file of your build, in the order printed.

To do it from a program of yours:

**1. Add the crate.**

```sh
cargo add bitcoin2050-mempool-cluster
```

**2. Copy [order.rs](shared/order.rs), [soonest.rs](fail-fast/soonest.rs) and [list.rs](shared/list.rs) in your folder `src`.** The last one reads a CSV.

At the top of your `main.rs`:

```rust,ignore
mod list;
mod order;
mod soonest;

use std::path::Path;

use list::List;
use soonest::soonest_first;
```

**3. Call it.**

```rust,ignore
let steps = List::read(Path::new("steps.csv"))?;
let best = soonest_first(&steps.things).map_err(|error| steps.in_words(&error))?;
println!("{}", steps.names_of(&best.steps).join("\n"));
```

`best.is_certain` says whether all the other orders were tried. The whole program is in [main.rs](fail-fast/main.rs).

### Good to know

- This is for steps that run one after the other. Those that your service runs side by side are one step here, as long as the longest of them.
- The average counts the builds that fail. One that passes takes as long as before.
- For most builds, even of hundreds of steps, the order is the best there is. One may be so tangled that there are too many orders to try: after a few seconds the program gives a good one, and says that another may be a little sooner.

## Choose what to carry offline

![The best of a travel guide goes on a phone that has 80 MB free, and each walk comes with its map.](offline-pack/cover.svg)

**The situation.** You publish a travel guide. In the train there is no network, so travellers want it on their telephone: 225 MB of maps, walks and recordings, and most of them give it 80 MB. The most opened pages alone will not do, since the recording of a walk is of no use without the walk, nor the walk without its map. You know how many times each content was opened last month. This program picks the pack that people open the most, with nothing in it that does not open.

**How it works.** The best first, for the room that each takes, fills most of the telephone. But a large map may leave a hole at the end, where three small ones would have served more. So each content that does not fit is tried both ways, a pack with it and a pack without, until no other pack can do better.

![A guide of 225 MB, a phone with 80 MB free: the best goes in, and what it needs with it.](offline-pack/drawing.svg)

### Try it

```sh
offline-pack mempool-cluster/offline-pack/guide.csv 80
```

```text
phrase book
train times
map of Provence
guide of Marseille
walk to the old port
…
```

It says on the side, `77150 kB, opened 4850 times out of 6430: no pack of this size is opened more`. That is a third of the guide, and three quarters of what people open.

Alone, the room is in megabytes, and the third column of the list in kilobytes. In any other list, both are in the same unit: say it after the room, `24 hours`, `30 days`, `6000 litres`.

### In your project

**In one command:** [`cookbook add offline-pack`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-mempool-cluster
```

**2. Copy [order.rs](shared/order.rs), [pack.rs](offline-pack/pack.rs) and [list.rs](shared/list.rs) in your folder `src`:**

```rust
#[derive(Debug, PartialEq, Eq)]
pub struct Pack {
    /// Their places in the list, each after those that it needs.
    pub contents: Vec<usize>,
    /// All that it brings: how many times people opened it, for the pages of a guide.
    pub brings: i64,
    /// Its size: kilobytes for a guide, hours for a list of tasks.
    pub takes: i64,
    /// No pack of this size brings more. When this is the same as `brings`, there is no better one.
    pub most_that_one_brings: i64,
}

/// The contents that bring the most in this room, each with those that it needs. The room is in the unit of what they take.
pub fn pack(contents: &[Thing], room: i64) -> Result<Pack, NoOrder> {
    // …
}
```

At the top of your `main.rs`:

```rust,ignore
mod list;
mod order;
mod pack;

use std::path::Path;

use list::List;
use pack::pack;
```

**3. Call it.** The room is counted as the third column of the list, in kilobytes here:

```rust,ignore
let list = List::read(Path::new("pages.csv"))?;
let best = pack(&list.things, 80_000).map_err(|error| list.in_words(&error))?;
println!("{}", list.names_of(&best.contents).join("\n"));
eprintln!("{} kB, opened {} times", best.takes, best.brings);
```

The whole program is in [main.rs](offline-pack/main.rs).

**4. Or run it from a script.** The names alone go to the standard output. With the paths of your files in the first column, this makes the pack:

```sh
offline-pack files.csv 80 | tar -cf pack.tar -T -
```

### Good to know

- A film of 9 GB is written `9000000`, in kilobytes as the rest.
- It chooses for the memory of a small device too: of all the lists of stolen cards, which ones the ticket machine of a bus should know, each with the table that it needs. Say the unit: `offline-pack lists.csv 48 kilobytes`.
- The same choice empties a cache that is full: give it what the cache holds, and keep what it chooses. An album and its pictures go together, however many they are. If the cache changes all day, choose for nine tenths of its room: the tenth that is free takes what comes next, and you choose again when it is full. With 6,000 pictures in 300 albums, a choice takes 20 milliseconds.
- What nobody opened stays out, unless something in the pack needs it.
- It loads a van too: what each box is worth, its litres, and the room of the van. Say the unit after the room, and the answer is in litres: `offline-pack boxes.csv 6000 litres`.
- Up to hundreds of contents, the pack is the best there is. With thousands, the program may have to stop before it has tried enough, after a few seconds. It gives the best that it found, and says how many times the best one could be opened: "no pack of this size is opened more than 4900 times".

## Fill a block from the transactions that wait

![A payment with a tiny fee goes in the block because the next one spends it, and pays for both.](fill-block/cover.svg)

**The situation.** You mine, alone or for a pool, and a hundred thousand transactions wait for a block that holds four thousand. The best paid come first, but one that pays well may spend another that pays almost nothing, and cannot be mined without it. You want to see what your next block should earn, and compare it with what your pool gives you.

![Of the transactions that wait, those that pay the most for their size go in the block.](fill-block/drawing.svg)

### Try it

A node says what waits when you call `getrawmempool true`. The sample has five transactions:

```sh
fill-block sample/mempool.json
```

```text
d4e09cf8cf0df8bceccc648125a4fe95380d9ec361fa2a565027868379cdb857
d5ece64aaed31dd9503b2e1bd4e02221685c906ce6074dc8f03b8a173cee2982
60878f09b1eccd5351483cdfc9d6ea8db8812976d6c64348b8e2ead731962dae
80e08617c980029b023bab9d9dc5bf9253b2358a7787aea9d688bb732605f984
3c594ee87f75af75284e5a64b6768cb148b15e5a20b6b2ac12970bed826f5fc7
107539 satoshis for 3248 weight units
```

The first one pays 1 satoshi per virtual byte, the least of all. It is there because the second spends it, and pays for both.

Give less room, 2,700 weight units, and one of them waits for the block after:

```sh
fill-block sample/mempool.json 2700
```

```text
…
107116 satoshis for 2687 weight units
```

With your own node, one command writes the file. It asks for your password:

```sh
curl --user you --data '{"method":"getrawmempool","params":[true]}' http://127.0.0.1:8332/ > mempool.json
```

The refusal of a node goes in the file too, and `fill-block` shows it: `the node answered: Loading block index…`. To a wrong password, a node says nothing at all, and the file is empty.

### In your project

**In one command:** [`cookbook add fill-block`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-mempool-cluster serde_json
```

**2. Copy [mempool.rs](shared/mempool.rs) and [order.rs](shared/order.rs) in your folder `src`.** The first one reads the answer of the node, and gives the block:

```rust
/// The transactions that go in the next block, in its order, when it has `room` weight units.
pub fn next_block(transactions: &[Thing], room: i64) -> Result<Vec<usize>, Box<dyn Error>> {
    let mut list: Vec<(FeeAndWeight, &[usize])> = Vec::with_capacity(transactions.len());
    for Thing { brings, takes, needs } in transactions {
        list.push((FeeAndWeight::transaction(*brings, *takes)?, needs));
    }
    match fill_block(&list, room) {
        Ok(block) => Ok(block.transactions),
        // Older nodes let more than 64 transactions hang together.
        Err(FillBlockError::ClusterTooLarge { .. }) => Ok(best_that_fit(transactions, room)?),
        Err(error) => Err(error.into()),
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod mempool;
mod order;

use std::path::Path;

use mempool::{USUAL_ROOM_WEIGHT_UNITS, Waiting, next_block};
```

**3. Call it**, with what the node answers to `getrawmempool true`, in a file:

```rust,ignore
let waiting = Waiting::read(Path::new("mempool.json"))?;
for place in next_block(&waiting.transactions, USUAL_ROOM_WEIGHT_UNITS)? {
    println!("{}: {} satoshis", waiting.txids[place], waiting.transactions[place].brings);
}
```

`Waiting::from_answer` takes the same answer without a file. The whole program is in [main.rs](fill-block/main.rs).

### Good to know

- This is the choice alone. To build the block and mine it, see [block-template](../block-template/README.md).
- A second argument gives the room of the block, in weight units. Without it, it is a whole block, less 8,000 units for its header and its coinbase.

## Free a transaction that is stuck

![A customer paid on Friday with too small a fee; you add the exact amount that brings the payment into the next block.](free-a-transaction/cover.svg)

**The situation.** A customer paid you last Friday, with a fee that was right on that day. Since then fees went up, and nobody mines the payment. You cannot change it, since you did not sign it. But you can spend what you were sent, even now, in a new transaction to yourself that pays more: to earn that fee, a miner has to take both. How much is enough? Too little and you wait again, too much and you lose what you were paid.

![A payment with too small a fee waits; you spend it with a better one, and a miner takes both.](free-a-transaction/drawing.svg)

### Try it

One of the five transactions of the sample, and a small block of 2,700 units, where it does not fit:

```sh
free-a-transaction sample/mempool.json 3c594ee87f75af75284e5a64b6768cb148b15e5a20b6b2ac12970bed826f5fc7 2700
```

```text
a child that pays 9644 satoshis brings it in
```

Without the last number, the program takes a whole block of the network.

### In your project

**In one command:** [`cookbook add free-a-transaction`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-mempool-cluster serde_json
```

**2. Copy [mempool.rs](shared/mempool.rs), [order.rs](shared/order.rs) and [child.rs](free-a-transaction/child.rs) in your folder `src`.** The last one adds a child to those that wait, and tries fees, half of the way each time:

```rust
// Halves: `too_little` never brings it in, `enough` always does.
let (mut too_little, mut enough) = (LEAST_SATS - 1, MOST_SATS);
while enough - too_little > 1 {
    let middle = too_little + (enough - too_little) / 2;
    if gets_in(middle)? {
        enough = middle;
    } else {
        too_little = middle;
    }
}
Ok(Answer::Pay(enough))
```

At the top of your `main.rs`:

```rust,ignore
mod child;
mod mempool;
mod order;

use std::path::Path;

use child::{Answer, fee_of_the_child};
use mempool::{USUAL_ROOM_WEIGHT_UNITS, Waiting};
```

**3. Call it**, with what the node answers to `getrawmempool true`, in a file. `txid` is a `String`, the name of the one that waits:

```rust,ignore
let waiting = Waiting::read(Path::new("mempool.json"))?;
let stuck = waiting.place_of(&txid)?;
match fee_of_the_child(&waiting.transactions, stuck, USUAL_ROOM_WEIGHT_UNITS)? {
    Answer::NoChildNeeded => println!("it is in the next block already"),
    Answer::Pay(fee_sats) => println!("a child that pays {fee_sats} satoshis brings it in"),
    Answer::NoReasonableFee => println!("the block has no room for the two"),
    Answer::GroupIsFull { count, .. } => println!("no child can help: {count} hang together with it"),
}
```

The whole program is in [main.rs](free-a-transaction/main.rs).

### Good to know

- Pay a little more than it says: others will arrive before the next block.
- Nodes let 64 transactions hang together, in 101,000 virtual bytes, and refuse one more: `too-large-cluster`. When the payment is in such a group, no child can help, and the program says so.
- It counts a child of one input and one output, `CHILD_WEIGHT_UNITS` in `child.rs`. Add 272 units for each more input.
- You are the one who paid? Replace the transaction instead, as [below](#replace-a-transaction-that-waits): it costs less, since there is no child to pay for.

## Replace a transaction that waits

![You send your payment again with a better fee, and you know the exact amount before you sign.](replace-a-transaction/cover.svg)

**The situation.** This time you are the one who paid, and too little. You can sign the same payment again with a better fee, and nodes throw the old one away for the new one. But they refuse it when it pays one satoshi less than their rules ask, and their answer does not say how much was missing. This program says the amount before you sign.

**How it works.** Nodes ask for two things. The new version pays for all that it puts out, and for its own way. And miners earn more with it, whatever the room that they have left.

![Your payment waits; you sign it again with a fee that nodes and miners prefer.](replace-a-transaction/drawing.svg)

### Try it

```sh
replace-a-transaction sample/mempool.json d4e09cf8cf0df8bceccc648125a4fe95380d9ec361fa2a565027868379cdb857
```

```text
the old version and what spends it: 2, 100304 satoshis
the new version has to pay 100607 satoshis
```

Look at the first line before you sign. Somebody has already spent this transaction, in another that pays 100,000 satoshis: it would disappear, and you would pay in its place. Better to leave it alone.

### In your project

**In one command:** [`cookbook add replace-a-transaction`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-mempool-cluster serde_json
```

**2. Copy [mempool.rs](shared/mempool.rs), [order.rs](shared/order.rs) and [replacement.rs](replace-a-transaction/replacement.rs) in your folder `src`.** The second rule is one comparison, for every room at once:

```rust
let mut is_better = |fee_sats: i64| -> Result<bool, Box<dyn Error>> {
    new[old].brings = fee_sats;
    let after = earnings(&among(&new, &left))?;
    Ok(after.compare(&before) == DiagramComparison::Better)
};
```

At the top of your `main.rs`:

```rust,ignore
mod mempool;
mod order;
mod replacement;

use std::path::Path;

use mempool::Waiting;
use replacement::replacement_of;
```

**3. Call it**, with what the node answers to `getrawmempool true`, in a file. `txid` is a `String`, the name of the old version:

```rust,ignore
let waiting = Waiting::read(Path::new("mempool.json"))?;
let old = waiting.place_of(&txid)?;
let new = replacement_of(&waiting.transactions, old, None)?; // Some(500) for another size, in virtual bytes
println!("the new version has to pay {} satoshis", new.fee_sats);
```

The whole program is in [main.rs](replace-a-transaction/main.rs).

### Good to know

- The new version must spend the same coins. If it is larger or smaller, give its size in virtual bytes as the last argument.
- Recent nodes ask for a little less than this program says, and older ones for as much.
