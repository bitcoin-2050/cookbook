# Check every block yourself: six programs with validation

A node tells you what is true. These programs check it, beside the node, from its own files: every signature, every amount, every rule since the first block of 2009, on all the processors of your machine.

Behind them is the crate [`bitcoin2050-validation`](https://github.com/bitcoin-2050/validation). It gives the verdict of the network on a block or on a whole chain, and the coins that are left.

**Its speed**: on ARM, with all the cores, a full block is checked in 45.9 ms, its signatures included, where the C++ library that nodes run takes 168 ms. A chain of 50,000 small blocks takes half a second. [All the measures](#how-fast), and [those of the crate](https://github.com/bitcoin-2050/validation).

**Against a quantum computer**: the payments of Bitcoin are signed on a curve, secp256k1, and such a computer would forge them. The network asks for these signatures, and no program can ask for others. What would still hold is the order of the blocks: it rests on SHA-256 and on the work that was spent. To sign what is yours for long, take [`shrincs`](../shrincs/README.md).

## Before you start

**You want one of them alone?** [`cookbook take validate-node-files`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. The crate has a small part in C, so a C compiler has to be there: `sudo apt install build-essential` on Debian or Ubuntu, `xcode-select --install` on a Mac, the Build Tools of Visual Studio on Windows.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-validation
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `validate-each-night`, `compare-backup`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook. Its folder `sample/blocks` has the files of a node on `regtest`, a network for tests, with 122 blocks. For your own node, give its folder `blocks`, and say `mainnet` in place of `regtest`.

**The files of your node** are in its folder `blocks`: `~/.bitcoin/blocks` on Linux, `~/Library/Application Support/Bitcoin/blocks` on a Mac, with the name of the network in between for a test one. These programs only read them, and the node can stay on. It must keep all its blocks: with `prune`, the first ones are gone, and nothing can be checked without them. The node of Bitcoin 2050 packs its blocks in files of its own, which these programs do not read.

These programs are under the Apache License 2.0. The crate is under the GNU AGPL: if you give others a program built with it, or let them use it over a network, you owe them its source.

## What do you have?

| You have | Take |
| --- | --- |
| a node, and a doubt about its disk | [validate-node-files](#check-the-chain-that-a-node-keeps-on-its-disk) |
| a node that runs all year | [validate-each-night](#check-the-new-blocks-every-night) |
| a backup of a node | [compare-backup](#know-whether-a-backup-is-good) |
| a node that you do not want to trust | [second-opinion](#have-a-second-opinion-on-each-block) |
| a block that you built, or that was refused | [check-candidate](#check-a-block-before-you-send-it) |
| a file of blocks that somebody gave you | [validate-blocks](#check-a-chain-that-somebody-gives-you) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| check a chain of 50,000 blocks of five transactions, every rule and every script | 0.47 s | 0.63 s |
| the same for 10,000 blocks, beside a node that reads its files again | 0.10 s | 0.11 s |

Each time is the middle one of five. For those of your computer: `python3 speed.py validation`. It builds what it needs.

## Check the chain that a node keeps on its disk

![After a power cut, every block that a node keeps is checked again from the first one, and a single lost bit is named.](validate-node-files/cover.svg)

**The situation.** The power went out, and the disk of your test node now makes a strange noise. The node starts, and says nothing. Before you go on with it, or buy the machine that somebody sells you with its chain already on it, you want to know that every block is there, and is right.

![Every block that a node keeps is checked again, from the first one.](validate-node-files/drawing.svg)

### Try it

Give the folder `blocks` of the node, and its network, `testnet4`, `signet` or `regtest`:

```sh
validate-node-files sample/blocks regtest
```

```text
valid up to block 122, 5611dd35aad5e6bb5dbb83e3f23057a77020c59ca068250c13b6ac982564632a
126 coins unspent
```

Compare the height with that of your node, `getblockcount`, and the name with `getbestblockhash`. A bad block stops the program, with its height, its name and the rule that it breaks:

```text
invalid block 643fcf55…c0a1eb at height 113: the Merkle root is not that of the transactions (bad-txnmrklroot)
```

This one was changed on the disk by a single bit. A bit in the header makes another block of it, and the program says what is wrong with that one: its work was not done, the blocks behind it follow nothing any more, or the place where the header stands:

```text
damaged file: blk00000.dat at byte 16641: the header of this block has changed since it was mined
```

A file whose end is damaged and a block that is missing are said too. So is a copy that stopped just between two blocks, and that looks like a shorter chain: the files `rev*.dat`, that the node writes beside, have the coins of the blocks that are gone.

```text
the files end at block 24, and the node had taken one more: their end is lost, or they were copied while the node was running
```

Without these files, nobody can tell: compare the height with that of the node. With the wrong network, or a folder copied without its `xor.dat`, the program asks about them. In each case it ends with 1.

### In your project

**In one command:** [`cookbook add validate-node-files`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-validation bitcoin2050-consensus bitcoin2050-block-files bitcoin2050-primitives
```

**2. Copy [whole_chain.rs](validate-node-files/whole_chain.rs), [branches.rs](shared/branches.rs) and [networks.rs](shared/networks.rs) in your folder `src`.** The first one imports:

```rust
use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::path::Path;

use bitcoin2050_block_files::{BlockDirectory, BlockReader, IndexedBlock, NetworkMagic};
use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_primitives::BlockIntegrity;
use bitcoin2050_validation::chain::{BatchLimits, ChainError, ChainTip, FeedError, InvalidBlock};
use bitcoin2050_validation::from_files::{
    BlockFilesError, ChainEnd, ChainPlan, FilesToValidate, ValidatedFiles, plan_chain,
    validate_block_files,
};
use bitcoin2050_validation::{PipelineOptions, ScriptVerifier};

use crate::branches::{
    best_without, cut_in_words, is_judged_after_writing, is_last_block_lost, is_next_block_lost,
    node_went_on_after,
};
```

and does the whole work in one function:

```rust
/// Checks every signature and every rule. The error says which block breaks which rule, or which file is damaged. What comes back is valid, and may not be
/// all that the node had: ask `trouble_of`.
pub fn validate(
    folder: &Path,
    (magic, parameters): (NetworkMagic, &'static ChainParameters),
) -> Result<WholeChain, String> {
    let directory = BlockDirectory::open(folder, magic).map_err(|error| error.to_string())?;
    if directory.file_numbers().is_empty() {
        return Err(format!("{} has no blk*.dat file", folder.display()));
    }
    let first = parameters.genesis_block_hash();
    let threads = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let mut end = ChainEnd::MostWork;
    let (mut refused, mut names) = (Vec::new(), HashSet::new());
    loop {
        let files = FilesToValidate { directory: &directory, parameters, end, batch_limits: BATCH };
        let options = PipelineOptions::with_threads(threads);
        let error = match validate_block_files(&files, &ScriptVerifier::new(), options) {
            Ok(validated) => {
                let last = validated.tip.block_hash;
                let is_next_block_lost =
                    is_next_block_lost(&last, folder, magic)? || is_last_block_lost(folder, magic)?;
                let mut damage_beside = None;
                if validated.off_chain_block_count > 0 {
                    let plan = plan_chain(&directory, first, end, threads);
                    let plan = plan.map_err(|error| error.to_string())?;
                    damage_beside = first_damaged(plan.off_chain_blocks(), &directory);
                }
                return Ok(WholeChain { validated, is_next_block_lost, damage_beside, refused });
            }
            Err(error) => error,
        };
        // A node writes a block, judges it, and never takes it out of its files. Its chain is then the best of the other branches.
        let plan = plan_chain(&directory, first, ChainEnd::MostWork, threads)
            .map_err(|error| error.to_string())?;
        let block = refused_by_the_node(&error, &directory, &plan).ok_or(error.to_string())?;
        names.insert(block.block_hash);
        refused.push(error.to_string());
        end = last_block(&best_without(&names, &plan).chain)?.into();
    }
}
```

`ChainEnd::MostWork` is the chain that a node follows: of all the branches in its files, the one that took the most work. `PipelineOptions` says how many threads check it, all those of the computer here.

At the top of your `main.rs`:

```rust,ignore
mod branches;
mod networks;
mod whole_chain;

use std::path::Path;

use networks::network_called;
use whole_chain::{trouble_of, validate};
```

**3. Call it**, as [main.rs](validate-node-files/main.rs) does:

```rust,ignore
let chain = validate(Path::new("sample/blocks"), network_called("regtest")?)?;
let (height, name) = (chain.validated.tip.height, chain.validated.tip.block_hash);
println!("valid up to block {height}, {name}");
for refused in &chain.refused {
    println!("the node also keeps a block that it must have refused: {refused}");
}
if let Some(trouble) = trouble_of(&chain) {
    return Err(trouble.into());
}
```

Keep the last lines: what `validate` gives back is valid, and a block that is missing in the middle, or the end of the files, is said by `trouble_of` alone.

`chain.validated.chain.set` has all the coins that are left: `for (place, coin) in set.coins()` goes through them, and each has `amount_sats`, `script_pubkey`, `height` and `is_coinbase`. How much do some addresses hold? Read each with `decode_destination`, from `bitcoin2050_primitives::address`, and add up the coins whose `script_pubkey` is the one that `Destination::script_pubkey()` gives.

### Good to know

- A node writes a block, judges its coins and its signatures, and keeps it even when it refuses it. The program says so, and follows the branch that the node took instead: your disk is good. The files `rev*.dat` of the node tell which blocks it took.
- Anybody can mine a block of `regtest`: half of all headers have enough work. A bit that is lost in the header of the very last block may make another block there, as good as the first one. Its name tells them apart, so compare it too.
- A block that lost, and that nobody needs, may be damaged too, in its header or behind it. It is said here, with the code 1, even when the chain is whole: a disk that lost this bit will lose others. [compare-backup](#know-whether-a-backup-is-good) and [second-opinion](#have-a-second-opinion-on-each-block) look at what the chain needs, and leave such a block alone, unless other blocks followed it: a branch of several blocks that lost, as test networks have, is still said when its header is damaged.
- The coins stay in memory, which fits a test network. Those of the main network do not: take the [next program](#check-the-new-blocks-every-night), whose first night checks the whole chain and keeps the coins on the disk.
- The clock of the machine must be right. A block that is more than two hours ahead of it is refused, `time-too-new`, as nodes do.

## Check the new blocks, every night

![Each night at four a second program checks the new blocks and a part of the old ones, and writes when something is wrong.](validate-each-night/cover.svg)

**The situation.** Your company has lived on one node for years. If its disk loses a bit, or if somebody changes a file on that machine, you would learn it from a customer. So every night, at four, another program checks the blocks that came since the night before, reads a part of the old ones again, and writes to you only when something is wrong.

**How it works.** The first night checks the whole chain, which takes hours on the main network. The coins that are left stay in a folder of its own. The next nights start from there. A bit that is lost later, in a block that was good, is found too: each night reads a thirtieth of the old blocks again, and compares each one with what its header says. In a month, the whole chain has been read.

![The first night checks the whole chain; the next ones only the new blocks, and you hear about the bad ones alone.](validate-each-night/drawing.svg)

### Try it

The chain of the sample has 122 blocks, and the program goes up to 116: the last six can still be replaced by those of another branch, so they wait for the next night. Two nights, one after the other:

```sh
validate-each-night sample/blocks regtest nights
validate-each-night sample/blocks regtest nights
```

```text
valid up to block 116, 116 new ones
valid up to block 116, 0 new ones
old blocks read again: 0 to 3
```

While it works, it says where it is on the error output.

### In your project

**In one command:** [`cookbook add validate-each-night`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-validation bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-utxo-store
cargo add bitcoin2050-block-files --features spent-coins
```

**2. Copy [ledger.rs](shared/ledger.rs), [branches.rs](shared/branches.rs), [networks.rs](shared/networks.rs), [old_blocks.rs](shared/old_blocks.rs), [month.rs](validate-each-night/month.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one is the heart of four programs of this page. It imports:

```rust
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use bitcoin2050_block_files::{
    BlockDirectory, BlockReader, FileEnd, IndexedBlock, NetworkMagic, SpentCoin, UndoErrorKind,
    UndoReader,
};
use bitcoin2050_consensus::{ChainParameters, HeaderCheckError};
use bitcoin2050_primitives::{BlockHash, BlockHeader, BlockIntegrity, ByteReader};
use bitcoin2050_utxo_store::{
    ApplyError, BlockChanges, BlockTag, Coin, CreationRule, EngineError, PageStore,
    PageStoreOptions, SpentCoins,
};
use bitcoin2050_validation::block_times::BlockTimes;
use bitcoin2050_validation::chain::{
    BatchLimits, BlockBatch, ChainError, ChainValidator, FeedError, InvalidBlock, OutOfPlace,
    PlaceFault, PlacedBatches, PlacedError, ValidatedBatchStore,
};
use bitcoin2050_validation::from_files::{
    BatchReader, BlockFilesError, ChainEnd, ChainPlan, plan_chain,
};
use bitcoin2050_validation::{
    ExecutionError, OrderedStore, PipelineOptions, ScriptVerifier, UndoRecord, UndoRetention,
};

use crate::branches::{
    Branches, best_without, is_judged_after_writing, is_last_block_lost, is_next_block_lost,
    node_went_on_after, those_after,
};
```

`catch_up` brings it to the last blocks of the node, and tells you where it stands:

```rust
/// Where the ledger stands after a look at the files.
#[derive(Debug, PartialEq, Eq)]
pub struct Step {
    /// Everything is valid up to this block.
    pub height: usize,
    pub coin_count: usize,
    pub new_blocks: usize,
    /// Blocks of a branch that lost since last time.
    pub taken_back: usize,
    /// Blocks of the files that nothing links to the chain: one before them is missing, or they are damaged.
    pub unlinked_blocks: usize,
    /// Those of them that came after the last block of the chain: a block is missing, or damaged, and they wait for it. The others are old
    /// blocks that lost, and the chain went on without them.
    pub waiting_blocks: usize,
    /// The height of the last block of the files, when the node took one after it that none of them has: their end is lost.
    pub cut_after: Option<usize>,
    /// The first block that was valid last time, and that the files no longer hold. The ledger did not move, and `height` is the block before.
    pub lost: Option<u32>,
    /// The file that is damaged and the place in it, when that is why `lost` is lost.
    pub damage: Option<String>,
    pub refusal: Option<Refusal>,
    /// After `stand_after`, the last blocks before the one that was asked for, when the node never took them. It wrote nowhere the coins that they spent: a
    /// ledger that went there would not come back, so it stops before them.
    pub never_taken: Vec<IndexedBlock>,
    /// The last block of the ledger before this look.
    began_at: BlockTag,
}
```

At the top of your `main.rs`:

```rust,ignore
mod branches;
mod held_file;
mod ledger;
mod month;
mod networks;
mod old_blocks;

use std::io::{self, Write};
use std::path::Path;

use ledger::Ledger;
use month::{Part, read_a_part_again, trouble_of};
use networks::network_called;

const BLOCKS_LEFT_FOR_TOMORROW: usize = 6;
```

**3. Call it.** Here for the chain of the sample, as [main.rs](validate-each-night/main.rs) does; the folder `nights` is its own, and it makes it:

```rust,ignore
let folder = Path::new("nights");
let mut ledger = Ledger::open(Path::new("sample/blocks"), network_called("regtest")?, folder)?;
let step = ledger.catch_up(BLOCKS_LEFT_FOR_TOMORROW, &mut |height| {
    writeln!(io::stderr(), "valid up to block {height}") // the first night is long
})?;
if let Some(trouble) = trouble_of(&step) {
    return Err(trouble.into());
}
```

Keep the last lines: `catch_up` gives no error for a block that is refused, missing or lost, since the ledger is right up to there, and `trouble_of` says it. `catch_up` calls the function that you give it as the work goes on, with the height. This function ends with `Ok(())`, or with an error, which stops the work: here that of a screen that is gone. To do nothing, give `&mut |_| Ok(())`.

Then the part of the old blocks, with how many there were before tonight:

```rust,ignore
let old_count = step.height + 1 - step.new_blocks;
let Part { blocks, damage } = read_a_part_again(&ledger, folder, old_count)?;
println!("up to block {}, and {} old blocks read again", step.height, blocks.len());
if let Some(damage) = damage {
    return Err(damage.into());
}
```

**4. Run it every night.** Build it where the node is, and copy it, `sudo cp target/release/validate-each-night /usr/local/bin/`. Then `crontab -e`, one line, here at four in the morning:

```text
0 4 * * * /usr/local/bin/validate-each-night /home/me/.bitcoin/blocks mainnet /home/me/nights 2> /home/me/nights.log > /dev/null || tail -1 /home/me/nights.log
```

`cron` sends you by mail what the command prints: nothing on a good night, and one sentence on a bad one.

### Good to know

- Stopped in the middle, by you or by a power cut, it goes on from the last batch of blocks: a thousand of them at most are checked again.
- If more than six blocks are ever replaced, it takes them back by itself, with the coins that the node keeps in its files `rev*.dat`:

```rust
/// Takes back the blocks of a branch that lost. The coins that they had spent are in the files `rev*.dat` of the node.
fn go_back(
    &self,
    coins: &mut PageStore,
    chain: &[IndexedBlock],
    others: &[IndexedBlock],
) -> Result<usize, Failure> {
    let mut taken_back = 0;
```

- A block that is found damaged is said again each night, until it is right. Copy its file back from a backup. You have none? [rescue-blocks](../block-files/README.md#save-the-blocks-of-a-damaged-disk) takes the good blocks out of the files, for a new node to copy. With `-reindex`, the node would download every block from the first damaged one on.
- On the main network, the part of a night is 20 to 60 GB: ten minutes at most from a disk that reads 100 MB a second.
- Its folder takes less than 10 GB for the main network. If it is damaged, the program says so: remove it, and the next night starts from the first block. If the disk is full, or the folder belongs to another account, it says that too, and nothing is lost.
- Two of them never work in the same folder: the second one says that another program is at work there.

## Know whether a backup is good

![The Sunday copy of a node is read whole and compared with it, before the day when you need it.](compare-backup/cover.svg)

**The situation.** Every Sunday, you copy the blocks of your node to another disk. Have you ever tried to use the copy? The day when you need it, you may find that a cable was loose since March. This program reads the copy, all of it, and says whether you could start again from there.

**How it works.** The new blocks of the copy are validated. The old ones, already valid last Sunday, are read again and compared with what their headers say, since a disk loses a bit now and then without a word. Then the copy is compared with the chain of the node.

![A copy of a node is read whole, validated, then compared with the node itself.](compare-backup/drawing.svg)

### Try it

The folder of the node, that of its backup, the network, and a folder for the program, one for each backup. Here the backup is the node itself:

```sh
compare-backup sample/blocks sample/blocks regtest backup-check
```

```text
the backup is valid up to block 122
GOOD: 0 blocks behind the node
```

An old backup is good too, and it says how many blocks behind. When a block is damaged, when one is missing, when the copy stopped before its end, or when it comes from another chain, the answer is `BAD`, with the reason, and the program ends with 1. For a block that was good last time, it gives the number, and the place in the file:

```text
the backup is valid up to block 18
BAD: block 19 is missing or damaged, and it was valid last time: damaged file: blk00000.dat at byte 5117: the header of this block has changed since it was mined
```

A backup that is damaged the first time that it is read has no last time: the program names the block and the rule that it breaks, or the file and the byte when nothing can be read there, and ends with 1 too. A copy whose very last block has a damaged header is no better, though nothing comes after it to say so: `block 122: high-hash`, or the rule that the damage broke.

Now and then, the network replaces its last block by another one. A copy made just before has the old one, and a node that starts from it goes back by itself: the answer is `GOOD: 2 blocks behind the node, that replaced the last block of the backup since`. Beyond six blocks, it is the copy of another chain.

### In your project

**In one command:** [`cookbook add compare-backup`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-validation bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-utxo-store
cargo add bitcoin2050-block-files --features spent-coins
```

**2. Copy [backup.rs](compare-backup/backup.rs), [ledger.rs](shared/ledger.rs), [branches.rs](shared/branches.rs), [old_blocks.rs](shared/old_blocks.rs), [networks.rs](shared/networks.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one imports:

```rust
use std::collections::HashSet;
use std::error::Error;
use std::num::NonZeroUsize;
use std::path::Path;
use std::thread;

use bitcoin2050_block_files::{BlockDirectory, BlockHash, IndexedBlock, NetworkMagic};
use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_validation::from_files::{ChainEnd, ChainPlan, plan_chain};

use crate::branches::{best_without, is_next_block_lost};
use crate::ledger::{Ledger, Step};
```

This is how [old_blocks.rs](shared/old_blocks.rs) reads the old blocks again, on all the processors:

```rust
/// The first of these blocks, by its height, that no longer holds what its header says. `blocks` starts at `first_height`.
pub fn damaged_block(
    ledger: &Ledger,
    first_height: usize,
    blocks: &[IndexedBlock],
) -> Option<String> {
    let next = AtomicUsize::new(0);
    let look = || {
        let mut reader = BlockReader::new(&ledger.directory);
        loop {
            let place = next.fetch_add(1, Ordering::Relaxed);
            let block = blocks.get(place)?;
            let height = first_height + place;
            let integrity = reader
                .read_block(block)
                .and_then(|bytes| bytes.decode())
                .map(|block| block.integrity());
            match integrity {
                Ok(integrity) if ledger.is_whole(height, integrity) => {}
                Ok(_) => return Some((height, not_its_header(block))),
                Err(error) => return Some((height, error.to_string())),
            }
        }
    };
    let threads = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let found = thread::scope(|scope| {
        let readers: Vec<_> = (0..threads.get()).map(|_| scope.spawn(look)).collect();
        let stopped = |_| Some((first_height, "a thread stopped".to_owned()));
        readers.into_iter().filter_map(|reader| reader.join().unwrap_or_else(stopped)).min()
    });
    found.map(|(height, why)| format!("block {height} is damaged: {why}"))
}
```

At the top of your `main.rs`:

```rust,ignore
mod backup;
mod branches;
mod held_file;
mod ledger;
mod networks;
mod old_blocks;

use std::path::Path;

use backup::compare;
use networks::network_called;
```

**3. Call it at the end of your backup**, with the two folders `blocks` and a folder of its own:

```rust,ignore
let node = Path::new("/home/bitcoin/.bitcoin/blocks");
let backup = Path::new("/mnt/backup/blocks");
let found = compare(node, backup, network_called("mainnet")?, Path::new("backup-check"))?;
match found.verdict() {
    Ok(words) => println!("GOOD: {words}"),
    Err(words) => println!("BAD: {words}"),
}
```

`found.backup_height` is the last valid block of the copy. An error of `compare` is a bad copy too: a damaged file, most of the time. The whole program is in [main.rs](compare-backup/main.rs).

### Good to know

- Copy a node while it is stopped. Otherwise its last file may be cut in the middle of a block, and when more than six blocks come while the copy goes on, the answer is `BAD`. Copy `xor.dat` too: without it, nobody reads the other files.
- A node keeps the blocks that lost, and so does the copy. When one of those is damaged, the backup is still good: nobody will ever need it. Only on a test network, where a branch of several blocks can lose, a damaged header in it is said all the same.
- For the main network, it reads 700 GB: an hour or two from an ordinary external disk.
- This is about the blocks, not about a wallet: that one needs a backup of its own.

## Have a second opinion on each block

![Two programs judge each block; when your node takes one that the other refuses, you stop paying at once.](second-opinion/cover.svg)

**The situation.** Your exchange credits its customers when your node says so. One day a version of that node has a bug, takes a block that others refuse, and goes on alone. It happened in March 2013, and lasted six hours. All that time, you would deliver against payments that may vanish. A second program, written apart from the first one, judges each block that your node takes. If the two disagree, you stop everything, at that block.

![A second program judges each block that your node takes; if the node goes on after a bad one, you know it at once.](second-opinion/drawing.svg)

### Try it

With the word `once`, it looks one time and ends:

```sh
second-opinion sample/blocks regtest opinion once
```

```text
valid up to block 122, 122 new, 126 coins
```

Without it, it stays, and looks at the files of the node each time that they change:

```sh
second-opinion sample/blocks regtest opinion
```

It says a line each time that blocks come, for one or for several at once: `valid up to block 127, 3 new, 1169 coins`. When another branch wins, it goes back as the node does, and says how many blocks. When the node builds on a block that breaks a rule, it says `REFUSED`, with the height and the rule, and ends with 1.

The other way round, the node may refuse a block that is good, and be the one that is left alone. Its files do not say it: give the program, after `--`, the command that asks your node for its height. Here `echo` plays the node:

```sh
second-opinion sample/blocks regtest opinion once -- echo 122
```

```text
valid up to block 122, nothing new
```

For a real one, write the program that talks to your node, then `getblockcount`. It is asked every ten seconds, and has five to answer. A node that stays for a minute below a good block is told, and the program ends with 1:

```text
the node stays at block 121, and its files are valid up to block 122: it refuses block 122, or it is stuck
```

So is a node that goes on where these files do not follow. Nobody would judge its blocks any more:

```text
the node is at block 122, and nothing after block 62 is valid in these files: it took a bad block, a file is damaged, or this is the folder of another node
```

### In your project

**In one command:** [`cookbook add second-opinion`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-validation bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-utxo-store
cargo add bitcoin2050-block-files --features spent-coins
```

**2. Copy [opinion.rs](second-opinion/opinion.rs), [ledger.rs](shared/ledger.rs), [branches.rs](shared/branches.rs), [networks.rs](shared/networks.rs), [node.rs](second-opinion/node.rs), [files.rs](second-opinion/files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one imports:

```rust
use std::error::Error;
use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use bitcoin2050_block_files::NetworkMagic;
use bitcoin2050_consensus::ChainParameters;

use crate::branches::cut_in_words;
use crate::files::WatchedFiles;
use crate::ledger::{Ledger, Step};
use crate::node::{LONGEST_SILENCE, Node, Standing, height_told_by};
```

This is where it says that a node follows a bad block. As long as nothing comes after that block, the node may have refused it too:

```rust
if let Some(refusal) = &step.refusal {
    let words = format!("block {} REFUSED: {}", refusal.height, refusal.why);
    if !refusal.may_be_refused_by_the_node {
        return Err(Alarm::Disagreement(words));
    }
    lines.push(format!("{words}. The node did not go on after it"));
}
```

At the top of your `main.rs`:

```rust,ignore
mod branches;
mod files;
mod held_file;
mod ledger;
mod networks;
mod node;
mod opinion;

use std::path::Path;

use networks::network_called;
use opinion::{Looks, watch};
```

**3. Call it, and decide what an alarm does.** `watch` goes on as long as the node and the rules agree. It ends when the node follows a block that is `REFUSED`, stays below a good one, goes where its files do not follow, or says nothing for ten minutes:

```rust,ignore
let blocks = Path::new("/home/bitcoin/.bitcoin/blocks");
let command = ["/usr/local/bin/your-node-cli", "getblockcount"];
let network = network_called("mainnet")?;
let end = watch(blocks, network, Path::new("opinion"), Some(&command), Looks::ForEver);
if let Err(why) = end {
    // Close the withdrawals here. Then wake somebody up, with these words:
    println!("{why}");
}
```

With `Looks::Once` it looks one time and ends, for a test. The whole program is in [main.rs](second-opinion/main.rs).


**4. Keep it running.** Build it where the node is, and copy it, `sudo cp target/release/second-opinion /usr/local/bin/`. On Linux, in `/etc/systemd/system/second-opinion.service`:

```text
[Unit]
Description=A second opinion on each block
After=network.target

[Service]
User=bitcoin
ExecStart=/usr/local/bin/second-opinion /home/bitcoin/.bitcoin/blocks mainnet /home/bitcoin/opinion -- /usr/local/bin/your-node-cli getblockcount
ExecStopPost=/bin/sh -c 'test "$EXIT_STATUS" = 0 || /usr/local/bin/close-the-withdrawals'

[Install]
WantedBy=multi-user.target
```

`close-the-withdrawals` is yours to write. It also runs when you stop the program yourself: no second opinion, no withdrawal. Then `sudo systemctl enable --now second-opinion`.

### Good to know

- The first look checks the whole chain, hours on the main network. Its coins stay in its folder: stopped and started again, it goes on from the last block.
- A bit that the disk loses in a block that lost is no disagreement: the chain does not need this block, and nothing is said. A branch of several blocks that lost, as test networks have, is still said when a header in it is damaged.
- A node keeps the blocks that it refuses. When one of them breaks a rule, the program says it, goes on with the branch that the node took instead, and waits: it is an alarm only if the node goes on after it. The files `rev*.dat` of the node say which blocks it took.
- Give it the command of your node. Without it, the program knows the node by its files alone: it says that blocks wait for one that is missing, and it cannot say that the folder is the one of another node.
- A node that is off, or that starts, has refused nothing: the program says once that it does not answer, and goes on with the files. After ten minutes without an answer, nobody knows whether the node takes the good blocks: `the node has not answered for 10 minutes`, and the program ends with 1. For a longer stop, stop the program first: its last command closes the withdrawals.
- It reads each block once, when it comes. For a disk that loses a bit later, take [validate-each-night](#check-the-new-blocks-every-night).
- After each block, it looks for what is new in all the files of the node: on the main network, count seconds, and not milliseconds.

## Check a block before you send it

![The software of a pool has its block judged on a test network first, before a mistake costs a whole reward.](check-candidate/cover.svg)

**The situation.** You write the software of a pool. A block that breaks a rule is refused by everybody, and its whole reward is lost, with the electricity. You find it out from the others, in one word: `bad-cb-amount`. So your tests give each block to this program first, on a test network. And when the main network refuses one, you give it to the program too, and learn why.

![A block that you built is judged as nodes will, after its own parent.](check-candidate/drawing.svg)

### Try it

The last block of the sample, judged after the one before it. The third word is a folder where the program keeps the coins of the chain, so that the next block is judged in a moment. It makes it, and makes it again if you remove it:

```sh
tail -1 sample/blocks.hex > candidate.hex
check-candidate sample/blocks regtest candidates candidate.hex
```

It answers `a valid block 122`, or the name that nodes give to the rule, and a sentence:

```text
refused as block 122: bad-witness-merkle-match: the witnesses are not those the coinbase commits to
```

When the files of the node lack the block before yours, nothing can be judged, and it says so with the name that nodes give to that too: `prev-blk-not-found`.

### In your project

**In one command:** [`cookbook add check-candidate`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-validation bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-utxo-store
cargo add bitcoin2050-block-files --features spent-coins
```

**2. Copy [candidate.rs](check-candidate/candidate.rs), [ledger.rs](shared/ledger.rs), [branches.rs](shared/branches.rs), [networks.rs](shared/networks.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one imports:

```rust
use std::collections::BTreeSet;
use std::convert::Infallible;
use std::error::Error;

use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_primitives::{
    Block, BlockHeader, BlockView, ByteReader, InputView, TransactionEncoding,
};
use bitcoin2050_utxo_store::{Coin, OutPoint, PageStore};
use bitcoin2050_validation::block_times::BlockTimes;
use bitcoin2050_validation::chain::{
    BatchSource, BlockBatch, ChainError, ChainValidator, FeedError, PlacedBatches, PlacedError,
    ReceivedBatch,
};
use bitcoin2050_validation::check::{WITNESS_COMMITMENT_HEADER, WITNESS_RESERVED_VALUE_BYTES};
use bitcoin2050_validation::prepared_set::PreparedSet;

use crate::ledger::{Ledger, Refused};
```

The ledger goes to the parent of the block, forward or back, and stops before the blocks that the node never took: they are judged with yours, on a copy of the few coins that they touch. So the ledger stays as it was:

```rust
/// An error is not a verdict on the block: the files of the node are damaged, or lack the block before.
pub fn judge(ledger: &Ledger, candidate: Vec<u8>) -> Result<Verdict, Box<dyn Error>> {
    let header = BlockHeader::decode(&mut ByteReader::new(&candidate))
        .map_err(|error| format!("this is not a block: {error}"))?;
    // The coins and the headers as they were just after its parent, or after the last block before it that the node took.
    let parent = header.previous_block_hash;
    let before = ledger.stand_after(&parent)?.ok_or_else(|| {
        format!(
            "prev-blk-not-found: the block before it, {parent}, is not in the files of the node"
        )
    })?;
    if let Some(refusal) = before.refusal {
        return Err(after_a_bad_one(&refusal.why));
    }
    let (coins, headers) = ledger.coins_and_headers()?;
    let never_taken = ledger.bytes_of(&before.never_taken)?;
    let height = u32::try_from(headers.len() + never_taken.len())?;
    let completed = with_the_witness_of_its_coinbase(&candidate)
        .filter(|_| height >= ledger.parameters.consensus().segwit_height().value());
    let is_complete = completed.is_none();
    let candidate = completed.unwrap_or(candidate);
    let view = match BlockView::decode_exact(&candidate) {
        Ok(view) => view,
        Err(error) => {
            return Ok(Verdict::Refused { height, why: format!("not a block: {error}") });
        }
    };
    // The coins of the ledger stay as they are: the block is judged on a copy of those that it touches, after the blocks that the node never took.
    let mut views = vec![view];
    for block in &never_taken {
        views.push(BlockView::decode_exact(block)?);
    }
    let touched = PreparedSet::holding(&coins_touched(&coins, &views)?)?;
    let mut batch = BlockBatch::starting_at(u32::try_from(headers.len())?);
    for block in never_taken.iter().chain([&candidate]) {
        batch.push(block.clone())?;
    }
    match judge_after(&headers, touched, batch, ledger)? {
        Verdict::Refused { height: bad, why } if bad < height => Err(after_a_bad_one(&why)),
        Verdict::Valid { height } if !is_complete => Ok(Verdict::ValidOnceSubmitted { height }),
        verdict => Ok(verdict),
    }
}

fn after_a_bad_one(why: &str) -> Box<dyn Error> {
    format!("bad-prevblk: the block before it is not valid: {why}").into()
}
```

At the top of your `main.rs`:

```rust,ignore
mod branches;
mod candidate;
mod held_file;
mod ledger;
mod networks;

use std::path::Path;

use bitcoin2050_primitives::hex;

use candidate::{Verdict, judge};
use ledger::Ledger;
use networks::network_called;
```

**3. Call it in your tests.** `sample/blocks` is the folder `blocks` of your node, `candidates` a folder of its own, and `candidate.hex` the block that your software made:

```rust,ignore
let network = network_called("regtest")?;
let ledger = Ledger::open(Path::new("sample/blocks"), network, Path::new("candidates"))?;
let block = hex::decode(std::fs::read_to_string("candidate.hex")?.trim())?;
match judge(&ledger, block)? {
    Verdict::Valid { height } => println!("a valid block {height}"),
    Verdict::ValidOnceSubmitted { height } => println!("block {height} is valid through submitblock only"),
    Verdict::Refused { height, why } => println!("refused as block {height}: {why}"),
}
```

The whole program is in [main.rs](check-candidate/main.rs).

### Good to know

- A block of last month is judged with the coins of last month, after its own parent, even on a branch that lost.
- The first time, the whole chain is validated, and its coins are kept in the folder. After that, only what is new.
- When you have found a true block on the main network, send it first, and check it afterwards: a second counts.
- When a lock of a transaction has not passed, the sentence gives the last height and the last time at which it is still closed: `-1` is for no lock of that kind.
- Your software may leave the witness of the coinbase out: the 32 zeros of BIP 141. `submitblock` writes them, and so does this program before it judges. It then answers `a valid block 122, once submitblock has written the witness of its coinbase: sent in another way, it is refused, bad-witness-nonce-size`. To send it to other nodes in any other way, write them yourself.
- A byte too many after the block is refused here. Some nodes leave it out without a word.
- The block must have its work: without it, the answer is `high-hash`. Before the work, ask your node with `getblocktemplate` in its mode `proposal`, which gives the same names, without the sentence. In a program of yours, [block-template](../block-template/README.md#mine-a-block-by-hand) judges a block before its work too.

## Check a chain that somebody gives you

![Somebody sends a file of blocks and says that the payment is in it; every block is checked from the first one, without a node.](validate-blocks/cover.svg)

**The situation.** Somebody sends you a file with the blocks of their private network, and says that the payment is in it. You have no node for that network, and no reason to believe them. This program needs the blocks alone.

![A file of blocks from anybody is checked from the first one, without a node.](validate-blocks/drawing.svg)

### Try it

One block a line, in hexadecimal, from the first one of the network, as `getblock <hash> 0` gives them:

```sh
validate-blocks sample/blocks.hex regtest
```

```text
valid up to block 122, 126 coins unspent
```

### In your project

**In one command:** [`cookbook add validate-blocks`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-validation bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-block-files
```

**2. Copy [lines.rs](validate-blocks/lines.rs) and [networks.rs](shared/networks.rs) in your folder `src`.** The second one knows the networks by their names. The first one imports:

```rust
use std::io::{BufRead, Read};
use std::num::NonZeroUsize;

use bitcoin2050_consensus::ChainParameters;
use bitcoin2050_primitives::constants::MAX_BLOCK_WEIGHT_UNITS;
use bitcoin2050_primitives::{BlockHeader, ByteReader, hex};
use bitcoin2050_validation::chain::{
    BatchLimits, BatchSource, BlockBatch, ChainValidator, PlacedBatches, ReceivedBatch,
};
use bitcoin2050_validation::prepared_set::PreparedSet;
use bitcoin2050_validation::{PipelineOptions, ScriptVerifier};
```

Blocks come through a `BatchSource`, which is yours to write. This one reads lines. Write the same around your queue or your connection:

```rust
impl<Input: BufRead + Send> BatchSource for Lines<Input> {
    type Error = String;

    fn next_batch(&mut self) -> Option<Result<ReceivedBatch, String>> {
        let batch = self.next_batch_of_blocks().transpose()?;
        Some(batch.map(|batch| ReceivedBatch { batch, decoded_blocks: None }))
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod lines;
mod networks;

use std::fs::File;
use std::io::BufReader;

use lines::validate;
use networks::network_called;
```

**3. Call it**, with the file of blocks and the rules of the network:

```rust,ignore
let (_, parameters) = network_called("regtest")?;
let chain = validate(BufReader::new(File::open("blocks.hex")?), parameters)?;
println!("valid up to block {}, {} coins unspent", chain.height, chain.coins.coin_count());
```

`chain.coins` holds all the coins that are left: `coins()` goes through them. The whole program is in [main.rs](validate-blocks/main.rs).

### Good to know

- The first line is the first block of the network, the same for everybody. [chain-simulator](../block-template/README.md#mine-a-chain-in-memory-without-a-node) leaves it out, as a node has it: put it in front, `(head -1 sample/blocks.hex; cat chain.hex) > whole.hex`.
- Keep the `PlacedBatches` of `validate` around your source. Without it, each block is checked alone, and a chain with a false difficulty or false times would pass.
- The next blocks are read while those before are checked, so the file may be larger than your memory. The coins that are left are held in memory. A line longer than any block is refused before it is read whole.
- `signet` is the public signet. One that somebody made has its own challenge, the one that its nodes have after `signetchallenge=`: give it too, as in `validate-blocks blocks.hex signet:51`. Its first block is that of the public one, and under the name `signet` alone each of its blocks would be refused. The other programs of this page take the same name.
- A valid chain is not always the right one: on a private network, anybody can make another one. Compare its last block with what you expected.
