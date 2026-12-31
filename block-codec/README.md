# Keep Bitcoin blocks in a third less room: four programs with block-codec

A block hardly gets smaller in a `zip`: most of it is hashes and signatures, which look like noise. [`bitcoin2050-block-codec`](https://github.com/bitcoin-2050/block-codec) knows what a block is made of. It takes out what repeats around them, and gives the block back to the last byte: the same hash, the same signatures.

For an explorer, an indexer, a researcher or an archive: whoever keeps many blocks outside of a node.

**Its speed**: against zstd alone, on two blocks of the main network, the crate takes 1.05× to 1.11× less room.

| | 64-bit ARM | x86-64 |
| --- | --- | --- |
| store a block | 1.4× to 1.6× faster | 1.10× to 1.5× faster |
| open it | 1.18× to 1.6× faster | from 1.4× faster to 1.15× slower |

Where it opens a block slower than zstd, it has hashes to compute again, that zstd has to store: the processor of this measure has no instructions for SHA-256. For the same reason, where most payments of a block spend the one just before, zstd opens it 1.02× to 4.9× faster, and leaves it 1.1× to 2.2× larger. [All the measures of the crate](https://github.com/bitcoin-2050/block-codec).

**Against a quantum computer**: a block is public, and it is named by its SHA-256: as far as is known, such a computer would only try faster, and still need far too many tries to make another one with the same name. It would forge the signatures of payments, that rest on a curve: here they are kept, not judged. The calls of [send-blocks](#copy-blocks-to-another-computer) take their secret from ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519, and are signed with SHRINCS (BIP 363, still a draft).

## Before you start

**You want one of them alone?** [`cookbook take one-file`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute at most:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-block-codec
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name: `one-file`, `block-archive`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, whose folder `sample` has 123 blocks to try, and what the programs write there stays out of git.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

**To take one by hand**, copy the files that it names in the folder `src` of your project, and name each at the top of your `main.rs`: `mod archive;` for `archive.rs`. Four of them come back in several recipes. [whole_block.rs](shared/whole_block.rs) checks a block to the last signature. The three others are in the folder `zstd/shared` of the cookbook, and not in `block-codec`: [new_file.rs](../zstd/shared/new_file.rs) gives a file its name only once it is whole on the disk, [command.rs](../zstd/shared/command.rs) prints, and [recent.rs](../zstd/shared/recent.rs) knows what was asked for last.

## What do you have?

| You have | Take |
| --- | --- |
| many blocks, and one of them to find now and then | [one-file](#keep-all-your-blocks-in-one-file) |
| blocks to put away for years | [block-archive](#make-a-folder-of-blocks-smaller-and-give-them-back) |
| blocks to copy to another computer, over a slow line | [send-blocks](#copy-blocks-to-another-computer) |
| an explorer that opens the same blocks all day | [blocks-in-memory](#hold-more-blocks-in-the-same-memory) |

How much smaller depends on the blocks: an address or a key that comes back is what goes away. All of these are blocks of the main network, but the last one:

| | `one-file`, `send-blocks`, `blocks-in-memory` | `block-archive` |
| --- | ---: | ---: |
| 374 blocks in a row, from 980,840 on, in 2026: 632 MB | **35 %** smaller | **37 %** |
| 369 blocks in a row, from 606,805 on, in 2019: 347 MB | **25 %** | **26 %** |
| a block where every address and every key is new | **17 %** | **19 %** |

One block alone may lose 4 % or 83 %. `block-archive` takes three to six times longer to open a block. Those of the sample are nearly empty, and leave little to gain.

Your own blocks? A node gives one in hexadecimal with `getblock <hash> 0`. Put them in a file, one a line: three of the four programs read such a list.

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| put 50,000 small blocks in one archive, each checked to its last signature | 1.14 s | 2.89 s |
| read them all again, and check them | 0.29 s | 1.21 s |

Each time is the middle one of five. For those of your computer: `python3 speed.py block-codec`. It builds what it needs.

## Keep all your blocks in one file

![Two years of Bitcoin blocks fit on a portable disk that was too small for them, in one file where each is found.](one-file/cover.svg)

**The situation.** You study two years of blocks, 100,000 of them, 160 GB, on a portable disk that has 128. As files they are slow to copy and easy to lose, and one of them was damaged last winter without anybody seeing it, until a program stopped on it at the end of a night of work. In one archive they take about 105 GB, each is found by its hash, and one command says whether they are all still good.

![Blocks go in one archive, each checked first, and any of them comes back by its hash.](one-file/drawing.svg)

### Try it

Add the blocks of a list, look at what is there, and take the last one out:

```sh
one-file add sample.archive sample/blocks.hex
one-file list sample.archive
one-file take sample.archive 5611dd35aad5e6bb5dbb83e3f23057a77020c59ca068250c13b6ac982564632a last.raw
```

```text
123 blocks, 33600 bytes
0f9188f13cb7b2c71f2a335e3a4fc328bf5beb436012afca590b1a11466e2206 takes 240 bytes
…
5611dd35aad5e6bb5dbb83e3f23057a77020c59ca068250c13b6ac982564632a takes 212 bytes
```

The first line is what `add` says, and the others what `list` does: the room of each block in the archive. `last.raw` has its 260 bytes.

Now be the disk that fails: change one byte in the middle, and look:

```sh
printf 'X' | dd of=sample.archive bs=1 seek=5000 conv=notrunc
one-file check sample.archive
one-file repair sample.archive sample/blocks.hex
one-file check sample.archive
```

`check` names the block, and says `123 blocks, 122 good`. `repair` answers `put back: 1 block`, from the list, and the last line says `123 blocks, 123 good`.

With `seek=4870`, the disk fails in the heading of a block, and that block cannot be found any more. `repair` brings it back too. When a heading is gone, nobody knows any more which block stood there, so `repair` ends with two numbers: `the archive has 123 blocks now, and had 123`.

### In your project

**In one command:** [`cookbook add one-file`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-codec bitcoin2050-primitives
```

**2. Copy [archive.rs](one-file/archive.rs), [whole_block.rs](shared/whole_block.rs), [new_file.rs](../zstd/shared/new_file.rs), [command.rs](../zstd/shared/command.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`**, and [block_lists.rs](shared/block_lists.rs) to read a list of blocks. An archive is opened years later, when no other copy is left. So a block is checked before it goes in, to the last signature. Its hash is that of its first 80 bytes: the right hash says nothing yet of what follows them.

```rust
match block.integrity() {
    // The second: a few blocks from before segwit, which announce signatures and never had them.
    BlockIntegrity::Whole | BlockIntegrity::WithoutItsWitnesses => {
        Ok(block.header.block_hash())
    }
    BlockIntegrity::OtherTransactions => Err("a transaction of this block is damaged".into()),
    BlockIntegrity::OtherWitnesses => Err("a signature of this block is damaged".into()),
}
```

Then it is packed, and written behind a heading that says its hash and its length, with a checksum of its own:

```rust
let compression = BlockCompression::Zstd(CompressionLevel::DEFAULT);
let record = store_block(block, BlockLayout::PackedWhenSmaller, compression)?.record;
let heading = heading_of(&hash, u32::try_from(record.len())?);
self.file.seek(SeekFrom::Start(self.end))?;
self.file.write_all(&[heading.as_slice(), &record].concat())?;
```

At the top of your `main.rs`:

```rust,ignore
mod archive;
mod block_lists;
mod command;
mod held_file;
mod new_file;
mod whole_block;

use std::path::Path;

use archive::Archive;
use block_lists::for_each_block;
```

**3. Open the archive once**, and keep it. This adds the blocks of a file, one in hexadecimal on each line:

```rust,ignore
let mut archive = Archive::open_to_add(Path::new("blocks.archive"))?;
let added = for_each_block(Path::new("blocks.hex"), |_, block| archive.add(block));
let bytes = archive.save()?; // those before a wrong line are kept: they are good
added?;
println!("{bytes} bytes");
```

And this takes one out. `hash` is a `String`:

```rust,ignore
let block = Archive::open(Path::new("blocks.archive"))?.take(&hash.parse()?)?;
```

The whole program is in [main.rs](one-file/main.rs).

**4. Check it from time to time**, while another copy still exists. Put the program where `cron` finds it:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-block-codec --bin one-file
sudo cp ~/.cargo/bin/one-file /usr/local/bin/
```

Then, with `crontab -e`, the first of each month:

```text
0 5 1 * * /usr/local/bin/one-file check /mnt/disk/blocks.archive || echo "blocks are damaged" | mail -s archive me@my-site.example
```

### Good to know

- A block already there is left out, so you can add the same list again, with its new lines at the end.
- If the power goes off during an `add`, the blocks before are safe. The next `add` puts the half of a block in a file beside, `sample.archive.cut`, and goes on.
- When the disk damages a heading, the archive goes on from the next one: that block is lost, and no other. `list` and `check` say where.
- The archive ends with the number of its blocks. A copy that stopped half way, on a full disk for example, has lost this end: `check` and `list` say so, even when all the blocks that are left are good.
- No other copy of the blocks? `one-file repair blocks.archive`, without a list, still brings back a block whose heading alone was damaged.
- A block that was repaired is written at the end, and the damaged one stays in its place, passed over: a repair needs the room of the blocks that it brings back.
- Several programs may read at the same time, while one adds. A second one that wants to add waits for its turn: that is what the empty file `sample.archive.lock` is for.
- One block is enough for a proof of date. A payment can carry the hash of a document, a contract or the seal of a journal: whoever has the block of this payment shows that the document was there before it, which no signature says. Keep the block here, and [check-headers](../consensus/README.md#check-a-chain-of-headers-and-choose-between-several) says whether it is one of the real chain.

## Make a folder of blocks smaller, and give them back

![A university packs its Bitcoin blocks for years in a third less room, and hears at once of a file that went bad.](block-archive/cover.svg)

**The situation.** A university keeps the blocks of each year, one file each, for whoever writes a thesis in ten years. Nobody opens them for months, and each gigabyte is paid each year. What counts is the size, and that the same files come back, to the last byte.

![A folder of blocks is packed for years, and gives the same files back.](block-archive/drawing.svg)

### Try it

It takes a folder where each block is a file of raw bytes, whose name ends in `.raw`. [send-blocks](#copy-blocks-to-another-computer) writes such a folder, and so does one line of your terminal:

```sh
mkdir -p blocks && sed -n 114p sample/blocks.hex | xxd -r -p > blocks/113.raw
```

```sh
block-archive pack blocks
```

```text
blocks/113.raw: 1066 -> 821 bytes
total: 1066 -> 821 bytes
saved: 245 bytes, 23.0 %
```

`block-archive unpack blocks` gives the files back.

### In your project

**In one command:** [`cookbook add block-archive`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** Here `block-codec` only takes out what repeats, and [`zstd`](../zstd/README.md) at a high level does the rest:

```sh
cargo add bitcoin2050-block-codec bitcoin2050-primitives bitcoin2050-zstd
```

**2. Copy [pack.rs](block-archive/pack.rs), [whole_block.rs](shared/whole_block.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The two directions take a few lines, and each checks the block to the last signature: the day when you pack it is the last one when another copy is easy to find.

```rust
pub fn pack(block: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    hash_of_whole(block)?;
    let options = EncoderOptions::new(CompressionLevel::new(ARCHIVE_LEVEL)?);
    Ok(compress(&encode_block(block)?, &options))
}

pub fn unpack(record: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let limits = DecoderLimits::for_output(MAX_PACKED_SIZE_BYTES as u64);
    let packed = decompress(record, &limits, None)?;
    let block = decode_block(&packed)?;
    hash_of_whole(&block)?;
    Ok(block)
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod new_file;
mod pack;
mod whole_block;

use std::path::Path;

use new_file::hold;
use pack::{files_ending_in, pack, replace, unpack};
```

**3. Call it.** Hold the folder first: a program that unpacks while another one packs would remove what the other has just made. Then `replace` does it for one file, and removes the original only once its packed copy was read again, opened and compared:

```rust,ignore
let folder = Path::new("blocks");
let _alone = hold(&folder.join(".lock"))?;
for source in files_ending_in(folder, "raw")? {
    let (before, after) = replace(&source, "packed", pack, |block, record| Ok(unpack(record)? == block))?;
    println!("{}: {before} bytes, {after} now", source.display());
}
```

And to have the blocks again:

```rust,ignore
for source in files_ending_in(folder, "packed")? {
    replace(&source, "raw", unpack, |record, block| Ok(unpack(record)? == block))?;
}
```

The whole program is in [main.rs](block-archive/main.rs).

### Good to know

- A bad file, cut or with one bit changed, in a signature too, is named and stays as it is: look for another copy now. The others are packed all the same, and the command fails at the end so that your script knows it.
- An archive opens with any later version of these crates, even one that packs in another way.
- One file at a time: a disk that is nearly full needs room for one block. The power went off, or you stopped it? Give the same command again: it goes on, and finishes the block where it was.
- Two programs do not work in one folder at the same time: the second one says so, and stops. That is what the empty file `.lock` in the folder is for.
- You take another compressor than zstd? Take one that writes a checksum: this form has none of its own, and one byte changed in a signature would give another block.
- One big file rather than thousands? See [one-file](#keep-all-your-blocks-in-one-file).
- You keep every block since the first one? Then an input can say "transaction 812 of the block 140 below" in place of 32 bytes: the module `positions` of the crate does it, with a table of all the transactions. For a part of the chain, this table takes more than it saves.

## Copy blocks to another computer

![Bitcoin blocks go to a second computer in six hours instead of nine, and a false one sent on the way is refused.](send-blocks/cover.svg)

**The situation.** You open a second explorer, in another town. It needs the blocks of the first one, 160 GB, and the line of the office carries 5 MB a second: nine hours. It drops twice in the night. A third smaller, the copy takes six hours, and goes on where it stopped. And both computers are on the Internet, where anybody may knock at the door, or stand on the way and send a false block.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM and X25519, or take the secrets from one of the two computers during the call. The blocks are public: what the call hides is who copies which ones.

![Blocks go from one computer to another, encrypted and a third smaller; each is checked when it arrives, and a stranger gets none.](send-blocks/drawing.svg)

### Try it

Both computers in one program, and somebody on the way who tries everything:

```sh
send-blocks attacks sample/blocks.hex
```

```text
the copy:                   0 blocks here already, 123 came
the same one again:         123 blocks here already, 0 came
somebody changes one bit:   the call ends, without a block
they stand in the middle:   another key answers, or a program of another name, or somebody stands in the middle
they call with their key:   the other end does not let us in: is our public key in its list, and are the two clocks right?
```

### On your two computers

**1. Make two keys on each**, once. The secret one never leaves the computer where it was made:

```sh
send-blocks new-keys home
```

```sh
send-blocks new-keys explorer
```

**2. Give each the public key of the other.** On the computer that has the blocks, those of all who may copy go in a folder:

```sh
mkdir -p people && cp explorer.public people
```

A key that came by mail may have been changed on the way: each program prints some digits of it. Read them to each other by telephone.

**3. On the computer that has the blocks**, at an address that the other one reaches. Here, to try, the same computer:

```sh
send-blocks serve 127.0.0.1:7200 home.secret people sample/blocks.hex
```

With a real one, `0.0.0.0:7200`, and open the port 7200 in its firewall.

**4. On the other one:**

```sh
send-blocks fetch 127.0.0.1:7200 explorer.secret home.public copied
```

It answers `0 blocks here already, 123 came: 34634 bytes sent as 28136`. If the line drops, start it again: it asks for what is missing, from the middle of a block if it stopped there.

**5. Now and then, read the copies again**: `send-blocks check copied` says `123 blocks, 123 good`. A block that the disk has damaged takes another name, and the next `fetch` brings it again. `fetch` alone looks at the names, and not at 160 GB of blocks. New blocks at the end of the list are given from the next call on: `serve` goes on.

### In your project

**In one command:** [`cookbook add send-blocks`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-codec bitcoin2050-primitives
cargo add bitcoin2050-private-line --features fast-signatures
```

**2. Copy the files in the folder `src` of each side**, as steps 3 and 4 say. The call is that of the crate `private-line`. Nothing that the other side says is believed, except the hashes.

Whoever receives looks at each block before it goes on the disk, in [copy.rs](send-blocks/copy.rs):

```rust
/// The block must be the one that its hash names, to the last signature.
pub fn checked_block(record: &[u8], wanted: &BlockHash) -> Result<Vec<u8>, Box<dyn Error>> {
    if record.is_empty() {
        return Err("the other side cannot read this block".into());
    }
    let block = read_stored_block(record)?;
    if hash_of_whole(&block)? != *wanted {
        return Err("another block came in its place".into());
    }
    Ok(block)
}
```

**3. Give them**, on the side that has the blocks. Copy [served.rs](send-blocks/served.rs), [whole_block.rs](shared/whole_block.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs).

At the top of the `main.rs` of the giver:

```rust,ignore
mod held_file;
mod new_file;
mod served;
mod whole_block;

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use bitcoin2050_private_line::{Door, OwnKey, PeopleInFolder, serve};

use served::{Blocks, PURPOSE};
```

`friends` is the folder of the keys of those who may ask, and `blocks.hex` has a block on each line:

```rust,ignore
let blocks = Blocks::open(Path::new("blocks.hex"))?;
let people = PeopleInFolder::new(Path::new("friends"))?;
let door = Door::new(PURPOSE, OwnKey::from_file("giver.secret")?, people)?;
let listener = TcpListener::bind("0.0.0.0:7600")?;
serve(&listener, &Arc::new(door), move |caller, peer| {
    match peer.and_then(|peer| blocks.give_to(peer)) {
        Ok(count) => println!("{caller} took {count} blocks"),
        Err(error) => println!("{caller}: {error}"),
    }
})?;
```

**4. Take them**, on the side that wants the blocks. Copy [copy.rs](send-blocks/copy.rs), [served.rs](send-blocks/served.rs), [whole_block.rs](shared/whole_block.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs).

At the top of the `main.rs` of the taker:

```rust,ignore
mod copy;
mod held_file;
mod new_file;
mod served;
mod whole_block;

use std::path::Path;

use bitcoin2050_private_line::{Caller, OwnKey, read_person};

use copy::copy_missing;
use served::PURPOSE;
```

```rust,ignore
let caller = Caller::new(PURPOSE, OwnKey::from_file("taker.secret")?);
let giver = read_person(Path::new("giver.public"))?;
let copied = copy_missing(caller.call("203.0.113.7:7600", &giver)?, Path::new("my-blocks"))?;
println!("{} came, {} were here", copied.came, copied.already_here);
for refused in &copied.refused {
    println!("{refused}");
}
```

Both are in [main.rs](send-blocks/main.rs).

### Good to know

- Made to resist quantum computers: the secret of each call comes out of ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519, and the signatures are those of SHRINCS. See [what such a computer would see](../private-line/README.md#what-a-quantum-computer-would-see).
- **On the computer that calls**, that of the explorer, beside `explorer.secret`, comes `explorer.day-….secret`: the keys that a program signs once or twice a day, in a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and in five to seven times as long without it. Keep both files out of your copies. The one that waits for the calls has `home.secret` alone.
- The hashes come from the other computer. You do not trust the one who sends? Get the list from a node of yours, and keep only those.
- To close the door to somebody, remove their file from `people`: their next call is refused. The secret key of a computer was stolen? Do the same, make new ones there, and put the new public one in its place.
- A block that the other side cannot read, or that is not what its hash says, is named. The others come all the same, and the next `fetch` asks for it again.
- Sixteen blocks are asked for at once: one by one, a far line would mostly be waiting.
- A copy still runs, and another one starts in the same folder? The second one says `copied/.lock: another program is at work here`, and stops. The first one goes on.

## Hold more blocks in the same memory

![An explorer keeps its last thousand Bitcoin blocks packed in memory, and opens each one thirty times faster than from the disk.](blocks-in-memory/cover.svg)

**The situation.** Your explorer shows blocks, and the last thousand are asked for all day long. Read from the disk, each takes ten milliseconds, and the disk is the first to be late when a newspaper gives your address. Kept in memory as they are, they take 1.5 GB; packed, about 1. Opening one takes a third of a millisecond.

![An explorer keeps its last blocks packed in memory, and opens one in a third of a millisecond.](blocks-in-memory/drawing.svg)

### Try it

```sh
blocks-in-memory sample/blocks.hex
```

```text
123 blocks, 34634 bytes
held in memory: 123, in 28136 bytes
34634 bytes read back
```

### In your project

**In one command:** [`cookbook add blocks-in-memory`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-block-codec bitcoin2050-primitives
```

**2. Copy [cache.rs](blocks-in-memory/cache.rs) and [recent.rs](../zstd/shared/recent.rs) in your folder `src`.** The first one packs, the second one knows who leaves:

```rust
/// When there is no room left, the block that nobody asked for in the longest time leaves.
pub fn put(&mut self, hash: BlockHash, block: &[u8]) -> Result<(), RecordError> {
    let compression = BlockCompression::Zstd(CompressionLevel::DEFAULT);
    let record = store_block(block, BlockLayout::PackedWhenSmaller, compression)?.record;
    self.records.put(hash, HASH_BYTES, record);
    Ok(())
}

/// The block, or `None` when it has left or was never there: fetch it then, and put it back.
pub fn get(&mut self, hash: &BlockHash) -> Option<Vec<u8>> {
    let block = read_stored_block(self.records.get(hash)?);
    if block.is_err() {
        self.records.remove(hash); // the memory of the machine has failed: another copy will do
    }
    block.ok()
}
```

At the top of your `main.rs`:

```rust,ignore
mod cache;
mod recent;

use bitcoin2050_primitives::BlockHeader;

use cache::BlockCache;
```

**3. Make one when your program starts**, with the room that you give it, in bytes. `block` is a `Vec<u8>`, that your node gave:

```rust,ignore
let mut cache = BlockCache::with_room_for(256 * 1024 * 1024);
let header = BlockHeader::decode_exact(block.get(..80).ok_or("too short for a block")?)?;
let hash = header.block_hash();
cache.put(hash, &block)?;
if let Some(block) = cache.get(&hash) {
    println!("{} bytes, without asking the node", block.len());
}
```

The whole program is in [main.rs](blocks-in-memory/main.rs).

### Good to know

- `get` gives `None` for a block that has left. Fetch it from where you keep them all, [one-file](#keep-all-your-blocks-in-one-file) for instance, and `put` it back.
- The cache never takes more than the room that you give it, its tables included. It is as fast with a hundred thousand blocks as with ten.
- A record has a checksum: what comes back is the block, or nothing.
- One for each thread, or one behind a `Mutex`.
