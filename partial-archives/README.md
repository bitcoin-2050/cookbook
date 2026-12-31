# Share what is too large for one: seven programs with partial-archives

A file that survives the loss of a disk and that the cloud cannot read, forty minutes of tests done in ten by four machines, the logs of four full servers cut by half. Each time, the same question: who takes what, when nobody is in charge? The crate [`bitcoin2050-partial-archives`](https://github.com/bitcoin-2050/partial-archives) answers it with a rule that each applies alone, without a list to keep and without a word to the others.

**Its speed**: `spread-file` encrypts a film of 1 GB, writes each part of it in two places out of three, and reads it all again to be sure, in one command: 3.5 s on x86-64, where `openssl`, `cp`, `sync` and `sha256sum` take 12 s one after the other, and 4.3 s on ARM, where they take 3.5 s. They only compare what the disks give back with a sum. Here every piece of every folder is opened, with the key read again from its disk: what you will do on the day when you need them is done once before you are told that it works. [All the measures](#how-fast).

**Against a quantum computer**: the folders of [spread-file](#keep-a-file-when-a-disk-dies) stay closed without their key, 32 random bytes that never go with them; as far as is known, such a computer would only try faster, and still need far too many tries to open them. A key of this size counts for 256 bits against an ordinary computer and 128 against a quantum one, as that of AES-256, by which NIST measures the highest of its five levels. No public key is used here, so there is none to break. What a seal does not say is who made the folders, nor when: whoever has the key could make others. Sign the file first with [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) where that counts. The other programs of this page count and share: they hide nothing, sign nothing, and rest on nothing that such a computer breaks.

## Before you start

**You want one of them alone?** [`cookbook take spread-file`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-partial-archives
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name: `spread-file`, `my-part`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, which has files to try in `sample`.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

## What do you have?

| You have | Take |
| --- | --- |
| a file that must survive a dead disk, or two, and a thief | [spread-file](#keep-a-file-when-a-disk-dies) |
| a long list of tests or files, and several machines | [my-part](#share-a-long-list-between-several-machines) |
| customers or orders to share between servers | [share-records](#add-a-server-without-moving-everything) |
| the same old logs on four full servers | [keep-logs](#keep-each-old-log-on-two-servers-instead-of-four) |
| an archive that volunteers keep together | [rescue-parts](#save-the-part-that-nobody-keeps) |
| a Bitcoin node, and a small disk | [blocks-to-keep](#know-which-blocks-to-keep-for-the-room-that-you-have) |
| a Bitcoin block to find, and several peers | [who-has](#know-which-peer-to-ask-for-a-block) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| a film of 1 GB, encrypted, written in two places out of three, and read again | 4.29 s, and 3.54 s with openssl, cp and sha256sum | **3.50 s**, instead of 12 s with openssl, cp and sha256sum |
| give the film back, with one of the three places lost | **1.49 s**, instead of 1.61 s with sha256sum and openssl | **1.81 s**, instead of 6.10 s with sha256sum and openssl |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py partial-archives`. It builds what it needs.

Where the usual tool is ahead:

- **A film of 1 GB, encrypted, written in two places out of three, and read again**: By hand on ARM, what the disks give back is compared with a sum. Here every piece of every folder is opened with the key, as on the day when you need it.

## One notation

`4:0,1` means: cut in four parts, keep the parts 0 and 1. Things are dealt out like cards. With four parts, the things 0, 4 and 8 are in the part 0, the things 1, 5 and 9 in the part 1.

With `4:0`, `4:1`, `4:2` and `4:3`, each of four machines has a quarter. With `4:0,1`, `4:1,2`, `4:2,3` and `4:3,0`, each has a half, and each thing is on two machines: one of them may die. A machine twice as large as the others takes two parts: `5:0,1`, and the three others `5:2`, `5:3` and `5:4`. Each thing is then on one machine alone.

The crate was made for the old blocks of Bitcoin, so it says `class` for a part and `height` for the number of a thing. In the extracts below, `print` and `warn` write a line, on the output and beside it: in your program, `println!` and `eprintln!` do.

## Keep a file when a disk dies

![The family photos are spread over three places: a disk dies and they come back, and the cloud never sees one.](spread-file/cover.svg)

**The situation.** The photos of the family are 60 GB, on the disk of your laptop and nowhere else. You could copy them whole on a second disk, which burns in the same house. You could give them to a cloud drive, that reads them. Here the file is cut in three: one part of the pieces on a USB disk at home, one on the network disk of your office, one in the cloud. Each place holds two thirds, any two of them that are whole give everything back, and none of them can read a photo.

**How it works.** Each piece of 64 KB is sealed under a key that is made for this file, with ChaCha20-Poly1305 (RFC 8439), then goes in two folders. A piece that is damaged, or that somebody changed, no longer opens, and the other folder has it. Before the program says that it is done, it reads the key again, and opens every piece of every folder with it.

**In thirty years**: still closed. The key is 32 random bytes; as far as is known, a quantum computer would only try faster, and still need far too many tries to open a piece without it. Who takes the key opens everything, that day or in thirty years. It does not say who made the folders, nor when.

![A file is sealed and spread over three places; one is lost, and the two others give it back.](spread-file/drawing.svg)

### Try it

```sh
spread-file cut sample/access.log log.key disk-a disk-b disk-c
spread-file check log.key disk-a disk-c
spread-file restore access.log log.key disk-a disk-c
```

```text
sample/access.log: 15 pieces, sealed, each in 2 folders
log.key: it opens them all; without it nobody does, you included
with log.key, 15 pieces: in 2 folders 5, in 1 folder 10
access.log: 15 pieces
```

The file comes back without `disk-b`. The second command found that ten pieces have one copy left, and ended with an error. In this try the folders are all on your disk, and `cut` and `check` say so too: `disk-a and disk-c are on one disk: it would take both`.

**Two may be lost on the same day?** On a ship or in a factory, one fire takes two computers. Give five places, and ask for three copies of each piece: any two places burn, and nothing is missing.

```sh
spread-file cut sample/access.log ship.key bridge engine cabin store mast --copies 3
rm -r bridge store
spread-file restore saved.log ship.key engine cabin mast
```

```text
sample/access.log: 15 pieces, sealed, each in 3 folders
ship.key: it opens them all; without it nobody does, you included
saved.log: 15 pieces
```

### Use it on your files

**1. Put your photos in one file.** `tar -cf photos.tar photos`, or [tar-archive](../zstd/README.md#make-and-open-an-archive-without-the-tar-program), that makes it smaller.

**2. Cut it**, with a new folder at each place: a USB disk, the network disk of the office, the folder of your cloud drive.

```sh
spread-file cut photos.tar photos.key /media/usb/photos /mnt/nas/photos ~/Cloud/photos
```

**3. Keep the key in two places, and in none of these three**: in your password manager, and on paper. `xxd -p -c 36 photos.key` writes it in one line of 72 letters and digits. To make the file again, `echo <these 72> | xxd -r -p > photos.key`, then `chmod 600 photos.key`, since a key that others can read is refused: the last eight are a check, and a letter that you copied wrong is told. Without the key, the photos are lost for you too. It may stay on the laptop as well: who has the laptop has the photos.

**4. Look once a month.** Put the program where `cron` finds it:

```sh
sudo cp target/release/spread-file /usr/local/bin/
```

Then, with `crontab -e`, choose a time when the three places are there:

```text
0 9 1 * * /usr/local/bin/spread-file check $HOME/photos.key /media/usb/photos /mnt/nas/photos $HOME/Cloud/photos > /dev/null
```

It opens every copy of every piece with the key: that is the one proof that you will have your photos back. `cron` sends you what a command says, and this one is silent when all is well. When a folder is gone or has lost a piece, when a byte was changed or added, it names the folder and ends with an error. On that day nothing is lost yet. It also tells when two of the folders are on the same disk.

**5. A disk is dead, or begins to fail?** Make its folder again at a new place, out of the two others. Leave the bad one out:

```sh
spread-file replace /media/new/photos photos.key /mnt/nas/photos ~/Cloud/photos
```

It writes the 40 GB that the lost folder had, and the two others do not change. The key stays the same, and opens the new folder before you are told that it is made.

| It says | What to do |
| --- | --- |
| `made again, and the key opens all that is in it` | nothing: each piece has its two copies again |
| `folders of this file that are still away: 1` | two were lost: make the other one again too |
| `made again, and 10 of 41 pieces still have fewer copies than at first` | another folder does not hold what it says. `spread-file check` names it: make that one again too |
| `these folders do not say the same of how the file was cut` | somebody wrote the list of one of them again. It shows what each says: leave out the one that differs |
| `piece 5 is in none of these folders. … was cut under another key` | this folder is of another file, or of an older cut of the same one: leave it out, and look for the right one |
| `piece 5 is in none of these folders` | several are damaged: give them all to `restore`, that takes each piece where it is good, then `cut` the file again in new folders |

### In your project

**In one command:** [`cookbook add spread-file`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-partial-archives bitcoin2050-primitives getrandom
cargo add chacha20poly1305@0.11 --no-default-features --features alloc,zeroize
cargo add zeroize@1.8 --no-default-features --features alloc
```

**2. Copy [spread.rs](spread-file/spread.rs), [sealed.rs](shared/sealed.rs), [key_files.rs](shared/key_files.rs), [whole_file.rs](shared/whole_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one starts so:

```rust
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
#[cfg(not(unix))]
use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::mem;
use std::num::{NonZeroU16, NonZeroU32};
use std::path::{Path, PathBuf};
use std::slice;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use bitcoin2050_partial_archives::{ArchiveClasses, MAX_CLASS_COUNT, UnitSize};
use bitcoin2050_primitives::{Sha256, hex};

use crate::key_files::{forget_key, new_key, read_key};
use crate::sealed::{
    ADDED_BYTES, Archive, Direction, Nowhere, PairingKey, Saved, Sealer, number_of,
};
use crate::whole_file::{
    create_beside, hold, lock_in_time, open_ours, remove_unfinished, sync_folder_of, take_name,
    with_ending,
};
```

```rust
/// Cuts a file in new folders, one on each disk or at each place, under a key that it makes for this file alone. With two copies of each piece, any one
/// folder may be lost; with three, any two.
///
/// It gives the number of pieces once the key was read again on its disk, and has opened every piece of every folder. When the computer goes off, at
/// whatever moment, the same call starts again, or ends what lacked its end alone.
pub fn cut(
    file: &Path,
    key_file: &Path,
    folders: &[&str],
    copies: usize,
) -> Result<usize, Box<dyn Error>> {
    // Two programs at once would each take the key of the other for what a crash left.
    let _held = hold(key_file)?;
    let in_key_file = |error: io::Error| named(key_file, &error);
    let unfinished = with_ending(key_file, ".unfinished");
    if key_file.exists() {
        let count = finish_stopped(file, &read_key(key_file)?, folders, copies)?;
        let refusal = "there is a key already, and it is never written over";
        let count = count.ok_or_else(|| format!("{}: {refusal}", key_file.display()))?;
        if unfinished.exists() {
            fs::remove_file(&unfinished).map_err(in_key_file)?; // the same key under its first name: its bytes must stay
        }
        return Ok(count);
    }

    forget_what_a_crash_left(&unfinished)?;
    let key = new_key(&unfinished)?;
    let pieces = write_pieces(file, &key, folders, copies).inspect_err(|_| {
        forget_key(&unfinished).ok(); // the folders are gone too
    })?;
    // The key has its name before the folders are finished: there is never a finished folder whose key is lost.
    take_name(&unfinished, key_file).map_err(in_key_file)?;
    let proved = read_key(key_file).and_then(|key| pieces.read_again_with(&key));
    let proved = proved.inspect_err(|_| {
        forget_key(key_file).ok(); // the folders are gone, here too
    })?;
    Ok(proved.finish()?)
}
```

At the top of your `main.rs`:

```rust,ignore
extern crate alloc;

mod held_file;
mod key_files;
mod sealed;
mod spread;
mod whole_file;

use std::path::Path;

use key_files::read_key;
use spread::{USUAL_COPIES, cut, open_all, open_every_copy, restore};
```

**3. Call it.** To cut a file in four folders, on four disks. The key is made for you, and has its place on the disk before the folders are finished:

```rust,ignore
let folders = ["/media/red", "/media/blue", "/media/green", "/media/black"];
let folders = folders.map(|disk| format!("{disk}/photos"));
let folders: Vec<&str> = folders.iter().map(String::as_str).collect();
let count = cut(Path::new("photos.tar"), Path::new("photos.key"), &folders, USUAL_COPIES)?;
println!("{count} pieces, two copies of each");
```

To have the file again, with the folders that are left:

```rust,ignore
let key = read_key(Path::new("photos.key"))?;
let left = ["/media/red/photos", "/media/green/photos", "/media/black/photos"];
let shares = open_all(&left, |fault| eprintln!("{fault}"))?;
restore(Path::new("photos-again.tar"), &key, &shares)?;
```

And once a month, with all of them:

```rust,ignore
let opened = open_every_copy(&key, &shares)?;
for fault in &opened.faults {
    println!("{fault}");
}
```

`opened.faults` has a line for each folder that lost something, and `opened.copies` says how many folders gave each piece. The whole program is in [main.rs](spread-file/main.rs).

### Good to know

- With two copies, it survives the loss of one folder, and not of two at once. Between the two, `replace` the first one, or ask for three copies.
- These are whole copies, and not an erasure code: the folders weigh twice your file together, or three times. RAID 6 over six disks survives two dead disks for one and a half times, but in one box, that a fire takes whole. Here each place has plain files, on any disk and in any cloud.
- The laptop loses its power in the middle of 60 GB? Give the same command again, whatever the moment when it stopped. What was not finished is made again, under a new key. When the pieces were all there, they are compared with your file, and the work ends.
- You are not sure that it stopped? Give the command again too. One program at a time works with a key: the second one is told that another holds it, and touches nothing. That is what the empty file `photos.key.lock` is for. It stays, after a refusal too, and holds nothing.
- Who holds a folder sees how large your file is and when you wrote it. They can destroy what they hold, and change nothing without being seen by `check`: not a byte, and not the end of the file either. A part that they made a thousand times longer does not keep it busy for hours, nor does a pipe in the place of a file.
- Somebody keeps a folder for you, and has no key? `spread-file look disk-a` tells them whether it is as it was written. That it opens, `check` alone can say.
- One key for each file. Nothing that exists is written over: neither a key, nor a file, nor a folder that has something of yours.

## Share a long list between several machines

![Four machines share a long list of tests without asking anybody, and forty minutes become ten.](my-part/cover.svg)

**The situation.** Your tests take forty minutes, and each change waits for them. You have four machines, or a service that starts four for you. Somebody has to say who does what: a server that hands out the work, one more thing to install, that may be down. Here each machine has the whole list, and takes its own part of it.

![Four machines share a list of tests: each takes one line out of four, and none asks the others.](my-part/drawing.svg)

### Try it

```sh
printf 'cart.py\nlogin.py\nmail.py\npay.py\nsearch.py\nstock.py\n' > tests.txt
my-part 3:0 < tests.txt
```

The first machine of three has:

```text
cart.py
pay.py
```

### Use it for your tests

With GitHub Actions, on four machines, in the file `.github/workflows/tests.yml`:

```text
jobs:
  tests:
    runs-on: ubuntu-latest
    strategy:
      matrix:
        machine: [1, 2, 3, 4]
    steps:
      - uses: actions/checkout@v4
      # Here, the steps that install what your tests need.
      - uses: actions/cache@v4
        with:
          path: ~/.cargo/bin/my-part
          key: my-part
      - run: command -v my-part || cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-partial-archives --bin my-part
      - run: |
          ls tests/test_*.py > all-tests
          my-part ${{ strategy.job-total }}:${{ strategy.job-index }} < all-tests > my-tests
          xargs -r pytest < my-tests
```

The first time, each machine builds `my-part`, which takes a minute, and the cache keeps it. For a fifth machine, add its number to the list, and nothing else: GitHub says itself how many machines there are and which one this is, so no test is left to a machine that does not exist.

Keep the three commands on three lines. In a pipe, `ls … | my-part … | xargs …`, GitHub looks at the end of the last one alone: with `my-part` missing, no test would run, and the change would be green.

`-r` counts: with less tests than machines, one of them has none, and `pytest` without a name would run them all.

It is the same for films to convert (`ls films | my-part 4:2`), pages to fetch or mails to send. When a machine may die, give each two parts: `4:0,1`, `4:1,2`, `4:2,3`, `4:3,0`.

### In your project

**In one command:** [`cookbook add my-part`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-partial-archives bitcoin2050-primitives
```

**2. Copy [part.rs](my-part/part.rs), [shares.rs](shared/shares.rs) and [command_line.rs](shared/command_line.rs) in your folder `src`.** The second one reads a share, and says what is wrong with one. The third one writes a line as it came: the name of a file need not be text. The first one has two functions, for two kinds of lists:

```rust
use std::num::NonZeroU32;

use bitcoin2050_partial_archives::{ArchiveClasses, UnitSize};
use bitcoin2050_primitives::Sha256;

const ONE_LINE: UnitSize = UnitSize::of_blocks(NonZeroU32::MIN);

/// Lines are dealt out like cards, so the parts are equal. For machines that have the same list.
pub fn is_mine_by_place(place: u32, share: &ArchiveClasses) -> bool {
    share.keeps_height(place, ONE_LINE)
}

/// The line alone says whose it is. For a list that changes: one more line moves none of the others. The name of a file need not be text.
pub fn is_mine_by_name(line: impl AsRef<[u8]>, share: &ArchiveClasses) -> bool {
    let fingerprint = Sha256::digest(line.as_ref());
    let number = u32::from_be_bytes(*fingerprint.first_chunk().unwrap_or(&[0; 4]));
    share.keeps_height(number, ONE_LINE)
}
```

At the top of your `main.rs`:

```rust,ignore
mod command_line;
mod part;
mod shares;

use std::io::{BufRead, stdin};

use command_line::print_bytes;
use part::is_mine_by_name;
use shares::read_share;
```

**3. Call it** for each line. This is by name; `is_mine_by_place` takes the place of the line instead, from 0:

```rust,ignore
let share = read_share("8:3")?; // cut in eight, and this machine has the part 3
for line in stdin().lock().split(b'\n') {
    let line = line?;
    if is_mine_by_name(&line, &share) {
        print_bytes(&line);
    }
}
```

The whole program is in [main.rs](my-part/main.rs).

### Good to know

- All the machines must have the same list. When it changes while they work, add `by-name` after the share, `my-part 4:0 by-name`: the line itself then says whose it is, and one more line moves none of the others. The parts are no longer equal. Of a thousand lines, one machine of four gets some 235 and another 265; one of forty gets 15, and another 36.
- When your matrix has a second list, such as versions of Python, GitHub counts all the machines of both. Write the share yourself then, with a list of parts: `my-part 4:${{ matrix.part }}`, and `part: [0, 1, 2, 3]`.
- The parts have as many lines, and not as many minutes. Put the slow tests first in the list: they are dealt out one to each.
- **A list that turns in a circle takes a number of parts that does not divide the circle.** One file an hour and four parts: the part 0 has midnight, four o'clock, eight o'clock, every day, and with its machine all the midnights are lost. A file a day and seven parts: one machine has all the Mondays. With five parts, the hours and the days mix. `by-name` mixes them too, whatever the number.

## Add a server without moving everything

![A third server joins two others and takes one customer in three; nobody else moves, and the shop does not close for a night.](share-records/cover.svg)

**The situation.** Your customers are on two servers, by their number: the even ones in Paris, the odd ones in Lyon. The shop grows, and a third server comes. With `number % 3`, two customers out of three change places, and the shop is closed for a night. Cut them in sixty parts instead, and give each server several. Paris starts with the thirty even parts and Lyon with the thirty odd ones, so nobody moves. Then the new server takes ten parts from each, and still nobody moves between Paris and Lyon.

![A third server comes: it takes a part from each of the others, and nothing else moves.](share-records/drawing.svg)

### Try it

```sh
share-records servers.txt start paris lyon
share-records servers.txt add lille
share-records servers.txt find 1234567
share-records servers.txt find ana@example.org
```

```text
servers.txt: a new list
lyon has 30 parts of 60: 1,3,5,7,9,11,13,15,17,19,21,23,25,27,29,31,33,35,37,39,41,43,45,47,49,51,53,55,57,59
paris has 30 parts of 60: 0,2,4,6,8,10,12,14,16,18,20,22,24,26,28,30,32,34,36,38,40,42,44,46,48,50,52,54,56,58
from lyon to lille: 10 parts of 60: 41,43,45,47,49,51,53,55,57,59
from paris to lille: 10 parts of 60: 40,42,44,46,48,50,52,54,56,58
lyon
lille
```

`start` is for servers that share their records already by `number % 2`, or `% 3` when they are three: give them in this order, the one that has the rest 0 first. With a single server, `start paris` gives it everything.

### In your project

**In one command:** [`cookbook add share-records`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-partial-archives bitcoin2050-primitives
```

**2. Copy [servers.rs](share-records/servers.rs), [whole_file.rs](shared/whole_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** A record that has a number goes by it. One that has a name or an address goes by its fingerprint, which is the same on every machine:

```rust
/// The part of a record. A number goes to `number % 60`, which a database can compute too, however long it is. A name or an address has no
/// number: its fingerprint gives one, the same on every machine.
pub fn part_of(record: &str) -> u16 {
    let part_count = u64::from(PARTS.get());
    let digits = record.strip_prefix('+').unwrap_or(record).as_bytes();
    let part = if !digits.is_empty() && digits.iter().all(u8::is_ascii_digit) {
        // Digit after digit, as one divides by hand: nothing is too large.
        digits.iter().fold(0, |rest, digit| (rest * 10 + u64::from(digit - b'0')) % part_count)
    } else {
        let fingerprint = Sha256::digest(record.as_bytes());
        u64::from_be_bytes(*fingerprint.first_chunk().unwrap_or(&[0; 8])) % part_count
    };
    part as u16
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod servers;
mod whole_file;

use std::path::Path;

use servers::Servers;
```

**3. Ask where a record is**, each time that your product looks for one. It takes the list of the moment, `servers.txt`:

```rust,ignore
let servers = Servers::read(Path::new("servers.txt"))?;
let server = servers.server_of("ana@example.org").ok_or("there is no server yet")?;
println!("{server}");
```

The whole program is in [main.rs](share-records/main.rs).

**4. The day when a server comes**, run `add` on the list that you keep. It changes this file at once, and the rows of these parts are still where they were: so your product never reads this one, but a copy of `servers.txt`, that you give it once they have moved. Do what `add` prints, in this order:

- Copy the rows of these parts to the new server. In a database, the part of a customer is `id % 60`, so you ask for them with `SELECT * FROM customers WHERE id % 60 IN (41,43,45)`. For names and addresses, keep the part in a column of its own.
- Give the new `servers.txt` to every part of your product.
- Copy what changed meanwhile, then delete the old rows.

### Good to know

- Choose the number of parts once, larger than the servers that you will ever have, and a multiple of those that you have today. To change it later moves everything. It is `PARTS`, at the top of `servers.rs`.
- Your records are shared in another way today, by their name or by their country? Then each one goes once where `find` says.
- A name is written in one way everywhere: `Ana@example.org` and `ana@example.org` are two records, and may be on two servers.
- Two people who add a server at the same moment do it one after the other, and both servers are in the list.
- `remove` gives the parts of a server to those that have the least.

## Keep each old log on two servers instead of four

![Four full servers each delete half of the old logs, and every week is still in two places when one of them dies.](keep-logs/cover.svg)

**The situation.** Four servers receive all the logs of the shop, so that none is lost, and all four are full. Four copies are too many, and one is too few. Let each server keep half of the weeks, so that every week is still in two places, and no server has to ask another what it keeps.

![Four servers keep every log; each deletes half, and every week is still in two places.](keep-logs/drawing.svg)

### Try it

```sh
mkdir old-weeks
echo x > old-weeks/2026-03-02.log && echo x > old-weeks/2026-03-09.log && echo x > old-weeks/2026-03-23.log
keep-logs old-weeks 4:0,1
```

What the first server can do without:

```text
old-weeks/2026-03-02.log
old-weeks/2026-03-23.log
```

### Install it

**1. Put the program on the four servers.** [Rust](https://rustup.rs) builds it, on one of them or on your own Linux, then it is one file to copy:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-partial-archives --bin keep-logs
sudo cp ~/.cargo/bin/keep-logs /usr/local/bin/
```

**2. Let each server call the three others by `ssh`**, with a key: `sudo ssh web-2 true` must answer without a question.

**3. Give each server its share**, and never the same to two: `4:0,1` to the first one, then `4:1,2`, `4:2,3` and `4:3,0`. This script, made executable with `chmod +x`, deletes what the first one can do without. On the three others, change the names and the shares:

```text
#!/bin/sh
# /usr/local/bin/keep-my-logs, on the first server.
set -eu
logs=/var/log/shop
keep_logs=/usr/local/bin/keep-logs
lists=$(mktemp -d)
trap 'rm -r "$lists"' EXIT

# Which of these logs does that server have and keep? Its name, then its own share.
ask() {
    ssh "$1" "$keep_logs" "$logs" "$2" show < "$lists/mine" > "$lists/$1"
}

"$keep_logs" "$logs" 4:0,1 > "$lists/mine"
ask web-2 4:1,2
ask web-3 4:2,3
ask web-4 4:3,0
"$keep_logs" "$logs" 4:0,1 delete "$lists/web-2" "$lists/web-3" "$lists/web-4"
```

Before a log goes, two of the servers that keep its week must have shown that they hold it, to the last byte: they give its size and its fingerprint. A log that a full disk left empty over there does not count, whatever its name.

**4. In `crontab`**, that `sudo crontab -e` opens:

```text
0 4 * * * /usr/local/bin/keep-my-logs > /dev/null
```

`cron` sends you what a command says, and this one is silent when all is well. When the others lack some logs that this server would delete, they stay where they are, and it names them. When a server does not answer, nothing is deleted that night.

### In your project

**In one command:** [`cookbook add keep-logs`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-partial-archives bitcoin2050-primitives
```

**2. Copy [share.rs](keep-logs/share.rs) and [shares.rs](shared/shares.rs) in your folder `src`.** The second one reads a share such as `4:0,1`. Your files are not logs? Change `day_of`, that finds the day in a name: it reads the ten characters right before `.log`, alone or after a `-`, a `_` or a `.`, and `night-2026-07-14.fits.log` has none there. When no file of the folder has a day that it reads, the program says so. The rule is these three lines:

```rust
pub fn is_kept(day: u32, share: &ArchiveClasses, today: u32) -> bool {
    let is_recent = day + LAST_DAYS > today;
    is_recent || share.keeps_height(day, ONE_WEEK)
}
```

At the top of your `main.rs`:

```rust,ignore
mod share;
mod shares;

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use share::{COPIES_ELSEWHERE, Content, Others, day_number, logs_of_others};
use shares::read_share;

const SECONDS_PER_DAY: u64 = 24 * 60 * 60;
```

**3. Call it.** The first lines give the logs that this server may delete. `Others::read` takes what the other servers have shown, a file for each, and a log goes only when two of them have the same one:

```rust,ignore
let days = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() / SECONDS_PER_DAY;
let today = day_number(1970, 1, 1) + u32::try_from(days)?;
let logs = logs_of_others(Path::new("/var/log/shop"), &read_share("4:0,1")?, today)?;
let others = Others::read(&["server-2.list", "server-3.list", "server-4.list"])?;
for log in &logs {
    let name = log.file_name().unwrap_or_default().to_string_lossy();
    let count = others.count_of(&name, &Content::of(log)?);
    if count >= COPIES_ELSEWHERE {
        fs::remove_file(log)?;
        println!("{}", log.display());
    } else {
        eprintln!("{}: not deleted, kept by {count} of the others", log.display());
    }
}
```

`share::shown` writes the list of this server, for the others. The whole program is in [main.rs](keep-logs/main.rs), and says too which server has another content.

### Good to know

- All keep the last eight days.
- With other shares, see that each part is in two of them. A part that one server alone keeps, as with `5:0,1`, `5:2`, `5:3` and `5:4`, is never deleted from the others, and each says so every night.
- The four must hold the same files. `gzip` writes the time in what it packs: when each server packs its own logs, give it `-n`, or two copies of one log are never the same.
- A log has its day at the end of its name, alone or after a `-`, a `_` or a `.`, then `.log`: `2026-07-14.log`, `shop-2026-07-14.log.zst`. Any other file, `shop 2026-07-14.log` or `2026-07-14 wedding.jpg`, is not looked at, and stays on every server.

## Save the part that nobody keeps

![Forty volunteers keep an old film archive in parts, and two of them are asked to copy the part that nearly nobody has.](rescue-parts/cover.svg)

**The situation.** Old films, open data, the recordings of a village: 12 TB that no one can keep alone, and forty people who each keep a part of a twelfth. People leave. One day a part is with a single volunteer, nobody noticed, and that disk dies. Here each volunteer looks once a week. The program names the parts that fewer than three people keep, and asks as many people as copies are missing: two of the forty, and not forty, copy that terabyte.

**How it works.** Nobody leads. Each program reads the same list, shuffles the names of those who lack the part in a way that the number of the week decides, and takes the first ones. So all of them find the same two names. If these two are on holiday, the next week it is the turn of others.

![Volunteers keep an archive in twelve parts; one part has one holder left, and the program asks two people to copy it, and not all.](rescue-parts/drawing.svg)

### Try it

You are Ana, and you keep the part 4. The seventh week, others are asked. The week after, it is you:

```sh
rescue-parts join my-share.txt ana 12:4
rescue-parts look my-share.txt partial-archives/rescue-parts/volunteers.txt --week 7
rescue-parts look my-share.txt partial-archives/rescue-parts/volunteers.txt --week 8
rescue-parts have my-share.txt 7
```

```text
you keep part 4 of 12
you keep part 4 of 12
part 2: kept by 2. This week, karim should take it
part 7: kept by 1. This week, hugo and nadia should take it
nothing to change for you
you keep part 4 of 12
part 2: kept by 2. This week, quentin should take it
part 7: kept by 1. This week, ana and elena should take it
take part 7
you keep part 4 and 7 of 12
```

Without `--week`, it is the week of today. Once you were asked, `look` says the same thing until you say `have`, or until enough of the others did it: a message that nobody read is not lost.

### Use it with your group

**1. Each one joins once**, with `rescue-parts join my-share.txt ana 12`, and the name that they have in the list. The part is then drawn, which is better: people who choose all choose the first.

**2. Somebody keeps the list** of who has what, a volunteer a line, `alice 12:0,5`, in a file that all can read. Write in it what they showed, by sending a file of that part, and not what they say. When somebody leaves, remove their line.

**3. Each one looks every week**, and copies the part that the program asks for from somebody of the list. When your disk has no room for one more, add `full`.

### In your project

**In one command:** [`cookbook add rescue-parts`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-partial-archives bitcoin2050-primitives getrandom unicode-normalization
```

**2. Copy [volunteer.rs](rescue-parts/volunteer.rs), [shares.rs](shared/shares.rs), [whole_file.rs](shared/whole_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The heart of it is what the whole group finds alike, the parts to save and whose turn it is:

```rust
let others = self.kept.iter().filter(|(_, kept)| !kept.contains(&part));
let mut asked: Vec<String> = others.map(|(name, _)| name.clone()).collect();
let week = now / SECONDS_PER_WEEK;
let turn = |name: &String| Sha256::digest(format!("{week} {part} {name}").as_bytes());
asked.sort_by_cached_key(turn);
asked.truncate(enough - holders);
```

Then `look` gives the crate the parts that are not for you in `not_found`, and it chooses among the others, by the state of your disk and of what you took before.

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod shares;
mod volunteer;
mod whole_file;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use volunteer::{Advice, Group, Volunteer};
use whole_file::hold;
```

**3. Call it.** Hold your file from the moment when you read it to the one when you write it: a second program would put back what it had read before. `true` says that your disk has room for one part more:

```rust,ignore
let mine = Path::new("ana.volunteer");
let _held = hold(mine)?;
let mut volunteer = Volunteer::read(mine)?;
let group = Group::of(&std::fs::read_to_string("group.txt")?, &volunteer)?;
let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
for part in group.lost_parts() {
    println!("nobody has part {part} any more: look for an old disk");
}
match volunteer.look(&group, true, now) {
    Advice::Take(part) => println!("take part {part}"),
    Advice::NothingToChange => println!("nothing to change for you"),
}
volunteer.write(mine)?;
```

`Volunteer::draw("ana", "60")` makes the file of a new one. The whole program is in [main.rs](rescue-parts/main.rs).

### Good to know

- A part that nobody keeps any more cannot be copied from anybody. The program says it, `nobody has part 11 any more: look for an old disk`, and goes on with those that can still be saved. Whoever finds it joins with that part: `rescue-parts join found.txt marie 12:11`.
- You keep the part that you took for a month at least. With a full disk, you leave it only for one that is much rarer, and a few people at a time do so: a part saved by ten people does not lose the ten at once.
- One program at a time has your file: while `cron` looks, a `have` waits a second, then asks you to type it again. `my-share.txt.lock` is for that, and stays empty.
- The program believes the list. Two lines with the same name are refused, `Zoé` and `zoé` too: they would count as two copies.

## Know which blocks to keep, for the room that you have

![Your node keeps one part in twenty of the old Bitcoin blocks in 50 GB, so whoever starts a new node still finds them.](blocks-to-keep/cover.svg)

**The situation.** The chain of Bitcoin weighs close to 800 GB, and you have 50. Most people then delete every old block, and those who start a new node find fewer and fewer places to get them from. With this, your 50 GB hold one part out of twenty, and others hold the rest.

![The chain weighs 800 GB and you have 50: the program says which blocks are yours to keep.](blocks-to-keep/drawing.svg)

### Try it

You have 50 GB, for a chain of 200,000 blocks here, and the class 3:

```sh
blocks-to-keep 50 200000 3
```

```text
class 3 of 20
6048 to 8063
46368 to 48383
…
199713 to 200000: the last blocks
to send in a `feature` message: 20f8c8f2133b1fc9b3241c2e635b13e7cb69c319f6af0a2458363ee38ec42e59810a01e00700001400080000
```

Without the `3`, the class is drawn. Write it down and give it the next times: drawn again, it would be another one, and you would download other blocks.

### In your project

**In one command:** [`cookbook add blocks-to-keep`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-partial-archives bitcoin2050-primitives getrandom
```

**2. Copy [my_blocks.rs](blocks-to-keep/my_blocks.rs) in your folder `src`.** It gives the heights to keep:

```rust
/// The heights to keep, up to `last_height`.
pub fn kept(mine: &ArchiveClasses, last_height: u32) -> Vec<RangeInclusive<u32>> {
    let mut ranges: Vec<RangeInclusive<u32>> = Vec::new();
    for height in 0..=last_height {
        if !mine.keeps_height(height, UnitSize::STANDARD) {
            continue;
        }
        match ranges.last_mut() {
            Some(range) if range.end() + 1 == height => *range = *range.start()..=height,
            _ => ranges.push(height..=height),
        }
    }
    ranges
}
```

At the top of your `main.rs`:

```rust,ignore
mod my_blocks;

use bitcoin2050_primitives::hex;

use my_blocks::{announcement_of, classes_for, kept};
```

**3. Call it.** 100 is the room that you give, in gigabytes. `None` draws your part at random; give a number to have the same one again:

```rust,ignore
let mine = classes_for(100, None)?;
for heights in kept(&mine, 980_877).iter().take(3) {
    println!("{} to {}", heights.start(), heights.end());
}
println!("for the other nodes: {}", hex::encode(&announcement_of(&mine)?));
```

The smallest part of the chain takes 23 GB, at the height of 980,877: with less, `classes_for` refuses. The whole program is in [main.rs](blocks-to-keep/main.rs).

### Good to know

- The last 288 blocks are kept by every node, whatever its class: any node may be asked for them, and you need them when the chain takes another way.
- One class of twenty weighs 43 GB at most at the height 980,877, and grows by some 4 GB a year. The day when it no longer fits, go from `20:3` to `40:3`: half of your blocks go, and none comes. From `20:3` to `21:3`, nearly every block would change hands.
- The last line is what your node tells the others when they connect.

## Know which peer to ask for a block

![Your program needs a Bitcoin block, and knows at once which of its ten nodes keeps it.](who-has/cover.svg)

**The situation.** Your program needs the block 6,100, and is connected to ten nodes, of which none has everything. Each said, when it connected, which part it keeps. Asking them one after the other takes a minute, and this takes no time.

![Each peer said which part of the chain it keeps; you learn whom to ask for a block.](who-has/drawing.svg)

### Try it

A height, then what each peer announced, which is what the program above prints. The first one sends nonsense:

```sh
who-has 6100 20f8 20f8c8f2133b1fc9b3241c2e635b13e7cb69c319f6af0a2458363ee38ec42e59810a01e00700001400080000
```

```text
peer 1: it says nothing that can be read: archive feature data of 2 bytes, shorter than its fields
peer 2: ask it
```

### In your project

**In one command:** [`cookbook add who-has`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-partial-archives bitcoin2050-primitives
```

**2. Copy [peers.rs](who-has/peers.rs) in your folder `src`.** A peer may cut the chain in another number of classes than you, so its announcement itself says where a block goes:

```rust
fn has(payload: &[u8], height: u32) -> Result<bool, Box<dyn Error>> {
    // `None`: the message speaks of something else, and is to be ignored.
    let Some(announcement) = ArchiveAnnouncement::from_feature_payload(payload)? else {
        return Ok(false);
    };
    // A peer may cut the chain in another number of classes than we do: it says where the block goes.
    let class = announcement.class_of_height(height);
    Ok(announcement.served_classes.contains(&class))
}
```

At the top of your `main.rs`:

```rust,ignore
mod peers;

use bitcoin2050_primitives::hex;

use peers::{Answer, asked};
```

**3. Call it** for each peer, and ask those that answer `HasIt`. `payload` is a `String`, the announcement of a peer in hexadecimal:

```rust,ignore
match asked(&hex::decode(&payload)?, 800_000) {
    Answer::HasIt => println!("ask this one"),
    Answer::DoesNot => println!("not here"),
    Answer::Damaged(why) => println!("this peer sent something else: {why}"),
}
```

The whole program is in [main.rs](who-has/main.rs).

### Good to know

- These bytes come from strangers. Cut, too long or impossible, they are an answer like the others, and do not hide the good ones.
- A peer can also lie. If the block does not come, ask another.
