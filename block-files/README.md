# Read a chain from the disk: eight programs with block-files

Files that must not change, a register that nobody rewrites in secret: a chain of pages, each with the seal of the one before, does that for contracts and photos as well as for money. And if you run a Bitcoin node, the greatest chain of all is on your disk: go through it, search it, count what it holds, without asking the node for anything.

A node keeps its blocks in files named `blk00000.dat`, `blk00001.dat` and so on, in the order they came, and masked. The crate [`bitcoin2050-block-files`](https://github.com/bitcoin-2050/block-files) opens these files and gives the blocks in the order of the chain, while the node runs or not. It only reads them.

**Its speed**: the crate gives the blocks of a node, decoded and in the order of the chain, 7.6× faster than `blocks_iterator`, and lists them 7.6× faster than `bitcoin-block-parser`; on x86-64, 7.9× and 2.4×. The SHA-256 of your files comes from the crate `primitives`, 1.16× faster than `sha2`, and 1.4× on x86-64. [All the measures](#how-fast), and those of [block-files](https://github.com/bitcoin-2050/block-files) and [primitives](https://github.com/bitcoin-2050/primitives).

**Against a quantum computer**: the pages of a register hold one another by SHA-256 alone; as far as is known, such a computer would only try faster, and still need far too many tries to change one and keep its seal. A seal says neither who made it nor when: [sign it](#sign-the-last-seal), with a signature that rests on SHA-256 alone too. The payments of Bitcoin are signed otherwise, and such a computer would forge them: here they are read, not judged.

## Before you start

**You want one of them alone?** [`cookbook take sealed-files`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute at most, and a C compiler. In a project of your own, only `fees-by-day` needs one: it reads the coins that a block spent.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-block-files
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `list-chain`, `sealed-files`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, on a small chain of a test network that is in `sample/blocks`. For your own node, give its folder `blocks`, and say `mainnet` in place of `regtest`:

| System | Folder |
| --- | --- |
| Linux | `~/.bitcoin/blocks` |
| macOS | `~/Library/Application Support/Bitcoin/blocks` |
| Windows | `%LOCALAPPDATA%\Bitcoin\blocks` |

The whole chain must be there. A node that keeps only its last blocks, with a line `prune=` in its `bitcoin.conf`, has thrown the first ones away, and the programs say so. To work on a copy, take the file `xor.dat` along with the `blk*.dat`: it holds the key of the mask. The node of Bitcoin 2050 packs its blocks in files of its own, which these programs do not read: ask it over the network, with [`p2p`](../p2p/README.md).

## What do you have?

| You have | Take |
| --- | --- |
| papers and photos that must not change | [sealed-files](#show-that-your-files-have-not-changed) |
| something to count in the whole chain | [list-chain](#list-every-block-with-its-height) |
| a block to take out | [save-block](#take-one-block-out) |
| a transaction, and no idea of its block | [find-transaction](#find-the-block-of-a-transaction) |
| a text to find in the chain | [search-chain](#find-a-text-in-the-whole-chain) |
| a spreadsheet to fill, day by day, with the fees | [fees-by-day](#make-a-table-of-every-day-with-its-fees) |
| something to do at each new block | [follow-node](#know-each-new-block-without-asking-the-node) |
| a node on a disk that fails | [rescue-blocks](#save-the-blocks-of-a-damaged-disk) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| put 5,000 files, 250 MB, in a register | 0.39 s, and 0.35 s with sha256sum, that holds no page to the others | **1.00 s**, instead of 1.32 s with sha256sum, that holds no page to the others |
| check these 5,000 files | **0.27 s**, instead of 0.35 s with sha256sum | **0.95 s**, instead of 1.24 s with sha256sum |
| read 50,000 blocks of a node, 60 MB, in the order of the chain | 72 ms | 0.21 s |
| find a text in 50,000 blocks, 60 MB | 0.24 s | 82 ms |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py block-files`. It builds what it needs.

Where the usual tool is ahead:

- **Put 5,000 files, 250 MB, in a register**: `sha256sum` writes a list, where anybody changes one line. Here each page answers for those before it.

## Show that your files have not changed

![A builder seals the photos of the site every evening and sends the seal to the client; two years later, a photo that was replaced is seen.](sealed-files/cover.svg)

**The situation.** You build houses. Every evening you take forty photos of the site: the steel before the concrete, the pipes before the wall. Two years later a wall cracks, and the other side says that your photo was made last week. So each evening the photos go in a register, and your client gets the last seal: 64 characters. They answer for every photo added until then. Change one, and everybody sees it.

**How it works.** Each page of the register holds the fingerprint of one file, and the seal of the page before. A page cannot change without its own seal, nor without all those after it. Your files stay where they are, and nobody who has the seal learns what they hold.

Bitcoin keeps its blocks in the same way, so the register borrows their form, and the crate does the rest: it writes the pages, finds them again, sees one that is cut. That is why the code below speaks of a `BlockHeader`. It holds the seal of the page before, the day, and the fingerprint. Its two last fields are for miners, and always the same here.

**In thirty years**: still shows a change. The seals rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to change a page and keep its seal. They prove neither who made the register nor when: [sign the last one](#sign-the-last-seal).

![Each file added gets a seal that holds the one before; the last seal answers for all of them.](sealed-files/drawing.svg)

### Try it

Two files stand for the photos of an evening:

```sh
mkdir house
cp sample/chain.txt house/steel.jpg
cp sample/access.log house/pipes.jpg
sealed-files house/register add house/steel.jpg house/pipes.jpg
```

You get a line for each, its seal and its name. The last seal is the one to send. A folder does as well: `add house` takes every file in it, and in the folders inside. Now somebody changes a photo:

```sh
echo "another photo" > house/steel.jpg
sealed-files house/register check <the last seal>
```

It names the file, with the time when you added it, and ends with an error, so that a script sees it too:

```text
2026-12-27T04:00Z steel.jpg: CHANGED
2026-12-27T04:00Z pipes.jpg: unchanged
sealed-files: files that changed, or that cannot be read: 1
```

`sealed-files house/register list` shows what the register holds: the time, the seal and the name of each file. Look there for the seal of a certain evening, then for the mail that has it.

**The `Z` says that this is universal time**, the same for you, for your client and for a judge in another country. In Los Angeles, eight in the evening of a Saturday is four in the morning of the Sunday, as above: so the photos of an evening may have the date of the next day.

### Sign the last seal

A seal says that the files are the same. It says neither who made the register, nor when. So put the last line of the list in a file, and sign it. [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) does this, and `cargo build --release -p cookbook-shrincs` builds it.

```sh
sign-files keygen my.secret my.public
mkdir seals
sealed-files house/register list | tail -1 > seals/monday.txt
sign-files sign my.secret seals/monday.txt seals/monday.sig
```

`monday.txt` holds the time, the last seal and the name of the last file. Send it to your client with `monday.sig`, and `my.public` the first time. In twenty years, two commands answer:

```sh
sign-files verify my.public seals/monday.txt seals/monday.sig
sealed-files house/register check $(cut -d ' ' -f 2 seals/monday.txt)
```

**The time is only your word**: you wrote it, and you signed it. Somebody else must say it too. Ask your client to sign `monday.txt` in his turn, with a key of his own, and to send you his signature: he cannot say later that he never had this seal. A mail has a date too, and it is a good proof today. It will not be one for ever: the server that sent it signed it with a key that a quantum computer large enough would find.

### Read it without this program

In twenty years, somebody who doubts will not take your program at its word. A register is its pages, one after the other, and this is all that a page holds. The numbers have their lowest byte first:

| Bytes | What they are |
| --- | --- |
| 4 | the letters `SEAL` |
| 4 | how many bytes follow |
| 4 | the number 1 |
| 32 | the seal of the page before, zeros in the first one |
| 32 | the SHA-256 of the fingerprint and the name below |
| 4 | the time, in seconds since 1970 |
| 8 | the same in all the pages: `ff ff 7f 20 00 00 00 00` |
| 32 | the fingerprint of the file, its SHA-256 |
| the others | its name, in UTF-8, from the folder of the register |

The seal of a page is the SHA-256 of the SHA-256 of the 80 bytes that begin at the number 1, and is shown from its last byte to its first. [read_register.py](sealed-files/read_register.py) does this with Python alone, in twenty lines that anybody can read, and gives the same list as `sealed-files house/register list`, with a word more, `CHANGED`, for a file that is no longer as it was sealed:

```sh
python3 block-files/sealed-files/read_register.py house/register
```

### In your project

**In one command:** [`cookbook add sealed-files`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-files bitcoin2050-primitives
```

**2. Copy [register.rs](sealed-files/register.rs), [given_files.rs](shared/given_files.rs), [whole_file.rs](../consensus/shared/whole_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one has the register, `Register`, and the functions `check` and `list`. The second one goes through a folder, and opens nothing but files. The third one writes a file whole, or not at all. An `Entry` is the name of a file and its fingerprint. Here is how one is added:

```rust
use std::collections::HashMap;
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::mem;
use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf};

use bitcoin2050_block_files::{
    BlockFileNumber, BlockHash, FileEnd, IndexedBlock, NetworkMagic, ObfuscationKey,
    RECORD_HEADER_SIZE_BYTES, ScanError, encode_record, scan_file,
};
use bitcoin2050_primitives::{BlockHeader, Hash256, MerkleRoot, Sha256};

use crate::given_files::{files_in, open_file};
use crate::whole_file::{open_ours, remove_unfinished, with_ending, write_whole};
```

```rust
/// Adds a page, which holds the seal of the one before. `now` is in seconds since 1970. Nothing is on the disk before `keep`.
pub fn add(&mut self, entry: Entry, now: u32) -> Result<(), Box<dyn Error>> {
    let body = [&entry.content_hash, entry.file.as_bytes()].concat();
    let header = BlockHeader {
        version: PAGE_VERSION,
        previous_block_hash: self.last_seal,
        merkle_root: root_of(&body),
        time: now,
        bits: LEAST_WORK_BITS,
        nonce: 0,
    };
    self.bytes.extend(encode_record(OUR_PAGES, &[header.encode(), body].concat())?);
    self.last_seal = header.block_hash();
    self.latest.insert(entry.file.clone(), entry.content_hash);
    self.new.push(Page { time: now, entry, seal: self.last_seal });
    Ok(())
}

/// Writes the new pages down to the disk, all at once, and gives them with their seals. If the power fails meanwhile, the register is as
/// it was before: it takes its name once it is whole.
pub fn keep(&mut self) -> Result<Vec<Page>, String> {
    if !self.new.is_empty() {
        write_whole(&self.path, &self.bytes)?;
    }
    Ok(mem::take(&mut self.new))
}
```

At the top of your `main.rs`:

```rust,ignore
mod given_files;
mod held_file;
mod register;
mod whole_file;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use register::{Register, Rest, State, check};
```

**3. Call it.** This adds the files of a folder. The disk takes as long to keep one page as to keep a thousand, so they are kept together, by `keep`, and the seals come with them:

```rust,ignore
let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs().try_into()?;
let mut register = Register::open(Path::new("register"))?;
if let Some(put_apart) = &register.put_apart {
    let file = put_apart.file.display();
    eprintln!("the end of the register was no whole page, and is in {file} now: add the last files again");
}
for file in register.files_in(Path::new("photos")) {
    let entry = register.entry_of(file?)?;
    if register.holds_another(&entry) {
        eprintln!("{}: CHANGED since the register has it", entry.file);
    } else if !register.holds(&entry) {
        register.add(entry, now)?;
    }
}
for page in register.keep()? {
    println!("{} {}", page.seal, page.file());
}
```

`holds_another` is for a file that is there already under this name, with other bytes: somebody has changed it, and it is not sealed again without you. You changed it yourself? `register.add` puts the new one beside the old one. And this checks every file, with the last seal that you kept somewhere else. `seal` is a `String`:

```rust,ignore
let rest = check(Path::new("register"), &seal.parse()?, |checked| {
    if !matches!(checked.state, State::Unchanged | State::Replaced { .. }) {
        println!("{}: not as it was sealed", checked.page.file());
    }
    Ok(())
})?;
if rest == Rest::HalfAPage {
    return Err("the register is cut in the middle of a page: this copy is not whole".into());
}
```

`rest` says what stands after the last whole page. The whole program is in [main.rs](sealed-files/main.rs).

**4. Run it every evening.** Put the programs where `cron` finds them:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-block-files --bin sealed-files
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-shrincs --bin sign-files
sudo cp ~/.cargo/bin/sealed-files ~/.cargo/bin/sign-files /usr/local/bin/
```

This script, [seal-the-evening.sh](sealed-files/seal-the-evening.sh), adds the photos of the day, and signs the last seal. `/home/me/site` has the folders `photos` and `seals`. Change the two places, that of the site and that of the key:

```sh
#!/bin/sh
# Adds the photos of the day to the register, and signs its last seal. Each program has its whole path: `cron` looks in /usr/bin and in /bin alone.
cd /home/me/site || exit 1
# A seal that is signed is never written over.
set -C
evening=seals/$(date +%F-%H%M%S)
photos=photos/$(date +%F)
added=0
if [ -d "$photos" ]; then
    /usr/local/bin/sealed-files register add "$photos"
    added=$?
else
    echo "no photo today: there is no folder $photos"
fi
/usr/local/bin/sealed-files register list | tail -1 > "$evening.txt"
# No seal, no file: an empty one would look like an evening that is sealed.
if [ ! -s "$evening.txt" ]; then
    rm "$evening.txt"
    exit 1
fi
/usr/local/bin/sign-files sign /home/me/keys/my.secret "$evening.txt" "$evening.sig" || exit 1
# What was added is signed. A photo that is missing, or that changed, is still a failure.
exit $added
```

Then, with `crontab -e`, one line, here at eight in the evening. `cron` sends you by mail what the programs say:

```text
0 20 * * * sh /home/me/site/seal-the-evening.sh
```

**See that it works, on the first evening.** Two files have come in `seals`, and `sign-files verify my.public seals/<evening>.txt seals/<evening>.sig` says that the seal is yours. Nothing there, and no mail? Run the script as `cron` does, and it says why:

```sh
env -i HOME="$HOME" PATH=/usr/bin:/bin sh /home/me/site/seal-the-evening.sh
```

### Good to know

- **Send the seal away.** Whoever holds the register and all its seals can write everything again. A seal in the hands of somebody else is out of reach.
- A seal answers for the files added before it. Those added later are listed too, and marked so. Check with the last one that you sent: a register that lost its last pages is not the one of this seal any more.
- The register and its files move together: put them on another disk, or on another system, the names still lead to them. A file outside of the folder of the register keeps its whole name.
- A file that cannot be read does not stop the others: it is named, the rest is added, and the program ends with an error. Neither does what is no file, a pipe or a device in the copy of a whole disk, nor a link inside a folder. Put it right, and give the same line again: what is in the register already is not added twice.
- **A new version of a file** has the name of the old one, and `add` refuses it: `CHANGED since the register has it`. You made it yourself? `sealed-files house/register replace house/plan.pdf` adds a page for it: a file is named from the folder where you are, and not from that of the register. `check` then says `replaced on 2026-12-28T04:00Z` for the old page, and looks at the file for the new one. With a seal from before, it still says `CHANGED`. The register keeps no file: put the old version under another name if you must show it one day.
- Two programs may add files at the same time: one waits for the other, and that is what the empty file `register.lock` is for.
- The power may fail at any moment: the register is written whole under another name, then takes its own. It has all the pages of before, or the new ones too. A seal that you saw is on the disk.
- A register that was cut, by a copy that did not end for example, is still read up to there. `list` and `check` say that it is cut, and end with an error. The next `add` puts this half page in a file beside, and goes on: add the last files again.
- Another file given in the place of the register, two words in the wrong order for example, is refused, and stays as it is.
- The register is no text. Somebody opened it in an editor, which added an end of line? Nothing is lost: the next `add` puts that in a file beside too.
- A register takes some 150 bytes for each file, whatever its size, and is held in memory: 150 MB for a million files.

## List every block, with its height

![You want to see how the blocks filled up over the years; the program reads them from the disk, in order, without asking the node.](list-chain/cover.svg)

**The situation.** You want to see how the blocks filled up over the years: the size of each one, and its transactions, then a chart. Asking the node means nearly a million questions, one after the other. The files are on the disk already, so read them from the first block to the last. Start here too if you write an index, an explorer, or if you check an idea on the whole chain.

![The blocks lie in the files of a node as they came; the program gives them in the order of the chain.](list-chain/drawing.svg)

### Try it

```sh
list-chain sample/blocks regtest
```

```text
0 0f9188f13cb7b2c71f2a335e3a4fc328bf5beb436012afca590b1a11466e2206 285 bytes, 1 transaction
1 07a213f4bb79a157faffd82fd85728a7a80790fb0c0f2b5083e6472827ff3b2d 260 bytes, 1 transaction
…
lost: 6d5492fe55dd29b97b6dd148cd340e8bbdc2a1fbce76e5d96b5f824692395c1e
```

The last line is a block that lost: two were found at the same height, and the node keeps both.

### In your project

**In one command:** [`cookbook add list-chain`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-files bitcoin2050-primitives
```

**2. Copy [every_block.rs](list-chain/every_block.rs) and [whole_block.rs](shared/whole_block.rs) in your folder `src`,** and put your work in the loop of the first. This is all of it:

```rust
use std::error::Error;
use std::io::Write;

use bitcoin2050_block_files::NodeChain;

use crate::whole_block::read_whole;

/// Writes one line for each block, in the order of the chain, then the blocks that lost.
pub fn list(chain: &NodeChain, output: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let mut reader = chain.reader();
    for (height, block) in chain.blocks() {
        // One block in memory at a time: this place is used again for the next one.
        let whole = read_whole(&mut reader, height, block)?;

        // Your work goes here: `whole` has the header, the transactions, their inputs and their outputs.
        let (hash, bytes) = (block.block_hash, block.location.block_size_bytes);
        let transactions = match whole.transactions.len() {
            1 => "1 transaction".to_owned(),
            count => format!("{count} transactions"),
        };
        writeln!(output, "{height} {hash} {bytes} bytes, {transactions}")?;
    }
    for block in chain.stale_blocks() {
        writeln!(output, "lost: {}", block.block_hash)?;
    }
    Ok(())
}
```

At the top of your `main.rs`:

```rust,ignore
mod every_block;
mod whole_block;

use std::io::{self, BufWriter};
use std::path::Path;

use bitcoin2050_block_files::{NetworkMagic, NodeChain};

use every_block::list;
```

**3. Call it,** with the folder `blocks` of your node, that is in [the table at the top](#before-you-start):

```rust,ignore
let chain = NodeChain::open(Path::new("/home/ana/.bitcoin/blocks"), NetworkMagic::MAINNET)?;
let mut output = BufWriter::new(io::stdout().lock());
list(&chain, &mut output)?;
```

In the loop, this adds up what a block pays, in satoshis:

```text
let sats: i64 = whole.transactions.iter().flat_map(|one| one.outputs()).map(|output| output.value().0).sum();
```

The whole program is in [main.rs](list-chain/main.rs).

### Good to know

- Opening the chain reads the header of each block, and takes half a gigabyte of memory for the main network. The blocks then come one at a time.
- Opening the chain says nothing of the transactions, and a disk may change a bit in one of them without a word. `read_whole` compares each block with what its header says of it, and an error names the first one that differs: whatever you count, you count what the miner wrote. This check takes longer than the reading: on a disk that you trust, `reader.read_block(block)?.decode()?` does without it. Save the others with [rescue-blocks](#save-the-blocks-of-a-damaged-disk).
- `chain.blocks()` can be taken from its end, with `.rev()`, or from a height, with `.skip(800_000)`.
- For several threads, give each one its own `chain.reader()`: [search-chain](#find-a-text-in-the-whole-chain) does it.
- A file that ends in the middle of a block may be one that the node is writing at this instant. The crate waits for the rest, two seconds at most, and half a second when nothing more comes, before it says that the file is damaged. All the programs of this page that read a chain wait in this way.

## Take one block out

![One block makes your program fail; you send that one alone to a colleague, in a file of its own.](save-block/cover.svg)

**The situation.** Your program reads blocks, and one of them makes it fail, somewhere in the chain. You want that one alone in a file, to put it in your tests and to send it to a colleague who has no node.

![One block is taken out of the files of a node, by its height or its hash.](save-block/drawing.svg)

### Try it

By its height, or by its hash:

```sh
save-block sample/blocks regtest 113 block-113.raw
```

```text
block 113, 1066 bytes, in block-113.raw
```

These are the bytes that nodes send each other, without a mask: any library that reads a block takes them.

### In your project

**In one command:** [`cookbook add save-block`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-files bitcoin2050-primitives
```

**2. Copy [one_block.rs](save-block/one_block.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one takes a block out with `take_out`, and writes a file with `write_new`:

```rust
use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_block_files::{BlockHash, IndexedBlock, NodeChain};
use bitcoin2050_primitives::BlockIntegrity;

use crate::held_file;

/// What a hash takes in hexadecimal. What is shorter is a height.
const HASH_CHARACTERS: usize = 64;

/// The height of a block and its bytes, as nodes send them to each other. `wanted` is its hash or its height.
pub fn take_out(chain: &NodeChain, wanted: &str) -> Result<(u32, Vec<u8>), Box<dyn Error>> {
    // This looks in memory: only the block that you want is read.
    let (height, block) = find(chain, wanted)?;
    let mut reader = chain.reader();
    let stored = reader.read_block(block)?;
    // A disk may change a bit without a word: the block is compared with what its header says of it.
    let integrity = stored.decode()?.integrity();
    if matches!(integrity, BlockIntegrity::OtherTransactions | BlockIntegrity::OtherWitnesses) {
        return Err(format!("block {height} is damaged in the files of the node").into());
    }
    Ok((height, stored.bytes.to_vec()))
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod one_block;

use std::path::Path;

use bitcoin2050_block_files::{NetworkMagic, NodeChain};

use one_block::{take_out, write_new};
```

**3. Call it,** with the folder `blocks` of your node, then the height of the block or its hash:

```rust,ignore
let chain = NodeChain::open(Path::new("/home/ana/.bitcoin/blocks"), NetworkMagic::MAINNET)?;
let (height, bytes) = take_out(&chain, "800000")?;
write_new(Path::new("block.raw"), &bytes)?;
println!("block {height}, {} bytes", bytes.len());
```

The whole program is in [main.rs](save-block/main.rs).

### Good to know

- For a server that gives blocks all day long, open the chain once and keep it. When somebody asks for a block that you do not have, open it again: it may have come since.
- The file has its name only once it is whole, and a file that is there already is never replaced.
- A block that lost is not given: it is in `chain.stale_blocks()`.

## Find the block of a transaction

![Your accountant needs the day of three payments; the program reads the blocks from the last one back until it has the three.](find-transaction/cover.svg)

**The situation.** Your accountant has three payments of last spring, known by their identifiers, and needs the day of each. A node says where a transaction is only if it was set up with an index of them all, which takes tens of gigabytes. Yours was not. This program reads the blocks from the last one back, and stops as soon as it has the three.

![The blocks are read from the last one back, until the transaction is found.](find-transaction/drawing.svg)

### Try it

```sh
find-transaction sample/blocks regtest fd0bb53138ce92850f101f2b431eb81f53b2140ecb83644543c2498cbd264308
```

```text
fd0bb53138ce92850f101f2b431eb81f53b2140ecb83644543c2498cbd264308: 2026-12-26, block 113, transaction 1
```

Give as many identifiers as you have: the chain is read once for all of them. When one is nowhere, the program says it, and ends with an error.

### In your project

**In one command:** [`cookbook add find-transaction`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-files bitcoin2050-primitives
```

**2. Copy [payments.rs](find-transaction/payments.rs), [whole_block.rs](shared/whole_block.rs) and [calendar.rs](shared/calendar.rs) in your folder `src`.** The second refuses a block that the disk has damaged, where your transaction could be, and the third gives the day of a block. This is the function of the first:

```rust
use std::collections::HashSet;
use std::error::Error;

use bitcoin2050_block_files::{BlockHash, NodeChain, Txid};
```

```rust
/// Reads the chain from its last block back, and calls `found` for each transaction as soon as its block is there. It stops
/// once it has them all, and gives those that no block holds.
pub fn find(
    chain: &NodeChain,
    mut wanted: HashSet<Txid>,
    mut found: impl FnMut(Place) -> Result<(), Box<dyn Error>>,
) -> Result<HashSet<Txid>, Box<dyn Error>> {
    let mut reader = chain.reader();
    for (height, block) in chain.blocks().rev() {
        if wanted.is_empty() {
            break;
        }
        // A transaction that the disk has damaged has another name, and would not be found.
        let whole = read_whole(&mut reader, height, block)?;
        for (position, transaction) in whole.transaction_identifiers().iter().enumerate() {
            // Two blocks of 2010 hold a transaction that an older one has too: the last one counts.
            if wanted.remove(&transaction.txid) {
                let (block_hash, time) = (block.block_hash, whole.header.time);
                found(Place { txid: transaction.txid, height, block_hash, position, time })?;
            }
        }
    }
    Ok(wanted)
}
```

At the top of your `main.rs`:

```rust,ignore
mod calendar;
mod payments;
mod whole_block;

use std::collections::HashSet;
use std::path::Path;

use bitcoin2050_block_files::{NetworkMagic, NodeChain, Txid};

use calendar::{date_of, day_of};
use payments::find;
```

**3. Call it,** with the folder `blocks` of your node and the names of the transactions. `txid` is a `String`:

```rust,ignore
let chain = NodeChain::open(Path::new("/home/ana/.bitcoin/blocks"), NetworkMagic::MAINNET)?;
let wanted: HashSet<Txid> = [txid.parse()?].into();
let missing = find(&chain, wanted, |place| {
    let day = date_of(day_of(place.time));
    println!("{}: {day}, block {}, transaction {}", place.txid, place.height, place.position);
    Ok(())
})?;
for txid in &missing {
    println!("{txid}: in no block of this chain");
}
```

`missing` has those that no block holds. The whole program is in [main.rs](find-transaction/main.rs).

### Good to know

- A payment of this week is found at once, one of ten years ago after a long reading. If you look for some every day, an index pays for itself: fill a table with the loop of [list-chain](#list-every-block-with-its-height).
- The day is the one that the miner wrote in the block, in universal time. It may be an hour or two off.
- A transaction that still waits for a block is in no file.
- "Nowhere" is what the files say. A bit that the disk changed gives a transaction another name, and the program reads on: when the answer counts, have every block checked first, with [rescue-blocks](#save-the-blocks-of-a-damaged-disk).

## Find a text in the whole chain

![A couple had their vows written in the chain ten years ago, through a site that is gone; two words are enough to find them.](search-chain/cover.svg)

**The situation.** Ten years ago, a couple had their vows written in the chain, through a site that is long gone. They remember a few words, and have no number, no date, no address. People have written in blocks since the first one: messages of miners, documents, pictures. This program looks at whatever a payment holds, with all your processors at once.

**How it works.** A payment has no place for a long text, so the sites of that time cut it: twenty bytes in the place of each address that it pays, or thirty-two in the place of each key. Read one by one, these pieces hold half a sentence each. The program puts them end to end before it looks.

![A text is looked for in every block, by all the processors at once.](search-chain/drawing.svg)

### Try it

```sh
search-chain sample/blocks regtest Chancellor
search-chain sample/blocks regtest bitcoin
```

```text
block 0, 4a5e1e4baab89f3a32518a88c31bc87f618f76673e2cc77ab2127b7afdeda33b, input 0: .......EThe Times 03/Jan/2009 Chancellor on brink of second bailout for banks
block 117, 494b3ef0c64893979f515d80c336037285e2ed42964642676fd5dc05c093480d, output 1: j.bitcoin
```

You get the block, the transaction, and the place in it: `input` is what it spends, `output` what it pays, counted from 0, and `witness` what an input gives beside, its signatures most often. `output 3 to 5` is a text that starts in one and ends in another.

When the text is nowhere, the program says so, and ends with 1, as `grep` does. It ends with 2 when it could not look.

### In your project

**In one command:** [`cookbook add search-chain`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-files bitcoin2050-primitives
```

**2. Copy [texts.rs](search-chain/texts.rs) and [whole_block.rs](shared/whole_block.rs) in your folder `src`.** The second refuses a block that the disk has damaged, where your text could be. Each thread has its own reader, and whoever is free takes the next block:

```rust
use std::error::Error;
use std::io;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use bitcoin2050_block_files::{BlockReader, IndexedBlock, NodeChain, Txid};
```

```rust
/// Calls `found` for each place that holds `wanted`, in no order, and gives how many there are.
pub fn search(
    chain: &NodeChain,
    wanted: &[u8],
    threads: usize,
    found: impl Fn(Finding) -> io::Result<()> + Sync,
) -> Result<usize, Failure> {
    let next_height = AtomicU32::new(0);
    let work = || -> Result<usize, Failure> {
        // A reader for each thread. Whoever is free takes the next block.
        let (mut reader, mut count) = (chain.reader(), 0);
        loop {
            let height = next_height.fetch_add(1, Ordering::Relaxed);
            let Some(block) = chain.block_at(height) else { return Ok(count) };
            // An error stops the others too: there is no block at that height.
            count += search_block(&mut reader, (height, block), wanted, &found)
                .inspect_err(|_| next_height.store(u32::MAX / 2, Ordering::Relaxed))?;
        }
    };
    thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let stopped = |_| Err("a thread stopped".into());
        workers.into_iter().map(|worker| worker.join().unwrap_or_else(stopped)).sum()
    })
}
```

At the top of your `main.rs`:

```rust,ignore
mod texts;
mod whole_block;

use std::path::Path;
use std::thread;

use bitcoin2050_block_files::{NetworkMagic, NodeChain};

use texts::search;
```

**3. Call it,** with the folder `blocks` of your node and the text:

```rust,ignore
let chain = NodeChain::open(Path::new("/home/ana/.bitcoin/blocks"), NetworkMagic::MAINNET)?;
let threads = thread::available_parallelism()?.get();
let count = search(&chain, b"Chancellor on brink", threads, |found| {
    println!("block {}, {}, {}: {}", found.height, found.txid, found.place, found.text);
    Ok(())
})
.map_err(|failure| failure.to_string())?;
```

`count` is the number of places that hold the text: 0 when it is nowhere. The whole program is in [main.rs](search-chain/main.rs).

### Good to know

- The answers come in no order: add `| sort -V` if you want one.
- Upper case and lower case are not the same. Look for a word that you are sure of.
- What two transactions hold is not put end to end. A long text that takes several is found by the words that are in one of them: look for a few words, and not for a whole page.
- What was compressed or encrypted before it was written cannot be found by its words.
- A text that the disk damaged is not found either, and nothing says so: when "nowhere" counts, have every block checked first, with [rescue-blocks](#save-the-blocks-of-a-damaged-disk).

## Make a table of every day, with its fees

![A newspaper wants what people paid each day to use Bitcoin; you make the table yourself, and show how it is counted.](fees-by-day/cover.svg)

**The situation.** You write for a newspaper, and your article needs a chart: what people paid each day to use Bitcoin, since the first one. Sites publish such a figure, and none says how it counts. You have a node, so make the table yourself, and show the forty lines that made it.

**How it works.** A block says which coins it spends, and not what they were worth. The node writes that apart, in its files `rev*.dat`. The fees are what went in, less what came out.

![The blocks of a node become a table with a line for each day, the fees included.](fees-by-day/drawing.svg)

### Try it

```sh
fees-by-day sample/blocks regtest
```

```text
day,blocks,transactions,bytes,fees_sats
2011-02-02,1,1,285,0
2026-12-26,122,131,34349,19870
```

Add `> days.csv`, and open it with a spreadsheet. A bitcoin is 100,000,000 `sats`.

### In your project

**In one command:** [`cookbook add fees-by-day`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates,** the first one with the feature that reads the coins spent. It needs a C compiler:

```sh
cargo add bitcoin2050-block-files --features spent-coins
cargo add bitcoin2050-primitives
```

**2. Copy [days.rs](fees-by-day/days.rs), [calendar.rs](shared/calendar.rs) and [whole_block.rs](shared/whole_block.rs) in your folder `src`.** The first adds up the days, the second gives them their dates, and the third refuses a block that the disk has damaged. Here are the fees of one block:

```rust
use std::collections::BTreeMap;
use std::error::Error;
use std::io::ErrorKind;

use bitcoin2050_block_files::{IndexedBlock, NodeChain, UndoError, UndoErrorKind, UndoReader};
use bitcoin2050_primitives::TransactionView;

use crate::calendar::day_of;
use crate::whole_block::read_whole;
```

```rust
/// What the transactions spend, less what they give. A block does not say what its inputs hold: the node keeps it
/// in its files `rev*.dat`.
fn fees_of(
    spent: &mut UndoReader<'_>,
    block: &IndexedBlock,
    transactions: &[TransactionView<'_>],
) -> Result<i64, Box<dyn Error>> {
    let mut fees_sats = 0;
    for coin in spent.read_undo(block)?.decode()?.iter().flatten() {
        fees_sats += i64::try_from(coin.amount_sats)?;
    }
    // The first transaction takes the fees, and spends nothing.
    for transaction in transactions.iter().skip(1) {
        fees_sats -= transaction.outputs().iter().map(|output| output.value().0).sum::<i64>();
    }
    Ok(fees_sats)
}
```

At the top of your `main.rs`:

```rust,ignore
mod calendar;
mod days;
mod whole_block;

use std::path::Path;

use bitcoin2050_block_files::{NetworkMagic, NodeChain};

use calendar::date_of;
use days::days_of;
```

**3. Call it,** with the folder `blocks` of your node:

```rust,ignore
let chain = NodeChain::open(Path::new("/home/ana/.bitcoin/blocks"), NetworkMagic::MAINNET)?;
let table = days_of(&chain)?;
for (number, day) in &table.days {
    println!("{}: {} blocks, {} satoshis of fees", date_of(*number), day.blocks, day.fees_sats);
}
if table.blocks_left > 0 {
    eprintln!("the last {} blocks are in no day yet", table.blocks_left);
}
```

`table.blocks_left` says how many of the last blocks are in no day yet: the node has not written what they spent. The whole program is in [main.rs](fees-by-day/main.rs).

### Good to know

- The day is the one that the miner wrote in the block, in universal time: an hour or two around midnight may count for the other day.
- The node writes a block down as soon as it comes, and what the block spends once it has checked it. The table stops before the first one that is not checked yet, says how many wait, and ends without an error: they are in the next table. One that finds its coins missing in the middle of the chain stops with an error, and names the block: the files are damaged.
- The files `rev*.dat` must be there: copy them too if you work on another computer.
- For months in place of days, change what `day_of` gives, and nothing else.

## Know each new block, without asking the node

![A shop learns that a payment arrived by reading the files of its node; it holds no password that could open the wallet.](follow-node/cover.svg)

**The situation.** Your shop sends the parcel once a payment is in a block. For that, the server of the shop asks the node, with a password that also opens the wallet: whoever breaks into the shop has it. This program has no password. It only reads the files of the node, and says each block as it comes.

![The program looks at the files of a running node, and says each block that comes or goes.](follow-node/drawing.svg)

### Try it

The sample has 122 blocks after the first. Say that you stopped once you had treated the line of the block 120, and start again from there:

```sh
follow-node sample/blocks regtest 0 + 120 366f98660ef5afcb8538922896466f292e3393f326d1011dcc221afccd26ed7e
```

It says where it starts, then what came since, and waits for the next one. Stop it with Ctrl and C:

```text
at 120 366f98660ef5afcb8538922896466f292e3393f326d1011dcc221afccd26ed7e
+ 121 5689b12f03c98c66aa5c40a3ed310560da7033ef7efa694c9cd6a0ecd75db50d
+ 122 5611dd35aad5e6bb5dbb83e3f23057a77020c59ca068250c13b6ac982564632a
```

When another branch wins, it first takes back the blocks that lost, with `-`, the last one first. Whatever you do at a `+`, undo it at its `-`.

### In a script

Keep the last line that you treated, whatever its sign, and give it back at the next start: the program goes on with the line after it. Here `block-came` and `block-went` are yours. The `1` asks for one more block on top before a block is said:

```sh
set -e
touch last-line
follow-node ~/.bitcoin/blocks mainnet 1 $(cat last-line) | while read -r sign height hash; do
    case $sign in
    +) until ./block-came "$height" "$hash"; do sleep 10; done ;;
    -) until ./block-went "$height" "$hash"; do sleep 10; done ;;
    esac
    # Under another name first, and down to the disk: a cut of power never leaves half a line.
    echo "$sign $height $hash" > last-line.new
    sync last-line.new
    mv last-line.new last-line
done
exit 1 # it ends only when something is wrong, and `follow-node` has said what
```

It is in [each-block.sh](follow-node/each-block.sh). The first time, there is no last line, and the program starts from the block of now. You may stop it at any moment, and so may a cut of power. If that happens after your command and before `mv`, this one line comes again at the next start: let your two commands do no harm when they are called twice. `INSERT OR IGNORE`, `mkdir -p` and `rm -f` do none, and `balance + 10` does.

Give the script to what starts your services, and let it start again whatever stops: with systemd, `Restart=always` and `RestartSec=10`.

When it must be once and no more, as with money, keep the last line in the database of the shop, and write both together. This is [in-a-database.sh](follow-node/in-a-database.sh), with SQLite:

```sh
set -e
sqlite3 shop.db "CREATE TABLE IF NOT EXISTS chain (height INTEGER PRIMARY KEY, hash TEXT);
                 CREATE TABLE IF NOT EXISTS last_line (line TEXT)"
last=$(sqlite3 shop.db "SELECT line FROM last_line")
follow-node ~/.bitcoin/blocks mainnet 1 $last | while read -r sign height hash; do
    case $sign in
    at) change="" ;;
    +) change="INSERT INTO chain VALUES ($height, '$hash');" ;; # and your orders
    -) change="DELETE FROM chain WHERE height = $height;" ;;    # and your orders, the other way
    esac
    until sqlite3 shop.db "BEGIN; $change DELETE FROM last_line;
                           INSERT INTO last_line VALUES ('$sign $height $hash'); COMMIT"; do
        sleep 10
    done
done
exit 1 # it ends only when something is wrong, and `follow-node` has said what
```

The database takes the change with the line that asked for it, or neither: whatever the moment of the stop, no block is counted twice, and none is missed. With another database, the same two things go between its `BEGIN` and its `COMMIT`.

### In your project

**In one command:** [`cookbook add follow-node`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-block-files
```

**2. Copy [follower.rs](follow-node/follower.rs) in your folder `src`.** This is what you get from it, and how the changes are found:

```rust
use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use bitcoin2050_block_files::{
    BlockDirectory, BlockFileNumber, BlockHash, IndexedBlock, NetworkMagic, NodeChain,
    order_by_header_links,
};
```

```rust
/// What became of a block. Written as a line, `+ 121 5689…`, and read back from it: keep the last one that you treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct News {
    pub change: Change,
    pub height: usize,
    pub block_hash: BlockHash,
}
```

```rust
/// What changed since the last call: first the blocks that went, the last one first, then those that came.
pub fn news(&mut self) -> Result<Vec<News>, Box<dyn Error>> {
    let has_new_blocks = self.read_new_files()?;
    if !has_new_blocks && !std::mem::take(&mut self.starts_late) {
        return Ok(Vec::new());
    }
    let chain = self.chain()?;
    let pairs = self.said.iter().zip(&chain);
    let common = pairs.take_while(|(before, now)| before == now).count();
    let went = self.said.iter().copied().enumerate().skip(common).rev();
    let came = chain.iter().copied().enumerate().skip(common);
    let news = went
        .map(|(height, block_hash)| News { change: Change::Went, height, block_hash })
        .chain(came.map(|(height, block_hash)| News {
            change: Change::Came,
            height,
            block_hash,
        }))
        .collect();
    self.said = chain;
    Ok(news)
}
```

At the top of your `main.rs`:

```rust,ignore
mod follower;

use std::path::Path;
use std::thread;
use std::time::Duration;

use bitcoin2050_block_files::NetworkMagic;

use follower::{Change, Follower, News};

const PAUSE: Duration = Duration::from_millis(500);
```

**3. Call it** in a loop. Only the last file is read again each time, and nothing more is done as long as it has no new block. Here a block is told once two others are on top of it:

```rust,ignore
let (blocks, last) = (Path::new("/home/ana/.bitcoin/blocks"), Path::new("last.news"));
let mut follower = Follower::open(blocks, NetworkMagic::MAINNET, 2, News::read(last)?)?;
if let Some(place) = follower.place() {
    place.write(last)?;
}
loop {
    for news in follower.news()? {
        match news.change {
            Change::Came => println!("block {} came: {}", news.height, news.block_hash),
            Change::Went => println!("block {} counts no more", news.height),
            Change::Start => {} // nothing changed yet
        }
        news.write(last)?;
    }
    thread::sleep(PAUSE);
}
```

`last.news` says where you are, for the next start. A cut of power leaves this line or the one before, and a file that the disk has changed is told. Keep this line with your work, in the same transaction, when your work is in a database. `follower.place()` is `None` as long as the node has no block. The whole program is in [main.rs](follow-node/main.rs).

### Good to know

- **Wait for a block on top, or several, when money depends on it.** The files hold every block that came with its proof of work, even one that the node then refused because it breaks a rule. No miner builds on such a block, so with `1` it is never said.
- Two miners find a block at the same time, and both branches are as long. The program stays on the one that was there first until the other has more, as the node does: nothing is taken back too soon.
- The node lost its power, and starts again a few blocks earlier than before? It takes the same blocks once more. They never left its files, so the program says nothing.
- The program reads the files as a user who may read them. Give it a group that reads the folder `blocks`, and nothing else of the node.
- It keeps the header of every block: some 600 MB of memory for a million of them.

## Save the blocks of a damaged disk

![The disk of a node fails after five years; every good block is copied to a new one, and the damaged one is named.](rescue-blocks/cover.svg)

**The situation.** After five years, the disk of your node fails. The node reads one bad block, stops, and wants to download everything again: 700 GB, which is six days on a line of 10 Mb/s. Yet nearly all of it is still good. This program copies each good block in a new folder, and names each one that is lost. A new node then copies them from there, and asks the network for the rest.

![The good blocks of a damaged disk are copied in a new folder; each damage is named.](rescue-blocks/drawing.svg)

### Try it

Make a copy of the sample, and scratch it:

```sh
mkdir failing
cp sample/blocks/* failing
printf 'a scratch on the disk' | dd of=failing/blk00000.dat bs=1 seek=20000 conv=notrunc
rescue-blocks failing regtest rescued
```

Each damage has its line, with the file and the bytes, then each hole that it leaves in the chain:

```text
blk00000.dat, from byte 19857 to byte 20125: block 1697c542a4d390707e029de1a02c4baf3dffdbf23282081584f68f5813486d96: its transactions are damaged
a hole in the chain: 1697c542a4d390707e029de1a02c4baf3dffdbf23282081584f68f5813486d96 is missing, just before 6ad89f0fd0f9fea6c91b1823417b01931a01c32a4161138afe89c070ff23ee3a
saved: 123 blocks, damaged places: 1, holes in the chain: 1
rescue-blocks: some blocks are lost: the lines above say where, and which ones
```

On a sound disk, it says so:

```sh
rescue-blocks sample/blocks regtest all-of-them
```

```text
saved: 124 blocks, damaged places: 0, holes in the chain: 0
```

### On your node

**1. Stop the node,** and copy the failing disk first if you can, with a program made for that, such as `ddrescue`. Work on the copy.

**2. Save the blocks** on a disk that has the room for them all:

```sh
rescue-blocks /mnt/old/.bitcoin/blocks mainnet /mnt/new/rescued
```

**3. No hole in the chain?** Move the old folder `blocks` away, put the new one in its place under that name, and start the node once with `-reindex`. It reads all the files again, checks each block, and downloads what came after the last one.

**4. A hole in the chain?** Do not use `-reindex` then: the node would leave out every block after the first hole, and download them all. Give the saved blocks to a new node, that has the headers of the whole chain first. It copies them, so there must be room for them twice.

Start the new node in an empty folder, with `-datadir=/mnt/new/node`, and ask it `getblockchaininfo` from time to time. Once its `headers` is the height of the last block of the network, which any site that shows blocks gives, stop it. This script, [give-back.sh](rescue-blocks/give-back.sh), then gives it the saved blocks. Change the four places: that of the saved blocks, that of the new node, that of its program, and the network, `main` for the real one. Then start it with `sh give-back.sh`:

```sh
#!/bin/sh
# Gives the saved blocks to the new node, which copies them. Nothing is removed: do it yourself, once the node is at the last block of the network.
saved=/mnt/new/rescued
node=/mnt/new/node
program=/usr/local/bin/my-node
chain=main

if ! [ -e "$saved/blk00000.dat" ]; then
    echo "$saved: no saved blocks are there"
    exit 1
fi
# When the names of the files do not fit in one command, `xargs` starts the node again with the others: so the node stays in front, whatever its `bitcoin.conf` says.
printf -- '-loadblock=%s\0' "$saved"/blk*.dat |
    xargs -0 "$program" -datadir="$node" -chain="$chain" -networkactive=0 -listen=0 -daemon=0 -daemonwait=0 -stopafterblockimport
```

The node ends by itself once it has read every file. You may stop it at any moment, and so may a cut of power: start the script again.

**5. Start the new node as usual.** It asks the network for the blocks that it does not have. Once it is at the last block of the network, and not before, remove `/mnt/new/rescued` yourself: until then, these files may be the only copy of your blocks. Your wallets are in the old folder, beside `blocks`: copy them too.

### In your project

**In one command:** [`cookbook add rescue-blocks`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-files bitcoin2050-consensus bitcoin2050-primitives
```

The second one is under the GNU AGPL, version 3 or later, and the two others under the Apache License: a program that you give to others with it comes with its source.

**2. Copy [rescue.rs](rescue-blocks/rescue.rs) in your folder `src`.** Here is what makes a block a sound one:

```rust
use bitcoin2050_block_files::{
    BlockDirectory, BlockFileNumber, BlockHash, FileEnd, FileScanOutcome, NetworkMagic,
    RECORD_HEADER_SIZE_BYTES, encode_record,
};
use bitcoin2050_consensus::{Network, NetworkParameters, check_proof_of_work, derive_target};
use bitcoin2050_primitives::{BlockHeader, BlockIntegrity, BlockView, ByteReader};
```

```rust
/// The block announced at `start`. What announces it, four bytes and a size, is not trusted: a whole block says where it ends, and
/// is saved even when these eight bytes are damaged.
fn block_at(&self, start: usize) -> Result<SoundBlock<'bytes>, String> {
    let nothing = if self.is_announced_at(start) {
        "a block whose header is damaged"
    } else {
        "nothing that can be read"
    };
    let bytes = self.bytes.get(start + RECORD_HEADER_SIZE_BYTES..).ok_or(nothing)?;
    let header = bytes.get(..HEADER_BYTES).map(BlockHeader::decode_exact).ok_or(nothing)?;
    let header = header.map_err(|_| nothing)?;
    // A header with one bit changed has another hash, which is not below the target. On `regtest` alone, one hash out of two is.
    check_proof_of_work(&header, NetworkParameters::for_network(self.network))
        .map_err(|_| nothing)?;

    let damaged = |part| format!("block {}: its {part} are damaged", header.block_hash());
    let mut reader = ByteReader::new(bytes);
    let block = BlockView::decode(&mut reader).map_err(|_| damaged("transactions"))?;
    let has_its_signatures = match block.integrity() {
        BlockIntegrity::Whole => true,
        BlockIntegrity::WithoutItsWitnesses => false,
        BlockIntegrity::OtherTransactions => return Err(damaged("transactions")),
        BlockIntegrity::OtherWitnesses => return Err(damaged("signatures")),
    };
    let bytes = bytes.get(..reader.consumed_bytes()).ok_or(nothing)?;
    let size = self.bytes.get(start + 4..start + RECORD_HEADER_SIZE_BYTES);
    let is_its_size =
        u32::try_from(bytes.len()).is_ok_and(|length| size == Some(&length.to_le_bytes()[..]));
    let is_well_announced = self.is_announced_at(start) && is_its_size;
    Ok(SoundBlock { start, header, is_well_announced, has_its_signatures, bytes })
}
```

At the top of your `main.rs`:

```rust,ignore
mod rescue;

use std::path::Path;

use bitcoin2050_block_files::{BlockDirectory, NetworkMagic};
use bitcoin2050_consensus::Network;

use rescue::rescue;
```

**3. Call it.** The new folder gets the good blocks, and nothing is written in the damaged one:

```rust,ignore
let damaged = Path::new("/media/old-disk/blocks");
let directory = BlockDirectory::open(damaged, NetworkMagic::MAINNET)?;
let outcome = rescue(&directory, Network::Mainnet, Path::new("saved"), |line| println!("{line}"))?;
println!("{} blocks saved, {} holes in the chain", outcome.saved, outcome.holes);
```

The whole program is in [main.rs](rescue-blocks/main.rs).

### Good to know

- A block is saved when its header has its proof of work, and when its transactions and its signatures are those that it says. The header has one hash for all the transactions, the Merkle root, and since 2017 this hash leaves the signatures out: whoever compares it alone lets a damaged one through.
- The place after a damaged block is found by its content, and not by the size that the damaged one gives. When the eight bytes before a block are bad, the block itself is saved, and the program names these eight bytes: such a disk is not sound.
- On `regtest`, one header out of two that change passes for a good one, since nearly any hash is below its target. The block after it gives the true hash: when one byte put back gives this hash, the block is saved as it was, and its place is named. On the networks where people mine, no changed header passes.
- Where the disk cannot read, 4,096 bytes are skipped at a time, and the rest of the file is read.
- The old folder is only read. The new one has its name once all is written. If it stops before, remove `rescued.unfinished` and start again.
- The program ends with an error when something is lost, so that a script knows it.
- A few blocks from before segwit, which began in August 2017, announce signatures and hold none. Nothing is wrong with them: they are saved, and named.
