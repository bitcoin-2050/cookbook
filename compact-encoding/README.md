# Write numbers in few bytes: six programs with compact-encoding

A number usually takes eight bytes, and most numbers need one. [`bitcoin2050-compact-encoding`](https://github.com/bitcoin-2050/compact-encoding) writes each in as few as it can, and reads them back from bytes that you do not trust: a file that a crash cut, a message from a stranger. Whatever the bytes, it never panics, and never takes memory for a length that lies. It is a brick for a file format or a protocol of your own.

**Its speed**: on ARM, with one thread, a million numbers under 100,000 are written in 1.5 ms and read back in 1.8 ms, and the payments of a block take 1.3× less room than Bitcoin gives them. With it, [search-files](#search-a-folder-of-texts) finds a word in 5,000 files 20× faster than `git grep` on ARM and 10× on x86-64, once their index is made. [All the measures](#how-fast), and [those of the crate](#the-crate-beside-bitcoin).

**Against a quantum computer**: the calls of [message-server](#make-two-programs-talk) are made to resist one. The other programs hide nothing and sign nothing. When a file must prove something one day, as the temperatures of a cold room, put it in a register with [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed): its seals rest on SHA-256 alone; as far as is known, such a computer would only try faster, and still need far too many tries to change a page and keep its seal.

## Before you start

**You want one of them alone?** [`cookbook take sensor-readings`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-compact-encoding
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name: `sensor-readings`, `search-files`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

## What do you have?

| You have | Take | Built with |
| --- | --- | --- |
| sensors that send a value every minute | [sensor-readings](#keep-years-of-sensor-readings) | `zstd` too |
| two lists of millions of customers | [shared-ids](#find-who-is-in-two-lists) | `zstd` too |
| two programs that must talk | [message-server](#make-two-programs-talk) | `private-line` too |
| a folder of texts to search | [search-files](#search-a-folder-of-texts) | `zstd` too |
| a WebAssembly plugin from somebody else | [plugin-needs](#see-what-a-plugin-asks-for-before-you-run-it) | |
| the payments of many blocks | [payments-file](#keep-the-payments-of-blocks-in-a-file) | `zstd` and `primitives` too |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| find a word in 5,000 files, once their index is made | **8 ms**, instead of 0.16 s with git grep | **4 ms**, instead of 39 ms with git grep |
| make this index, 250 MB of texts and pictures | 1.48 s | 2.87 s |
| the numbers that two texts of a million share, from the texts to the answer | **0.18 s**, instead of 0.42 s with sort and comm | **0.25 s**, instead of 0.27 s with sort and comm |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py compact-encoding`. It builds what it needs.

## The crate beside `bitcoin`

The outputs of a block of 1.5 MB, that [payments-file](#keep-the-payments-of-blocks-in-a-file) keeps:

| | The crate, on ARM | `bitcoin`, on ARM | The crate, on x86-64 | `bitcoin`, on x86-64 |
| --- | ---: | ---: | ---: | ---: |
| write them | 36.7 µs | 50 µs | 95.4 µs | 67.8 µs |
| read them | 318 µs | 376 µs | 559 µs | 618 µs |

They take 274,754 bytes with the crate and 358,539 with `bitcoin`, 1.3× more. One thread each. `cargo bench`, in the folder of [the crate](https://github.com/bitcoin-2050/compact-encoding), measures it again, and beside `varint-rs` for the numbers alone.

## Keep years of sensor readings

![Three years of temperatures of five cold rooms, one a minute, take 4.5 MB instead of 190, and the inspector finds every minute.](sensor-readings/cover.svg)

**The situation.** A restaurant has five cold rooms, with a thermometer in each. The inspector asks for three years of temperatures, one a minute. As a CSV, that is 190 MB, on a small box in the kitchen whose power goes off with the ovens. This file takes 4.5 MB instead, and a cut costs nothing of what was there.

**How it works.** From one minute to the next, a cold room goes from 4.81 to 4.75 degrees. What changed is -6 hundredths: one byte, where the whole value takes five letters. And small numbers look like one another, which is what zstd shrinks.

**In thirty years**: the readings are there, and prove nothing by themselves. A checksum sees a disk that fails, and not somebody who writes a night again: [seal the CSV of each night](#seal-what-an-inspector-will-read).

![Only what changed since the last reading is written, and a week of readings takes 44× less room.](sensor-readings/drawing.svg)

### Try it

A week of five thermometers, then three minutes of one of them:

```sh
sensor-readings example week.csv
sensor-readings add house.readings week.csv
sensor-readings show house.readings garden 1767268800 1767268980
```

```text
50400 readings took 27857 bytes
1767268800,garden,4.81
1767268860,garden,4.75
1767268920,garden,4.78
```

Each line is a time in seconds since 1970, UTC, the name of the sensor, and its value with two digits after the point at most: write your own CSV so. `show` gives what was measured from the first time on, and before the second one. The CSV had 1,212,951 bytes: 44× more. `gzip -9` leaves 193,300 of them.

### In your project

**In one command:** [`cookbook add sensor-readings`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-compact-encoding bitcoin2050-zstd
```

**2. Copy [readings.rs](sensor-readings/readings.rs), [blocks.rs](shared/blocks.rs) and [csv.rs](sensor-readings/csv.rs) in your folder `src`**. The last one is for sensors that write text. `zigzag` turns -6 into 11, a small number without a sign, and `write_leb128` writes it on one byte:

```rust
write_leb128(&mut times, zigzag(reading.time_seconds.wrapping_sub(last_time)));
write_leb128(&mut values, zigzag(reading.hundredths.wrapping_sub(last_values[number])));
```

At the top of your `main.rs`:

```rust,ignore
mod blocks;
mod csv;
mod readings;

use std::path::Path;

use readings::{Reading, add};
```

**3. Call it.** A `Reading` is a time in seconds since 1970, the name of the sensor, and its value in hundredths: -18.40 degrees is -1840. What you give to `add` is on the disk for good when it comes back:

```rust,ignore
let night = [
    Reading { time_seconds: 1_767_268_800, sensor: "cold-1".to_owned(), hundredths: -1_840 },
    Reading { time_seconds: 1_767_268_860, sensor: "cold-1".to_owned(), hundredths: -1_838 },
];
let added = add(Path::new("2026.readings"), &night)?;
if let Some(aside) = &added.aside {
    eprintln!("the last add was cut: half a block of it is now in {}", aside.display());
}
if let Some(missing) = added.missing.in_words() {
    eprintln!("{missing}");
}
```

Keep the last lines: these readings are in, and an `add` of before that was cut, or that the disk has damaged, is said there alone.

From a text, with a line for each reading, `csv::read_csv` makes the same list:

```text
1767268800,cold-1,-18.40
1767268860,cold-1,-18.38
```

```rust,ignore
let text = std::io::BufReader::new(std::fs::File::open("yesterday.csv")?);
add(Path::new("2026.readings"), &csv::read_csv(text)?)?;
```

`date -r 1767268800` says which day it is on a Mac, and `date -d @1767268800` on Linux. The rest is in [main.rs](sensor-readings/main.rs).

**4. Add a day at a time**: what comes together is packed together, and one reading alone gains nothing. Three years take 4.5 MB with an `add` each night, and 10 MB with one each hour. Install the program on the box, once:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-compact-encoding --bin sensor-readings
sudo cp ~/.cargo/bin/sensor-readings /usr/local/bin/
```

Then, with `crontab -e`, each night at one:

```text
0 1 * * * /usr/local/bin/sensor-readings add /var/lib/cold/2026.readings /var/lib/cold/yesterday.csv
```

### Seal what an inspector will read

The oven broke one night, and it would be easy to write better numbers in the CSV before it is added. So keep each CSV, and put it in a register the same night, with [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed): `cargo build --release -p cookbook-block-files` builds it.

```sh
mkdir nights
cp week.csv nights/2026-01-07.csv
sealed-files cold-rooms.register add nights
```

Give the last seal to somebody else, or [sign it](../block-files/README.md#sign-the-last-seal). From then on, one digit changed in one of these nights is seen. It tells nothing of what happened before the CSV was sealed: the shorter the wait, the better.

### Good to know

- **The power goes off during an `add`**: what was in the file before is read as usual. Before its readings, an `add` writes what it was given: how many, from when to when, and of which sensors. So each `show`, and each `add`, names the CSV that is not there whole, and goes on naming it, three years later too, until you add this CSV again. What is left of half a block goes in a file beside, `2026.readings.cut-1`. Cut in its very first bytes, an `add` had not said anything yet: the file beside is then `2026.readings.lost-1`, and `show` names it until you remove it.
- **The box was off at one, and that night's CSV was never added**: `show` says between which times there is nothing, when the sensor was silent for more than ten times its usual step. So it does for the start and the end of what you ask: a thermometer that stopped on the 7th was silent for the rest of the month. A time without any reading is an error.
- **Your recorder writes a line of titles**, or a spreadsheet its mark and an empty line: they are left out. Any other line that is no reading is refused with its number, and then nothing of this CSV is added. So is a CSV without any reading, and one whose last line has no end: the recorder may still be writing it, and `-1` would pass for `-18.42`.
- **The disk damages a byte**: `show` gives everything but the readings around it, says where they are missing, and ends with an error. Before each block, `blocks.rs` writes its length twice, once with its bits turned over. So a damaged length is seen, and the next block is found again.
- The same CSV added twice takes room twice, and is shown once. Another value for a minute that is there already does not hide the first one: `show` gives both, the one that was added last after the other. An inspector wants to see what was corrected.
- `show` with a name that no sensor has is an error, and gives the names that there are, ten at most.
- **Your sensors are the balances of 700,000 accounts**, once a night: it takes them too, and what `add` has taken is read again, however many there are. A name has 1,000 bytes at most. A longer one is refused before anything is written.
- Two programs may add at the same time: one waits for the other, and `show` waits for both. That is what the empty file `2026.readings.lock` is for.
- `blocks.rs` knows nothing of readings. Take it for any file to which you add for years.
- **The state of a game**, sent to its players twenty times a second, is the same calculation: write what changed since the last state that this player has. A number takes one byte at least: put the flags and the small directions of an object together in one of them first.

## Find who is in two lists

![Before a mailing to a million customers, those who said no are taken out of the list in less than a tenth of a second.](shared-ids/cover.svg)

**The situation.** You have a million customers, and a list of those who do not want your letters any more. Before each mailing, you need the first ones without the second ones. Or a partner gives you their list, and you want to know how many customers you share. In a spreadsheet, it takes the evening. And if the second list was damaged on the way, you write to somebody who said no.

![Two lists of a million customers are read side by side, and those in both come out.](shared-ids/drawing.svg)

### Try it

Two lists of a million each, who bought bread and who bought milk:

```sh
shared-ids example bread.txt 1
shared-ids example milk.txt 2
shared-ids pack bread.txt bread.ids
shared-ids pack milk.txt milk.ids
shared-ids both bread.ids milk.ids
```

```text
bread.ids: 1000294 identifiers in 638453 bytes
milk.ids: 999993 identifiers in 638950 bytes
33
46
94
…
```

Each list was a text of 7.9 MB. The answer takes less than a tenth of a second, and 7 MB of memory. `shared-ids first-only bread.ids milk.ids` gives those who bought bread and no milk.

### In your project

**In one command:** [`cookbook add shared-ids`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-compact-encoding bitcoin2050-zstd
```

**2. Copy [id_lists.rs](shared-ids/id_lists.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`**: the second one gives a file its name only once it is whole on the disk. In order, an identifier is a small step from the one before, and that step is all that is written. The program reads 64 KB of each list at a time, and takes the numbers out one by one:

```rust
let Some(step) = self.read_step()? else {
    return Ok(None);
};
// Two lists put end to end would go on from the last identifier of the first one, and give some that nobody has.
if step == START && self.last.is_some() {
    return Err(
        "another list starts in the middle: sort their texts into one, and pack it".into(),
    );
}
let identifier =
    self.last.unwrap_or(0).checked_add(step).ok_or("an identifier too large")?;
self.last = Some(identifier);
Ok(Some(identifier))
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod id_lists;
mod new_file;

use std::error::Error;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use id_lists::{Place, compare, open};
```

**3. Call it.** `open` reads a list to its end, and refuses it when it is damaged. Then `compare` says of each identifier where it is: `Place::FirstOnly`, `Place::Both` or `Place::SecondOnly`. This is in [main.rs](shared-ids/main.rs), and prints those that you want:

```rust
fn print_those(wanted: Place, first: &str, second: &str) -> Result<u64, Box<dyn Error>> {
    let (first, second) = (open(Path::new(first))?, open(Path::new(second))?);
    let mut output = BufWriter::new(io::stdout().lock());
    let mut count = 0_u64;
    compare(first, second, |place, identifier| {
        if place == wanted {
            count += 1;
            writeln!(output, "{identifier}")?;
        }
        Ok(())
    })?;
    output.flush()?;
    Ok(count)
}
```

`print_those(Place::Both, "bread.ids", "milk.ids")` gives those of the two lists. `id_lists::pack_file` makes such a list from a text.

### Good to know

- `open` reads each list once to its end before the first answer: its checksum is there. So a damaged list gives an error, and not one identifier. Neither do two lists put end to end with `cat`: sort their texts into one, and pack it.
- Your list must be in order, and each identifier in it once. `sort -n -u` does it, even for a file larger than your memory.
- A list without any identifier is refused: a download that failed would say that nobody refused your letters.
- Your customers have e-mail addresses, and no number? Give each the first eight bytes of the SHA-256 of the address, as a number.

## Make two programs talk

![A cinema sells the last seat on one web site and the two others know it, and a stranger on the line closes no show.](message-server/cover.svg)

**The situation.** A cinema sells its tickets from three web servers, in two cities. When the last seat is sold on one, the two others must know it within a second. You do not want to install a database for ten values. And the line crosses the internet: whoever could write on it would close all your shows.

**How it works.** One small server keeps the names and the values. Each program has a pair of keys, and the server answers those that it knows. The line is encrypted, and a message holds only what it must: 9 bytes for "give me `colour`", against 33 in JSON.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM-768 and X25519, or take the secrets from one of the two computers during the call. The signatures of the two ends rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![Two servers share a value over an encrypted line; somebody on the way reads nothing and changes nothing.](message-server/drawing.svg)

### Try it

Without a word more, the program plays two web servers, and somebody on the way who tries everything:

```sh
message-server
```

```text
web-1 sells the last seat:      full, change 1
web-2 sells it as well:         somebody wrote "full" meanwhile, and it stays
web-2 asks:                     full, change 1
somebody listens:               full, change 1, and they read nothing
they change one bit:            still full, change 1
they say a true call again:     open, change 2
they answer in our place:       another key answers, or a program of another name, or somebody stands in the middle
they ask with their own key:    the other end does not let us in: is our public key in its list, and are the two clocks right?
```

In the second line, web-2 had read the show before web-1 sold it: it learns that the seat is gone, and tells its customer. In the sixth, web-1 opened the show again, and that was change 2. The same call, sent once more by the attacker, made no change 3.

Now for real. Make the keys, and put the public key of each program in the folder of those that may ask:

```sh
mkdir people
message-server new-keys server
message-server new-keys web-1
cp web-1.public people
message-server serve 127.0.0.1:7400 server.secret people cinema.values
```

In another terminal:

```sh
message-server ask 127.0.0.1:7400 web-1.secret server.public set "show of 8 pm" full
message-server ask 127.0.0.1:7400 web-1.secret server.public all
message-server ask 127.0.0.1:7400 web-1.secret server.public remove "show of 8 pm"
```

It prints `full`, then `show of 8 pm: full, change 1`, then `show of 8 pm: removed`.

### In your project

**In one command:** [`cookbook add message-server`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-compact-encoding bitcoin2050-primitives getrandom
cargo add bitcoin2050-private-line --features fast-signatures
```

**2. Copy seven files in your folder `src`**: [command.rs](shared/command.rs), what a program says on the screen, [messages.rs](message-server/messages.rs), what the two say, [values.rs](message-server/values.rs), what the server keeps, [new_file.rs](../zstd/shared/new_file.rs), a file that is never half written, [on_screen.rs](../private-line/shared/on_screen.rs), which takes out of a text what would trouble a screen, and [talk.rs](message-server/talk.rs), which puts them together in a call of the crate `private-line`. They need [held_file.rs](../zstd/shared/held_file.rs) too. To say something else, change `messages.rs`. A field is its length, then its letters. A length that comes from outside is compared with a limit before any memory is taken for it:

```rust
fn read_text(fields: &mut Fields<'_>, most_bytes: usize) -> Result<String, Box<dyn Error>> {
    let length = fields.read_leb128_usize()?;
    check_length(length, most_bytes)?;
    Ok(str::from_utf8(fields.read_bytes(length)?)?.to_owned())
}
```

**3. In the server**, give each program that calls to `answer_all`.

At the top of the `main.rs` of the server:

```rust,ignore
mod command;
mod held_file;
mod messages;
mod new_file;
mod on_screen;
mod talk;
mod values;

use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

use bitcoin2050_private_line::{CallError, Door, OwnKey, PeopleInFolder, serve};

use talk::{PURPOSE, answer_all};
use values::Values;
```

`people` is the folder of the public keys of the programs that may ask:

```rust,ignore
let values = Mutex::new(Values::open(Path::new("values"))?);
let people = PeopleInFolder::new(Path::new("people"))?;
let list = Arc::new(Door::new(PURPOSE, OwnKey::from_file("server.secret")?, people)?);
let own_list = Arc::clone(&list);
let listener = TcpListener::bind("0.0.0.0:7500")?;
serve(&listener, &list, move |from, line| {
    let log = |said: &str| println!("{said}");
    match line.and_then(|line| answer_all(line, &own_list, &values, log)) {
        Err(error) if error != CallError::HungUp => println!("{from}: {error}"),
        _ => {} // they have hung up
    }
})?;
```

**4. In the others**, make one `Client` when the program starts, and keep it: the line stays open from one question to the next. `Client::new` signs the keys of the day, which takes more than a second on a small processor: no question waits for it.

At the top of the `main.rs` of the others:

```rust,ignore
mod command;
mod held_file;
mod messages;
mod new_file;
mod on_screen;
mod talk;
mod values;

use std::path::Path;

use bitcoin2050_private_line::{Caller, OwnKey, read_person};

use on_screen::on_screen;
use talk::{Client, PURPOSE};
```

```rust,ignore
let caller = Caller::new(PURPOSE, OwnKey::from_file("web-1.secret")?);
let mut client = Client::new("203.0.113.7:7500", caller, read_person(Path::new("server.public"))?);
```

A value has the number of the change that wrote it. When you write, you say the one that you have read:

```rust,ignore
let seen = client.get("concert")?.map_or(0, |entry| entry.change);
let entry = client.set("concert", "full", seen)?;
println!("{}", on_screen(&entry.value));
```

Two servers sell the last seat at the same moment? The second one gets `somebody wrote "full" meanwhile, and it stays`. The server keeps this rule in three lines, and it settles the rest too: when an answer is lost, `Client` asks again by itself, and never writes over what somebody else said since.

```rust
let current = self.entries.get(&entry.name);
if current.map_or(0, |entry| entry.change) != seen {
    return Ok(current.cloned().map_or(Answer::Nothing, Answer::Value));
}
```

Both servers write the same word, `full`, and the word does not say whose it is. So each write has a mark, a number drawn for it alone, and `Client` knows its own by it:

```rust
// By the mark, and not by the value: two servers that sell the last seat both write `full`.
Ok(Answer::Value(entry)) if entry.mark == mark => Ok(entry),
```

`client.remove(name, seen)` puts an empty value in the place of the old one, and keeps the number of the change: a server that has not heard of it does not bring the old value back. For your program, an empty value is none.

`client.all()` gives every value, however many there are: they come a hundred at a time, so that each answer fits in a message. What another program wrote may hold what erases a screen: `on_screen` takes it away before you show it. Both sides are in [main.rs](message-server/main.rs).

### Good to know

- Made to resist quantum computers: the secret of each call comes out of ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519, and the signatures are those of SHRINCS. See [what such a computer would see](../private-line/README.md#what-a-quantum-computer-would-see).
- **On the computer that calls**, that of the web site, beside `web-1.secret`, comes `web-1.day-….secret`: the keys that a program signs once or twice a day, in a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and in five to seven times as long without it. Keep both files out of your copies. The one that waits for the calls has `server.secret` alone.
- On your servers, put the address of the first one in the place of `127.0.0.1`, and open this port in its firewall. When you copy a public key from one to the other, compare the digits that `new-keys` shows.
- A server is stolen, or a colleague leaves? Remove their `.public` from the folder: it counts at the next question, even on a line that is open.
- A name has 200 bytes at most and a value 10,000: the limits are at the top of `messages.rs`, and a longer one is refused with these words.
- A question takes five seconds at most, the call and a second try included, then gives an error, even when the server is frozen or a firewall swallows everything: your site can go on without the answer. `client.longest_wait` changes these five seconds. After such an error, a value was written or not: `get` it before you write again. Give the address of the server in numbers: to find the computer behind a name may take longer.
- What the server says is kept is on its disk, and is there after a power cut. The file is for the account of the server alone. The first byte of a message is a version: when you change `messages.rs`, change it, and an older program says that it does not understand.

## Search a folder of texts

![Visitors find the right help page in their own language, and what they type goes to no other company.](search-files/cover.svg)

**The situation.** The help pages of your product: 2,000 texts, in four languages. Your visitors want a search box. You do not want to send what they type to another company, nor to run a search engine that takes 2 GB of memory for it.

![A folder of texts is read once into an index; words are then found without opening the files.](search-files/drawing.svg)

### Try it

The program reads the texts once, and then says which files hold all your words without opening them:

```sh
search-files index sample words.index
search-files find words.index coins written
```

```text
11 files, 1676 words
sample/utxo.json
```

On the side, the first command says `passed over: 4 that are not text, such as sample/blocks/blk00000.dat`, and each search "not searched: 4 files, that `search-files passed-over words.index` names". Pictures, and what else is not text, are among them. A link, and a file that you may not read, are named. A word that no file has is named: `no file that was read has: teh`. Your word may be in one of the files that were passed over.

### In your project

**In one command:** [`cookbook add search-files`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-compact-encoding bitcoin2050-zstd
```

**2. Copy [index.rs](search-files/index.rs), [letters.rs](search-files/letters.rs), [given_files.rs](../block-files/shared/given_files.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The second one reads a text piece by piece, and the third one goes through a folder without waiting at a pipe. For each word, the index holds the numbers of its files. They go up, so each is written as what it adds to the one before, on one byte most of the time. The words that you did not ask for are passed over without being read:

```rust
places.skip_leb128(count)?;
continue;
```

At the top of your `main.rs`:

```rust,ignore
mod given_files;
mod held_file;
mod index;
mod letters;
mod new_file;

use index::{Found, Index};
```

**3. Call it where somebody searches.** Open the index once, when your server starts. Then give it the words that were typed:

```rust,ignore
let index = Index::open(&std::fs::read("words.index")?)?;
match index.find(&["power", "cut"])? {
    Found::Files(files) => println!("{}", files.join("\n")),
    Found::Nowhere(words) => println!("in no text: {}", words.join(", ")),
}
```

[main.rs](search-files/main.rs) does it for a command.

**4. Make the index again when the texts change**, at each publication: `search-files index help words.index`. The new one takes the place of the old one in one go, so nobody searches in half of an index.

### Good to know

- `cafe` finds `café`, in capitals too, and `strasse` finds `Straße`. `add_plain` in `index.rs` has the letters of western and central Europe: add those of your languages.
- Chinese and Japanese put no space between their words, so each sign is a word: a search gives the files that have all of them.
- A word is found as it is written: `onion` does not find `onions`. Two long keys are two words, unless their first 200 letters are the same. The index is built in memory. The files are not: each is read a piece at a time, whatever its size.
- A text is in UTF-8, or in UTF-16 with its mark, as Windows writes "Unicode". Those in an older form, Latin-1 for example, are passed over and named: `iconv -f latin1 -t utf-8` makes them readable.

## See what a plugin asks for, before you run it

![A plugin that should count words asks to open files, and you read it before you run it.](plugin-needs/cover.svg)

**The situation.** Your editor takes plugins in WebAssembly, and a stranger sends one that counts words. A module can do nothing by itself: it lists what the program that runs it must give. This one asks to open files. You would like to know it before the first run, and not after.

![Before a plugin runs, you read what it asks for: a plugin that counts words does not need your files.](plugin-needs/drawing.svg)

### Try it

```sh
plugin-needs example plugin.wasm
plugin-needs plugin.wasm
```

```text
needs function "log" from "env"
needs function "path_open" from "wasi_snapshot_preview1"
needs memory "memory" from "env"
offers function "run"
```

A module that asks for nothing gives `needs nothing`. One that names a function to run by itself gives `runs its function 2 as soon as it is loaded`: nobody has to call it.

### In your project

**In one command:** [`cookbook add plugin-needs`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-compact-encoding
```

**2. Copy [module.rs](plugin-needs/module.rs) in your folder `src`.** It is also how to read a format that somebody else made. WebAssembly writes its sizes as this crate does, seven bits in each byte, a way that is called LEB128. The debug information of programs (DWARF) and Protocol Buffers, where it is named `varint`, have the same. But the compilers of WebAssembly make them longer than they need. `read_leb128` refuses those, since nothing of yours is written so. This one takes them:

```rust
/// Compilers leave five bytes for a size, and fill them once they know it: 3 is then written `83 80 80 80 00`.
fn read_size(reader: &mut Section<'_>) -> Result<usize, Box<dyn Error>> {
    Ok(usize::try_from(reader.read_padded_leb128()?)?)
}
```

All of these are numbers without a sign. For those with one, `sint64` of Protocol Buffers is the `zigzag` of this crate. WebAssembly and DWARF have a way of their own, `read_signed_leb128`, and `read_padded_signed_leb128` for those that are longer than they need. The type that a reference points to is one, below zero for those that every module has:

```rust
if REFERENCES_TO_A_TYPE.contains(&reader.read_byte()?) {
    reader.read_padded_signed_leb128()?; // below zero for the types that every module has
}
```

At the top of your `main.rs`:

```rust,ignore
mod module;

use module::describe;
```

**3. Call `describe` when a plugin is installed**, and show its lines to the person who installs it:

```rust,ignore
for line in describe(&std::fs::read("plugin.wasm")?)? {
    println!("{line}");
}
```

Or keep a list of what your plugins may ask for, and refuse the others. The whole program is in [main.rs](plugin-needs/main.rs).

### Good to know

- The names come from the stranger. They are shown between quotes, with their odd characters written out, so that they do nothing to your terminal.
- The program does not check that the code of the module is valid: the one that runs it does.

## Keep the payments of blocks in a file

![Who was paid in Bitcoin, and how much, is kept in one small file, instead of asking the node for hours.](payments-file/cover.svg)

**The situation.** You count what was paid in Bitcoin, and to whom, over a hundred thousand blocks. To ask the node again for each question takes hours. You want the payments alone, in a file that you read in one go, and that never gives a wrong amount because a disk changed a byte.

![The payments of blocks are written by kind, scripts apart from amounts, and take little room.](payments-file/drawing.svg)

### Try it

The blocks come as a node gives them with `getblock <hash> 0`, one a line:

```sh
payments-file pack sample/blocks.hex payments.dat
payments-file list payments.dat regtest
```

```text
263 payments in 861 bytes
…
50.00000000 BTC to bcrt1pjpk0vlgqqrffepufdelf089y0677aqnpgp8m4q74us57shh669lsthuz4t
…
```

The blocks of `sample` are of `regtest`, a Bitcoin network that one computer plays alone, to try things. With blocks of the true one, write `mainnet`: the addresses then start with `bc1`, `1` or `3`.

The sample repeats itself. Real payments hold hashes, which nothing shrinks: a million of them, drawn like those of recent blocks, go from 33.7 MB to 25.8.

### In your project

**In one command:** [`cookbook add payments-file`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-compact-encoding bitcoin2050-primitives bitcoin2050-zstd
```

**2. Copy [payments.rs](payments-file/payments.rs), [blocks.rs](shared/blocks.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** Nearly every script is one of nine kinds, where only a hash or a key changes. The crate splits it into the code of its kind and what is left, and each goes with its like: that is what makes zstd find the most to gain.

```rust
let script = classify_output_script(&payment.script);
templates.push(script.kind.code());
```

At the top of your `main.rs`:

```rust,ignore
mod blocks;
mod held_file;
mod new_file;
mod payments;

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use payments::{payments_of, read_payments, write_payments};
```

**3. Write them, then read them back.** `payments_of` takes them out of a file of blocks, one in hexadecimal on each line, as a node gives them. A payment is an amount in satoshis and a script, as bytes. `read_payments` gives the payments that can be read, and `what_is_missing` says in words what cannot: ask it before you add anything up, because a file cut between two packets looks whole:

```rust,ignore
let blocks = BufReader::new(File::open("blocks.hex")?);
write_payments(Path::new("january.payments"), &payments_of(blocks)?)?;
let reading = read_payments(Path::new("january.payments"))?;
if let Some(missing) = reading.what_is_missing() {
    return Err(missing.into());
}
let total: u64 = reading.payments.iter().map(|payment| payment.amount_sats).sum();
```

Both are in [main.rs](payments-file/main.rs).

### Good to know

- Every ten thousand payments have a checksum of their own, and say how many the file was given. A damage costs those alone, is told with its place, and never gives a wrong payment. A file that was cut is told, wherever the cut fell.
- A block goes in only if its payments are those that its header stands for: one bit changed in an amount, on its way to you, is seen. One that is there twice counts once, and a text without any block, after a command that failed, is refused.
- The file has its name once it is whole, and is never written over another one.

## License

These programs are under the Apache License 2.0, and so are the crates behind them, but `shrincs`, which is under the MIT License.
