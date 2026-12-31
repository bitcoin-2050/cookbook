# Compare two copies without sorting them: six programs with swiftsync

Everything that came in must have gone out. Everything that is in one copy must be in the other. These programs check it with two sums, one for each side: the things are added up in any order, on all the processors, and at the end the two sums are equal or not. For three million rows or three hundred million, that is a hundred bytes.

Behind them is the crate [`bitcoin2050-swiftsync`](https://github.com/bitcoin-2050/swiftsync). It was made to check the chain of Bitcoin, where each coin is made once and spent once, and the last three programs do that. The first three have nothing to do with it.

**Its speed**: two copies of a table of a million rows, in any order, are compared in 33 ms on ARM, 15× faster than with `sort` and `comm`; on x86-64, 2.4×. That is `sort` at its fastest, with `LC_ALL=C`: in the order of a language, it takes several times as long. Between two servers, a sum of 32 bytes travels, and not the table. [All the measures](#how-fast). The lead comes from all the processors at work together, in 20 MB of memory. On a single one, the same sum written by hand with `sha2` goes faster, and a table of hashes in memory, with `ahash`, about as fast: that one helps nobody on another server.

**Against a quantum computer**: a sum adds up the SHA-256 of each thing, made with a secret of 64 random bytes. As far as is known, such a computer would only try faster, and still need far too many tries to make two lists that differ and have the same sum without this secret; whoever has it can, today already. The calls of [check-with-lent-coins](#check-a-chain-with-the-coins-of-somebody-else) are made to resist one.

## Before you start

**You want one of them alone?** [`cookbook take compare-tables`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute at most, and a C compiler: the crate needs one in your own project too.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-swiftsync
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `compare-tables`, `check-stock`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, which has files to try in `sample` and in `swiftsync`. `regtest` is a Bitcoin network for tests, and a small chain of it is in `sample/blocks`. For your own node, give its folder `blocks`, and say `mainnet` in place of `regtest`. The node of Bitcoin 2050 packs its blocks in files of its own, which these programs do not read.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

These programs are under the Apache License 2.0. The crate is under the GNU AGPL: if you give others a program built with it, or let them use it over a network, you owe them its source. To send somebody a sum, or a table of what differs, is neither: they have what the program wrote, and not the program.

## What do you have?

| You have | Take |
| --- | --- |
| two copies of a table | [compare-tables](#compare-two-copies-of-a-table) |
| a stock to check, with what came in and what went out | [check-stock](#check-the-yearly-count-of-a-shop) |
| lists of numbers to keep for years | [who-came](#keep-who-came-each-day) |
| a node, and somebody who wants to check its chain fast | [make-hints](#make-the-hints-of-a-chain) |
| hints, and a chain to check on every processor | [check-in-any-order](#check-where-every-coin-goes-from-the-last-block-to-the-first) |
| the blocks alone, and somebody who lends the rest | [check-with-lent-coins](#check-a-chain-with-the-coins-of-somebody-else) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| compare two tables of a million rows, in any order | **33 ms**, instead of 0.49 s with sort and comm | **0.17 s**, instead of 0.41 s with sort and comm |
| the same, beside a database | **32 ms**, instead of 5.02 s with sqlite3 and EXCEPT | 0.18 s |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py swiftsync`. It builds what it needs.

## Any two lists

You have other things to compare: payments in your books and at the bank, messages sent and received, files on two disks? Copy [lists.rs](shared/lists.rs) in your folder `src`, and `cargo add bitcoin2050-swiftsync`. It is short, and the first two recipes stand on it:

```rust
use bitcoin2050_swiftsync::{
    Aggregate, Aggregates, CoinDigest, ListHasher, SaltError, SharedSecret,
};
```

```rust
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
```

Make one `Printer`. For each thing of the first list, `sums.add_here(&printer.print_of(bytes))`, and `add_there` for the second one. Then `sums.are_equal()`.

- A thing is any bytes: a row, a number, the name of a file with its hash. The same bytes make the same print.
- Each thread may have its own `Sums`: `sums.add(other)` puts them together.
- A thing that is twice in one list must be twice in the other.
- The answer is yes or no. To know which things differ, look at how `compare-tables` does.
- The two lists are on two machines? Give both the same secret, with `Printer::with_secret`: each adds up its own list in a `Sum`, and only this sum travels. [Below](#on-two-servers), a program does it.
- A list that grows all day long, the readings of ten thousand meters for example, needs no reading at midnight. Keep a `Sum` of `lists.rs` for the day: `add` each reading as you store it, and when one is corrected, `take_back` the old one and `add` the new one. Whoever sent them does the same, and the day is closed when the two sums are equal. With 256 of them, by `Sum::drawer_of`, you also know where to look when they are not.

## Compare two copies of a table

![Two copies of the orders of a shop, in any order, are compared at once, and the rows that differ come out.](compare-tables/cover.svg)

**The situation.** Last night, you moved the orders of your shop to a new database: three million rows. Before you switch the old one off, you want to be sure that nothing was lost or changed. You export both. The rows do not come in the same order, so `diff` says that everything differs, and sorting both files first takes a while.

**How it works.** Each row is hashed, and its hash is put in one of 16,384 drawers. A drawer holds two sums, one for each table. Only the rows of the drawers whose sums differ are looked at again. All the processors share the work. A row is what a spreadsheet or a database calls one: a note of several lines, between quotes, goes with its row.

**In thirty years**: still shows a change, between two tables that you compare then. A sum that you kept shows one as long as its secret stayed yours: it rests on SHA-256; as far as is known, a quantum computer would only try faster, and still need far too many tries to do without the secret. It says neither who made the table nor when: for that, [seal it](../snapshot/README.md#who-sealed-it-and-when).

![Two copies of a table, in any order, are compared without sorting, and the rows that differ come out.](compare-tables/drawing.svg)

### Try it

```sh
compare-tables swiftsync/compare-tables/paris.csv swiftsync/compare-tables/london.csv
```

```text
< 1043,Lille,1250
> 1043,Lille,1520
> 1045,Paris,300
```

`<` is a row of the first table alone, `>` one of the second alone. A row of several lines has its sign before each of them, so on the side the program counts the rows: `on one side alone: 3`. When nothing differs you read `the same rows`. For a script, it ends as `diff` does: 0 when the rows are the same, 1 when some differ, 2 when it could not read a table, or when both are empty: two exports that failed together are no answer. Three million rows, in 54 MB, take 20 MB of memory; [the times](#how-fast) are above.

A table whose rows may be read in two ways is refused, with the line. Here a note goes on, on the next line, without quotes around it, so nobody can say to which order it belongs:

```text
orders.csv: line 3: this row has 1 cell, and the first one has 3. If each line is a row, whatever is in it, say it first: `lines`
```

Export it again as CSV, where such a note stands between quotes. It is a list or a log, and no table? Then each line is a row, and you say so:

```sh
compare-tables lines monday.log backup/monday.log
```

Two folders are compared in the same way, once each has its list. [folder-fingerprints](../primitives/README.md#know-which-files-of-a-folder-changed) writes the SHA-256 and the name of every file, and only what differs has to travel again:

```sh
folder-fingerprints save photos here.sha256
compare-tables lines here.sha256 there.sha256
```

The exports are compressed, or one of them is on another server? With `bash` or `zsh`:

```sh
compare-tables <(zstd -dc paris.csv.zst) <(ssh london.example cat /exports/orders.csv)
```

### On two servers

Two servers must hold the same table, every night, and it is too large to travel each time. Give both a secret, once:

```sh
compare-tables new-secret tables.secret
scp tables.secret london.example:
```

Then each makes one line of its own table, in any order of the rows:

```sh
compare-tables sum orders.csv tables.secret
ssh london.example compare-tables sum orders.csv tables.secret
```

```text
f16e7747599f4f3e9714f6cc1f7f9e53f9a4ccd1b2121997710c14e0375b02ec 3000001 rows
f16e7747599f4f3e9714f6cc1f7f9e53f9a4ccd1b2121997710c14e0375b02ec 3000001 rows
```

The same line twice: the same rows. When they are not the same, `sums` gives 256 lines instead of one, a drawer of rows each:

```sh
ssh london.example compare-tables sums orders.csv tables.secret > london.sums
compare-tables sums orders.csv tables.secret | diff london.sums -
```

```text
100c100
< 99 4072f7dac5082e83ed0f7e9c16d3afcd58a466719a737d8cfd519a856e8107aa 11712 rows
---
> 99 dd5b6846527397be08f6f88895b54316596e2177af383ec77d186e49cfb0dfb2 11711 rows
104c104
< 103 b984cc5b206b4f89a5108970adc975bfd241d0dd90a14266049d944cc130e593 11743 rows
---
> 103 2013c0a8dc53044ec89219bd80c2ddc6b54ad47662544bc926afb1edf4f47891 11744 rows
```

All 256 differ? The two secrets are not the same: compare what `cksum tables.secret` says on both servers. The number of a drawer is the one right after `<`: 99 and 103 here. A row that was changed is in two of them, one for what it was and one for what it is. Give all the numbers:

```sh
compare-tables <(compare-tables rows orders.csv tables.secret 99 103) <(ssh london.example compare-tables rows orders.csv tables.secret 99 103)
```

```text
< 1043,Metz,4113
> 1043,Metz,4383
```

Two drawers out of 256 have travelled, and not the table. Which of the two is right, the sums do not say: look for these rows where they were first written, on paper or in a backup.

**Do you watch over the other server, or over whoever runs it?** Then a sum that it sends proves nothing: it has the secret, and whoever has it can make a wrong table with the right sum. Have the rows themselves, or a table that it [signed](../snapshot/README.md#who-sealed-it-and-when) on the day it was right.

### In your project

**In one command:** [`cookbook add compare-tables`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-swiftsync
```

**2. Copy [tables.rs](compare-tables/tables.rs), [rows.rs](compare-tables/rows.rs), [copy.rs](compare-tables/copy.rs), [secret.rs](compare-tables/secret.rs) and [lists.rs](shared/lists.rs) in your folder `src`**, with [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs), which write the secret whole or not at all. The first one imports:

```rust
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::copy::{ReadFrom, copy_of};
use crate::lists::{Printer, Sum, Sums};
use crate::rows::{Columns, Form, Refusal, RowReader, Separators};
```

and compares:

```rust
/// The rows that are not in both tables, or not as many times. Nothing when the tables are the same. Two empty ones are an error: the commands that were to
/// give them have failed, perhaps. One alone is an answer: a drawer may have rows on one side only.
pub fn compare(one: &Table, other: &Table) -> Result<Differences, Failure> {
    if one.is_empty() && other.is_empty() {
        return Err("both tables are empty: nothing was compared".into());
    }
    let mut parts = one.parts(Side::Here);
    parts.extend(other.parts(Side::There));
    let drawers = sums_of_the_drawers(&parts)?;
    if drawers.iter().all(Sums::are_equal) {
        return Ok(Differences::new());
    }
    rows_that_differ(&parts, &drawers)
}
```

At the top of your `main.rs`:

```rust,ignore
mod copy;
mod held_file;
mod lists;
mod new_file;
mod rows;
mod secret;
mod tables;

use lists::Printer;
use rows::Form;
use secret::read_secret;
use tables::{Table, compare, sum_of};
```

**3. Compare two tables of one computer.** `Form::Csv` is for a table, and `Form::Lines` for a file where each line is a row, whatever is in it:

```rust,ignore
let one = Table::open("paris.csv", Form::Csv)?;
let other = Table::open("london.csv", Form::Csv)?;
let differences = compare(&one, &other).map_err(|error| error.to_string())?;
for (row, times) in &differences {
    println!("{times} {}", String::from_utf8_lossy(row));
}
```

A row that is in the first table alone has 1, one that is in the second alone has -1. No difference, and the tables are the same.

**4. Compare those of two servers**, with the sum of each. `compare-tables new-secret` made the secret, and both have the same one:

```rust,ignore
let printer = Printer::with_secret(&read_secret("tables.secret")?);
let table = Table::open("orders.csv", Form::Csv)?;
let (sum, count) = sum_of(&table, &printer).map_err(|error| error.to_string())?;
println!("{} {count} rows", sum.in_words());
```

The whole program is in [main.rs](compare-tables/main.rs).

### Good to know

- A row is compared to the last byte: `1.50` and `1.5` are two rows, and so are `Paris` and `Paris` with a space, or with quotes around it. Export both sides with the same settings. The ends of lines of Windows count for nothing. An empty line is a row in a table of one column, where a cell has nothing in it, and counts for nothing in any other.
- Between the cells stands a comma, a semicolon, a tab or a `|`. A cell of several lines is between quotes, and a quote in it is written twice, as spreadsheets and databases do (RFC 4180). Two lines that exchange the end of a note are then two rows that differ.
- What is refused may hide two tables with the same lines and not the same rows: a row with more or fewer cells than the first one, a cell that goes on after the quote that closes it, a line that ends with `\`, a file in UTF-16. In a table of one column without quotes, nothing tells a row from half of one: each line is a row.
- Two rows are shown as different and look the same? The accent of one is written apart from its letter, or a space of the other is one that never ends a line. Add `| cat -v`, and see their bytes. [sealed-table](../snapshot/README.md#seal-a-table-of-your-own) takes both accents for the same.
- One of the two servers cannot run this program? Its sum is easy to make in another language. A row goes to the first end of line that is not between quotes. Its print is the SHA-256 of the 64 bytes of the secret, then of the row without this end of line. Read each print as a whole number of 32 bytes, the smallest one first, and add them up. The sum is what is left of the total once 2²⁵⁶ is taken away as often as it can be, written in the same order. The number of the drawer of a row is the first byte of its print.
- The memory goes with the rows that differ. If all of them do, the two tables were not exported in the same way: look at the first ones with `| head`.
- What comes through a pipe is first copied to a file that nobody else can read, and that has no name: when the program ends, even killed, nothing of it stays.
- Nobody can prepare two tables that differ and look the same: each run draws a secret, that never leaves the program.
- The secret of two servers is in a file that you alone can read. Whoever reads it, and can write in one of the tables, could make it wrong with the same sum. Whoever sees the sums on the way learns no row of the table, but sees how many there are, and from one night to the next whether the table changed, and in how many drawers. Let them travel by `ssh`, as above: whoever changes one on the way hides a difference.

## Check the yearly count of a shop

![Somebody took an expensive lamp and left a cheap one in its place: the count is right, and the serial numbers show it.](check-stock/cover.svg)

**The situation.** On January 2nd, your shop counts its shelves: 4,200 lamps, chairs and tables, each with its serial number. The numbers are right, and yet a customer brings back a lamp that was never sold. Somebody took an expensive one and left a cheap one in its place. Counting does not see that. Comparing the serial numbers does.

**How it works.** Whatever came in must have gone out, or be on the shelves. What came in is added to one sum, what went out or is still there to the other. A product whose two sums are equal is right, thing by thing.

![What came in, less what went out, must be what is on the shelves: each thing, not only their number.](check-stock/drawing.svg)

### Try it

One file for the shelves, with a serial number a line, and as many as you like for the tills and the warehouses, with `in lamp-00017` or `out lamp-00017`:

```sh
check-stock swiftsync/check-stock/shelves.txt swiftsync/check-stock/warehouse.txt swiftsync/check-stock/till.txt
```

```text
chair: WRONG, 3 in, 1 out, 1 on the shelves
lamp: right, 4 in, 2 out, 2 on the shelves
missing: chair-00003
```

### In your project

**In one command:** [`cookbook add check-stock`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-swiftsync
```

**2. Copy [stock.rs](check-stock/stock.rs) and [lists.rs](shared/lists.rs) in your folder `src`.** The first one imports:

```rust
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::thread;

use crate::lists::{Printer, Sums};
```

Each file is read by its own thread, and nobody waits: one may say that a lamp left before another says that it came.

```rust
/// What the files say, each one read by its own thread: the sums do not depend on who comes first.
pub fn count(shelves: &str, movements: &[&str]) -> Result<Stock, Failure> {
    let printer = Printer::new()?;
    let parts = for_each_file(shelves, movements, |file, is_shelves| {
        let mut stock = Stock::new();
        read(file, is_shelves, |movement, product, serial| {
            // Only the first thing of a product needs a name of its own.
            if !stock.contains_key(product) {
                stock.insert(product.to_owned(), Count::default());
            }
            let count = stock.entry(product.to_owned()).or_default();
            let print = printer.print_of(serial.as_bytes());
            match movement {
                Movement::In => {
                    count.came_in += 1;
                    count.sums.add_here(&print);
                }
                Movement::Out => {
                    count.went_out += 1;
                    count.sums.add_there(&print);
                }
                Movement::OnTheShelves => {
                    count.on_shelves += 1;
                    count.sums.add_there(&print);
                }
            }
            Ok(())
        })?;
        Ok(stock)
    })?;
    let mut whole = Stock::new();
    for (product, count) in parts.into_iter().flatten() {
        whole.entry(product).or_default().add(count);
    }
    Ok(whole)
}
```

At the top of your `main.rs`:

```rust,ignore
mod lists;
mod stock;

use stock::{count, wrong_things};
```

**3. Call it**, with the list of what is on the shelves, and those of what came and went:

```rust,ignore
let movements = ["warehouse.txt", "till.txt"];
let stock = count("shelves.txt", &movements).map_err(|error| error.to_string())?;
for (product, seen) in &stock {
    println!("{product}: {}", if seen.is_right() { "right" } else { "WRONG" });
}
let wrong = wrong_things(&stock, "shelves.txt", &movements).map_err(|error| error.to_string())?;
for (serial, missing) in wrong {
    println!("{}: {serial}", if missing > 0 { "missing" } else { "too many" });
}
```

`seen` has the three numbers too: `came_in`, `went_out` and `on_shelves`. When a product is wrong, the files are read again, and only what is wrong is held in memory. The whole program is in [main.rs](check-stock/main.rs).

### Good to know

- The name of a product is what comes before the last dash of the serial number: `lamp` for `lamp-00017`. Yours are written in another way? Change it in `read`.
- The memory goes with the number of products, not with the number of things. Only the wrong products are then read again, one thing at a time.
- The sums do not see the order: something that went out before it came in is right for them.

## Keep who came each day

![Who came on Monday and was back on Thursday is known years later, from a file of 2.4 MB for a whole year.](who-came/cover.svg)

**The situation.** Your application has a hundred thousand members, and ten thousand of them open it each day. You want to know, three years later, how many of those who came on a Monday were back on the Thursday. In a table, a year of this is 3.6 million rows. Here it is a file of 2.4 MB.

**How it works.** A day is a list of numbers that go up, and what is kept is the step from one to the next, in a few bits. A day is found and decoded without the others.

![The numbers of those who came each day are packed, and two days are compared.](who-came/drawing.svg)

### Try it

Each line of the file is a day, with the numbers of those who came:

```sh
who-came pack swiftsync/who-came/days.txt came.days
who-came day came.days 2
who-came back came.days 1 3
```

```text
came.days: 73 bytes
17 42 300
3 of the 5 who came on day 1 came on day 3
```

### In your project

**In one command:** [`cookbook add who-came`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-swiftsync bitcoin2050-primitives
```

**2. Copy [days.rs](who-came/days.rs) in your folder `src`.** It imports:

```rust
use std::error::Error;

use bitcoin2050_primitives::Sha256;
use bitcoin2050_swiftsync::{Hintsfile, HintsfileWriter, UnspentIndices};
```

and gives the numbers of one day:

```rust
/// The numbers of that day, counted from 1, in order. The other days are not decoded.
pub fn numbers_of(&self, day: u32) -> Result<Vec<u32>, Box<dyn Error>> {
    if !(1..=self.day_count()).contains(&day) {
        return Err(format!("{day}: give a day from 1 to {}", self.day_count()).into());
    }
    let first_page = self.member_pages + (day - 1) * self.pages_a_day + 1;
    let places = self.read_list(first_page, self.pages_a_day)?;
    if self.members.is_empty() {
        return Ok(places);
    }
    let member = |place: u32| self.members.get(usize::try_from(place).ok()?).copied();
    let numbers: Option<Vec<u32>> = places.into_iter().map(member).collect();
    Ok(numbers.ok_or("this day has somebody who is no member")?)
}
```

At the top of your `main.rs`:

```rust,ignore
mod days;

use days::{Days, in_both, pack};
```

**3. Pack the days**, one list of numbers for each:

```rust,ignore
let numbers = vec![vec![3, 17, 42, 108, 256], vec![17, 42, 300], vec![3, 42, 108, 511, 512]];
std::fs::write("came.days", pack(&numbers)?)?;
```

**4. Open the file again**, and ask. Days are counted from 1:

```rust,ignore
let packed = std::fs::read("came.days")?;
let days = Days::open(&packed)?;
let first = days.numbers_of(1)?;
let back = in_both(&first, &days.numbers_of(3)?);
println!("{back} of the {} who came on day 1 came on day 3", first.len());
```

The whole program is in [main.rs](who-came/main.rs).

### Good to know

- A number is that of a member, a seat, a machine: any whole number up to 4,294,967,295. Large ones, far from one another, are written once, and each day then says who came by their place in this list.
- Yours are longer, fourteen digits for a meter, or have letters? Keep the list of them in a file that only grows, `meters.txt`, one a line. The number to give is that of the line: `grep -nxF 09123456789012 meters.txt | cut -d: -f1`.
- A file that is there already is never replaced: remove it first, or give another name.
- A new day makes a new file: pack the month again, or keep one file for each month.
- A checksum covers the file: one bit changed on the disk is an error, and never another list. It is against the disk, and not against somebody, who would make it again.
- These numbers are people. Keep the file as you keep your table of members.

## Make the hints of a chain

![Somebody who has a node writes one small file, and with it every other node can check the chain with all its processors.](make-hints/cover.svg)

**The situation.** The three programs that follow are for Bitcoin. A node checks every block since 2009, one after the other, because each one spends coins of those before: that takes hours, and most of the machine waits. If somebody says which coins are still there at the end, the blocks can be checked in any order, on all the processors at once. These are the hints: a small file, that whoever has a node can make, once, for everybody.

![Who has the coins of the last block writes, for each block, which of its coins are still there.](make-hints/drawing.svg)

### Try it

Give the files of a node, its network, a folder for the coins, and the file to write:

```sh
make-hints sample/blocks regtest hint-coins chain.hints
```

```text
chain.hints: 373 bytes, for 122 blocks
```

### In your project

**In one command:** [`cookbook add make-hints`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-swiftsync bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-utxo-store
cargo add bitcoin2050-block-files --features spent-coins
```

**2. Copy [hints.rs](make-hints/hints.rs), [networks.rs](shared/networks.rs) and [coins.rs](../utxo-store/follow-chain/coins.rs) in your folder `src`.** The last one is that of [follow-chain](../utxo-store/README.md#keep-the-coins-of-a-chain-up-to-date): it reads the chain, and keeps the coins that are left. `networks.rs` knows the networks by their names. `hints.rs` imports:

```rust
use std::error::Error;

use bitcoin2050_block_files::NodeChain;
use bitcoin2050_consensus::Network;
use bitcoin2050_swiftsync::{CoinbaseOutputs, HintsfileGenerator, StoreAtTarget};
use bitcoin2050_utxo_store::{BlockChanges, CreationRule, UtxoStore};
```

and asks, for each block, whether the coins that it made are among those left:

```rust
/// The bytes of the file. `unspent` holds the coins after the block at `last_height`.
pub fn hints_of(
    chain: &NodeChain,
    network: Network,
    unspent: &dyn UtxoStore,
    last_height: u32,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let unspent = StoreAtTarget(unspent);
    let mut generator = HintsfileGenerator::new(last_height, &unspent);
    let mut reader = chain.reader();
    // Block 0 has no hint: its coin can never be spent.
    for (height, block) in chain.blocks().skip(1).take_while(|(height, _)| *height <= last_height) {
        let decoded = reader.read_block(block)?.decode()?;
        let changes = BlockChanges::of_block(&decoded, height, CreationRule::MustBeNew)?;
        let coinbase = CoinbaseOutputs::of_block(network, height, &block.block_hash);
        generator.add_block(height, &changes, coinbase)?;
    }
    Ok(generator.finish()?.bytes)
}
```

At the top of your `main.rs`:

```rust,ignore
mod coins;
mod hints;
mod networks;

use std::path::Path;

use bitcoin2050_block_files::NodeChain;

use coins::{Step, follow};
use hints::hints_of;
use networks::network_called;
```

**3. Call it**, with the folder `blocks` of your node and a folder for the coins, which stays for the next time:

```rust,ignore
let (magic, parameters) = network_called("regtest")?;
let chain = NodeChain::open(Path::new("sample/blocks"), magic)?;
let coins = follow(&chain, Path::new("hint-coins"), |step| match step {
    Step::At { height } => eprintln!("block {height}"),
    Step::WentBack { height, .. } => eprintln!("block {height} has lost its place"),
})?;
let last_height = coins.last_commit().tag.height;
let hints = hints_of(&chain, parameters.network(), &coins, last_height)?;
std::fs::write("chain.hints", hints)?;
```

The first time, the whole chain is read, and the lines say how far it is. The whole program is in [main.rs](make-hints/main.rs).

### Good to know

- A file of hints that is there already is never replaced: remove it first, or give another name.
- The hints are for the last block of the files that day. When the chain goes on, they still hold for that height.
- The folder of the coins serves again: the next time, only the new blocks are read. The last ones may have lost their place meanwhile, to others: the program takes their coins back, says so, and goes on from there. For that, it needs the files `rev*.dat` beside the `blk*.dat`.
- The first run reads the whole chain, which is long on the main network. It says how far it is every thousand blocks. You may stop it: the next one goes on from there.
- Nobody has to believe you: a false hint is found by the next two programs.

## Check where every coin goes, from the last block to the first

![All the processors check the chain at once, from the last block down, and a coin made from nothing or spent twice is found.](check-in-any-order/cover.svg)

**The situation.** You have the files of a node, and hints from somebody. You want to know that no coin of this chain was made from nothing or spent twice, without the list of all the unspent coins, several gigabytes, that a node keeps on its disk.

![With the hints, the blocks are checked in any order, by all the processors, without a list of coins.](check-in-any-order/drawing.svg)

### Try it

The first command makes the hints, as in the recipe above:

```sh
make-hints sample/blocks regtest coins-for-the-check check.hints
check-in-any-order sample/blocks regtest check.hints
```

```text
check.hints: 373 bytes, for 122 blocks
up to block 122: 126 coins unspent, 610000000000 satoshis
```

### In your project

**In one command:** [`cookbook add check-in-any-order`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-swiftsync bitcoin2050-block-files bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-utxo-store
```

**2. Copy [coins.rs](check-in-any-order/coins.rs), [networks.rs](shared/networks.rs) and [rest.rs](shared/rest.rs) in your folder `src`.** The last one refuses hints that stop before the chain does. The first one imports:

```rust
use std::error::Error;
use std::iter::Rev;
use std::ops::RangeInclusive;
use std::sync::Mutex;

use bitcoin2050_block_files::{NodeChain, UndoReader};
use bitcoin2050_consensus::{ChainParameters, Network};
use bitcoin2050_primitives::{BlockIntegrity, BlockView};
use bitcoin2050_swiftsync::{
    Aggregates, CoinHasher, CoinbaseEntry, CoinbaseOutputs, HintedBlock, Hintsfile, Salt,
    apply_hints, decode_block_undo, first_repeated_coinbase,
};
use bitcoin2050_utxo_store::{BlockChanges, CreationRule};
```

Every processor takes the next block that nobody has, here from the last one down. Each has its sums, put together at the end:

```rust
/// The coins unspent at the height of the hints. An error when a hint, a coin or the chain is wrong: the usual way, block after
/// block, then says which.
pub fn check(
    chain: &NodeChain,
    parameters: &ChainParameters,
    hints: &[u8],
    threads: usize,
) -> Result<Unspent, Failure> {
    let hints = Hintsfile::parse(hints)?;
    check_first_block(chain, parameters)?;
    // A new secret each time: without it, someone could prepare lies that cancel out.
    let hasher = CoinHasher::new(&Salt::from_operating_system()?);
    // The heights left to take, from the last one down.
    let left = Mutex::new((1..=hints.target_height()).rev());
    let work = || check_part(chain, parameters, &hints, &hasher, &left);
    let parts: Vec<Result<Part, Failure>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let stopped = |_| Err("a thread stopped".into());
        workers.into_iter().map(|worker| worker.join().unwrap_or_else(stopped)).collect()
    });

    let mut all = Part::default();
    for part in parts {
        let part = part?;
        all.sums = all.sums.combined_with(part.sums);
        all.coinbases.extend(part.coinbases);
        all.unspent.count += part.unspent.count;
        all.unspent.amount_sats += part.unspent.amount_sats;
    }
    if first_repeated_coinbase(&mut all.coinbases).is_some() || !all.sums.are_equal() {
        return Err("a hint, a coin or the chain is wrong".into());
    }
    Ok(Unspent { up_to: hints.target_height(), ..all.unspent })
}
```

At the top of your `main.rs`:

```rust,ignore
mod coins;
mod networks;
mod rest;

use std::path::Path;

use bitcoin2050_block_files::NodeChain;

use coins::check;
use networks::network_called;
use rest::refuse_a_rest;
```

**3. Call it**, with the folder `blocks` of your node and the file of hints:

```rust,ignore
let (magic, parameters) = network_called("regtest")?;
let chain = NodeChain::open(Path::new("sample/blocks"), magic)?;
let hints = std::fs::read("check.hints")?;
let threads = std::thread::available_parallelism()?.get();
let unspent = check(&chain, parameters, &hints, threads).map_err(|error| error.to_string())?;
refuse_a_rest(&chain, unspent.up_to)?;
println!("up to block {}: {} coins unspent", unspent.up_to, unspent.count);
```

The whole program is in [main.rs](check-in-any-order/main.rs).

### Good to know

- It checks where the coins go, that each block holds what its header says, its signatures included, and that the first one is that of the network. It does not check that the signatures are right, nor the amounts: for all of it in one call, take [`validation`](../validation/README.md).
- The answer is for the whole chain, and comes at the end. If it is no, check the usual way, block after block, to learn which one.
- Whoever gives the hints chooses where they stop. When the chain goes further, the program says at which block it stopped looking, and ends with an error: old hints, or short ones, are never a yes for the whole chain. In your program, `refuse_a_rest` does it.
- Stopped half way, it starts again from nothing: its secret is never written.
- The coins that each block spent are in the files `rev*.dat`, which only a node that did all the work has. Without them, take the next program.

## Check a chain with the coins of somebody else

![A friend lends the coins that your blocks spent; you check them all, and one satoshi too many is seen.](check-with-lent-coins/cover.svg)

**The situation.** You have the blocks alone, copied from a disk, and not the coins that they spent. A friend has a whole node, and lends you these coins over the internet. You need not believe your friend: one satoshi more in one coin, and the sums differ. But you want to be sure of who answers, and your friend lends to you, and not to everybody.

**How it works.** Each side makes a key, once, and gives the public half to the other. The call is encrypted, and both sign its number before anything is asked. For each block, you ask for its coins, and check them against what the blocks themselves say.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM-768 and X25519, or take the secrets from one of the two computers during the call. The signatures of the two ends rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![You have the blocks, somebody whom you know lends the coins they spent, and a false one is seen.](check-with-lent-coins/drawing.svg)

### Try it

What a liar, a stranger and a false lender get:

```sh
make-hints sample/blocks regtest coins-to-lend lent.hints
check-with-lent-coins attacks sample/blocks regtest lent.hints
```

```text
lent.hints: 373 bytes, for 122 blocks
the lender tells the truth  122 blocks are right, 126 coins unspent
one satoshi more in a coin  a coin lent, a hint or the chain is wrong
a coin that is not there    block 111: the coins lent are not those it spends
the coins of another block  block 1: the coins lent are not those it spends
a stranger wants to borrow  the other end does not let us in: is our public key in its list, and are the two clocks right?
another one answers         another key answers, or a program of another name, or somebody stands in the middle
```

Then the true thing, in two terminals. The lender makes a key, puts those of the borrowers in a folder, and waits for calls:

```sh
check-with-lent-coins keys lender
check-with-lent-coins keys ana
mkdir borrowers && cp ana.public borrowers
check-with-lent-coins lend sample/blocks regtest lender.secret borrowers 127.0.0.1:5577
```

In the second one, Ana, who was given `lender.public`:

```sh
check-with-lent-coins check sample/blocks regtest lent.hints ana.secret lender.public 127.0.0.1:5577
```

She reads `122 blocks are right, 126 coins unspent`, and the lender `ana: the coins of 122 blocks`.

### Between two computers

Each side runs `keys` on its own computer, sends the file `.public` to the other, and never the file `.secret`. A file may be changed on its way: read to each other, by telephone, the digits that `keys` shows. The lender then listens to the outside, which has to be said:

```sh
check-with-lent-coins lend /home/me/.bitcoin/blocks mainnet lender.secret borrowers 0.0.0.0:5577 --from-anywhere
```

### In your project

**In one command:** [`cookbook add check-with-lent-coins`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-swiftsync bitcoin2050-block-files bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-utxo-store
cargo add bitcoin2050-private-line --features fast-signatures
```

**2. Copy [lending.rs](check-with-lent-coins/lending.rs) and [networks.rs](shared/networks.rs) in your folder `src`**, on both computers. The first one has the questions and the answers, the second knows the networks by their names.

**3. Lend, on the computer that has the whole node.** It waits for calls, for ever, with the keys that `check-with-lent-coins keys` made.

At the top of the `main.rs` of the lender:

```rust,ignore
mod lending;
mod networks;

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use bitcoin2050_block_files::NodeChain;
use bitcoin2050_private_line::{Door, OwnKey, PeopleInFolder, serve};

use lending::{PURPOSE, lend};
use networks::network_called;
```

```rust,ignore
let (magic, _) = network_called("regtest")?;
let chain = NodeChain::open(Path::new("sample/blocks"), magic)?;
let borrowers = PeopleInFolder::new(Path::new("borrowers"))?;
let door = Door::new(PURPOSE, OwnKey::from_file("lender.secret")?, borrowers)?;
let listener = TcpListener::bind("127.0.0.1:5577")?;
serve(&listener, &Arc::new(door), move |address, borrower| match borrower {
    Ok(mut borrower) => match lend(&mut borrower, &chain) {
        Ok(count) => println!("{}: the coins of {count} blocks", borrower.person().name),
        Err(error) => println!("{}: {error}", borrower.person().name),
    },
    Err(refusal) => println!("{address}: {refusal}"),
})?;
```

**4. Check, on the computer that has the blocks alone.** Copy [checking.rs](check-with-lent-coins/checking.rs) there too, and [rest.rs](shared/rest.rs), which refuses hints that stop before the chain does. The first one imports:

```rust
use std::error::Error;

use bitcoin2050_block_files::NodeChain;
use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_primitives::BlockIntegrity;
use bitcoin2050_swiftsync::{
    Aggregates, CoinHasher, CoinbaseEntry, CoinbaseOutputs, Cutoff, GetSpentCoins, HintedBlock,
    Hintsfile, Salt, SpentCoinsMessage, apply_hints, first_repeated_coinbase,
};
use bitcoin2050_utxo_store::{BlockChanges, CreationRule};
```

The coins of another block are refused at once. A false one is found at the end, when the two sums differ:

```rust
// The coins of another block are refused here, and those of the right one put in the order of its transactions.
let lent = borrow(&request)?.into_undo_of(&decoded);
let lent =
    lent.ok_or_else(|| format!("block {height}: the coins lent are not those it spends"))?;
```

At the top of the `main.rs` of the borrower:

```rust,ignore
mod checking;
mod lending;
mod networks;
mod rest;

use std::path::Path;

use bitcoin2050_block_files::NodeChain;
use bitcoin2050_private_line::{Caller, OwnKey, read_person};

use checking::check;
use lending::{PURPOSE, borrow};
use networks::network_called;
use rest::refuse_a_rest;
```

```rust,ignore
let (magic, parameters) = network_called("regtest")?;
let chain = NodeChain::open(Path::new("sample/blocks"), magic)?;
let hints = std::fs::read("lent.hints")?;
let caller = Caller::new(PURPOSE, OwnKey::from_file("ana.secret")?);
let mut lender = caller.call("127.0.0.1:5577", &read_person(Path::new("lender.public"))?)?;
let checked = check(&chain, parameters, &hints, |request| borrow(&mut lender, request))?;
lender.hang_up()?;
refuse_a_rest(&chain, checked.blocks)?;
println!("{} blocks are right, {} coins unspent", checked.blocks, checked.unspent);
```

The whole program, with both sides, is in [main.rs](check-with-lent-coins/main.rs).

### Good to know

- The secret of each call comes out of ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519. The signatures are those of SHRINCS (BIP 363), still a draft. Whoever listens sees no more with a quantum computer than without: see [what it would see](../private-line/README.md#what-a-quantum-computer-would-see).
- **On the computer that calls**, that of Ana, beside `ana.secret`, comes `ana.day-….secret`: the keys that a program signs once or twice a day, in a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and in five to seven times as long without it. Keep both files out of your copies. The one that waits for the calls has `lender.secret` alone.
- To keep a borrower out, remove their file from the folder: it counts from the next call. If your own key is stolen, remove both files, run `keys` again, and give the new public one.
- Nobody on the way can read what passes. They see who calls whom, when, for how many blocks, and by the size of each answer how many coins a block spends.
- As in the recipe above, hints that stop before the chain does are said, and the program ends with an error. In your program, `refuse_a_rest` does it.
- Whoever lends can waste your time, and nothing more. A lender who says nothing for a minute, or sends more than 64 MB for one block, is let go.
- The questions and the answers are those that BIP 455, still a draft, describes for nodes.
