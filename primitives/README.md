# Hash, prove and sign anything, and read Bitcoin: nine programs with primitives

One line of 64 letters in the newspaper, and each graduate of the year proves their diploma without calling the school. Which files of this folder changed? Which photos are there twice? Who sent this message, and is it really the owner of the account who types this code? Five of these programs answer with hashes, and have nothing to do with Bitcoin. The four others read its transactions, its blocks, its addresses and its amounts.

Behind them is the crate [`bitcoin2050-primitives`](https://github.com/bitcoin-2050/primitives). It is plain Rust, and needs no other crate.

**Its speed**: `folder-fingerprints` hashes the files of a folder with every processor of the computer: 7.9× faster than `md5sum` on ARM and 3.2× on x86-64, and 2.4× and 1.3× faster than `sha256sum` on every processor too. On one processor, the crate hashes 1.16× faster than `sha2`, and as fast as `ring`; for a message of a few bytes, `sha2` is ahead, and so is `hmac` for the signature of a message. [All the measures](#how-fast), and [those of the crate](https://github.com/bitcoin-2050/primitives).

**Against a quantum computer**: the fingerprints, the proofs and the signed messages of this page rest on SHA-256 alone; as far as is known, such a computer would only try faster, and still need far too many tries to make another file with the same fingerprint, or sign a message without the secret. The six digits of [login-codes](#ask-for-the-six-digits-of-a-phone) are the exception: the applications of telephones make them with SHA-1, and that recipe says what it changes. Against it, a secret of 256 bits still counts for 128. Somebody may also prepare two contracts, have the first one sealed and show the second: an ordinary computer has 128 bits of work to do before it finds two files with one fingerprint, and nobody knows a practical way for a quantum computer to do it sooner. What these programs do not say is who made a list, nor when: a signature of [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) does, and rests on SHA-256 alone too. SHA-256 is a standard of NIST (FIPS 180-4). The rules of the United States for their national security systems, CNSA 2.0, ask for SHA-384 or SHA-512, which are not here. The four programs that read Bitcoin hide nothing and sign nothing. Its addresses are another matter: a computer large enough would find the key of one that has paid before, and at once that of a `bc1p` address.

## Before you start

**You want one of them alone?** [`cookbook take folder-fingerprints`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a few seconds:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-primitives
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `folder-fingerprints`, `login-codes`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, which has files to try in `sample`. `regtest` is a Bitcoin network for tests: for a transaction of the real one, say `mainnet`.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

You have no Rust yet? [rustup.rs](https://rustup.rs) installs it with one command.

## What do you have?

| You have | Take |
| --- | --- |
| a folder that must not change | [folder-fingerprints](#know-which-files-of-a-folder-changed) |
| a file to prove, among others that you keep to yourself | [file-in-a-batch](#prove-that-a-file-was-in-a-batch) |
| photos that are there two or three times | [find-duplicates](#find-the-photos-that-you-have-twice) |
| a server that takes messages from another, or from GitHub or Stripe | [signed-webhooks](#take-messages-only-from-who-knows-the-secret) |
| a login with a password alone | [login-codes](#ask-for-the-six-digits-of-a-phone) |
| a field where customers type a Bitcoin address | [payment-form](#check-an-address-that-somebody-typed) |
| an address, and blocks | [payments-to](#find-the-payments-to-an-address-and-add-them-up) |
| a transaction that you cannot read | [read-transaction](#see-what-a-transaction-spends-and-whom-it-pays) |
| a transaction whose fee you want | [fee-of](#compute-the-fee-of-a-transaction) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| the fingerprint of 5,000 files, 250 MB | **74 ms**, instead of 0.34 s with sha256sum | **0.15 s**, instead of 1.22 s with sha256sum |
| the same, with `sha256sum` on every processor too | **73 ms**, instead of 0.17 s with xargs and sha256sum | **0.15 s**, instead of 0.21 s with xargs and sha256sum |
| the same, with `md5sum`, that many deliveries still come with | **75 ms**, instead of 0.59 s with md5sum | **0.15 s**, instead of 0.49 s with md5sum |
| find the files that are there twice, among 5,000 | 33 ms | 51 ms |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py primitives`. It builds what it needs.

## Know which files of a folder changed

![Somebody changes one file among the four thousand of a shop; with the fingerprints of the folder, you know which one the first night.](folder-fingerprints/cover.svg)

**The situation.** One morning, a customer writes that your shop asked for the code of their card. You never wrote that page: three weeks ago, somebody changed one file among the four thousand of your site. If you had kept the fingerprint of each file, you would have known it the first night, and which file it was. Checking 33,000 files, 700 MB in all, takes a second or two.

The same program tells whether an old disk still holds your photos as they were, and whether a delivery arrived whole.

**How it works.** A fingerprint is a SHA-256: 64 letters made from every byte of a file. Change one byte, and it is another one. You keep the list, and compare it later with the files that are there.

**In thirty years**: still shows a change. The list rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to make another file with the same fingerprint. It is only as good as the place where you keep it: whoever can write in the list can change it too. It says neither who made it nor when: [sign it](../shrincs/README.md#sign-the-files-that-you-publish).

![The fingerprints of a folder are kept, and compared later with what is there.](folder-fingerprints/drawing.svg)

### Try it

```sh
folder-fingerprints save sample/blocks blocks.sha256
folder-fingerprints check sample/blocks blocks.sha256
```

```text
blocks.sha256: 3 files
3 files, all as they were
```

Now change a file, and add another one:

```sh
mkdir -p site && cp sample/coins.json sample/chain.txt site
folder-fingerprints save site site.sha256
echo "one line more" >> site/coins.json && cp sample/utxo.json site
folder-fingerprints check site site.sha256
```

```text
site.sha256: 2 files
changed: coins.json
new: utxo.json
not as in the list: 2
```

The program then ends with 1, and not 0: your script, or `cron`, knows that something is wrong.

### In your project

**In one command:** [`cookbook add folder-fingerprints`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The second one knows when two names look the same:

```sh
cargo add bitcoin2050-primitives unicode-normalization
```

**2. Copy four files in your folder `src`**: [fingerprints.rs](folder-fingerprints/fingerprints.rs), which reads a folder, writes the list and compares, [every_processor.rs](shared/every_processor.rs), which gives each processor the next file, and [files.rs](../shrincs/shared/files.rs), which writes a file whole, and never through a link. They need [held_file.rs](../zstd/shared/held_file.rs) too. The first one starts with what it imports:

```rust
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, FileType};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::{Sha256, hex};
use unicode_normalization::UnicodeNormalization;

use crate::every_processor::on_every_processor;
use crate::files::{Readers, write_new};
```

This is how it reads one file, a piece at a time, so that a film of 20 GB takes 1 MB of memory:

```rust
/// What `sha256sum` prints for this file.
pub fn fingerprint_of(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let read = file.read(&mut piece)?;
        if read == 0 {
            return Ok(hex::encode(&hasher.finalize()));
        }
        hasher.update(&piece[..read]);
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod every_processor;
mod files;
mod fingerprints;
mod held_file;

use std::path::Path;

use files::refuse_if_there;
use fingerprints::{changes_between, fingerprints_of, read_list, save};
```

**3. Call it.** Once, to write the list:

```rust,ignore
let (folder, list) = (Path::new("shop"), Path::new("shop.sha256"));
refuse_if_there(list)?; // now, and not after an hour of reading
save(&fingerprints_of(folder, list)?, list)?;
```

Then each time that you want to know what changed:

```rust,ignore
let (folder, list) = (Path::new("shop"), Path::new("shop.sha256"));
let changes = changes_between(&read_list(list)?, &fingerprints_of(folder, list)?);
for change in &changes {
    println!("{change}");
}
```

The whole program is in [main.rs](folder-fingerprints/main.rs).

`changes` is a list of lines, one for each file: `changed`, `gone`, `new`, or `cannot be read`, which is how a dying disk begins. A new link, an empty folder or a pipe has its line too.

**4. Watch your site, from another computer.** Whoever breaks into your server can change the list too, and this program with it. So keep both at home, and bring the files. Install the program there, once:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-primitives --bin folder-fingerprints
sudo cp ~/.cargo/bin/folder-fingerprints /usr/local/bin/
```

With `crontab -e`, one line, each night at four:

```text
0 4 * * * rsync -a --checksum --delete shop@my-shop.example:/var/www/shop/ /home/me/shop && /usr/local/bin/folder-fingerprints check /home/me/shop /home/me/shop.sha256
```

Keep `--checksum`: without it, `rsync` leaves out a file whose size and date are as before, and whoever changes your page puts its date back. `cron` sends you by mail what a command prints. To hear about the bad nights alone, add `> /dev/null || echo "look at the shop"` at the end of the line. When you publish a new version yourself, remove the list and save it again.

### Good to know

- The names are kept as they are inside the folder: it may move, or be on another disk, and the list is still good. Some disks write the accent of `é` apart from its letter: it is the same name here.
- `sha256sum` reads the list too, from inside the folder: `cd site && sha256sum -c ../site.sha256`. A name with a `\` or the end of a line in it is written as the one of Linux does, and the one of macOS does not read that line. A file named `-` is written `./-`, or `sha256sum` would wait for the keyboard. Links, empty folders and pipes are lines that start with `#`: the one of macOS says that it leaves them out.
- Your deliveries come with a list made by `md5sum`? It sees a bad copy, and not a bad intention: anybody can make two files with the same MD5, in seconds. SHA-256 sees both, and this program is the faster of the two: [How fast](#how-fast).
- The list of a folder that must stay empty, that of the uploads for instance, has no line: whatever comes there is told as new, an empty folder or a pipe too.
- A list that is already there is never replaced. It may stay in the folder itself: it does not count as one of its files.
- A file or a folder that cannot be read is told, `cannot be read: …`, beside what changed elsewhere. `save` stops there, and names it: a list without it would say nothing of it later. On a whole disk, `lost+found` or `.Trashes` belongs to the system: give the folder that holds your files.
- Only the content counts: a file that was touched without being changed is as it was. A link is not followed, and one that comes, goes or leads elsewhere is told.

## Find the photos that you have twice

![The same photo has two names in two folders; the program finds both, and tells what they waste.](find-duplicates/cover.svg)

**The situation.** Ten years of photos: two telephones emptied in a hurry, a folder "to sort", a backup of the backup. The same picture is called `IMG_0412.jpg` here and `sea.jpg` there, and the disk is full. You want to know which files are the same, whatever their names, before you throw anything away.

**How it works.** Two files of different sizes are not the same, so most are never opened. Those of the same size are hashed, and the same hash means the same picture, to the last byte.

![Files of the same content are found, whatever their names, and what they waste is added up.](find-duplicates/drawing.svg)

### Try it

```sh
mkdir -p photos && cp sample/chain.txt photos/sea.jpg
cp sample/chain.txt photos/IMG_0412.jpg && cp sample/coins.json photos/hill.jpg
find-duplicates photos
```

```text
8377 bytes, 2 times
    photos/IMG_0412.jpg
    photos/sea.jpg
8377 bytes to get back
```

What wastes the most comes first. It removes nothing: which of the two to keep is for you to say.

### In your project

**In one command:** [`cookbook add find-duplicates`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The second one is for Windows alone, where it tells two names of one file:

```sh
cargo add bitcoin2050-primitives
cargo add --target 'cfg(windows)' winapi-util
```

**2. Copy [duplicates.rs](find-duplicates/duplicates.rs) and [every_processor.rs](shared/every_processor.rs) in your folder `src`.** The second one gives each processor the next file. The first one starts with what it imports, then says what it gives:

```rust
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use bitcoin2050_primitives::Sha256;

use crate::every_processor::on_every_processor;
```

```rust
/// Files that hold the same thing, to the last byte.
#[derive(Debug, PartialEq, Eq)]
pub struct Copies {
    /// Of one of them.
    pub size_bytes: u64,
    /// Two or more, in the order of their names.
    pub paths: Vec<PathBuf>,
}
```

The function to call:

```rust
/// The files of `folder`, and of those inside, that are there more than once: those that waste the most come first. `unreadable` is
/// told the files that cannot be read, and the folders: every disk has one that is closed, for its system. Empty files, links and the second names of a
/// file waste nothing, and are left out.
pub fn duplicates_in(
    folder: &Path,
    mut unreadable: impl FnMut(&Path, &io::Error),
) -> io::Result<Vec<Copies>> {
    // Two files of different sizes are not the same: most are never opened.
    let mut paths_by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for (path, size_bytes) in files_of(folder, &mut unreadable)? {
        paths_by_size.entry(size_bytes).or_default().push(path);
    }

    paths_by_size.retain(|_, paths| {
        forget_second_names(paths);
        paths.len() > 1
    });
    let with_size = |(size_bytes, paths): (u64, Vec<PathBuf>)| {
        paths.into_iter().map(move |path| (size_bytes, path))
    };
    let doubtful: Vec<(u64, PathBuf)> = paths_by_size.into_iter().flat_map(with_size).collect();

    let hashes = on_every_processor(&doubtful, |(_, path)| hash_of(path));
    let mut paths_by_content: HashMap<(u64, [u8; 32]), Vec<PathBuf>> = HashMap::new();
    for ((size_bytes, path), hash) in doubtful.into_iter().zip(hashes) {
        match hash {
            Ok(hash) => paths_by_content.entry((size_bytes, hash)).or_default().push(path),
            Err(error) => unreadable(&path, &error),
        }
    }
    let mut found = Vec::new();
    for ((size_bytes, _), mut paths) in paths_by_content {
        if paths.len() > 1 {
            paths.sort();
            found.push(Copies { size_bytes, paths });
        }
    }
    found.sort_by(|one, other| {
        let largest_first = other.wasted_bytes().cmp(&one.wasted_bytes());
        largest_first.then_with(|| one.paths.cmp(&other.paths))
    });
    Ok(found)
}
```

At the top of your `main.rs`:

```rust,ignore
mod duplicates;
mod every_processor;

use std::path::Path;

use duplicates::duplicates_in;
```

**3. Call it.** It tells you the files and the folders that it cannot read, and goes on:

```rust,ignore
let found = duplicates_in(Path::new("photos"), |path, error| {
    eprintln!("{}: {error}", path.display());
})?;
for copies in &found {
    println!("{} bytes wasted, by {:?}", copies.wasted_bytes(), copies.paths);
}
```

The whole program is in [main.rs](find-duplicates/main.rs).

To keep one file for each content, as a server does with what its users send, this is all you need: name each file by its hash, and the second copy finds its name taken.

### Good to know

- A photo sent by a messaging application was made smaller on the way. It looks the same and is another file: this program does not see it.
- Empty files and links are left out. Two names of one file, made with `ln`, take the room of one: the second name is left out too.

## Prove that a file was in a batch

![A school prints one line in the newspaper for nine hundred diplomas; ten years later, each graduate proves theirs without calling anybody.](file-in-a-batch/cover.svg)

**The situation.** A school gives nine hundred diplomas a year. In ten years, an employer will ask whether one of them is true, and the school may have changed its computers, or closed. This year it prints one line of 64 letters in the local newspaper. Each graduate gets a small file with the diploma. Whoever has the line checks both in a second, without calling anybody. Of the 899 others they learn how many there are, and nothing of what they hold.

It serves as well for the accounts of a year, the photos of a building site, or the version of a contract that was signed.

**How it works.** Each file is hashed with its place in the batch, the second of three, then the hashes are put together two by two until one is left: the line. The proof of a file holds its place, and the hashes beside its own way up, ten of them for a thousand files, twenty for a million.

**In thirty years**: still shows a change. The line and the proofs rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to make a proof for another file. The line says neither who published it nor when: that is what the newspaper is for, or a signature of [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) on it. A proof is checked [without this program](#check-a-proof-without-this-program) too, for the day when nobody has it any more.

![One line is published for a whole folder; later, one file and its proof lead to that line.](file-in-a-batch/drawing.svg)

### Try it

```sh
mkdir -p accounts && cp sample/chain.txt sample/coins.json sample/access.log accounts
file-in-a-batch seal accounts accounts.sealed
file-in-a-batch prove accounts.sealed coins.json coins.proof
file-in-a-batch check accounts/coins.json coins.proof $(head -1 accounts.sealed)
```

```text
accounts.sealed: 3 files, keep it
the line to publish:
…
coins.proof: give it with coins.json
accounts/coins.json was in the batch, exactly as it is: file 3 of 3
```

Here the line comes from `accounts.sealed`, where it is the first one. Somebody else types it from where you published it. With another file, or one letter changed in this one, the answer is that it "was not in this batch, or it has changed, or this is not its proof".

### Check a proof without this program

In fifty years, somebody has the diploma, its proof and the newspaper, and no Rust. The proof is a small text. After its title come the salt, then the place of the file, counted from 0, and the number of files, then hashes, those of the bottom of the tree first. Every hash here is a SHA-256 of a SHA-256:

1. The line of the newspaper and the hashes of the proof are written **with their last byte first**, as Bitcoin does. Turn each of them round. The salt is written as it is.
2. Put end to end the text `a file of a sealed batch` and the end of a line, the 32 bytes of the salt, the place and the number of files, each in four bytes, the largest first, then the file. The hash of all this is yours.
3. For each hash of the proof, from the first one to the last: when your place is even, put this hash after yours, and when it is odd, before. The hash of these 64 bytes is now yours. Halve your place, and leave the rest out.
4. At the end your place is 0, and your hash is the line of the newspaper.

[check_proof.py](file-in-a-batch/check_proof.py) does this with Python alone:

```sh
python3 primitives/file-in-a-batch/check_proof.py accounts/coins.json coins.proof $(head -1 accounts.sealed)
```

```python
def was_in_the_batch(content: bytes, proof: str, published: str) -> bool:
    title, salt, place, *others = [line.strip() for line in proof.splitlines() if line.strip()]
    if title != TITLE:
        raise ValueError("this is not a proof")
    position, count = map(int, place.split())
    here = twice(MARK + bytes.fromhex(salt) + position.to_bytes(4, "big") + count.to_bytes(4, "big") + content)
    for other in others:
        # The line and the hashes of the proof are written with their last byte first. The salt is not.
        beside = bytes.fromhex(other)[::-1]
        # An even place is on the left of the other one, and an odd place on its right.
        here = twice(beside + here) if position % 2 else twice(here + beside)
        position //= 2
    return position == 0 and here[::-1].hex() == published.strip().lower()
```

### In your project

**In one command:** [`cookbook add file-in-a-batch`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The second one draws random numbers:

```sh
cargo add bitcoin2050-primitives getrandom
```

**2. Copy [batch.rs](file-in-a-batch/batch.rs), [files.rs](../shrincs/shared/files.rs), which writes a file whole, and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one starts with what it imports, the crate last:

```rust
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{self, Display};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

/// The line to publish, for a program that takes this module and not the crate.
pub use bitcoin2050_primitives::MerkleRoot;
use bitcoin2050_primitives::{Hash256, MerkleProof, Sha256, Txid, compute_merkle_root, hex};
```

`Sealed` is what you keep, `Proof` is what you give:

```rust
/// What to give with the file of that name.
pub fn prove(&self, name: &str) -> Result<Proof, String> {
    let position = self.files.iter().position(|file| file.name == name);
    let position = position.ok_or_else(|| format!("{name}: no such file was sealed"))?;
    let place = Place::new(position, self.files.len());
    let branch = MerkleProof::for_item(&self.hashes(), position);
    let (place, branch) = place.zip(branch).ok_or("too many files for one line")?;
    Ok(Proof { salt: self.files[position].salt, place, branch })
}
```

```rust
/// Whether this file was in the batch of that line, exactly as it is now.
pub fn is_right(&self, file: &Path, line: &MerkleRoot) -> io::Result<bool> {
    let is_right = File::open(file).and_then(|content| self.is_right_for(content, line));
    is_right
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", file.display())))
}
```

What you seal need not be files. The messages of a day, the rows of a table: `Sealed::of(names, |name| Ok(line_of(name)))` seals them, where `line_of` is yours and gives the bytes of one, `&[u8]`, and `is_right_for` checks one alone. When it makes them on the way, a `String` or a `Vec<u8>`, say `Ok(Cursor::new(line_of(name)))`, with `use std::io::Cursor;`.

At the top of your `main.rs`:

```rust,ignore
mod batch;
mod files;
mod held_file;

use std::fs;
use std::io::Write;
use std::path::Path;

use batch::{MerkleRoot, Proof, Sealed};
use files::{Readers, write_new};
```

**3. Call it.** On your side, once. The list is what you keep, and its line is what you publish:

```rust,ignore
let sealed = Sealed::of_folder(Path::new("photos"))?;
write_new(Path::new("photos.list"), Readers::OwnerOnly, |file| {
    file.write_all(sealed.to_string().as_bytes())
})?;
println!("{}", sealed.line());
```

When somebody asks for a proof, for one file of the list:

```rust,ignore
let sealed = Sealed::from_text(&fs::read_to_string("photos.list")?)?;
let proof = sealed.prove("harbour.jpg")?;
println!("{proof}");
```

And on the side of whoever checks, with the file, its proof, and the line that you published. `line` is a `String`:

```rust,ignore
let line: MerkleRoot = line.trim().parse()?;
let proof = Proof::from_text(&fs::read_to_string("harbour.proof")?)?;
if proof.is_right(Path::new("harbour.jpg"), &line)? {
    println!("it was in the batch, exactly as it is now");
}
```

The whole program is in [main.rs](file-in-a-batch/main.rs).

### Good to know

- Publish the line where nobody can change its date: a newspaper, a letter to a notary, a transaction.
- Keep `accounts.sealed`, and keep it to yourself: with it you make a proof years later, even if the folder has changed or is gone. Whoever lost a proof can have another one. Put a copy on another disk. The last line of the list is a checksum of the others: if one letter changes in ten years, the program says that the list is damaged, and makes no proof that would prove nothing.
- A proof shows hashes of other files. Somebody could guess what one of them says, "refused" for instance, and check the guess. So a random number is mixed with each file, and it is given with the proof of that file alone.
- A link to a file stands for this file: what is sealed is what it holds. For a link that leads nowhere or to a folder, nothing is sealed, and the program names it: the line is published once, and a diploma left out would be found out years later.
- The proof is about the content and the place, not the name. One proof for each of a million files? `MerkleProof::for_every_item` computes the tree once.

## Take messages only from who knows the secret

![A payment service tells your shop that order 41 is paid; a thief repeats the message or changes it, and nothing more is shipped.](signed-webhooks/cover.svg)

**The situation.** "Order 41 is paid", says a message to your server, and your server ships a telephone. Who sent it? The address of your server is no secret, and anybody can send the same words. Such messages between servers are called webhooks: those of a payment service, of a delivery company, or of another server of yours. One day somebody writes 42 instead of 41, or sends the true message of yesterday again, to receive a second telephone.

**How it works.** Both sides share a secret. With each message come its number, its time, and a signature that only the secret can make, over the three together. Your server refuses what was changed, what is more than five minutes old, and does nothing the second time that a number comes. This is how [Standard Webhooks](https://www.standardwebhooks.com) does it, so the messages of many services are taken as they are.

**In thirty years**: not made for that, a message is good for five minutes. In those, it holds against a quantum computer too: the signature is an HMAC-SHA-256 under a secret of 256 random bits; as far as is known, such a computer would only try faster, and still need far too many tries to forge one. Both sides have the secret, so it proves nothing to a third one, a judge for instance: take [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) for that.

![Both sides share a secret: a signed message is taken once; one that was made up, changed or kept for later is refused.](signed-webhooks/drawing.svg)

### Try it

First a thief, who hears every message and tries everything:

```sh
signed-webhooks attacks
```

```text
the shop: order 41 is paid        200 taken
the thief sends it again          200 here already, nothing is done twice
the thief writes 42 in it         401 the signature is not right
the thief has another secret      401 the signature is not right
the thief kept one of yesterday   401 this message is from another time
the thief gives it a new date     401 the signature is not right
the shop: order 42 is paid        200 taken
```

Then the server itself, [main.rs](signed-webhooks/main.rs). It writes each good message in the folder `orders`:

```sh
signed-webhooks new-secret webhook.secret
signed-webhooks receive webhook.secret orders 127.0.0.1:8080
```

In another terminal, sign a message and send it, twice:

```sh
signed-webhooks sign webhook.secret sample/coins.json > headers.txt
curl -H @headers.txt --data-binary @sample/coins.json http://127.0.0.1:8080/
curl -H @headers.txt --data-binary @sample/coins.json http://127.0.0.1:8080/
```

The first one is `200 taken`, and the second one `200 here already, nothing is done twice`.

### In your project

**In one command:** [`cookbook add signed-webhooks`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-primitives getrandom
```

**2. Copy [webhooks.rs](signed-webhooks/webhooks.rs), [server.rs](signed-webhooks/server.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one signs and checks, whatever your web framework. It imports little:

```rust
use std::fmt::{self, Display};

use bitcoin2050_primitives::HmacSha256;
```

The check:

```rust
/// Whether the message is from who knows the secret, and of now. `body` must be the bytes received: a JSON read and written again
/// is no longer what was signed.
pub fn check(&self, headers: &Headers, body: &[u8], now_seconds: u64) -> Result<(), Refusal> {
    let is_right = |given: &str| {
        let given = given.strip_prefix(SIGNATURE_START).and_then(from_base64);
        given.is_some_and(|given| {
            self.0.iter().any(|secret| hmac_of(secret, headers, body).matches(&given))
        })
    };
    // A sender that changes its secret signs with both, and writes the two signatures side by side.
    if !headers.signature.split(' ').any(is_right) {
        return Err(Refusal::WrongSignature);
    }
    // From here on the headers are true: they are under the signature.
    let time_seconds: u64 = headers.time.parse().map_err(|_| Refusal::AnotherTime)?;
    if time_seconds.abs_diff(now_seconds) > TOLERANCE_SECONDS {
        return Err(Refusal::AnotherTime);
    }
    let is_plain = |letter: u8| letter.is_ascii_alphanumeric() || b"-_".contains(&letter);
    if !(1..=MAX_ID_LETTERS).contains(&headers.id.len()) || !headers.id.bytes().all(is_plain) {
        return Err(Refusal::OddId);
    }
    Ok(())
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod server;
mod webhooks;

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use server::{Inbox, Receiver, serve};
use webhooks::{Headers, Secrets};
```

**3. Call it before anything else.** Give it the three headers, the body as it came, and the time. `id` is a `String`, `time` is a `String` and `signature` is a `String`: what the headers `webhook-id`, `webhook-timestamp` and `webhook-signature` hold. `body` is a `Vec<u8>`:

```rust,ignore
let secrets = Secrets::from_text(&std::fs::read_to_string("webhooks.secret")?)?;
let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
if let Err(refusal) = secrets.check(&Headers { id, time, signature }, &body, now) {
    return Err(refusal.to_string().into()); // answer 400, and do nothing
}
```

You have no web server? [server.rs](signed-webhooks/server.rs) is a small one, that does it for each message, and keeps the good ones in a folder:

```rust,ignore
let secrets = Secrets::from_text(&std::fs::read_to_string("webhooks.secret")?)?;
let receiver = Receiver { secrets, inbox: Inbox::open(Path::new("inbox"))? };
let listener = TcpListener::bind("127.0.0.1:8080")?;
serve(&listener, &Arc::new(receiver), |line| println!("{line}"));
```

```rust
/// Nothing is done with a message before it is checked.
pub fn take(&self, headers: &Headers, body: &[u8]) -> String {
    let now_seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    if let Err(refusal) = self.secrets.check(headers, body, now_seconds.as_secs()) {
        return format!("401 {refusal}");
    }
    match self.inbox.keep(&headers.id, body) {
        Ok(true) => "200 taken".to_owned(),
        // A sender that missed our answer asks again: `200` stops it.
        Ok(false) => "200 here already, nothing is done twice".to_owned(),
        Err(error) => {
            let _ = writeln!(io::stderr(), "{}: {error}", headers.id);
            "500 it could not be kept, send it again".to_owned()
        }
    }
}
```

`keep` writes the message under its number, `id-msg_1.message`, and says `false` when it is there already. In your product, that is a table where the number is unique, written in the same transaction as the order: a power cut between the two loses nothing, and does nothing twice.

**4. On the side that sends**, sign the bytes that you send, and not a JSON written again afterwards. In Rust, `sign` gives the three headers. The number is yours to draw, and the same when you send the message again:

```rust,ignore
let secrets = Secrets::from_text(&std::fs::read_to_string("webhooks.secret")?)?;
let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
let Headers { id, time, signature } = secrets.sign("msg_1", br#"{"order":1041}"#, now);
```

[main.rs](signed-webhooks/main.rs) does both.

In Python there is nothing to install, and the whole program is [sender.py](signed-webhooks/sender.py):

```python
def headers_for(body: bytes, secret: str) -> dict[str, str]:
    """The three headers to send with these bytes. Send these bytes, and not a JSON written again."""
    number, now = f"msg_{secrets.token_hex(16)}", str(int(time.time()))
    key = base64.b64decode(secret.removeprefix("whsec_"))
    signature = hmac.new(key, f"{number}.{now}.".encode() + body, hashlib.sha256).digest()
    return {
        "webhook-id": number,
        "webhook-timestamp": now,
        "webhook-signature": "v1," + base64.b64encode(signature).decode(),
    }
```

**5. For GitHub or Stripe**, copy [services.rs](signed-webhooks/services.rs) too, with `mod services;` in your `main.rs`. They sign with the same HMAC, over another text, and the secret is the text itself, as you see it on their page:

```rust
/// `signature` is the header `x-hub-signature-256`, and `secret` the text that you typed in the settings of the repository. GitHub signs no
/// time: keep the signatures that you took, and do nothing for one that comes again.
pub fn is_from_github(secret: &str, signature: &str, body: &[u8]) -> bool {
    let mut hmac = HmacSha256::new(secret.as_bytes());
    hmac.update(body);
    let given = signature.strip_prefix(GITHUB_START).and_then(|given| hex::decode(given).ok());
    is_a_secret(secret) && given.is_some_and(|given| hmac.matches(&given))
}
```

`is_from_stripe` takes the header `stripe-signature` and the time of now. This is the example that GitHub gives, for you to try:

```sh
echo "It's a Secret to Everybody" > github.secret && chmod 600 github.secret
printf 'Hello, World!' > push.txt
signed-webhooks github github.secret sha256=757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17 push.txt
```

It answers `this message is theirs`. Change a letter anywhere, and it is refused. So is a secret that the other accounts of the machine can read: `chmod 600` closes the file to them.

**6. Put it behind your web server.** This program has no certificate, so it listens to the machine itself, `127.0.0.1`, and refuses any other address. Nginx or Caddy takes the calls from outside, encrypted, and hands them over. With Caddy, which gets the certificate by itself, the whole `Caddyfile` is:

```text
hooks.my-shop.example {
    reverse_proxy 127.0.0.1:8080
}
```

With Nginx, in the block `server` that has your certificate:

```text
location /hooks {
    proxy_pass http://127.0.0.1:8080;
    client_max_body_size 1m;
}
```

Give the other side `https://hooks.my-shop.example/`, and the secret by another way than an e-mail.

### Good to know

- One secret for each sender: if one leaks, the others are still good.
- To change a secret without losing a message, write the new one on a second line of your file, and start the server again. Ask the sender to use it, then take the old line away. Both are good in between, and `sign` uses the first line.
- A sender that does not get your answer sends again, with the same number: that is why the second time is a `200`, which tells it to stop. Remove the messages that you have dealt with after an hour, not before.
- A client that sends one letter now and then is let go after ten seconds, and nobody waits for it. The clocks of both servers must be right within five minutes.

## Ask for the six digits of a phone

![The phone of the customer shows six digits that change every thirty seconds; a thief who has the password alone does not get in.](login-codes/cover.svg)

**The situation.** One of your customers uses the same password everywhere. A forum was robbed last month, the password was in it, and tonight somebody in another country logs in with it. The six digits of a phone stop them: they change every thirty seconds, and the password alone no longer opens anything. Any application of one-time codes makes them, and your server needs no SMS and no other company.

**How it works.** Your server draws a secret for each account, and shows it once as a QR code. The phone and the server then compute the same six digits from the secret and the time. Nothing passes between them.

**In thirty years**: not made for that, a code is good for thirty seconds. It is an HMAC-SHA-1, because the standard of these codes says so (RFC 6238). It allows SHA-256 too, and several applications ignore it: their codes would be wrong. SHA-1 no longer proves that a file is the right one, since two files with one fingerprint were made; a code never rested on that, but on the secret, 160 random bits.

![A phone and your server share a secret, and make the same six digits every thirty seconds.](login-codes/drawing.svg)

### Try it

`login-codes phone` plays the phone. The code opens once:

```sh
login-codes new alice.login "My shop" alice@example.com
login-codes check alice.login $(login-codes phone alice.login)
login-codes check alice.login $(login-codes phone alice.login)
```

```text
…
welcome
this code was used: wait for the next one
```

The first line is a link, `otpauth://…`. To try it with your own phone, make a QR code of it. `qrencode` does, with `sudo apt install qrencode` or `brew install qrencode`:

```sh
login-codes new bob.login "My shop" bob@example.com | qrencode -t ansiutf8
```

Then somebody who has the password tries the codes one after the other:

```sh
login-codes new carol.login "My shop" carol@example.com
for code in 000001 000002 000003 000004 000005 000006; do login-codes check carol.login $code; done
```

After five wrong codes, it says `too many wrong codes: wait 30 seconds`. Then a minute, then two, up to about an hour. At that pace, a right guess takes forty years on average.

And one day the phone is at the bottom of a lake. Ten codes on paper, made in advance, open once each:

```sh
login-codes new dave.login "My shop" dave@example.com
login-codes paper dave.login > print-me.txt
login-codes check dave.login "$(head -1 print-me.txt)"
login-codes check dave.login "$(head -1 print-me.txt)"
```

```text
…
welcome
wrong code
```

### In your project

**In one command:** [`cookbook add login-codes`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-primitives getrandom
```

**2. Copy [codes.rs](login-codes/codes.rs), [login_file.rs](login-codes/login_file.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one has the link for the phone, `Login::link`, and the judge of a code. From the crate, it takes the hashes:

```rust
use bitcoin2050_primitives::{Sha256, hex, sha1};
```

```rust
/// Judges the code that a person types at that time, counted from 1970.
pub fn answer(&mut self, typed: &str, time_seconds: u64) -> Answer {
    let left_to_wait = self.closed_until_seconds.saturating_sub(time_seconds);
    if left_to_wait > 0 {
        return Answer::Wait { seconds: left_to_wait };
    }
    let typed: String = typed.split_whitespace().collect(); // a phone shows `492 039`
    let on_paper = Sha256::digest(typed.to_ascii_lowercase().as_bytes());
    if let Some(place) = self.paper_codes.iter().position(|code| *code == on_paper) {
        self.paper_codes.remove(place);
        self.mistakes = 0;
        return Answer::Welcome;
    }
    let now = time_seconds / SECONDS_PER_CODE;
    let mut numbers = now.saturating_sub(TOLERATED_CODES)..=now + TOLERATED_CODES;
    match numbers.find(|number| typed == code_of(&self.secret, *number)) {
        Some(number) if number <= self.last_used => Answer::UsedAlready,
        Some(number) => {
            (self.last_used, self.mistakes) = (number, 0);
            Answer::Welcome
        }
        None => {
            self.mistakes = self.mistakes.saturating_add(1);
            if let Some(more) = self.mistakes.checked_sub(FREE_MISTAKES) {
                let wait_seconds = FIRST_WAIT_SECONDS << more.min(MOST_DOUBLINGS);
                self.closed_until_seconds = time_seconds + wait_seconds;
            }
            Answer::Wrong
        }
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod codes;
mod held_file;
mod login_file;
mod new_file;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use codes::{Answer, Login};
```

**3. When somebody turns the codes on**, make a `Login`, keep `login.to_text()` in a column beside the password, and show `login.link("My shop", "alice@example.com")` as a QR code. Ask for a first code before you require them. Then show the ten codes of `login.new_paper_codes()`, for them to print: only their hashes are kept.

```rust,ignore
let mut login = Login::new()?;
println!("{}", login.link("My shop", "alice@example.com"));
println!("{}", login.new_paper_codes()?.join("\n"));
login_file::create(Path::new("alice.login"), &login)?;
```

**4. At each login**, ask for the password first, then for the code. Read the column, ask for the answer, and write the column again, whatever the answer: it holds the last code used and the wrong ones. Here a file stands for the column, and `typed` is a `String`:

```rust,ignore
let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
match login_file::update(Path::new("alice.login"), |login| login.answer(&typed, now))? {
    Answer::Welcome => println!("welcome"),
    Answer::Wrong => println!("this code is wrong"),
    Answer::UsedAlready => println!("this code was used: wait for the next one"),
    Answer::Wait { seconds } => println!("too many wrong codes: wait {seconds} seconds"),
}
```

The whole program is in [main.rs](login-codes/main.rs).

Two answers at the same moment would open twice with one code. [login_file.rs](login-codes/login_file.rs) takes a lock around the three steps; in a database, that is a transaction with `SELECT … FOR UPDATE`.

### Good to know

- The secret is as precious as a password, and it cannot be hashed: the server needs it. The file here is for its owner alone. Encrypt the column if others read your database.
- The code travels like the password: only on a page in HTTPS.
- Somebody lost the phone, and the paper too? Decide who may empty the column, and how they make sure of who is calling.
- The clock of the phone may be wrong by half a minute, and that of your server must be right.
- Whoever has the password can type wrong codes on purpose, and the true customer waits too, up to about an hour. So write to them at the first `too many wrong codes`: somebody knows their password. Once it is changed, `login.reopen()` ends the wait, or `login-codes reopen alice.login`.
- A false page that asks for the code and uses it at once still gets in. Against that, look at passkeys.

## Check an address that somebody typed

![A customer types a Bitcoin address of 42 letters for a refund; the form sees a wrong letter before the money leaves.](payment-form/cover.svg)

**The situation.** A customer asks for a refund in bitcoins, and types an address of 42 letters on a telephone. One wrong letter, and the money would be lost: nobody can call a payment back. Another one scans a QR code, which holds a link with an amount. Your form must take both, and say what is wrong in words that a customer understands.

**How it works.** An address holds a checksum, so a wrong letter is seen. The program also tells an address of a test network, where bitcoins are worth nothing, from a real one.

![A customer types an address; the right one is taken, and a wrong letter is seen.](payment-form/drawing.svg)

### Try it

```sh
payment-form "bitcoin:BC1QAR0SRRR7XFKVY5L643LYDNW9RE59GTZZWF5MDQ?amount=0.29&label=Shop"
payment-form bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdd
payment-form tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx
payment-form "bitcoin:?lightning=lnbc1"
```

```text
pay 0.29000000 BTC to bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq
A letter of this address is wrong or missing. Copy it again, whole.
This address is for tests: real bitcoins sent there would be lost.
This link has no Bitcoin address. Ask for one.
```

### In your project

**In one command:** [`cookbook add payment-form`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-primitives
```

**2. Copy [payment.rs](payment-form/payment.rs) in your folder `src`.** It imports what the crate knows of addresses:

```rust
use bitcoin2050_primitives::SerializedAmount;
use bitcoin2050_primitives::address::{
    AddressError, AddressPrefixes, Destination, decode_destination, encode_destination,
};
```

It gives a `Payment`, or the sentence for the customer:

```rust
pub struct Payment {
    /// Always written the same way, whatever was typed: compare it, keep it.
    pub address: String,
    /// In satoshis inside. Nothing when the link asks for no amount.
    pub amount: Option<SerializedAmount>,
    /// What the output of the transaction holds.
    pub script: Vec<u8>,
}
```

```rust
/// The errors of the crate say what is wrong to a developer. A customer needs to know what to do.
fn advice(address: &str, error: &AddressError) -> String {
    let is_for_tests = AddressPrefixes::of_address(address).is_some();
    let advice = match error {
        _ if is_for_tests => "This address is for tests: real bitcoins sent there would be lost.",
        AddressError::Bech32(_) | AddressError::Base58ChecksumOrLength => {
            "A letter of this address is wrong or missing. Copy it again, whole."
        }
        _ => "This is not a Bitcoin address.",
    };
    advice.to_owned()
}
```

At the top of your `main.rs`:

```rust,ignore
mod payment;

use payment::read_payment;
```

**3. Call it with what the form sends**, on your server, and not only in the browser. `typed` is a `String`:

```rust,ignore
match read_payment(&typed) {
    Ok(payment) => println!("pay to {}, amount {:?}", payment.address, payment.amount),
    Err(advice) => println!("{advice}"), // for the customer
}
```

The whole program is in [main.rs](payment-form/main.rs).

### Good to know

- A few addresses are well written, and no key protects them: they are kept for later versions of Bitcoin. Whoever comes first would take the money, so the form refuses them, and says why.
- Some links leave the place of the address empty, and give it among their options, `bitcoin:?bc=bc1q…` (BIP 321). It is read there, and the first one that can be paid is taken.
- Keep the address that comes back, and not the text that was typed: the same address can be written in capitals or in small letters.
- `payment.amount` is in satoshis, a whole number. It never goes through a floating-point number, where 0.29 becomes 28,999,999 satoshis.
- `payment.script` is what the output of your transaction must hold.
- A good address can still be that of a thief: some programs change what you copy. Show it again, whole, before paying.

## Find the payments to an address, and add them up

![A supplier says that you never paid; the program finds each payment to their address, on your own computer.](payments-to/cover.svg)

**The situation.** A supplier says that you never paid. You have the address that they gave you, and a node, but no wallet watches that address, and you do not want to tell a website what you are looking for. This program reads the blocks and shows each payment.

![Blocks are searched for one address, and its payments are added up.](payments-to/drawing.svg)

### Try it

The sample has 123 blocks of a test network, one a line:

```sh
payments-to bcrt1pjpk0vlgqqrffepufdelf089y0677aqnpgp8m4q74us57shh669lsthuz4t sample/blocks.hex
```

```text
80c46d3118267503766a6cc14362adfadd9bc590b8fc5dedf1a05ccbc2758d1b pays 50.00000000 BTC
…
6000.00019870 BTC in all, blocks read: 123
```

Your node gives its own blocks in this form with `getblock <hash> 0`. A file without a block, after a command that failed for example, is an error, and not "nothing was paid".

### In your project

**In one command:** [`cookbook add payments-to`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-primitives
```

**2. Copy [payments.rs](payments-to/payments.rs) in your folder `src`.** What it imports:

```rust
use std::error::Error;

use bitcoin2050_primitives::address::{AddressError, AddressPrefixes, decode_destination};
use bitcoin2050_primitives::{Block, BlockIntegrity, SerializedAmount, Txid, hex};
```

An output holds a script, not an address. So the address is turned into its script once, and only bytes are compared:

```rust
/// What this block pays to that script, one entry for each output.
pub fn payments_to(script: &[u8], block: &Block) -> Vec<Payment> {
    let mut payments = Vec::new();
    for transaction in &block.transactions {
        for output in &transaction.outputs {
            if output.script_pubkey == *script {
                payments.push(Payment { txid: transaction.txid(), amount: output.value });
            }
        }
    }
    payments
}
```

At the top of your `main.rs`:

```rust,ignore
mod payments;

use std::collections::HashSet;

use payments::{payments_to, read_block, script_of};
```

**3. Call it for each block that comes.** Here a file has one on each line, in hexadecimal, as a node gives them:

```rust,ignore
let script = script_of("bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq")?;
let mut known_blocks = HashSet::new();
for line in std::fs::read_to_string("blocks.hex")?.lines() {
    let block = read_block(line)?;
    if !known_blocks.insert(block.block_hash()) {
        continue; // written twice in the file, it pays once
    }
    for payment in payments_to(&script, &block) {
        println!("{} pays {}", payment.txid, payment.amount); // `payment.amount.0` is in satoshis
    }
}
if known_blocks.is_empty() {
    return Err("there is no block in this file, so there is no answer".into());
}
```

The whole program is in [main.rs](payments-to/main.rs).

### Good to know

- The total is what came in, and not what is left: a payment spent since then still counts. For what is left, take [`snapshot`](../snapshot/README.md).
- A payment in the last block may still go away with that block. For a large sum, wait for six blocks after it.
- One block is in memory at a time, so the file may hold the whole chain. A block that is there twice counts once, and an amount that was damaged on the way is seen.
- "Nothing was paid" is about the blocks that it read: look at how many there were. It also says the network of the address, since one of the main network is never paid in the blocks of another.

## See what a transaction spends and whom it pays

![A customer pastes 1,174 letters and says that they paid; the program tells whom these letters pay, and how much.](read-transaction/cover.svg)

**The situation.** "I paid you, look", writes a customer, and pastes 1,174 letters. It is a transaction as nodes pass it around. Before you answer, you want to know whom it pays and how much, without pasting it on a website that you do not know.

![The hexadecimal of a transaction becomes what it spends and whom it pays.](read-transaction/drawing.svg)

### Try it

```sh
read-transaction sample/transaction.hex regtest
```

```text
transaction fd0bb53138ce92850f101f2b431eb81f53b2140ecb83644543c2498cbd264308
345 vbytes
spends output 0 of e8a2f52827bdebd5be2d640adea4d5c08c7b9d9921b0134cca455341a15a5baa
spends output 1 of e8a2f52827bdebd5be2d640adea4d5c08c7b9d9921b0134cca455341a15a5baa
spends output 0 of 070aacc6e44c5bc0f84002691fce376d2f63302ba51b919bb03e17d607f13d81
pays 0.99992870 BTC to bcrt1qcaffqvzjv09lxg86nfgwa80h9k5zerm64hurqs
pays 1.25000000 BTC to bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa
```

You can paste the letters themselves in place of the file. Leave `regtest` out for the main network: the same bytes make another address on each one.

### In your project

**In one command:** [`cookbook add read-transaction`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-primitives
```

**2. Copy [reading.rs](read-transaction/reading.rs) in your folder `src`.** What it imports:

```rust
use std::error::Error;
use std::fmt::{self, Display};

use bitcoin2050_primitives::address::{AddressPrefixes, Destination, encode_destination};
use bitcoin2050_primitives::{OutPoint, SerializedAmount, Transaction, Txid, hex};
```

It gives a struct with what the transaction spends and pays:

```rust
pub struct Reading {
    /// The name of the transaction, the one to look for in an explorer.
    pub txid: Txid,
    /// What its fee is counted on.
    pub size_vbytes: u64,
    /// The coins that it spends. Nothing for the first transaction of a block, which makes new ones.
    pub spends: Vec<OutPoint>,
    pub pays: Vec<Paid>,
}
```

```rust
pub struct Paid {
    /// `amount.0` is in satoshis.
    pub amount: SerializedAmount,
    /// Nothing for an output that no address names, such as one that holds data.
    pub address: Option<String>,
}
```

At the top of your `main.rs`:

```rust,ignore
mod reading;

use bitcoin2050_primitives::address::AddressPrefixes;

use reading::read_transaction;
```

**3. Call it.** `text` is a `String`, the transaction in hexadecimal:

```rust,ignore
let reading = read_transaction(&text, &AddressPrefixes::MAINNET)?;
println!("{}, {} virtual bytes", reading.txid, reading.size_vbytes);
for paid in &reading.pays {
    println!("{} to {}", paid.amount, paid.address.as_deref().unwrap_or("no address"));
}
```

The whole program is in [main.rs](read-transaction/main.rs).

### Good to know

- That it reads well does not say that it was sent, nor that it is valid: anybody can write one. For its signatures, take [verify-transaction](../script/README.md#know-whether-a-transaction-is-valid-and-why-not). Whether it is in a block, only the chain says.
- An input says neither how much it spends nor from which address: that is in the transaction that it names. The next recipe looks there.
- Some outputs have no address, such as those that hold data: `address` is then `None`.

## Compute the fee of a transaction

![A withdrawal has waited since this morning; what goes in, less what comes out, tells its fee, and whether it is too low.](fee-of/cover.svg)

**The situation.** A withdrawal has waited since this morning. Is its fee too low? The transaction does not say: a fee is what the inputs hold, less what the outputs pay, and the inputs only name the transactions where their money is. With those, this program gives the number that miners compare, the fee for each virtual byte.

![What the inputs hold, less what the outputs pay, is the fee.](fee-of/drawing.svg)

### Try it

Give the transaction, then files that hold those it spends, alone or in their blocks:

```sh
fee-of sample/transaction.hex sample/blocks.hex
```

```text
fee: 0.00003450 BTC
10.00 satoshis per virtual byte
```

If one is missing, the program names it, and `getrawtransaction` with that name gives it to you.

### In your project

**In one command:** [`cookbook add fee-of`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-primitives
```

**2. Copy [fee.rs](fee-of/fee.rs) in your folder `src`.** What it imports, then the function:

```rust
use std::collections::HashMap;
use std::error::Error;

use bitcoin2050_primitives::{Block, SerializedAmount, Transaction, Txid, hex};
```

```rust
/// The fee, `fee.0` in satoshis. Each amount is read in the transaction that made the coin: its name is the hash of its bytes, so
/// nobody can lie about it.
pub fn fee_of(
    transaction: &Transaction,
    earlier: &Earlier,
) -> Result<SerializedAmount, Box<dyn Error>> {
    if transaction.is_coinbase() {
        return Err("it is the first of its block: it takes the fees, and pays none".into());
    }
    let mut fee_sats: i128 = 0;
    for input in &transaction.inputs {
        let origin = &input.previous_output;
        let parent = earlier.get(&origin.txid);
        let parent = parent.ok_or_else(|| format!("transaction {} is missing", origin.txid))?;
        let output = parent.outputs.get(usize::try_from(origin.output_index)?);
        let output = output.ok_or("it spends an output that does not exist")?;
        fee_sats += i128::from(output.value.0);
    }
    for output in &transaction.outputs {
        fee_sats -= i128::from(output.value.0);
    }
    if fee_sats < 0 {
        return Err("it pays more than it spends: no block can hold it".into());
    }
    Ok(SerializedAmount(fee_sats.try_into()?))
}
```

At the top of your `main.rs`:

```rust,ignore
mod fee;

use fee::{Earlier, fee_of, rate_of, transactions_in};
```

**3. Call it**, with the earlier transactions by their names. Each line of a file has one transaction in hexadecimal, or a whole block. These are the two files of the example above:

```rust,ignore
let mut earlier = Earlier::new();
for line in std::fs::read_to_string("sample/blocks.hex")?.lines() {
    for transaction in transactions_in(line)? {
        earlier.insert(transaction.txid(), transaction);
    }
}
let mine = transactions_in(&std::fs::read_to_string("sample/transaction.hex")?)?;
let mine = mine.first().ok_or("no transaction in this file")?;
let fee = fee_of(mine, &earlier)?;
println!("fee: {fee}, {:.1} satoshis a virtual byte", rate_of(fee, mine));
```

The whole program is in [main.rs](fee-of/main.rs).

### Good to know

- Never take the amounts of the inputs from somebody else's word: a wallet that believed a wrong one would give the rest to the miner. Here each amount comes from a transaction whose name is the hash of its bytes.
- `fee.0` is in satoshis, of which there are a hundred million in a bitcoin.
