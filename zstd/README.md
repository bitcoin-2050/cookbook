# Compress anything: nineteen programs with zstd

zstd makes texts, logs and tables three to ten times smaller, and opens them at more than a gigabyte a second. Measures in binary, of a sensor, a machine or a satellite, get two to three times smaller, and **twice as small again once in columns**: [sensor-readings](../compact-encoding/README.md#keep-years-of-sensor-readings) puts them so. The crate [`bitcoin2050-zstd`](https://github.com/bitcoin-2050/zstd) does it in plain Rust, with nothing else to install, and the files are those of the `zstd` program: each opens what the other writes.

**Its speed**: an hour comes out of the log of a year in 7 ms on ARM and 4 ms on x86-64, where `gzip` and `grep` read it all in 0.2 s. A folder of 5,000 files becomes one archive 25× and 34× faster than with `tar` and `gzip`, and a log of 46 MB gets compressed 6.7× and 5.8× faster than with `gzip`, or 1.4× and 1.3× faster than with the `zstd` program on all processors. [All the measures](#how-fast). On one thread, the crate compresses 1.08× faster than the C library of zstd at level 3, and opens 1.2× faster: [its own measures](https://github.com/bitcoin-2050/zstd#speed) say where it is behind too.

**Against a quantum computer**: compression hides nothing and signs nothing, so there is nothing to break. Four programs here do more. `backup-folder` and `small-messages` close what they write with secret keys of 256 bits, and no public key that such a computer could start from. `send-update` signs with SHRINCS (BIP 363, still a draft), on SHA-256 alone. The calls of `live-prices` take their secret from ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519.

## Before you start

**You want one of them alone?** [`cookbook take compress-files`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-zstd
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `compress-files`, `search-logs`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, which has files to try in `sample`. What the programs write there stays out of git.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

**To take one by hand**, copy the files that it names in the folder `src` of your project, and name each at the top of your `main.rs`: `mod files;` for `files.rs`. Several recipes share [new_file.rs](shared/new_file.rs), which needs no crate: a file has its name only once it is whole on the disk, and never takes the place of another.

## What do you have?

| You have | Take |
| --- | --- |
| files to make smaller | [compress-files](#make-files-smaller-and-open-them-again) |
| a doubt about the level | [choose-level](#choose-the-level-with-your-own-file) |
| a folder or a database to save, on a disk that is not yours | [backup-folder](#save-a-folder-every-night-on-a-disk-that-is-not-yours) |
| an archive to make or open inside your program | [tar-archive](#make-and-open-an-archive-without-the-tar-program) |
| old logs that fill the disk | [pack-old-logs](#pack-the-old-logs-every-night) |
| a server that writes a log | [compressed-log](#compress-a-log-while-it-is-written) |
| something to find in compressed logs | [search-logs](#find-a-word-in-compressed-logs) |
| an hour to find in the log of a year | [hour-of-a-log](#find-an-hour-in-the-log-of-a-year) |
| thousands of files to ship as one | [many-files-in-one](#put-thousands-of-files-in-one) |
| a table of millions of rows | [export-table](#write-a-table-of-millions-of-rows) |
| a site on Nginx, Apache or Caddy | [pack-site](#send-a-smaller-site-from-the-server-that-you-have) |
| a server in PHP, Python or Node | [zstd-proxy](#compress-what-your-php-python-or-node-server-says) |
| a web server to write in Rust, for pages or for an API | [serve-pages](#answer-with-smaller-pages-from-your-own-server) |
| compressed files that strangers send | [receive-uploads](#take-files-from-strangers) |
| prices, positions or a game to send as they come | [live-prices](#send-messages-as-they-come-to-those-that-you-chose) |
| thousands of small messages, in the queue of somebody else | [small-messages](#shrink-messages-of-a-few-hundred-bytes) |
| small records that change over the years | [change-dictionary](#change-the-dictionary-keep-the-old-records) |
| the measures of a sensor, in numbers | [sensor-readings](../compact-encoding/README.md#keep-years-of-sensor-readings): in columns, they take half the room |
| a cache that no longer fits in memory | [keep-in-memory](#keep-several-times-more-in-memory) |
| a new version to send to people who have the old one | [send-update](#send-only-what-changed) |
| a small device with a battery and a radio | [ten programs for small devices](../small-devices/README.md) |

One of these is a web server, and you want it on the Internet? [With HTTPS, in ten minutes](#put-your-server-on-the-internet).

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| compress a log of 46 MB, all processors | **0.11 s**, instead of 0.73 s with gzip | **0.27 s**, instead of 1.60 s with gzip |
| find a line in a compressed log of 46 MB | **59 ms**, instead of 75 ms with gzip and grep | **0.12 s**, instead of 0.22 s with gzip and grep |
| a folder of 5,000 files, 250 MB, in one archive | **0.25 s**, instead of 6.21 s with tar and gzip | **0.30 s**, instead of 10 s with tar and gzip |
| the same log, both on all processors and at level 9 | **0.11 s**, instead of 0.15 s with the `zstd` program | **0.28 s**, instead of 0.36 s with the `zstd` program |
| find an hour in the log of a year, a million lines | **7 ms**, instead of 0.23 s with gzip and grep | **4 ms**, instead of 0.22 s with gzip and grep |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py zstd`. It builds what it needs.

## Make files smaller, and open them again

![A laboratory sends its 40 files in 25 minutes in the evening, where they took more than two hours and the line often dropped.](compress-files/cover.svg)

**The situation.** A laboratory sends its measures to three others each evening: 40 files of 1 GB, over a line that carries 5 MB a second. Two hours and a quarter, and one evening out of five the line drops before the end. Compressed first, with the whole processor, the same files leave in 25 minutes.

![A log of 928 KB is packed into a file of 167 KB, then opened again, bit for bit.](compress-files/drawing.svg)

### Try it

```sh
mkdir -p measures && cp sample/access.log measures
compress-files pack 9 measures/access.log
```

```text
measures/access.log.zst: 166901 bytes instead of 928006
```

On the other side, `open` gives the file back, and so does `zstd -d`:

```sh
mkdir -p opened && cp measures/access.log.zst opened
compress-files open opened/access.log.zst
```

```text
opened/access.log
```

### In your project

**In one command:** [`cookbook add compress-files`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zstd
```

**2. Copy [files.rs](compress-files/files.rs), [new_file.rs](shared/new_file.rs) and [held_file.rs](shared/held_file.rs) in your folder `src`.** Here is what packs a file:

```rust
use std::fs::{self, File, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::thread::available_parallelism;

use bitcoin2050_zstd::stream::{copy_decode, write::Encoder};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};

use crate::new_file::{NewFile, named, with_ending};
```

```rust
/// Writes `report.csv.zst` beside `report.csv`. The level goes from 1, the fastest, to 22, the smallest.
pub fn pack(path: &Path, level: CompressionLevel) -> io::Result<PathBuf> {
    let (mut source, original) = open_file(path)?;

    // The file is cut in pieces, and each thread takes one. The result is one ordinary file.
    let mut parameters = CompressionParameters::new(level);
    let threads = CompressionParameter::Threads(available_parallelism().ok());
    parameters.set(threads).map_err(io::Error::other)?;

    let packed = with_ending(path, ".zst");
    let mut encoder =
        Encoder::with_parameters(NewFile::create_like(&packed, &original)?, &parameters);
    // The size is written first: `zstd -l` shows it, and a file that changes meanwhile is refused.
    encoder.set_pledged_source_size(Some(original.len())).map_err(io::Error::other)?;
    let named = |error: io::Error| named_if_it_grew(path, &original, &error);
    io::copy(&mut source, &mut encoder).map_err(named)?;
    encoder.finish().map_err(named)?.keep()?;
    Ok(packed)
}
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod new_file;

use std::path::Path;

use bitcoin2050_zstd::CompressionLevel;

use files::{open, pack};
```

**3. Call it**, with the level that you want. The whole program is in [main.rs](compress-files/main.rs):

```rust,ignore
let packed = pack(Path::new("report.csv"), CompressionLevel::new(9)?)?;
```

Run your program with `cargo run --release`: without `--release`, it compresses several times slower. `packed` is the path of `report.csv.zst`. And on the other side, where that file arrives:

```rust,ignore
let report = open(Path::new("report.csv.zst"))?;
```

`report` is the path of the file that comes back, `report.csv`. Where a file of that name is there already, `open` writes nothing over it, and says so.

### Good to know

- The file that you give stays where it is. A result that is there already is not written over: remove it, or move it, first.
- Two programs that pack the same file at the same moment do not mix their halves: the first to end gives its name to the file, and the other one says so.
- The packed file has the rights of the original: what only you could read stays so. On Windows, it has those of its folder.
- Stopped in the middle, by Ctrl-C, by `kill` or by a power cut, it leaves a file whose name ends in sixteen letters and digits, then `.unfinished`: `access.log.zst.612be3d4dc01acb3.unfinished`. It is worth nothing: remove it.
- The packed file is the same to the last byte however many processors made it.
- What is compressed already gains nothing: a film in H.264 or in ProRes, a photo in JPEG, an archive. A log, a table, sound in WAV or pictures in DPX do.

## Choose the level with your own file

![You try your own file at several levels, and take the smallest that is still fast enough for your program.](choose-level/cover.svg)

**The situation.** Your program writes 40 MB of measures a second to a disk, for months. You read somewhere that level 19 is the smallest, you take it, and the program falls behind: on one thread it writes 7 MB a second. With level 1 it keeps up, and the files are 30 % larger than they could be. Which one is right depends on your data and on your computer, so try them both.

![Your own file is tried at several levels: for each, how small it gets and how fast.](choose-level/drawing.svg)

### Try it

Give a file like those that your program will write and, if you know it, the speed that you need, in megabytes a second:

```sh
choose-level sample/access.log 40
```

You get a line for each level, then the answer, here `take level 12, the smallest that writes 40 MB/s`. A slower computer gives a lower one: ask on the one that will do the work. For this log of a web server, on one thread:

| Level | Bytes | Of the file | Compress | Open |
| ---: | ---: | ---: | ---: | ---: |
| -5 | 299,824 | 32.3 % | 645 MB/s | 2,350 MB/s |
| 1 | 210,926 | 22.7 % | 562 MB/s | 1,907 MB/s |
| 3 | 202,199 | 21.8 % | 453 MB/s | 2,008 MB/s |
| 6 | 175,065 | 18.9 % | 214 MB/s | 1,875 MB/s |
| 9 | 166,901 | 18.0 % | 101 MB/s | 1,978 MB/s |
| 12 | 162,660 | 17.5 % | 61 MB/s | 2,108 MB/s |
| 13 | 153,934 | 16.6 % | 18 MB/s | 1,994 MB/s |
| 16 | 146,235 | 15.8 % | 9 MB/s | 2,187 MB/s |
| 19 | 146,069 | 15.7 % | 7 MB/s | 2,209 MB/s |

### In your project

**In one command:** [`cookbook add choose-level`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate**, and write the level that you chose where your program compresses:

```sh
cargo add bitcoin2050-zstd
```

```rust,ignore
let level = CompressionLevel::new(12)?;
```

**2. Or let the program choose**, when it starts, with the first megabytes that it has to write. Copy [measure.rs](choose-level/measure.rs) in your folder `src`:

```rust
/// The one that makes the smallest file among those that write that many megabytes a second, or more.
pub fn smallest_as_fast_as(measures: &[Measure], mb_per_second: f64) -> Option<&Measure> {
    let fast_enough = |measure: &&Measure| measure.compress_mb_per_second >= mb_per_second;
    measures.iter().filter(fast_enough).min_by_key(|measure| measure.packed_bytes)
}
```

At the top of your `main.rs`:

```rust,ignore
mod measure;

use std::fs;

use bitcoin2050_zstd::CompressionLevel;
use measure::{LEVELS, measure, smallest_as_fast_as};
```

Then, for the smallest level that writes 40 MB a second on this computer, as [main.rs](choose-level/main.rs) finds it:

```rust,ignore
let sample = fs::read("a-file-like-yours.log")?;
let mut measures = Vec::new();
for level in LEVELS {
    measures.push(measure(&sample, level)?);
}
let chosen = smallest_as_fast_as(&measures, 40.0).ok_or("no level is as fast")?;
let level = CompressionLevel::new(chosen.level)?;
```

### Good to know

- A high level costs nothing when the file is opened, and often makes it a little faster: there is less to read. In the table above, the slowest opens 1,875 MB/s and the fastest 2,350. What is written once and opened a thousand times deserves a high one; for what is written all day long, 3 is a good place to start.
- Measures in binary, of a sensor or of a flight recorder? Put them in columns first: all the temperatures, then all the pressures, each one as its difference with the one before. For 90 minutes of a recorder, 11 MB, level 19 leaves 38 % of the raw file, and level 3 leaves 19 % of the same in columns. [sensor-readings](../compact-encoding/README.md#keep-years-of-sensor-readings) does it. On such columns, take level 3, or 12 if you have the time. Levels 16 to 20 save 5 % more at best, and take several times as long as level 12. At these, the C library is ahead of this crate on short columns, a few kilobytes with a dictionary, and on columns of small whole numbers; on others this crate is ahead. Try yours.
- A higher level is not always a smaller file. Where the lines differ by a number alone, `request 1204: 200 OK`, level 9 writes as little as level 12 in much less time, level 15 may write twice as much, and levels 16 to 22 write the least. The table shows it at once.
- Several threads write several times faster: `CompressionParameter::Threads`, as in [compress-files](#make-files-smaller-and-open-them-again).

## Save a folder every night, on a disk that is not yours

![The plans of 200 houses are saved each night on a rented disk, and whoever holds that disk reads nothing.](backup-folder/cover.svg)

**The situation.** An architect keeps twelve years of plans on a small server, 80 GB, and a copy on a disk rented for a few euros a month. Whoever works at the renter can open that copy: the plans of 200 houses, with where the alarm is. And one day somebody breaks into the server itself, finds the password of the disk, and has all the past nights as well.

**How it works.** Each night the folder is gathered, compressed, then sealed, and only then does it leave. There are two keys. The one on the server only makes backups, and it changes as it goes: it does not open those of yesterday, even for the server. The other one opens them all, and stays at home, in a drawer.

**In thirty years**: still closed. The key of home is 32 bytes at random that go nowhere; as far as is known, a quantum computer would only try faster, and still need far too many tries to open a backup without it. It does not prove to somebody else that the backup is yours: [safe-backup](../together/README.md#keep-a-backup-for-thirty-years) signs it.

![A folder becomes one small file that only its owner opens, though the disk belongs to somebody else.](backup-folder/drawing.svg)

### Try it

Make the two keys, then save the folder `sample` in the folder `backups`, and keep the last 14:

```sh
backup-folder new-keys home.key server.key
```

```text
home.key: opens the backups, keep it at home
server.key: makes them, leave it on the server
```

```sh
mkdir -p backups
backup-folder save server.key sample backups 14
```

It answers with the name and the size, some 245 KB: `backups/sample-3f9a21b0-0001-2026-12-26-230311.backup: 245487 bytes`. Take it back, in a new folder, with the key of home (when there are several backups, write the whole name):

```sh
backup-folder restore home.key backups/sample-*.backup sample-again
```

Now do what the owner of the disk could do. Change one byte, and ask for the backup again:

```sh
cp backups/sample-*.backup changed.backup
printf 'X' | dd of=changed.backup bs=1 seek=5000 conv=notrunc
backup-folder restore home.key changed.backup never
```

`changed.backup: it was changed, or this is not its key`, and there is no folder `never`. A piece taken away, put elsewhere, or borrowed from the backup of another night is seen in the same way, and so is a backup whose end is missing.

### On your server

**1. Install the program.** On Debian or Ubuntu:

```sh
sudo apt install -y build-essential curl git
curl https://sh.rustup.rs -sSf | sh -s -- -y
. "$HOME/.cargo/env"
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-zstd --bin backup-folder
sudo cp ~/.cargo/bin/backup-folder /usr/local/bin/
```

**2. Make the keys on your own computer**, not on the server, and copy the second one there:

```sh
backup-folder new-keys home.key server.key
scp server.key you@your-server:
ssh you@your-server 'sudo mv server.key /etc/backup.key && sudo chown root: /etc/backup.key'
rm server.key
```

Copy `home.key` on two USB keys, in two places. Without it, nobody opens the backups, you no more than another.

**3. Make a folder on the rented disk**, once, while it is mounted, here in `/mnt/rented`:

```sh
sudo mkdir /mnt/rented/backups
```

The program never makes it. The night when the disk is not there, `/mnt/rented` is an ordinary folder of your server: `backups` is missing in it, and the program says so, instead of putting the backup on the disk that it is to outlive.

**4. Every night**, with `sudo crontab -e`, here at three in the morning:

```text
0 3 * * * /usr/local/bin/backup-folder save /etc/backup.key /srv/plans /mnt/rented/backups 14
```

**A database** is not a folder: copied while it works, its files do not agree with each other. Save what its own program prints:

```text
0 3 * * * /usr/local/bin/backup-folder dump /etc/backup.key shop /mnt/rented/backups 14 sudo -u postgres pg_dump shop
```

Both may start at the same minute, with the same key. `open` instead of `restore` gives this one back: `backup-folder open home.key shop-….backup shop.sql`. `mysqldump` works in the same way.

**5. Once a month, restore one at home.** It is the only way to know that you can.

### In your project

**In one command:** [`cookbook add backup-folder`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-zstd bitcoin2050-primitives getrandom
cargo add chacha20poly1305 --no-default-features --features alloc,zeroize
cargo add zeroize --no-default-features --features alloc
```

**2. Copy [backup.rs](backup-folder/backup.rs)** and what it needs: [new_file.rs](shared/new_file.rs), [days.rs](shared/days.rs), and for the seal [sealed.rs](shared/sealed.rs) and [key_files.rs](shared/key_files.rs). They need [held_file.rs](shared/held_file.rs) too. First compressed, then sealed: what is sealed looks like noise, and noise does not get smaller.

```rust
/// The keys of this backup come out of that of the server and of a number drawn at random. The file of the server may be put back as it was,
/// with a snapshot of the machine: two nights would have the same key, and that opens both.
fn start(server_key: &Saved, what: &str, mut file: NewFile) -> Result<Self, Box<dyn Error>> {
    let mut salt = [0; BRANCH_SALT_BYTES];
    getrandom::fill(&mut salt)?;
    let line = server_key.branch(&salt, PIECES_PER_KEY).ok_or("no key for this backup")?;
    // …
```

```rust
fn save_when(
    is_good: impl Fn(&ExitStatus) -> bool,
    command: &mut Command,
    what: &str,
    server_key: &Path,
    backup: &Path,
) -> Result<(u64, ExitStatus), Box<dyn Error>> {
    let file = NewFile::create_private(backup)?;
    let sealed = SealedWriter::start(&ServerKey::take(server_key)?, what, file)?;

    // A backup holds files that look alike, far from each other: this looks 128 MB back, and the whole processor works.
    let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
    parameters.set(CompressionParameter::Threads(available_parallelism().ok()))?;
    parameters.set(CompressionParameter::LongDistance(Some(DEFAULT_LONG_DISTANCE_WINDOW_LOG)))?;
    let mut encoder = Encoder::with_parameters(sealed, &parameters);
    // …
```

At the top of your `main.rs`:

```rust,ignore
extern crate alloc;

mod backup;
mod days;
mod held_file;
mod key_files;
mod new_file;
mod sealed;

use std::path::Path;
use std::process::Command;

use backup::{Files, name_for_now, save_files_of, save_output_of, series_of};
```

**3. Call it** for a folder, as [main.rs](backup-folder/main.rs) does:

```rust,ignore
let (server_key, backups) = (Path::new("server.key"), Path::new("/mnt/rented/backups"));
let series = series_of("shop", "/srv/shop", server_key)?;
let backup = name_for_now(&series, backups)?;
let (bytes, files) = save_files_of(Path::new("/srv/shop"), server_key, &backup)?;
if files == Files::SomeChanged {
    eprintln!("a file changed while it was read, and may be cut in the backup");
}
```

`shop` begins the name of the backup, and `/srv/shop` is what `restore` tells to whoever opens it. For a database, give the command that prints it:

```rust,ignore
let series = series_of("orders", "orders", server_key)?;
let backup = name_for_now(&series, backups)?;
let bytes = save_output_of(Command::new("pg_dump").arg("orders"), "orders", server_key, &backup)?;
```

### Good to know

- The backups go outside of the folder that is saved: inside, each one would hold all the others, and the program refuses.
- If the command fails, or the disk is full, the night leaves nothing behind, says why, and the backups of before stay. The old ones go only once the new one is whole.
- Somebody writes in a file of the folder at three in the morning? The backup is made with all the others, `tar` names this file, and the program ends with an error: the file may be cut in that backup. This is with the `tar` of Linux. That of macOS and Windows does not say whether a file changed or cannot be read, and there is no backup that night.
- The old ones go by the number in the name, and not by the date: a clock that was wrong for a week costs no backup. The time after it is universal time: `030059` is four in the morning in Paris in winter, and five in summer.
- The eight digits in the name are those of the folder and of your keys: two folders called `data`, or two servers with a pair of keys each, share a disk, even at the same hour, and each keeps its own fourteen. A folder that moved gets others, and its old backups stay until you remove them.
- A power cut leaves half a backup on the disk, whose name ends in `.unfinished`: the next night of the same folder removes it. If that was the last night of this server, remove it yourself.
- Beside its key, the server has a few empty files that end in `.lock`: they hold the place of a backup that is being made. Leave them there.
- Another name goes at the end: `save … /mnt/rented/backups 12 plans-each-month`, on the first of each month, keeps a year beside the fourteen nights.
- Your server was put back as it was last week, with a snapshot, and its key too? Go on. Each backup draws 24 bytes at random, its keys come out of them, and no two are ever sealed in the same way.
- A folder often holds the same thing twice, far apart: a photo and its copy, two versions of a project. This looks 128 MB back, and the copy takes nearly nothing.
- Each backup says inside what it holds and when it was made, and `restore` tells you. Read this line: a backup of last year is as good as that of last night for the program, and whoever holds the disk may give you the one under the name of the other. They cannot invent one, and nothing tells you that they keep the last one from you.
- Somebody who took the server can still read the backups that it makes from then on, and remove those that are on the disk. Make new keys, and keep one copy in a place that the server cannot reach.
- The size of a backup can be seen by all. A night with 300 MB more says that something happened, and not what.
- Thirty years from now, who will say that this copy is yours? See [safe-backup](../together/README.md#keep-a-backup-for-thirty-years), which signs.

## Make and open an archive, without the tar program

![A whole project goes out as one file that opens on the computer of a colleague, where nothing else is installed.](tar-archive/cover.svg)

**The situation.** Your program has a button *Export*. It must give one file out of a project of 2,000, that the user sends by mail and that a colleague opens with *Import*, on Windows, on a computer where nothing else is installed. Calling `tar` works on your computer, and one day not on theirs.

![A folder goes into an archive; you list it, or take out one folder of it.](tar-archive/drawing.svg)

### Try it

```sh
tar-archive create sample sample.tar.zst
tar-archive list sample.tar.zst
tar-archive extract sample.tar.zst blocks-only sample/blocks
```

```text
sample.tar.zst: made
…
    928006 sample/access.log
…
blocks-only: 4 files and folders
```

Without the last word, `extract` takes everything. `tar -xf` opens the file too.

### In your project

**In one command:** [`cookbook add tar-archive`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-zstd tar
```

**2. Copy [archive.rs](tar-archive/archive.rs), [new_file.rs](shared/new_file.rs) and [held_file.rs](shared/held_file.rs) in your folder `src`.** The first one has `create`, `list` and `extract`:

```rust
use std::error::Error;
use std::fmt::Display;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::thread::available_parallelism;

use bitcoin2050_zstd::stream::{read::Decoder, refusal_of, write::Encoder};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};
use tar::{Archive, Builder, Header};

use crate::new_file::{self, NewFile, NewFolder, is_inside};
```

```rust
fn write_archive(folder: &Path, file: NewFile) -> io::Result<NewFile> {
    let name = folder.file_name().ok_or_else(|| io::Error::other("this folder has no name"))?;
    let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
    let threads = CompressionParameter::Threads(available_parallelism().ok());
    parameters.set(threads).map_err(io::Error::other)?;

    let mut builder = Builder::new(Encoder::with_parameters(BufWriter::new(file), &parameters));
    builder.follow_symlinks(false); // a link stays a link
    append_folder(&mut builder, Path::new(name), folder)?;
    let file = builder.into_inner()?.finish()?; // `tar` ends the archive, then zstd ends its own
    Ok(file.into_inner()?)
}
```

At the top of your `main.rs`:

```rust,ignore
mod archive;
mod held_file;
mod new_file;

use std::path::Path;

use archive::{create, extract};
```

**3. Call it** from your button, as [main.rs](tar-archive/main.rs) does:

```rust,ignore
create(Path::new("my-project"), Path::new("my-project.tar.zst"))?;

// The whole archive, in a new folder. To take one part of it, write its name in the place of "".
let archive = Path::new("my-project.tar.zst");
let extracted = extract(archive, Path::new("again"), Path::new(""))?;
println!("{} files and folders", extracted.count);
```

`extracted.left_out` names what is no file and no folder, a pipe or a device, that somebody put in the archive.

### Good to know

- When you read an archive yourself, `tar` stops before the checksum of zstd. Unless you read what is left, a photo with one wrong bit comes out without a word. `archive.rs` does it, in `read_to_the_end`.
- The new folder has its name only once this is done, so a damaged archive leaves nothing behind.
- A name made to climb out of the folder, `../../.profile`, is refused. For a file that a stranger sends, add the limits of [receive-uploads](#take-files-from-strangers).
- Links stay links, and the rights of the files come back with them. A pipe or a device is no file to open: it is named, in `left_out`, and stays out.

## Pack the old logs, every night

![A day of old logs takes 50 MB instead of 300, and is still read line by line.](pack-old-logs/cover.svg)

**The situation.** Your shop runs on a rented server with a 40 GB disk. It writes 300 MB of logs a day, and one evening the disk is full and nobody can order any more. You cannot throw the logs away: three weeks later, a customer says that they paid, and you have to look. So each night, at three, the logs of more than a week are compressed. A day then takes 50 MB instead of 300, and nothing is lost.

**How it works.** A server opens its log when it starts, and keeps it open for months. Take the file away, and the server goes on writing in it: a file that has no name any more, where nobody will ever read those lines. So a log goes only when no program has it open. The system knows it, and tells it to the administrator.

![Old logs are compressed, read back, and only then removed; those of this week, and those that a server has open, stay.](pack-old-logs/drawing.svg)

### Try it

A folder with one log in it, `0` days, so that it counts as an old one, and `--no-server`, because no server writes there:

```sh
mkdir -p old-logs && cp sample/access.log old-logs
pack-old-logs old-logs 0 --no-server
```

```text
old-logs/access.log.zst: 166901 bytes instead of 928006
```

The folder now holds `access.log.zst` alone. Read it with `zstd -dc old-logs/access.log.zst`, or look for a word in it with [search-logs](#find-a-word-in-compressed-logs).

### In your project

**In one command:** [`cookbook add pack-old-logs`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zstd
```

**2. Copy [logs.rs](pack-old-logs/logs.rs), [holders.rs](pack-old-logs/holders.rs), [new_file.rs](shared/new_file.rs), [command.rs](shared/command.rs) and [held_file.rs](shared/held_file.rs) in your folder `src`.** `pack` packs one log, `old_logs` finds those that are old enough, and `holders.rs` asks the system who has a file open:

```rust
use bitcoin2050_zstd::CompressionLevel;
use bitcoin2050_zstd::stream::{copy_encode, read::Decoder};

use crate::holders::{Holders, holders_of, is_held_alone};
use crate::new_file::{NewFile, is_unfinished, named, rename_to_free, with_ending};
```

```rust
/// Compresses one log, and removes it. Until the last line the original is still there: a crash loses nothing. It gives nothing for a log
/// that a program has open: a server would go on writing in it once it is gone, and nobody would ever read those lines. Nor for one that
/// another round has packed since the folder was listed.
pub fn pack(log: &Path, if_hidden: IfHidden) -> io::Result<Option<Packed>> {
    let ready = match make_ready(log, if_hidden) {
        Err(_) if !log.try_exists()? => return Ok(None),
        ready => ready?,
    };
    let Some(Ready { metadata, path, copy }) = ready else {
        return Ok(None);
    };

    // Nobody finds it under this name, so nobody opens it any more. Whoever did just before is still seen, and so is what they wrote.
    let Some(aside) = SetAside::new(log)? else {
        return Ok(None); // last night's round was still running, and has ended first
    };
    // On Windows two rounds go on together: the other one may have found the log under this name, and take it at each of these steps.
    let is_free = unless_taken(is_open(&aside.path, if_hidden))? == Some(false);
    if !is_free || !is_still(&aside.path, &metadata) {
        return Ok(None);
    }
    if let Some(copy) = copy {
        let Some(()) = unless_taken(copy.keep())? else {
            return Ok(None);
        };
    }
    let removed = held_file::remove(&aside.path).map_err(|error| named(log, &error));
    let Some(()) = unless_taken(removed)? else {
        return Ok(None);
    };
    let bytes_after = fs::metadata(&path)?.len();
    Ok(Some(Packed { path, bytes_before: metadata.len(), bytes_after }))
}
```

The copy is written under another name, opened again and compared with the log. Then the log takes another name too: a server that opens its log at this moment begins a new one. If nobody has the old one open, and nobody wrote in it, it goes. If the power fails anywhere before, it is still there, and the next night starts again.

At the top of your `main.rs`:

```rust,ignore
mod command;
mod held_file;
mod holders;
mod logs;
mod new_file;

use std::path::Path;
use std::time::{Duration, SystemTime};

use command::{for_each, say};
use logs::{IfHidden, Packed, old_logs, pack, wait_for_the_other_round};
```

**3. Call it from your program.** Here, for the logs of more than seven days:

```rust,ignore
let folder = Path::new("/var/log/shop");
let _alone = wait_for_the_other_round(folder)?;
let written_before = SystemTime::now() - Duration::from_secs(7 * 24 * 60 * 60);
let if_hidden = IfHidden::LeaveIt;
```

`IfHidden::LeaveIt` leaves a log alone when the system does not say who has it open, and gives an error that says so. In a folder where no server writes, `IfHidden::PackIt` packs it all the same. Then, as in [main.rs](pack-old-logs/main.rs):

```rust
for_each(old_logs(folder, written_before)?, |log| {
    match pack(&log, if_hidden)? {
        Some(Packed { path, bytes_before, bytes_after }) => {
            say(format!(
                "{}: {bytes_after} bytes instead of {bytes_before}",
                path.display()
            ));
        }
        None if log.exists() => {
            say(format!("{}: a program writes in it, it stays", log.display()));
        }
        None => {} // another round has packed it, and says so
    }
    Ok(())
})?;
```

`for_each` and `say` are in [command.rs](shared/command.rs): a log that fails is told, and does not stop the others.

**4. Run it every night.** On the server, install it where the administrator finds it. No Rust there yet? The first three lines of [pack-site](#1-install-the-program) install it.

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-zstd --bin pack-old-logs
sudo cp ~/.cargo/bin/pack-old-logs /usr/local/bin/
```

Then, with `sudo crontab -e`, one line, here at three in the morning for the logs of more than seven days:

```text
0 3 * * * /usr/local/bin/pack-old-logs /var/log/shop 7
```

It is the `crontab` of the administrator: under another account, the program cannot see whether a server has the log open, says so, and packs nothing.

**5. Let your server begin another log each day.** A log that it never leaves is never packed. What to do depends on the server:

| Your server | How it begins another log |
| --- | --- |
| Nginx | `logrotate`, which most Linux systems have, gives the log another name each day, then tells the server with `nginx -s reopen` |
| Apache | the same, with `apachectl graceful` |
| Caddy | by itself, every 100 MB. In its `log`, under `output file`, write `roll_uncompressed`, `roll_keep 3650` and `roll_keep_for 87600h` |
| yours | the same as Nginx, with `systemctl restart shop`; or let it write a file a day, with the date in the name |

For `logrotate`, the file is [shop.logrotate](pack-old-logs/shop.logrotate), for `/etc/logrotate.d/shop`. Change the folder and the command:

```text
/var/log/shop/*.log {
    daily
    dateext
    rotate 3650
    nocompress
    missingok
    notifempty
    sharedscripts
    postrotate
        nginx -s reopen
    endscript
}
```

On Debian and Ubuntu, Nginx and Apache come with such a file, `/etc/logrotate.d/nginx` or `apache2`. In that one, take `compress` and `delaycompress` away, add `dateext`, and write `rotate 3650` in place of `rotate 14`, which throws the logs away after two weeks. To try it at once: `sudo logrotate -f /etc/logrotate.d/shop`, and a new `access.log` must be there.

### Good to know

- A log that a program has open stays, however old it is, and the program says so: `access.log: a program writes in it, it stays`. It goes the night after the server has left it.
- Run it on the server itself, and not in a container: from there, it does not see the programs outside.
- Only the files whose name ends in the word `log`, with a number, a date or `old` behind it perhaps, are packed: `access.log`, `error_log`, `shop.log-20261227`, `syslog.1`. A `catalog.csv` or a `change-log.txt` stays, and so does what is compressed already.
- Two logs of the same name, one after the other, pile up as `access.log.zst`, `access.log.2.zst`: none takes the place of another, even when they say the same.
- The packed file keeps the date of the log, and its rights: what the administrator alone could read stays so. By this date, `zstd -dc $(ls -tr old-logs/*.zst)` shows them all in the order of time.
- Run it as often as you like, even while last night's round still works: the second one waits for the first. What is packed already is left alone, and each round tells of the logs that it packed itself. Windows has no such lock: two rounds at once may pack a log twice there, and lose nothing.

## Compress a log while it is written

![The log of a server is small from its first line, and the last minute is read while the server runs.](compressed-log/cover.svg)

**The situation.** The log of your server grows by 12 GB a day, so packing it at night is too late: the disk is full by noon. It has to be small from the first line. But when a customer calls, you want to read what happened a minute ago, and after a crash you want the last lines above all.

**How it works.** The lines go in parts that open alone, one after the other in the same file, one file a day. A part ends every thousand lines, or ten seconds after its first one, even when nobody comes any more. What is ended can be read, and survives a crash.

![A server writes its log compressed, a file a day, and you read it while the server runs.](compressed-log/drawing.svg)

### Try it

Here a loop stands for your server, and says the time each second:

```sh
while true; do date; sleep 1; done | compressed-log logs
```

Ten seconds later, from a second terminal, and as often as you like:

```sh
zstd -dc logs/*.zst
```

### On your server, whatever its language

**1. Install the program.** No Rust on the server yet? The first three lines of [pack-site](#1-install-the-program) install it.

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-zstd --bin compressed-log
sudo cp ~/.cargo/bin/compressed-log /usr/local/bin/
```

Then a small script beside it, [until-the-end.sh](compressed-log/until-the-end.sh). Who stops a server stops all that came with it, the log first. With this script, the log goes on until the server has said everything:

```sh
sudo tee /usr/local/bin/until-the-end.sh <<'END'
#!/bin/sh
# Who stops a server stops all that came with it. This one goes on until the server has said everything, then ends by itself.
trap '' TERM
exec /usr/local/bin/compressed-log "$@"
END
sudo chmod 755 /usr/local/bin/until-the-end.sh
```

**2. Give it what your server prints.** Your server writes its log in a file? Let it print. For a server that `systemd` starts, the file is [shop.service](compressed-log/shop.service), for `/etc/systemd/system/`, and one line of it counts:

```text
ExecStart=/bin/sh -c '/usr/local/bin/shop 2>&1 | /usr/local/bin/until-the-end.sh /var/log/shop'
```

Apache starts it by itself, with one line in the file of your site:

```text
CustomLog "|/usr/local/bin/until-the-end.sh /var/log/shop" combined
```

**3. Forget what is older than three months**, with one line in `sudo crontab -e`:

```text
0 4 * * * find /var/log/shop -name '*.log.zst' -mtime +90 -delete
```

### In a server that you write in Rust

**In one command:** [`cookbook add compressed-log`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zstd
```

**2. Copy [log.rs](compressed-log/log.rs) and [days.rs](shared/days.rs) in your folder `src`.** The heart of it is a thread that compresses, so that no visitor waits for it, and that wakes up by itself when a part has lasted ten seconds:

```rust
let line = match &self.part {
    None => lines.recv().map_err(|_| RecvTimeoutError::Disconnected),
    Some(part) => {
        lines.recv_timeout(part.ends_at.saturating_duration_since(Instant::now()))
    }
};
let outcome = match line {
    Ok(Waiting::Line(line)) => self.write_line(&line),
    Err(RecvTimeoutError::Timeout) => self.end_part(),
    Ok(Waiting::End) | Err(RecvTimeoutError::Disconnected) => return self.close(),
};
```

At the top of your `main.rs`:

```rust,ignore
mod days;
mod log;

use std::path::Path;
use std::sync::Arc;
use std::thread;

use log::CompressedLog;
```

**3. Start it with your server**, share it between your threads in an `Arc`, and close it at the end. The program that stands behind a pipe is in [main.rs](compressed-log/main.rs):

```rust,ignore
let log = Arc::new(CompressedLog::start(Path::new("/var/log/shop"))?);

let for_a_visitor = Arc::clone(&log);
let visitor = thread::spawn(move || for_a_visitor.write_line("192.0.2.7 GET /cart 200"));

// When your server stops: its threads first, then the log.
visitor.join().map_err(|_| "a thread has stopped before its end")?;
log.close()?;
```

Without `close`, up to ten seconds of lines are lost. A line that comes after it is lost too.

### Good to know

- The disk is full all the same? Your server goes on, and knows nothing of it, even when it starts on a disk that is full already. The lines that come then are counted, not kept. Every ten seconds the log tries again, and once there is room it goes on with a line that says it: `5120 lines are missing here: No space left on device`.
- A folder that cannot be, or where the log may not write, is a mistake: it stops at once and says so, and your server with it. You see it the first time that you start them.
- A line of more than 64 KB is cut in several: one that never ends would fill the memory.
- From your own program, each `write_line` makes one line, whatever a visitor put in it: a line end inside is written `\x0A`, as Nginx does.
- Forget `close`, and up to ten seconds of lines are missing. After a crash too: nothing more. A file that stays empty is a start that was cut before its first ten seconds: `zstd` says that its end is missing, and nothing else is.
- The log of today may be emptied while the server runs, by hand on a disk that is full or by `logrotate` with `copytruncate`: it goes on from the start of the file. Remove it, or give it another name, and the lines go on in a new file within ten seconds.
- Each start makes a new file, named after its time, `2026-12-26-085237.log.zst`: what follows a part cut by a crash cannot be read. The names are in the order of the lines, so `logs/*.zst` ends with the last ones, and `logs/2026-12-26*.zst` is one day. The time is universal time.
- The files can be read by their owner and its group: a log says who came, and what they asked.
- The size: 206,646 bytes for the log of the sample, in place of 928,006. Packed at night at level 9 it would take 166,901.

## Find a word in compressed logs

![The three failed sign-ins of a customer are found in a year of logs that stay packed, on a disk too small to open them.](search-logs/cover.svg)

**The situation.** A customer cannot sign in since spring, and says so in December. You have 300 files of compressed logs, 60 GB once opened, and 8 GB left on the disk. There is no room to open them, and no need: this looks in them while they stay compressed, as `grep` does in ordinary ones.

![A word is looked for in logs that stay compressed, and the lines that hold it come out.](search-logs/drawing.svg)

### Try it

```sh
mkdir -p shop-logs && cp sample/access.log shop-logs && pack-old-logs shop-logs 0 --no-server
search-logs "POST /login 500" shop-logs/access.log.zst
```

```text
shop-logs/access.log.zst: 166901 bytes instead of 928006
shop-logs/access.log.zst:297: 2026-01-06T07:58:41Z POST /login 500 81 ms
shop-logs/access.log.zst:4231: 2026-03-18T23:17:00Z POST /login 500 117 ms
shop-logs/access.log.zst:16557: 2026-10-29T15:18:51Z POST /login 500 59 ms
```

Give it any number of files: `search-logs "POST /login 500" /var/log/shop/*.zst`.

### In your project

**In one command:** [`cookbook add search-logs`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zstd
```

**2. Copy [search.rs](search-logs/search.rs) in your folder `src`.** The decoder gives lines by itself, as any reader of the standard library does, and holds a few megabytes whatever the size of the log:

```rust
let mut log = Decoder::new(log); // it is a `BufRead`: it gives lines by itself
```

```rust
let read = log.by_ref().take(LONGEST_LINE_BYTES).read_until(b'\n', &mut line);
```

At the top of your `main.rs`:

```rust,ignore
mod search;

use std::fs::File;

use search::{EndOfLog, search};
```

**3. Call it** with what to do of each line that is found. The whole program is in [main.rs](search-logs/main.rs):

```rust,ignore
let log = File::open("shop-2026-07-14.log.zst")?;
let end = search(log, b"/checkout 500", |number, line| {
    println!("{number}: {}", String::from_utf8_lossy(line));
    Ok(())
})?;
if end == EndOfLog::Cut {
    println!("the end is missing: a server still writes it, perhaps");
}
```

### Good to know

- Its exit code is that of `grep`, for your scripts: 0 when a line is found, 1 when there is none, 2 when a log does not open.
- The log of today, that [compressed-log](#compress-a-log-while-it-is-written) is writing, is searched too, up to ten seconds ago.
- A log that a crash cut is searched to the place where it stops, and the program says that its end is missing. A damaged one gives an error, and the others are still searched.
- What strangers wrote in your logs is searched as bytes. A line that is not text stops nothing, and one of more than 16 MB is refused: it was made to fill your memory.

## Find an hour in the log of a year

![The bank asks about one hour of July, and it comes out of the log of the year at once, without reading the months before it.](hour-of-a-log/cover.svg)

**The situation.** The bank asks what happened on 14 July between ten and eleven. The log of the year takes 90 GB, 15 once compressed. An ordinary compressed file is opened from its start: to read July, half of it goes by, half a minute at best, for each question. This program cuts the log in parts that open alone, then goes straight to the right one, in a few hundredths of a second.

![The log of a year is cut in parts; the program opens the few that lead to one hour.](hour-of-a-log/drawing.svg)

### Try it

```sh
hour-of-a-log pack sample/access.log year.zst
hour-of-a-log show year.zst 2026-07-14T10 2026-07-14T11
```

```text
year.zst: 20000 lines
2026-07-14T10:05:09Z GET /cart 200 50 ms
2026-07-14T10:18:49Z GET /cart 200 152 ms
2026-07-14T10:31:05Z GET /products/76 200 132 ms
```

It says how many parts it opened: on a log of a million lines, 10 out of 500. `zstd -d` still opens the file, as any other: a file cut in parts, with a table of them at its end, is a format of zstd, called `seekable`.

### Your log starts with another date

The program goes by the start of each line, which must be a date such as `2026-07-14T10:05:09Z`, or `2026-07-14 10:05:09`. For the second one, write the hour that you ask as the log does, between quotes: `hour-of-a-log show year.zst "2026-07-14 10" "2026-07-14 11"`. The date of Nginx is written another way. Two lines in the file of your site, and the next log is right:

```text
log_format by_time '$time_iso8601 $remote_addr "$request" $status $body_bytes_sent';
access_log /var/log/nginx/shop.log by_time;
```

`log_format` goes in `/etc/nginx/nginx.conf`, in the block `http`; `access_log` in the block `server`. Keep the clock of the server in universal time: elsewhere, one hour comes twice in autumn.

### In your project

**In one command:** [`cookbook add hour-of-a-log`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zstd
```

**2. Copy [hours.rs](hour-of-a-log/hours.rs) in your folder `src`.** It compares the first line of a part with the time that you ask, and cuts the file in two again and again:

```rust
/// Cuts the file in two again and again: 20 parts are enough to find one among a million. The first part is before them all, whatever it says.
fn first_part_starting_at(&mut self, time: &[u8]) -> io::Result<usize> {
    let (mut low, mut high) = (1, self.part_count());
    while low < high {
        let middle = usize::midpoint(low, high);
        if self.part(middle)? < time {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    Ok(low)
}
```

At the top of your `main.rs`:

```rust,ignore
mod hours;

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};

use hours::{PackedLog, pack};
```

**3. Call it**, as [main.rs](hour-of-a-log/main.rs) does: `pack` once, then `lines_between` for each question, on a file that you keep open:

```rust,ignore
let source = BufReader::new(File::open("shop.log")?);
let (mut packed, summary) = pack(source, BufWriter::new(File::create("shop.log.zst")?))?;
packed.flush()?;
println!("{} lines", summary.lines);
for (number, time) in &summary.ahead {
    eprintln!("line {number} says {time}, and those after it are of an earlier time: it goes with the line before it");
}

let mut log = PackedLog::open(File::open("shop.log.zst")?)?;
log.lines_between(b"2026-07-14T10", b"2026-07-14T11", |line| io::stdout().write_all(line))?;
```

[main.rs](hour-of-a-log/main.rs) gives the packed file its name once it is whole, and stops without a word when nobody reads any more, as `head` does: [new_file.rs](shared/new_file.rs) and [command.rs](shared/command.rs) are for that.

### Good to know

- A line without a date, such as those of a stack trace, goes with the entry before it.
- A server with several threads writes a few lines out of order. They are found all the same, up to 2,000 lines late, `MOST_LATE`, long or short. A log that really goes back in time is refused, with the number of the line and both dates: `sort -s -k1,1` puts it in order, or `sort -s -k1,2` when the date has a space in it.
- The clock of a recorder was wrong for a moment, and some lines say 2099? They go with the line before them, as those without a date, or with the first right one when the log begins so, and `pack` names the first one. Only at the end of the log, less than 2,000 lines before its last one, are they found at the time that they say. One line that says 1970 is a log that goes back in time: correct its date, or remove it.
- `bgzip`, in laboratories that read genomes, cuts a file in parts too, for `gzip`. `samtools` and `tabix` open its files, and not these: keep it for them.
- It packs a log that is finished. For one that is being written, [compressed-log](#compress-a-log-while-it-is-written) makes a file a day.
- Both ends are the start of a date, as short as you like: `2026-07 2026-08` is the whole month, and `2026 2027` the year. The second one is not in the answer. Write them as your log does: `2026-7` is refused, because it would come after all the months of the year.

## Put thousands of files in one

![A map of 180,000 small pictures goes on a telephone as one file, and each picture still opens alone.](many-files-in-one/cover.svg)

**The situation.** Your application shows a map without a network. The map is 180,000 small pictures, in folders by zoom and by place: `10/511/340.png`. Copied one by one on a telephone, they take half an hour, and up to three times their size, because each file fills whole blocks of the disk. In one pack, they are one file to copy, and each picture still comes out alone, in less than a millisecond.

![Thousands of files go in one pack, and one of them is taken out without the others.](many-files-in-one/drawing.svg)

### Try it

```sh
many-files-in-one make sample sample.pack.zst
many-files-in-one take sample.pack.zst coins.json my-coins.json
many-files-in-one list sample.pack.zst
```

```text
sample.pack.zst: 15 files
    928006 access.log
     69391 blocks.hex
     39982 blocks/blk00000.dat
…
```

### In your project

**In one command:** [`cookbook add many-files-in-one`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-zstd bitcoin2050-primitives
```

**2. Copy [pack.rs](many-files-in-one/pack.rs), [new_file.rs](shared/new_file.rs) and [held_file.rs](shared/held_file.rs) in your folder `src`.** A pack starts with the list of the names, each with its size and the first digits of its SHA-256. Each file then has parts of its own:

```rust
writer.end_frame()?; // so that this file opens without the one before
let file = File::open(folder.join(&entry.name)).map_err(|error| in_file(entry, &error))?;
// One byte more than announced is enough to know that it grew.
if !entry.is(&copy(file.take(entry.bytes + 1), &mut writer)?) {
    return Err(in_file(entry, &io::Error::other("it changed while it was packed")));
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod new_file;
mod pack;

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

use new_file::{NewFile, named};
use pack::{Pack, make};
```

**3. Make the pack**, on the computer that has the folder, with `make`, as [main.rs](many-files-in-one/main.rs) does. The file has its name once it is whole:

```rust,ignore
let (folder, pack) = (Path::new("photos"), Path::new("photos.pack.zst"));
```

```rust
let mut file = BufWriter::new(NewFile::create(pack)?);
let made = make(folder, &mut file)?;
file.into_inner().map_err(|error| named(pack, error.error()))?.keep()?;
```

`made.entries` has a line for each file, and `made.empty_folders` the folders that a pack cannot hold.

**4. Open the pack once**, when your program starts, keep it, and ask it for a name each time that you need one:

```rust,ignore
let mut photos = Pack::open(BufReader::new(File::open("photos.pack.zst")?))?;
let mut file = NewFile::create(Path::new("my-cat.jpg"))?;
photos.take("2026/cat.jpg", &mut file)?;
file.keep()?;
```

`take` writes as it reads, and compares at the end. After an error, forget what it wrote: here, the new file has no name before `keep`.

### Good to know

- A name is written from the folder, with `/` on every system. The pack itself goes outside of the folder.
- A link to a file counts as this file. What cannot go in, a link to a folder for example, is named, and no pack is made. An empty folder has nothing to give: it is named, and left out.
- One damaged file does not hurt the others. What comes out is compared with what went in, so a damaged pack gives an error, and never another picture.
- `zstd -d` opens the pack too, and gives the list, then all the files, one behind the other.

## Write a table of millions of rows

![The accountant gets eleven million orders in one table, where the server used to stop before the end.](export-table/cover.svg)

**The situation.** On the first of the month, the accountant wants all the orders of the shop, eleven million of them, in a table. Your program builds it in memory, takes 3 GB for it, and the server stops it. Here the rows go one by one from the database to a compressed file. The program holds a few megabytes, whatever the number of rows, and the file is almost four times smaller.

![A million rows go straight to a compressed file, one at a time, and a column is added up from it.](export-table/drawing.svg)

### Try it

A million rows, then the sum of a column, read back the same way:

```sh
export-table orders.csv.zst
```

```text
orders.csv.zst: 5242515 bytes for 1000000 rows
1000000 rows, 499984701.44 in all
```

Once opened, the table takes 19,577,831 bytes.

### In your project

**In one command:** [`cookbook add export-table`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zstd
```

**2. Copy [table.rs](export-table/table.rs), [new_file.rs](shared/new_file.rs) and [held_file.rs](shared/held_file.rs) in your folder `src`, and write your own columns.** The encoder is a `Write`: whatever writes to a file writes to it, a library for CSV or JSON too.

```rust
use std::borrow::Cow;
use std::io::{self, BufRead, Read, Write};

use bitcoin2050_zstd::CompressionLevel;
use bitcoin2050_zstd::stream::{read::Decoder, write::Encoder};
```

```rust
/// The encoder is a `Write`: whatever writes to a file writes to it, a CSV or JSON library too.
pub fn export<File: Write>(
    orders: impl IntoIterator<Item = Order>,
    file: File,
) -> io::Result<File> {
    let mut table = Encoder::new(file, CompressionLevel::DEFAULT);
    writeln!(table, "{TITLES}")?;
    for order in orders {
        writeln!(table, "{},{},{}", order.number, cell(&order.city), order.cents)?;
    }
    table.finish() // without it, the last rows are missing
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod new_file;
mod table;

use std::path::Path;

use new_file::NewFile;
use table::{Order, export};
```

**3. Call it** with the rows that your database gives, one after the other. The whole program is in [main.rs](export-table/main.rs):

```rust,ignore
let orders = [
    Order { number: 1001, city: "Lyon".to_owned(), cents: 4_990 },
    Order { number: 1002, city: "Porto".to_owned(), cents: 1_250 },
];
export(orders, NewFile::create(Path::new("orders.csv.zst"))?)?.keep()?;
```

`export` takes any iterator: give it the one of your database, and the million rows are never in memory together. `total`, in the same file, goes the other way, for a program that reads such a table.

### Good to know

- Forget `finish`, and the last rows are missing. Here, a table whose export stops half way never gets its name.
- What a customer typed goes in quotes when it has a comma or a quote in it, so that no column moves. A line end becomes a space, so that a row stays on its line: an address on two lines comes back on one. What starts with `=`, `+`, `-`, `@` or a tab gets a `'` in front, since a spreadsheet would run it.
- Excel does not open `.zst` files: `zstd -d orders.csv.zst` gives the table first.

## Send a smaller site from the server that you have

![The pages of a site travel in a small form, from the web server that you have, and open fast on a telephone.](pack-site/cover.svg)

**The situation.** Your site is a folder of pages, styles and scripts, and Nginx or Apache sends it. It is slow on a telephone: 2 MB for the first page. You do not write Rust, and you do not want to rent another server. Browsers have opened zstd since 2024, and an older one still gets the files as before.

**How it works.** You install one program on the server, `pack-site`: one file of 1 MB, a command like `gzip`. It writes a small copy beside each file of your site, `style.css.zst` beside `style.css`. Then a few lines of configuration tell your web server to send the small copy to the browsers that open it. The web server does not compress anything, so it needs no module.

![The files of a site are packed once; Nginx, Apache or Caddy send the small ones to the browsers that open them.](pack-site/drawing.svg)

### 1. Install the program

On the server, as you are used to with `ssh`. On Debian or Ubuntu:

```sh
sudo apt install -y build-essential curl git
curl https://sh.rustup.rs -sSf | sh -s -- -y
. "$HOME/.cargo/env"
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-zstd --bin pack-site
sudo cp ~/.cargo/bin/pack-site /usr/local/bin/
```

The second and third lines install Rust, which is only there to build the program: `rustup self uninstall` removes it afterwards. The server is small? Do this on any other Linux of the same kind, and copy the one file: `scp pack-site you@your-server:`.

### 2. Pack your site

Give it the folder of your site:

```sh
sudo pack-site /var/www/my-site
```

It says how much you gain:

```text
files: 5, 272768 bytes, 15246 once packed
written: 5, removed: 0
```

### 3. Tell your web server

**Nginx.** Two files to copy from [pack-site/nginx](pack-site/nginx), and one line to add.

[zstd-types.conf](pack-site/nginx/zstd-types.conf) goes in `/etc/nginx/conf.d/`. It says who opens zstd, and what kind each file is:

```nginx
# /etc/nginx/conf.d/zstd-types.conf

map $http_accept_encoding $packed {
    default "";
    "~*(^|,)\s*zstd\s*(,|$|;(?!\s*q=0(\.0*)?\s*(,|$)))" ".zst";
}
map $uri $page_encoding {
    default "";
    "~\.(css|html|js|json|map|mjs|svg|txt|wasm|xml)\.zst$" "zstd";
}
# Only pages in UTF-8 are packed. The others go out as before, and say themselves how their letters are written.
map $uri $page_type {
    default "application/octet-stream";
    "~\.css$" "text/css";
    "~\.css\.zst$" "text/css; charset=utf-8";
    "~\.html$" "text/html";
    "~\.html\.zst$" "text/html; charset=utf-8";
    "~\.m?js$" "text/javascript";
    "~\.m?js\.zst$" "text/javascript; charset=utf-8";
    "~\.(json|map)(\.zst)?$" "application/json";
    "~\.svg(\.zst)?$" "image/svg+xml";
    "~\.txt$" "text/plain";
    "~\.txt\.zst$" "text/plain; charset=utf-8";
    "~\.wasm(\.zst)?$" "application/wasm";
    "~\.xml(\.zst)?$" "application/xml";
}
```

[zstd-files.conf](pack-site/nginx/zstd-files.conf) goes in `/etc/nginx/snippets/`. It sends the small copy, or the file when there is none:

```nginx
# /etc/nginx/snippets/zstd-files.conf

location ~ \.(css|html|js|json|map|mjs|svg|txt|wasm|xml)$ {
    types {}
    default_type "";
    add_header Content-Type $page_type;
    add_header Content-Encoding $page_encoding;
    add_header Vary Accept-Encoding;
    try_files $uri$packed $uri =404;
}
```

Then open the file of your site, `/etc/nginx/sites-available/my-site`, and add the line `include` in its block `server`:

```text
server {
    server_name my-site.example;
    root /var/www/my-site;
    include snippets/zstd-files.conf;
    …
}
```

Check it, and start it:

```sh
sudo nginx -t && sudo systemctl reload nginx
```

**Apache**, on your server or on a shared hosting. Copy [.htaccess](pack-site/.htaccess) at the top of your site; if there is one already, add its lines at the end of yours. On most shared hostings, that is all.

On your own server, Apache reads no `.htaccess` until you say so: Debian and Ubuntu install it this way, and no error tells you. Say it at the end of the file of your site, `/etc/apache2/sites-available/my-site.conf`, below `</VirtualHost>`, so that it counts for HTTPS too. If this file has an `AllowOverride` with `FileInfo` or `All` already, leave it as it is:

```text
<Directory /var/www/my-site>
    AllowOverride FileInfo
</Directory>
```

Then turn two modules on, and start Apache again. Without them, nothing breaks: the site goes out as before.

```sh
sudo a2enmod rewrite headers && sudo systemctl restart apache2
```

Ask for a file of your site, and look for `Content-Encoding` in the answer:

```sh
curl -sI -H "Accept-Encoding: zstd" https://my-site.example/style.css
```

```text
HTTP/1.1 200 OK
…
Content-Encoding: zstd
…
```

It is not there? The small copies do not go out: Apache does not read your `.htaccess`, or one of the two modules is missing.

**Caddy** knows these files already. In your `Caddyfile`:

```text
file_server {
    precompressed zstd
}
```

### 4. Look at what a browser gets

```sh
curl -sI -H "Accept-Encoding: zstd" https://my-site.example/style.css
```

`content-encoding: zstd` must be there, and `content-type: text/css`. In a browser, open the tools of the developer, the tab Network: the column of the sizes has become smaller.

### 5. When you publish

Run `pack-site` again each time that the site changes: at the end of your deployment script, or every hour with `sudo crontab -e`:

```text
0 * * * * /usr/local/bin/pack-site /var/www/my-site
```

It packs what has changed, whatever the date of the file says, and takes away the copy of a page that is gone, or that has become a link. A page changed and not yet packed again would be shown as it was, so do not forget it.

### Good to know

- Pictures and videos are left alone: they are compressed already.
- An `export.json.zst` that people download goes out as it is, and stays yours. The program removes and writes over its own copies alone: it keeps their SHA-256 in a small file at the top of the site, `.pack-site`, and a file that is not in this list stays. Leave the list there. If it is lost, the old copies are named, and it is for you to remove them. The empty `.pack-site.lock` beside it makes a second round wait for the first one.
- Stop it when you like, in the middle too: the next round goes on. A visitor never gets half a page: one that changes while `pack-site` looks at it, by FTP for example, goes out as it is until the next round, and is named. A page whose transfer stops for more than a second passes for a whole one, so run it at the end of your publication rather than in the middle.
- A page that is not in UTF-8, on an old site, goes out as before, and is named. So does what a link shows, a page or a whole folder, and under Apache a page with `%`, `#` or `?` in its name.
- Pages are packed at level 19, slow to write and as fast to open. Do not go above: a browser refuses files that ask for more than 8 MB of memory.
- For the pages that a program makes, in PHP, Python or Node, take the next recipe. Both work together.
- One page that cannot be read does not stop the others: it is named at the end, and the command fails, so that your deployment script knows it.
- To do it from a program of yours, in Rust: `cargo add bitcoin2050-zstd bitcoin2050-primitives`, copy [site.rs](pack-site/site.rs) and [new_file.rs](shared/new_file.rs) and [held_file.rs](shared/held_file.rs), write `mod site;`, `mod new_file;` and `mod held_file;` at the top of yours, and look at [main.rs](pack-site/main.rs). `cookbook add pack-site` does it for you.

## Compress what your PHP, Python or Node server says

![A shop in PHP, Python or Node stays as it is, and its pages leave four times smaller.](zstd-proxy/cover.svg)

**The situation.** Your shop is in PHP, your API in Python, or your site in Node. Each page is made for one visitor, so nothing can be packed in advance, and you do not want to touch a program that works.

**How it works.** You install one program, `zstd-proxy`, on the same server. It stands between your web server and your program: Nginx gives it the request, it asks your program, and what comes back leaves compressed. Your program does not know that it is there.

![A small program stands in front of your server, and compresses its pages on their way.](zstd-proxy/drawing.svg)

### Try it on your computer

In the folder of the cookbook, a web server that comes with Python shows the folder `sample`. In a second terminal, the proxy stands in front of it:

```sh
python3 -m http.server 8000 --directory sample
```

```sh
zstd-proxy 127.0.0.1:8080 127.0.0.1:8000
```

In a third one, ask for the same file without zstd, then with it, and see how many bytes came:

```sh
curl -so /dev/null -w "%{size_download}\n" http://127.0.0.1:8080/access.log
curl -so /dev/null -w "%{size_download}\n" -H "Accept-Encoding: zstd" http://127.0.0.1:8080/access.log
```

The first one says `928006`, and the second one about `203000`: a little more or less from one time to the next, because the page is sent as it comes.

### 1. Install the program on your server

No Rust on the server yet? The first three lines of the [recipe above](#1-install-the-program) install it.

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-zstd --bin zstd-proxy
sudo cp ~/.cargo/bin/zstd-proxy /usr/local/bin/
```

### 2. Keep it running

It must start with the server. Copy [zstd-proxy.service](zstd-proxy/zstd-proxy.service) in `/etc/systemd/system/`, and change its two addresses if you need to: the one where the proxy listens, then the one of your program.

```text
[Unit]
Description=Compresses the pages of my site
After=network.target

[Service]
ExecStart=/usr/local/bin/zstd-proxy 127.0.0.1:8080 127.0.0.1:8000
Restart=always
DynamicUser=yes

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl daemon-reload && sudo systemctl enable --now zstd-proxy
```

### 3. Put it on the way

**Python or Node.** Your Nginx already sends the requests to your program, on the port 8000 or 3000. Send them to the proxy instead. In the file of your site:

```text
location / {
    proxy_pass http://127.0.0.1:8080;    # it was http://127.0.0.1:8000
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $remote_addr;
}
```

With `proxy_http_version 1.1`, a page that your program did not finish is told from a whole one. The last line is the address of the visitor, that your program reads in the header `X-Forwarded-For`. Without it, Nginx passes on what the visitor wrote there, which may be the address of anybody. Caddy does both by itself.

**PHP behind Nginx.** Here Nginx speaks to PHP itself, so the site is cut in two: what the visitors reach, then your site as it was, which only the proxy reaches. The whole file is [my-site.conf](zstd-proxy/nginx/my-site.conf). In the second block, keep your own lines: the first one, `listen`, changes, and the two that begin with `set_real_ip_from` and `real_ip_header` are new.

```nginx
# What the visitors reach. Keep the certificate and the names that you have.
server {
    listen 80;
    server_name my-site.example;

    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_http_version 1.1;    # in HTTP/1.0, a page that was cut looks whole
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-Proto $scheme;
        # The address of the visitor. Without this line, they could write any other one.
        proxy_set_header X-Forwarded-For $remote_addr;
    }
}

# Your site, as it was, but for the first line: only the proxy reaches it.
server {
    listen 127.0.0.1:8000;
    server_name my-site.example;
    root /var/www/my-site;
    index index.php;

    # The address that the first block wrote, and not that of the proxy, in your logs and in PHP.
    set_real_ip_from 127.0.0.1;
    real_ip_header X-Forwarded-For;

    location ~ \.php$ {
        include snippets/fastcgi-php.conf;
        fastcgi_pass unix:/run/php/php-fpm.sock;
    }
}
```

**PHP behind Apache.** Let Apache listen on `127.0.0.1:8000`, in `ports.conf` and in the file of your site, and put Nginx or Caddy in front, as above.

Then check it, and start it:

```sh
sudo nginx -t && sudo systemctl reload nginx
curl -sI -H "Accept-Encoding: zstd" https://my-site.example/
```

`content-encoding: zstd` must be there.

### In a server of yours, written in Rust

**In one command:** [`cookbook add zstd-proxy`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

An answer that is made as it leaves, the rows of a report or events one after the other, is compressed on its way.

**1. Add the crates**, with `cargo add bitcoin2050-zstd bitcoin2050-timed-stream`.

**2. Copy [http.rs](zstd-proxy/http.rs) and [web.rs](shared/web.rs) in your folder `src`.** `ChunkedWriter`, in the first one, cuts an answer whose length nobody knows yet, as HTTP/1.1 wants it. The second one is what the first reads with.

At the top of your `main.rs`:

```rust,ignore
mod http;
mod web;

use std::io::{self, BufWriter, Write};
use std::net::TcpListener;

use bitcoin2050_zstd::stream::write::Encoder;
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};
use http::ChunkedWriter;
use web::{Request, Visitor};

const WINDOW_LOG: u32 = 19;
```

**3. Read what the browser asks, then give each line to the encoder, and `flush`**: it leaves at once, and the browser shows it. This one opens zstd: `request.header("accept-encoding")` has `zstd` in it, and [accept.rs](shared/accept.rs) reads it as it must be read.

```rust,ignore
let listener = TcpListener::bind("127.0.0.1:8080")?;
let visitor = Visitor::new(listener.accept()?.0);
let request = Request::read(&visitor)?;
println!("{} {}", request.method, request.path);

let headers = "Content-Type: text/csv\r\nContent-Encoding: zstd\r\nTransfer-Encoding: chunked\r\nConnection: close";
write!(&visitor, "HTTP/1.1 200 OK\r\n{headers}\r\n\r\n")?;

let mut parameters = CompressionParameters::new(CompressionLevel::DEFAULT);
parameters.set(CompressionParameter::WindowLog(Some(WINDOW_LOG))).map_err(io::Error::other)?;
let output = ChunkedWriter::new(BufWriter::new(&visitor), true);
let mut encoder = Encoder::with_parameters(output, &parameters);
for row in 1..=1_000 {
    writeln!(encoder, "{row},Lyon,4990")?;
    encoder.flush()?;
}
encoder.finish()?.finish()?;
visitor.end()?;
```

Without `finish`, twice, the browser knows that the answer was cut. Without the request read first, and `visitor.end()` at the end, it may lose the last rows: a connection that is closed on something that nobody has read is cut, with what was still on its way. The proxy itself, that reads the answer of another server and passes it on, is `compress_answer` in [main.rs](zstd-proxy/main.rs).

### Good to know

- What your server already compresses, pictures, `.xlsx` and `.docx` files, an `export.json.zst` to download, and answers under 500 bytes pass as they are. So do WebSockets and files sent by a visitor.
- When it is opened to the network, with nobody in front, it writes the address of the visitor in `X-Forwarded-For` itself, and takes away what they wrote there and in the headers like it.
- A form or a file is kept on the disk until it is whole, and your server hears of it only then, with its length: half of a form never passes for all of it, and a slow visitor takes no place there. All of them together have 2 GB, `MOST_WAITING_BYTES`.
- One connection carries one request, and one that two servers could read in two ways gets `400 Bad Request`: this is how somebody hides a second request, with an address of their choice, behind the first one.
- It encrypts nothing, so it only listens on `127.0.0.1`, behind Nginx, Apache or Caddy, and refuses another address unless you add `--open-to-the-network`. No HTTPS in front yet? [Ten minutes](#put-your-server-on-the-internet).
- The name that the browser called, in the header `Host`, reaches your server as it came. One that answers to its own names alone, as Django with `ALLOWED_HOSTS`, still does.
- Your server falls without a word, or says what is no HTTP? The visitor gets `502 Bad Gateway`, and not an empty page.
- A visitor who sends one letter from time to time, for ever, is let go after ten seconds, and one who takes nothing of the page after a minute.
- A page on its way takes 2.5 MB of memory. There are 500 at once at most, `MOST_BROWSERS`: one more, and the visitor who has moved nothing for the longest time gives their place.
- Do not compress a page that holds a secret beside a text chosen by a stranger: its size would tell something about the secret. A page with `Cache-Control: no-transform` is left alone, however your server writes it.

## Answer with smaller pages, from your own server

![Each browser gets the page in the form that it opens, and the largest answer no longer takes four seconds.](serve-pages/cover.svg)

**The situation.** You write a server in Rust: a few pages, and an API that answers in JSON. Half of the visitors are on a telephone, and the largest answer, 900 KB, takes four seconds to arrive. Browsers have opened zstd since 2024. The pages are compressed once, when the server starts; the answers of the API at each request, which takes less time than sending what it saves.

![A page is compressed once when the server starts; browsers that open zstd get the small one, the others the page.](serve-pages/drawing.svg)

### Try it

```sh
serve-pages sample
```

In a second terminal, ask for a page without zstd, then with it, and see how many bytes came. Then for an answer that is made at each request:

```sh
curl -so /dev/null -w "%{size_download}\n" http://127.0.0.1:8080/access.log
curl -so /dev/null -w "%{size_download}\n" -H "Accept-Encoding: zstd" http://127.0.0.1:8080/access.log
curl http://127.0.0.1:8080/pages.json
```

The first two say `928006`, then `146069`.

### In your project

**In one command:** [`cookbook add serve-pages`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zstd
```

**2. Copy [pages.rs](serve-pages/pages.rs), [accept.rs](shared/accept.rs), [new_file.rs](shared/new_file.rs) and [held_file.rs](shared/held_file.rs) in your folder `src`.** A page has two forms, and each browser gets the one that it opens. Here is what makes them:

```rust
/// For a file, at `PAGE_LEVEL`.
pub fn of_a_file(content_type: &'static str, plain: Vec<u8>) -> io::Result<Self> {
    let level = CompressionLevel::new(PAGE_LEVEL).map_err(io::Error::other)?;
    Ok(Self::packed_at(level, content_type, plain))
}

/// For an answer that you make for one visitor: level 3 takes a few microseconds for each kilobyte.
pub fn made_now(content_type: &'static str, plain: Vec<u8>) -> Self {
    Self::packed_at(CompressionLevel::DEFAULT, content_type, plain)
}

fn packed_at(level: CompressionLevel, content_type: &'static str, plain: Vec<u8>) -> Self {
    let packed = compress(&plain, &EncoderOptions::new(level));
    let packed = (packed.len() < plain.len()).then_some(packed);
    Self { content_type, plain, packed }
}
```

At the top of your `main.rs`:

```rust,ignore
mod accept;
mod held_file;
mod new_file;
mod pages;

use std::path::Path;

use pages::{Page, load};
```

**3. Call it.** `load` reads the folder when the server starts, and gives each page under the path that a browser asks for. Whatever library brings you the requests, a page goes out like this:

```rust,ignore
let pages = load(Path::new("/var/www/my-site"))?;
let page = pages.get("/style.css").ok_or("404: no such page")?;

// What the browser said in its header `Accept-Encoding`.
let (headers, content) = page.for_browser("gzip, br, zstd");
```

Answer 200 with these headers and this content. An answer of your API, that is made at each request, goes through `made_now`, then ends in the same way:

```rust,ignore
let orders = Page::made_now("application/json", br#"[{"order":1001}]"#.to_vec());
let (headers, content) = orders.for_browser("gzip, br, zstd");
```

The whole server is in [main.rs](serve-pages/main.rs).

**4. Put it on the Internet**, [behind Nginx or Caddy](#put-your-server-on-the-internet). They call the program by the name of your site: give it this name, after its address.

```sh
serve-pages /var/www/my-site 127.0.0.1:8080 my-site.example
```

### Good to know

- Why it wants this name: somebody who owns a site can make its name lead to 127.0.0.1 for an instant (DNS rebinding), and their page, open in your browser, would read the site that you are still writing. The browser says the name that it called. Any other than an address, `localhost` or yours gets `421 Misdirected Request`. In your own server, `for_names`, in [web.rs](shared/web.rs), does it.
- The header `Vary: Accept-Encoding` is not to be forgotten: a cache on the way would give the small form to a browser that does not open it.
- Do not go above level 19 for the web. A browser refuses files that ask for more than 8 MB of memory, and level 20 may.
- Files whose name starts with a point, `.env` or `.git`, are not served, nor is what a link shows of the rest of the disk.
- Do not compress an answer that holds a secret beside a text chosen by a stranger: its size would tell something about the secret.
- An answer that is too long to be made whole, or that comes in pieces? See [zstd-proxy](#in-a-server-of-yours-written-in-rust).

## Take files from strangers

![The report of a customer is taken, and a file of 9 KB that hides 300 MB is stopped before it fills the disk.](receive-uploads/cover.svg)

**The situation.** Your customers send you their reports, compressed, through a page of your site. One day somebody sends a file of 9 KB. Your server opens it, and it becomes 300 MB, then another one, and the disk is full: this is a zip bomb, and it needs no skill. You want to take the true reports, and to stop the others before they do harm.

![A file from a stranger is opened as it arrives; one that would fill the disk is stopped.](receive-uploads/drawing.svg)

### Try it

The recipe is a small web server. Start it:

```sh
receive-uploads inbox
```

From another terminal, send it a report, then a text that is not compressed at all, then a bomb, 300 MB of zeros in 9 KB:

```sh
mkdir -p to-send && cp sample/access.log to-send && head -c 300000000 /dev/zero > to-send/bomb
compress-files pack 9 to-send/access.log to-send/bomb
curl --data-binary @to-send/access.log.zst http://127.0.0.1:8080/
curl --data-binary @sample/chain.txt http://127.0.0.1:8080/
curl --data-binary @to-send/bomb.zst http://127.0.0.1:8080/
```

```text
to-send/access.log.zst: 166901 bytes instead of 928006
to-send/bomb.zst: 9179 bytes instead of 300000000
928006 bytes are in upload-2026-12-27-101502-5f3a9c0e7b21d846
this is not a zstd file
this file takes too much room once opened
```

### In your project

**In one command:** [`cookbook add receive-uploads`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zstd
```

**2. Copy [receive.rs](receive-uploads/receive.rs), [new_file.rs](shared/new_file.rs), [days.rs](shared/days.rs) and [held_file.rs](shared/held_file.rs) in your folder `src`**, and change these three limits, and `MAX_FILES`, how many files there may be:

```rust
/// What one file may take on the disk once opened. 9 KB can open into 300 MB.
pub const MAX_OPENED_BYTES: u64 = 200_000_000;
/// What all of them may take together. Move them elsewhere, and there is room again.
const MAX_INBOX_BYTES: u64 = 10_000_000_000;
/// What opening one may take in memory: enough for the files that `zstd` writes up to level 19.
const MAX_WINDOW_BYTES: u64 = 8 << 20;
```

```rust
fn write_opened(&self, upload: impl Read, path: &Path) -> io::Result<u64> {
    let limits = DecoderLimits::new(MAX_WINDOW_BYTES, MAX_OPENED_BYTES);
    let place = Place { inbox: self, room: Room::default() };
    let arriving = Arriving { file: NewFile::create_private(path)?, bytes: 0, place };
    let mut arriving = BufWriter::with_capacity(PIECE_BYTES, arriving);
    let bytes = io::copy(&mut Decoder::with_limits(upload, limits), &mut arriving)?;
    let Arriving { file, mut place, .. } =
        arriving.into_inner().map_err(IntoInnerError::into_error)?;
    place.make_room_for(bytes)?; // for a file of no byte, that asked for nothing yet
    file.keep()?;
    place.keep();
    Ok(bytes)
}
```

At the top of your `main.rs`:

```rust,ignore
mod days;
mod held_file;
mod new_file;
mod receive;

use std::fs::File;
use std::path::Path;

use receive::Inbox;
```

**3. Open the folder when your server starts**, and give it each upload, as it arrives. `receive` takes anything that gives bytes, a `Read`: the body of a request in your web framework, a connection, a file. It opens the upload while it arrives, so a bomb is stopped at the limit and not after:

```rust,ignore
let inbox = Inbox::open(Path::new("inbox"))?;

let body = File::open("report.csv.zst")?; // yours is the body of the request
match inbox.receive(body) {
    Ok((path, bytes)) => println!("201: {bytes} bytes are in {}", path.display()),
    Err(refusal) => println!("{refusal}"),
}
```

The whole server is in [main.rs](receive-uploads/main.rs). It reads the requests with [web.rs](shared/web.rs), the small web server of this book, and gives each `Refusal` its number, 400, 413 or 507.

**4. Put it on the Internet**, [behind Nginx or Caddy](#put-your-server-on-the-internet).

### Good to know

- The name on the disk is chosen by the server, and never by the client: `../../` in a name is an old trick. It is the date, the time and a number drawn at random, so the names are in the order of time, and none is given twice, even when you moved the first files elsewhere.
- The file has its name once it is whole. If the client leaves before, nothing stays.
- A thousand files that are each within the limits would fill the disk together. The inbox takes 10 GB at most, and 10,000 files: move what you have read elsewhere, `find inbox -name 'upload-*' ! -name '*.unfinished' -exec mv {} read/ ';'`, that leaves those that are still arriving, and there is room again a second later. The empty file `lock` stays: it keeps a second server out of this inbox. What a visitor announces takes no room, only what they have sent, and a file of one byte counts for the 4 KB that it takes on the disk.
- A program may send a file that it has not counted, in pieces, as `curl -X POST -T -` does: it is taken in the same way. One that was cut on its way gets `400 Bad Request`, with the reason, and nothing of it is kept.
- One upload is 20 MB at most on the connection, the limit of `main.rs`. A slow line has all the time that it needs, from 20 KB a second. Whoever sends less is let go, and when 500 visitors are there at once, whoever has been silent for the longest time gives their place to the next one.
- A file made with `zstd --ultra -22` or `--long` is refused if it holds more than 8 MB once opened, or if it was made through a pipe, even a small one: opening it would take too much memory. The answer says so, and what to do.
- Who sent it? A stranger, by definition. When it is a program of a customer, let it sign what it sends: [signed messages](../primitives/README.md#take-messages-only-from-who-knows-the-secret).

## Put your server on the Internet

`serve-pages`, `receive-uploads`, `zstd-proxy`, or a server of yours: each speaks to its own computer alone, on `127.0.0.1`, and refuses another address. Whoever is on the way between a visitor and you would read and change everything. HTTPS prevents it, and a web server that everybody knows does it for you: Caddy, or Nginx.

You need a server with a public address, and a name, `my-site.example`, that leads to it.

### 1. Install the program, and let it start with the server

On the server, with the name of your program; here, `receive-uploads`. For `serve-pages`, the name of your site comes after its address, [as its page says](#answer-with-smaller-pages-from-your-own-server). No Rust there yet? The first three lines of [pack-site](#1-install-the-program) install it.

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-zstd --bin receive-uploads
sudo cp ~/.cargo/bin/receive-uploads /usr/local/bin/
```

Then one file for `systemd`; here is [receive-uploads.service](receive-uploads/receive-uploads.service), for `/etc/systemd/system/`. The program runs under a user of its own, who sees nothing but the folder of the uploads, `/var/lib/uploads`:

```text
[Unit]
Description=Takes the reports of my customers
After=network.target

[Service]
ExecStart=/usr/local/bin/receive-uploads /var/lib/uploads 127.0.0.1:8080
Restart=always
DynamicUser=yes
StateDirectory=uploads
ProtectSystem=strict
ProtectHome=yes
NoNewPrivileges=yes

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl daemon-reload && sudo systemctl enable --now receive-uploads
```

### 2. With Caddy

`sudo apt install -y caddy`, then the whole of `/etc/caddy/Caddyfile`, which is [here](shared/Caddyfile):

```text
my-site.example {
    reverse_proxy 127.0.0.1:8080
    request_body {
        max_size 20MB
    }
}
```

```sh
sudo systemctl reload caddy
```

That is all: Caddy asks for the certificate by itself, renews it, and sends to HTTPS those who come without it.

### 3. Or with Nginx

First the certificate, that `certbot` renews by itself:

```sh
sudo apt install -y nginx certbot python3-certbot-nginx
sudo certbot certonly --nginx -d my-site.example --deploy-hook "systemctl reload nginx"
```

Then [my-program.conf](shared/nginx/my-program.conf), in `/etc/nginx/sites-available/`. Change the name `my-site.example`, in the four places where it is:

```nginx
# Twenty requests at a time from one address, and not a thousand.
limit_conn_zone $binary_remote_addr zone=visitors:10m;

# Whoever comes without HTTPS is sent to it.
server {
    listen 80;
    listen [::]:80;
    server_name my-site.example;
    return 301 https://$host$request_uri;
}

server {
    listen 443 ssl;
    listen [::]:443 ssl;
    server_name my-site.example;
    ssl_certificate /etc/letsencrypt/live/my-site.example/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/my-site.example/privkey.pem;
    ssl_protocols TLSv1.2 TLSv1.3;
    add_header Strict-Transport-Security "max-age=31536000" always;

    limit_conn visitors 20;
    # The largest file that a visitor may send. The program has its own limit too.
    client_max_body_size 20m;

    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_http_version 1.1;    # in HTTP/1.0, a page that was cut looks whole
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $remote_addr;
        proxy_set_header X-Forwarded-Proto $scheme;
    }
}
```

```sh
sudo ln -s /etc/nginx/sites-available/my-program.conf /etc/nginx/sites-enabled/
sudo nginx -t && sudo systemctl reload nginx
```

### 4. Look

```sh
curl -I http://my-site.example/
curl -I https://my-site.example/
```

The first one says `301` or `308`, and leads to the second one. From another computer, `curl http://my-site.example:8080/` must find nobody.

## Send messages as they come, to those that you chose

![Forty funds follow the prices of a market as they come, and one that stopped paying gets nothing any more.](live-prices/cover.svg)

**The situation.** You sell the prices of a market to forty small funds. Each trade is a hundred bytes of JSON, a hundred a second, and each fund follows them from its own office: 34 GB a day on your line for all of them together, for messages that say nearly the same thing. And one evening a fund stops paying, but still has the address, which it gives to others.

**How it works.** The messages go in one compressed stream, where each one uses those before it. The stream goes in an encrypted call. At the start of the call, each end proves who it is with its own key: the fund knows that it is really you, and you know which fund it is.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM and X25519, or take the secrets from one of the two computers during the call. The signatures rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![Trades that look alike go in one compressed and encrypted call; who listens reads nothing, and who is not in the list is refused.](live-prices/drawing.svg)

### Try it

A server, a follower, and somebody on the way who tries everything, all in one program:

```sh
live-prices
```

```text
10000 trades: 1033890 bytes
encrypted, on the line: more than 4× less
ana follows:                10000 trades came
somebody listens:           they read nothing
they change one bit:        the call ends, without a price
they say it all again:      let in 0 times
they stand in the middle:   another key answers, or a program of another name, or somebody stands in the middle
they call with their key:   the other end does not let us in: is our public key in its list, and are the two clocks right?
ana follows again:          10000 trades came
```

Then for real. Each end makes its two keys, and gives the public one to the other:

```sh
live-prices new-keys market
live-prices new-keys ana
mkdir -p followers && cp ana.public followers
live-prices serve 127.0.0.1:7100 market.secret followers
```

In a second terminal, Ana follows, until you press Ctrl-C:

```sh
live-prices follow 127.0.0.1:7100 ana.secret market.public
```

Now remove `followers/ana.public`: within a tenth of a second she gets nothing more, and she cannot come back.

### In your project

**In one command:** [`cookbook add live-prices`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-zstd
cargo add bitcoin2050-private-line --features fast-signatures
```

**2. Copy [prices.rs](live-prices/prices.rs) and [command.rs](shared/command.rs) in your folder `src`**, and write the name of your program in `PURPOSE`. It compresses, and the call is that of the crate `private-line`:

```rust
/// Sends all the messages that are ready, each on one line. Without `flush`, they would wait for others.
pub fn send(&mut self, messages: &[String]) -> Result<(), Box<dyn Error>> {
    if messages.is_empty() {
        return Ok(()); // a moment when nothing is new
    }
    // Known here, by name, and not at the other end by a call that falls.
    if let Some(refused) = messages.iter().find(|message| !fits_on_a_line(message)) {
        let start: String = refused.chars().take(40).collect();
        let limit = format!("{LONGEST_MESSAGE_BYTES} bytes at most, on one line");
        return Err(format!("a message of {} bytes, {start:?}…: {limit}", refused.len()).into());
    }
    for message in messages {
        writeln!(self.encoder, "{message}")?;
    }
    self.encoder.flush()?;
    let packed = std::mem::take(self.encoder.get_mut());
    Ok(self.follower.say("prices", &packed)?)
}
```

At the top of your `main.rs`:

```rust,ignore
mod command;
mod prices;

use std::error::Error;
use std::io::Write;
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use bitcoin2050_private_line::{
    Caller, Door, KnownPeer, OwnKey, PeopleInFolder, read_person, serve,
};

use command::{Outcome, output, say};
use prices::{Follower, MOST_CALLS_EACH, PURPOSE, Places, PriceSender};

const PAUSE: Duration = Duration::from_millis(100);
```

**3. On the server**, open the door to those whose key is in the folder, and send them what you have. Both sides are in [main.rs](live-prices/main.rs):

```rust,ignore
let followers = PeopleInFolder::new("followers")?;
let door = Door::new(PURPOSE, OwnKey::from_file("market.secret")?, followers)?;
serve_prices(&TcpListener::bind("127.0.0.1:7100")?, door)?;
```

```rust
fn serve_prices(listener: &TcpListener, door: Door) -> std::io::Result<()> {
    let (door, places) = (Arc::new(door), Places::default());
    let same_door = Arc::clone(&door);
    serve(listener, &same_door, move |caller, follower| match follower {
        Ok(mut follower) => {
            let name = follower.person().name.clone();
            let Some(_place) = places.take(follower.person()) else {
                say(format!("{name} has {MOST_CALLS_EACH} calls already, and wants one more"));
                let advice = format!("this key has {MOST_CALLS_EACH} calls already: end one first");
                follower.decline(&advice).ok(); // or they have left
                return;
            };
            say(format!("{name} follows"));
            let error = send_prices(follower, &door);
            say(format!("{name} no longer follows: {error}"));
        }
        Err(error) => say(format!("{caller}: {error}")),
    })
}
```

`send_prices` is the loop that you write again for your own messages. **Keep its question, `door.still_lets_in(&person)`, before each of them**: the door looks at the folder when somebody calls, and never again by itself. Without the question, a customer whose key you removed receives everything until they hang up:

```rust
/// For as long as the follower stays, and as its key is in the folder. It gives why this ended.
fn send_prices(follower: KnownPeer, door: &Door) -> Box<dyn Error> {
    let person = follower.person().clone();
    let mut sender = match PriceSender::new(follower) {
        Ok(sender) => sender,
        Err(error) => return error,
    };
    for tick in 0.. {
        match door.still_lets_in(&person) {
            Ok(true) => {}
            Ok(false) => return "its key is no longer in the folder".into(),
            Err(error) => return error.into(),
        }
        if let Err(error) = sender.send(&trades_of(tick)) {
            return error;
        }
        thread::sleep(PAUSE);
    }
    "there is nothing more to send".into()
}
```

`trades_of(tick)` is yours, and gives a `Vec<String>`: what is new since the last time, one message a line.

**4. On the other side**, call, and take the messages one after the other:

```rust,ignore
let caller = Caller::new(PURPOSE, OwnKey::from_file("ana.secret")?);
let server = caller.call("127.0.0.1:7100", &read_person("market.public")?)?;
print_prices(Follower::new(server)?)?;
```

`print_prices` prints each message as it comes: put what your program does with it in this loop.

```rust
fn print_prices(mut follower: Follower) -> Outcome {
    let mut output = output();
    while let Some(message) = follower.next_message()? {
        writeln!(output, "{message}")?;
        output.flush()?;
    }
    Ok(())
}
```

`Outcome` and `output` are in [command.rs](shared/command.rs). The second one ends the program without a word when nobody reads any more.

### Good to know

- Made to resist quantum computers: the secret of each call comes out of ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519, and the signatures are those of SHRINCS. See [what such a computer would see](../private-line/README.md#what-a-quantum-computer-would-see).
- **On the computer that calls**, that of each follower, here Ana, beside `ana.secret`, comes `ana.day-….secret`: the keys that a program signs once or twice a day, in a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and in five to seven times as long without it. Keep both files out of your copies. The one that waits for the calls has `market.secret` alone.
- Send together all that is ready. Each `send` costs 36 bytes of encryption, whatever its size: ten messages in one pay them once. With nothing to send, it sends nothing.
- One message has 4,096 bytes at most, on one line: `send` refuses another one, and says which. Each side looks 256 KB back, `WINDOW_LOG`. For each follower, the server holds a megabyte.
- Do not mix a password with text that a stranger chooses in the same stream: the size of what you send would tell something about it.
- A key by fund, so that one is taken away without the others. If your own is stolen, make new ones, and give your public key again to each of them.
- A key may have four calls at once, `MOST_CALLS_EACH`: a program that calls again and again, or a key that is lent, does not take the places of the others. The server has 256 in all: `Server` of the crate `private-line` takes another number, with `most_calls`.
- For the prices on a page, in a browser, take HTTPS and [zstd-proxy](#compress-what-your-php-python-or-node-server-says), which passes them on as they come.

## Shrink messages of a few hundred bytes

![The orders of a shop reach its warehouse small and sealed, and whoever runs the queue in between reads nothing.](small-messages/cover.svg)

**The situation.** Each order of your shop goes to the warehouse through a queue in the cloud: forty million messages a month of 280 bytes, and the bill counts each gigabyte three times, in, out and kept. Alone, such a message hardly gets smaller: it has nothing to repeat. And whoever runs the queue can read who bought what, and write an order that nobody made.

**How it works.** The program learns from a few thousand messages of the past what the next ones will share, and keeps it in a dictionary, a file that both ends hold. Each message is made small with it, then sealed with a key that the two ends alone have, and that changes as it goes.

**In thirty years**: still closed. The key that the two ends share is 32 bytes at random that you carry yourself; as far as is known, a quantum computer would only try faster, and still need far too many tries to open a message without it. But both ends have it: to show somebody else who wrote an order, [sign it](../shrincs/README.md#sign-the-files-that-you-publish).

![A small message becomes five times smaller with a dictionary, then it is sealed: whoever holds the queue reads nothing, and changes nothing.](small-messages/drawing.svg)

### Try it

Ten thousand orders, then all that the one who holds the queue can try:

```sh
small-messages
```

```text
10000 orders: 2793762 bytes of JSON, 824661 sent
they read the queue:                  noise
they change one bit:                  refused, changed on the way, or not from the other end
they write an order of their own:     refused, changed on the way, or not from the other end
the true order comes:                 opened
they send the same one again:         refused, it came already
```

How much would you gain with yours? Put a few thousand messages in a file, one a line. Under a thousand, the program tells you that it is too few to learn from:

```sh
small-messages learn my-messages.txt my.dictionary
small-messages try my-messages.txt my.dictionary
```

### In your project

**In one command:** [`cookbook add small-messages`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Learn from your own messages**, as above: `my.dictionary` goes to both ends.

**2. Make the first key of the line**, once, in a file for each end. Carry the second one to the receiver yourself, and leave no copy of it behind:

```sh
small-messages pair sender.line receiver.line
```

There, type `chmod 600 receiver.line`: a line that the other accounts of the computer can read is refused.

**3. Add the crates.**

```sh
cargo add bitcoin2050-zstd bitcoin2050-primitives getrandom
cargo add chacha20poly1305 --no-default-features --features alloc,zeroize
cargo add zeroize --no-default-features --features alloc
```

**4. Copy [messages.rs](small-messages/messages.rs)** and what it needs: [new_file.rs](shared/new_file.rs) with [held_file.rs](shared/held_file.rs), and for the seal [sealed.rs](shared/sealed.rs) and [key_files.rs](shared/key_files.rs):

```rust
/// What goes in the queue. A message that the receiver would refuse is refused here, while you still have it.
pub fn pack(&mut self, message: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    if message.len() as u64 > MAX_MESSAGE_BYTES {
        let bytes = message.len();
        return Err(format!("a message of {bytes} bytes, {MAX_MESSAGE_BYTES} at most").into());
    }
    let mut packed = Vec::new();
    self.compressor.compress_with_dictionary_into(message, &self.dictionary, &mut packed);
    // Should the file of the line be put back as it was, with a snapshot of the server, its numbers come again. No message is sealed twice in
    // the same way all the same.
    let mut salt = [0; SALT_BYTES];
    getrandom::fill(&mut salt)?;
    Ok(self.sealer.seal_salted(salt, &[&self.mark[..], &packed].concat())?)
}
```

```rust
/// The message, if it comes from the sender, as it was sent, for the first time.
pub fn open(&mut self, sealed: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let content = self.opener.open(sealed)?;
    let packed = content.strip_prefix(&self.mark).ok_or(
        "packed with another dictionary than the one here: give both ends the same file",
    )?;
    let mut message = Vec::new();
    self.decoder.decompress_into(packed, Some(&self.dictionary), &mut message)?;
    Ok(message)
}
```

At the top of your `main.rs`:

```rust,ignore
extern crate alloc;

mod held_file;
mod key_files;
mod messages;
mod new_file;
mod sealed;

use std::fs;
use std::path::Path;

use messages::{Receiver, Sender};
```

**5. Keep one `Sender` for the life of your program**, on the side that writes in the queue. It reads the dictionary once, and `sender.line` says how far it went:

```rust,ignore
let dictionary = fs::read("my.dictionary")?;
let mut sender = Sender::new(&dictionary, Path::new("sender.line"))?;
let sealed = sender.pack(br#"{"order":1001,"city":"Lyon","cents":4990}"#)?;
```

**6. Keep one `Receiver`** on the other side. After each batch, once its orders are in your database, `keep` writes how far it went:

```rust,ignore
let dictionary = fs::read("my.dictionary")?;
let mut receiver = Receiver::new(&dictionary, Path::new("receiver.line"))?;
let message = receiver.open(&sealed)?;
// Write the order in your database here, then:
receiver.keep()?;
```

[demonstration.rs](small-messages/demonstration.rs) plays both ends, and [main.rs](small-messages/main.rs) has the commands.

### Good to know

- The number, what is drawn at random and the seal take 27 bytes of each message. Under a hundred bytes, put several messages in one.
- A message has 64 KB at most, `MAX_MESSAGE_BYTES`: the receiver opens no more, and `pack` refuses a longer one before it leaves.
- The queue may lose messages, bring them twice or mix them: one that comes after a thousand others, `MOST_LATE`, is still taken, and each is taken once. After that it counts as lost. A longer wait takes more late ones, and leaves more to a thief.
- One line for each sender. Two programs never seal with the same file: the second one is refused.
- The sender was put back as it was last week, with a snapshot of its server? The receiver has seen these numbers, and says `it came already`: make a new line with `pair`. Nobody has read anything meanwhile, because each message is sealed with seven bytes drawn at random.
- Whoever steals the sender finds its present key, and does not read what was sent before. Whoever steals the receiver opens the last two hundred messages or so, or the last thousand if one of them is still waited for, and nothing older. Make a new line with `pair`, and that one is worth nothing any more.
- The dictionary holds pieces of the messages that it learned from: do not teach it a secret. And the size of a message can still be seen.
- Both ends must hold the very same dictionary. Each message carries four bytes of its SHA-256, in the place of the number that zstd writes: a receiver whose copy has lost one byte refuses them all, and reads none as something else. Stop there, without `keep`, put the right file back and start again: the same messages open. To change yours, see the next recipe.
- The queue is on your own computer? Leave the seal out, and not the four bytes in front of `packed`: the queue holds 555 KB in place of 825.

## Change the dictionary, keep the old records

![The orders of this year get small again with a new dictionary, and thirty million old ones open as before.](change-dictionary/cover.svg)

**The situation.** Thirty million orders sleep in your database, each compressed with a dictionary, five times smaller. A year later, the orders have other fields: the dictionary no longer helps, and the new ones take three times the room. Packing thirty million records again would take a weekend with the shop closed. There is no need: a new dictionary serves the new records, and the old one stays for the old ones.

![Each record says the number of its dictionary, so that the old records are still read after a new one.](change-dictionary/drawing.svg)

### Try it

Two years of a shop. The folder keeps the dictionaries:

```sh
change-dictionary dictionaries
```

```text
a record of 2026: 120 bytes, then 34
the record of 2025 still opens
```

With your own records, one a line in a file, a thousand or more. With fewer, the program says so, since all the new records take this dictionary:

```sh
change-dictionary learn my-dictionaries my-records.txt
```

### In your project

**In one command:** [`cookbook add change-dictionary`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-zstd bitcoin2050-primitives
```

**2. Copy [records.rs](change-dictionary/records.rs), [new_file.rs](shared/new_file.rs) and [held_file.rs](shared/held_file.rs) in your folder `src`.** New records take the last dictionary. Each says the number of its own, and the right one is found by itself:

```rust
/// A record that `open_record` would refuse is refused here, while you still have it.
pub fn pack(&mut self, record: &[u8]) -> Result<Vec<u8>, String> {
    if record.len() as u64 > MAX_RECORD_BYTES {
        return Err(format!("a record of {} bytes, {MAX_RECORD_BYTES} at most", record.len()));
    }
    let mut packed = Vec::new();
    self.compressor.compress_with_dictionary_into(record, &self.newest, &mut packed);
    Ok(packed)
}

/// Opens a record of any year.
pub fn open_record(&self, packed: &[u8]) -> Result<Vec<u8>, DecodeError> {
    decompress_with_set(packed, &DecoderLimits::for_output(MAX_RECORD_BYTES), &self.every)
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod new_file;
mod records;

use std::path::Path;

use records::Records;
```

**3. Open the folder** when your program starts, then use it for all your records, as [main.rs](change-dictionary/main.rs) does. `change-dictionary learn my-dictionaries my-records.txt` has put a first dictionary in it:

```rust,ignore
let mut records = Records::open(Path::new("my-dictionaries"))?;
let packed = records.pack(br#"{"order":1001,"city":"Lyon"}"#)?;
let again = records.open_record(&packed)?;
```

Keep `packed` in your database. When your records change, `learn` a new dictionary and open the folder again: the old records still open.

### Good to know

- Never remove a dictionary while one of its records may come back: that record would be lost. Save the folder with the database.
- Each dictionary ends with the start of its SHA-256. When the disk has damaged one, the folder does not open, and the program names it: put its copy back. A record packed with a damaged dictionary would open no more once the good one is back.
- Several servers read these records? Give the new dictionary to all of them first, then let them write with it.
- A new dictionary never takes the name of another, even when older ones were removed. If you learn again from records of before, their dictionary becomes the last one again, and no record is lost: each knows its own by a number that is inside the file.
- A record has 64 KB at most, `MAX_RECORD_BYTES`, and `pack` refuses a longer one.

## Keep several times more in memory

![Twenty thousand pages stay ready in the memory of the same server, where there was room for three thousand.](keep-in-memory/cover.svg)

**The situation.** Your program keeps the last pages in memory, because the database takes 40 milliseconds to make one. There is room for 3,000 of them, and visitors ask for 20,000. You could rent a server with six times the memory. Or keep the pages compressed: they take six times less, and opening one takes a few hundredths of a millisecond.

![Twenty thousand pages of 128 MB are kept in memory in 22, and each is opened when it is asked.](keep-in-memory/drawing.svg)

### Try it

```sh
keep-in-memory
```

```text
20000 pages of JSON, 128 MB
20000 of them are kept in 22 MB
```

On the side, it says how long one of them took to come back: `a page of 6485 bytes came back in 75.666µs`. With less room, `keep-in-memory 4` for 4 MB, those that nobody asked for leave.

### In your project

**In one command:** [`cookbook add keep-in-memory`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zstd
```

**2. Copy [cache.rs](keep-in-memory/cache.rs) and [recent.rs](shared/recent.rs) in your folder `src`.** The first one compresses, the second one knows who leaves:

```rust
/// When there is no room left, the value that nobody asked for in the longest time leaves. One that is longer than the limit is not
/// kept: `get` gives nothing, as for a value that has left.
pub fn put(&mut self, key: &str, value: &[u8]) {
    if value.len() > MAX_VALUE_BYTES {
        self.values.remove(key); // nobody must see the old one
        return;
    }
    let mut packed = Vec::new();
    self.compressor.compress_into(value, &mut packed);
    self.values.put(key.to_owned(), key.len(), packed);
}

/// `None` for a value that has left, or was never there: ask your database, and `put` it back.
pub fn get(&mut self, key: &str) -> Result<Option<Vec<u8>>, DecodeError> {
    let Some(packed) = self.values.get(key) else {
        return Ok(None);
    };
    let mut value = Vec::new();
    self.decoder.decompress_into(packed, None, &mut value)?;
    Ok(Some(value))
}
```

At the top of your `main.rs`:

```rust,ignore
mod cache;
mod recent;

use cache::Cache;
```

**3. Make one when your program starts**, with the room that you give it, in bytes. The whole program is in [main.rs](keep-in-memory/main.rs):

```rust,ignore
let mut cache = Cache::with_room_for(200_000_000)?;

// The page of an order was made: keep it.
cache.put("orders/1001", b"<html>an order</html>");

// Somebody asks for it. None: it left, or it never came. Make it again.
let page = cache.get("orders/1001")?;

// The order has just changed in the database.
cache.remove("orders/1001");
```

### Good to know

- The room counts the keys and the tables too, 500 bytes for each value, measured with millions of them. For values under 200 bytes, that is most of the memory: put several in one.
- It is as fast when it is full: 300,000 values of 100 bytes go in and out in less than a second.
- One for each thread, or one behind a `Mutex`: it keeps a compressor and a decoder warm, which is most of the time of a small value.
- A value has 16 MB at most, `MAX_VALUE_BYTES`. A longer one is not kept, and `get` gives nothing, as for one that has left.
- What was in memory is gone when the program stops, as with any cache.

## Send only what changed

![Twenty thousand people receive the few kilobytes that changed, and a false update is refused.](send-update/cover.svg)

**The situation.** Your program weighs 60 MB, and 20,000 people have it. Each correction of three lines sends 1,200 GB. What changed takes a few hundred kilobytes. But an update replaces the program itself: whoever slips a false one on the way, or breaks into the site where they are, is on 20,000 computers the same evening. So each update is signed with a key that never goes on the site. And each version has a number, signed too: a true update of last year, that would bring back the hole that you have closed since, is refused as well.

**In thirty years**: still proves who signed. The signature rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. SHRINCS (BIP 363) is still a draft, and each signature is long, 5,777 bytes. It does not say when: the number of a version says what it comes after, and no more.

![Users have the old version: you send them the difference alone, signed, and a false one is refused, or an old one.](send-update/drawing.svg)

### Try it

Make your two keys, once. Then an update from version 1 to version 2, and what a user who has version 1 does with it:

```sh
send-update new-keys shop.secret shop.public
send-update make shop.secret sample/headers.hex sample/other-branch.hex 2 new.update
send-update apply shop.public sample/headers.hex 1 new.update new.hex
```

```text
shop.secret: keep it, and a copy elsewhere
shop.public: it goes in your program
new.update: 5924 bytes, for version 2, of 18676
new.hex: version 2, 18676 bytes
```

And somebody who took hold of the site where the updates are:

```sh
send-update
```

```text
a version of 800352 bytes, an update of 6070
the update:                       the new version, whole
they change one bit:              refused, this update was changed, or somebody else made it
they put a program of their own:  refused, this update was changed, or somebody else made it
they give the old update again:   refused, this update gives version 2, and you have version 2
```

### In your project

**In one command:** [`cookbook add send-update`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-zstd bitcoin2050-shrincs bitcoin2050-primitives getrandom
```

**2. Copy [update.rs](send-update/update.rs), [new_file.rs](shared/new_file.rs) and [held_file.rs](shared/held_file.rs) in your folder `src`.** Leave `PURPOSE` as it is: `send-update make` signs for this name, and a program that has another one refuses all its updates. The signature is read first: nothing that a stranger sent is even opened.

```rust
/// Gives the new version. The signature comes first: nothing of a stranger is even opened.
pub fn apply(
    older: &Version<&[u8]>,
    update: &[u8],
    key: &PublicKey,
) -> Result<Version<Vec<u8>>, Box<dyn Error>> {
    let not_an_update = "this is not an update";
    let (head, rest) = update.split_first_chunk::<HEAD_BYTES>().ok_or(not_an_update)?;
    let (signature, changes) = rest.split_first_chunk::<SIGNATURE_BYTES>().ok_or(not_an_update)?;
    verify(&[head, changes].concat(), signature, PURPOSE, &key.to_bytes())
        .map_err(|_| "this update was changed, or somebody else made it")?;

    // One of yours that is old is as well signed as the last: it would bring back the hole that you have closed since.
    let (number, versions) = head.split_first_chunk().ok_or(not_an_update)?;
    let (number, own) = (u32::from_be_bytes(*number), older.number);
    if number <= own {
        return Err(
            format!("this update gives version {number}, and you have version {own}").into()
        );
    }
    let (from, to) = versions.split_at(HASH_BYTES);
    let older = older.content;
    if from != Sha256::digest(older) {
        return Err("this update is for another version than yours".into());
    }
    // The changes point anywhere in the whole new version. `for_output` stops at the 128 MB that the `zstd` program accepts for a file of a stranger.
    let limits = DecoderLimits::new(MAX_VERSION_BYTES, MAX_VERSION_BYTES);
    let newer = decompress_against(changes, older, &limits).map_err(|error| match error {
        DecodeError::Limit(_) => format!("the new version is too large: {error}"),
        _ => format!("this update does not open: {error}"),
    })?;
    if to != Sha256::digest(&newer) {
        return Err("this update does not give the version that it announces".into());
    }
    Ok(Version { number, content: newer })
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod new_file;
mod update;

use std::fs;

use bitcoin2050_shrincs::PublicKey;

use update::{Version, apply};
```

**3. In the program that your users have**, with your public key in it, and the number of its own version, here 7. Copy `shop.public` in `src` too, then, once an update has come from your site:

```rust,ignore
let key = PublicKey::from_bytes(include_bytes!("shop.public"))?;
let (older, update) = (fs::read("my-program")?, fs::read("new.update")?);
let version = apply(&Version { number: 7, content: &older }, &update, &key)?;
```

`version.content` is the new version, and `version.number` its number. Write it beside the old one, start it, and only then remove the old one. The commands are in [main.rs](send-update/main.rs).

**4. On your side**, `send-update make` is a line of your script that publishes. Would you rather make the updates with a program of yours? Call `make`, of the same `update.rs`: you may then write your own name in `PURPOSE`, once for both programs. Put the update on your site, with HTTPS: everybody may read it, and nobody can change it.

### Good to know

- The number is a whole one, larger each time: 1, 2, 3, or that of your build. To take a bad version back, publish the content of the one before under a larger number.
- Whoever holds your site cannot make an update, but can keep the last one from your users, and no signature tells it. Show the number of the version in the program, where a user looks at it.
- An update is for one version. For those who are two versions behind, make a second one, or let them take the whole program.
- The secret key is worth more than the site: keep it on a computer that publishes, not on the server, and a copy elsewhere. The day it must change, the next update brings the new public key in the program.
- A version has a gigabyte at most, `MAX_VERSION_BYTES`. Both are in memory together: that much takes 2 GB of it on the side of your users, and 4 GB on yours, for a quarter of a minute. Cut a longer file in parts, with an update for each.
- Your users are at the end of a slow radio? One machine that keeps a count makes [short signatures](../shrincs/README.md#make-short-signatures), from 548 bytes.
