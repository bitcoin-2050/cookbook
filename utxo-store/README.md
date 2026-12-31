# Use each thing once: nine programs with utxo-store

A gift card never pays twice, even when two tills take it at the same instant and the power goes off in the middle. A ticket enters once, an event is handled once. The crate [`bitcoin2050-utxo-store`](https://github.com/bitcoin-2050/utxo-store) keeps, in a folder, the list of what can still be used, and refuses what was used already. One payment, on the disk before the till answers, takes a few milliseconds.

**Its license**: the crate is under the GNU AGPL. Give your till to a shop, or let others use it over a network, and you owe them its whole source. The programs of this page are under the Apache License: [what each one asks](#license).

**Its speed**: among 20 million things, a step that takes 6,000 out and puts as many in lasts 3.1 ms, where RocksDB takes 7.0 ms, and the folder is a third smaller. Here, neither waits for the disk. RocksDB loads such a set in 1.6 s on ARM, where the crate takes 1.4 s, and in 3.0 s against 2.1 s on x86-64. For one question, `grep` in the CSV is sooner on x86-64: `load-parts` checks every byte of its folder when it opens it, and a program that keeps it open has the next answers in a few microseconds. `awk` leaves out the lines that come twice as fast or faster, and forgets them when it ends. [All the measures](#how-fast), and [those of the crate](#the-crate-beside-three-others).

**Against a quantum computer**: the calls of [ticket-doors](#let-each-ticket-in-once-at-any-door) are made to resist one. The folders are not encrypted. Where one holds the hash of a code and not the code, it rests on SHA-256, and what counts is how long the code is: an invitation has 256 random bits, a gift card 160; as far as is known, such a computer would only try faster, and still need far too many tries to find them. A [short code of 80](#sell-gift-cards-that-never-pay-twice), that somebody types, would not be enough.

## Before you start

**You want one of them alone?** [`cookbook take gift-cards`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book. To see one at work first, [`cookbook play gift-cards`](../README.md#play-one) builds it in the cache of your account, and plays it in a folder that goes away.

Build the programs, once. It takes a minute, and needs a C compiler for one of them, `follow-chain`:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-utxo-store
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name: `gift-cards`, `ticket-doors`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook. `regtest` is a Bitcoin network for tests, and a small chain of it is in `sample/blocks`. For your own node, give its folder `blocks`, and say `mainnet` in place of `regtest`. The node of Bitcoin 2050 packs its blocks in files of its own, which these programs do not read.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

## What do you have?

| You have | Take |
| --- | --- |
| events delivered twice, or logs sent again | [seen-before](#drop-what-was-seen-already) |
| gift cards, vouchers, credit to use bit by bit | [gift-cards](#sell-gift-cards-that-never-pay-twice) |
| tickets, and several doors | [ticket-doors](#let-each-ticket-in-once-at-any-door) |
| a sale where everybody comes at the same second | [sell-seats](#sell-the-seats-when-everybody-comes-at-once) |
| a game, where a sword that changes hands must never be there twice | [things.rs](#the-file-that-most-of-them-share), and its steps |
| invitations, links to sign in, sessions that end | [invitations](#send-invitations-that-work-once-and-end) |
| a list of millions of things, in a CSV file | [load-parts](#load-millions-of-things-from-a-csv-file) |
| loyalty points that end after a year | [loyalty-points](#count-loyalty-points-and-take-a-day-back) |
| a Bitcoin node, and a need for its coins | [follow-chain](#keep-the-coins-of-a-chain-up-to-date) |
| one coin to look up | [is-it-spent](#know-whether-a-coin-is-still-there) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| load a table of a million rows | 0.38 s | 0.61 s |
| open it, and find one row among a million | **76 ms**, instead of 0.18 s with grep | 0.17 s, and 19 ms with grep |
| leave out those seen before, of a million events | **0.65 s**, instead of 0.71 s with awk, that forgets | 1.50 s, and 1.10 s with awk, that forgets |
| renew 6,000 rows out of 2 million, a hundred times, each time on the disk before the next | **2.31 s**, instead of 3.33 s with RocksDB | **4.07 s**, instead of 7.69 s with RocksDB |
| the same, beside a table of SQLite | **2.28 s**, instead of 9.56 s with SQLite, from Python | **4.04 s**, instead of 12 s with SQLite, from Python |
| load 10 million rows that are in order, on every processor | **0.84 s**, instead of 2.64 s with RocksDB, given a thousand rows at a time | **0.62 s**, instead of 6.35 s with RocksDB, given a thousand rows at a time |
| the same, beside the other way of RocksDB | 0.75 s, and 0.43 s with RocksDB, given whole tables made apart | 0.60 s, and 0.56 s with RocksDB, given whole tables made apart |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py utxo-store`. It builds what it needs.

Where the usual tool is ahead:

- **Open it, and find one row among a million**: `grep` reads the file once. `load-parts` first checks every byte of its table, that is sorted, and then answers any number of questions.
- **Leave out those seen before, of a million events**: `awk` keeps what it has seen in memory, and forgets it when it ends. Here it is on the disk, for the next time.
- **The same, beside the other way of RocksDB**: RocksDB takes in tables as they are, when your program has sorted and written them itself. Here you give rows.

## The crate beside three others

A set of 20 million things, and 300 steps that each take 6,000 out and put as many in:

| | The crate | RocksDB | LMDB | redb |
| --- | ---: | ---: | ---: | ---: |
| one step | **3.1 ms** | 7.0 ms | 27 ms | 93.2 ms |
| find 1,000 of them on the disk, 1 thread | **104 ms** | 116 ms | 122 ms | 169 ms |
| the same on the disk, 16 threads | **7.6 ms** | 10.7 ms | 17.3 ms | 16.9 ms |
| find 1,000 in memory, 1 thread | **230 µs** | 940 µs | 660 µs | 510 µs |
| the same in memory, 16 threads | **90 µs** | 290 µs | 180 µs | 250 µs |
| load them, given in batches | 1.4 s | 1.6 s | 2.8 s | 17.7 s |
| their size on the disk | **1.2 GB** | 1.8 GB | 3.7 GB | 4.6 GB |
| the most memory taken | **750 MB** | 755 MB | 4.0 GB | 2.1 GB |

Here, **none of the four waits for the disk at each step**: this is the speed of the work, and not that of a ledger. The programs of this page do wait for it, and the stores are then closer to each other. A program whose threads write the tables of RocksDB while the rows come loads them sooner than the crate: RocksDB takes them in as they are. All the cores of a 64-bit ARM processor. [The crate](https://github.com/bitcoin-2050/utxo-store) says how to measure it again, and has the same table for x86-64: LMDB is ahead there when 16 threads look for things on the disk.

## The file that most of them share

The crate was made for the coins of Bitcoin, and keeps their words: a coin, a script, a block. You need none of them. [things.rs](shared/things.rs) is a door between these words and yours, and five of the programs below use it. A **thing** is what exists once: a card, a ticket, a seat. You write a number and a text on it:

```rust
/// What you write on a thing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Thing {
    /// Cents, a time, a count: up to 2,100,000,000,000,000.
    pub number: u64,
    /// Up to 9,999 bytes.
    pub text: Vec<u8>,
}
```

You find it again by its **key**: `key_of(b"seat B12")`. And you change the folder by **steps**. A step takes some things out and puts others in, all of it or nothing: when two players trade a sword for gold, both go out and come back in other hands, and a server that falls in the middle leaves no second sword. When `change` comes back, it is on the disk for good:

```rust
pub fn change(&mut self, taken: &[Key], put: Vec<(Key, Thing)>) -> Result<u64, NotDone> {
```

There are four more functions to know: `open`, `open_or_make`, `get`, and `now`, which goes through everything. The first two take the name of what the folder keeps, `"gift cards"` for example, and write it there: give each kind of thing a folder of its own, and a program that is given the folder of another one says `this folder keeps gift cards, and not invitations`, and changes nothing. One program at a time has a folder, to read it too. The next one waits for its turn, five seconds at most, then says that somebody else is there. Another program wants to look while yours works? Let yours answer it, as [sell-seats](#sell-the-seats-when-everybody-comes-at-once) does with `/sales`. The crate has other functions for its own upkeep, `maintain`, `checkpoint`: you need none of them, it does that work by itself.

Put `things.rs` in `src` itself, with `mod things;` in your `main.rs` or your `lib.rs`: the other files look for it there, under the name `crate::things`.

**Whoever has the folder reads it**: the names of the guests, the buyers, the points. Nothing in it is encrypted. Keep it on a disk that is, and lock the copies that leave the building, with [backup-folder](../zstd/README.md#save-a-folder-every-night-on-a-disk-that-is-not-yours).

The extracts of the programs below call `command::say`, which prints a line, and `in_words` or `in_folder`, which add the name of the folder to an error. In your program, `println!` and a bare `?` do.

**When a disk fails.** A power cut takes nothing back, not even in the first instants of a new folder: start the program again, and it goes on. When the disk is full, or a file may not be read, a program that does one thing gives the words of the system, and does it once that is put right. One that serves for months keeps its folder open, and there the crate writes nothing more after a failure, so that nothing goes over what may be half written. So [sell-seats](#sell-the-seats-when-everybody-comes-at-once) and [ticket-doors](#let-each-ticket-in-once-at-any-door) open the folder again for the next one who asks, and go on by themselves as soon as the disk has room. Their error output has a line when it fails, and one when it works again. `KeptOpen`, in `things.rs`, does it. In a server of yours that keeps `Seen`, `Cards` or `Invitations` open, open them again after an error `Failed`.

But a disk grows old, and a copy may miss a file. The folder then refuses to open, and changes nothing: **your last copy brings it back**. Keep one. While nobody uses the folder, `cp -R` is enough.

Without a copy, only the last steps can be done without. The crate writes them one after the other in a journal, up to 144 of them, and then all that is still in memory in one piece, the largest file of a small folder. Damage among the last steps: the program says how many cannot be read, and `open_before_the_damage` goes back to the last one that can. Damage in that piece, or in another file: nothing goes back before it. Each program below says which of the two it is, in the words of its trade, with what to do next.

One small file, `SYNCED`, says which step is the last one. Without it, the folder opens, and nobody could see that the end of the journal was cut too. So the program says it once, with the number of the last step that it has: compare it with that of your last receipt.

## Drop what was seen already

![The service that takes the payments sends the same message twice, and the shop ships one parcel.](seen-before/cover.svg)

**The situation.** A payment service tells your shop that order 1041 is paid. Your server is slow that second, so the service sends the event again, as all of them do, and you ship two parcels. Or a machine sends you its log of the day after a cut, with the half that you had already. You want each event once, today or in six months, and none lost.

**In thirty years**: still closed, with [a secret](#hide-which-numbers-you-have-seen) of 256 bits; as far as is known, a quantum computer would only try faster, and still need far too many tries to find it. Without one, a number that somebody can guess is found today.

![Each event goes through the first time, and is dropped when it comes again, even a day later.](seen-before/drawing.svg)

### Try it

Two days of events. The second file starts with one of the first:

```sh
seen-before events utxo-store/seen-before/monday.txt
seen-before events utxo-store/seen-before/tuesday.txt
```

```text
evt_1041 order.paid 1999
evt_1042 order.paid 4500
evt_1043 order.sent 1041
evt_1044 order.refunded 4500
evt_1045 order.paid 1250
```

Under the lines, it says how many were new. It also works behind another program: with `tail -f app.log | seen-before events`, a line that comes alone goes out at once. And it runs a command of yours the first time only:

```sh
seen-before --once parcels evt_1041 echo ship the parcel of order 1041
seen-before --once parcels evt_1041 echo ship the parcel of order 1041
```

```text
ship the parcel of order 1041
```

### Hide which numbers you have seen

Each event is kept as a hash. That hides a long text, and not a number: whoever copies the folder tries them all, ten million in a second, and finds `evt_1041`, or the number of a meter or of a patient. When this matters, start the folder with a secret, in a file that is somewhere else:

```sh
seen-before --secret meters.secret meters utxo-store/seen-before/monday.txt
seen-before --secret meters.secret meters utxo-store/seen-before/tuesday.txt
```

The program draws `meters.secret` the first time, for your account alone. Without it, the folder only says how many events there are. Keep a copy of the file, apart from those of the folder: without it, nobody can use the folder any more, and you neither. The program refuses another secret, and a folder with a secret when you give none, because everything would come out a second time.

### In your project

**In one command:** [`cookbook add seen-before`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-utxo-store bitcoin2050-primitives getrandom
```

**2. Copy [things.rs](shared/things.rs), [seen.rs](seen-before/seen.rs) and [secret.rs](seen-before/secret.rs) in your folder `src`**, with [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs), which write the secret whole or not at all. For a server, one function does it all:

```rust
/// Acts on an event if it is the first time. If the power goes off just after the act, it is done once more, and never forgotten.
pub fn once<Failure: From<NotDone>>(
    &mut self,
    event: &[u8],
    act: impl FnOnce() -> Result<(), Failure>,
) -> Result<bool, Failure> {
    let key = self.key_to_act_on(event)?;
    if self.things.get(&key)?.is_some() {
        return Ok(false);
    }
    act()?;
    self.things.change(&[], vec![(key, Thing::default())])?;
    Ok(true)
}
```

For a whole file, or what another program says, take `pass_new_lines`: it looks thousands of lines up together.

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod new_file;
mod secret;
mod seen;
mod things;

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use seen::{Seen, once_in_turn};
```

**3. Call it where an event arrives.** Open `Seen` when your server starts, with `open_or_make` or `open_or_make_with_secret`.

While `once` acts, nobody else has the folder. For an act that lasts, a program to run or another server to call, take `once_in_turn`: the other events go on meanwhile, and the same one waits until the first has ended. You give it a folder beside, for the empty files that make it wait, and a function that opens `Seen` for an instant: in a server with several threads, `Seen` stays open in a `Mutex`, and this function takes its lock. `do_it(event)` is yours, and gives a `Result<(), Box<dyn std::error::Error>>`:

```rust,ignore
let seen = Mutex::new(Seen::open_or_make(Path::new("seen"))?);
let in_turn = || Ok(seen.lock().unwrap_or_else(PoisonError::into_inner));
let event = "evt_1041";
let is_first = once_in_turn(Path::new("seen.turns"), in_turn, event.as_bytes(), || do_it(event))?;
```

`is_first` is false for an event that came already, and `do_it` was not called. In [main.rs](seen-before/main.rs), the act is to run a program.

Give the **number** of the event, `evt_1041`, and not its whole text: the date often changes when it is sent again. For the lines of a file, `event_of` in `seen.rs` says what makes two of them the same.

### Good to know

- The act comes first, and is remembered next. A cut between the two does it twice. If twice is worse for you than never, turn the two lines round.
- What left the program counts as seen, read or not. With `| head -2`, the other lines of a short file will not come again; those of a long one may, and the program then ends with 1 and says how many. To look without remembering, add `--look` in front.
- Lines go out first and are remembered next, up to a megabyte of them at a time: tens of thousands of short ones. If the disk is full, or the power goes off between the two, that whole piece may come out again the next time. The program ends with 1, and says how many lines that is. Where twice is worse than late, give each event to `--once`.
- `seen-before --once` lets the other events go on while your command runs, however long it takes. The same event, given a second time meanwhile, waits for its end. The small files of `parcels.turns` are for that: one for each event on its way, empty, and gone at the end. The one that is called `gate` stays.
- Three million events, half of them repeated, go through in 2.4 seconds, and take 60 MB on the disk. The program needs 260 to 400 MB of memory for it, the most when the lines are short.
- After a damage, `seen-before --go-back events`: what is forgotten comes out a second time.

## Sell gift cards that never pay twice

![A gift card of 50 euros is used bit by bit, and two tills that take its last euros at the same instant are not both paid.](gift-cards/cover.svg)

**The situation.** Your bookshop sells gift cards before Christmas, 600 of them. Each is paid with in several times, at two tills. One evening both tills take the last ten euros of the same card. Or the power goes off just after a payment, and the card is full again the next day. And your accountant asks what you still owe.

**In thirty years**: still closed, for a code of 160 random bits, as the program draws them. The folder has the SHA-256 of each one; as far as is known, a quantum computer would only try faster, and still need far too many tries to find it. A short code of 16 letters, that the program takes too, has 80: they hold against the computers of today, and that one would find them in a copy of the folder.

![A card is sold, then paid with in several times; it never pays more than it holds.](gift-cards/drawing.svg)

### Try it

```sh
gift-cards cards sell 5000
```

It prints a code of your own, eight groups such as `8302-RTVM-1W3M-1VN4-…`, and the card holds 50.00. Print it as a QR code too: the till reads it at once. If your cards are printed with their codes, or typed by hand, give the code yourself. It has 32 letters, or 16. Then pay, twice:

```sh
gift-cards shop sell 5000 F6R0-GFY7-PK6E-22A4
gift-cards shop pay F6R0-GFY7-PK6E-22A4 3000
gift-cards shop pay F6R0-GFY7-PK6E-22A4 3000
gift-cards shop balance F6R0-GFY7-PK6E-22A4
gift-cards shop owed
```

```text
F6R0-GFY7-PK6E-22A4 holds 5000 cents, receipt 1
paid, 2000 cents left, receipt 2
2000 cents left
cards: 1, owed: 2000 cents
```

The second payment is refused: `only 2000 cents are left`. `balance` is for the customer who asks what is left, and `owed` for your accountant. Somebody has two cards? `gift-cards shop pay <code> <code> 3000` empties the first one, then takes the rest from the second, in one step.

### In your project

**In one command:** [`cookbook add gift-cards`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-utxo-store bitcoin2050-primitives getrandom
```

**2. Copy [things.rs](shared/things.rs) and [cards.rs](gift-cards/cards.rs) in your folder `src`.** A payment takes the card out, and puts it back with what is left, in one step:

```rust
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
```

At the top of your `main.rs`:

```rust,ignore
mod cards;
mod things;

use std::path::Path;

use cards::{Cards, new_code};
```

**3. Call it from your till.** This sells a card of 50.00, then pays 30.00 with it. The amounts are in cents:

```rust,ignore
let mut cards = Cards::open_or_make(Path::new("cards"))?;
let code = new_code()?;
let sold = cards.sell(&code, 5_000)?;
println!("{code} holds {} cents, receipt {}", sold.cents_left, sold.number);
let paid = cards.pay(&code, 3_000)?;
println!("paid, {} cents left, receipt {}", paid.cents_left, paid.number);
```

The rest is in [main.rs](gift-cards/main.rs).

**4. Print the number of the receipt.** It is the number of the step, and it is worth a lot the day when a disk fails. Here is what the program says then:

```text
cards: a file is damaged or missing, and receipts 10 to 20 cannot be read. Nothing was changed. Put back your last copy of the folder, or run
`gift-cards cards go-back`: then do again the sales and the payments of the receipts that are missing, before you take a card
```

A sale is done again with the code of the card, `gift-cards cards sell 5000 <code>`. Until all of them are done, a card that was used on receipt 12 holds again what it held.

### Good to know

- The folder has the SHA-256 of each code and not the code: whoever copies it sees what each card holds, and cannot spend it. It also means that a code is shown once: print it.
- The power went off while a till was paying? `balance` says what the card holds now. Compare it with the last receipt of the customer, and you know whether that payment was done.
- A card holds 1,000.00 at most, 100,000 cents: more is taken for a typing error. To sell larger ones, change `MOST_CENTS` in `cards.rs`.
- A code never has the letters I, L, O and U. Typed all the same, they are read as 1, 1, 0 and V, which they look like.
- Behind a web page, limit how many codes a visitor may try.
- Two tills may run the program at the same time: they take turns. For hundreds of payments a second, do as in [sell-seats](#sell-the-seats-when-everybody-comes-at-once).

## Let each ticket in once, at any door

![The first person who shows a ticket comes in, and the four friends who have its photo are stopped at every door.](ticket-doors/cover.svg)

**The situation.** A concert, 1,200 people, and three doors with a scanner each. Somebody sent the photo of their ticket to four friends. The first one is welcome; the others must be stopped, at whatever door they come. The scanners speak over the Wi-Fi of the hall, where anybody may listen, and somebody who can write on it would open the doors.

**How it works.** The hall and each door have a pair of keys. A door calls the hall, both prove who they are, and what they say is encrypted. So the hall knows which door speaks, and a door knows that this is the hall.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM-768 and X25519, or take the secrets from one of the two computers during the call. The signatures of the two ends rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![Two doors scan the same ticket: one lets the person in, the other one is told that they are there. Somebody on the Wi-Fi opens nothing.](ticket-doors/drawing.svg)

### Try it

Without a word more, the program plays an evening, with somebody on the Wi-Fi who tries everything:

```sh
ticket-doors
```

```text
ana, at the north door:               welcome
a copy of her ticket, at the south:   already inside
somebody listens to the Wi-Fi:        welcome, and they read nothing
they change one bit:                  the door stays closed
they send a true scan again:          0 let in
they answer in place of the hall:     another key answers, or a program of another name, or somebody stands in the middle
they come with a door of their own:   the other end does not let us in: is our public key in its list, and are the two clocks right?
```

Now for real. Make the keys, and put the public key of each door in the folder of those that may call:

```sh
mkdir doors
ticket-doors new-keys hall
ticket-doors new-keys north
cp north.public doors
ticket-doors serve 127.0.0.1:7100 hall.secret doors inside utxo-store/ticket-doors/tickets.txt
```

In another terminal, the north door. A scanner of the shops is a keyboard: it types the code and the key Enter. Type `K7QM3F0T` twice, then `leave K7QM3F0T`, then `list`:

```sh
ticket-doors scan 127.0.0.1:7100 north.secret hall.public north-scans
```

`north-scans` is a folder that the door makes, for the scans that have no answer yet.

It answers each line:

```text
welcome
NO, already inside for 4 seconds, by the door north
goodbye
0 inside:
```

Now stop the hall with Ctrl+C, and scan `9XBA52WE`. After five seconds at most, the door says `NO ANSWER, scan it again here`. Start the hall again with the same line, as late as you like, and scan `9XBA52WE` again: `welcome`. Who was inside still is, and the doors call again by themselves.

### In your project

**In one command:** [`cookbook add ticket-doors`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-utxo-store bitcoin2050-primitives getrandom
cargo add bitcoin2050-private-line --features fast-signatures
```

**2. Copy three files in your folder `src`**: [things.rs](shared/things.rs), [hall.rs](ticket-doors/hall.rs), who is inside, and [doors.rs](ticket-doors/doors.rs), what the two say to each other in a call of the crate `private-line`. Nobody asks "is this ticket used?" and then lets the person in: another door could pass between the two. The person is let in, and the folder says no if they are there already:

```rust
match inside.change(&[], vec![(key, Thing { number: now, text: person.to_bytes() })]) {
    Ok(_) => Ok(Answer::Welcome),
    Err(NotDone::AlreadyThere(_)) => {
        // …
    }
    // …
}
```

**3. In the hall**, give each door that calls to `answer_door`.

At the top of the `main.rs` of the hall:

```rust,ignore
mod doors;
mod hall;
mod things;

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use bitcoin2050_private_line::{CallError, Door, OwnKey, PeopleInFolder, serve};

use doors::{PURPOSE, answer_door};
use hall::Hall;
```

`doors` is the folder of the public keys of the doors, and `tickets.txt` has a ticket on each line:

```rust,ignore
let hall = Hall::open(Path::new("inside"), &std::fs::read_to_string("tickets.txt")?)?;
let people = PeopleInFolder::new(Path::new("doors"))?;
let list = Arc::new(Door::new(PURPOSE, OwnKey::from_file("hall.secret")?, people)?);
let own_list = Arc::clone(&list);
let listener = TcpListener::bind("192.168.1.10:7100")?;
serve(&listener, &list, move |from, line| {
    let log = |said: &str| println!("{said}");
    match line.and_then(|line| answer_door(line, &own_list, &hall, log)) {
        Err(error) if error != CallError::HungUp => println!("{from}: {error}"),
        _ => {} // the door has hung up
    }
})?;
```

**4. At the door**, make one `Scanner` when the program starts: it signs the keys of the day, seconds on a small computer. What the hall did not answer is kept in the folder `unanswered`, and is asked again.

At the top of the `main.rs` of the door:

```rust,ignore
mod doors;
mod hall;
mod things;

use std::path::Path;

use bitcoin2050_private_line::{Caller, OwnKey, read_person};

use doors::{Order, PURPOSE, Scanner, UNANSWERED, is_out_of_the_list};
use things::Things;
```

Give each ticket to its `ask`. `opens` is for your lock or your green light, and `text` for the screen. `ticket` is a `String`, that the scanner gives:

```rust,ignore
let caller = Caller::new(PURPOSE, OwnKey::from_file("north.secret")?);
let hall = read_person(Path::new("hall.public"))?;
let unanswered = Things::open_or_make(Path::new("unanswered"), UNANSWERED)?;
let mut door = Scanner::new("192.168.1.10:7100", caller, hall, unanswered);
match door.ask(Order::Enter, &ticket) {
    Ok(verdict) if verdict.opens => println!("{}", verdict.text),
    Ok(verdict) => println!("NO, {}", verdict.text),
    Err(error) if is_out_of_the_list(&error) => println!("this door is not in the list: {error}"),
    Err(error) => println!("scan it again: {error}"),
}
```

Both are in [main.rs](ticket-doors/main.rs).

**5. Install it.** On the computer of the hall, `serve` with its address on the Wi-Fi, `192.168.1.10:7100`, instead of `127.0.0.1:7100`. On each door, a small computer such as a Raspberry Pi with the scanner plugged in, its own `.secret`, and `hall.public`. When you copy a public key from one to the other, compare the digits that `new-keys` shows.

### Good to know

- The secret of each call comes out of ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519. The signatures are those of SHRINCS (BIP 363), still a draft. Whoever listens sees no more with a quantum computer than without: see [what it would see](../private-line/README.md#what-a-quantum-computer-would-see).
- **On the computer of each door**, beside `north.secret`, comes `north.day-….secret`: the keys that a program signs once or twice a day, in a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and in five to seven times as long without it. Keep both files out of your copies. The hall has `hall.secret` alone.
- A scanner is stolen? Remove its file from the folder `doors`. It counts at the next ticket, even on a line that is open: the scanner then shows `THIS DOOR IS OFF, go to another one`.
- The Wi-Fi falls after the hall said yes, and before the door heard it. The door keeps the number of the scan on its disk until it has the answer. Whoever shows this ticket again **at this door**, an hour later or after the door was started again, has the same number, and the hall says again what it had said: `welcome`. Once the door has heard it, the number is forgotten, and a copy of the ticket is refused. So after `NO ANSWER`, never open by hand: scan again.
- At another door, that ticket is refused: `already inside for 40 seconds, by the door north`. Send the person to the north door. If that door is broken for good, and you know the person, type `leave` and the ticket, then scan it.
- Somebody on the Wi-Fi may hold a true scan back, to let it go later. It is worth nothing then: a scan has an end, five seconds after the ticket was read, and the hall does nothing after it.
- They may also jam the radio, or cut the lines. The doors then have no answer, and nobody enters. When it matters, take a cable, or a Wi-Fi with a password for the doors alone.
- Add a ticket to the file, and start the hall again, to sell at the last minute.
- After a damage, `ticket-doors go-back inside`: the tickets that it has forgotten can enter a second time, so look at who shows them.

## Sell the seats, when everybody comes at once

![Two thousand people want five hundred seats at the same second, and no seat is sold to two of them.](sell-seats/cover.svg)

**The situation.** The sale opens at ten. At ten and one second, 2,000 people want your 500 seats. Each answer must be on the disk before you give it: a seat that you sold twice is a fight in the hall. But a disk needs a few milliseconds for each write, and one write for each buyer makes the last one wait for two seconds, or be thrown out by your web server.

**How it works.** One thread has the folder. While the disk writes, the buyers who come wait in a queue. Then the thread takes all of them, decides one after the other, writes **once**, and answers everybody.

![Two thousand people want five hundred seats at the same second: each seat is sold once, and one write to the disk serves them all.](sell-seats/drawing.svg)

### Try it

The same rush twice: up to 1,000 buyers for one write, then a write for each:

```sh
sell-seats rush all-in-one-write 2000 1000
sell-seats rush one-write-each 2000 1
```

```text
2000 people, 500 seats: 500 sold, 1500 too late
…
2000 people, 500 seats: 500 sold, 1500 too late
…
```

Under each line is the time that it took: 24 milliseconds for the first, on a laptop, and 2,154 for the second. The slower your disk, the more you gain.

### In your project

**In one command:** [`cookbook add sell-seats`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-utxo-store bitcoin2050-primitives
```

**2. Copy [things.rs](shared/things.rs) and [seats.rs](sell-seats/seats.rs) in your folder `src`.** This is the work of the thread that has the folder, for all those who wait:

```rust
/// One write for all. Nobody is told that a seat is theirs before it, and nobody at all when the disk fails.
fn sell_together(&mut self, round: &[Order]) -> Vec<Answer> {
    if round.is_empty() {
        return Vec::new();
    }
    let seats = &self.seats;
    let sold = self.sold.with(|sold| {
        let answers: Result<Vec<_>, _> =
            round.iter().map(|order| decide(sold, seats, &order.seat, &order.buyer)).collect();
        let answers = answers?;
        if answers.iter().any(|answer| matches!(answer, Answer::Sold { .. })) {
            sold.wait_for_the_disk()?;
        }
        Ok(answers)
    });
    let failed = |error: NotDone| vec![Answer::Failed(error.to_string()); round.len()];
    sold.unwrap_or_else(failed)
}
```

If the disk fails, nobody of this round has a seat, and the folder is opened again for the next one. Your own rules go in `decide`: four seats at most for one person, a seat kept for ten minutes while they pay. It works alone on the folder, so nothing changes while it thinks.

At the top of your `main.rs`:

```rust,ignore
mod seats;
mod things;

use std::collections::HashSet;
use std::path::Path;

use seats::{Answer, BoxOffice};

const MOST_AT_ONCE: usize = 1_000;
```

**3. Call it from your web server.** Open one `BoxOffice` at the start, with the names of the seats. `MOST_AT_ONCE` is how many buyers one write may serve:

```rust,ignore
let hall: HashSet<String> = ["B12", "B13"].map(str::to_owned).into();
let office = BoxOffice::open(Path::new("hall"), hall, MOST_AT_ONCE)?;
```

Give a clone of it to each thread: `buy` waits for the answer. `seat` is a `String`, and `buyer` is a `String`:

```rust,ignore
let (status, text) = match office.buy(&seat, &buyer) {
    Answer::Sold { sale } => (201, format!("{seat} is yours, sale {sale}")),
    Answer::Taken => (409, format!("{seat} is taken")),
    Answer::NoSuchSeat => (404, format!("there is no seat {seat}")),
    // The disk failed: nobody knows whether the seat is sold. `sales` says it, once the disk answers.
    Answer::Failed(reason) => (500, reason),
};
```

[main.rs](sell-seats/main.rs) has a small server around it.

**4. Or run it beside your site**, whatever its language. It listens to this machine alone, and your site calls it once it knows who buys:

```sh
sell-seats serve hall utxo-store/sell-seats/seats.txt 7200
```

```sh
curl -d ana@example.org http://127.0.0.1:7200/buy/B12
```

It answers `B12 is yours, sale 1`. The file has the seats, a name on each line or several, and a name that has a space in it between quotation marks: `"Balcony 12"`. In the address, a space is written `%20`, and most programs write that of `É12` by themselves. During the sale, `curl http://127.0.0.1:7200/sales` gives every seat that is sold and its buyer, in the order of the sales, and the buyers do not wait for it. Once the program is stopped, `sell-seats list hall` gives the same.

### Good to know

- Killed twenty times in the middle of a rush, it never lost a seat that somebody was told they have.
- When the call of your site is cut on its way, nothing is sold: half of a name is nobody. When it is the answer that was lost, the seat may be sold: look in `/sales` whose it is, before you call again. Do the same after a `500`: the disk failed, nobody was told that they have the seat, and it may be sold all the same.
- Two hundred buyers are answered at the same time, and the others wait for their turn: that takes milliseconds.
- The disk is full for a minute? Each one who asks meanwhile gets a `500`, and the sale goes on by itself once there is room.
- The number of the sale goes on the ticket. After a damage, the program says from which number on the sales are lost: `sell-seats go-back hall`, then sell those seats again to the same people, before you open to anybody else.
- Never open its port to the internet: it believes whoever calls. Your site stands before it, and says who the buyer is.
- Your site calls it `127.0.0.1` or `localhost`. Any other name gets `421 Misdirected Request`, and what a page of a browser sends gets `403 Forbidden`: a page of somebody else, open on this machine, neither buys a seat nor reads the names of the buyers.

## Send invitations that work once, and end

![An invitation works once and before its end; used again, or too late, it opens nothing.](invitations/cover.svg)

**The situation.** You invite 40 people to a private beta, with a link each. A link must work for one person, during a week. The same goes for "I forgot my password", where a link of last year found in an old mailbox opens the account, and for the sessions of your site, which should not last for ever.

**In thirty years**: still closed. The folder has the SHA-256 of each code, that has 256 random bits; as far as is known, a quantum computer would only try faster, and still need far too many tries to find one. The names of the guests are in it as they are.

![An invitation works once and before its end; used again, or too late, it is refused.](invitations/drawing.svg)

### Try it

```sh
invitations guests invite ana@example.org 7
```

It prints a code of 64 letters and digits, `d176289e949dd9ce…`, to put in the link of Ana. When she comes, give the code back:

```sh
invitations guests accept <code>
invitations guests accept <code>
```

The first answers `welcome ana@example.org`. The second is refused: `this code was used already, ended long ago, or was never made`. After a week, it says so: `this code ended 2 days ago`.

### In your project

**In one command:** [`cookbook add invitations`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-utxo-store bitcoin2050-primitives getrandom
```

**2. Copy [things.rs](shared/things.rs) and [invitations.rs](invitations/invitations.rs) in your folder `src`.** The end is the number written on the invitation, a time in seconds:

```rust
/// Who this code is for. It works as often as you ask: this is what a session needs.
pub fn look(&self, code: &str, now: u64) -> Result<String, Refusal> {
    let invitation = self.things.get(&key_of_code(code)?)?.ok_or(Refusal::UsedOrUnknown)?;
    let ends_at = invitation.number;
    if ends_at <= now {
        return Err(Refusal::Ended { seconds_ago: now - ends_at });
    }
    Ok(String::from_utf8_lossy(&invitation.text).into_owned())
}

/// The same, once: the code no longer works after it. It is also how somebody signs out.
pub fn accept(&mut self, code: &str, now: u64) -> Result<String, Refusal> {
    let guest = self.look(code, now)?;
    self.things.change(&[key_of_code(code)?], Vec::new())?;
    Ok(guest)
}
```

At the top of your `main.rs`:

```rust,ignore
mod invitations;
mod things;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use invitations::Invitations;

const SECONDS_PER_DAY: u64 = 24 * 60 * 60;
```

**3. Call `accept` for a link, and `look` for a session.** For a session, make the code when somebody signs in, put it in a cookie (`HttpOnly; Secure; SameSite=Lax`), and call `look` at each request:

```rust,ignore
let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
let mut invitations = Invitations::open_or_make(Path::new("guests"))?;
let code = invitations.invite("ana@example.org", now + 7 * SECONDS_PER_DAY)?;
let guest = invitations.accept(&code, now)?; // once, when they follow the link
```

An error is for the guest: `this code was used already, ended long ago, or was never made`. The whole program is in [main.rs](invitations/main.rs).

**4. Throw away those that ended**, once a day. They no longer work in any case: this gives back the room that they take. Put the program where `cron` finds it:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-utxo-store --bin invitations
sudo cp ~/.cargo/bin/invitations /usr/local/bin/
```

Then, with `crontab -e`:

```text
0 4 * * * /usr/local/bin/invitations /var/lib/shop/guests clean
```

If your server keeps the folder open, call `throw_ended_away` from it instead.

### Good to know

- The folder has the SHA-256 of each code and not the code: whoever copies it can enter nowhere. The names are in it, though.
- A code copied out of a message with a space, on two lines or in capitals is the same code. Half of one is refused in other words than a code that was used: `copy it again, whole`.
- A mailbox often opens the links of a message to look for viruses, and would use the invitation up. Let the link show a page with a button, and accept when it is pressed.
- The end of a code is read on the clock of the computer. One that is set back gives those that ended some more time: let the system keep it right, as Linux, macOS and Windows do unless told otherwise.
- After a damage, `invitations guests go-back`: the codes used last work once more, and those made last must be sent again.

## Load millions of things from a CSV file

![A shop finds one car part among five million at once, where the customer used to wait four seconds at the counter.](load-parts/cover.svg)

**The situation.** You sell parts for old cars. Each Monday your supplier sends a CSV file: five million references, their prices and their names. The till reads it line by line for each question, and a customer waits for four seconds. You want the answer at once, and, on Monday, the new list in place of the old one without closing the shop.

![A CSV file of five million parts becomes a folder in two seconds, where each part is found at once.](load-parts/drawing.svg)

### Try it

Draw a million parts, load them, and ask for one:

```sh
load-parts example parts.csv 1000000
load-parts load parts.csv catalogue
load-parts find catalogue P-0314159
```

```text
catalogue: 1000000 parts
P-0314159,5221,Fan belt, type 104
```

### In your project

**In one command:** [`cookbook add load-parts`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-utxo-store
```

**2. Copy [catalogue.rs](load-parts/catalogue.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** It takes the lines one after the other, and hands them to `BulkLoad`, the part of the crate that makes a folder in one go. There is one rule: the keys come in order. Here the reference is the key itself, up to 32 bytes, so a sorted file is all it needs:

```rust
let start = BlockTag { height: OLD, block_hash: [0; 32] };
let mut new = BulkLoad::create(folder, ScriptTable::new(), start, PageStoreOptions::default())?;
for (number, line) in (1..).zip(lines.lines()) {
    let at_line = |reason: &dyn std::fmt::Display| format!("line {number}: {reason}");
    let line = line.map_err(|error| at_line(&error))?;
    let line = if number == 1 { line.trim_start_matches(FILE_MARK) } else { &line };
    let part = part_of(line).map_err(|reason| at_line(&reason))?;
    let key = key_of(&part.reference).ok_or_else(|| at_line(&"this reference is too long"))?;
    // …
}
```

At the top of your `main.rs`:

```rust,ignore
mod catalogue;
mod held_file;

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use catalogue::{Catalogue, SmallerList, load};
```

**3. Prepare your file.** One line for each part: its reference, its price in cents, its name.

```text
A-1207,1999,Oil filter
A-1208,1250,Air filter
```

Some suppliers write each word between quotation marks. Take them away first, `tr -d '"' < supplier.csv` does it: with them, the next command would make every price 0.

Your supplier writes `19.99`? `LC_ALL=C awk -F, -v OFS=, '{ $2 = sprintf("%.0f", $2 * 100) } 1' supplier.csv` makes cents of it, for names without a comma.

Then sort it, without its titles. By bytes, and by the first column alone:

```sh
tail -n +2 supplier.csv | LC_ALL=C sort -t, -k1,1 > parts.csv
```

A file without titles keeps its first line: take `cat supplier.csv` in place of `tail -n +2 supplier.csv`. If Excel made it, it may start with a mark of three bytes that nobody sees, and `load-parts` says so: `tail -c +4 supplier.csv` leaves the mark out.

**4. Call it on Mondays.** With `SmallerList::Refused`, a file that was cut does not take the place of the whole catalogue. When your supplier truly sells less, `SmallerList::Taken` takes it, as `--smaller` does:

```rust,ignore
let lines = BufReader::new(File::open("parts.csv")?);
let count = load(lines, Path::new("catalogue"), SmallerList::Refused)?;
```

**5. Open the catalogue when your program starts**, and again after a load: `Catalogue::open`, then `find` for each question. For a server with several threads, put it in a `Mutex`: a search takes a few microseconds, and nobody waits.

```rust,ignore
let catalogue = Catalogue::open(Path::new("catalogue"))?;
if let Some(part) = catalogue.find("A-1207")? {
    println!("{}: {} cents", part.name, part.cents);
}
```

The whole program is in [main.rs](load-parts/main.rs).

### Good to know

- Five million parts are in the folder after two seconds, with 174 MB of memory. They take 306 MB on the disk, for a CSV of 181 MB, and twice that from the second Monday on: the list before stays, for the tills that have it open. To open the folder takes about a tenth of a second, once, since every byte is checked, and then each search a few microseconds.
- The new list is made beside the old one, and takes its place when the last line is in. A wrong line is named, `line 41207: P-0041206 is there twice`, and the list of last Monday stays. It stays too when the disk is full, or when the load is killed: what is left of it is replaced by the next one.
- One Monday, the download stops in the middle. A file without a part is refused, and so is one that lost more than a tenth of the parts of the list before: `12 parts only, and the list before has 5000000. Is the file whole?` When your supplier truly sells less, `load-parts load --smaller parts.csv catalogue` takes it.
- One program at a time has the list open. `load-parts find` waits for its turn, ten seconds at most, so several tills that ask at the same moment all have their answer. A site with many visitors keeps it open in its server, as in step 5.
- A program that has the old list open goes on with it until it opens the folder again. Only the last two lists are kept.
- Give the lists a new folder, or an empty one: the first load refuses a folder that has other files, and changes nothing there. A folder of yours that comes beside them later stays, even when its name is a number.
- To change one part and not the whole list, `things.rs` does it. Its keys are hashes: for `BulkLoad`, you would sort by the hash.

## Count loyalty points, and take a day back

![A bakery counted the points of its customers with the wrong file, and takes that one day back.](loyalty-points/cover.svg)

**The situation.** Your bakery gives a point for each euro. The oldest points are used first, and points of more than a year end. Each evening the till gives a file, `ada +120` or `ada -50`. Tonight, somebody closed the day with the file of yesterday, and 300 customers have points that are not theirs. You need to take this day back, and only this one.

![Each evening the points earned and used are counted; a day closed by mistake is taken back.](loyalty-points/drawing.svg)

### Try it

```sh
loyalty-points points close utxo-store/loyalty-points/monday.txt
loyalty-points points close utxo-store/loyalty-points/tuesday.txt
loyalty-points points show
loyalty-points points take-back
```

```text
day 1 is closed
day 2 is closed
ada: 10 points, the first end with day 365
grace: 350 points, the first end with day 365
jean: 80 points, the first end with day 365
day 2 is open again
```

### Who has the most

For a gift at the end of the year, or the highest scores of a game:

```sh
loyalty-points points top 2
```

```text
grace: 300 points, the first end with day 365
ada: 150 points, the first end with day 365
```

Two customers with as many points come in the order of their names, the same each time. Before you give a prize to the first ten, ask for eleven: the last two may be equal. Among a million customers, the answer takes one to two seconds.

### In your project

**In one command:** [`cookbook add loyalty-points`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-utxo-store bitcoin2050-primitives
```

**2. Copy [points.rs](loyalty-points/points.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** Each customer has one entry for each day when they earned something: this is how the program knows which points are old. What a day does is written in a file before anything changes, `days/12.txt`, and this file is enough to undo it:

```rust
// On the disk before the points change: a day that is closed can always be taken back.
write_for_good(&self.file_of(today), &day.to_text())?;
self.apply(&day)?;
self.lots.flush()?;
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod points;

use std::path::Path;

use points::Points;
```

**3. Close the day from your program**, with a line for each customer who earned or used points:

```rust,ignore
let mut points = Points::open_or_make(Path::new("points"))?;
let day = points.close("ada +120\ngrace +300\n")?;
println!("day {day} is closed");
```

`points.take_back()?` opens the last day again. The whole program is in [main.rs](loyalty-points/main.rs).

**4. Run it each evening**, Sundays included, for the points to end on time: a day when nobody came is a day too. Write its date in the file, `# 27 December 2026`: a file without a word, given twice, counts for two days.

### Good to know

- `take-back` opens the last day. For a mistake of last week, take back each day down to it, then close them again, each with its own file: keep the files of the till.
- The last word of a line is the change, and what stands before it is the name: `ada lovelace +120` is fine, and so is an empty line.
- One wrong line, and the whole day is refused with the number of the line. Nothing has changed: correct the file, and close again. A line gives or takes 4,294,967,295 points at most.
- The file of yesterday given a second time is refused. If two days are truly alike, write the date in a first line, after `#` and a space: `# 24 December`.
- When the disk has lost something of the points, the program says so, and never starts from nothing. `loyalty-points points count-again` makes them again from the files of the days, and keeps beside what was damaged. It says up to which day it counted: check that this is the last one that you closed.
- When the file of a day is missing, it is named, and no day is closed after it: without it, the points could not be counted again. Put back your last copy of the folder.
- A day is closed once its file is on the disk. If the power goes off just after, the program finishes it the next time.

## Keep the coins of a chain up to date

![The list of the coins that nobody has spent follows the chain block after block, and goes on after a power cut.](follow-chain/cover.svg)

**The situation.** You write a wallet server, an explorer, a tool that needs every balance. All start from the same list: the coins that nobody has spent, some 164 million of them. A Bitcoin node has the blocks on its disk. You want the list, and to keep it true after each block, even when the chain takes another way.

![The files of a node become the list of the coins that nobody has spent, kept up to date.](follow-chain/drawing.svg)

### Try it

On the small chain of the folder `sample`:

```sh
follow-chain sample/blocks regtest coins
```

```text
126 coins after block 122
```

Run it again: it goes on from where it was.

### In your project

**In one command:** [`cookbook add follow-chain`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The second one reads the files of the node, and needs a C compiler:

```sh
cargo add bitcoin2050-utxo-store bitcoin2050-primitives
cargo add bitcoin2050-block-files --features spent-coins
```

**2. Copy [coins.rs](follow-chain/coins.rs) in your folder `src`.** Each block is applied whole, and the store knows after which one it stands:

```rust
for (height, block) in chain.blocks().filter(|(height, _)| *height >= next_height) {
    let changes = changes_of(&mut reader, block, height)?;
    store.apply_block_at(&changes, BlockTag::of_block(height, &block.block_hash))?;
    // …
}
```

When the chain took another way, the blocks that lost are undone first. The coins that they spent come from the node, in its files `rev*.dat`:

```rust
let spent = SpentCoins { spent: outpoints.zip(coins).collect(), replaced: Vec::new() };
let before = BlockTag::of_block(height - 1, &lost.previous_block_hash);
store.undo_block_at(&changes, &spent, BlockTag::of_block(height, &block_hash), before)?;
```

At the top of your `main.rs`:

```rust,ignore
mod coins;

use std::path::Path;

use bitcoin2050_block_files::{NetworkMagic, NodeChain};

use coins::{Step, follow};
```

**3. Call it** with the folder `blocks` of your node, which may be running. The last function is told how far it is:

```rust,ignore
let blocks = Path::new("/home/ana/.bitcoin/blocks");
let chain = NodeChain::open(blocks, NetworkMagic::MAINNET)?;
let store = follow(&chain, Path::new("coins"), |step| {
    if let Step::At { height } = step {
        eprintln!("block {height}");
    }
})?;
println!("{} coins after block {}", store.coin_count(), store.last_commit().tag.height);
```

`store.coin` then answers for one coin, as [is-it-spent](#know-whether-a-coin-is-still-there) does. The whole program is in [main.rs](follow-chain/main.rs).

**4. Run it after each block**, or once a day: `follow-chain ~/.bitcoin/blocks mainnet coins`.

### Good to know

- Stop it at any moment, a power cut included. If the disk loses the last steps, the next run goes back before the damage and applies the blocks again: the node has them. When it loses something older, the program says so and answers nothing: remove the folder, and run it again.
- It believes the node, and checks no signature.
- One program at a time opens the folder: put your own questions in the program that follows the chain.

## Know whether a coin is still there

![Somebody shows an old payment as proof that they have the money, and you see on your own computer whether the coin is still there.](is-it-spent/cover.svg)

**The situation.** Somebody shows you a payment of last month as proof that they have the money. The payment is real. But is the coin still there, or did they spend it the next day? You would rather not ask a web site, which would learn what you look at.

![You name a coin, and learn whether it is still there.](is-it-spent/drawing.svg)

### Try it

The first line makes the list of the coins, and the others ask it:

```sh
follow-chain sample/blocks regtest coins
is-it-spent coins fd0bb53138ce92850f101f2b431eb81f53b2140ecb83644543c2498cbd264308 0
is-it-spent coins 22ca7ea347ee7ec0707a3c44ce5b247b75ab50e0a77f6acb705e69eae182d9bd 0
```

```text
126 coins after block 122
not there at block 122: spent, or never made
unspent at block 122: 0.50000000 BTC, made by block 114
```

A coin is named by the payment that made it, and the number of the output in that payment, from 0.

### In your project

**In one command:** [`cookbook add is-it-spent`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**: `cargo add bitcoin2050-utxo-store bitcoin2050-primitives`.

**2. Copy [lookup.rs](is-it-spent/lookup.rs) in your folder `src`.**

At the top of your `main.rs`:

```rust,ignore
mod lookup;

use std::path::Path;

use bitcoin2050_primitives::OutPoint;

use lookup::Coins;
```

**3. Ask.** A coin is the name of a payment and the number of its output. Explorers show the 32 bytes of the name in the reverse of the order that blocks use, and a program that forgets it finds nothing: `parse` reads it as explorers show it. `txid` is a `String`:

```rust,ignore
let coins = Coins::open(Path::new("coins"))?;
let coin = OutPoint { txid: txid.trim().parse()?, output_index: 0 };
match coins.look(coin)? {
    Some((_, height)) => println!("not spent, there since block {height}"),
    None => println!("spent, or never made, as of block {}", coins.height()),
}
```

`look` gives the amount too. The whole program is in [main.rs](is-it-spent/main.rs).

### Good to know

- The list does not tell a coin that was spent from one that never was. For that, look for the payment itself with [find-transaction](../block-files/README.md#find-the-block-of-a-transaction).
- The answer is that of the block shown. Run `follow-chain` first if you need that of now.
- The folder is damaged? Run `follow-chain` on it. It repairs the last steps by itself. For anything older it asks you to remove the folder, and makes it again from the blocks of the node.

## License

These programs are under the Apache License 2.0. The crate is under the GNU AGPL, version 3 or later: if you give others a program built with it, or let them use it over a network, you owe them its source under the same license.
