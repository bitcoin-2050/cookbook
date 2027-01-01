# Bitcoin 2050 cookbook

![The Bitcoin 2050 cookbook: say what you need, play the program that does it with one command, then take it in your project.](https://bitcoin2050.org/pictures/cookbook/cover.svg)

Small programs in Rust that do one useful thing each: play one in a minute, then take it in your project. More than half have nothing to do with Bitcoin.

**Fast**: an encrypted call opens, asks and hears the answer in 0.33 ms, where TLS 1.3 of OpenSSL takes 1.13 ms, on a 64-bit ARM processor. [What else, and against whom](#its-speed-and-its-safety-against-quantum-computers).

**Made to hold against a quantum computer**: a short signature made for that is checked in 4.0 µs, where Ed25519, that such a computer would forge, takes 21 µs. [Will it hold?](#will-it-hold-against-a-quantum-computer) says what does and what does not, and [which signature to take](#which-signature).

## What do you do?

| | |
| --- | --- |
| [Health and research](trades/health.md) | a hospital, a practice, a laboratory, a university |
| [Planes, trains, ships and cars](trades/transport.md) | an airline, a railway, a port, a bus company, a carmaker |
| [Energy, water and factories](trades/energy.md) | a power network, a water company, a plant, a workshop |
| [Space, defence and rescue](trades/defence.md) | a satellite, an army, a police force, a rescue team |
| [Law, notaries and elections](trades/law.md) | a court, a notary, an expert, a town hall, an assembly that votes |
| [Banks and shops](trades/shops.md) | a bank, an insurer, a till, a warehouse, an online shop |
| [Farms, food and nature](trades/farms.md) | a farm, a cold store, a kitchen, a park, a river |
| [Servers, telecoms and security](trades/servers.md) | a host, an operator, a team that keeps a site or a network running |
| [Media and games](trades/media.md) | a studio, a television, a photographer, a publisher, a team that makes a game |
| [Bitcoin](trades/bitcoin.md) | a shop that takes it, a wallet, an explorer, a miner, whoever runs a node |

**For any software**: [keep-in-memory](zstd/README.md#keep-several-times-more-in-memory) for a cache that no longer fits in memory; [search-files](compact-encoding/README.md#search-a-folder-of-texts) for texts to search, without a search engine; [tar-archive](zstd/README.md#make-and-open-an-archive-without-the-tar-program) for an archive to make or to open inside your program; [publish](zmtp/README.md#tell-every-program-of-a-machine-what-just-happened) for something to tell to every program of a machine; [fail-fast](mempool-cluster/README.md#see-a-failed-build-sooner) for a build that takes half an hour to fail.

Something else? [Every program](trades/all.md), by what you have or by a word.

## Play one

You need [Rust](https://rustup.rs) 1.89 or later. This installs the command `cookbook`, once:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder. Here, the first example of the page for health:

```sh
cookbook play heart-patch
```

It builds the program, plays it in a folder that goes away, and says what to look at. What it built stays in the cache of your account, for the next time: `~/Library/Caches/bitcoin2050-cookbook` on macOS, `~/.cache/bitcoin2050-cookbook` on Linux, `%LOCALAPPDATA%\bitcoin2050-cookbook` on Windows, and somewhere else when `XDG_CACHE_HOME` says so. Remove it whenever you like:

```text
heart-patch: Record a heart for a week, and lose nothing
…
$ heart-patch
900000 measures of 2 bytes: 1800 KB
ten seconds, sealed: 1627 bytes for this calm heart, 1925 for one whose rhythm varies
…
a stranger recorded the 395 packets: they open 0
a stranger steals the patch, and reads its memory: they open 0
```

| The command | What it does |
| --- | --- |
| `cookbook trades`, `cookbook trade health` | shows the trades, then the examples of one |
| `cookbook play <program>` | plays it, and leaves nothing in your folder: what it builds stays in the cache of your account, for the next time |
| `cookbook test <program>` | plays its tests, those of what it refuses too |
| `cookbook take <program>` | makes a project of it |
| `cookbook add <program>` | puts it in your project |
| `cookbook find <words>` | finds the programs for what you want to do |
| `cookbook list` | shows them all, by [what you have](trades/all.md#what-do-you-have) |
| `cookbook show <program>` | shows its page |
| `cookbook take <program> --board <board>` | makes the firmware of a [device](small-devices/README.md#put-one-on-your-board) |

## Take one home

Say what you want to do, in any folder:

```sh
cookbook find send file
```

```text
send-file        Send a file, encrypted
keep-uploads     Keep the files that strangers send
receive-uploads  Take files from strangers
…
```

Then take the one that you want:

```sh
cookbook take send-file
```

```text
send-file is a project, that builds as it is:

    cd send-file
    cargo run --release

Its README.md has the commands to try.
```

Nothing is left to copy: the folder holds the program, its crates in `Cargo.toml`, the files to try it with, and its page. It is yours to change. Its tests stay in the book, with what they play with: `cookbook test send-file` plays them.

**To call it from a program of yours**, go in the folder of your project, the one with `Cargo.toml` in it. You have none yet? `cargo new shop` makes one.

```sh
cookbook add send-file
```

`send-file` comes in a folder beside your `src`. Your `Cargo.toml` knows it, and the crates that its page has you name. You are told the line to write at the top of your file, in the place of the `mod` lines that the page shows. Keep its `use` lines:

```rust
use send_file::transfer;
```

In a group of programs that cargo builds together, the folder stands beside them, once, for all those that you add it to. Two of these folders have a module of the same name? Give one another name in your file: `use sign_files::files as signed_files;`.

The page of each program shows what to call, under "In your project". Put this code in a function that may fail, `fn main() -> Result<(), Box<dyn std::error::Error>>` for a start, with `Ok(())` as its last line; leave it out after a call that never comes back, as that of a server. And run your program with `cargo run --release`: without `--release`, what compresses, signs or checks takes several times as long. The page has the steps to copy the files by hand too: a program that you publish on crates.io must hold them itself, since crates.io takes no folder of yours beside it.

## Its speed, and its safety against quantum computers

**Its speed**: the same work on both sides, one after the other, on a 64-bit ARM processor. Behind its name, each crate has all its measures, those where it is not ahead too, and the command to make them again on your computer.

| To | With | Against | |
| --- | --- | --- | ---: |
| compress files | [zstd](https://github.com/bitcoin-2050/zstd) | the C library of zstd | **1.08×** faster |
| open them | [zstd](https://github.com/bitcoin-2050/zstd) | the C library of zstd | **1.2×** faster |
| take 6,000 things out of 20 million, and put others, without waiting for the disk | [utxo-store](https://github.com/bitcoin-2050/utxo-store) | RocksDB | **2.3×** faster |
| call another program of the computer | [ipc](https://github.com/bitcoin-2050/ipc) | `capnp-rpc` | **3.5×** faster |
| read the messages of ZeroMQ | [zmtp](https://github.com/bitcoin-2050/zmtp) | `zeromq` | **3.3×** faster |
| open an encrypted call that is made to resist quantum computers, ask, and hear the answer | [private-line](https://github.com/bitcoin-2050/private-line) | TLS 1.3 of OpenSSL, that resists too | **3.4×** faster |
| encrypt what two nodes of Bitcoin say, and open it | [p2p](https://github.com/bitcoin-2050/p2p) | `bip324` | **2.1×** faster |
| hash a file with SHA-256 | [primitives](https://github.com/bitcoin-2050/primitives) | `sha2` | **1.16×** faster |
| verify a short signature that is made to resist quantum computers | [shrincs](https://github.com/bitcoin-2050/shrincs-rs) | Ed25519 of `ring`, that such a computer would forge | **5.2×** faster |
| verify a signature on P-521, that a quantum computer would forge | [p521-schnorr](https://github.com/bitcoin-2050/p521-schnorr-rs) | OpenSSL | **3.8×** faster |
| read a block of Bitcoin | [primitives](https://github.com/bitcoin-2050/primitives) | `bitcoin` | **5.2×** faster |

**Its safety.** Whoever records an encrypted call today may keep it for the day when a quantum computer breaks the usual ciphers, and a genome stays secret for the life of a person, and of their children. Here, a call between [two programs of yours](private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else) takes its secret from ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519: to open it, somebody must break both, or take the secrets from one of the two computers during the call. The signatures of [shrincs](shrincs/README.md) rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. So do the seals of [sealed-files](block-files/README.md#show-that-your-files-have-not-changed) and [signed-journal](shrincs/README.md#keep-a-journal-that-nobody-rewrites), for what must still be proved in thirty years. SHRINCS follows BIP 363, which is still a draft: keep the version of the crate that signed.

[send-file](private-line/README.md#send-a-file-encrypted) and [private-chat](private-line/README.md#talk-in-private) speak through this call. [release-gate](script/README.md#let-two-people-out-of-three-decide)[\*](#license), [safe-backup](together/README.md#keep-a-backup-for-thirty-years) and [firmware-update](small-devices/README.md#update-a-device-by-radio-with-what-changed) carry these signatures. Not all of the book resists such a computer: [here is what does, and what does not](#will-it-hold-against-a-quantum-computer).

## Try them all, in the book

A crate is a library of Rust. Each folder of the book is a page of its own, most of them named after the crate that they use, and all build in the same way: `cookbook-zstd`, `cookbook-shrincs`. Some need a C compiler too, and say it at their start.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-zstd
export PATH="$PWD/target/release:$PATH"
```

On Windows, type all of this in Git Bash, that Git installs. In each new terminal, do the `cd` and the `export` again. From here on, the programs of this page are called by their name. Stay in this folder:

```sh
cp sample/access.log today.log
compress-files pack 9 today.log
```

```text
today.log.zst: 166901 bytes instead of 928006
```

The programs write in this folder, and two pages may use the same names. To start a page again, or before another one, erase what they left. **The keys and the backups that you made here go with it.** The first line shows what would go, the second one erases it, and your build stays:

```sh
git clean -ndX -e '!/target' -e '!/Cargo.lock'
git clean -fdX -e '!/target' -e '!/Cargo.lock'
```

The folder [`sample`](sample) holds what the programs read: the log of a web server, and a small chain of blocks. Few of them need anything else, and those say what.

## Before you choose

To sign something, [compare the three kinds of signatures](#which-signature) first. For what must stay secret or true for twenty years, [see what resists a quantum computer](#will-it-hold-against-a-quantum-computer).

A star after a program, as in seen-before[\*](#license), says that one of its crates is under the GNU AGPL: whoever receives your program, or uses it over a network, may then ask for its source. [See what each license asks](#license) before you put it in a product whose source you keep.

## Which signature?

| You want | Take | Size of a signature |
| --- | --- | ---: |
| two servers of yours to know each other: they share a secret, and it is a code rather than a signature | [signed-webhooks](primitives/README.md#take-messages-only-from-who-knows-the-secret) | 32 bytes |
| one made to resist quantum computers, for a release, a contract, a product sold for twenty years. It is slow to make, a tenth of a second for the whole program, and quick to check | the programs of [shrincs](shrincs/README.md) | 5,777 bytes, or from 548 if one machine alone signs |
| the same, by two people out of three | [release-gate](script/README.md#let-two-people-out-of-three-decide)[\*](#license) | one of these for each |
| a short one, made at each request, or one that several people make together, for what is over within some years: a quantum computer would forge it | the programs of [p521-schnorr](p521-schnorr/README.md) | 131 bytes |

## Will it hold against a quantum computer?

A quantum computer large enough would find the secret keys of today from the public ones, and open the calls that rest on them.

| What | Made to resist one? |
| --- | --- |
| two programs of yours that call each other: [private-line](private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else), [send-file](private-line/README.md#send-a-file-encrypted), and those that use the same crate | [yes](private-line/README.md#what-a-quantum-computer-would-see), with ML-KEM-768 and SHRINCS |
| a signature of [shrincs](shrincs/README.md), of a [release](script/README.md#let-two-people-out-of-three-decide), of an [update](small-devices/README.md#update-a-device-by-radio-with-what-changed), of a [backup](together/README.md) | yes: it rests on SHA-256 alone |
| what two servers say when they share a secret: [signed-webhooks](primitives/README.md#take-messages-only-from-who-knows-the-secret) | yes, while the secret stays yours: it is a code made with SHA-256 |
| machines and small devices that share a key: [zmtp](zmtp/README.md#who-can-listen-who-can-speak), [small-devices](small-devices/README.md#who-can-listen-who-can-speak) | yes, while the key stays yours. What a stolen key opens is on each page |
| what you encrypt with a key of your own: a [backup](zstd/README.md#save-a-folder-every-night-on-a-disk-that-is-not-yours), a [file on several disks](partial-archives/README.md#keep-a-file-when-a-disk-dies) | yes, while the key stays yours |
| the fingerprint of a file, the seal of a register or of a table: [folder-fingerprints](primitives/README.md#know-which-files-of-a-folder-changed), [sealed-files](block-files/README.md#show-that-your-files-have-not-changed), [sealed-table](snapshot/README.md#seal-a-table-of-your-own)[\*](#license) | yes: as far as is known, it would only try faster, and still need far too many tries to make another file with the same SHA-256. A seal says neither who made it nor when: sign it, with [sign-files](shrincs/README.md#sign-the-files-that-you-publish) |
| a signature of [p521-schnorr](p521-schnorr/README.md), and the calls of its last three programs | no |

Nobody knows today how it would break ML-KEM (FIPS 203), the standard of NIST against it. A signature of SHRINCS rests on SHA-256 alone: as far as is known, it would only try faster, and still need far too many tries to forge one. SHRINCS is BIP 363, a draft: it is no standard yet, and may still change.

## The sample

| File | What it is |
| --- | --- |
| `blocks/` | the block files of a node on regtest: 123 blocks, and one that lost |
| `blocks.hex`, `headers.hex` | the same blocks and headers, one a line, as `getblock <hash> 0` and `getblockheader <hash> false` give them |
| `chain.txt` | the height and the hash of each block |
| `other-branch.hex` | the headers up to block 114, then that of the block that lost |
| `transaction.hex`, `transaction.txid` | a payment, in block 113 |
| `parents.hex` | the two transactions that this payment spends, one a line |
| `mempool.json` | the answer to `getrawmempool true`: a child that pays for its parent, and others |
| `utxo.dat`, `utxo.json` | the coins after the last block, written by `dumptxoutset`, and its answer |
| `coins.json` | what the node counts: `gettxoutsetinfo` |
| `access.log` | the log of a web server that never was: a year, 20,000 lines |

## Check it yourself

Every page, in ten minutes the first time, then one page alone:

```sh
cargo test --release
cargo test --release -p cookbook-zstd
```

Every recipe has its tests, which read the sample or play the other side: a node, a subscriber, a second signer. `python3 speed.py zstd` measures the table "How fast" of a page on your machine, and `python3 speed.py` all of them. It builds what it needs, and takes 10 GB of disk at most, in the folder `speed-files`, which you may erase after.

The recipes about `ipc` are for Linux and macOS: on Windows, run `cargo test --release --workspace --exclude cookbook-ipc`.

## For teachers

Take any recipe for your course: copy it, change it, hand it out, translate it. They are all under the Apache License 2.0.

Each program starts with one command, and its page says what to look at. The pages can be read in sixteen languages on [bitcoin2050.org](https://bitcoin2050.org/cookbook/).

A star marks a program that uses a library under the GNU AGPL: students who pass such a program on give its source with it. [See what each license asks](#license).

## License

Copyright 2026 Mounir R'Quiba. The recipes are under the Apache License 2.0: copy them where you like. The crates that they use have their own license, and it counts for the program that you build:

| License | Crates | What it asks of you |
| --- | --- | --- |
| Apache 2.0 | [block-codec](https://github.com/bitcoin-2050/block-codec), [block-files](https://github.com/bitcoin-2050/block-files), [compact-encoding](https://github.com/bitcoin-2050/compact-encoding), [ipc](https://github.com/bitcoin-2050/ipc), [mempool-cluster](https://github.com/bitcoin-2050/mempool-cluster), [obfuscation](https://github.com/bitcoin-2050/obfuscation), [p2p](https://github.com/bitcoin-2050/p2p), [partial-archives](https://github.com/bitcoin-2050/partial-archives), [primitives](https://github.com/bitcoin-2050/primitives), [private-line](https://github.com/bitcoin-2050/private-line), [zmtp](https://github.com/bitcoin-2050/zmtp), [zstd](https://github.com/bitcoin-2050/zstd) | keep the notices |
| MIT | [p521-schnorr](https://github.com/bitcoin-2050/p521-schnorr-rs), [shrincs](https://github.com/bitcoin-2050/shrincs-rs) | keep the notice |
| GNU AGPL, version 3 or later | [block-template](https://github.com/bitcoin-2050/block-template), [consensus](https://github.com/bitcoin-2050/consensus), [script](https://github.com/bitcoin-2050/script), [snapshot](https://github.com/bitcoin-2050/snapshot), [swiftsync](https://github.com/bitcoin-2050/swiftsync), [utxo-store](https://github.com/bitcoin-2050/utxo-store), [validation](https://github.com/bitcoin-2050/validation) | give the source of your program to those who receive it, or who use it over a network |

Part of [Bitcoin 2050](https://bitcoin2050.org).
