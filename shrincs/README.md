# Sign for decades: seven programs with SHRINCS

Contracts, archives, licenses, updates of a machine: some things must still be trusted in thirty years, when a quantum computer may forge the signatures of today. These programs sign them with [`bitcoin2050-shrincs`](https://github.com/bitcoin-2050/shrincs-rs), whose signatures are made to resist one. Nothing here has to do with a currency.

**Its speed**: on ARM, a signature is checked in 25 µs, and a [short one](#make-short-signatures) in 4.0 µs. Making one takes 46 ms, and it is long, 5,777 bytes: this is for what is signed once and checked many times. [Beside the other signatures](#beside-the-other-signatures), those that a quantum computer would forge too, and [how long the programs take](#how-fast).

**Against a quantum computer**: the signatures are those of SHRINCS (BIP 363, still a draft). They rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. The scheme aims at the first of the five security levels of NIST: 128 bits against an ordinary computer, 64 against a quantum one. It follows SLH-DSA (FIPS 205), a standard of NIST, with parameters that are not in the standard: where a rule asks for a certified algorithm, this is none.

A signature says who wrote something, and that nobody changed it. It hides nothing: whoever has the file reads it. To hide it on the way, see [a call between two computers](../private-line/README.md#send-a-file-encrypted) or [a device and its radio](../small-devices/README.md#who-can-listen-who-can-speak).

## Before you start

**You want one of them alone?** [`cookbook take sign-files`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-shrincs
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `sign-files`, `signed-folder`. On Windows, type all of this in Git Bash, that Git installs.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

Then make the two keys that most of these recipes ask for:

```sh
sign-files keygen my.secret my.public
```

```text
my.secret: keep it for yourself
my.public: give it to those who verify
```

`my.secret` is 82 bytes that only your account reads. Whoever has them signs in your name: copy it to a safe place, never to a site, a mail or a repository. A copy that others can read is refused, with the command that closes it, `chmod 600 my.secret`. Linux shows so the files of most USB keys, and `chmod` does nothing there: bring the key in the memory of the computer, `install -m 600 <the key> /dev/shm/my.secret`, and remove it when you have signed. None of these programs writes over a file that is there, a key least of all. One that is stopped in the middle leaves a file whose name ends in `.being-written`: it is worth nothing, and goes away when you write that file again. When none of these programs runs, `rm *.being-written` takes them all.

## What do you have?

| You have | Take |
| --- | --- |
| files that others download | [sign-files](#sign-the-files-that-you-publish) |
| a key that could be stolen, in products that you no longer reach | [safe-key](#change-a-key-that-was-stolen) |
| a device to update from afar | [device-update](#update-a-device) |
| an archive to keep for years | [signed-folder](#sign-a-whole-folder) |
| a record that nobody may rewrite | [signed-journal](#keep-a-journal-that-nobody-rewrites) |
| a program to sell, that works without a network | [license-keys](#make-license-keys) |
| so little room that a signature of 5,777 bytes is too long | [sign-with-state](#make-short-signatures) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| sign a file | 85 ms, and 66 ms with ssh-keygen and Ed25519 | **0.32 s**, instead of 0.44 s with ssh-keygen and Ed25519 |
| sign a folder of 5,000 files, 250 MB | 0.32 s | 1.07 s |
| check 20,000 short signatures, of a key that counts them | **86 ms**, instead of 0.41 s with Ed25519 | **0.38 s**, instead of 1.00 s with Ed25519 |
| check 5,000 signatures made without a count | **0.12 s**, instead of 0.36 s with SLH-DSA-SHA2-128s | **0.58 s**, instead of 3.59 s with SLH-DSA-SHA2-128s |
| the same 5,000, beside a scheme on lattices | 0.12 s, and 0.11 s with ML-DSA-44 | 0.59 s, and 0.24 s with ML-DSA-44 |
| make a key, and five signatures without a count | **0.24 s**, instead of 0.35 s with SLH-DSA-SHA2-128s | **0.73 s**, instead of 3.73 s with SLH-DSA-SHA2-128s |
| the same key and signatures, beside a scheme on lattices | 0.24 s, and 9 ms with ML-DSA-44 | 0.73 s, and 4 ms with ML-DSA-44 |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py shrincs`. It builds what it needs.

Where the usual tool is ahead:

- **Sign a file**: Ed25519 takes much less work, and a quantum computer would forge it.
- **The same 5,000, beside a scheme on lattices**: ML-DSA is faster. It rests on lattices, a younger problem than SHA-256.
- **The same key and signatures, beside a scheme on lattices**: ML-DSA signs with far less work, on lattices again.

## Beside the other signatures

For what is signed in 32 bytes, the SHA-256 of a file for example. The sizes are in bytes, and the times are those of one thread of a 64-bit ARM processor:

| | Public key | Signature | Check | Sign | A standard | A quantum computer |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| SHRINCS, [short](#make-short-signatures), the first one of a key | 48 | 548 | 4.0 µs | 1.9 ms | no, a draft | as far as is known, it would only try faster, and still need far too many tries to forge one |
| SHRINCS | 48 | 5,777 | 25 µs | 46 ms | no, a draft | as far as is known, it would only try faster, and still need far too many tries to forge one |
| SLH-DSA-SHA2-128s | 32 | 7,856 | 73 µs | 69 ms | FIPS 205 | rests on SHA-256 too |
| LMS, 1,024 signatures for a key (H10, W8) | 56 | 1,452 | not measured | not measured | SP 800-208, RFC 8554 | rests on SHA-256 too |
| ML-DSA-44 | 1,312 | 2,420 | 21 µs | 0.16 ms | FIPS 204 | made to resist one, on a younger problem, lattices |
| Ed25519 | 32 | 64 | 21 µs | 0.007 ms | FIPS 186-5 | would forge it |

The times come from [the page of the crate](https://github.com/bitcoin-2050/shrincs-rs), with the versions of the others and the other crates of SHRINCS. `python3 speed.py shrincs` measures the same schemes on your computer.

- **Signed once, checked many times, for years**: SHRINCS. With a machine that can keep a count, the key and the first signature take 596 bytes together, where ML-DSA-44 takes 3,732.
- **A rule asks for a standard, and one machine signs**: LMS, or XMSS, that is in the same standard. They keep a count, as the short signatures here, and a number that serves twice gives the key away there too. A key of theirs signs nothing more once its count is over; one of SHRINCS goes on, with long signatures.
- **Thousands of signatures to make each second, that must resist too**: ML-DSA-44, which makes them far faster.
- **A token at each request, the messages of a chat**: what counts there is a signature that is small and quick to make, and SHRINCS is neither. Take Ed25519, or [`p521-schnorr`](../p521-schnorr/README.md): such a computer would forge them, which does no harm to what is worth nothing tomorrow.

## What the recipes share

In your project, start with these two steps, once:

**1. Add the crates.** `bitcoin2050-primitives` is there for the SHA-256 of a large file:

```sh
cargo add bitcoin2050-shrincs bitcoin2050-primitives getrandom
```

**2. Copy [files.rs](shared/files.rs), [keys.rs](shared/keys.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`**, and write `mod files;`, `mod keys;` and `mod held_file;` at the top of your `main.rs`. The first one writes files whole or not at all, and never over another one. The second one makes the keys and reads them back. The third one is for the first: Windows does not remove a file that somebody holds. `structure` is the shape of your keys, `structure_of_keys()` for those that `sign-files` makes:

```rust
/// As much work as making the key: once, when your program starts. `structure` is that of your keys: one bit changed in the file can say another
/// one, that would take hours to check.
pub fn read_secret_key(path: &Path, structure: FxmssStructure) -> Result<SecretKey, String> {
    let secret_key = read_unchecked(path, structure)?;
    if !secret_key.is_consistent_with(structure, Sha256Engine::fastest()) {
        return Err(named(path, &DAMAGED));
    }
    Ok(secret_key)
}
```

Each recipe then adds one file of its own. In each there is a line `CONTEXT`: it says what the signature is for, and is the same on both sides. Write your own words there, and a signature made for one use is worth nothing in another.

Add `--features arm-sha2,x86-avx2` to `cargo add bitcoin2050-shrincs`, and the crate uses the instructions of the processor: on ARM, a signature takes 291 ms without them, and 46 ms with them; on an x86-64 processor of 2013, 1.05 s without them, and 0.14 s with them. The first feature is for 64-bit ARM processors, the second for x86-64. Both may be on together, for any computer. This book has them on, and [its speeds](#how-fast) too. For a device without an operating system, leave them out.

## Sign the files that you publish

![You sign the program that you publish, and whoever downloads it sees at once a file that somebody swapped.](sign-files/cover.svg)

**The situation.** You publish a program, and four thousand people download it from your site and from three mirrors. One night somebody enters one of the mirrors and puts their own file under the same name. The download works, the size is about right, and nobody notices for a month. With a signature beside each file, whoever checks it sees at once that this one is not yours, wherever it came from.

**In thirty years**: still proves who signed. The signature rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. It does not say when: write the date in what you sign.

![You sign the file that you publish, and those who download it know that it is yours.](sign-files/drawing.svg)

### Try it

With the two keys that `sign-files keygen my.secret my.public` makes, those [made above](#before-you-start):

```sh
sign-files sign my.secret sample/access.log access.sig
sign-files verify my.public sample/access.log access.sig
```

```text
access.sig: signed
sample/access.log: a good signature
```

Change one letter of the file, or send another signature: `verify` answers "this signature is not that of this message, in this context, by this key", and its exit code is 1.

### In your project

**In one command:** [`cookbook add sign-files`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1.** and **2.** are [above](#what-the-recipes-share).

**3. Copy [signing.rs](sign-files/signing.rs) in your folder `src`:**

```rust
use std::error::Error;
use std::io::Write;
use std::path::Path;

use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};

use crate::files::{Readers, hash_of, read_small, write_new};
use crate::keys::{SIGNATURE_BYTES, refusal};

/// Says what these signatures are for: one made here is good for nothing elsewhere. Write your own, the same on both sides.
const CONTEXT: &[u8] = b"SHA-256 of a file of my-product v1";

/// Writes the signature in a file of its own, 5,777 bytes.
pub fn sign(secret_key: &SecretKey, file: &Path, signature: &Path) -> Result<(), Box<dyn Error>> {
    // The SHA-256 stands for the file, which may be larger than the memory.
    let (_, sha256) = hash_of(file)?;
    let made = sign_stateless(&sha256, CONTEXT, secret_key, None)?;
    write_new(signature, Readers::Everybody, |file| file.write_all(made.as_bytes()))?;
    Ok(())
}

/// `public_key` is the 48 bytes that you gave: in your program, or in a file.
pub fn check(public_key: &[u8], file: &Path, signature: &Path) -> Result<(), String> {
    let (_, sha256) = hash_of(file)?;
    let read = read_small(signature, SIGNATURE_BYTES)?;
    let verified = verify(&sha256, &read, CONTEXT, public_key);
    verified.map(|_| ()).map_err(|error| refusal(&error, file, signature))
}
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod keys;
mod signing;

use std::path::Path;

use keys::{read_public_key, read_secret_key, structure_of_keys};
use signing::{check, sign};
```

**4. Call it**, to sign on your side, then to check on the side of those who download:

```rust,ignore
let secret_key = read_secret_key(Path::new("my.secret"), structure_of_keys()?)?;
sign(&secret_key, Path::new("access.log"), Path::new("access.sig"))?;
```

```rust,ignore
let public_key = read_public_key(Path::new("my.public"))?;
check(&public_key, Path::new("access.log"), Path::new("access.sig"))?;
```

An error says why: `check` never says yes to a file that is not yours. Both are in [main.rs](sign-files/main.rs).

**5. Publish** `access.sig` beside each file, and `my.public` somewhere else than on the mirrors: in your program, in its source, on your card. A thief who can change both the file and the key makes a pair that agrees.

### Good to know

- You have lost `my.public`? `sign-files public my.secret my.public` makes it again.
- The scheme is a draft, and may change. Write the version of the crate beside what you keep for long.
- Two people out of three must agree before anything goes out? That is [release-gate](../script/README.md#let-two-people-out-of-three-decide), with the same signatures.
- Your key was stolen? Whoever trusts it cannot know. The [next recipe](#change-a-key-that-was-stolen) prepares for that day.

## Change a key that was stolen

![The laptop that signs your updates is stolen: a key in your safe names a new one, and your alarms refuse the thief.](safe-key/cover.svg)

**The situation.** Two thousand of your alarm systems hang on walls, each with your public key in it. The secret one is on the laptop that makes your releases, and in June the laptop is stolen from a car. The thief can now sign an update for all of them, and you have no way to tell them to stop believing this key: it is the only one that they know.

**How it works.** Make two keys. The main one goes in a safe, on a USB key, and signs one thing only: "today, the key that signs is this one, number 1". The laptop has the other. Your products know the main one. The day the laptop is stolen, you open the safe and sign a second sentence: "it is that one, number 2". A product that has read number 2 refuses number 1 from then on.

**In thirty years**: still proves who signed. The certificate and the signature rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. A thief needs no such computer: they take the key, and this recipe takes it back from them.

![The main key stays in a safe and names the key that signs; the day it is stolen, it names another.](safe-key/drawing.svg)

### Try it

The main key, the key of a laptop, and the certificate that links them:

```sh
sign-files keygen main.secret main.public
sign-files keygen laptop.secret laptop.public
safe-key certify main.secret 1 laptop.public laptop.certificate
safe-key accept main.public laptop.certificate alarm
sign-files sign laptop.secret sample/access.log release.sig
safe-key verify main.public alarm sample/access.log release.sig
```

```text
main.secret: keep it for yourself
main.public: give it to those who verify
laptop.secret: keep it for yourself
laptop.public: give it to those who verify
laptop.certificate: key 1, trusted by the main key
alarm: key 1 is trusted from now on
release.sig: signed
sample/access.log: a good signature of key 1
```

The laptop is stolen. A new one, with number 2:

```sh
sign-files keygen second.secret second.public
safe-key certify main.secret 2 second.public second.certificate
safe-key accept main.public second.certificate alarm
```

```text
second.secret: keep it for yourself
second.public: give it to those who verify
second.certificate: key 2, trusted by the main key
alarm: key 2 is trusted from now on
```

Now play the thief. What the stolen laptop signs is refused, in the last line of the first example. Send its certificate again, `safe-key accept main.public laptop.certificate alarm`, and the product answers: "key 1 is not newer than key 2, trusted today".

### In your project

**In one command:** [`cookbook add safe-key`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1.** and **2.** are [above](#what-the-recipes-share).

**3. Copy [trust.rs](safe-key/trust.rs) and [kept.rs](shared/kept.rs) in your folder `src`**, and [signing.rs](sign-files/signing.rs) of the recipe before. It is the same file there: the words of its line `CONTEXT` must be the same where you sign and in the product. This part is for the product:

```rust
/// What a product knows: the main public key, that never changes, and the certificate of the working key of today.
pub struct Product<'product> {
    pub main_public_key: &'product [u8],
    /// The folder where it keeps the certificate. Nobody else may write in it: an older certificate is good too, and whoever puts it back there
    /// brings the stolen key back.
    pub folder: &'product Path,
}
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod kept;
mod keys;
mod signing;
mod trust;

use std::path::Path;

use keys::read_public_key;
use trust::Product;
```

**4. Call it** each time your product checks something. `main.public` was put in it when you made it:

```rust,ignore
let main_public_key = read_public_key(Path::new("main.public"))?;
let product = Product { main_public_key: &main_public_key, folder: Path::new("product") };
let trusted = product.trusted()?.ok_or("no key is trusted yet: accept a certificate")?;
signing::check(&trusted.public_key, Path::new("release.zip"), Path::new("release.sig"))?;
```

**5. Send the certificate with everything that you sign.** The product calls `product.accept(Path::new("certificate-2.cert"))` before it checks the rest: the new key arrives by the same road as the first thing that it signs. The whole program is in [main.rs](safe-key/main.rs).

### Good to know

- Sign again, with the new key, what must go on being accepted: what the old one signed is refused, even what you signed yourself before the theft.
- The product keeps the certificate that it believes in its folder, here `alarm`. Let nobody else write in it: certificate 1 is truly signed, and whoever puts it back there brings the stolen key back.
- The certificate is there twice, `certificate` and `certificate.copy`: a disk may lose a bit in thirty years, and one good file is enough. The next `accept` mends the other one. Both are damaged? The product trusts no key any more: somebody has to go there, and put the last certificate in both.
- A product that has not received certificate 2 still believes the thief. Send it by every road that you have, and quickly.
- Numbers go up, and never down: after 4294967295 by mistake, no other key could follow. So `certify` refuses a number above 1000.
- Make two copies of the main key, in two places. If it is lost, you can no longer change anything; if it is stolen, everything is to do again.

## Update a device

![The tills of three hundred shops update themselves at night, and refuse a program that would copy the cards.](device-update/cover.svg)

**The situation.** You make a cash register, and three hundred shops have one. It downloads its updates by itself, at night, over the network of the shop. Anybody on that network can answer in the place of your server, and send a program that copies the cards. Or they send a true update of yours, from last year, with the hole that you have closed since. Or they say each night that there is nothing new, and the register keeps its hole.

**How it works.** You sign each version with its number, and with a promise: the next one comes within ninety days, even if nothing has changed. The device takes what you signed, if its number is higher. When the promised day has passed, it says so: somebody may stand between you and it. It keeps what you signed beside the image, and looks at both each time that it starts: a disk loses a bit one day, and the same update then mends it.

**In thirty years**: still installs what you signed, and nothing else. The signature rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. The image itself is open to all.

![A device installs what you made, newer than what it has, and nothing else.](device-update/drawing.svg)

### Try it

You are the maker, then the device. The two keys are those [made above](#before-you-start). You took this program alone? `device-update keygen my.secret my.public` makes them too:

```sh
device-update pack my.secret sample/access.log 1 90 v1.update
device-update pack my.secret sample/coins.json 2 90 v2.update
device-update install my.public v2.update device
device-update check my.public device
device-update look device
```

```text
v1.update: version 1, signed
v2.update: version 2, signed
device: version 2 is installed
device: version 2, as it was signed
device: version 2, and the next one comes within 90 days
```

The image is in `device/image`. Now somebody sends the old one again, `device-update install my.public v1.update device`. The device refuses it: "version 1 is not newer than 2, which is installed". Change one byte of an update, anywhere, and it is refused too.

Now be the disk that loses a bit, after ten years on a wall: `printf X | dd of=device/image bs=1 seek=10 conv=notrunc`. `check` and `look` both answer "version 2, and its image is damaged: install this update again, or a newer one", with exit code 1. Do it, `device-update install my.public v2.update device`, and all is well again.

Keep every update away from it, and in ninety days `look` answers "version 2, and the next one was due 1 day ago: somebody may be keeping the updates from this device", with exit code 1. Let the device call it each day, and show it, or tell you by another road.

### In your project

**In one command:** [`cookbook add device-update`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1.** and **2.** are [above](#what-the-recipes-share).

**3. Copy [update.rs](device-update/update.rs) and [kept.rs](shared/kept.rs) in your folder `src`**, on both sides. `pack` is for you, `install` for the device. Before this line, it believes nothing of what it received:

```rust
// Nothing of the update is believed before this line.
verify(header, signature, CONTEXT, public_key)
    .map_err(|error| named(update, &error.explanation()))?;
let header = Header::read_from(header).map_err(|error| named(update, &error))?;
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod kept;
mod keys;
mod update;

use std::path::Path;

use keys::read_public_key;
use update::{Device, check, install};
```

**4. Call it** in the device, when an update has arrived. The number 1 is the model of this device: a cash register is 1, and a scale is 2 for example.

```rust,ignore
let public_key = read_public_key(Path::new("my.public"))?;
let device = Device::at(Path::new("device"), 1)?;
let version = install(&public_key, Path::new("v2.update"), &device)?;
```

You give a model to each of your products. It is written in the device when you make it, and signed in each update, `device-update pack my.secret image 3 90 v3.update 2` for the scale. Without it, two products with the same key would take the updates of each other.

Then look at the image each time that the device starts, before it runs. An error means that it is not the one that you signed: do not run it, and ask for the update again. `check` writes nothing, so the disk may be there to read only:

```rust,ignore
let version = check(&public_key, &device)?;
```

The whole program is in [main.rs](device-update/main.rs).

**5. Put `my.public` in the device when you make it**, and keep `my.secret` away from the server that sends the updates: whoever enters that server can then send nothing false.

### Good to know

- A power cut leaves the old version or the new one, never half of one. The new image is read back from the disk before it takes its place.
- The version and your signature are there twice, `version` and `version.copy`, each with its SHA-256: a disk that loses a bit in thirty years does not stop the updates, and the next one mends it. Both files are damaged? The device takes no update any more, since it cannot tell the old ones: somebody has to go there, look at it, remove these two files, and install the last update.
- The image is there once. If the device has the room, keep `v2.update` in it too, outside of its folder: your program then mends the image without a network.
- Two updates that arrive at once do not mix: the second is told to wait.
- A download that stopped before its end is told: "v2.update: 6000 bytes of 6143: it was cut on its way".
- The same image, signed again under a new number to say that no update is kept away, is not written again: it takes no room, and wears no disk.
- `look` goes by the clock of the device. Without one that is right, or with one that the network sets, it proves nothing.
- Versions go up, and never down: after 4294967295 by mistake, no update could follow. So `pack` refuses a version above 1000000000, which leaves room for a date, 20261227.
- Let nobody else write in the folder of the device. `check` refuses an image that they changed, and not an old one of yours, that they put back with all its files. Keep `my.public` where they cannot write either.
- An image of 1 GB takes 2 MB of memory.
- Everybody can read an update. For a radio, or an image that must stay secret, see [the updates of small devices](../small-devices/README.md#update-a-device-by-radio-with-what-changed).
- A stolen key can be changed if the device knows a main one: see [the recipe before](#change-a-key-that-was-stolen).

## Sign a whole folder

![A notary signs the papers of a house once; twenty years later, the plan that somebody changed is named.](signed-folder/cover.svg)

**The situation.** You are a notary, and you give your clients the papers of their house on a USB key: 140 files, the deed, the plans, the photographs. Twenty years later there is a dispute about a wall, and somebody comes with a plan on which the wall is one metre further. Which of the two plans is the one that you gave? One signature for the whole folder answers, and names the file that is different.

**In thirty years**: still shows a change, and proves who signed. The list and its signature rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. They do not say when: write the date in one of the files.

![One signature for a whole folder; years later, the name of each file that changed.](signed-folder/drawing.svg)

### Try it

A small folder, signed, then checked, with the two keys [made above](#before-you-start). You took this program alone? `signed-folder keygen my.secret my.public` makes them too:

```sh
mkdir -p papers/plans && cp sample/coins.json papers/deed.json && cp sample/chain.txt papers/plans/wall.txt
signed-folder sign my.secret papers papers.signed
signed-folder check my.public papers papers.signed
```

```text
papers: 2 files signed
papers: 2 files, all as signed
```

Then move the wall, remove the deed, and add a paper:

```sh
echo "one metre further" > papers/plans/wall.txt && rm papers/deed.json && echo "a letter" > papers/letter.txt
signed-folder check my.public papers papers.signed
```

It answers `removed: deed.json`, `changed: plans/wall.txt`, then `added: letter.txt`, and `papers: this is not what was signed`. Its exit code is 1.

The folder may also be that of the programs of a machine. A file that may run now and could not when it was signed is named, `may run now: report.txt`, and so is one that runs with the rights of its owner, `runs with the rights of its owner now: bin/look`: this is how a thief leaves a door open without changing a byte.

### In your project

**In one command:** [`cookbook add signed-folder`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1.** and **2.** are [above](#what-the-recipes-share).

**3. Copy [list.rs](signed-folder/list.rs) in your folder `src`**, and `cargo add unicode-normalization`, for the names with accents. The list has a line for each file, its SHA-256 and its name, then one for each file that may run, and the signature is its last line:

```rust
/// Signs what the folder holds now. Nothing is written in it: the signed list is a new file, that you keep beside.
pub fn sign(
    secret_key: &SecretKey,
    folder: &Path,
    signed: &Path,
) -> Result<Content, Box<dyn Error>> {
    let content = content_of(folder)?;
    if content.files.is_empty() {
        // A USB key that is not in, for example: a signature would say that all is well.
        return Err(named(folder, &"there is no file in it, and nothing was signed").into());
    }
    let mut list = String::new();
    for (name, file) in &content.files {
        writeln!(list, "{}  {}", file.sha256, in_a_list(name))?;
    }
    if content.files.values().all(|file| file.rights.is_some()) {
        writeln!(list, "{WITH_RIGHTS}")?;
    }
    for (name, file) in &content.files {
        match file.rights {
            Some(Rights::Run) => writeln!(list, "{MAY_RUN}{name}")?,
            Some(Rights::RunAsItsOwner) => writeln!(list, "{RUNS_AS_ITS_OWNER}{name}")?,
            Some(Rights::Read) | None => {}
        }
    }
    let signature = sign_stateless(list.as_bytes(), CONTEXT, secret_key, None)?;
    writeln!(list, "{SIGNATURE_LINE}{}", hex::encode(signature.as_bytes()))?;
    write_new(signed, Readers::Everybody, |file| file.write_all(list.as_bytes()))?;
    Ok(content)
}
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod keys;
mod list;

use std::path::Path;

use keys::{read_public_key, read_secret_key, structure_of_keys};
use list::{content_of, differences, read_signed, sign};
```

**4. Call it.** Once, to sign the folder:

```rust,ignore
let secret_key = read_secret_key(Path::new("my.secret"), structure_of_keys()?)?;
sign(&secret_key, Path::new("papers"), Path::new("papers.signed"))?;
```

Then each time that you want to know whether it is still the same:

```rust,ignore
let signed = read_signed(&read_public_key(Path::new("my.public"))?, Path::new("papers.signed"))?;
let content = content_of(Path::new("papers"))?;
let found = differences(&signed, &content.files);
for name in &content.left_aside {
    println!("left aside, as a file of the system: {name}");
}
for line in found.contents.iter().chain(&found.rights) {
    println!("{line}");
}
if !found.contents.is_empty() {
    return Err("this is not what was signed".into());
}
```

`found.contents` has a line for each file that was changed, removed or added, and `found.rights` one for each whose right to run is another one. Nothing in either: the folder is as you signed it. Both are in [main.rs](signed-folder/main.rs).

### Good to know

- The folder is left as it is, so it can be a disk that only reads. Give the signed list with it.
- On a USB key, some systems write an accent in another way: it is still the same name. If there are two files, `propriété.pdf` written in one way and in the other, both are looked at, and the second one is told: "added", with the numbers of its letters.
- macOS and Windows add files of their own: `.DS_Store`, `._deed.pdf`, `Thumbs.db`, and folders at the root of a USB key. They are left aside, and each is named when you sign and when you check: "left aside, as a file of the system: ._deed.pdf". Do not give such a name to a paper.
- A USB key gives every file the right to run, and Windows knows no such right. On such a key, add the word `contents`, `signed-folder check my.public papers papers.signed contents`: it compares all the rest, and says that nobody looked at this. Who owns a file, and who else may write in it, is never looked at.
- Nobody has this program in twenty years? `sha256sum -c ../papers.signed`, in the folder, reads the same list. It checks the files, and not the signature. Some versions of it say that lines are "improperly formatted": those are the last ones, that start with `#`.
- A folder that holds a link is refused: the list would say nothing of what is behind it. So is a name with a `\` or a line end in it, that `sha256sum` reads in its own way. All of them are told at once: give them another name, then sign. An empty folder inside is not seen.
- Somebody may show an older version of the folder with its own signed list, which is good too. Write the date in one of the files.

## Keep a journal that nobody rewrites

![The safe of a shop writes down who opened it, and a line that somebody changes later is seen.](signed-journal/cover.svg)

**The situation.** In a jewellery shop, the safe writes down who opened it. One evening 200 euros are missing. Whoever took them also knows the password of the computer, and the journal is a text file: they open it, write 20 in the place of 200, and nothing shows. You want a tamper-evident log: a journal where a line that was changed is seen, even by somebody who comes a year later.

**How it works.** Each line begins with the SHA-256 of all those before it. Change one, and none of the next agrees any more. A thief could write them all again, so once a day a key that is not on that computer signs the last one: this covers every line so far. Each signature gives a digest, and the next one asks for it: a journal written again since is not signed.

**In thirty years**: still shows a change, and proves who signed. The lines hold one another by SHA-256 alone, the signatures rest on it too; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. The hour of a line is the one that your program wrote in it: a signature proves that the line was there before, and no more.

![Each line holds all those before it, and one signature a day covers them all.](signed-journal/drawing.svg)

### Try it

The two keys are those [made above](#before-you-start). You took this program alone? `signed-journal keygen my.secret my.public` makes them too:

```sh
signed-journal add journal "Ana opened the safe"
signed-journal add journal "Ben took 200 euros"
signed-journal sign my.secret journal first
signed-journal add journal "Eve closed the safe"
signed-journal check my.public journal
```

```text
journal: line 1
journal: line 2
journal: 2 lines signed, up to 222e4bac29470e7fd8d2a5f0055b5009f8dba555f951371c53cd0feee618bac8
journal: line 4
journal: 4 lines, the first 2 are signed
```

The signature is a line too, the third one. The file starts with a title, `signed journal v1`, that is not counted: line 2 is the third one in your editor.

Now be the thief: `sed -i.bak "s/200/20/" journal`, then check again. It answers "line 2: it was changed, or a line was added or removed before it".

A cleverer one writes the whole journal again, and leaves the signature out. The answer is then "no line is signed: whoever writes in this file may have written them all", with exit code 1. On the first day, before you sign, say that you know: `signed-journal check my.public journal unsigned`.

### In your project

**In one command:** [`cookbook add signed-journal`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1.** and **2.** are [above](#what-the-recipes-share).

**3. Copy [journal.rs](signed-journal/journal.rs) in your folder `src`**, and for Windows `cargo add --target 'cfg(windows)' winapi-util`, that tells one file from another. Here is what a line holds:

```rust
fn write_line(&mut self, kind: &str, text: &str) -> io::Result<u64> {
    if !leads_to(&self.whole_path, &self.file)? {
        return Err(io::Error::other(TAKEN_AWAY));
    }
    let rest = format!(" {kind} {text}");
    let digest = next_digest(&self.head.digest, rest.as_bytes());
    let line = format!("{}{rest}\n", hex::encode(&digest));
    // After the last whole line. The disk may have been full in the middle of the one before: behind half a line, nothing would be read again.
    self.file.set_len(self.head.whole_bytes)?;
    self.file.seek(SeekFrom::Start(self.head.whole_bytes))?;
    let written = self.file.write_all(line.as_bytes()).and_then(|()| self.file.sync_data());
    written.inspect_err(|_| {
        // Whoever checks the journal before the next line finds no half of this one.
        self.file.set_len(self.head.whole_bytes).ok();
    })?;
    self.head.lines += 1;
    self.head.digest = digest;
    self.head.whole_bytes += line.len() as u64;
    Ok(self.head.lines)
}
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod journal;
mod keys;

use std::path::Path;
use std::time::Duration;

use journal::{Before, Journal, Proof, check};
use keys::{read_public_key, read_secret_key, structure_of_keys};

const PATIENCE: Duration = Duration::from_secs(10);
```

**4. Call it** where something happens. A server opens the journal once, keeps it, and calls `add` each time. When somebody removes the file or gives it another name, a cleaning of the disk for example, `add` says so instead of a number: tell it to a person, open the journal again, and write that line. 

```rust,ignore
let mut journal = Journal::open(Path::new("journal"), PATIENCE)?;
let line = journal.add("ana opened the safe")?;
```

From your program, `sign` and `check` do what the two commands below do. The first time, `Before::First`; after that, `Before::Signed(digest)`, with the digest that the last signature gave:

```rust,ignore
let secret_key = read_secret_key(Path::new("my.secret"), structure_of_keys()?)?;
let covered = journal.sign(&secret_key, Before::First)?;
let public_key = read_public_key(Path::new("my.public"))?;
let head = check(Path::new("journal"), &public_key, Proof::Digest(covered.digest))?;
```

`covered.digest` is what to keep, and `head.signed_lines` how many lines a signature covers. The rest is in [main.rs](signed-journal/main.rs).

**5. Sign once a day**, from another computer than the one that writes. Bring the key on a USB key, or bring the journal to the key. The word `first` is for the first time. After that, give the digest that the last signature printed:

```sh
signed-journal sign my.secret journal 222e4bac29470e7fd8d2a5f0055b5009f8dba555f951371c53cd0feee618bac8
```

A thief who wrote the whole journal again, without its signatures, would otherwise have it signed by you the next evening, and nothing would ever show. Here the answer is "the line of the digest that you kept is gone".

**6. Keep this digest** away from the machine that writes: in a mail to yourself, or on paper. The lines at the end can still be cut by whoever owns the machine, and those that are left are all good. With the digest, it shows:

```sh
signed-journal check my.public journal 222e4bac29470e7fd8d2a5f0055b5009f8dba555f951371c53cd0feee618bac8
```

A journal that was cut, or begun again, answers "the line of the digest that you kept is gone".

### Good to know

- **Two journals signed by one key are both good**, so somebody may show that of another shop in the place of yours. Check with the digest that you kept: it is in one journal alone. Or give each journal a key of its own.
- Somebody changed a byte? `add` writes nothing more behind it, says which line is wrong, and ends with 1. If your program must never fall silent, let it give this file another name, tell you, and begin a new journal, whose first event is the digest of the last good line: `digest()` gives it while the journal is open. Keep the old file: it is the proof.
- An event is one line, of 65,000 bytes at most. A longer line in a journal that somebody gives you is refused, and does not fill your memory.
- Each `add` of the program checks the journal from its start. With a million lines this takes a while: a server that keeps it open does it once.
- Lines that no signature covers yet can be written again. Sign more often if a day is too long.
- Several programs can write in it at once: each waits for its turn, ten seconds at most. That is what the empty file `journal.lock` is for.
- Give the journal by its true path: a link in its place is refused. Whoever may write in the folder could put one there, and choose the file where your lines go.
- A line is on the disk before you are told. A power cut may leave half of the next one: until the next `add`, that takes it away, `check` answers "line 5: it was cut". The lines before it are good.
- The program does not write the time: put it in the text.

## Make license keys

![Your customer pastes a license that works without any network, and one that somebody changed is refused.](license-keys/cover.svg)

**The situation.** You sell a program to dentists, 300 euros a year, and many of their computers have no network. They pay, receive a text by mail and paste it in your program. If the text is a simple number, somebody finds how it is made and sells it for ten euros. If it is checked by your server, a morning without network closes a dental practice. So the text is signed: your program checks it alone, and nobody else can write one.

**In thirty years**: still proves that your shop made it. The signature rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![Your shop makes a license; the program checks it alone, without any network.](license-keys/drawing.svg)

### Try it

Your shop, a license, and what your program does with it:

```sh
license-keys new-shop licenses
license-keys issue licenses "Ana Silva, 5 seats, until 2027-12-31" > ana.license
license-keys check licenses/key.public ana.license
```

```text
licenses/key.public: put it in your program
Ana Silva, 5 seats, until 2027-12-31
```

This is what Ana receives, 23 lines:

```text
-----BEGIN LICENSE-----
Ana Silva, 5 seats, until 2027-12-31
f54f85bd511ce6696030deb11fa3bd8cbf0000001128463ccd50e2d8d3600811f78632ad
…
-----END LICENSE-----
```

Write 50 seats in the place of 5, and `check` answers "this license is not one of ours, or it was changed".

### In your program

**In one command:** [`cookbook add license-keys`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

It only checks, so it needs one crate and one file:

**1. Add the crate**, with `cargo add bitcoin2050-shrincs`.

**2. Copy [license.rs](license-keys/license.rs) and your `licenses/key.public` in your folder `src`:**

```rust
/// The text of the license, such as "Ana Silva, 5 seats, until 2027-12-31", once its signature is good. `pasted` is what the customer
/// pasted, from a mail or in a field of a single line.
pub fn check(public_key: &[u8], pasted: &str) -> Result<String, &'static str> {
    let pasted = as_it_was(pasted);
    let (_, inside) = pasted.split_once(FIRST_LINE).ok_or("this is not a license")?;
    let (inside, _) = inside.split_once(LAST_LINE).ok_or("the end of the license is missing")?;
    let inside = inside.trim();
    if inside.is_empty() {
        return Err("the license is empty");
    }
    // A field of one line puts a space in the place of a line end, or nothing: then the text ends anywhere, and "2027" may be its last word
    // or the first digits of the signature. So each place is tried, and only one has a good signature.
    let mut refusal = "the license is damaged";
    for (place, _) in inside.char_indices().skip(1).take(LINE_CHARACTERS) {
        let (text, digits) = inside.split_at(place);
        let Some(signature) = from_hex(&digits.replace(' ', "")) else { continue };
        if verify(text.trim_end().as_bytes(), &signature, CONTEXT, public_key).is_ok() {
            return Ok(text.trim_end().to_owned());
        }
        if digits.starts_with(' ') {
            refusal = "this license is not one of ours, or it was changed";
        }
    }
    Err(refusal)
}
```

**3. Call it** with what the customer pasted.

At the top of the `main.rs` of the program:

```rust,ignore
mod license;
```

`pasted` is a `String`, from a field of your window:

```rust,ignore
let text = license::check(include_bytes!("key.public"), &pasted)?;
```

It gives the line back, "Ana Silva, 5 seats, until 2027-12-31". What your program does with the date and the seats is up to you.

### In your shop

The server that takes the payments makes the licenses.

**1. Copy [files.rs](shared/files.rs), [keys.rs](shared/keys.rs), [key_folder.rs](shared/key_folder.rs), [license.rs](license-keys/license.rs) and [held_file.rs](../zstd/shared/held_file.rs)** in the folder `src` of the server, with these crates, and for a server under Windows, `cargo add --target 'cfg(windows)' winapi-util`:

```sh
cargo add bitcoin2050-shrincs bitcoin2050-primitives getrandom
```

At the top of the `main.rs` of the shop:

```rust,ignore
mod files;
mod held_file;
mod key_folder;
mod keys;
mod license;

use std::path::Path;
use std::time::Duration;

use bitcoin2050_shrincs::{FxmssStructure, KeyError, TreeShape};

use key_folder::{KeyFolder, counts_of_this_account};
use license::{CONTEXT, refuse_a_text_that_would_change, written};

/// 2^10 licenses of the same size: 1,024. A depth of 12 gives 4,096, and takes four times as long to sign.
const TREE_DEPTH: u8 = 10;
const PATIENCE: Duration = Duration::from_secs(10);
```

```rust
/// `KeyFolder` makes the key with it, and reads the key back with it.
fn structure() -> Result<FxmssStructure, KeyError> {
    FxmssStructure::new(TreeShape::Balanced, TREE_DEPTH)
}
```

**Call it** at each sale. `license-keys new-shop licenses` made the key; a program of yours makes one with `KeyFolder::create`. `counts` is the folder where the account of your server remembers how many licenses it has signed.

```rust,ignore
let counts = counts_of_this_account()?;
let mut key = KeyFolder::open(Path::new("licenses"), &counts, structure()?, PATIENCE)?;
let text = "Ana Silva, 5 seats, until 2027-12-31";
refuse_a_text_that_would_change(text)?;
let (signature, _) = key.sign(text.as_bytes(), CONTEXT)?;
let license = written(text, &signature);
```

`license` is the text for the mail. Both programs are in [main.rs](license-keys/main.rs).

A server that sells all day opens the folder when it starts, keeps `key`, and calls `sign` at each sale. The tree of the key is made once, when the folder opens, and this is nearly all the work: after it, a license takes the time of the disk. Meanwhile, no other program signs with this key.

### Good to know

- The license is short because the shop makes the short signatures of the [next recipe](#make-short-signatures), 1,024 of them for one key. After these, licenses have 164 lines, and are as good. Read the rule of that recipe before you open the shop: a folder that was copied, or put back from a backup, makes these long licenses from then on.
- Do your customers have names with accents? A few programs cut `é` in two characters that look the same, and the signature is then refused. With `cargo add unicode-normalization`, sign and check `text.nfc().collect::<String>()`.
- Your customer may paste it as it comes: quoted in a mail, with spaces of another kind, or in a field of a single line.
- A license cannot be taken back: write an end in it. Nor does it stop Ana from giving it to a friend: her name is in it.

## Make short signatures

![An artist prints a certificate behind each engraving: its signature is short enough for a square code that any buyer scans.](sign-with-state/cover.svg)

**The situation.** An artist prints 100 numbered engravings, and sticks a certificate behind each: a square code that any buyer scans, now or in forty years. Such a code holds 2,953 bytes at most, and a signature of 5,777 does not fit. This key makes 256 short ones, from 548 bytes, about 16 more each time: the first 151 fit in such a code.

**How it works.** Each short signature uses up a number of the key. **If one number signs two things, anybody can sign in your name.** So the machine that signs keeps a count, the state, and writes it on the disk before it signs.

**In thirty years**: still proves who signed. A short signature rests on SHA-256 alone, as a long one does; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one, as long as no number of the key served twice.

![One machine makes short signatures and counts them, each number used once.](sign-with-state/drawing.svg)

### Try it

```sh
sign-with-state keygen workshop
echo "The harbour, engraving 12 of 100" > certificate-12.txt
sign-with-state sign workshop certificate-12.txt certificate-12.sig 2953
sign-with-state verify workshop/key.public certificate-12.txt certificate-12.sig
```

```text
workshop: a key and its state, to keep together and never copy
certificate-12.sig: 548 bytes, 255 short signatures left
certificate-12.txt: a good signature, made with a state
```

The number at the end is the room that you have, 2,953 bytes in a square code: it is that or nothing. Leave it out where a long signature does no harm.

The program writes outside of `workshop` too: your account remembers how far each of its keys went, in `~/.local/state/signing-counts`. A service whose account has no folder of its own names another one in the variable `XDG_STATE_HOME`. On Windows it is `signing-counts`, in a folder of `%PROGRAMDATA%` that has your name, and that the program closes to the other accounts. If somebody has made one under your name already, it takes the next name, `<your name>-2`.

Now make the mistake that costs the key elsewhere. Copy the folder, as a backup would, and sign with the copy:

```sh
cp -R workshop workshop-copy
echo "The harbour, engraving 13 of 100" > certificate-13.txt
sign-with-state sign workshop-copy certificate-13.txt certificate-13.sig
```

```text
certificate-13.sig: 5777 bytes, a long signature: this folder is a copy, or was put back from a backup
```

The copy does not know which numbers the first one has used since, so it uses none. Its signature is long, and as good. With 2953 at the end, there is none: "no signature of 2953 bytes at most: this key has no state any more", and the exit code is 1.

The same happens when your whole folder is put back as it was last night, with the key, its state and all that this account remembers: by `rsync`, `cp` or `tar`, and on Windows by `robocopy`, `xcopy`, `tar` or the Explorer. What a backup puts back is another file on the disk than the one that was there, and the key sees it.

**One thing cannot be seen: a disk that goes back as a whole.** You write the image of a disk again, or you put a virtual server, a volume of Btrfs or of ZFS back as its snapshot was. Each file is then the very one of last week, and nothing on the machine knows that a week has passed. The same numbers would serve twice, and anybody could sign in your name. So before the next signature, remove the file `state` of the folder, `rm workshop/state`: the key signs without it from then on, in 5,777 bytes. On a machine that often goes back in this way, take [sign-files](#sign-the-files-that-you-publish), that keeps nothing.

### In your project

**In one command:** [`cookbook add sign-with-state`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1.** and **2.** are [above](#what-the-recipes-share).

**3. Copy [key_folder.rs](shared/key_folder.rs) in your folder `src`**, and for Windows `cargo add --target 'cfg(windows)' winapi-util`, that says which file the state is. `key_folder.rs` keeps the rule, so that you do not have to. It trusts the state when three things agree: the number that it says, the file that it is on this disk, and what your account remembers of both, apart from the folder of the key, in `~/.local/state/signing-counts`:

```rust
let seen = read_witness(&kept.witness).ok_or(NoState::LostOrDamaged)?;
let last_here = StateFile::from_line(&kept.count);
let place = place_on_disk(&self.path.join(STATE)).ok_or(NoState::Copied)?;
let mut ours = seen.iter().chain(&last_here).filter(|file| file.place == place).peekable();
ours.peek().ok_or(NoState::Copied)?;
let signed_here = last_here.as_ref().ok_or(NoState::FromElsewhere)?.next;
if next < signed_here || !ours.any(|file| file.next <= next) {
    return Err(NoState::WentBack);
}
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod key_folder;
mod keys;

use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use bitcoin2050_shrincs::{FxmssStructure, KeyError, TreeShape};

use files::{Readers, write_new};
use key_folder::{KeyFolder, counts_of_this_account};

const CONTEXT: &[u8] = b"SHA-256 of a certificate of my-workshop v1";
/// 256 short signatures: the first has 548 bytes, and each next one about 16 more.
const TREE_DEPTH: u8 = 255;
const PATIENCE: Duration = Duration::from_secs(10);
```

**4. Make the key, once**, as `sign-with-state keygen workshop` does. `structure` is the shape of the key, and says how many short signatures it makes. `counts` is where your account remembers them:

```rust
/// `KeyFolder` makes the key with it, and reads the key back with it.
fn structure() -> Result<FxmssStructure, KeyError> {
    FxmssStructure::new(TreeShape::Unbalanced, TREE_DEPTH)
}
```

```rust,ignore
let counts = counts_of_this_account()?;
KeyFolder::create(Path::new("workshop"), &counts, structure()?)?;
```

**5. Sign**, with the same `counts` and the same `structure`. The place for the signature is made first: a number is used up as soon as it signs, and a name already taken would waste it. `digest` is a `[u8; 32]`, what you sign:

```rust,ignore
let counts = counts_of_this_account()?;
let mut key = KeyFolder::open(Path::new("workshop"), &counts, structure()?, PATIENCE)?;
let mut signed = None;
write_new(Path::new("certificate-1.sig"), Readers::Everybody, |file| {
    let (signature, kind) = key.sign(&digest, CONTEXT).map_err(|error| io::Error::other(error.to_string()))?;
    signed = Some(kind);
    file.write_all(&signature)
})?;
```

`kind` says how many short ones are left, or why this one is long. Whoever verifies has nothing to know of it. The whole program is in [main.rs](sign-with-state/main.rs).

### Good to know

- A power cut costs one number, never the key. Two programs that sign at once wait for each other.
- Each signature waits for the disk, so that no power cut makes a number serve twice: count ten a second, and not hundreds.
- You sign many things in a row? Open the folder once, and call `sign_within` for each: opening makes the whole tree of the key, and the signatures share it.
- Sign with the account that made the key, on its machine. Under another one, that of `sudo` or `cron` for example, signatures are long: nothing there says how far the key went. The short ones go on when the right account signs.
- A folder whose state was lost, or put back from a backup, makes long signatures for ever, even if the good state comes back. What it signed stays good, and `key.public` still checks it. For short ones, make another key in another folder, and give its `key.public` beside the first.
- Do all your signatures need one size, or do you need more than 256? `TreeShape::Balanced` with a depth of 10 gives 1,024 of 693 bytes, as the [licenses](#make-license-keys) have.
- In doubt, take [sign-files](#sign-the-files-that-you-publish): it has no state, and its key can be copied.

## When you have tried them all

This erases what the commands of the book have made in its folder, keys included. If you use one of these keys for good, move it elsewhere first. The first line shows what would go:

```sh
git clean -ndX -e '!/target' -e '!/Cargo.lock'
git clean -fdX -e '!/target' -e '!/Cargo.lock'
```

What your account remembers of the keys `licenses` and `workshop` stays in `~/.local/state/signing-counts`, a few bytes each, or in `signing-counts`, in the folder of `%PROGRAMDATA%` that has your name, on Windows. If you have no other key of this sort, erase that folder too.
