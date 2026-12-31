# A whole table in one file, and its seal: nine programs with snapshot

A price list, the members of a club, the results of a vote: put the table in one file, and get a seal of 64 characters. Two people read it to each other on the telephone, and know that they have the same table, to the last letter of the last cell, even if one of them sorted it otherwise or saved it with another spreadsheet. A Bitcoin node does this with all the coins that nobody has spent, and calls the file a snapshot. The crate [`bitcoin2050-snapshot`](https://github.com/bitcoin-2050/snapshot) reads these files, checks them and writes them, one entry after the other: the memory that it takes does not grow with the file.

**Its speed**: `sealed-table` reads a table of a million rows, seals it and has it on the disk 2.1× faster than Python with `csv` and `hashlib` on ARM, and 2.4× on x86-64: every processor reads a part of the table. The crate reads a snapshot of a million coins 1.9× faster than `txoutset` on ARM, and 1.08× on x86-64. [All the measures](#how-fast), and [those of the crate](https://github.com/bitcoin-2050/snapshot).

**Against a quantum computer**: a seal rests on SHA-256 alone; as far as is known, such a computer would only try faster, and still need far too many tries to make another table with the same one. It says neither who sealed the table nor when: [sign it](#who-sealed-it-and-when). The line of [receive-snapshot](#take-a-snapshot-from-anybody) is made to resist one too.

## Before you start

**You want one of them alone?** [`cookbook take sealed-table`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute, and a C compiler: the crate has a small part in C. `sudo apt install build-essential` on Debian or Ubuntu, `xcode-select --install` on a Mac, the Build Tools of Visual Studio on Windows.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-snapshot
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name: `sealed-table`, `check-snapshot`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, which has a small snapshot to try in `sample`.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

These programs are yours to copy, under the Apache License. The crate behind them is under the GNU AGPL: read [what it asks](#license) before you put it in a product whose source you keep.

## What do you have?

| You have | Take |
| --- | --- |
| a table that nobody may change | [sealed-table](#seal-a-table-of-your-own) |
| a file of coins from somebody else | [check-snapshot](#check-a-snapshot-before-you-trust-it) |
| strangers who offer you snapshots | [receive-snapshot](#take-a-snapshot-from-anybody) |
| a server that needs every coin, today | [load-snapshot](#start-from-a-snapshot-and-not-from-2009) |
| addresses, and no idea of what they hold | [balances](#find-what-addresses-own) |
| a question about who owns the most | [richest-scripts](#see-who-owns-the-most) |
| a question about coins asleep for years | [coins-by-age](#know-what-has-not-moved-for-years) |
| two snapshots, some days apart | [what-moved](#see-what-moved-between-two-days) |
| a spreadsheet to fill with coins | [coins-to-csv](#open-the-coins-in-a-spreadsheet) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| seal a table of a million rows | **0.38 s**, instead of 0.79 s with the csv and hashlib of Python | **0.99 s**, instead of 2.38 s with the csv and hashlib of Python |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py snapshot`. It builds what it needs.

## Seal a table of your own

![A club votes its points in April and writes the seal of the table in the minutes; in September, a table where one number changed has another seal.](sealed-table/cover.svg)

**The situation.** You are the treasurer of a club of 300 people. In April the assembly votes the points of each member, and you keep the table. In September somebody says that they had 480 points and not 80, and shows a file. Which of the two files is that of April? If the seal was written in the minutes of the assembly, one line answers.

**In thirty years**: still shows a change. The seal rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to make another table with the same one. It proves neither who sealed the table nor when: [sign it](#who-sealed-it-and-when). The seal can be made again [without this program](#make-the-seal-again-without-this-program), for the day when nobody has it any more.

![A table is saved and gives a seal; the day you open it, another table in its place is refused.](sealed-table/drawing.svg)

### Try it

```sh
sealed-table save snapshot/sealed-table/members.csv april.sealed
sealed-table open april.sealed 01fee3f9847f30be26d5bce15a592387b42158096d49d84e946d27e3ee8c631c
```

```text
01fee3f9847f30be26d5bce15a592387b42158096d49d84e946d27e3ee8c631c
card,name,points
1001,ada,1200
1002,grace,350
1003,jean,80
1004,alan,0
1005,mary,4075
```

The first line is the seal: write it down somewhere else, on paper for example. With one letter changed in the file, nothing comes out, and you read `this is not the table that was sealed`. The table of the next month has another seal, and the program tells what changed from one to the other:

```sh
sealed-table save snapshot/sealed-table/members.csv in-april.sealed
sealed-table save snapshot/sealed-table/members-in-may.csv in-may.sealed
sealed-table compare in-april.sealed 01fee3f9847f30be26d5bce15a592387b42158096d49d84e946d27e3ee8c631c in-may.sealed 17b55b94bb31989b801f4dbf81a24329c53642a6f55178385200873466ca35d4
```

```text
01fee3f9847f30be26d5bce15a592387b42158096d49d84e946d27e3ee8c631c
17b55b94bb31989b801f4dbf81a24329c53642a6f55178385200873466ca35d4
- 1003,jean,80
- 1004,alan,0
+ 1003,jean,95
+ 1006,"Smith, Ann",10
```

A register often starts with a heading, above the titles. Say how many lines stay on top, two here, and the rows come in order under them:

```sh
echo "Register of 2 March;;" > register.csv
echo "ref;object;place" >> register.csv
echo "2;phone;B" >> register.csv
echo "1;knife;A" >> register.csv
sealed-table save register.csv march.sealed 2
sealed-table open march.sealed 56932ef6daaf7c1bc1e94fd480d70e9d596923b45f2c86d989c2b76968169d73
```

```text
56932ef6daaf7c1bc1e94fd480d70e9d596923b45f2c86d989c2b76968169d73
Register of 2 March,,
ref,object,place
1,knife,A
2,phone,B
```

A table does not always have one cell that names each row. A variant of a genome has its chromosome, its place, and its letters: four cells. Say how many name a row, after the lines on top. And where a title has a comma in it, say what is between the cells, `comma`, `semicolon` or `tab`, or `nothing` where each line is one cell:

```sh
printf 'chrom\tpos\tref\talt\treads, all\n' > variants.tsv
printf 'chr22\t1000\tA\tT\t31\nchr22\t200\tA\tG\t30\nchr22\t200\tA\tC\t29\n' >> variants.tsv
sealed-table save variants.tsv variants.sealed 1 4 tab
sealed-table open variants.sealed 009ae9cb3be46a90df36ae3ce8782cb1777a3ea15030b0411f97a4c166149a62
```

```text
009ae9cb3be46a90df36ae3ce8782cb1777a3ea15030b0411f97a4c166149a62
chrom,pos,ref,alt,"reads, all"
chr22,200,A,C,29
chr22,200,A,G,30
chr22,1000,A,T,31
```

### Make the seal again without this program

Keep the CSV beside the sealed file: anything opens it, even in thirty years, and its seal is made again with SHA-256 alone. First, all rows are written in one form, in UTF-8:

1. A row ends with its line, unless a quote is open: a text of several lines is between quotes. The quotes around a cell are not part of it, and two in a row inside it are one. A table whose rows may be read in two ways has no seal: [see below](#good-to-know).
2. The mark U+FEFF, that nobody sees and that Excel writes before a table, is taken out before each row and at the start of its first cell. Anywhere else it stays.
3. The end of a line inside a cell is the byte 10 alone: the bytes 13 just before it, that Windows writes, are taken out.
4. An accent that is a letter of its own is joined to the letter before it, in the form that Unicode calls NFC. The ideographs of compatibility, U+F900 to U+FAFF and U+2F800 to U+2FA1F, stay as they are.
5. A cell with a comma, a semicolon, a tab, a quote, a byte 10 or a byte 13 in it is between quotes, and each quote of its text is written twice.
6. The cells of a row have a comma between them. The empty ones at its end are left out, and so is a row where all are empty.

Then the rows are hashed:

1. Each row has a key, the SHA-256 of its first cell, as it was before step 5. Where several cells name a row, it is that of these cells alone, after step 6. The lines on top are one row, with a byte 10 between them, and their key is 32 bytes of zero. The rows go in the order of their keys.
2. A row is cut in pieces of 9,999 bytes: most have one. For each piece, put end to end the key, the number of the piece in 4 bytes, from 0, the number 2 in 4 bytes, 8 bytes of zero, a length, a byte of zero, and the piece. The length counts this last zero and the piece: one byte below 253, and otherwise the byte 253, then two bytes. Numbers have their smallest byte first.
3. The seal is the SHA-256 of the SHA-256 of all this, written with its last byte first.

[make_seal.py](sealed-table/make_seal.py) does it with Python alone, and finds the seal of the page:

```sh
python3 snapshot/sealed-table/make_seal.py snapshot/sealed-table/members.csv
```

It is also a way to seal a table in a product whose source you keep: the crate is under the GNU AGPL, and this file is under the Apache License.

### Who sealed it, and when

The seal says that the table is the same, and no more. Sign the file: it does not change any more. [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) does this, and `cargo build --release -p cookbook-shrincs` builds it.

```sh
sign-files keygen treasurer.secret treasurer.public
sign-files sign treasurer.secret april.sealed april.sig
```

`sign-files verify treasurer.public april.sealed april.sig` tells that the treasurer sealed this table. The day is only the word of whoever signs: have the secretary of the club sign the same file, with a key of her own, and neither of them can say later that the table did not exist. For a table that changes every day, put the sealed files in a register, with [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed).

Where the law asks for a signature of its own, that of a notary for instance, this one goes beside it, and does not take its place.

### In your project

**In one command:** [`cookbook add sealed-table`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-snapshot bitcoin2050-primitives unicode-normalization
```

**2. Copy [sealed.rs](sealed-table/sealed.rs), [rows.rs](sealed-table/rows.rs), [every_processor.rs](../primitives/shared/every_processor.rs), [given_files.rs](../block-files/shared/given_files.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** `rows.rs` reads a CSV as spreadsheets write it: a cell between quotes may have commas and several lines, and the separator may be a semicolon. `every_processor.rs` shares the work out. `given_files.rs` opens nothing but files. `new_file.rs` gives a file its name once it is whole, and never writes over another. Each row becomes an entry, and its first cell is its key:

```rust
let mut entries = entries_of(KEY_ON_TOP, &on_top.join(&b'\n'));
let parts: Vec<&[&Row]> = others.chunks(ROWS_AT_ONCE).collect();
let entries_of_rows = |rows: &&[&Row]| -> Vec<SnapshotCoin> {
    rows.iter().flat_map(|row| entries_of(Sha256::digest(&row.key), &row.text)).collect()
};
entries.extend(on_every_processor(&parts, entries_of_rows).into_iter().flatten());
```

The file is read once, whole, before it is verified. On the disk of somebody else, a second reading could give another table than the one that was verified:

```rust
let mut bytes = Vec::new();
open_file(file)?.read_to_end(&mut bytes)?;
```

At the top of your `main.rs`:

```rust,ignore
mod every_processor;
mod given_files;
mod held_file;
mod new_file;
mod rows;
mod sealed;

use std::num::NonZeroUsize;
use std::path::Path;

use rows::{Form, rows_of};
use sealed::{open, save};
```

**3. Seal your table.** The form says how it is written: one line on top, the first cell is the key, and a comma between two cells. `Form::default()` takes one line on top too, and finds the separator by itself:

```rust,ignore
let form = Form { top_count: Some(1), key_count: NonZeroUsize::MIN, separator: Some(',') };
let rows = rows_of(&std::fs::read("members.csv")?, &form)?;
let seal = save(&rows, Path::new("april.sealed"))?;
println!("{seal}");
```

**4. Open it** with that seal. A table where one cell has changed is refused:

```rust,ignore
for row in open(Path::new("april.sealed"), seal)? {
    println!("{}", String::from_utf8_lossy(&row.text));
}
```

A seal that you have on paper comes back with `parse()`. The whole program is in [main.rs](sealed-table/main.rs).

### Good to know

- **The first line holds the titles**, `card,name,points` here, and stays the first. With a heading above them, say `2`, and for a table without titles `0`: this number is part of the seal, so write it down with it. A first line with a single cell is refused as long as you do not say.
- **The first cell names the row**: a card number, a reference. Two rows that start alike are refused, with the line. Where several cells name it together, say how many, as above. This number is part of the seal too.
- **A text of several lines stands between quotes**, as spreadsheets write it. Without them, nobody can say to which row its second line belongs: two rows could exchange the ends of their notes, and the seal would be the same. Such a table is refused, with the line:

  ```text
  notes.csv, line 3: this row has 1 cell, and line 1 has 3: it may be a piece of the row above or below. Put a text of several lines between quotes, and write what separates the cells even where the last ones are empty
  ```

  The two pieces of a row have one cell more than the row, together. So a row that lacks the commas of its empty last cells is taken where it has too many cells to be a piece of the row beside it, and refused where it may be one. In a table of a single column, each line is a row.
- Two people who hold the same table have the same seal, even if one sorted its rows otherwise, or saved it with another spreadsheet: with semicolons, with quotes around each text, on Windows, with more commas behind the short rows, with the accent of `é` written apart from its letter, as some disks and some PDF give it, or with the mark that nobody sees and that Excel writes before a table, even in the middle when two files were put end to end. So they can compare it on the telephone, without sending it. What is written in the cells must be the same: `3.5` and `3,5` are two tables.
- What `open` shows is this one form: commas between the cells, and nothing of what the list above calls the same. It has the same seal as the table that you gave. Keep your own file too if you need it to the byte.
- `sort members.csv | sha256sum` is faster, and gives 64 characters too. They are others as soon as a spreadsheet saves the same table again, with semicolons or with quotes.
- Save the table as "CSV UTF-8". In another form, a letter with an accent would give another seal, so it is refused, with its line.
- The table must hold in memory, and so must a file that somebody gives you. The file is not encrypted: whoever has it can read it.
- Two tables never take one name: the second one is refused, even if both are saved at the same moment. If the power goes off meanwhile, there is no `april.sealed`. What is left, `april.sealed.` then sixteen letters and digits and `.unfinished`, is of no use: remove it.
- A sealed file starts with `utxo`, and says inside that it is of `regtest`, a network for tests: it has the form of a file of coins, and yours are none.
- Never write over the seal that you kept with the one that the program shows for another file: then anything would be right.

## Check a snapshot before you trust it

![Somebody gives you the list of who owns what in Bitcoin; one coin added for themselves, and the whole list is refused before you use it.](check-snapshot/cover.svg)

**The situation.** A snapshot holds who owns what in Bitcoin: some 164 million coins, in a file of 9 GB. Somebody gives you one. If they added a coin of 1,000 bitcoins for themselves, your server will believe that they have it. Anybody can write such a file, and it looks like any other.

![A file of coins is read whole, and its hash is compared with that of a node that you trust.](check-snapshot/drawing.svg)

### Try it

`utxo.json` is what the node said when it wrote `utxo.dat`, with its command `dumptxoutset utxo.dat latest`:

```sh
check-snapshot sample/utxo.dat sample/utxo.json
```

```text
126 coins of regtest, all true
```

The whole file is read, and the hash of its coins must be the one of the answer. One coin missing, added or changed gives another hash. The word `regtest` is the network: read it too. The hash covers neither the network nor the height that the answer gives.

### In your project

**In one command:** [`cookbook add check-snapshot`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-snapshot bitcoin2050-primitives serde_json
```

**2. Copy [check.rs](check-snapshot/check.rs) and [trusted.rs](shared/trusted.rs) in your folder `src`.** A file proves nothing about itself. `trusted.rs` says what it must be, from the answer of a node, or from what every node knows:

```rust
pub fn check(
    snapshot: &Path,
    answer: Option<&NodeAnswer>,
) -> Result<SnapshotMetadata, Box<dyn Error>> {
    let mut file = File::open(snapshot)?;
    let start = read_start(&mut file)?;
    // What the file must be comes from elsewhere.
    let metadata = *SnapshotReader::open(start.as_slice())?.metadata();
    let anchor = anchor_for(&metadata, answer)?;
    // A pipe gives its first bytes once: they go in front of the others again.
    let verified = verify_snapshot(start.as_slice().chain(file), &anchor);
    let verified = verified.map_err(|refusal| explained(&refusal))?;
    Ok(*verified.metadata())
}
```

At the top of your `main.rs`:

```rust,ignore
mod check;
mod trusted;

use std::path::Path;

use check::check;
use trusted::{NodeAnswer, name_of};
```

**3. Call it before you use a file.** The answer is the file where you kept what your node said. For a block that every node knows, give `None` in its place:

```rust,ignore
let answer = NodeAnswer::from_file(Path::new("sample/utxo.json"))?;
let verified = check(Path::new("sample/utxo.dat"), Some(&answer))?;
println!("{} coins of {}, all true", verified.coin_count, name_of(verified.network));
```

An error says what is wrong in the file, and the file must not be used. The whole program is in [main.rs](check-snapshot/main.rs).

### Good to know

- You have no node? For blocks 840,000, 880,000, 910,000, 935,000 and 965,000 of the main network, every node knows the hash, and so does the crate: `check-snapshot utxo.dat` is enough.
- The answer must come from a node that is yours, or from somebody that you trust. An answer that came with the file is worth what the file is worth.

## Take a snapshot from anybody

![A file of 9 GB comes from a friend or from a stranger; it is checked on its way, and nothing stays on your disk of one that is false.](receive-snapshot/cover.svg)

**The situation.** You set up a new server. To read every block since 2009 would take it hours, or days. A web site offers a snapshot, 9 GB of it, and a friend offers to send you his. You trust neither: a false file must never be used, not even for a minute, and nobody may fill your disk with zeros.

**How it works.** The file is checked while it comes, and written on the way. One that is of another block, that has more coins or fewer than expected, that is damaged or that does not end is stopped where the fault is. One amount that somebody changed is seen at the last byte: what a node says of a snapshot is a single hash, that of all its coins together. Nothing stays of a file that is not true, and the true one takes its name at the end.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM-768 and X25519, or take the secrets from one of the two computers during the call. The signatures of the two ends rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![A file of coins comes from anybody; it is checked as it arrives, and only the true one is kept.](receive-snapshot/drawing.svg)

### Try it

Without a word more, the program plays the ways to cheat that we could think of:

```sh
receive-snapshot
```

```text
a web site made one coin richer:          one coin at least is false: they add up to 3e42d066…, and not to 46ffdfac…
ben sends the same false file:            the other end says no: one coin at least is false: they add up to 3e42d066…, and not to 46ffdfac…
ben sends the true file of another day:   the other end says no: it announces 115 coins, and 126 are expected
ben sends a file that does not end:       the other end says no: snapshot, byte 8995: bytes after the last coin
a stranger sends the true file:           the other end does not let us in: is our public key in its list, and are the two clocks right?
somebody answers in place of the server:  another key answers, or a program of another name, or somebody stands in the middle
somebody changes one bit on the way:      0 kept
ben sends the true file:                  126 coins, all true
in the folder:                            1 kept
```

**From a web site**, put `curl` in front. It is the way for block 935,000, whose hash every node knows:

```sh
curl -L https://<the site>/utxo-935000.dat | receive-snapshot keep snapshots
```

For another block, add the answer of a node that you trust at the end. You can try it with the sample:

```sh
cat sample/utxo.dat | receive-snapshot keep snapshots sample/utxo.json
```

**From a friend**, over a line that only the two of you can use. Each makes a pair of keys, and gives the other the file `.public`. Your friend's goes in a folder:

```sh
mkdir -p exchange/people
receive-snapshot new-keys exchange/server
receive-snapshot new-keys exchange/ben
cp exchange/ben.public exchange/people
receive-snapshot serve 127.0.0.1:7300 exchange/server.secret exchange/people exchange/snapshots sample/utxo.json
```

And in another terminal, Ben:

```sh
receive-snapshot send 127.0.0.1:7300 exchange/ben.secret exchange/server.public sample/utxo.dat
```

He reads `126 coins, all true`, or why his file was refused. On two computers, put the address of the server in the place of `127.0.0.1`.

### In your project

**In one command:** [`cookbook add receive-snapshot`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The last one is for the line between two computers:

```sh
cargo add bitcoin2050-snapshot bitcoin2050-primitives serde_json
cargo add bitcoin2050-private-line --features fast-signatures
```

**2. Copy [receive.rs](receive-snapshot/receive.rs), [trusted.rs](shared/trusted.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`**, and for the line, [line.rs](receive-snapshot/line.rs). The idea is small: this reader copies to the disk whatever it gives to the check, so the file is read once.

```rust
impl<Source: Read, Copy: Write> Read for Copying<Source, Copy> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.source.read(buffer)?;
        self.copy.write_all(buffer.get(..count).unwrap_or_default())?;
        Ok(count)
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod line;
mod new_file;
mod receive;
mod trusted;

use std::fs::File;
use std::io;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use bitcoin2050_private_line::{Caller, Door, OwnKey, PeopleInFolder, read_person, serve};

use line::{PURPOSE, send, take};
use receive::receive;
use trusted::NodeAnswer;
```

**3. Give it anything that is a `Read`**: a download, a connection, or the standard input as here. For a block that every node knows, give `None` in the place of the answer:

```rust,ignore
let answer = NodeAnswer::from_file(Path::new("sample/utxo.json"))?;
let kept = receive(io::stdin().lock(), Some(&answer), Path::new("snapshots"))?;
println!("{}: {} coins, all true", kept.path.display(), kept.coin_count);
```

**4. Take it from a friend**, over the line. This waits for calls, for ever, with the keys that `receive-snapshot new-keys` made:

```rust,ignore
let friends = PeopleInFolder::new(Path::new("exchange/people"))?;
let door = Door::new(PURPOSE, OwnKey::from_file("exchange/server.secret")?, friends)?;
let listener = TcpListener::bind("127.0.0.1:7300")?;
serve(&listener, &Arc::new(door), move |from, friend| match friend {
    Ok(friend) => match take(friend, Some(&answer), Path::new("exchange/snapshots")) {
        Ok(kept) => println!("{}: {} coins, all true", kept.path.display(), kept.coin_count),
        Err(error) => println!("{from}: {error}"),
    },
    Err(refusal) => println!("{from}: {refusal}"),
})?;
```

**5. Send it**, on the computer of your friend:

```rust,ignore
let ben = Caller::new(PURPOSE, OwnKey::from_file("exchange/ben.secret")?);
let server = read_person(Path::new("exchange/server.public"))?;
println!("{}", send("127.0.0.1:7300", &ben, &server, File::open("sample/utxo.dat")?)?);
```

The whole program is in [main.rs](receive-snapshot/main.rs).

### Good to know

- Made to resist quantum computers: the secret of each call comes out of ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519, and the signatures are those of SHRINCS. See [what such a computer would see](../private-line/README.md#what-a-quantum-computer-would-see).
- **On the computer that calls**, that of Ben, beside `ben.secret`, comes `ben.day-….secret`: the keys that a program signs once or twice a day, in a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and in five to seven times as long without it. Keep both files out of your copies. The one that waits for the calls has `server.secret` alone.
- One file arrives at a time, of 20 GB at most, and the number of its coins is compared before the first one comes. So nobody fills your disk, not even a friend whose computer was stolen. Whoever sends meanwhile is told to try again later. An empty file keeps the others waiting, `arriving.lock`: it stays in the folder.
- Each file has a name of its own until it is checked to the last byte. Then it takes `utxo-935000.dat`, if this name is free: a file that is there is never replaced.
- To let somebody else send, add their `.public` to the folder. To keep them out, remove it: it counts at the next call.
- The coins are no secret, everybody has the same. The line is encrypted all the same, so that nobody knows what you are doing.

## Start from a snapshot, and not from 2009

![A server must say at once whether a coin is still there; the file of 9 GB becomes a folder where each coin is found without reading the others.](load-snapshot/cover.svg)

**The situation.** Your wallet server must answer "is this coin still there, and what does it hold?" a thousand times a second. A snapshot has the answer, but to find one coin in it, you read the 9 GB. And the day after, it is out of date.

![A snapshot of 9 GB becomes a folder where each coin is found at once, and that follows the chain from there.](load-snapshot/drawing.svg)

### Try it

```sh
load-snapshot sample/utxo.dat all-coins sample/utxo.json
```

```text
all-coins: 126 coins after block 122
```

The folder `all-coins` is that of the crate [`bitcoin2050-utxo-store`](https://github.com/bitcoin-2050/utxo-store): [is-it-spent](../utxo-store/README.md#know-whether-a-coin-is-still-there) finds a coin in it, and [follow-chain](../utxo-store/README.md#keep-the-coins-of-a-chain-up-to-date) brings it up to date, block after block, from the files of your node.

### In your project

**In one command:** [`cookbook add load-snapshot`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-snapshot bitcoin2050-utxo-store bitcoin2050-primitives serde_json
```

**2. Copy [load.rs](load-snapshot/load.rs), [trusted.rs](shared/trusted.rs), [given_files.rs](../block-files/shared/given_files.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** A file proves nothing about itself, so what it must be comes from the answer of your node:

```rust
/// What this snapshot must be, from the answer of a node that you trust. Without one, only the few blocks that every node knows will do.
pub fn anchor_of(
    snapshot: &Path,
    answer: Option<&NodeAnswer>,
) -> Result<SnapshotAnchor, Box<dyn Error>> {
    let metadata = *SnapshotReader::open(open_file(snapshot)?)?.metadata();
    Ok(anchor_for(&metadata, answer)?)
}
```

Then the threads of the processor share the file, and each reads its own part:

```rust
load.push_in_parts(&parts, threads)?;
let (store, _) = load.finish()?;
// The file may have changed since its check: the coins are read back.
check_store(&store, anchor, threads)?;
```

At the top of your `main.rs`:

```rust,ignore
mod given_files;
mod held_file;
mod load;
mod new_file;
mod trusted;

use std::path::Path;

use load::{anchor_of, load};
use trusted::NodeAnswer;
```

**3. Load once.** `sample/utxo.json` is what your node said when it wrote the snapshot. For a block that every node knows, give `None` in its place:

```rust,ignore
let snapshot = Path::new("sample/utxo.dat");
let answer = NodeAnswer::from_file(Path::new("sample/utxo.json"))?;
let anchor = anchor_of(snapshot, Some(&answer))?;
let count = load(snapshot, &anchor, Path::new("all-coins"))?;
println!("{count} coins after block {}", anchor.base_height());
```

The whole program is in [main.rs](load-snapshot/main.rs).

**4. Open the folder each time your server starts**, with `PageStore::open`, as in [lookup.rs](../utxo-store/is-it-spent/lookup.rs). One program has the folder: in a server, put the store in a `Mutex`.

### Good to know

- The folder has its name once every coin was read back from it and is true. A load that was cut leaves `all-coins.unfinished` and `all-coins.scripts`. Give the same command again: it starts from the beginning, and they go away. Is `all-coins` there already? The load was whole when it was cut: remove `all-coins.scripts`, that holds nothing any more.
- The threads read the file at several places at once, so it must be on the disk: a pipe is refused.
- The folder takes about as much room as the snapshot: keep both on the disk while it loads.

## Find what addresses own

![A family adds up its eleven old addresses at home; a web site would have learned that they belong together.](balances/cover.svg)

**The situation.** Your family has eleven old addresses, on paper. You could type them in the search box of a web site. It would answer, and would know from then on that these eleven addresses belong together, and where you live.

![Your addresses are looked for in one reading of the file, and nobody learns their list.](balances/drawing.svg)

### Try it

The answer comes from the file, and nothing leaves your computer:

```sh
balances sample/utxo.dat bcrt1pjpk0vlgqqrffepufdelf089y0677aqnpgp8m4q74us57shh669lsthuz4t
```

```text
bcrt1pjpk0vlgqqrffepufdelf089y0677aqnpgp8m4q74us57shh669lsthuz4t: 5900.00019870 BTC in 118 coins
```

Give as many addresses as you like: one reading answers for all.

### In your project

**In one command:** [`cookbook add balances`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**: `cargo add bitcoin2050-snapshot bitcoin2050-primitives`.

**2. Copy [balances.rs](balances/balances.rs) in your folder `src`.** An address is a script in short form, and coins hold the script. So each address becomes a script once, and each coin costs one look in a table:

```rust
while reader.read_coin(&mut entry)? == ReadProgress::CoinRead {
    if let Some(balance) = balance_of_script.get_mut(&entry.coin.script_pubkey[..]) {
        balance.coin_count += 1;
        balance.sats += entry.coin.amount_sats;
        if balance.sats > MAX_MONEY_SATS.cast_unsigned() {
            return Err("these are more bitcoins than can exist: the file is false".into());
        }
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod balances;

use std::fs::File;

use bitcoin2050_primitives::SerializedAmount;

use balances::balances_of;
```

**3. Call it** with the snapshot and your addresses. The balances come in the same order:

```rust,ignore
let addresses = ["bcrt1pjpk0vlgqqrffepufdelf089y0677aqnpgp8m4q74us57shh669lsthuz4t"];
let balances = balances_of(File::open("sample/utxo.dat")?, &addresses)?;
for (address, balance) in addresses.iter().zip(balances) {
    let amount = SerializedAmount(balance.sats.try_into()?);
    println!("{address}: {amount} in {} coins", balance.coin_count);
}
```

`SerializedAmount` writes satoshis as bitcoins. The whole program is in [main.rs](balances/main.rs).

### Good to know

- An address with a letter wrong is refused by its name, and never counted as empty. One of another network is too, and you are told which one.
- The program believes the file. [Check it](#check-a-snapshot-before-you-trust-it) first, once.
- It is the balance after the block of the snapshot, and not that of now.

## See who owns the most

![A newspaper says that a few addresses hold a large part of all bitcoins; you count it yourself, from the list of every coin.](richest-scripts/cover.svg)

**The situation.** A newspaper writes that a hundred addresses hold a large part of all bitcoins. You would like to count it yourself, at the block that you choose.

![The coins are added up by owner, and the largest come first.](richest-scripts/drawing.svg)

### Try it

```sh
richest-scripts sample/utxo.dat 2
```

```text
126 coins, 6100.00000000 BTC
5900.00019870 BTC bcrt1pjpk0vlgqqrffepufdelf089y0677aqnpgp8m4q74us57shh669lsthuz4t
100.00000000 BTC bcrt1qdfm95v3nmetqzgzmr293ctqy4qvvtf5qqjnpxf
```

### In your project

**In one command:** [`cookbook add richest-scripts`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**: `cargo add bitcoin2050-snapshot bitcoin2050-primitives`.

**2. Copy [owners.rs](richest-scripts/owners.rs) in your folder `src`.** It adds the amounts up by script, and makes the addresses at the end, for the few that you show:

```rust
Destination::of_script(script)
    .map_or_else(|| hex::encode(script), |found| encode_destination(&found, prefixes))
```

At the top of your `main.rs`:

```rust,ignore
mod owners;

use std::fs::File;

use owners::{name_of, wealth_in};
```

**3. Call it.** `owners` starts with the richest:

```rust,ignore
let wealth = wealth_in(File::open("sample/utxo.dat")?)?;
println!("{} coins, {} satoshis", wealth.coin_count, wealth.total_sats);
for (script, sats) in wealth.owners.iter().take(10) {
    println!("{sats} {}", name_of(script, wealth.network));
}
```

The whole program is in [main.rs](richest-scripts/main.rs).

### Good to know

- It holds an entry for each owner in memory: several gigabytes on the main network.
- A list of addresses is not a list of persons. One owner may have thousands of addresses, and an exchange holds the coins of a million people.

## Know what has not moved for years

![Each coin tells how long it has not moved: what sleeps for years is probably lost, in a drawer or on a disk thrown away.](coins-by-age/cover.svg)

**The situation.** How much is lost, or asleep? A coin is made once and spent once, so its age is the time since it last moved. What did not move for ten years is probably in a drawer, or on a disk that somebody threw away.

![The coins are sorted by the time since they last moved.](coins-by-age/drawing.svg)

### Try it

Give the snapshot, what the node said when it wrote it, and some ages in blocks. There are 144 blocks in a day, 52,560 in a year:

```sh
coins-by-age sample/utxo.dat sample/utxo.json 10 50 100
```

```text
at block 122: 126 coins, 6100.00000000 BTC
10 blocks or more: 110 coins, 5500.00008630 BTC, 90.2 %
50 blocks or more: 70 coins, 3500.00000000 BTC, 57.4 %
100 blocks or more: 20 coins, 1000.00000000 BTC, 16.4 %
```

Without ages, you get a day, a month, one, two, five and ten years.

### In your project

**In one command:** [`cookbook add coins-by-age`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**: `cargo add bitcoin2050-snapshot bitcoin2050-primitives serde_json`.

**2. Copy [ages.rs](coins-by-age/ages.rs) and [trusted.rs](shared/trusted.rs) in your folder `src`.** The file does not say at which height it was made: the answer of the node does. Without it, the newest coin tells nearly the same, since what a miner earns cannot be spent before a hundred blocks:

```rust
pub fn height(&self) -> u32 {
    self.known_height.unwrap_or(self.newest_block())
}
```

At the top of your `main.rs`:

```rust,ignore
mod ages;
mod trusted;

use std::fs::File;
use std::path::Path;

use ages::Ages;
use trusted::NodeAnswer;
```

**3. Call it**, then ask for as many ages as you like. An age is a number of blocks, 144 for a day:

```rust,ignore
let answer = NodeAnswer::from_file(Path::new("sample/utxo.json"))?;
let ages = Ages::read(File::open("sample/utxo.dat")?, Some(&answer))?;
let old = ages.still_for(100);
println!("at block {}, {} coins have not moved for 100 blocks", ages.height(), old.coin_count);
println!("they hold {} satoshis of {}", old.sats, ages.everything.sats);
```

Without an answer, give `None`. The whole program is in [main.rs](coins-by-age/main.rs).

### Good to know

- You have no answer of a node? The program works without it, and says `at block 122 or just after`: a miner may throw a reward away, and then nothing in the file is of that block.
- Somebody who sends coins to themselves makes them young again, and an exchange does it all day long.
- The program keeps one line for each block in memory, and no coin: tens of megabytes for the main network.

## See what moved between two days

![Two lists of every coin, a month apart, are read side by side: you see what was spent and what is new, on a small computer.](what-moved/cover.svg)

**The situation.** You keep a snapshot each month. You want to know which coins went and which came since the last one, in two files of 9 GB, on a computer that has 8 GB of memory.

![Two snapshots are read side by side: what was spent, and what was made.](what-moved/drawing.svg)

### Try it

The older one first. `-` is a coin that was spent, `+` a coin that was made:

```sh
what-moved snapshot/what-moved/block-112.dat sample/utxo.dat
```

```text
+ 494b3ef0c64893979f515d80c336037285e2ed42964642676fd5dc05c093480d:0 1.24998600 BTC
- c685480f63173e2efa503609d5557e699c6a82cb922d33b2e74b72b831123d1a:1 49.49998630 BTC
…
5 spent, 16 made: the newest was of block 112, and is of block 122
```

### In your project

**In one command:** [`cookbook add what-moved`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**: `cargo add bitcoin2050-snapshot bitcoin2050-primitives`.

**2. Copy [moves.rs](what-moved/moves.rs) in your folder `src`.** Every snapshot has its coins in the same order. So the program reads both side by side, holds one coin of each, and moves on in the file that is behind:

```rust
let order = match (older.is_over, newer.is_over) {
    (true, true) => break,
    (false, true) => Ordering::Less,
    (true, false) => Ordering::Greater,
    _ => compare_in_database_order(&older.entry.outpoint, &newer.entry.outpoint),
};
```

At the top of your `main.rs`:

```rust,ignore
mod moves;

use std::fs::File;
use std::io::{self, BufWriter};

use moves::{Side, write_moves};
```

**3. Call it** with two files, as in [main.rs](what-moved/main.rs). A `Side` is one of the two, and the coin where its reading stands:

```rust,ignore
let open = |path: &str| {
    let file = File::open(path).map_err(|error| format!("{path}: {error}"))?;
    Side::open(path, file)
};
let (older, newer) = (open("block-112.dat")?, open("utxo.dat")?);
write_moves(older, newer, &mut BufWriter::new(io::stdout().lock()))?;
```

### Good to know

- Two files of 9 GB take no more memory than two small ones.
- A coin made and spent between the two days is in neither, so the program does not see it.
- The files given in the wrong order are noticed at the end, with an error: what went would be what came. And so are those of two chains, or of two branches of one: a coin of an old block that is in the newer file must be in the older one too.

## Open the coins in a spreadsheet

![A colleague who does not program sorts the large coins in a spreadsheet; the file of the node opened nowhere.](coins-to-csv/cover.svg)

**The situation.** A colleague who does not program wants to sort the large coins, draw a chart, look at the years. They have a spreadsheet, and the snapshot is a file that nothing opens.

![The coins of 50 bitcoins or more become the rows of a spreadsheet.](coins-to-csv/drawing.svg)

### Try it

One row for each coin of 50 bitcoins or more:

```sh
coins-to-csv sample/utxo.dat 50
```

```text
transaction,output,block,mined,bitcoins,address
36709dc67b324fd449b5015af5b2d666c9921b5fa6f7a54391a6672f1f355b04,0,45,yes,50.00000000,bcrt1pjpk0vlgqqrffepufdelf089y0677aqnpgp8m4q74us57shh669lsthuz4t
ef2986c191e432d67db0fd2e2faf1df95d3def3f3b3095d2bd65971e81704606,0,85,yes,50.00000000,bcrt1pjpk0vlgqqrffepufdelf089y0677aqnpgp8m4q74us57shh669lsthuz4t
…
```

Add `> coins.csv`, and open this file.

### In your project

**In one command:** [`cookbook add coins-to-csv`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**: `cargo add bitcoin2050-snapshot bitcoin2050-primitives`.

**2. Copy [table.rs](coins-to-csv/table.rs) in your folder `src`.** A sheet holds 1,048,576 rows, and cuts the rest without always saying so. The program stops there:

```rust
// For a database, which has no such limit, remove these lines.
if row_count > MOST_ROWS {
    return Err("more rows than a sheet can hold: raise the smallest amount".into());
}
```

At the top of your `main.rs`:

```rust,ignore
mod table;

use std::fs::File;
use std::io::{BufWriter, Write};

use table::write_table;
```

**3. Call it** with the snapshot, the smallest amount in satoshis, and where to write: a file, the answer of your server, or the standard output:

```rust,ignore
let mut table = BufWriter::new(File::create("coins.csv")?);
write_table(File::open("sample/utxo.dat")?, 5_000_000_000, &mut table)?;
table.flush()?;
```

The whole program is in [main.rs](coins-to-csv/main.rs).

### Good to know

- Amounts are written with their eight decimals, and not as floating-point numbers: their sum is right to the last one.
- Some coins have no address: those of the first years pay a public key.

## License

These programs are under the Apache License 2.0. The crate is under the GNU AGPL, version 3 or later: if you give others a program built with it, or let them use it over a network, you owe them its source under the same license.
