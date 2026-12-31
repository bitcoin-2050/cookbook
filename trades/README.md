# Recipes made for one trade

Each of these was written for one trade, with its words, its figures and what goes wrong there. [The trades](../README.md#what-do-you-do) lead to them, beside the programs of the other pages.

## Before you start

**You want one of them alone?** [`cookbook take rushes-shuttle`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes two minutes, and a C compiler: some of the crates have a small part in C. `sudo apt install build-essential` on Debian or Ubuntu, `xcode-select --install` on a Mac, the Build Tools of Visual Studio on Windows.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-trades
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, which has files to try in `sample`.

## What do you have?

| You have | Take | In thirty years | Built with |
| --- | --- | --- | --- |
| a day of rushes, for another studio | [rushes-shuttle](#carry-a-day-of-rushes-to-another-studio-and-know-that-it-arrived) | the fingerprint of each clip, a SHA-256, still shows a change; as far as is known, a quantum computer would only try faster, and still need far too many tries to make another clip with the same one | `zstd`, `swiftsync`, `primitives` |
| readings that the law keeps for twenty years | [sealed-readings](#seal-each-day-of-readings-and-let-an-inspector-check-them-in-twenty-years) | still shows a change, and proves which key signed | `snapshot`, `primitives`, `shrincs`, `getrandom` |
| validators on four hundred buses, and a depot with a poor Wi-Fi | [night-sync](#bring-the-day-of-each-bus-home-and-send-it-out-with-the-blocked-cards-of-tomorrow) | what a bus and the depot said tonight is still closed | `private-line`, `mempool-cluster`, `getrandom` |
| a telescope, and three sites to tell within the minute | [night-alerts](#tell-the-other-sites-at-once-and-prove-later-which-frame-showed-it) | the proof still holds | `primitives`, `private-line`, `shrincs`, `getrandom` |
| the counts of every polling station, that anybody may add up again | [election-results](#publish-the-results-of-an-election-that-anybody-counts-again) | still counts the same, and still shows who signed | `shrincs`, `block-files`, `primitives`, `compact-encoding`, `getrandom` |
| patients to share between two treatments, by chance | [trial-draw](#draw-who-receives-which-treatment-and-prove-that-nobody-chose) | still shows that nobody chose | `consensus`, `primitives`, `getrandom` |
| meters, welds or invoices to inspect, that nobody must have chosen | [lot-inspection](#draw-which-meters-to-inspect-without-warning-whoever-set-them) | still shows that nobody chose the meters | `consensus`, `primitives`, `getrandom` |
| the statements of an account, to keep for ten years | [account-statements](#keep-ten-years-of-statements-and-give-any-month-back-at-once) | still opens, and still gives the same letters | `compact-encoding`, `zstd` |
| parts at the end of a line, and a customer who doubts the bench | [test-bench](#keep-what-each-part-measured-on-the-bench-with-every-try) | still shows which bench signed, and a changed measure | `shrincs`, `primitives`, `getrandom` |
| a satellite, a balloon or a buoy that is in sight for a few minutes | [satellite-pass](#send-down-the-most-useful-first-while-the-satellite-is-in-sight) | still closed, unless the key is found | `mempool-cluster`, `zstd`, `primitives`, `chacha20poly1305`, `zeroize`, `getrandom` |
| an exhibit that passes from hand to hand, and a court that asks who had it | [custody-log](#say-who-had-an-exhibit-two-years-later) | still shows a change, and still proves who signed | `shrincs`, `primitives`, `getrandom` |
| the events of a vehicle, and three parties that do not trust one another | [train-recorder](#keep-what-happened-on-a-train-for-three-parties-that-do-not-trust-one-another) | a page still proves which train wrote it, and a change still shows | `shrincs`, `primitives`, `getrandom` |
| goods that must stay cold, and a client who refuses them | [cold-chain](#know-who-is-right-when-a-pallet-is-refused) | a page still proves which truck signed it, and an hour that was changed or taken away still shows | `shrincs`, `primitives`, `getrandom` |
| a medicine that two doctors must agree on | [ward-orders](#give-a-medicine-that-two-doctors-agreed-on-once-and-prove-it-in-twenty-years) | what the pharmacy delivered can still be proved, by its own signature (SHRINCS, a draft: BIP 363) | `p521-schnorr`, `shrincs`, `primitives`, `getrandom` |
| a bill that the customer does not believe | [bill-to-check](#send-a-bill-of-electricity-that-nobody-has-to-believe) | still proves what the meter counted | `shrincs`, `primitives`, `getrandom` |
| a file for a machine, that two engineers must release | [calibration-gate](#let-a-calibration-leave-only-when-two-engineers-have-signed-it) | a controller still refuses what the engineers did not sign | `shrincs`, `primitives`, `getrandom` |
| one balance for each client, and several branches | [branch-ledger](#keep-one-balance-for-three-branches-whatever-the-line-does) | what the branches said is still closed | `private-line`, `utxo-store`, `primitives` |
| two players who exchange what they have | [trade-items](#let-two-players-exchange-a-sword-for-gold-and-never-make-two-swords) | nothing here waits that long, and nothing is secret | `utxo-store`, `primitives` |
| alarms from many sites, over a line that falls | [site-alarms](#know-which-antenna-fell-first-when-the-line-fell-too) | what a site and the centre said is still closed | `private-line`, `primitives` |
| a dossier that must survive a fire and two thefts | [sealed-posts](#keep-a-dossier-in-six-towns-and-lose-two) | the dossier is still closed | `private-line`, `shrincs`, `primitives`, `chacha20poly1305`, `getrandom` |
| machines at customers', and one that somebody changed this night | [watch-a-fleet](#find-the-machine-that-somebody-changed-this-night-among-two-hundred) | the list of a release and the journal of the watch still prove who signed them | `private-line`, `shrincs`, `primitives`, `getrandom`, `unicode-normalization` |
| acts that somebody will ask for in a hundred years | [deeds-register](#keep-a-register-of-deeds-that-a-judge-can-check-in-a-hundred-years) | a copy still proves the act, the page and the office | `primitives`, `shrincs`, `getrandom`, `sha2` |
| a device that nobody will touch again, and orders for it | [satellite-orders](#give-an-order-to-a-device-that-nobody-will-touch-again) | the device still refuses what two operators did not sign | `shrincs`, `primitives`, `chacha20poly1305`, `getrandom` |
| recordings that an inquiry asks for twelve years later | [flight-vault](#give-an-inquiry-ten-minutes-of-a-flight-twelve-years-later) | ten minutes still prove which flight they are of, and that no number in them has changed | `zstd`, `shrincs`, `primitives`, `compact-encoding`, `getrandom` |
| ten thousand meters to read, and a month to bill | [meter-readings](#keep-the-index-of-ten-thousand-meters-each-once-and-close-the-day) | what the posts said is still closed | `private-line`, `utxo-store`, `swiftsync`, `primitives` |
| a record that three parties want, and two hours to give it | [ship-to-port](#give-the-port-what-the-ship-lived) | a watch still proves that this ship signed it, and that no line of it has changed | `shrincs`, `private-line`, `primitives`, `getrandom` |
| large files for a client who must have every byte, and only theirs | [send-run](#send-the-reads-of-a-sequencer-to-the-hospital-that-waits-for-them) | a genome is still private, and so is the call that carried it | `zstd`, `shrincs`, `private-line`, `primitives`, `getrandom` |
| a shop with several tills, gift cards and points, and a day to close | [till-closing](#count-each-ticket-once-and-sign-the-evening) | a closing still shows a change, and proves who signed it | `utxo-store`, `primitives`, `shrincs`, `getrandom` |

## Carry a day of rushes to another studio, and know that it arrived

![The film of the day goes to the editors on a disk; the two teams read one line to each other over the telephone, and a shot damaged on the way is known while the set is still there.](rushes-shuttle/cover.svg)

**The situation.** Every evening the set sends the day to the editors, in another town: 300 clips, 800 GB, on a disk that a courier carries. One frame in ten thousand arrives damaged, and nobody knows before the grading, three weeks later, when the set is gone. The technician could compare 300 fingerprints by eye, and does not. Here the two studios read one line to each other over the telephone, and when it differs, the program names the clips to send again, and those alone.

**How it works.** Each clip is read once: its fingerprint is taken while it goes in the pack, with all the processors. The list says the day, then each clip with its fingerprint and its size. The sum adds up the lines of the list, mixed with a secret that the two studios share. At the other studio, the sum is made of what was read from the disk, never of the list that came with it. In the pack, each clip has parts of its own: one comes out without the others, and a damage touches one clip.

**In thirty years**: the fingerprint of each clip, a SHA-256, still shows a change; as far as is known, a quantum computer would only try faster, and still need far too many tries to make another clip with the same one. The sum of a day shows a change as long as its secret stayed with the two studios: whoever has the secret can make another day with the same sum, today already. Neither says who made the list nor when: for that, sign `rushes.list` with [sign-files](../shrincs/README.md#sign-the-files-that-you-publish). Nothing here is encrypted: whoever has the disk watches the rushes.

![A day of rushes goes in one pack with its list; both studios read the same 32 bytes, and a clip changed on the way is named.](rushes-shuttle/drawing.svg)

### Try it

The folder `sample` stands for a day of rushes. Draw the secret once, make the shuttle, and read its line:

```sh
rushes-shuttle new-secret studios.secret
rushes-shuttle make sample shuttle 2026-12-28-A
```

```text
studios.secret: give it to the other studio by hand, and to nobody else
shuttle: 15 clips of 2026-12-28-A, 1109167 bytes in 259324
```

```sh
rushes-shuttle sum shuttle studios.secret
```

This is the line to read over the telephone. Yours has other digits, since the secret is yours:

```text
94936308648f778def2c8b664c5a55c2b87b8a4afb95e73d53b1d6fd45822584 15 clips of 2026-12-28-A
```

The disk arrives at the other studio, here a copy of the folder. It reads the same line, and takes one clip out without opening the others:

```sh
cp -r shuttle studio-b
rushes-shuttle sum studio-b studios.secret
rushes-shuttle take studio-b blocks/blk00000.dat first-clip.dat
```

Now the disk loses one byte on the way. The other studio reads another line, and the program ends with 1:

```sh
printf 'X' | dd of=studio-b/rushes.pack.zst bs=1 seek=150000 conv=notrunc
rushes-shuttle sum studio-b studios.secret
```

```text
DAMAGED access.log: it does not open, sequences bitstream not consumed exactly
c6c8a3f358d09b954bfa424c11f02e87624949b3520aa55f4c67eb6d7b78a4f2 14 clips of 2026-12-28-A
```

It sends back 257 short lines, which secret and which day, then the 256 parts of the sum, and the set learns what to send again:

```sh
rushes-shuttle drawers studio-b studios.secret > their.drawers
rushes-shuttle again shuttle studios.secret their.drawers
```

It names one clip:

```text
access.log
```

Then be the courier, who changes a clip and makes a whole shuttle again, list included. Nothing in it is damaged, and it is the same day:

```sh
cp -r sample other-day && echo "a line of theirs" >> other-day/chain.txt
rushes-shuttle make other-day forged 2026-12-28-A
rushes-shuttle sum forged studios.secret
```

The shuttle is whole, and its line is another one:

```text
forged: 15 clips of 2026-12-28-A, 1109184 bytes in 259362
ffdd363350fa3f78b8552905098a9ba11083b2c71d05a4bae91cb941bd3c32db 15 clips of 2026-12-28-A
```

It is not the one that the set read over the telephone. The shuttle of yesterday, given again today, has another line too: the day is in the sum.

### In your project

**In one command:** [`cookbook add rushes-shuttle`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The third one makes the fingerprints, SHA-256:

```sh
cargo add bitcoin2050-zstd bitcoin2050-swiftsync bitcoin2050-primitives
```

`bitcoin2050-swiftsync` is under the GNU AGPL: if you give others a program built with it, or let them use it over a network, you owe them its source.

**2. Copy [shuttle.rs](rushes-shuttle/shuttle.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one starts with these lines:

```rust
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::thread::available_parallelism;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_swiftsync::{Aggregate, ListHasher, SharedSecret};
use bitcoin2050_zstd::seekable::{DEFAULT_FRAME_CONTENT_BYTES, Reader, Writer};
use bitcoin2050_zstd::{CompressionLevel, CompressionParameter, CompressionParameters};

use crate::new_file::{NewFile, named, refuse_if_others_read, remove_abandoned};
```

A clip is read once, for its fingerprint and for the pack together:

```rust
/// One reading for both: the fingerprint, and the pack.
fn pack_one(writer: &mut impl Write, path: String, on_disk: &Path) -> io::Result<Clip> {
    let mut source = File::open(on_disk).map_err(|error| named(on_disk, &error))?;
    let announced = source.metadata().map_err(|error| named(on_disk, &error))?.len();
    let (mut hasher, mut bytes) = (Sha256::new(), 0u64);
    let mut piece = vec![0; PIECE_BYTES];
    loop {
        let read = source.read(&mut piece).map_err(|error| named(on_disk, &error))?;
        if read == 0 {
            break;
        }
        hasher.update(&piece[..read]);
        writer.write_all(&piece[..read])?;
        bytes += read as u64;
    }
    if bytes != announced {
        return Err(refused(
            on_disk,
            "it changed while it was packed: is the card still being copied?",
        ));
    }
    Ok(Clip { sha256: hex::encode(&hasher.finalize()), bytes, path })
}
```

And the sum of a day is that of its lines:

```rust
/// The sum of a day, in hexadecimal: 32 bytes, to read to the other studio. The same sum: the same day, the same clips.
pub fn sum(day: &Day, secret: &SharedSecret) -> String {
    let hasher = ListHasher::new(secret);
    let whole = day
        .lines()
        .fold(Aggregate::ZERO, |sum, line| sum.combined_with(print_of(&hasher, &line).0));
    hex::encode(&whole.to_bytes())
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod new_file;
mod shuttle;

use std::path::Path;

use bitcoin2050_zstd::CompressionLevel;

use shuttle::{make, read_again, read_secret, sum};
```

**3. Call it** when the card is copied, as [main.rs](rushes-shuttle/main.rs) does:

```rust,ignore
let (card, shuttle) = (Path::new("day-12"), Path::new("/Volumes/shuttle/day-12"));
let made = make(card, shuttle, "2027-06-12", CompressionLevel::DEFAULT)?;
println!("{} clips", made.clips.len());
```

and at the other studio, when the disk is there:

```rust,ignore
let secret = read_secret(Path::new("studio.secret"))?;
let (day, damaged) = read_again(Path::new("/Volumes/shuttle/day-12"))?;
for clip in &damaged {
    println!("DAMAGED {}: {}", clip.path, clip.why);
}
println!("{} {} clips of {}", sum(&day, &secret), day.clips.len(), day.name);
```

**4. Run it** from the script that empties the cards, once the copy from the card has ended:

```sh
rushes-shuttle make /Volumes/RAID/2026-12-28 /Volumes/SHUTTLE/2026-12-28-A 2026-12-28-A
```

### Good to know

- Clips that a camera compressed already, ProRes or H.264, do not shrink: the pack has their size, and they go through at the speed of the disk. Frames in DPX or EXR, sound in WAV and lists of shots do: 180 MB of them took 0.29 s and 95 MB here, where `tar`, `zstd -T0` and `shasum` on each file took 0.70 s.
- The sum of the other studio is made of what it read. A list that somebody wrote again changes nothing to it.
- The secret travels once, by hand, and its file is for your account alone. Whoever reads it, and can write on the disk, can make another day with the same sum: the sum is a check between two studios that trust each other, and no proof for a third one. For a proof, sign the list.
- The line travels by telephone or by a call that you trust. Whoever changes it on the way hides a difference, and learns nothing of the clips.
- Every sum differs, and nothing is damaged? One of the studios may have the secret of another film: `again` compares it, by a few digits that give nothing of it, before it names a clip.
- `again` names the clips of the drawers that differ. One that arrived whole may be named with them, when it shares a drawer with what the other studio read in place of a damaged one: with 300 clips, one more or so.
- A shuttle is never written over, and its pack and its list have their names once they are whole. What a cut has left goes away when `make` runs again. A cut between the two leaves a pack without its list, that `sum` and `take` refuse: `make` names it, for you to remove it.
- A clip that changes while it is packed is refused, and so is a link among the rushes: wait for the end of the copy from the card.
- `zstd -d` opens the pack too, and gives all the clips one behind the other. The pack is the same to the byte whatever the number of processors.
- The other studio has no Rust? A line of the list goes to its end of line. Its print is one SHA-256, of the 64 bytes of the secret followed by the line without its end of line. Read each print as a whole number of 32 bytes, the smallest one first, and add them up: the sum is what is left of the total once 2²⁵⁶ is taken away as often as it can be, written in the same order.
- A delivery asks for xxHash or MD5, in a file MHL? This list has SHA-256 alone: make the MHL with the tool of your delivery, from the clips that `take` gives.

## Seal each day of readings, and let an inspector check them in twenty years

![The readings of the water of a town are sealed each evening; years later, a family asks, and one changed digit names its day.](sealed-readings/cover.svg)

**The situation.** Ines runs the water of a small town: forty stations, and at each one the chlorine, the turbidity, the pressure and the level of the tank, every minute. That is 57,600 readings a day, which the law tells her to keep for twenty years. In 2041 a family asks what the water held on one morning of 2026, and the health agency asks the same of her. Her tables are files on a server that three companies have kept in turn: nothing shows that the turbidity of that morning is the one that was measured. With one seal a day, and a certificate that the agency receives each evening, the answer takes half a second, and names the day that somebody changed.

**How it works.** Each evening the table of the day is written in one file, and gets a seal: 64 characters that are the same for whoever holds the same readings, in any order. A certificate of six lines says the day, the number of readings, the seal, and the SHA-256 of the certificate of the day before; the board signs it. A changed digit gives another seal, a day that is removed breaks the chain at the next one, and a table put in the place of another is told. The inspector keeps the SHA-256 of the last certificate, on paper: an archive that was put back as it was a year ago no longer holds it.

**In thirty years**: still shows a change, and proves which key signed. The seal of a day and the chain of the certificates rest on SHA-256 alone, and the signatures are those of SHRINCS (BIP 363, still a draft), which rest on it too: as far as is known, a quantum computer would only try faster, and still need far too many tries to make another table with the same seal, or forge a signature. A certificate says its day because the board wrote it there: it proves that the day was sealed before the next one, and no more. Where a rule asks for a certified algorithm, SHRINCS is none: sign the same certificates with that one too.

![Each evening the readings of the day are sealed and signed; years later, a changed digit or a missing day is named.](sealed-readings/drawing.svg)

### Try it

The key of the board, then two days of four stations, a reading every quarter of an hour:

```sh
sealed-readings keygen board.secret board.public
sealed-readings seal 2026-03-02 trades/sealed-readings/monday.csv readings board.secret
sealed-readings seal 2026-03-03 trades/sealed-readings/tuesday.csv readings board.secret
sealed-readings check readings board.public
```

```text
board.secret: keep it for the board
board.public: give it to whoever inspects
2026-03-02: 384 readings sealed, 4e151f1d3273d68c2135efa7279ddb3c032a47adccb4faf14eff9401844b0efd
2026-03-03: 384 readings sealed, 2e7604a16da3f2cb30b3de11918982277daca1d9d04f61be49545401cdd64f9b
2026-03-02: 384 readings, as they were sealed
2026-03-03: 384 readings, as they were sealed
2 days, all as they were sealed
```

`sealed-readings last readings` prints 64 characters, the SHA-256 of the last certificate: the inspector writes them down, away from this computer. `sealed-readings station readings 2026-03-03 plant` gives the 96 readings of the plant on Tuesday: at ten o'clock, minute 600, its turbidity was 1,067.

Now be the one who would rather have had 1,007. The table is a file, and the digit is at byte 21,308 of it:

```sh
printf 0 | dd of=readings/2026-03-03.table bs=1 seek=21308 conv=notrunc
sealed-readings check readings board.public
```

It answers, with exit code 1:

```text
2026-03-02: 384 readings, as they were sealed
2026-03-03: WRONG: one reading at least was changed, removed or added in its table
1 of 2 days is not what was sealed
```

Remove both files of a bad day, and the next day answers "a day was removed, added or changed before it". Put the table of Monday in the place of that of Tuesday: "its table is that of another day". Sign everything again with a key of your own: "its certificate: this signature is not that of this message, in this context, by this key". Put the whole folder back as it was on Monday evening: every file of it is true, and `check` says so. With the 64 characters that the inspector kept on Tuesday at the end of the command, it answers "the certificate that you kept is not in it: its last days were cut, or it was put back from an older copy".

### In your project

**In one command:** [`cookbook add sealed-readings`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** `bitcoin2050-snapshot` builds a small part in C: a C compiler has to be there.

```sh
cargo add bitcoin2050-snapshot bitcoin2050-primitives getrandom
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
```

**2. Copy [readings.rs](sealed-readings/readings.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The second one gives a file its name once it is whole. The first one starts with what it imports, and this is its main function:

```rust
use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::Path;

use bitcoin2050_primitives::{BlockHash, Hash256, Sha256, hex};
use bitcoin2050_shrincs::{
    FxmssStructure, SecretKey, Sha256Engine, TreeShape, generate_keys, sign_stateless, verify, wipe,
};
use bitcoin2050_snapshot::{
    Coin, Network, OutPoint, ReadProgress, SetHasher, SnapshotAnchor, SnapshotCoin,
    SnapshotMetadata, SnapshotReader, SnapshotWriter, UtxoSetHash, VerifyError,
    compare_in_database_order, verify_snapshot,
};

use crate::new_file::{Held, NewFile, hold, refuse_if_others_read, remove_abandoned};
```

```rust
pub fn seal_day(
    day: &str,
    table: &[u8],
    archive: &Path,
    secret_key: &SecretKey,
) -> Result<SealedDay, String> {
    check_the_form_of(day)?;
    let rows = rows_of(table)?;
    fs::create_dir_all(archive).map_err(|error| named(archive, &error))?;
    // Held until the end: two programs at once would give one day to two tables.
    let _alone = hold_the_archive(archive)?;
    remove_abandoned(archive).map_err(|error| error.to_string())?;
    let previous = certificate_before(archive, day)?;

    let table_file = archive.join(format!("{day}{TABLE}"));
    let seal = write_table(day, &rows, &table_file)?;
    let readings = rows.len() as u64 - 1;
    let body = body_of_certificate(day, readings, &seal.to_display_hex(), &previous);
    let signature = sign_stateless(body.as_bytes(), CONTEXT, secret_key, None)
        .map_err(|error| format!("the certificate of {day} could not be signed: {error}"))?;
    let certificate = format!("{body}signature={}\n", hex::encode(signature.as_bytes()));
    // The certificate comes last: a day without it was never sealed, and its table is written again.
    write_whole(&archive.join(format!("{day}{CERTIFICATE}")), certificate.as_bytes())?;
    Ok(SealedDay { day: day.to_owned(), readings, seal: seal.to_display_hex() })
}
```

Write your own words in its line `CONTEXT`, the same where you seal and where you check: a signature made for these certificates is then worth nothing anywhere else.

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod new_file;
mod readings;

use std::fs;
use std::path::Path;

use readings::{check_archive, read_public_key, read_secret_key, seal_day};
```

**3. Call it** each evening, with the table as your historian exports it: a line of titles, then a reading a line, the station and the minute first. As in [main.rs](sealed-readings/main.rs):

```rust,ignore
let secret_key = read_secret_key(Path::new("board.secret"))?;
let table = fs::read("2027-06-12.csv")?;
let sealed = seal_day("2027-06-12", &table, Path::new("archive"), &secret_key)?;
println!("{}: {} readings sealed, {}", sealed.day, sealed.readings, sealed.seal);
```

The inspector has the same archive and the public key. For each day, they get its number of readings, or the reason why it is not what was sealed:

```rust,ignore
let public_key = read_public_key(Path::new("board.public"))?;
// In the place of None, Some("…"): the last certificate that you kept from the visit before.
let checked = check_archive(Path::new("archive"), &public_key, None)?;
for (day, verdict) in &checked.days {
    match verdict {
        Ok(readings) => println!("{day}: {readings} readings, as they were sealed"),
        Err(why) => println!("{day}: WRONG: {why}"),
    }
}
```

`readings_of_station(Path::new("archive"), "2027-06-12", "north-4")` gives the lines of one station.

**4. Run it** on the server of the historian, a little after midnight, for the day that has just ended. Put the program where `cron` finds it:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-trades --bin sealed-readings
sudo cp ~/.cargo/bin/sealed-readings /usr/local/bin/
```

Then, in `crontab -e`:

```text
10 0 * * * /usr/local/bin/sealed-readings seal $(date -d yesterday +\%F) /var/historian/export/$(date -d yesterday +\%F).csv /var/historian/sealed /etc/water-board/board.secret && cp /var/historian/sealed/$(date -d yesterday +\%F).certificate /var/historian/to-the-agency/
```

On macOS, `date -v-1d +%F` is yesterday. On the first morning, the certificate of the day before is in `to-the-agency`. If it is not, `cron` has sent you by mail what the program said. The certificate is 12 KB: send it to the agency each evening, by any road, since it holds no reading and no secret. The tables stay with you.

### Good to know

- **A file whose last line has no end is refused**, and nothing of it is kept: the historian may still be writing it, or a copy was cut, and `346` in the place of `3468` would pass for the true number. An editor left the end out? Add an empty line.
- **Give the certificate to somebody else on the day itself.** Whoever holds the secret key can seal the whole archive again, with other readings and other dates. The certificates that the agency received are what stops them: the first one that differs names the day.
- **The secret key is not for the server of the historian alone.** Keep a copy in a safe. Whoever takes it signs false days; whoever loses it seals no more under this key, and the days already sealed are still checked with the public one. A stolen key is changed as in [the recipe of the keys](../shrincs/README.md#change-a-key-that-was-stolen).
- The seal is the one that `sealed-table save <table.csv> <file> 1 2` gives, for a table without quotes: it is made again with SHA-256 alone, as [the page of the tables](../snapshot/README.md#make-the-seal-again-without-this-program) says, by a program that has nothing of this one. So the agency does not have to trust yours.
- A reading is named by its station and its minute: two of them with the same ones are refused, with both lines. Count the minutes of the day in universal time, or the night when the hour changes has a minute twice.
- Only plain letters, digits and signs: a name with an accent can be written in two ways that look the same, and would have two seals. A row has 9,999 bytes at most.
- A day is sealed once, after the days that are there. A table that arrives late is sealed under its own day only if no later one is: export the days in order, and keep the late readings for a table of corrections, sealed on the day when they came.
- A program that is stopped in the middle leaves a file whose name ends in `.unfinished`, or a table without its certificate: the day was not sealed, and the next run writes it again.
- 57,600 readings are sealed in a tenth of a second, and 5.76 million in 3.5 seconds, on one thread of a 64-bit ARM processor. Checking these 5.76 million, a table of 412 MB, takes 0.6 second and 6 MB of memory.
- `station` reads the table without checking it: check the archive first. It reads the whole table of the day; for a question that comes a hundred times an hour, ask your historian, and keep this for the day when somebody doubts.
- The crate `bitcoin2050-snapshot` is under the GNU AGPL: if you give others a program built with it, or let them use it over a network, you owe them its source. `readings.rs` itself is under the Apache License.

## Bring the day of each bus home, and send it out with the blocked cards of tomorrow

![A bus gives its day to the depot and takes the list of the stolen cards for tomorrow, over a Wi-Fi where who listens reads nothing.](night-sync/cover.svg)

**The situation.** Four hundred buses come back to the depot between nine in the evening and one in the morning. The validator of each has 3,000 validations to give, and room for 48 KB of blocked cards, when the list of the network is 800 KB. The Wi-Fi of the yard cuts each time a bus moves. A day that is counted twice bills passengers twice; a validator that leaves without its list lets every stolen card in; and somebody with a laptop behind the fence would like the list too, to know which stolen cards still work.

**How it works.** The validator calls the depot, and each knows the other by its key. The depot says which validation it has last, the validator sends what comes after, and the depot keeps each line once. Then the depot chooses, for the room that this validator has, the packs of blocked cards that saved the most money last month, each with the table that it is of no use without, and sends them. The list of yesterday stays on board until that of tonight is whole.

**In thirty years**: what a bus and the depot said tonight is still closed. To open a call that was recorded, somebody must break both ML-KEM-768 and X25519, or take the secrets from one of the two computers during the call; the keys of the day are signed with SHRINCS, which rests on SHA-256 alone. The journals and the packs are plain files on both disks: nothing here seals them, and whoever takes the disk reads the card numbers.

![A bus gives its validations to the depot over an encrypted call and takes the blocked cards that fit in its memory; a stranger on the Wi-Fi of the yard gets nothing.](night-sync/drawing.svg)

### Try it

Without anything after its name, the program plays a depot, a bus, and somebody on the Wi-Fi who tries everything:

```sh
night-sync
```

```text
the bus comes home:         the depot has 5 validations, 4 packs on board, 122 bytes
somebody listens:           the depot has 6 validations, 4 packs on board, 122 bytes, and they read no card
they change one bit:        the call ends; the journal keeps its 6 lines
they say it all again:      0 lines more in the journal
they stand in the middle:   another key answers, or a program of another name, or somebody stands in the middle
a stranger calls:           the other end does not let us in: is our public key in its list, and are the two clocks right?
the bus comes home again:   the depot has 9 validations, 4 packs on board, 122 bytes
```

Then for real, in two terminals. The depot first, with the key of the bus in a folder:

```sh
mkdir -p buses
night-sync new-keys depot
night-sync new-keys bus-4012
cp bus-4012.public buses
night-sync depot 127.0.0.1:7500 depot.secret buses journals trades/night-sync/sample/catalogue
```

The bus has three validations, and 150 bytes of memory:

```sh
night-sync bus 127.0.0.1:7500 bus-4012.secret depot.public trades/night-sync/sample/day.csv 150 on-board
```

It reads:

```text
the depot has the validations up to 3; 4 packs on board, 122 bytes of 150
```

`on-board/tonight.list` names the four packs, each one after the table that it needs. The fifth one, `blocked-a-2`, saved 3 euros last month and takes 51 bytes: it stays at the depot. On the screen of the depot:

```text
the depot waits on 127.0.0.1:7500
bus-4012: 3 validations kept, up to 3; 4 packs sent, 122 bytes
```

Say the same command again: the depot shows `0 validations kept`. The journal, `journals/bus-4012.csv`, is the file of the bus, each line once.

### In your project

**In one command:** [`cookbook add night-sync`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-private-line --features fast-signatures
cargo add bitcoin2050-mempool-cluster
```

**2. Copy six files in your folder `src`**: [night.rs](night-sync/night.rs), the two that choose the packs, [order.rs](../mempool-cluster/shared/order.rs) and [pack.rs](../mempool-cluster/offline-pack/pack.rs), and [new_file.rs](../zstd/shared/new_file.rs), that gives a file its name once it is whole. They need [held_file.rs](../zstd/shared/held_file.rs) too, and `answer_a_bus`, below, [counted.rs](../compact-encoding/shared/counted.rs). This is the side of the depot, for one bus that was let in:

```rust
use std::collections::HashMap;
use std::fmt::Display;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bitcoin2050_private_line::KnownPeer;

use crate::new_file::{Held, NewFile, hold};
use crate::order::Thing;
use crate::pack::pack;
```
```rust
/// Serves a bus that was let in: its name comes from its key, never from what it says.
pub fn night_of(&self, bus: &mut KnownPeer) -> Result<Night, String> {
    let name = bus.person().name.clone();
    let room = bus.hear("room").map_err(|error| error.to_string())?;
    if bus.said_ago() > OLDEST_WORD {
        bus.decline("this was said too long ago: call again")
            .map_err(|error| error.to_string())?;
        return Err(format!("a question that was held back for {:?}", bus.said_ago()));
    }
    let room_bytes: i64 = String::from_utf8_lossy(&room)
        .parse()
        .map_err(|_| "the room of the bus is no number".to_owned())?;
    self.serve(bus, &name, room_bytes)
}
```

And this keeps each validation once, whatever was cut before:

```rust
pub fn keep(&mut self, piece: &str) -> Result<u64, String> {
    let mut new_lines = String::new();
    let mut next = self.last_number + 1;
    for line in piece.lines() {
        let number = number_of(line).ok_or("a validation without its number")?;
        if number <= self.last_number {
            continue;
        }
        if number != next {
            return Err(format!("validation {next} is missing: {number} came in its place"));
        }
        if line.split(',').count() != CELLS_OF_A_VALIDATION {
            return Err(format!("validation {number} does not have its six cells"));
        }
        new_lines.push_str(line);
        new_lines.push('\n');
        next += 1;
    }
    let told = |error: std::io::Error| format!("{}: {error}", self.path.display());
    self.file.write_all(new_lines.as_bytes()).map_err(told)?;
    self.file.sync_data().map_err(told)?;
    let kept = next - 1 - self.last_number;
    self.last_number = next - 1;
    Ok(kept)
}
```

At the top of your `main.rs`:

```rust,ignore
mod counted;
mod held_file;
mod new_file;
mod night;
mod order;
mod pack;

use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bitcoin2050_private_line::{
    CallError, Caller, Door, KnownPeer, OwnKey, PeopleInFolder, read_person, serve,
};

use counted::counted;
use night::{Depot, OnBoard, PURPOSE, come_home};

const TIME_TO_BEGIN: Duration = Duration::from_secs(20);
```

**3. Call it.** On the side of the depot, `Door` has its key and the folder of the keys of the buses, and `serve` gives a thread to each call, as [main.rs](night-sync/main.rs) does:

```rust,ignore
let depot = Arc::new(Depot::open(Path::new("journals"), Path::new("catalogue"))?);
let buses = PeopleInFolder::new("buses")?;
let door = Door::new(PURPOSE, OwnKey::from_file("depot.secret")?, buses)?;
let listener = TcpListener::bind("0.0.0.0:7600")?;
serve(&listener, &Arc::new(door), move |address, bus| {
    println!("{}", answer_a_bus(&depot, address, bus));
})?;
```

`answer_a_bus` is in [main.rs](night-sync/main.rs).

On the side of the bus, the call goes no further unless the depot answers with its key. The validations of the day go up, and the packs that fit in the room come down, 40 MB here. `OnBoard` holds the folder of the packs from before the call until the end: one program at a time fills it.

```rust,ignore
let on_board = OnBoard::open(Path::new("on-board"))?;
let depot = read_person("depot.public")?;
let day = fs::read_to_string("today.csv")?;
let caller = Caller::new(PURPOSE, OwnKey::from_file("bus-4012.secret")?).within(TIME_TO_BEGIN);
let line = caller.call("depot.my-town.example:7600", &depot)?;
let home = come_home(line, &day, 40_000_000, &on_board)?;
println!("{} packs on board", home.packs.len());
if let Some(line) = home.unread {
    eprintln!("today.csv: {line}");
}
```

**4. Write your catalogue.** `catalogue.csv` has a line for each pack under a line of titles, `name,worth,needs`, and the folder `packs` holds `<name>.txt` for each. The worth is what the pack saved last month, in cents, and 0 for a table. Several needs take `;` between them. The depot reads it again at each call: change it during the night, and the next bus has the new one. Write the new one beside it, `catalogue.new`, then `mv catalogue.new catalogue.csv`: a program that writes in its place empties it first, and a bus may call at that very moment. An empty catalogue is refused, and a bus for which no pack was chosen keeps those of yesterday and ends with 1.

**5. Give the keys.** Each validator makes its own, `night-sync new-keys bus-4012`, once, at the workshop; its secret key never leaves it, and its public one goes in the folder of the depot. A validator is stolen with its bus? Remove `bus-4012.public`: from the next call on, it stays outside. The new one counts from 1: give it a name that no other had, `bus-4012-b`, and it has a journal of its own.

### Good to know

- A validation is a line, `number,time,card,line,stop,result`, and its number goes up by one at each validation of a bus, for the whole life of the validator. That number is what makes a line count once: keep it in the memory that survives a power cut. A count that begins again under the same name is told at both ends, `the depot has another validation 150 of this validator`: nothing of that day is kept, the packs come down all the same, and the program ends with 1.
- A number that is missing is refused, and nothing of that piece is kept: `validation 1500 is missing: 1501 came in its place`. Half a day in a journal is worse than none, and the validator still has all of it. A line of the day that nobody can read, as the last one after a power cut, keeps no bus at the door: what comes before it goes up, the packs come down, and the program ends with an error that names the line. So does a last line without its end, which may still be on its way to the disk. The first line may be one of titles.
- No other choice of packs that fits is worth more: each pack that does not fit is tried both ways, with it and without. On a catalogue of 211 packs, 790 KB in all, that takes a tenth of a second for each bus: 400 buses, 3,000 validations each, are home in 40 seconds, sixteen at a time, and the depot takes 28 MB of memory.
- On board, the packs of tonight go in a folder beside those of yesterday, and `tonight.list` changes last. Your validator asks `packs_to_use` for the files to read when it starts: after a cut in the middle, they are those of yesterday, all of them.
- The Wi-Fi falls without a word, and the bus calls again at once: the new call goes on from the last line that is kept, and the one before writes nothing more. It is told `this bus has called again, and that call goes on`, if anybody is still there to hear it. Two calls never write in one journal.
- On board too, one program at a time. A timer that starts a second one while the first still waits for the Wi-Fi reads `on-board: another program brings packs in it now: wait for it, then try again`: it ends with 1 before it calls, and the first one goes on. A program that was killed holds nothing, and the next one goes through.
- Somebody who holds the line can keep a message back and let it go later. A question that is more than thirty seconds old is not answered, and a list that took that long to come is not kept: that of yesterday stays.
- The depot knows that a bus has every pack by its goodbye alone. Without it, the screen says `but it left before the end`, and that bus runs tomorrow with the list of yesterday: send somebody.
- Whoever takes a validator has its key, and can give false validations in its name until you remove its file. They get the packs of that night too. They cannot speak for another bus, nor open what the others said.
- The call is that of [private-line](../private-line/README.md#what-a-quantum-computer-would-see): 18,853 bytes to open it, which counts on a modem. Over the Wi-Fi of a yard it is nothing beside the day of a bus, 130 KB.
- A journal says which bus sent a line because of the key of the call, and the lines themselves do not carry it: keep the files of the depot where only the depot writes.

## Tell the other sites at once, and prove later which frame showed it

![A telescope sees a new star at 3:12 and three other sites hear of it within the minute; a false alert moves none of them.](night-alerts/cover.svg)

**The situation.** At 3:12, the camera of the north dome shows a star that was not there the night before. Three other observatories can point at it within the minute, if they hear of it now and believe it: a false alert moves a telescope of eight metres for nothing, and a rival would gladly send one. Six months later a committee asks who saw it first, and on which frame. A night is 3,000 frames; the alert named one of them, and that frame must be the one that is shown then, to the last bit.

**How it works.** The alert carries the place in the sky and the fingerprint of the frame, taken at once. It goes through a call that only the two sites can open: nobody on the way reads it, changes it, sends one of their own, or says a recorded one again. In the morning the fingerprints of all the frames of the night are put under one line of 32 bytes, and the observatory signs that line. From then on, a proof of 12 KB shows that one frame was in the night, at its place, without the 2,999 others.

**In thirty years**: the proof still holds. The fingerprint of a frame, the line of the night and the signature of the observatory rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to make another frame with the same fingerprint, or forge that signature. SHRINCS (BIP 363) is still a draft, and no standard of NIST. The calls take their secret from ML-KEM-768 (FIPS 203) mixed with X25519: one that was recorded stays closed, unless somebody breaks both. What nothing here proves is the hour, nor the place in the sky that an alert says: look at the frame. The time is that of the clock of the telescope, and the signature of a night says who signed, not when.

![A frame gives an alert that crosses the internet closed and signed; in the morning the night is signed, and the frame of the alert is proved, or refused if it was changed.](night-alerts/drawing.svg)

### Try it

A telescope, a partner site, and somebody on the way who tries everything, then somebody who tries to cheat with the frames:

```sh
night-alerts try sample
```

```text
the telescope sends its alert:    heard by the site
somebody listens to the next one: nothing of it can be read
they change one bit:              the other end hung up before the call began: it is full, it is another program, or something on the way changes what passes
they say the whole call again:    heard once, and the copy is refused
they stand in the middle:         another key answers, or a program of another name, or somebody stands in the middle
they send one with their key:     the other end does not let us in: is our public key in its list, and are the two clocks right?
morning: the frame of the alert:  frame 7 of 12, signed
somebody changes the frame:       this is not the frame that the alert names, or it has changed since
they sign a night of their own:   this night is not signed by the observatory
they ask to prove another frame:  a-frame-that-was-never-taken.fits: no such frame was sealed
```

Now for real. Three files of the sample play the frames. Each site makes its keys, and the partner puts the public key of the dome in the folder of the telescopes that it listens to:

```sh
mkdir -p night/frames night/telescopes && cp sample/chain.txt sample/coins.json sample/utxo.json night/frames
night-alerts new-keys night/dome
night-alerts new-keys night/partner
cp night/dome.public night/telescopes
night-alerts listen 127.0.0.1:7300 night/partner.secret night/telescopes night/alerts
```

In a second terminal, the dome has seen something on one frame, at 83.633 degrees of right ascension and 22.0145 of declination:

```sh
night-alerts alert 127.0.0.1:7300 night/dome.secret night/partner.public night/frames/coins.json 83.633 22.0145
```

It answers `heard: coins.json at 83.633 22.0145` once the partner has the alert on its disk, and the partner writes `dome: coins.json at 83.633000 22.014500, kept in night/alerts/dome-….alert`.

In the morning, the observatory signs the night with a key that it keeps for this alone, and gives the proof of the frame to whoever asks:

```sh
night-alerts new-seal-key night/seal.secret night/seal.public
night-alerts seal night/frames night/seal.secret "north dome, night 214" night/night.signed
night-alerts prove night/frames night/night.signed coins.json night/coins.proof
```

Anybody who has the public key, the alert, the frame and its proof checks them, on any computer:

```sh
night-alerts check night/seal.public night/coins.proof night/alerts/dome-*.alert night/frames/coins.json
```

They read:

```text
night/frames/coins.json: the frame of this alert, frame 2 of 3 of the night "north dome, night 214", signed by night/seal.public
```

Add one byte to the frame and check again: `this is not the frame that the alert names, or it has changed since`, and the program ends with 1.

### In your project

**In one command:** [`cookbook add night-alerts`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-primitives getrandom
cargo add bitcoin2050-private-line --features fast-signatures
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
```

**2. Copy [night.rs](night-alerts/night.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`**, and with it [keys.rs](../together/safe-backup/keys.rs), which makes and reads the key that signs a night, and [files.rs](../shrincs/shared/files.rs), which `keys.rs` calls. `night.rs` starts with what it imports:

```rust
use std::error::Error;
use std::fmt::{self, Display};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use bitcoin2050_primitives::{
    ByteReader, DecodeError, Hash256, MerkleProof, Sha256, Txid, compute_merkle_root, hex,
    write_compact_size,
};
use bitcoin2050_private_line::{CallError, KnownPeer};
use bitcoin2050_shrincs::{SecretKey, sign_stateless, verify};
```

An alert takes the fingerprint of its frame when it is made, before it leaves. That is what stops a frame from being changed afterwards:

```rust
pub fn of_frame(
    frame: &Path,
    seen_at_unix_seconds: u64,
    right_ascension_microdegrees: u32,
    declination_microdegrees: i32,
) -> Result<Self, Box<dyn Error>> {
    let name = frame.file_name().and_then(|name| name.to_str()).ok_or(Refusal::BadName)?;
    let frame = Frame { name: name.to_owned(), digest: digest_of_file(frame)? };
    // …
```

The place of a frame and the count of the night are in what is hashed for it. A tree alone says neither, and a frame could pass for another:

```rust
fn leaf(frame: &Frame, place: usize, count: usize) -> Txid {
    let text =
        format!("frame {place} of {count}: {}: {}", frame.name, hex::encode(&frame.digest));
    Txid::from_hash(Hash256::double_sha256(text.as_bytes()))
}
```

And a proof is believed only when three things hold: the signature of the night, the fingerprint that the alert carried, and the way from the frame up to the line of the night.

```rust
self.night.refuse_if_not_signed_by(public_key)?;
let found = Frame { name: alert.frame.name.clone(), digest: digest_of_file(frame)? };
if found.digest != alert.frame.digest {
    return Err(Refusal::AnotherFrame.into());
}
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod keys;
mod night;

use std::fs::File;
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use bitcoin2050_primitives::hex;
use bitcoin2050_private_line::{Caller, Door, OwnKey, PeopleInFolder, read_person, serve};

use files::{Readers, write_new};
use keys::read_secret_key;
use night::{Alert, Night, PURPOSE, hear_alert, send_alert};
```

**3. Call it.** At the telescope, where the pipeline finds something new. The call is that of [`private-line`](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else), and `site.public` the key of the partner:

```rust,ignore
// The hour, in seconds since 1970, then the place in the sky, in millionths of a degree.
let frame = Path::new("frames/f-0412.fits");
let alert = Alert::of_frame(frame, 1_812_345_678, 83_633_000, 22_014_500)?;
let caller = Caller::new(PURPOSE, OwnKey::from_file("telescope.secret")?);
let mut site = caller.call("site.example:7500", &read_person("site.public")?)?;
send_alert(&mut site, &alert)?;
```

At the partner site, a thread for each call. `hear_alert` takes the alert of a telescope that was let in, keeps it, and only then tells the telescope that it came:

```rust,ignore
let telescopes = PeopleInFolder::new("telescopes")?;
let door = Door::new(PURPOSE, OwnKey::from_file("site.secret")?, telescopes)?;
let listener = TcpListener::bind("0.0.0.0:7500")?;
serve(&listener, &Arc::new(door), |caller, telescope| {
    let heard = telescope.map_err(|error| error.to_string()).and_then(|mut telescope| {
        let name = telescope.person().name.clone();
        let kept = hear_alert(&mut telescope, |alert| keep(Path::new("alerts"), &name, alert));
        kept.map_err(|error| error.to_string())
    });
    match heard {
        Ok((alert, file)) => println!("{}, kept in {file}", alert.frame.name),
        Err(error) => println!("{caller}: {error}"),
    }
})?;
```

`keep` and `hex_of` are in [main.rs](night-alerts/main.rs), and so is this `listen`.

In the morning, sign the night. Whenever somebody asks, prove one frame, and check a proof with the alert that came at once:

```rust,ignore
let night = Night::of_folder(Path::new("frames"), "2027-06-12")?;
let signed = night.sign(&read_secret_key(Path::new("seal.secret"))?)?;
let proof = night.prove("f-0412.fits", &signed)?;

let seal_key = keys::read(Path::new("seal.public"))?;
proof.refuse_unless_it_proves(&alert, Path::new("frames/f-0412.fits"), &seal_key)?;
```

**4. Run it.** At the partner site, `listen` stays on, as a service. At the telescope, the pipeline calls `alert` for each detection. The night is signed by `cron` once the dome is closed, on the computer that holds the seal key. Put the program where `cron` finds it, there:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-trades --bin night-alerts
sudo cp ~/.cargo/bin/night-alerts /usr/local/bin/
```

Then, with `crontab -e`:

```text
30 8 * * * /usr/local/bin/night-alerts seal /data/frames/last-night /home/observer/seal.secret "north dome, $(date -u +\%F)" /data/signed/$(date -u +\%F).signed
```

After the first night, the file of this date is in `/data/signed`. If it is not, `cron` has sent you by mail what the program said.

### Good to know

- Two kinds of keys, on purpose. The keys of `new-keys` open the calls, and live on the computers that are on the network. The key of `new-seal-key` signs the nights: keep it on one computer, and publish its public half where everybody can find it, on your site and in your papers. A site key that is stolen sends false alerts until you remove its file from the folder of the partner; a seal key that is stolen signs false nights for ever.
- The alert leaves before the night is signed: until the morning, the partner believes it because of who called, not because of a proof. An insider with the key of the dome can send an alert for a frame that is never sealed. No proof will ever come for it, and `prove` says so.
- Sign each night once, when it is over, and keep the signed file: a second signature of the same folder with one frame more is another night, as well signed as the first. Publish the line of each night the same morning, by any way that others keep: that is what dates it.
- A frame that changes after the night was signed makes `prove` stop for every frame: `these are not the frames of the night that was signed`. Find the copy that has the right fingerprint. [spread-file](../partial-archives/README.md#keep-a-file-when-a-disk-dies) keeps one where a dead disk does not take it.
- What is in a folder below the frames is left out. A frame is any file: FITS, HDF5, or the table of a spectrograph.
- The place in the sky is kept in millionths of a degree, 3.6 thousandths of an arc second. An alert out of the sky, with a name of two lines or with one byte too many is declined, and the telescope is told why.
- An alert is about 60 bytes, and each one has a call of its own, of 19 KB, most of it keys and signatures: nothing for a cable, too much for a satellite line that bills each message.
- The proof is a text of six lines. It holds no secret: put it beside the frame, in the archive and in the paper.

## Publish the results of an election, that anybody counts again

![Each of the 52 polling stations signs its count, anybody adds them up again at home, and a number changed the next morning is not believed.](election-results/cover.svg)

**The situation.** A town of 40,000 people votes in 52 polling stations. At eight in the evening each station counts its ballots, and its president reads the numbers to the town hall by telephone. The next morning one party says that the 201 votes of station 12 were 251 on the sheet that hung on its door, and nobody can show who is right: the sheet is gone, and the table of the town hall is a spreadsheet that anybody there could change. Here each station signs what it counted, the town hall puts the 52 declarations in a register, and reads its last seal aloud, 64 characters. Whoever has the register and the list of the stations counts everything again at home, and compares the seal.

**How it works.** A station has a key of its own, and the list of the public keys of all the stations is printed before the election. A declaration is the number of the station, its registered voters and the ballots of each choice, signed by that station for that election. In the register each station has one page, which holds its declaration and the seal of the page before: change a count in a page and its signature fails; write a whole page again and every seal after it changes.

**In thirty years**: still counts the same, and still shows who signed. Each station signs with SHRINCS, whose signatures rest on SHA-256 alone, and each page holds the others by SHA-256 too: as far as is known, a quantum computer would only try faster, and still need far too many tries to forge the first or change the second. SHRINCS follows BIP 363, which is still a draft: keep the version of the program that signed. Nothing here is hidden, and nothing has to be: a result is posted on the door of its station.

![Each polling station signs its counts; the register holds a page for each, with the seal of the page before, and anybody counts again.](election-results/drawing.svg)

### Try it

Three stations make their keys, two of them declare, and the town hall adds them. The first choice has 312 votes in station 1, the second one 201, then come 5 blank ballots and 3 spoiled ones:

```sh
election-results new-station town 1
election-results new-station town 2
election-results new-station town 3
election-results declare town/station-1.secret 1 "town council 2027" 800 312,201,5,3 station-1.results
election-results declare town/station-2.secret 2 "town council 2027" 650 198,240,2,0 station-2.results
election-results add town/register town/stations "town council 2027" station-1.results station-2.results
election-results recount town/register town/stations "town council 2027"
```

You read this, with other seals: the keys are yours.

```text
town/station-1.secret: for station 1 alone
town/stations: station 1 is in the list, for everybody
…
station-1.results: station 1, 521 ballots, signed
station-2.results: station 2, 440 ballots, signed
bf5c9947a47d9eb78f09d67374789a4774b0d4fd206f3b0d99823e11d4fd984f station-1.results
ce4d94b085aeb991eabdb753b295c8b47e945486aec151ba866fc642f2474322 station-2.results
2 stations of 3 are in the register
2 stations of 3 have a page
1450 registered voters, 961 ballots
choice 1: 510
choice 2: 441
choice 3: 7
choice 4: 3
last seal: ce4d94b085aeb991eabdb753b295c8b47e945486aec151ba866fc642f2474322
```

Now be the one who wants another result. Station 3 signs in the place of station 1, with 501 votes for the second choice; it sends its count of last year's referendum; and somebody sends the true declaration of station 1 a second time:

```sh
election-results declare town/station-3.secret 1 "town council 2027" 800 12,501,5,3 false.results
election-results declare town/station-3.secret 3 "referendum 2026" 700 400,90,1,1 old.results
election-results add town/register town/stations "town council 2027" false.results old.results station-1.results
```

The town hall refuses all three:

```text
false.results: station 1, 521 ballots, signed
old.results: station 3, 492 ballots, signed
REFUSED false.results: this is not what station 1 signed for this election: this signature is not that of this message, in this context, by this key
REFUSED old.results: this is not what station 3 signed for this election: this signature is not that of this message, in this context, by this key
REFUSED station-1.results: station 1 has a page already
2 stations of 3 are in the register
election-results: declarations that were refused: 3
```

The command ends with an error, so that a script sees it too, and the register is as it was. Then somebody at the town hall changes one byte of the register itself:

```sh
cp town/register changed.register
printf 'X' | dd of=changed.register bs=1 seek=100 conv=notrunc
election-results recount changed.register town/stations "town council 2027"
```

```text
election-results: changed.register: page 1: it was changed
```

Give `recount` the seal that was read aloud at nine, as its last word: it says how many pages this seal answers for, or that no page has it: "the register was written again, or it is another one".

### In your project

**In one command:** [`cookbook add election-results`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The signatures, the pages of the register, the SHA-256 and the header of a page, the numbers written in few bytes, and the random bytes of your system for the keys:

```sh
cargo add bitcoin2050-shrincs bitcoin2050-block-files bitcoin2050-primitives bitcoin2050-compact-encoding getrandom
```

On a 64-bit ARM processor, `cargo add bitcoin2050-shrincs --features arm-sha2` signs seven times faster; on x86-64, `--features x86-avx2`.

**2. Copy [results.rs](election-results/results.rs), [new_file.rs](../zstd/shared/new_file.rs), [held_file.rs](../zstd/shared/held_file.rs) and [counted.rs](../compact-encoding/shared/counted.rs) in your folder `src`.** The second one writes a file whole or not at all, and lets one program change it at a time. The first one starts so:

```rust
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

use bitcoin2050_block_files::{
    BlockFileNumber, BlockHash, FileEnd, IndexedBlock, NetworkMagic, ObfuscationKey, ScanErrorKind,
    encode_record, scan_file,
};
use bitcoin2050_compact_encoding::{StreamCursor, open_container, write_container, write_leb128};
use bitcoin2050_primitives::{BlockHeader, Hash256, MerkleRoot, Sha256, hex};
use bitcoin2050_shrincs::{
    FxmssStructure, SecretKey, Sha256Engine, TreeShape, generate_keys, sign_stateless, verify, wipe,
};

use crate::counted::counted;
use crate::new_file::{Held, NewFile, hold, refuse_if_others_read, with_ending};
```

A declaration is believed in this order, and in no other: the bytes are read, the station is looked up, its signature is checked, and only then are its counts looked at.

```rust
/// Believes a declaration only once its signature is that of the station that it names, for this election, and its counts are possible.
pub fn read_declaration(
    signed: &[u8],
    stations: &Stations,
    election: &str,
) -> Result<Declaration, Box<dyn Error>> {
    let [counts, signature] = open_container(signed, DECLARATION_VERSION)?;
    let declaration = Declaration::decode(counts)?;
    let station = declaration.station;
    let public_key =
        stations.get(&station).ok_or_else(|| format!("station {station} is not in the list"))?;
    verify(counts, signature, &context_of(election)?, public_key).map_err(|error| {
        format!(
            "this is not what station {station} signed for this election: {}",
            error.explanation()
        )
    })?;
    declaration.check()?;
    Ok(declaration)
}
```

A page is made as a block of Bitcoin is, so the crate `block-files` writes it and finds it again: 80 bytes that hold the seal of the page before and the SHA-256 of the declaration, then the declaration.

```rust
/// Adds the page of a station, once its declaration is believed. Nothing is on the disk before `keep`. `now` is in seconds since 1970.
pub fn add(
    &mut self,
    signed: &[u8],
    stations: &Stations,
    election: &str,
    now: u32,
) -> Result<&Page, Box<dyn Error>> {
    let declaration = read_declaration(signed, stations, election)?;
    let header = BlockHeader {
        version: PAGE_VERSION,
        previous_block_hash: self.last_seal,
        merkle_root: fingerprint_of(signed),
        time: now,
        bits: LEAST_WORK_BITS,
        nonce: 0,
    };
    let record = encode_record(RESULT_PAGES, &[&header.encode(), signed].concat())?;
    self.take(Page { seal: header.block_hash(), time: now, declaration })?;
    self.bytes.extend(record);
    self.pages.last().ok_or_else(|| "the page that was just added is gone".into())
}
```

At the top of your `main.rs`:

```rust,ignore
mod counted;
mod held_file;
mod new_file;
mod results;

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use results::{Register, read_declaration_file, read_stations};
```

**3. Call it.** At the town hall, for each declaration that comes. `add` checks it, and `keep` puts the register on the disk: give the seals after it, and not before. [main.rs](election-results/main.rs) does the same for several declarations, and one that is refused stops none of the others:

```rust,ignore
let (election, register_file) = ("town council 2027", Path::new("town/register"));
let stations = read_stations(Path::new("town/stations"))?;
let mut register = Register::open_to_add(register_file, &stations, election)?;

let now = u32::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?;
let signed = read_declaration_file(Path::new("station-1.results"))?;
let seal = register.add(&signed, &stations, election, now)?.seal;
register.keep(register_file)?;
println!("{seal}");
```

And for whoever counts again, at home:

```rust,ignore
let (election, register_file) = ("town council 2027", Path::new("town/register"));
let stations = read_stations(Path::new("town/stations"))?;

// A register that is not there has no page: a name with a wrong letter would give 0 ballots.
fs::metadata(register_file)?;
let register = Register::open(register_file, &stations, election)?;
for (choice, count) in (1..).zip(&register.totals.counts) {
    println!("choice {choice}: {count}");
}
```

`register.totals` has the stations, the registered voters and the ballots too. Somebody gave you a seal at nine in the evening? `register.pages_under(&seal.parse()?)` says how many pages it answers for, and `None` when the register was written again since.

**4. Before the election**, each station runs `new-station` on its own computer, keeps its file `.secret`, and gives the line of the list that the command wrote. Print the list, and read its SHA-256 aloud (`sha256sum town/stations`): a list where somebody put a key of their own is another election.

### Good to know

- **Send the seal away**, at each hour of the evening: by telephone, on the wall, in the newspaper. Whoever holds the register can still add a page, and cannot change one that a seal already answers for. The hour of a page is the word of the town hall; a seal that others heard at nine is not.
- A signature is 5,777 bytes, so a page takes 5,882 and the 52 stations of the town 306 KB; 500 stations take 2.9 MB, and are counted again in a hundredth of a second. Signing takes a twentieth of a second with the instructions of the processor, and a third of a second without.
- The name of the election is signed with the counts: the declaration of another one, or of a rehearsal, is refused. Write the round in it, "town council 2027, second round".
- The counts of a station cannot be corrected: a station has one page. A recount by hand that finds another number goes in a second register, under another name of election, "town council 2027, recount", and both are published.
- A register says what the stations signed. It does not say that a station counted well: for that, draw the stations to count again by hand with [public-draw](../consensus/README.md#draw-winners-that-nobody-can-choose), from a number that nobody chose.
- A key is stolen before the election? Make another one, and print the list again. After it, the page of this station proves nothing: the sheet on its door and its minutes do.
- Two programs may not add at the same time: the second one is refused, "another program holds it", and adds once the first has ended.
- A station where three people must agree before a count leaves signs it together first: see [release-gate](../script/README.md#let-two-people-out-of-three-decide).
- A declaration is no secret, and travels as you like: a USB key, a mail, [send-file](../private-line/README.md#send-a-file-encrypted). Whoever changes it on the way makes it refused, and whoever sends it twice adds nothing.
- Nothing here hides who voted for whom, and nothing here knows it: a declaration is counts, not ballots.

## Draw who receives which treatment, and prove that nobody chose

![Each patient of a medical trial gets a treatment by chance; the surgeon cannot guess the next one, and anybody draws the list again at the end.](trial-draw/cover.svg)

**The situation.** Two hospitals compare surgery with six months of exercises, for the pain of a knee. 120 patients will say yes, over two years, and each of them must receive the one or the other by chance. If the surgeon knows that the next place is for the exercises, he may tell a patient whom he wants to operate on to come back on Thursday, and the trial is worth nothing. If the pharmacy makes the list alone, a reader of the results asks who chose it, five years later, and nobody can answer. Here the pharmacy draws one patient at a time, nobody guesses the next one, and at the end anybody draws the whole list again and finds the same.

**How it works.** The pharmacy takes a secret at random. It publishes the fingerprint of the plan, of this secret, and the number of a block of Bitcoin that does not exist yet. Once the block is there, the secret and the block together give the list. The pharmacy did not choose it, since the block came after its secret; the surgeon cannot work it out, though everybody has the block, since he lacks the secret. In each hospital the arms stay as many, within three patients, in runs of two sizes that are drawn too: counting does not tell the next one. At the end the pharmacy gives the secret.

**In thirty years**: still shows that nobody chose. The draw, the seals and the fingerprint rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to find another secret, or another list, with the same fingerprint. The fingerprint says neither who published it nor when: the place where you publish it does. Nothing here is encrypted: whoever opens the folder of the pharmacy reads the register.

![The pharmacy announces its plan and a secret before a block that does not exist yet; then each patient gets the next arm, that nobody chose, and at the end anybody finds the same list.](trial-draw/drawing.svg)

### Try it

The plan is a small text: the arms, the hospitals, how many places in each, and the block. [This one](trial-draw/sample/plan.txt) names a block of the small chain that is in `sample`. `regtest` is a Bitcoin network that one computer plays alone, for trials: its blocks are those of `sample`, and are worth nothing. The real network is `mainnet`.

```text
trial knee pain: surgery, or six months of exercises
network regtest
block 110
arm surgery
arm exercises
hospital north
hospital south
places 60
```

The pharmacy announces it. The secret goes in its folder, and the last two lines are for everybody:

```sh
trial-draw announce trades/trial-draw/sample/plan.txt pharmacy
```

Your secret is yours, so your fingerprint is another one than here, and so are your arms:

```text
pharmacy/secret: whoever recruits patients must not see it
block 110 of regtest, plan 7e0db6451ce466f21680964cc83d86758c8718db87567855879125612f5ad244, secret 7b12cc9b40092c786162501163fa67786f974ab01d071d0ce0f10b76f8814c09
3574edc03835fcc7454cf2d2d0b2e155af5a25850576c7a34eefbf15ac1d1ae6 is the fingerprint to publish
```

Once the block is there, and six more after it, about an hour, the trial starts, and each patient who says yes gets the next place. In this command and those below, write your own fingerprint in the place of `<fingerprint>`, the 64 letters and digits alone:

```sh
trial-draw start trades/trial-draw/sample/plan.txt pharmacy <fingerprint> sample/headers.hex
trial-draw next trades/trial-draw/sample/plan.txt pharmacy north P-1001
trial-draw next trades/trial-draw/sample/plan.txt pharmacy north P-1002
trial-draw next trades/trial-draw/sample/plan.txt pharmacy south P-2001
```

```text
block 110: 09cd8e5c8b0f9c69c219be357acb41ed7a74caa28826811db41b6a2d768e48a0
2 hospitals, 60 places in each
north, place 1, P-1001: exercises
bba8eb1b6b42677eaec4afaa5d6a267f53ccf38a65dfa0ffa5450217f1cb79b4 is the seal of this line
north, place 2, P-1002: surgery
8a970778f0596378d821c0d22ab138398756682ba36f6eb308748976eed3be11 is the seal of this line
south, place 1, P-2001: exercises
f179fe00eda1b7cb1cbcf15ef1b61a4878705e85b762412d840e747930c847e0 is the seal of this line
```

The seal goes in the file of the patient, at the hospital. It says nothing of the arm. Two years later the secret is published with the register, and anybody checks both, with a seal that a doctor kept, in the place of `<seal>`:

```sh
trial-draw check trades/trial-draw/sample/plan.txt pharmacy/secret <fingerprint> sample/headers.hex pharmacy/register.csv <seal>
```

```text
3 patients, each in the arm that the draw gives
north, exercises: 1
north, surgery: 1
south, exercises: 1
south, surgery: 0
this seal answers for the first 3 patients
```

Somebody puts another patient on a line:

```sh
sed "s/P-1001/P-1009/" pharmacy/register.csv > changed.csv
trial-draw check trades/trial-draw/sample/plan.txt pharmacy/secret <fingerprint> sample/headers.hex changed.csv
```

```text
trial-draw: changed.csv, line 3: P-1009: a line was changed, moved or taken out
```

### In your project

**In one command:** [`cookbook add trial-draw`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The rules of the headers, SHA-256 and HMAC, and the random bytes of your system for the secret:

```sh
cargo add bitcoin2050-consensus bitcoin2050-primitives getrandom
```

`bitcoin2050-consensus` is under the GNU AGPL: if you give others a program built with it, or let them use it over a network, you owe them its source.

**2. Copy seven files in your folder `src`**: [trial.rs](trial-draw/trial.rs), [hidden_draw.rs](shared/hidden_draw.rs), that draws anything so, [plan_lines.rs](shared/plan_lines.rs), that reads the plan, [checked_chain.rs](../consensus/shared/checked_chain.rs), that knows whether a block is one of the real chain, and [new_file.rs](../zstd/shared/new_file.rs), that writes a file whole or not at all. They need [held_file.rs](../zstd/shared/held_file.rs) and [counted.rs](../compact-encoding/shared/counted.rs) too. The first one starts so:

```rust
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::Path;

use bitcoin2050_primitives::BlockHash;

use crate::counted::counted;
use crate::hidden_draw::{Announcement, HiddenDraw, Secret};
use crate::new_file::{NewFile, wait_for, with_ending};
use crate::plan_lines::PlanLines;
```

The list of a hospital is made of runs. In each, the arms are as many, in an order that is drawn:

```rust
/// The arm of each place of a hospital, in the order in which patients come. All along it, the arms stay as many, within three patients.
pub fn arms_of<'plan>(plan: &'plan Plan, draw: &HiddenDraw, hospital: &str) -> Vec<&'plan str> {
    let mut numbers = draw.numbers(&format!("hospital {hospital}"));
    let mut arms = Vec::with_capacity(plan.places);
    while arms.len() < plan.places {
        let times = TIMES_IN_A_RUN[usize::from(numbers.below(2) == 1)];
        let every_arm = plan.arms.iter().map(String::as_str);
        let mut run: Vec<&str> = every_arm.cycle().take(times * plan.arms.len()).collect();
        numbers.shuffle(&mut run);
        arms.extend(run);
    }
    arms.truncate(plan.places);
    arms
}
```

A patient has a place once it is on the disk, and not before:

```rust
pub fn give_next_place(
    file: &Path,
    plan: &Plan,
    secret: &Secret,
    hospital: &str,
    patient: &str,
) -> Result<Entry, String> {
    let _alone = wait_for(&with_ending(file, ".lock")).map_err(|error| error.to_string())?;
    let mut register = read_register(file, plan, secret)?;
    let entry = register.add(hospital, patient)?.clone();
    let written = NewFile::in_place_of(file).and_then(|mut new| {
        new.write_all(register.to_string().as_bytes())?;
        new.replace()
    });
    written.map_err(|error| error.to_string())?;
    Ok(entry)
}
```

At the top of your `main.rs`:

```rust,ignore
mod checked_chain;
mod counted;
mod held_file;
mod hidden_draw;
mod new_file;
mod plan_lines;
mod trial;

use std::fs;
use std::io::Write;
use std::path::Path;

use checked_chain::{CheckedChain, block_of_the_draw, now, parameters_of, read_headers};
use hidden_draw::Secret;
use new_file::NewFile;
use trial::{Plan, Register, give_next_place};
```

**3. Call it.** The pharmacy makes its secret once, and publishes the fingerprint before the block of the draw:

```rust,ignore
let plan = Plan::read(&fs::read_to_string("my-trial.plan")?)?;
let secret = Secret::make(Path::new("pharmacy/secret"))?;
println!("publish this: {}", plan.announcement(&secret).fingerprint());
```

Once the block is there, the list begins, in a register that has no patient yet:

```rust,ignore
let plan = Plan::read(&fs::read_to_string("my-trial.plan")?)?;
let secret = Secret::read(Path::new("pharmacy/secret"))?;
let headers = read_headers(Path::new("headers.hex"))?;
let chain = CheckedChain::check_whole(headers, parameters_of(&plan.network)?, now()?)?;
let block = block_of_the_draw(&chain, plan.block)?;
let published = fs::read_to_string("published.txt")?; // the fingerprint that everybody saw
let register = Register::start(&plan, &secret, published.trim(), block)?;
let mut file = NewFile::create(Path::new("pharmacy/register.csv"))?;
file.write_all(register.to_string().as_bytes())?;
file.keep()?;
```

A register that is there already has its patients: this stops, and leaves it as it is.

Then, each time that a patient has said yes:

```rust,ignore
let plan = Plan::read(&fs::read_to_string("my-trial.plan")?)?;
let secret = Secret::read(Path::new("pharmacy/secret"))?;
let entry = give_next_place(Path::new("pharmacy/register.csv"), &plan, &secret, "north", "patient-0007")?;
println!("{}, place {}: {}", entry.hospital, entry.place, entry.arm);
```

[main.rs](trial-draw/main.rs) does the same, and writes the files.

**4. For your own trial**, write `network mainnet` in the plan, and a block that comes in a week: any site that shows blocks says the height of the last one, and 144 come in a day. Publish the plan and the two lines of `announce` with the record of the trial in a public register, which gives them a date. [get-headers](../p2p/README.md#get-the-headers-of-the-whole-chain-and-keep-them) fetches the headers in about a minute.

### Good to know

- **Whoever has the secret knows the next arm**, once the block is there. Its file is for one person at the pharmacy, on a computer that nobody who recruits uses. The register shows the arms already given: in a trial where the doctor must not know them, it stays at the pharmacy too.
- **Lose the secret, and the trial cannot go on**: no other one gives the same list. Keep a copy in a closed envelope, away from the hospitals.
- **The pharmacy can still stop** a trial whose list it does not like, and announce another one. Everybody sees two announcements then.
- A code is not a name. The register holds the codes; the list that says who is behind them stays with the doctors.
- A patient who said yes and leaves keeps the place: the results are counted with everybody who had one. The register has no way to give it back.
- A power cut takes no place back: the arm is said once the line is on the disk. Asked again, the program says which place the patient has.
- What a list of runs is worth, and why their size stays hidden, is told by the guideline ICH E9, 2.3.2. Ask the statistician of the trial about the size of the runs, `TIMES_IN_A_RUN`, before the first patient.

## Draw which meters to inspect, without warning whoever set them

![The water meters to test are drawn on the morning of the visit; nobody chose them, and nobody was warned.](lot-inspection/cover.svg)

**The situation.** A contractor has set 208 water meters in three villages, and is paid when the work is accepted. The water company takes some of them off the wall and tests them: it cannot test them all. Last year the contractor said that the inspector had chosen the worst street on purpose. The year before, somebody at the company had told them which street it would be, and every meter there was perfect. Here nobody chooses, nobody is warned, and the contractor draws the same meters again afterwards, at home.

**How it works.** The company publishes the list of all the meters, how many are taken in a lot of each size and how many of them may be bad, the number of a block of Bitcoin that does not exist yet, and the fingerprint of a secret that the inspector keeps. The block and the secret together give the sample. The inspector did not choose it, since the block came after the secret. The contractor cannot work it out, though everybody has the block, since the secret comes out on the day of the visit.

**In thirty years**: still shows that nobody chose the meters. The draw and the fingerprint rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to find another list, or another secret, with the same fingerprint. The table of the results has no signature: to know in thirty years who wrote it, sign it with [sign-files](../shrincs/README.md#sign-the-files-that-you-publish).

![The list of the meters and a secret are announced before a block that does not exist yet; on the morning of the visit the sample is drawn, and a result left out is named.](lot-inspection/drawing.svg)

### Try it

The folder that goes to everybody has two files: [meters.csv](lot-inspection/sample/meters.csv), a line for each meter with its lot, and [plan.txt](lot-inspection/sample/plan.txt). `regtest` is a Bitcoin network that one computer plays alone, for trials: its blocks are those of `sample`, and are worth nothing. The real network is `mainnet`.

```text
inspection water meters set in 2026
network regtest
block 110
lots up to 50, take 8, allow 0
lots up to 150, take 20, allow 1
lots up to 500, take 50, allow 2
```

The inspector takes a secret, and publishes these two lines with the folder:

```sh
lot-inspection announce trades/lot-inspection/sample inspector.secret
```

Your secret is another one than here, and so are your fingerprint and your meters:

```text
block 110 of regtest, plan 6098b7a8fe3028f5c645acc95a5954e40ef4cd983144112a33d73eb8aba15ada, secret 43381db2304bfaf067b0d08879cb6e46e9b2103228d3e137af12df27266edc0f
b7220f667a61f2c11d0edcc3f6646a6715f1a83d43b7fbbe8b0850d9f636dd9c is the fingerprint to publish
```

On the morning of the visit, once the block is there, and six more after it, about an hour, the draw gives a table to fill. In this command and those below, write your own fingerprint in the place of `<fingerprint>`, the 64 letters and digits alone:

```sh
lot-inspection draw trades/lot-inspection/sample inspector.secret <fingerprint> sample/headers.hex > to-inspect.csv
head -4 to-inspect.csv
```

```text
lot,meter,result
Aston,W410102,
Aston,W410431,
Aston,W410558,
```

The inspector writes `good` or `bad` at the end of each line. Here three meters are bad in Birch Hill, and `judge` gives the answer for each lot:

```sh
sed -e "s/,$/,good/" -e "12,14s/good/bad/" to-inspect.csv > results.csv
lot-inspection judge trades/lot-inspection/sample inspector.secret <fingerprint> sample/headers.hex results.csv
```

```text
Aston: 8 inspected out of 44, 0 bad, 0 allowed: accepted
Birch Hill: 20 inspected out of 126, 3 bad, 1 allowed: REFUSED
Castle: 8 inspected out of 38, 0 bad, 0 allowed: accepted
lot-inspection: 1 lot is refused, out of 3
```

One lot refused, and the program ends with the code 1: a script that judges, then pays, does not pay.

Then somebody takes a bad meter out of the table, so that two are left:

```sh
sed "12d" results.csv > without-one.csv
lot-inspection judge trades/lot-inspection/sample inspector.secret <fingerprint> sample/headers.hex without-one.csv
```

```text
lot-inspection: without-one.csv, W411703 of Birch Hill was drawn, and has no result
```

A good meter that nobody drew, put there in the place of the bad one, is refused too.

### In your project

**In one command:** [`cookbook add lot-inspection`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The rules of the headers, SHA-256 and HMAC, and the random bytes of your system for the secret:

```sh
cargo add bitcoin2050-consensus bitcoin2050-primitives getrandom
```

`bitcoin2050-consensus` is under the GNU AGPL: if you give others a program built with it, or let them use it over a network, you owe them its source.

**2. Copy six files in your folder `src`**: [inspection.rs](lot-inspection/inspection.rs), [hidden_draw.rs](shared/hidden_draw.rs), that draws anything so, [plan_lines.rs](shared/plan_lines.rs), that reads the plan, [checked_chain.rs](../consensus/shared/checked_chain.rs), that knows whether a block is one of the real chain, and [new_file.rs](../zstd/shared/new_file.rs), that never writes a secret over another. They need [held_file.rs](../zstd/shared/held_file.rs) too. The first one starts so:

```rust
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;

use bitcoin2050_primitives::BlockHash;

use crate::hidden_draw::{Announcement, HiddenDraw, Secret};
use crate::plan_lines::{PlanLines, whole_number};
```

This is the draw. Each lot has numbers of its own, and the announcement is checked before anything:

```rust
pub fn draw(
    &self,
    secret: &Secret,
    announced: &str,
    block: &BlockHash,
) -> Result<Sampled<'_>, String> {
    let announcement = self.announcement(secret);
    announcement.check(announced)?;
    let draw = HiddenDraw::open(&announcement, secret, block);
    let drawn = self.lots.iter().map(|(lot, meters)| {
        let sample =
            self.sample_of(meters.len()).ok_or("this lot is too large for the plan")?;
        let mut all: Vec<&str> = meters.iter().map(String::as_str).collect();
        draw.numbers(&format!("lot {lot}")).shuffle(&mut all);
        let taken = all.into_iter().take(sample.take).collect();
        Ok((lot.as_str(), Drawn { taken, out_of: meters.len(), allow: sample.allow }))
    });
    drawn.collect()
}
```

At the top of your `main.rs`:

```rust,ignore
mod checked_chain;
mod held_file;
mod hidden_draw;
mod inspection;
mod new_file;
mod plan_lines;

use std::path::Path;

use checked_chain::{CheckedChain, block_of_the_draw, now, parameters_of, read_headers};
use hidden_draw::Secret;
use inspection::Inspection;
```

**3. Call it.** Before the visit, make the secret once and send the fingerprint to the maker. `folder` holds the plan and the list of the meters, as `sample` does:

```rust,ignore
let folder = Path::new("trades/lot-inspection/sample");
let inspection = Inspection::read_folder(folder)?;
let secret = Secret::make(Path::new("visit.secret"))?;
let fingerprint = inspection.announcement(&secret).fingerprint();
```

Then, once the block is there, as [main.rs](lot-inspection/main.rs) does:

```rust,ignore
let headers = read_headers(Path::new("headers.hex"))?;
let chain = CheckedChain::check_whole(headers, parameters_of(&inspection.network)?, now()?)?;
let block = block_of_the_draw(&chain, inspection.block)?;
let drawn = inspection.draw(&secret, &fingerprint, &block)?;
```

The next day, `Secret::read(Path::new("visit.secret"))` gives the same secret back. After the visit, `judge(&drawn, &results)` says which lots are accepted.

**4. For your own inspection**, write `network mainnet` in the plan, and a block of the day before the visit: any site that shows blocks says the height of the last one, and 144 come in a day. Give the folder and the two lines to the contractor against a receipt: it says that they had them before the block. [get-headers](../p2p/README.md#get-the-headers-of-the-whole-chain-and-keep-them) fetches the headers in about a minute.

### Good to know

- **The numbers of this plan are an example.** Take those of your contract, or of the standard that it names, ISO 2859-1 for instance: a small sample accepts a bad lot more often than people think.
- **The inspector can still talk.** Whoever has the secret knows the sample once the block is there: take a block of the day before, not of the week before, and publish the secret on the evening of the visit.
- The order of the table does not count, nor how a spreadsheet ends its lines. A meter added, taken out or moved to another lot does.
- A meter that cannot be reached has a result all the same: write in the contract that it is `bad`, or whoever locks the door chooses.
- It draws anything that has a number: weld seams, extinguishers, invoices, trees. The words of the two tables are at the top of `inspection.rs`.

## Keep ten years of statements, and give any month back at once

![A year of a bank account takes 2 KB, gives any month back to the letter, and a table where one amount was changed is refused.](account-statements/cover.svg)

**The situation.** A bank keeps the statements of its two million accounts for ten years: the law asks for it. A year of one account is a table of 500 lines and 27 KB, so ten years of all of them are 540 GB, copied three times. Compressed one by one, they are still 99. And when a customer asks for February of six years ago, for a judge or for a tax return, the answer has to be the statement as it was printed, to the letter. Here a year takes 2 KB, a month comes out of it at once, and a table where somebody changed an amount does not go in.

**How it works.** A statement says many things twice. The balance of a line is the one before and the amount: it is checked, and not kept. The labels come back, the same baker every week: each is written once, and has a number. A day is written as the days since the line before. What is left goes in columns, days with days and amounts with amounts, and is compressed. To read it, the program does all that again the other way, and before it says that a year is packed, it has opened it and found the same letters.

**In thirty years**: still opens, and still gives the same letters. Nothing here is encrypted or signed: whoever has the file reads it, and could make another one. To send it, or to prove who wrote it, see [send-file](../private-line/README.md#send-a-file-encrypted) and [sign-files](../shrincs/README.md#sign-the-files-that-you-publish).

![A year of an account becomes a file of 2 KB, gives back any month letter for letter, and a table that does not add up is refused.](account-statements/drawing.svg)

### Try it

[2027.csv](account-statements/sample/2027.csv) is a year of an account, 511 lines:

```sh
account-statements pack trades/account-statements/sample/2027.csv my-year.statement
account-statements month my-year.statement 2027-02 | tail -4
```

```text
my-year.statement: 511 lines, 26918 bytes in 2047
2027-02-27,CARD 4071 RIVERSIDE FUEL,-46.18,557.64
2027-02-27,CARD 4071 HARDWARE & GARDEN,-64.25,493.39
2027-02-28,SALARY WESTON LTD,2314.80,2808.19
in 2314.80, out -2362.16, left 2808.19
```

The same table takes 5,715 bytes with `gzip -9`, and 4,951 with `zstd -19`. The whole year comes back as it was:

```sh
account-statements unpack my-year.statement my-year.csv
cmp my-year.csv trades/account-statements/sample/2027.csv && echo "the same, letter for letter"
```

```text
my-year.csv: 511 lines
the same, letter for letter
```

Somebody takes one euro off each rent:

```sh
sed "s/-845.00/-844.00/" my-year.csv > changed.csv
account-statements pack changed.csv changed.statement
```

The program names the first line that does not add up:

```text
changed.csv: line 38: 2841.26 and -844.00 do not make 1996.26
```

### In your project

**In one command:** [`cookbook add account-statements`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** One writes the numbers in few bytes and puts the columns side by side, the other one compresses them:

```sh
cargo add bitcoin2050-compact-encoding bitcoin2050-zstd
```

**2. Copy [statement.rs](account-statements/statement.rs), [clock.rs](shared/clock.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** `clock.rs` knows the calendar, and `new_file.rs` gives a file its name once it is whole. The first one starts so:

```rust
use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use bitcoin2050_compact_encoding::{
    StreamCursor, open_container, write_container, write_leb128, zigzag,
};
use bitcoin2050_zstd::{CompressionLevel, DecoderLimits, EncoderOptions, compress, decompress};

use crate::clock::{SECONDS_IN_A_DAY, seconds_of, written_day};
```

This makes the small file:

```rust
/// The small file. The balances are not in it, but for the first one: the amounts give them back.
pub fn pack(&self) -> Result<Vec<u8>, String> {
    let level = CompressionLevel::new(LEVEL).map_err(|error| error.to_string())?;
    let mut labels = Labels::default();
    let [mut days, mut which, mut amounts] = [const { Vec::new() }; 3];
    let mut day_before = 0;
    for line in &self.lines {
        write_leb128(&mut days, line.day - day_before); // the days only go forward
        write_leb128(&mut which, labels.number_of(&line.label));
        write_leb128(&mut amounts, zigzag(line.cents));
        day_before = line.day;
    }
    let mut head = vec![u8::from(self.style == Style::Commas), u8::from(self.has_windows_ends)];
    write_leb128(&mut head, zigzag(self.opening));
    write_leb128(&mut head, self.lines.len() as u64);
    write_text(&mut head, &self.titles);
    let streams: [&[u8]; 5] = [&head, &labels.texts, &days, &which, &amounts];
    Ok(compress(&write_container(VERSION, &streams), &EncoderOptions::new(level)))
}
```

At the top of your `main.rs`:

```rust,ignore
mod clock;
mod held_file;
mod new_file;
mod statement;

use std::fs;
use std::io::Write;
use std::path::Path;

use new_file::NewFile;
use statement::Statement;
```

**3. Call it.** Make the small file, then open what you have just made before you remove the table, as [main.rs](account-statements/main.rs) does:

```rust,ignore
let text = fs::read_to_string("march.csv")?;
let packed = Statement::read(&text)?.pack()?;
if Statement::unpack(&packed)?.to_string() != text {
    return Err("march.csv would not come back as it is".into());
}
let mut file = NewFile::create(Path::new("march.statement"))?;
file.write_all(&packed)?;
file.keep()?;
```

Once `keep` has come back, the small file is on the disk: you may remove the table.

### Good to know

- **Two ways to write a table are known**: `2027-01-04,RENT,-845.00,995.22`, and `2027-01-04;RENT;-845,00;995,22` where the comma is for the cents. The titles are in your words. For another order of the columns, or another way to write a day, change `read_line` and `text_of`, that are each other's mirror.
- **What could not come back to the letter is refused**, with its line: `-845.0`, `+5.00`, a day `4/1/2027`, a last line without its end.
- A label may hold commas, quotes and any alphabet. It is not touched.
- Amounts are whole numbers of cents, never fractions: a sum of a million lines is right to the cent. For a currency without cents, or with three digits after the point, change `written` and `cents_of`.
- One changed bit in the small file never gives other letters: the checksum sees it, and the file does not open. A few bits, some twenty out of 16,000, change nothing of the content, and it still opens as it was. It is no signature: it stops a tired disk, and not somebody who makes a whole file again.
- Most disks give a file 4 KB at least, however small it is. Put the statements of a branch together, with [many-files-in-one](../zstd/README.md#put-thousands-of-files-in-one), or in a column of your database.
- Your own accounts have other labels, so another size: a business whose customers all pay once has more names to keep. Try a month of real tables first.

## Keep what each part measured on the bench, with every try

![Each test of a brake valve is written before the answer; the carmaker reads all three, and a measure changed later shows.](test-bench/cover.svg)

**The situation.** A workshop makes 1,900 brake valves a day. At the end of the line a bench puts each one under pressure and measures its leak. Seven months later a carmaker takes three leaking valves off its cars, and asks what they measured. The workshop has a spreadsheet that anybody there can change. It does not say that one of the three was put back on the bench until it passed, nor that the limit was 3.5 for one Friday afternoon, because too many failed. Here the bench writes each try before it says "good" or "bad", with the limits of that moment. Each evening the shift is signed, and the carmaker receives its seal, 64 characters.

**How it works.** A register belongs to one bench. The limits are lines of it, as the tries are: whoever changes them leaves a line. A try goes to the disk first, and the answer comes after. At the end of the shift the lines become a page, which holds the seal of the page before and the signature of the bench. The workshop has the key of its bench, so it could write a whole register again: it would not have the seals that the carmaker received.

**In thirty years**: still shows which bench signed, and a changed measure. The pages are signed with SHRINCS, whose signatures rest on SHA-256 alone: as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. SHRINCS follows BIP 363, which is still a draft: keep the version of the program that signed. Nothing here is encrypted: whoever has the register reads it.

![The bench writes each try of a part with its limits before it answers; each shift is signed, and the customer reads every try of a part.](test-bench/drawing.svg)

### Try it

The bench makes its keys, says its [limits](test-bench/sample/limits.csv), and tries two valves. The second one leaks:

```sh
test-bench new-keys bench-3
test-bench limits register bench-3 trades/test-bench/sample/limits.csv
test-bench record register bench-3 B-1041 pressure_bar=201 leak_ml_min=1.4 current_a=1.31
test-bench record register bench-3 B-1042 pressure_bar=198 leak_ml_min=3.1 current_a=1.30
```

The last command ends with an error, so that the program of the bench keeps the clamp closed:

```text
bench-3.secret: keep it for yourself
bench-3.public: give it to those who verify
in force: current_a=1.1..1.6 leak_ml_min=0..2.0 pressure_bar=180..220
B-1041: good
B-1042: BAD, leak_ml_min 3.1 is not in 0..2.0
```

Somebody puts the same valve back on the bench, twice:

```sh
test-bench record register bench-3 B-1042 pressure_bar=199 leak_ml_min=2.6 current_a=1.31
test-bench record register bench-3 B-1042 pressure_bar=199 leak_ml_min=1.9 current_a=1.30
```

Nothing stops them, and it is written:

```text
B-1042: BAD, leak_ml_min 2.6 is not in 0..2.0
B-1042: good
```

The shift ends. Its seal goes to the carmaker, who asks for this valve seven months later:

```sh
test-bench close register bench-3.secret > evening.seal
test-bench part register bench-3.public B-1042 evening.seal
```

Yours have the hour of your computer, in universal time:

```text
2027-03-02 14:32:07, page 1: current_a=1.30 leak_ml_min=3.1 pressure_bar=198: BAD, leak_ml_min 3.1 is not in 0..2.0
2027-03-02 14:33:20, page 1: current_a=1.31 leak_ml_min=2.6 pressure_bar=199: BAD, leak_ml_min 2.6 is not in 0..2.0
2027-03-02 14:35:41, page 1: current_a=1.30 leak_ml_min=1.9 pressure_bar=199: good, for current_a=1.1..1.6 leak_ml_min=0..2.0 pressure_bar=180..220
B-1042: good, on the bench 3 times
```

```sh
test-bench inquire register bench-3.public evening.seal
```

This reads the whole register, and names the parts that were tried again and each change of the limits:

```text
1 good page read, 2 parts: 1 good at once, 1 after several tries, 0 bad
B-1042 was good at its try number 3
2027-03-02 14:30:11, the limits became current_a=1.1..1.6 leak_ml_min=0..2.0 pressure_bar=180..220
```

Now somebody corrects the leak of the first try in the page:

```sh
cp -r register changed-register
LC_ALL=C sed "s/leak_ml_min=3.1/leak_ml_min=1.8/" register/000001.page > changed-register/000001.page
test-bench part changed-register bench-3.public B-1042 evening.seal
```

It is an error, and says what cannot be read:

```text
B-1042 is in no page that can be read
page 1: it was changed, or was not signed by this key
no page has the seal that you kept: the end was cut, or the register was written again
```

### In your project

**In one command:** [`cookbook add test-bench`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The signatures, SHA-256, and the random bytes of your system for the key:

```sh
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives getrandom
```

**2. Copy these files in your folder `src`**: [bench.rs](test-bench/bench.rs), [day_book.rs](shared/day_book.rs), [whole_lines.rs](shared/whole_lines.rs) and [signed_pages.rs](shared/signed_pages.rs), that keep the lines and sign the pages, [clock.rs](shared/clock.rs), and [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs) of the signatures. They need [held_file.rs](../zstd/shared/held_file.rs) too. The first one starts so:

```rust
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use bitcoin2050_shrincs::SecretKey;

use crate::clock::written_to_the_second;
use crate::day_book::DayBook;
use crate::signed_pages::{Page, Seal, each_page};
```

A try is judged, written, and only then answered:

```rust
/// Writes a try of a part, good or bad, and says what is out of the limits: nothing for a good one. The line is on the disk before you know:
/// nobody opens the clamp on a bad part and forgets it. After an error the try is not in the register: do it again.
pub fn record(
    &mut self,
    time_seconds: u64,
    part: &str,
    measures: &Measures,
) -> Result<Vec<String>, String> {
    let limits = self.limits.as_ref().ok_or("no limits in this shift yet: say them first")?;
    let faults = limits.judge(measures)?;
    self.write(time_seconds, &format!("{TEST} {} {measures}", name(part)?))?;
    Ok(faults)
}
```

At the top of your `main.rs`:

```rust,ignore
mod bench;
mod clock;
mod day_book;
mod files;
mod held_file;
mod keys;
mod signed_pages;
mod whole_lines;

use std::fs;
use std::path::Path;

use bitcoin2050_primitives::hex;

use bench::{Bench, Limits, Measures};
use clock::now_seconds;
use keys::{read_secret_key, structure_of_keys};
```

**3. Call it.** The program of the bench keeps `Bench` open all day. The limits come first, from the table that `test-bench limits` reads, then each try with the numbers of your sensors. As in [main.rs](test-bench/main.rs):

```rust,ignore
let mut bench = Bench::open(Path::new("register"), "bench-3")?;
let limits = Limits::read_table(&fs::read_to_string("limits.csv")?)?;
bench.set_limits(now_seconds()?, limits)?;

let measures = Measures::read(["pressure_bar=201", "leak_ml_min=3.1", "current_a=1.31"])?;
let faults = bench.record(now_seconds()?, "B-1042", &measures)?;
if !faults.is_empty() {
    println!("BAD: {}", faults.join(", "));
}
```

Before that, change `CONTEXT` in `signed_pages.rs` for the name of your company: a page signed for it is then worth nothing anywhere else.

**4. Close each shift from the same program.** `Bench` holds the register as long as it is open: another program that would close it is told `another program writes in it`. Then send the seal to whoever receives the parts, and say the limits again for the next shift:

```rust,ignore
let secret_key = read_secret_key(Path::new("bench-3.secret"), structure_of_keys()?)?;
if let Some(seal) = bench.close_shift(&secret_key)? {
    println!("{}", hex::encode(&seal));
}
```

Your program ends each evening? Then `cron` can close the shift after it, at ten here. Put the program where `cron` finds it:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-trades --bin test-bench
sudo cp ~/.cargo/bin/test-bench /usr/local/bin/
```

Then, with `crontab -e`, one line. The mail leaves only when there is a seal; without one, `cron` sends the reason to you:

```text
0 22 * * * seal=$(/usr/local/bin/test-bench close /srv/bench-3/register /etc/bench-3/bench-3.secret) && echo "$seal" | mail -s "seal of bench 3" quality@carmaker.example
```

On the first evening, ask quality whether the seal has come.

### Good to know

- **Say the limits at the start of each shift.** Without them no part is tried. Each page is then read alone, with the limits that it has.
- **A measure that is missing makes no part good.** Each try has every measure of the limits and no other: a sensor that fell silent stops the bench.
- **A bench can still be deceived before it measures**: a good valve in the place of the bad one has good measures. The register says what the bench saw, and the number that somebody typed or that a camera read.
- **The seal that was sent is what binds the workshop.** Without it, whoever has the key can write everything again. Keep the mails, or the seals on paper.
- `close` said twice closes nothing the second time: it gives the seal of the last page again, so that `evening.seal` still has it, says `nothing was tried since page 1`, and ends with 1. The line of `cron` sends no mail on an evening without a try.
- Two programs that write in one register take turns, and one that waits for two seconds is told so. Give each bench its own register and its own key.
- **A register knows whose it is.** `close` with the key of another bench is refused, `it is of bench-3, not of bench-4`, and nothing is written. So is another key under the same name, once a first page is signed. A bench gets a new key? Begin a new register, and keep the old one with its public key.
- A power cut takes no try that was answered. Half a line goes away when the bench starts again, and the program shows it: a disk that lost the end of a whole line leaves the same thing, and that try is to be done again.
- A year of 1,900 tries a day is some 40 MB in 250 pages, and a signature is 5,777 bytes. `part` reads them all: nothing is indexed.

## Send down the most useful first, while the satellite is in sight

![A small satellite is in sight for nine minutes and sends its alarm first; who listens with an antenna reads nothing.](satellite-pass/cover.svg)

**The situation.** A university has a satellite of four kilos. It passes over its station four times a day, nine minutes each time, and the radio carries 60 KB when all goes well. On board there are 400 KB: two lines that say that a wheel is too hot, the measures of the night, and a photo of the coast that the students wait for. Sent in the order in which they were written, the two lines come on Thursday. One frame in twenty is lost, and anybody with an antenna of 200 euros hears the others, records them, and can send some of their own.

**How it works.** Each file has a worth, that you give it, and may need another one: the tiles of a photo mean nothing without its index. Before a pass, the satellite takes the files that are worth the most for the room that they take, each with those that it needs, then fills what is left with the start of the next one. Each frame says which file and which part it is, so one that is lost spoils no other. After the pass the ground sends one or two frames up: the parts that it lacks. They come first the next time, and what the ground has whole is not sent again.

**In thirty years**: still closed, unless the key is found. Each frame is encrypted and sealed with ChaCha20-Poly1305, whose key has 256 bits and was written at both ends before the launch: nothing was agreed on over the air that a quantum computer would undo. Whoever takes the key from the station, one day, reads all that they had recorded: keep it as you keep the key of the station itself.

![The satellite sends the most useful files first, in sealed frames; the ground says which ones were lost, and they come again; whoever listens reads nothing.](satellite-pass/drawing.svg)

### Try it

By itself, the program plays the passes of a small satellite over a radio that loses frames. Somebody in a field changes a frame, makes one up, gives again all that they recorded, and says the old answer of the ground to the satellite:

```sh
satellite-pass
```

```text
pass 1, 60 frames: alarms.txt 1, power.csv 14, coast.index 1, coast-6.tile 6, coast-5.tile 6, coast-7.tile 6, coast-4.tile 6, coast-8.tile 6, coast-3.tile 6, coast-9.tile 6, coast-2.tile 2
  the ground: 3 frames lost, 7 files whole, 4 to go on with, 2 false frames out of 2 refused
pass 2, 31 frames: power.csv 1, coast-6.tile 1, coast-9.tile 1, coast-2.tile 4, coast-10.tile 6, coast-1.tile 6, coast-11.tile 6, coast-12.tile 6
  the ground: 5 frames lost, 5 files whole, 3 to go on with, 59 false frames out of 59 refused
  the answer of the last pass, said again: it comes too late, or it came already
pass 3, 5 frames: coast-6.tile 1, coast-1.tile 1, coast-12.tile 3
  the ground: 1 frame lost, 2 files whole, 1 to go on with, 85 false frames out of 85 refused
  the answer of the last pass, said again: it comes too late, or it came already
pass 4, 1 frame: coast-1.tile 1
  the ground: 0 frames lost, 1 file whole, 0 to go on with, 89 false frames out of 89 refused
  the answer of the last pass, said again: it comes too late, or it came already
15 files on the ground as they were on board
whoever listened has 88 frames, and reads 0
```

Now by hand, with [seven files](satellite-pass/sample/list.csv). The key is made before the launch, and copied on board. Then comes a pass that carries twenty frames:

```sh
satellite-pass new-key station.key
cp station.key aboard.key
cp -r trades/satellite-pass/sample aboard
satellite-pass send aboard.key aboard 20 radio
```

```text
station.key: a copy on board, and this one stays at the station
alarms.txt: 1 frame
power.csv: 10 frames
coast.index: 1 frame
coast-2.pgm: 6 frames
coast-3.pgm: 2 frames
3 files for another pass
```

The radio loses the frames 6 to 8, that is 669 bytes out of the file, and the ground says what it has:

```sh
{ head -c 1115 radio; tail -c +1785 radio; } > heard
satellite-pass hear station.key ground heard to-send-up
```

```text
coast-2.pgm: whole
coast.index: whole
alarms.txt: whole
2 files to go on with, 0 frames refused
```

The answer goes up, and the next pass begins with what was lost:

```sh
satellite-pass answer aboard.key aboard to-send-up
satellite-pass send aboard.key aboard 40 radio
satellite-pass hear station.key ground radio to-send-up
```

This time nothing is lost, and every file is on the ground:

```text
the next pass goes on from there
power.csv: 3 frames
coast-3.pgm: 4 frames
coast-1.pgm: 6 frames
coast-4.pgm: 6 frames
0 files for another pass
coast-1.pgm: whole
coast-3.pgm: whole
coast-4.pgm: whole
power.csv: whole
0 files to go on with, 0 frames refused
```

Somebody who recorded the answer says it again:

```sh
satellite-pass answer aboard.key aboard to-send-up
satellite-pass answer aboard.key aboard to-send-up
```

The first one passes, and the second is refused:

```text
the next pass goes on from there
to-send-up: it comes too late, or it came already
```

### In your project

**In one command:** [`cookbook add satellite-pass`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** One puts things that need one another in the best order, the next ones compress, name and seal:

```sh
cargo add bitcoin2050-mempool-cluster bitcoin2050-zstd bitcoin2050-primitives getrandom
cargo add chacha20poly1305 --no-default-features --features alloc,zeroize
cargo add zeroize --no-default-features --features alloc
```

**2. Copy these files in your folder `src`**: [segments.rs](satellite-pass/segments.rs), that both ends have, [aboard.rs](satellite-pass/aboard.rs) for the satellite and [ground.rs](satellite-pass/ground.rs) for the station. They use [sealed.rs](../small-devices/shared/sealed.rs) and [key_files.rs](../zstd/shared/key_files.rs), that seal and keep the keys, [order.rs](../mempool-cluster/shared/order.rs) and [list.rs](../mempool-cluster/shared/list.rs), that choose, and [new_file.rs](../zstd/shared/new_file.rs), that writes a file whole or not at all. They need [held_file.rs](../zstd/shared/held_file.rs) too. The one on board starts so:

```rust
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::key_files::KeptLine;
use crate::list::List;
use crate::new_file::NewFile;
use crate::order::{Group, Thing, best_order, those_that_fit};
use crate::sealed::{Direction, Kept, Opener, Refusal, Sealer, number_of};
use crate::segments::{FRAMES_PER_KEY, Runs, Segment, Tag, parts_in, read_answer};
```

This is what goes down during a pass:

```rust
/// The frames of a pass that carries `room` of them. A file comes after those that it needs, or once the ground has them; what is cut by the end
/// of the pass goes on during the next one.
pub fn pass(&mut self, room: usize) -> Result<Pass, Box<dyn Error>> {
    let (list, wrong_lines) = List::read_unwatched(&self.folder.join(LIST))?;
    self.troubles.extend(wrong_lines);
    let known = self.said.len();
    let (candidates, mut things) = self.candidates(&list);
    if self.said.len() < known {
        let written = write_said(&self.folder.join(SAID), &self.said);
        self.troubles.extend(written.err().map(|error| error.to_string()));
    }
    let groups = self.order_of(&candidates, &mut things)?;
    let mut pass = Pass { waiting: candidates.len(), ..Pass::default() };
    for (place, frames) in shares(&things, &groups, room)? {
        let Candidate { name, segment, missing } = &candidates[place];
        for part in &missing[..frames] {
            pass.frames.push(self.sealer.seal(&segment.frame(*part))?);
        }
        pass.waiting -= usize::from(frames == missing.len());
        pass.files.push((name.clone(), frames));
    }
    pass.troubles = std::mem::take(&mut self.troubles);
    Ok(pass)
}
```

And this is how it hears the ground. An answer that somebody held back, and lets go later, is refused:

```rust
/// Takes what the ground says after a pass. Only the ground can say it, and each answer counts once: somebody who says "I have it all" in its place would
/// make the satellite forget its photos.
pub fn hear(&mut self, answer: &[u8]) -> Result<(), Box<dyn Error>> {
    // Somebody may hold an answer back, and let it go after a newer one: it says what was true yesterday.
    if number_of(answer)? < self.opener.next_number() {
        return Err(Refusal::TooLate.into());
    }
    let lacks = read_answer(&self.opener.open(answer)?).ok_or(Refusal::Unwanted)?;
    self.said.extend(lacks.into_iter().map(|lack| (lack.tag, lack.missing)));
    // In this order: cut between the two, the same answer is taken again, and says the same.
    write_said(&self.folder.join(SAID), &self.said)?;
    Ok(self.kept.write(self.opener.saved())?)
}
```

At the top of your `main.rs`:

```rust,ignore
extern crate alloc;

mod aboard;
mod ground;
mod held_file;
mod key_files;
mod list;
mod new_file;
mod order;
mod sealed;
mod segments;

use std::fs;
use std::path::Path;

use aboard::Satellite;
use ground::Ground;
```

**3. Call it.** On board, before the pass, with the number of frames that it carries. The folder `aboard` holds your files and `list.csv`, that says what each one is worth:

```text
file,worth,bytes,needs
alarms.txt,1000,75,
power.csv,300,7116,
coast.index,1,53,
coast-1.pgm,50,3598,coast.index
```

A file that is worth more goes down first, and one that needs another never before it. `bytes` is there for you to read, and may stay empty: the satellite counts the frames by itself. A name has letters without accents, digits, `-`, `_` and `.`.

```rust,ignore
let mut satellite = Satellite::open(Path::new("aboard.key"), Path::new("aboard"))?;
let pass = satellite.pass(20)?;
fs::write("radio", pass.frames.concat())?; // your radio sends these frames, one after the other
```

On the ground, with what your radio heard. The files arrive in `ground/files`:

```rust,ignore
let mut ground = Ground::open(Path::new("station.key"), Path::new("ground"))?;
let heard = ground.hear(&fs::read("radio")?)?;
```

`heard.answers` goes up, a frame each, and the satellite hears them:

```rust,ignore
for answer in &heard.answers {
    satellite.hear(answer)?;
}
```

[main.rs](satellite-pass/main.rs) does all of it with files.

### Good to know

- **A frame has 223 bytes**, what a CCSDS radio with its error correction carries. Finding where a frame starts in the noise, and correcting its bits, is the work of the radio: give it `FRAME_BYTES` for its own size.
- **The worth is yours to give**, and it is worth the time: 1,000 for an alarm, 1 for an index that serves its tiles alone. A file worth 0 goes down for another that needs it, and never for itself.
- **Nothing on board stops the radio.** A file of the list that is gone, one that is too large, a line that is written wrong, two files that wait for one another, or notes that a disk has changed are told with the pass, and the other files go down. The list itself must be there.
- A file that changes between two passes begins again: the halves of two versions are never put together. Give a log a new file each day.
- An answer that is lost costs room, and nothing else: the satellite sends the same files again, and the ground keeps what it has.
- Whoever listens sees how many frames go by, and when. They are all as long, whatever they hold.
- **An old copy of a line is refused.** Both ends count the frames that they said and heard, in `~/.local/state/line-counts` of the account, or in the folder that `XDG_STATE_HOME` names, apart from the keys (on Windows, in a folder of `%PROGRAMDATA%` that has your name and is closed to the others). Put the backup of last night back at the station, `station.key` and the two files beside it, and it answers `this is an old copy of the line`: save that folder with the station, and put both back together.
- **One key for each satellite**, so that one that is stolen opens the others for nobody. To change a key in orbit takes an order that people sign: see [release-gate](../script/README.md#let-two-people-out-of-three-decide).
- `aboard.rs` is written for a computer with files, as many small satellites have. A controller without a system takes `sealed.rs` and `segments.rs`, and keeps its keys in flash, as [drone-telemetry](../small-devices/README.md#fly-more-drones-on-one-radio) does.

## Say who had an exhibit, two years later

![Two people sign each time a seized telephone changes hands, so that two years later the court knows who had it.](custody-log/cover.svg)

**The situation.** A telephone is seized on the second of March. An officer copies its memory, hands it to the laboratory in the evening, an analyst opens the bag in April, and a second one has it when the hearing comes, two years later. The defence asks two things: who had it all that time, and is it still the same content? A sheet of paper with initials does not answer. A table on a server answers only as long as everybody believes the person who runs the server.

**How it works.** Each act is one line: taken, handed, opened, returned. Two people sign it, each with a key of their own: the one who gives and the one who receives, or the one who opens the bag and the one who watches. The line also holds the SHA-256 of everything written before it. When somebody looks inside, the SHA-256 of what they saw is in the act. After each act the program gives 64 characters, the seal, to write in the minutes: whoever has them, and the public keys, checks the whole story without the laboratory.

**In thirty years**: still shows a change, and still proves who signed. The acts hold one another by SHA-256, the signatures (SHRINCS, a draft: BIP 363) rest on it too; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. The hour is that of the computer that wrote the act, in universal time: nobody else vouches for it.

![Two people sign each act, each act holds those before it, and the court checks them all with 64 characters.](custody-log/drawing.svg)

### Try it

Without anything after its name, the program plays the two years, then somebody who has the log in their hands and wants another story:

```sh
custody-log
```

```text
2027-03-02 09:14  phone-17 taken by ana, ben saw it
2027-03-02 17:40  phone-17 handed by ana to chloe
2027-04-11 10:02  phone-17 opened by chloe, david saw it: the same content as on the first day
2029-02-19 08:30  phone-17 handed by chloe to david
phone-17 is with david
4 acts, each signed by two people, up to that of your seal

somebody writes ben in place of chloe:       act 2: ana did not sign this
they take the opening away:                  act 3: chloe did not sign this
they cut the last act:                       the act of your seal is not here: the end was cut, or this is another log
they write it all again with keys of theirs: act 1: ana did not sign this
david opens it alone:                        an act takes two people, and david is alone
ana gives what she no longer has:            phone-17 is with david, not with ana
david dates an act of last year:             it is dated before the last act: put the clock right first
```

Then for real. Ana and Ben make their keys, and the public ones go in one folder. Ana takes the telephone, and Ben sees it: the file is the copy of its memory. In the evening she hands it to him:

```sh
mkdir -p people
custody-log new-keys ana && cp ana.public people
custody-log new-keys ben && cp ben.public people
custody-log taken log people phone-17 trades/custody-log/sample/phone-17.bin ana.secret ben.secret
custody-log seal log people > minutes.txt
custody-log handed log people phone-17 ana.secret ben.secret
custody-log check log people minutes.txt
```

```text
ana.secret: keep it for yourself
ana.public: give it to those who verify
ben.secret: keep it for yourself
ben.public: give it to those who verify
phone-17 taken by ana, ben saw it
phone-17 handed by ana to ben
…
phone-17 is with ben
2 acts, each signed by two people, 1 of them since your seal
```

`minutes.txt` has the 64 characters: type them in its place, as they are on the paper, and the answer is the same. Hand the telephone over once more with the same words, and the program answers `phone-17 is with ben, not with ana`.

### In your project

**In one command:** [`cookbook add custody-log`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives
cargo add getrandom
```

On Windows, `cargo add --target 'cfg(windows)' winapi-util` too.

**2. Copy six files in your folder `src`**: [custody.rs](custody-log/custody.rs), [clock.rs](shared/clock.rs), and three of the page [shrincs](../shrincs/README.md): [files.rs](../shrincs/shared/files.rs), [keys.rs](../shrincs/shared/keys.rs) and [journal.rs](../shrincs/signed-journal/journal.rs), that writes the lines. They need [held_file.rs](../zstd/shared/held_file.rs) too. This is what an act has to pass, whoever signs it:

```rust
let exhibit = &act.exhibit;
match (act.kind, self.exhibits.get(exhibit)) {
    (Kind::Taken, None) => Ok(()),
    (Kind::Taken, Some(_)) => Err(format!("{exhibit} was taken already")),
    (_, None) => Err(format!("{exhibit} was never taken")),
    (_, Some(Exhibit { holder: None, .. })) => Err(format!("{exhibit} was returned")),
    (_, Some(Exhibit { holder: Some(holder), .. })) if *holder != act.holder => {
        Err(format!("{exhibit} is with {holder}, not with {}", act.holder))
    }
    _ => Ok(()),
}
```

And this is what both sign. The place in the log is part of it, so an act is good where it was signed, and nowhere else:

```rust
fn what_is_signed(before: &Digest, act: &Act) -> Vec<u8> {
    [before.as_slice(), act.text().as_bytes()].concat()
}
```

At the top of your `main.rs`:

```rust,ignore
mod clock;
mod custody;
mod files;
mod held_file;
mod journal;
mod keys;

use std::path::Path;

use clock::now_seconds;
use custody::{Act, Kind, Log, People};
use keys::{read_secret_key, structure_of_keys};
```

**3. Call it.** `Log::open` checks everything that is there and keeps the other programs waiting; `add` signs, writes, and comes back once the act is on the disk. Here Ana hands an exhibit to Ben, and both sign, as in [main.rs](custody-log/main.rs):

```rust,ignore
let structure = structure_of_keys()?;
let (ana, ben) = (
    read_secret_key(Path::new("ana.secret"), structure)?,
    read_secret_key(Path::new("ben.secret"), structure)?,
);
let mut log = Log::open(Path::new("custody.log"), People::in_folder(Path::new("people"))?)?;
let act = Act {
    kind: Kind::Handed,
    exhibit: "phone-12".to_owned(),
    time_seconds: now_seconds()?, // once the log is yours: another act may have been written while this one waited
    holder: "ana".to_owned(),
    other: "ben".to_owned(),
    content: None,
};
log.add(act, &ana, &ben)?;
```

`content` is for an exhibit that somebody opened: `Some(hash_of(Path::new("memory.img"))?.1)`, with `hash_of` of `files.rs`.

**4. Write your own words.** `CONTEXT`, at the top of `custody.rs`, has the name of the laboratory: change it, and a signature made for you is worth nothing in the log of somebody else. A new kind of act, an exhibit that goes to an expert for example, is a line in `KINDS`, one in `accepts` and one in `follow`.

**5. Give the keys.** Everybody makes theirs, `custody-log new-keys ana`, and keeps `ana.secret` on a USB key. `ana.public` goes in the folder of the people, and a copy of that folder goes to the court before the first act: whoever checks uses their own copy.

### Good to know

- **Two people who agree can lie together**, and a log does not see it. It says who to ask, and that neither can say later that they were not there.
- The hour comes from the computer, in universal time: an act of 20:04 in Paris, in winter, says 19:04. An act dated before the last one is refused, and that is all: a clock that is late stays late. For a day that nobody can discuss, have the seal of the evening published, or stamped by somebody that both sides trust.
- Another content is written, not refused: it is what the two people saw. `check` then says `THE CONTENT IS NOT THAT OF THE FIRST DAY`.
- A seal covers what came before it. Without one, a log whose last acts were cut looks whole: this is why `check` asks for it.
- The names and the numbers of the exhibits can be read by whoever has the file, and so can the SHA-256 of the contents. Nothing here is hidden.
- An act takes 23 KB, nearly all of it for the two signatures. Two hundred acts are read and checked in 15 ms in one thread of a 64-bit ARM processor.
- A key was lost, or stolen? Take the public one out of the folder that you write with, and the next act in that name is refused. Keep it in the folder that you check with, or the old acts of that person would be those of a stranger.
- Names have plain letters, digits, `-`, `_` and `.` only: `phone-17` with an invisible letter in it would be another exhibit, and no reader would see it.
- The act of a day is lost with the disk: copy the file each evening. It is a text file, and a copy is as good as the first one.

## Keep what happened on a train, for three parties that do not trust one another

![A train passes a red signal, its recorder signs the day, and six months later a speed that somebody changed is refused.](train-recorder/cover.svg)

**The situation.** On a Wednesday in March, train 407 passes a signal at danger and stops 188 metres further on. Nobody is hurt. Six months later the operator, the owner of the track and the maker of the brakes each ask for the recorder, and each of them suspects the two others: the disk went through three workshops. A file of events proves nothing by then. If one day of it is unreadable, the whole file is in doubt.

**How it works.** The recorder writes each event as it comes, and an emergency is on the disk before the program goes on. In the evening, what came since the last one becomes a page: the name of the train, the number of the page, the seal of the page before, the events, a signature. The seal, 64 characters, goes to somebody else the same evening. An inquiry reads all the pages with the public key of the train. It names each page that it cannot believe, and still reads the others.

**In thirty years**: a page still proves which train wrote it, and a change still shows. The pages hold one another by SHA-256, and their signatures (SHRINCS, a draft: BIP 363) rest on it too: as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. Nothing here is encrypted: whoever has the disk reads the events.

![Each evening closes a signed page that holds the seal of the page before; an inquiry names the page that is damaged and reads the others.](train-recorder/drawing.svg)

### Try it

Without anything after its name, the program plays five days, the inquiry, then what somebody could try with the disk in their hands:

```sh
train-recorder
```

```text
the inquiry, six months later:
    5 good pages read, 19 events, 2 of them urgent
what happened on Wednesday around 14:32:
    2027-03-03 14:31:30 ordinary signal 214 seen at caution, 92 km/h
    2027-03-03 14:32:07 EMERGENCY signal 214 passed at danger, 61 km/h
    2027-03-03 14:32:08 EMERGENCY emergency brake, by the system
    2027-03-03 14:32:26 ordinary standstill, 188 m after signal 214

somebody makes 31 km/h of 61:
    4 good pages read, 12 events, 0 of them urgent
    page 3: it was changed, or was not signed by this key
they take Wednesday away:
    4 good pages read, 12 events, 0 of them urgent
    page 3: it is missing
they bring the disk of Tuesday evening:
    2 good pages read, 6 events, 0 of them urgent
    the page of the seal that you kept is not here: the end was cut, or this is an old copy
they put a quiet day of train-408 there:
    4 good pages read, 12 events, 0 of them urgent
    page 3: it is of train-408, not of train-407
```

Then for real, on a tram. The recorder has the secret key, everybody else the public one:

```sh
train-recorder new-keys tram-9
train-recorder note tram-9.pages tram-9 ordinary "in service, driver 5521"
train-recorder note tram-9.pages tram-9 emergency "doors forced, stop Mill Road"
train-recorder close tram-9.pages tram-9.secret > seal-of-today.txt
train-recorder inquire tram-9.pages tram-9.public seal-of-today.txt
```

```text
tram-9.secret: keep it for yourself
tram-9.public: give it to those who verify
noted: in service, driver 5521
noted: doors forced, stop Mill Road
1 good page read, 2 events, 1 of them urgent
```

The day is in `tram-9.pages/000001.page`: a text that any program opens, then the signature. When a page is bad, `inquire` names it and ends with the exit code 1.

### In your project

**In one command:** [`cookbook add train-recorder`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives
cargo add getrandom
```

**2. Copy eight files in your folder `src`**: [recorder.rs](train-recorder/recorder.rs), [day_book.rs](shared/day_book.rs), [whole_lines.rs](shared/whole_lines.rs), [signed_pages.rs](shared/signed_pages.rs), [clock.rs](shared/clock.rs), two of the page [shrincs](../shrincs/README.md), [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs), and [held_file.rs](../zstd/shared/held_file.rs), that they need. This is how an event is written, and [main.rs](train-recorder/main.rs) calls it for each `note`:

```rust
pub fn note(&mut self, time_seconds: u64, kind: Kind, text: &str) -> Result<(), String> {
    let text = on_one_line(text).filter(|text| text.len() <= MOST_TEXT_BYTES);
    let text =
        text.ok_or_else(|| format!("an event is one line of {MOST_TEXT_BYTES} bytes at most"))?;
    let time = written_to_the_second(time_seconds);
    match kind {
        Kind::Emergency => self.book.add_and_keep(&format!("{time} {EMERGENCY} {text}"))?,
        Kind::Ordinary => self.book.add(&format!("{time} {ORDINARY} {text}"))?,
    }
    self.waits_since_seconds.get_or_insert(time_seconds);
    self.since_sync = if kind == Kind::Emergency { 0 } else { self.since_sync + 1 };
    if self.since_sync == EVENTS_PER_SYNC {
        self.book.keep()?;
        self.since_sync = 0;
    }
    Ok(())
}
```

And this is what an inquiry does with a page that it cannot believe: it says so, and goes on.

```rust
each_page(folder, train, public_key, |number, page| match page {
    Ok(page) => {
        let events = String::from_utf8_lossy(&page.body);
        finding.good_pages += 1;
        finding.events += events.lines().count() as u64;
        let urgent = events.lines().filter(|event| is_emergency(event));
        finding.emergencies += urgent.count() as u64;
        kept_is_here |= kept == Some(&page.seal);
    }
    Err(why) => finding.faults.push(format!("page {number}: {why}")),
})?;
```

At the top of your `main.rs`:

```rust,ignore
mod clock;
mod day_book;
mod files;
mod held_file;
mod keys;
mod recorder;
mod signed_pages;
mod whole_lines;

use std::path::Path;

use clock::now_seconds;
use recorder::{Kind, Recorder, around, inquire};
```

**3. Call it.** On board, the recorder is opened once and kept. It holds the folder: a second recorder there is refused. In [demonstration.rs](train-recorder/demonstration.rs), a day is this:

```rust
for (after, kind, text) in events_of(day) {
    recorder.note(morning + after, kind, text)?;
}
seals.extend(recorder.close_day(&workshop.key)?);
```

From your program, for each thing that happens, now. An evening went by without `close_day`? The event is written all the same, and `late_close` says since when the others wait. Show it to the driver, or send it to the depot:

```rust,ignore
let mut recorder = Recorder::open(Path::new("train-407.pages"), "train-407")?;
let now = now_seconds()?;
recorder.note(now, Kind::Emergency, "doors forced, stop Mill Road")?;
if let Some(late) = recorder.late_close(now) {
    eprintln!("{late}");
}
```

**4. Send the seal away, each evening.** By the radio of the train, in a mail, on the sheet that the driver signs. It is what shows that the end was cut, or that somebody brings the disk of last week: without it, the first pages of a recorder are all good, and nothing says that others came after them.

**5. Write your own name.** `CONTEXT`, at the top of `signed_pages.rs`, says whose pages these are. Change it, and a page signed for you is worth nothing in the binder of somebody else.

### Good to know

- **Whoever has the secret key can write another past**, from any page to the last one: the seal of that evening, in the hands of somebody else, is then no longer in the binder. Keep the key in the recorder alone, and give each train its own.
- The key of another train closes nothing here: `it is of train-407, not of train-408`. A new key for this one begins a new folder, and the old one stays with its public key.
- `close` said twice closes nothing the second time: it gives the seal of the last page again, says `nothing happened since page 1`, and ends with 1.
- An emergency is on the disk before `note` comes back. The ordinary events are put there a hundred at a time: a power cut may take the last ones.
- The hour is that of the recorder, in universal time.
- **No event is refused because a page was not closed.** A page holds what came since the closing before it: an event at five past ten, once the evening is closed, begins the next page, and a page may hold two days or three. `around` finds a moment in whatever page it is.
- After a day and a half without a closing, or from half a page on, `train-recorder note` says so under each event: `no page was closed since 2027-03-01 05:40, and nothing signs these 5120 bytes of events: close it now`. Until then, whoever has the disk can change these events, and nobody sees it.
- The last page is damaged? The recorder goes on with the next one, and does not fall silent: the inquiry names the bad page. Bring the good one back from a copy: the next one still follows it.
- Two events of one second stay in the order in which they were written.
- What a driver writes may be anything, and stays one line: an end of line in it is refused, or it could look like another event. A tab, or another letter that no screen shows, is written `\x09`.
- A page holds 63 MB of events. When there are more, the recorder goes on writing, and the closing makes as many pages as it needs. The seal that it gives is that of the last one, and stands for all of them.
- The recorder reads its last page when it opens, not the whole year.

## Know who is right when a pallet is refused

![A truck signs its temperatures on the way, so that at the dock both sides read how long the fish was too warm.](cold-chain/cover.svg)

**The situation.** A truck brings twelve pallets of frozen fish, and there is no network on half of the road. At the dock the client puts a hand on the third pallet and refuses it: it has thawed. The driver swears that the door stayed closed. The carrier sends a graph the next day, made by the carrier. The contract says "never above -15 for more than twenty minutes", and nobody at the dock can say whether that was so.

**How it works.** A box in the truck reads each probe once a minute and signs a page for each hour, that holds the seal of the hour before. At the delivery it gives 64 characters, and the client keeps them with the paper of the goods. From then on, the carrier can no longer write the journey again: the pages must lead to that seal. The verdict is a sentence that both sides get from the same pages: which probe, how long, how warm.

**In thirty years**: a page still proves which truck signed it, and an hour that was changed or taken away still shows. This rests on SHA-256 alone, the signatures (SHRINCS, a draft: BIP 363) too; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. The temperatures are not hidden: whoever has the pages reads them.

![A truck signs its temperatures hour by hour; the client keeps a seal with the goods, and both read the same verdict.](cold-chain/drawing.svg)

### Try it

Without anything after its name, the program plays a door that was left open, then what the driver and the carrier could try:

```sh
cold-chain
```

```text
the client refuses a pallet:
    2400 measures, from 2027-06-12 06:00 to 2027-06-12 15:59
    probe-3: above -15.00 for 42 minutes, from 2027-06-12 11:41, up to -9.16
another journey, with the door closed:
    2400 measures, from 2027-06-12 06:00 to 2027-06-12 15:59
    never above -15.00 for more than 20 minutes: the cold was kept

the driver takes the two hours away:
    1920 measures, from 2027-06-12 06:00 to 2027-06-12 15:59
    probe-1: no measure for 121 minutes, from 2027-06-12 10:59
    probe-2: no measure for 121 minutes, from 2027-06-12 10:59
    probe-3: no measure for 121 minutes, from 2027-06-12 10:59
    probe-4: no measure for 121 minutes, from 2027-06-12 10:59
    page 6: it is missing
    page 7: it is missing
the carrier signs it all again, with a closed door:
    2400 measures, from 2027-06-12 06:00 to 2027-06-12 15:59
    the seal of the delivery is not here: these pages were written again, or cut
the driver puts the clock back, and records again:
    a measure of 2027-06-12 11:41 comes after that of 2027-06-12 15:59, already signed
the cable of a probe is cut:
    -127.00: no truck is at this temperature, look at the probe
    "": a temperature is written -18.42
```

Then for real, with the milk of a van, a measure every five minutes from eight to ten. The rule is 4 degrees and thirty minutes:

```sh
cold-chain new-keys van-3
cold-chain record van-3.pages van-3.secret trades/cold-chain/sample/morning.csv
cold-chain deliver van-3.pages van-3.public > with-the-goods.txt
cold-chain judge van-3.pages van-3.public 4 30 with-the-goods.txt
```

```text
van-3.secret: keep it for yourself
van-3.public: give it to those who verify
24 measures in 2 signed pages
24 measures, from 2027-06-12 08:00 to 2027-06-12 09:55
never above 4.00 for more than 30 minutes: the cold was kept
```

Judge the same journey with a rule of fifteen minutes, `cold-chain judge van-3.pages van-3.public 4 15 with-the-goods.txt`: the answer is `probe-1: above 4.00 for 25 minutes, from 2027-06-12 08:50, up to 7.30`, and the exit code 1.

### In your project

**In one command:** [`cookbook add cold-chain`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives
cargo add getrandom
```

**2. Copy six files in your folder `src`**: [cold.rs](cold-chain/cold.rs), [signed_pages.rs](shared/signed_pages.rs), [clock.rs](shared/clock.rs), and two of the page [shrincs](../shrincs/README.md), [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs). They need [held_file.rs](../zstd/shared/held_file.rs) too. This signs the hours, and refuses to go back in time:

```rust
pub fn record(&mut self, measures: &[Measure], key: &SecretKey) -> Result<usize, String> {
    let mut measures: Vec<&Measure> = measures.iter().collect();
    measures.sort_by_key(|measure| measure.time_seconds);
    let first = measures.first().map(|measure| measure.time_seconds);
    if let Some((first, last)) =
        first.zip(self.last_seconds).filter(|(first, last)| first <= last)
    {
        let [first, last] = [first, last].map(written);
        return Err(format!("a measure of {first} comes after that of {last}, already signed"));
    }
    let mut pages = 0;
    for hour in measures.chunk_by(|one, next| one.hour() == next.hour()) {
        let body: String = hour.iter().map(|measure| measure.line()).collect();
        self.binder.add(body.as_bytes(), key)?;
        self.last_seconds = hour.last().map(|measure| measure.time_seconds);
        pages += 1;
    }
    Ok(pages)
}
```

At the top of your `main.rs`:

```rust,ignore
mod clock;
mod cold;
mod files;
mod held_file;
mod keys;
mod signed_pages;

use std::path::Path;

use clock::seconds_of;
use cold::{Celsius, Logger, Measure, Rule, judge};
use keys::{read_public_key, read_secret_key, structure_of_keys};
use signed_pages::{last_number, read_page};
```

**3. Call it** in the box, at each full hour, with what the probes said:

```rust,ignore
let key = read_secret_key(Path::new("van-3.secret"), structure_of_keys()?)?;
let mut logger = Logger::open(Path::new("journey"), "van-3", &key.public_key().to_bytes())?;
let measures = [
    Measure { time_seconds: seconds_of("2027-06-12 08:00")?, probe: "probe-1".to_owned(), celsius: Celsius::read("-18.4")? },
    Measure { time_seconds: seconds_of("2027-06-12 08:01")?, probe: "probe-1".to_owned(), celsius: Celsius::read("-18.6")? },
];
let pages = logger.record(&measures, &key)?;
```

The seal of the last page goes to the client with the goods. They judge with it, with the public key of the truck, and with what you agreed on:

```rust,ignore
let folder = Path::new("journey");
let truck = read_public_key(Path::new("van-3.public"))?;
let seal = read_page(folder, last_number(folder)?, "van-3", &truck)?.seal;

let rule = Rule { limit: Celsius::read("-15")?, minutes: 20 };
let verdict = judge(folder, "van-3", &truck, rule, &seal)?;
let was_kept = verdict.too_warm.is_empty() && verdict.silent.is_empty() && verdict.faults.is_empty();
```

[main.rs](cold-chain/main.rs) does the same, reads the measures from a file, and says the verdict in words.

**4. Read your probes.** Give `Celsius::read` the text that the probe sent, and nothing else. A probe whose cable is cut says -127, one that has just started says 85, and an empty answer is no zero: each is refused, with the reason. Write no measure then, and the verdict says for how long there was none.

**5. Write the rule in the contract**, a limit and a number of minutes, and give the client `van-3.public` on the day of the contract, not on the day of the quarrel. The seal goes on the paper of the goods, or in the message that says that they have arrived.

**6. Bring the pages to the office** when the truck is in the yard: they are files, and [send-file](../private-line/README.md) takes them over an encrypted call.

### Good to know

- **A file whose last line has no end is refused**, and nothing of it is kept: the box may still be writing it, or a copy was cut, and `-1` in the place of `-18.42` would pass for the true number. An editor left the end out? Add an empty line.
- **The seal is what ties the hands of the carrier.** The key is in their truck: without a seal in the hands of the client, they could sign another journey the next day.
- The program says what the probes said. A probe left in a bucket of ice says that all is well: put two of them, and one beside the door.
- The warm time goes on through an hour, midnight and a silence, until the first measure that is cold again.
- A probe that says nothing for more than five minutes is in the verdict, even when nothing was too warm: nobody knows what happened meanwhile. It must speak from the first measure of the journey to the last one: a probe that was unplugged on the way, and never spoke again, is there too. One that never spoke at all has no name here: count the probes when the truck leaves.
- A page that is damaged is named, and the others are read. The box itself goes on after one.
- The clock of the box may be wrong, and the pages do not know it. It never goes back: a measure older than the last signed one is refused.
- The power went while `record` was signing a file of several hours? Give it the same file again: `12 measures signed before, 12 measures in 1 signed page`. Only those that are signed already, line for line, are passed over.
- What is signed after the delivery is not read: the return of the truck, empty and warm, is no business of this client.
- 2,400 measures, ten hours of four probes, take 77 KB in clear, and 58 KB more for the ten signatures.

## Give a medicine that two doctors agreed on, once, and prove it in twenty years

![An order for morphine needs two doctors and leaves the pharmacy once, even when somebody asks again or the disk is damaged.](ward-orders/cover.svg)

**The situation.** It is 23:40 in a hospital. A patient needs morphine, and the rule asks for two doctors out of the three on call. One is at the bed, the other at home. The pharmacy of the ward is in a basement where the network comes and goes. Last year somebody wrote a 0 after a 14, and 140 tablets left. And if a family asks in 2047 what was given that night, someone will have to answer.

**How it works.** The order is a short text. Each doctor reads it on their own screen and signs it, when they can: nobody waits for the other. The slip, with its two signatures, has 710 letters, and goes by mail, by phone or as a printed square code. It names the one pharmacy that may deliver it, so two of them need no network to ask each other. The pharmacy checks the slip, writes the number down, then gives the medicine. In the evening it signs the page of the day with a key that no computer of tomorrow forges.

**In thirty years**: what the pharmacy delivered can still be proved, by its own signature (SHRINCS, a draft: BIP 363), which rests on SHA-256 alone. The signatures of the doctors (Schnorr on P-521) are short enough to print, and a quantum computer would forge them: they are good for the hours of the order. The order is not hidden: whoever has the slip reads the name of the medicine.

![Two doctors sign one order, each alone; the pharmacy gives the medicine once, and signs each evening what it gave.](ward-orders/drawing.svg)

### Try it

Without anything after its name, the program plays that night, those who want more morphine, and twenty years:

```sh
ward-orders
```

```text
ana signs alone:                           2 doctors must sign it, and 1 did
the slip says 140 tablets:                 ana did not sign this order as it is written here
the end of a line moves:                   a line after the order is no signature
ana and ben have signed:                   GIVEN, signed by ana and ben
the same slip, an hour later:              order 2027-0312-07 was delivered already, on 2027-03-12 23:40
the same slip, at pharmacy-c:              it is for pharmacy-b, and this is pharmacy-c
another order, the next evening:           it was good until 2027-03-13 08:00

twenty years later, was it given?          delivered on 2027-03-12 23:40, page 1
somebody forges the two doctors in 2047:   signed by ana and ben, as far as P-521 can tell
and the register of the pharmacy?          pharmacy-b never delivered this: it is in no signed page
```

Then for real. Ana and Ben make their keys, and the pharmacy has their public ones in a folder:

```sh
mkdir -p doctors
ward-orders new-doctor dr-ana && cp dr-ana.public doctors
ward-orders new-doctor dr-ben && cp dr-ben.public doctors
ward-orders new-pharmacy ward-b
ward-orders write order-7 7 ward-b 4471 12 "morphine 10 mg, 14 tablets"
ward-orders sign order-7 dr-ana.secret
ward-orders sign order-7 dr-ben.secret
ward-orders deliver order-7 doctors register-b ward-b.public
```

```text
dr-ana.secret: for dr-ana alone
dr-ana.public: for the folder of the doctors
dr-ben.secret: for dr-ben alone
dr-ben.public: for the folder of the doctors
ward-b.secret: for the safe of the pharmacy
ward-b.public: for everybody
order-7: order 7, to sign by two doctors
dr-ana signs order 7: morphine 10 mg, 14 tablets, for patient 4471
dr-ben signs order 7: morphine 10 mg, 14 tablets, for patient 4471
give morphine 10 mg, 14 tablets: signed by dr-ana and dr-ben
```

Deliver it again, and the answer is `order 7 was delivered already`, with the hour. In the evening, `ward-orders close register-b ward-b.secret` signs the page of the day. In twenty years, `ward-orders find order-7 register-b ward-b.public` says in which page it is.

### In your project

**In one command:** [`cookbook add ward-orders`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-p521-schnorr
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives
cargo add getrandom
```

**2. Copy eleven files in your folder `src`**: [orders.rs](ward-orders/orders.rs) and [pharmacy.rs](ward-orders/pharmacy.rs); [day_book.rs](shared/day_book.rs), [whole_lines.rs](shared/whole_lines.rs), [signed_pages.rs](shared/signed_pages.rs) and [clock.rs](shared/clock.rs); three of the page [p521-schnorr](../p521-schnorr/README.md), [files.rs](../p521-schnorr/shared/files.rs), [keys.rs](../p521-schnorr/shared/keys.rs) and [signing.rs](../p521-schnorr/shared/signing.rs); and one of the page [shrincs](../shrincs/README.md), [keys.rs](../shrincs/shared/keys.rs), under the name `register_keys.rs`. They need [held_file.rs](../zstd/shared/held_file.rs) too. Two doctors are two keys, and each signature is checked:

```rust
pub fn approve(&self, slip: &Slip) -> Result<Vec<String>, String> {
    let signed = slip.order.text();
    let mut approved: Vec<String> = Vec::new();
    for (name, signature) in &slip.signatures {
        let key =
            self.0.get(name).ok_or_else(|| format!("{name} is no doctor of this list"))?;
        key.verify(signed.as_bytes(), signature)
            .map_err(|_| format!("{name} did not sign this order as it is written here"))?;
        if !approved.contains(name) {
            approved.push(name.clone());
        }
    }
    if approved.len() < NEEDED {
        return Err(format!("{NEEDED} doctors must sign it, and {} did", approved.len()));
    }
    Ok(approved)
}
```

The pharmacy refuses for five reasons, and writes before it gives:

```rust
pub fn deliver(
    &mut self,
    slip: &Slip,
    doctors: &Doctors,
    now_seconds: u64,
) -> Result<Vec<String>, String> {
    let approved = doctors.approve(slip)?;
    let order = &slip.order;
    if order.pharmacy != self.name {
        return Err(format!("it is for {}, and this is {}", order.pharmacy, self.name));
    }
    if now_seconds >= order.until_seconds {
        return Err(format!("it was good until {}", written(order.until_seconds)));
    }
    if let Some(when) = slip.marks().iter().find_map(|mark| self.delivered.get(mark)) {
        return Err(format!("order {} was delivered already, on {when}", order.number));
    }
    let when = written(now_seconds);
    self.book.add_and_keep(&format!("{when} {}", in_one_line(slip)))?;
    self.delivered.insert(order.number.clone(), when);
    Ok(approved)
}
```

At the top of your `main.rs`:

```rust,ignore
mod clock;
mod day_book;
mod files;
mod held_file;
mod keys;
mod orders;
mod pharmacy;
mod register_keys;
mod signed_pages;
mod signing;
mod whole_lines;

use std::path::Path;

use clock::now_seconds;
use files::read_small;
use orders::{Doctors, Slip};
use pharmacy::{Pharmacy, find};

const MOST_SLIP_BYTES: usize = 8_192;
```

**3. Call it.** Keep one `Pharmacy` open in the program of the counter. The name of the pharmacy is that of its key. As in [main.rs](ward-orders/main.rs):

```rust,ignore
let doctors = Doctors::in_folder(Path::new("doctors"))?;
let key = register_keys::read_public_key(Path::new("ward-b.public"))?;
let mut pharmacy = Pharmacy::open(Path::new("register"), "ward-b", &key)?;

let slip = read_slip("order-7")?;
let approved = pharmacy.deliver(&slip, &doctors, now_seconds()?)?;
println!("give {}: signed by {}", slip.order.give, approved.join(" and "));
```

`read_slip` is in [main.rs](ward-orders/main.rs). Later, `find` says where an order is written. One that was delivered today, and that the evening has not signed yet, is an error that says so:

```rust,ignore
let (page, when) = find(Path::new("register"), "ward-b", &key, &slip)?;
println!("delivered on {when}: page {page}, signed");
```

**4. Write the name of your hospital** in `FIRST_LINE`, at the top of `orders.rs`, and in `CONTEXT`, at the top of `signed_pages.rs`: an order of another house is then worth nothing in yours. `NEEDED` says how many doctors must sign.

**5. Close the day each evening**, with the key that is in the safe, and copy the folder of the register to another computer. That copy is what brings a damaged page back. The program of the counter does it, since it holds the register: `ward-orders close` is told `another program writes in it` until that program ends.

```rust,ignore
let structure = register_keys::structure_of_keys()?;
let secret_key = register_keys::read_secret_key(Path::new("ward-b.secret"), structure)?;
pharmacy.close_day(&secret_key)?;
```

### Good to know

- **The program says who signed, not whether the dose is right.** Two doctors who sign without reading have signed.
- The number of an order is what makes it leave once. Take one that never comes back, the date and a count for example. Two orders under one number? The second is refused.
- A doctor leaves the hospital: take their file out of the folder, and their next signature is refused. What was delivered before stays proved, since the pharmacy signed it.
- An order is good for 72 hours at most. The clock of the pharmacy says when it is over: look at it when the network has been away for weeks. The slip and the register write every hour in universal time, so an order that says `until: 2026-12-31 07:10` is good until ten past eight in Paris, in winter: say it to those who read them.
- A page of the register that is damaged stops the deliveries, with its number: an order that already left could be in it. Copy the page back, and go on. It takes a minute at three in the morning: have the copy within reach.
- A page that is gone stops them as well: the orders that it holds would leave a second time. And the key of another pharmacy closes no day here, `it is of ward-b, not of ward-c`: a new key for the same pharmacy begins a new register, whose old one stays beside.
- A line of the register of today that cannot be read stops them too, with its number: find the slip of that order, and write its line again. Until then, nobody knows whether it left. So does the whole file, `today.lines`, when it is gone or empty, on the first day too: bring it back from the copy.
- The slip is refused as soon as one letter has moved, a line cut in two or a letter that nobody sees too: `14 tablets` written with a character that turns the others around would show `41`. The ends of line of Windows, that a mail may put there, change nothing.
- The medicine and the number of the patient can be read on the slip. Send it by a channel that your rules accept, and write a number, never a name.
- In many countries the law asks for a signature that it recognises. This one comes beside it, and does not take its place.

## Send a bill of electricity that nobody has to believe

![The meter signs what it counted, and the customer checks the bill of the month with the key printed on it.](bill-to-check/cover.svg)

**The situation.** A customer receives 80.74 euros for the month of March, and does not believe it. The company answers with a table of quarters of an hour that comes from its own computer. The seal on the meter has a key, and the company has that key too: it could have written the table. The customer has no way to know, and the company has no way to show that it is right.

**How it works.** The key that signs is made in the meter and never leaves it. Once a month the meter signs its two indexes and the quarters of an hour, in 548 bytes. The office adds a price, and that is the bill. The customer has the key that is printed on the meter and the prices of the contract: with them, and without a network, the program says whether the meter counted this, whether the price is that of the contract, and whether the bill begins where the last one ended.

**In thirty years**: still proves what the meter counted. Its signature (SHRINCS, a draft: BIP 363) rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one, which counts for a meter that stays twenty years on a wall. The bill is not hidden: whoever has it reads at what hour the house wakes up.

![The meter signs the month, the office adds a price, and the customer checks both with the key printed on their meter.](bill-to-check/drawing.svg)

### Try it

Without anything after its name, the program plays two houses, and everybody who would like another bill:

```sh
bill-to-check
```

```text
the bill of March, after that of February:
    2027-03: 320 kWh and 76.43 euros, as M-20441 counted and as your contract says
the company adds 200 kWh to the index:
    your meter did not say this: a number was changed, or this is the bill of another one
it moves a quarter of the night to the day:
    your meter did not say this: a number was changed, or this is the bill of another one
it forgets the night price:
    the prices of your contract make 76.43, and this bill says 80.74
it sends the bill of the neighbour:
    your meter did not say this: a number was changed, or this is the bill of another one
it sends March again in April:
    you paid up to the index 19011958, and this bill begins at 18691673
the customer takes 100 Wh out of an evening:
    your meter did not say this: a number was changed, or this is the bill of another one
```

Then for real. The first command is for the factory, the second for the meter, the third for the office, the last for the customer:

```sh
bill-to-check new-meter meter
bill-to-check close meter M-20441 2027-03 18691673 trades/bill-to-check/sample/march.txt march.signed
bill-to-check price march.signed trades/bill-to-check/sample/prices.txt march.bill
bill-to-check check meter/key/key.public trades/bill-to-check/sample/prices.txt march.bill
```

```text
meter: its key never leaves it
to print on it: meter/key/key.public
2027-03: 548 bytes signed, 255 short signatures left
march.bill: 76.43 euros
2027-03: 320 kWh and 76.43 euros, as M-20441 counted and as your contract says
```

`march.bill` is a text: change one figure in it, and check again. With the bill of the month before at the end of the line, the program also says when a month is billed twice, or forgotten.

### In your project

**In one command:** [`cookbook add bill-to-check`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives
cargo add getrandom
```

On Windows, `cargo add --target 'cfg(windows)' winapi-util` too: `key_folder.rs` asks it whether a file is still the same one.

**2. Copy the files in your folder `src`.** At the office and at the customer's: [bill.rs](bill-to-check/bill.rs), [clock.rs](shared/clock.rs), two of the page [shrincs](../shrincs/README.md), [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs), and [held_file.rs](../zstd/shared/held_file.rs), that they need. In the meter, two more: [meter.rs](bill-to-check/meter.rs) and [key_folder.rs](../shrincs/shared/key_folder.rs), that counts the signatures. This is all that the customer asks:

```rust
pub fn check(
    bill: &Bill,
    meter_key: &[u8],
    tariff: &Tariff,
    before: Option<&Bill>,
) -> Result<(), String> {
    let month = &bill.month;
    is_said_by_the_meter(bill, meter_key)?;
    let due = tariff.price_of(month);
    if due != bill.price {
        return Err(format!(
            "the prices of your contract make {due}, and this bill says {}",
            bill.price
        ));
    }
    let Some(before) = before else { return Ok(()) };
    is_said_by_the_meter(before, meter_key).map_err(|why| format!("the bill before: {why}"))?;
    if before.month.to_wh != month.from_wh {
        let (last, first) = (before.month.to_wh, month.from_wh);
        return Err(format!("you paid up to the index {last}, and this bill begins at {first}"));
    }
    Ok(())
}
```

**3. Call it.** In the meter, once the month is over: `close` signs it once, and gives the same answer when the office asks again. The meter has its folder since the factory, that `bill-to-check new-meter` made. At the top of its `main.rs`:

```rust,ignore
mod bill;
mod clock;
mod files;
mod held_file;
mod key_folder;
mod keys;
mod meter;

use std::path::Path;

use bill::Month;
use meter::Meter;
```

The month takes the index of its first day, in watt-hours, then what each quarter of an hour took:

```rust,ignore
let quarters = vec![250; 31 * 96];
let month = Month::new("M-20441", "2027-03", 81_204_000, quarters)?;
let (bill, kind) = Meter::at(Path::new("memory")).close(&month)?;
```

At the customer's, in the application of the company or in one that they trust more, the same top without `key_folder` and `meter`:

```rust,ignore
mod bill;
mod clock;
mod files;
mod held_file;
mod keys;

use std::fs;
use std::path::Path;

use bill::{Bill, Tariff, check};
use files::read_small;
use keys::read_public_key;

/// A bill is 11 KB, whatever the month.
const MOST_BILL_BYTES: usize = 64 * 1024;
```

`check` takes the bill of the month before too, and sees an index that jumped between the two:

```rust,ignore
let read = |file: &str| Bill::read(&String::from_utf8_lossy(&read_small(Path::new(file), MOST_BILL_BYTES)?));
let (february, march) = (read("february.bill")?, read("march.bill")?);
let key = read_public_key(Path::new("meter.public"))?;
let prices = Tariff::read(&fs::read_to_string("contract.txt")?)?;
check(&march, &key, &prices, Some(&february))?;
```

It is what [main.rs](bill-to-check/main.rs) does.

**4. Print the key.** 48 bytes: a small square code on the face of the meter. The customer takes it from there, and never from the bill: whoever writes a false bill would write a false key beside it.

**5. Send the month to the office** over your usual line. For a radio, or a line that somebody could hold, [smart-meter](../small-devices/README.md) seals it and sends it until it has arrived.

### Good to know

- **A file whose last line has no end is refused**, and nothing of it is kept: the meter may still be writing it, or a copy was cut, and `3` in the place of `39` would pass for the true number. An editor left the end out? Add an empty line.
- **The meter is believed**: somebody who opens it and changes what its sensor counts has a signed bill that is wrong. The seal of lead is still needed.
- 256 months have a short signature, twenty-one years: 548 bytes for the first, about 16 more each month. Then the same key makes long ones, of 5,777 bytes, and goes on.
- The memory of the meter comes back from a copy, or somebody puts an old one back to have two bills signed under one number? The meter sees it, and makes long signatures from then on. Keep `counts` in another memory than the key.
- To prove the index alone, to a new tenant or to a judge, show the statement: its six lines have the SHA-256 of the quarters in the place of the quarters. Its signature is the same.
- The clock of the meter ignores the summer time, so that each day has 96 quarters. Say it in the contract, beside the hours of the night price.
- The price is rounded once, at the end, to the nearest cent. A tax or a subscription is one more line of yours, in `price_of`.
- A bill takes 11 KB, nearly all of it for the quarters of an hour.

## Let a calibration leave only when two engineers have signed it

![The brake of a car takes a new setting when two engineers have signed it, and refuses the one of last year with its fault.](calibration-gate/cover.svg)

**The situation.** The calibration of a brake is a table of pressures. It goes from the workshop to the factory, and to garages in thirty countries. A stolen laptop, or one engineer in a hurry, must not be enough to make a new one. And the most dangerous file is not a false one: it is that of last year, signed by everybody, with the fault that was corrected since.

**How it works.** The controller is born with the public keys of three engineers. Each of them reads the table in their own tool and signs it, on their own computer. The controller takes a calibration that two of them signed, for its own kind, and newer than the one it has. It writes it in the half of its flash that is not in use, checks it there, then changes one small record. If the power goes at any moment, the car starts with the old one.

**In thirty years**: a controller still refuses what the engineers did not sign. The signatures (SHRINCS, a draft: BIP 363) rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one: that counts for a car that is sold today and still drives in 2045. The calibration is not hidden: whoever has the file reads its tables.

![Two engineers out of three sign a calibration; the controller of the brake checks them alone, and never takes an older one.](calibration-gate/drawing.svg)

### Try it

Without anything after its name, the program plays a workshop, a car, and somebody who has the computer of one engineer:

```sh
calibration-gate
```

```text
version 6, signed by ana and ben:           version 6 is installed
version 7, signed by ben and chloe:         version 7 is installed
version 8, signed by ana alone:             2 engineers must sign it, and 1 did
the signature of ana, put there twice:      2 engineers must sign it, and 1 did
the second one under the number of ben:     engineer 1 did not sign this, as it is here
version 6 again, good and dangerous:        it is version 6, and version 7 is installed
version 6, called version 9:                engineer 0 did not sign this, as it is here
half of version 7:                          this is no calibration, or it was cut
version 9 of another brake:                 it is for another kind of controller
the car starts with:                        version 7
```

Then for real:

```sh
calibration-gate new-engineer maria
calibration-gate new-engineer nils
calibration-gate new-engineer olga
calibration-gate team team.keys maria.public nils.public olga.public
calibration-gate prepare BRAKE-MK4 7 trades/calibration-gate/sample/brake.table brake-7
calibration-gate sign brake-7 team.keys maria.secret
calibration-gate sign brake-7 team.keys olga.secret
calibration-gate install flash BRAKE-MK4 team.keys brake-7
calibration-gate start flash BRAKE-MK4 team.keys
```

```text
…
team.keys: three engineers, and 2 of them must sign
brake-7: version 7 for BRAKE-MK4, 122 bytes, to sign
brake-7: signed by engineer 0
brake-7: signed by engineer 2
version 7 is installed
version 7, 122 bytes
```

Install `brake-7` a second time: `it is version 7, and version 7 is installed`.

### In your project

**In one command:** [`cookbook add calibration-gate`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**, at the workshop.

```sh
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives
cargo add getrandom
```

**2. Copy the files in your folder `src`**: [calibration.rs](calibration-gate/calibration.rs), and two of the page [shrincs](../shrincs/README.md), [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs). A controller that has a system, or a bench that tries one, takes [controller.rs](calibration-gate/controller.rs) and [turn.rs](shared/turn.rs) too. They need [held_file.rs](../zstd/shared/held_file.rs) too. This is what is checked, before anything is written and each time the car starts:

```rust
pub fn check<'image>(
    image: &'image [u8],
    unit: &str,
    team: &Team,
    newer_than: Option<u32>,
) -> Result<Calibration<'image>, Refusal> {
    let parts = parts_of(image).ok_or(Refusal::NotACalibration)?;
    let mut has_signed = [false; 3];
    for (engineer, signature) in signatures(parts.signatures) {
        let place = usize::from(engineer);
        let key = team.get(place).ok_or(Refusal::BadSignature { engineer })?;
        verify(parts.signed, signature, CONTEXT, key)
            .map_err(|_| Refusal::BadSignature { engineer })?;
        // The same engineer twice counts once.
        has_signed[place] = true;
    }
    let signed = has_signed.iter().filter(|has_signed| **has_signed).count();
    if signed < NEEDED {
        return Err(Refusal::TooFewEngineers { signed });
    }
    // Only now is the head believed.
    if parts.unit.strip_prefix(unit.as_bytes()).is_none_or(|rest| rest.iter().any(|end| *end != 0))
    {
        return Err(Refusal::AnotherUnit);
    }
    if let Some(installed) = newer_than.filter(|installed| parts.version <= *installed) {
        return Err(Refusal::NotNewer { version: parts.version, installed });
    }
    Ok(Calibration { version: parts.version, content: parts.content })
}
```

At the top of your `main.rs`:

```rust,ignore
mod calibration;
mod controller;
mod files;
mod held_file;
mod keys;
mod turn;

use std::fs;
use std::path::Path;

use bitcoin2050_primitives::hex;

use calibration::{Team, prepare, sign};
use controller::Controller;
use files::read_small;
use keys::{read_secret_key, structure_of_keys};

/// Three keys of 96 digits, a line for each.
const MOST_TEAM_BYTES: usize = 400;
```

**3. Your controller is in C?** Copy `calibration_check` from [controller.c](calibration-gate/controller.c): the same rules on the same files. It needs the library [shrincs](https://github.com/bitcoin-2050/shrincs), a header and a source file, that allocates nothing and asks for no system. On a Cortex-M4, checking takes 27 KB of code and 14 KB of stack.

```c
calibration_answer calibration_check(const unsigned char *image, size_t image_bytes, const char *unit,
                                     unsigned char team[TEAM_SIZE][SHRINCS_PUBLIC_KEY_BYTES], uint32_t installed,
                                     calibration *found) {
    if (image_bytes < HEAD_BYTES || memcmp(image, MARK, MARK_BYTES) != 0) {
        return CALIBRATION_NOT_ONE;
    }
    uint32_t content_bytes = little_endian(image + LENGTH_AT);
    if (content_bytes == 0 || content_bytes > MOST_CALIBRATION_BYTES || content_bytes > image_bytes - HEAD_BYTES) {
        return CALIBRATION_NOT_ONE;
    }
    size_t signed_bytes = HEAD_BYTES + (size_t)content_bytes;
    size_t signature_bytes = image_bytes - signed_bytes;
    if (signature_bytes % SIGNED_BYTES != 0 || signature_bytes > TEAM_SIZE * SIGNED_BYTES) {
        return CALIBRATION_NOT_ONE;
    }
    unsigned engineers = count_engineers(image, signed_bytes, image_bytes, team);
    if (engineers > TEAM_SIZE) {
        return CALIBRATION_BAD_SIGNATURE;
    }
    if (engineers < NEEDED) {
        return CALIBRATION_TOO_FEW_ENGINEERS;
    }
    /* Only now is the head believed. */
    if (!is_for(image + MARK_BYTES, unit)) {
        return CALIBRATION_FOR_ANOTHER_UNIT;
    }
    found->version = little_endian(image + VERSION_AT);
    if (found->version <= installed) {
        return CALIBRATION_NOT_NEWER;
    }
    found->content = image + HEAD_BYTES;
    found->content_bytes = content_bytes;
    return CALIBRATION_GOOD;
}
```

Try it on your computer first, with the files that you made above:

```sh
git clone https://github.com/bitcoin-2050/shrincs shrincs-in-c
cc -std=c99 -O2 -Ishrincs-in-c/include trades/calibration-gate/controller.c shrincs-in-c/src/shrincs.c -o controller
./controller BRAKE-MK4 team.keys brake-7
```

**4. Call it.** The engineer signs with their number in the team. As in [main.rs](calibration-gate/main.rs):

```rust,ignore
let team = read_team("team.keys")?;
let secret = "ana.secret";
let key = read_secret_key(Path::new(secret), structure_of_keys()?)?;
let public = key.public_key().to_bytes();
let mut image = prepare("BRAKE-MK4", 7, &fs::read("brake-7.map")?)?;
```

```rust
let engineer = team.iter().position(|one| *one == public);
let engineer =
    engineer.ok_or_else(|| format!("{secret}: this key is not in the team"))?;
sign(&mut image, &team, u8::try_from(engineer)?, &key)?;
```

In a controller that has a system, the first start and each one after it:

```rust,ignore
let controller = Controller::new(Path::new("flash"), "BRAKE-MK4", read_team("team.keys")?)?;
let version = controller.install(&image)?; // once both engineers have signed it
let bytes = controller.start(|calibration| calibration.content.len())?;
```

`read_team` and `team_of` are in [main.rs](calibration-gate/main.rs).

**5. Write your own name** in `CONTEXT`, in `calibration.rs` and in `controller.c`: a signature made for you is then worth nothing at another maker's. **Burn `team.keys` at the factory**, in the part of the flash that no update can write.

### Which signature?

| | This recipe | [two-of-three](../p521-schnorr/README.md) |
| --- | --- | --- |
| how the two engineers sign | each alone, when they can | together, at the same moment |
| the keys in the controller | 144 bytes | 66 bytes |
| the signatures of a file | 11,556 bytes | 131 bytes |
| the code that checks | 27 KB on a Cortex-M4 | 360 KB with its tables |
| who signed | the file says it | nobody can tell which two |
| in thirty years | as far as is known, a quantum computer would only try faster, and still need far too many tries to forge it | a quantum computer would forge it |

Take the other one when the file goes through a line where 11 KB count, and when what it protects is over in a few years.

### Good to know

- **Two engineers who sign without reading have signed.** Show them what changed since the last version, in the tool that they know.
- An engineer leaves: their key stays in the cars that were built. The two others still release alone, and no single key does. Build the next cars with another team.
- A bit of the flash is lost: the car says so when it starts, and the same version is welcome again. An older one still is not, even when the bit is in the record that has the version: the signed halves say how far this car went.
- The record that says which half is in use is nine bytes, four of them a check of the others, written last. In a chip, put it in a page of its own, and read the version that is installed from both halves too, as `controller.rs` does.
- The controller checks each time it starts, and not only on the day of the update: whoever opens it and writes in its flash is seen too, unless they write the keys as well.
- The two sides were compared on 400 files, good ones, cut ones and changed ones: the Rust and the C gave the same answer each time.
- No standard of the car industry names these signatures, and no secure chip makes them: say so to those who certify, and keep what they ask for beside them.

## Keep one balance for three branches, whatever the line does

![A branch of a bank sends 250 euros and the line falls; asked again, the money leaves once, and never stays between two accounts.](branch-ledger/cover.svg)

**The situation.** A small bank has three branches and one balance for each client. A clerk in the north sends 250 euros from Ana to Chloe, who is a client of the south. The line is cut, and no answer comes. Did the money leave? If the clerk asks again, does it leave twice? And if the power went in the ledger between the debit and the credit, where are the 250 euros?

**How it works.** The branch gives a number to each transfer and calls the ledger, which knows it by its key. The ledger takes both accounts out and puts them back changed, with the number, in one step: the disk has all of it or nothing. It answers once that is so. Asked again with the same number, it gives the same answer and moves nothing. The same number with another amount is refused.

**In thirty years**: what the branches said is still closed. To open a call that was recorded, somebody must break both ML-KEM-768 and X25519, or take the secrets from one of the two computers during the call. The ledger on its disk is neither encrypted nor signed: whoever may write in that folder may write another balance.

![A branch asks for a transfer with a number; both accounts change in one step, and the same request, asked again, moves nothing more.](branch-ledger/drawing.svg)

### Try it

Without anything after its name, the program plays two branches, and everybody who would like to move money that is not theirs:

```sh
branch-ledger
```

```text
before:                                          3 accounts, 3000.00
north pays 250.00 from ana to chloe:             done, 750.00 left
the answer was lost, north asks again:           done, 750.00 left
the same number for 900.00:                      the other end says no: 17 was used for another transfer
south takes 100.00 from ana:                     the other end says no: ana is a client of another branch
north pays 2000.00 from ben:                     the other end says no: only 1000.00 are left
somebody listens to 50.00 from ben to ana:       done, 950.00 left, and they read nothing
they say it all again:                           ben has 900.00
they change one bit:                             the call ends, ben has 900.00
a stranger calls:                                the other end does not let us in: is our public key in its list, and are the two clocks right?
after:                                           3 accounts, 3000.00
```

Then for real, in two terminals. The ledger first, with the key of the branch in a folder:

```sh
mkdir -p branches
branch-ledger new-keys ledger
branch-ledger new-keys north
cp north.public branches
branch-ledger open books north ana 100000
branch-ledger open books south chloe 5000
branch-ledger serve books 127.0.0.1:34820 ledger.secret branches
```

The branch pays, and asks a second time as if the answer had been lost:

```sh
branch-ledger pay 127.0.0.1:34820 north.secret ledger.public 17 ana chloe 25000
branch-ledger pay 127.0.0.1:34820 north.secret ledger.public 17 ana chloe 25000
```

It says:

```text
17: 250.00 from ana to chloe; ana has 750.00
17: 250.00 from ana to chloe; ana has 750.00
```

Stop the ledger, and `branch-ledger total books` adds up every account: `2 accounts, 1050.00`, as before.

### In your project

**In one command:** [`cookbook add branch-ledger`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-private-line --features fast-signatures
cargo add bitcoin2050-utxo-store
cargo add bitcoin2050-primitives
```

**2. Copy four files in your folder `src`**: [ledger.rs](branch-ledger/ledger.rs), [branch.rs](branch-ledger/branch.rs), [counted.rs](../compact-encoding/shared/counted.rs), and [things.rs](../utxo-store/shared/things.rs) of the page [utxo-store](../utxo-store/README.md), which holds things that exist once. This is the one step:

```rust
let step = things.change(
    &[from, to],
    vec![
        (from, Thing { number: left, ..payer }),
        (to, Thing { number: received, ..payee }),
        (done, Thing { number: left, text: what }),
    ],
);
```

At the top of your `main.rs`:

```rust,ignore
mod branch;
mod counted;
mod ledger;
mod things;

use std::error::Error;
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bitcoin2050_private_line::{
    CallError, Caller, Door, OwnKey, PeopleInFolder, read_person, serve,
};

use branch::{PURPOSE, answer_a_branch, ask};
use counted::counted;
use ledger::{Ledger, Transfer};

const TIME_BETWEEN_CALLS: Duration = Duration::from_secs(1);
const MOST_CALLS: u32 = 5;
const TIME_TO_BEGIN: Duration = Duration::from_secs(20);
```

**3. Call it** on the side of the ledger, which opens its folder and its door:

```rust,ignore
let ledger = Ledger::open(Path::new("books"))?;
let branches = PeopleInFolder::new("branches")?;
let door = Door::new(PURPOSE, OwnKey::from_file("office.secret")?, branches)?;
let listener = TcpListener::bind("0.0.0.0:7300")?;
```

The name of the branch comes from its key: it can only debit its own clients. From [main.rs](branch-ledger/main.rs):

```rust
let ledger = Arc::new(Mutex::new(ledger));
serve(&listener, &Arc::new(door), move |caller, branch| {
    let answered = branch.and_then(|mut branch| {
        let name = branch.person().name.clone();
        answer_a_branch(&ledger, &mut branch).map(|done| (name, done))
    });
    let line = match answered {
        Ok((name, done)) => format!("{name}: {}", counted(done, "request")),
        Err(error) => format!("{caller}: {error}"),
    };
    writeln!(io::stdout(), "{line}").ok(); // nobody may be there to read it
})?;
```

On the side of the branch, `pay` calls five times at most, until somebody answers, with the same number each time. It says after each call why nobody answered, and which number to ask with if you stop there. It is in [main.rs](branch-ledger/main.rs) too:

```rust
fn pay(
    caller: &Caller,
    address: &str,
    public: &str,
    transfer: &Transfer,
) -> Result<u64, Box<dyn Error>> {
    let ledger = read_person(public)?;
    let number = &transfer.number;
    let mut last = None;
    for call in 1..=MOST_CALLS {
        let answer = caller.call(address, &ledger).and_then(|mut line| {
            let left = ask(&mut line, transfer)?;
            line.hang_up().ok(); // the answer is here: a goodbye that is lost changes nothing
            Ok(left)
        });
        match answer {
            Ok(left) => return Ok(left),
            Err(CallError::Declined(why)) => return Err(why.into()),
            Err(why) => {
                // Whoever stops here must know that the same number is asked again, and no other.
                writeln!(
                    io::stderr(),
                    "call {call} of {MOST_CALLS}: {why}. If you stop now, ask again with number {number}"
                )
                .ok(); // nobody may be there to read it
                last = Some(why);
            }
        }
        std::thread::sleep(TIME_BETWEEN_CALLS);
    }
    let why = last.map_or(String::new(), |why| why.to_string());
    Err(format!("nobody answers, ask again later with the same number, {number}: {why}").into())
}
```

```rust,ignore
// Its number, from whom, to whom, and the cents.
let transfer = Transfer::read("17 ana chloe 25000").map_err(|why| why.to_string())?;
let caller = Caller::new(PURPOSE, OwnKey::from_file("north.secret")?).within(TIME_TO_BEGIN);
let left_cents = pay(&caller, "ledger.my-bank.example:7300", "office.public", &transfer)?;
```

**4. Write the number down before you ask**, in the program of the branch, with the transfer. If the computer of the branch stops as well, the clerk asks again with the number that is on the disk, and not with a new one: that one would pay twice.

**5. Copy the folder** each night while the ledger is stopped, or from a snapshot of the disk.

### Good to know

- We killed the ledger 34 times while three branches asked for 1,800 transfers: every balance was the one that the journals of the branches give, to the cent, and the sum of all the accounts had not moved.
- The money of a client moves on the word of their branch alone. A stolen key of a branch moves the money of all its clients, until you take its file out of `branches`: from the next call on, it stays outside.
- A request that was held on the way for more than thirty seconds is refused. The branch has the number, and asks again.
- Each transfer waits for the disk before its answer. When hundreds come at the same moment, let one wait serve them all: [sell-seats](../utxo-store/README.md) shows how.
- The numbers of old transfers stay in the ledger, 120 bytes each: this is what makes them count once, for ever.
- The licence of `bitcoin2050-utxo-store` is the AGPL: a service that you run with it gives its source to those who use it.
- Two programs cannot open one ledger at once: `open` and `total` are for the moments when it does not serve.

## Let two players exchange a sword for gold, and never make two swords

![Ada gives her sword to Bela for a shield and 500 gold; the server falls in the middle, and there is still one sword.](trade-items/cover.svg)

**The situation.** Ada gives a sword to Bela for a shield and 500 gold. The server saves the bag of Bela, falls, and starts again with the old bag of Ada: there are two swords now. A player finds out how to make it fall, and on Sunday everybody has the rarest sword of the game. The only remedy left is to put the whole world back to Saturday, and forty thousand players lose their weekend.

**How it works.** An item is in one place only, and so is a purse. An exchange takes the sword, the shield and both purses out, and puts them back in other hands, in one step: the disk has all of it or nothing. The exchange itself is written in the same step, with its hour. So the last quarter of an hour can be taken back, the last exchange first, and nobody else loses anything.

**In thirty years**: nothing here waits that long, and nothing is secret. The world on the disk is neither encrypted nor signed: whoever may write in that folder can give themselves a sword. What a game keeps for years, the accounts, the purchases, the signature of its updates, is for [sign-files](../shrincs/README.md).

![Everything of an exchange changes hands in one step; asked again after a cut, nothing moves twice, and the exchanges of a cheat are taken back.](trade-items/drawing.svg)

### Try it

Without anything after its name, the program plays Ada and Bela, a server that falls, and everybody who would like two swords for one:

```sh
trade-items
```

```text
before
    ada: 120 gold, sword 7
    bela: 800 gold, shield 9
    chloe: 300 gold, potion 12
    in the whole world: 1220 gold, 3 items
ada offers sword 7 for shield 9 and 500 gold:         done
chloe accepts in the place of bela:                   this offer is for bela
bela accepts:                                         done
the server falls and starts, bela accepts again:      done already, nothing moved again
ada offers the same sword to chloe:                   done
chloe accepts:                                        item 7 is not with ada
ada puts shield 9 three times in one offer:           one item is there twice, or there are too many
bela offers the sword to chloe for 300 gold:          done
her answer is held back, and comes an hour later:     this offer is over
after
    ada: 620 gold, shield 9
    bela: 300 gold, sword 7
    chloe: 300 gold, potion 12
    in the whole world: 1220 gold, 3 items
a cheat is found: 1 exchange taken back
    ada: 120 gold, sword 7
    bela: 800 gold, shield 9
    chloe: 300 gold, potion 12
    in the whole world: 1220 gold, 3 items
```

Then for real. `7:0` is item 7 and no gold, `9:500` item 9 and 500 gold, and `:500` would be gold alone:

```sh
trade-items new-player world ada 120
trade-items new-player world bela 800
trade-items new-item world 7 sword ada
trade-items new-item world 9 shield bela
trade-items offer world ada 1 bela 7:0 9:500
trade-items accept world bela ada 1
trade-items accept world bela ada 1
trade-items bags world
trade-items take-back world 15
trade-items bags world
```

```text
ada has 120 gold
bela has 800 gold
ada has sword 7
bela has shield 9
offer 1 waits for bela
done
done already, nothing moved again
ada: 620 gold, shield 9
bela: 300 gold, sword 7
1 exchange taken back, the last one first
ada: 120 gold, sword 7
bela: 800 gold, shield 9
```

### In your project

**In one command:** [`cookbook add trade-items`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-utxo-store
cargo add bitcoin2050-primitives
```

**2. Copy three files in your folder `src`**: [world.rs](trade-items/world.rs), [clock.rs](shared/clock.rs), and [things.rs](../utxo-store/shared/things.rs) of the page [utxo-store](../utxo-store/README.md), which holds things that exist once. This is the whole exchange, once Bela says yes:

```rust
let mut step = Step::default();
step.swap(things, &offer)?;
step.replace(things, key, thing(OFFER, offer.text(), place))?;
step.replace(things, last_exchange(), thing(LAST_EXCHANGE, "", place))?;
step.put.push((exchange_key(place), thing(EXCHANGE, offer.text(), now_seconds)));
things.change(&step.taken, step.put)?;
```

At the top of your `main.rs`:

```rust,ignore
mod clock;
mod things;
mod world;

use std::path::Path;

use clock::now_seconds;
use world::{Goods, Offer, Outcome, World};

const OFFER_SECONDS: u64 = 120;
```

**3. Call it** from the thread of your server that owns the world, as [main.rs](trade-items/main.rs) does:

```rust,ignore
let mut world = World::open(Path::new("my-world"))?;
world.new_player("ada", 120).map_err(|why| why.to_string())?;
world.new_player("bela", 800).map_err(|why| why.to_string())?;
world.new_item(7, "sword", "ada").map_err(|why| why.to_string())?;

let offer = Offer {
    from: "ada".to_owned(),
    number: 1,
    to: "bela".to_owned(),
    gives: Goods { items: vec![7], gold: 0 },
    wants: Goods { items: vec![], gold: 500 },
    until_seconds: now_seconds()? + OFFER_SECONDS,
};
world.offer(&offer, now_seconds()?).map_err(|why| why.to_string())?;

// Bela says yes: the sword and the gold change hands together, or nothing does.
match world.accept("bela", "ada", 1, now_seconds()?) {
    Ok(Outcome::Done) => println!("done"),
    Ok(Outcome::DoneBefore) => println!("done already, nothing moved again"),
    Err(why) => println!("refused: {why}"),
}
```

**4. Let the game choose the number of an offer**, one more each time for each player, and send the same one again when no answer comes. The name of a player comes from the session that they opened, and never from what the message says.

**5. After a cheat**, stop the exchanges, then `take_back_since` with the hour when it began.

### Good to know

- We killed the program 525 times during 250 exchanges, and asked again each time: every bag was the one expected, to the coin.
- An offer promises nothing: the sword may leave meanwhile, and then the answer is `item 7 is not with ada`. This is what refuses the same sword to two players who accept at the same instant.
- An offer is good for two minutes. Sent again under its number, it keeps its first hour. An answer that somebody held back for an hour does nothing.
- An exchange is taken back if what it moved is still there. When a player has spent the gold elsewhere in your game, it stops at that exchange and names them. Make each purchase in the shop an exchange with a player called `shop`, and everything can be taken back.
- An exchange that was taken back stays answered: accept it again, and it says `done already`. Ada makes a new offer, with a new number.
- Each exchange waits for the disk. When a thousand come in one tick, let one wait serve them all: [sell-seats](../utxo-store/README.md) shows how.
- The licence of `bitcoin2050-utxo-store` is the AGPL: a game whose server runs with it gives the source of that server to its players.

## Know which antenna fell first, when the line fell too

![Lightning takes phone antennas down and the line with them; when it is back, the centre knows which one fell first.](site-alarms/cover.svg)

**The situation.** Three hundred antennas, a box in each, and one centre that watches. At three in the morning lightning takes twelve sites down, and the line of the region with them. When it comes back, every box speaks at once. The centre must know which site fell first, since that is where to send the car. But the clock of one box is seven minutes fast, that of another three minutes slow. And if somebody on the line can keep `restart cell 4` and let it go an hour later, a cell full of people goes silent.

**How it works.** A box writes each alarm on its disk, with a number, and forgets it once the centre has it on its own. It calls each minute. First it says what time it is: the centre sees how wrong this clock is, and writes the alarms at their true hour. Then it takes its orders. One that took more than five seconds to come was held by somebody: it is refused, and leaves again at the next call. An order is done once, whatever is cut.

**In thirty years**: what a site and the centre said is still closed. To open a call that was recorded, somebody must break both ML-KEM-768 and X25519, or take the secrets from one of the two computers during the call. The journals of the centre are plain files on its disk: whoever takes that disk reads them.

![Each box keeps its alarms while the line is down and tells them once it is back; the centre puts them in the order in which they happened, and a held order is refused.](site-alarms/drawing.svg)

### Try it

Without anything after its name, the program plays a storm over three antennas, then somebody on the line of one of them:

```sh
site-alarms
```

```text
the line is down, and each box keeps its alarms
ten minutes later the line is back, and the last one struck calls first
    2027-08-14 03:12:07.250  mill-hill  critical  the power is out
    2027-08-14 03:12:08.400  station  critical  the power is out
    2027-08-14 03:12:09.100  harbour  critical  the power is out
    2027-08-14 03:12:09.250  mill-hill  major  on batteries
    2027-08-14 03:12:10.400  station  major  on batteries
    2027-08-14 03:12:11.100  harbour  major  on batteries

somebody listens:                             1 alarm told, and they read nothing
they change one bit:                          the call ends, 1 alarm waits
mill-hill calls again:                        1 alarm told
they say a whole call again:                  the centre still has 8 alarms
they hold back `restart cell 4`:              0 alarms told, too old, refused: restart cell 4
mill-hill calls again:                        0 alarms told, obeyed: restart cell 4
and again:                                    0 alarms told
the box of the harbour is stolen, and calls:  the other end does not let us in: is our public key in its list, and are the two clocks right?
```

Then for real, in two terminals. The centre first, with the key of the site in a folder:

```sh
mkdir -p sites
site-alarms new-keys centre
site-alarms new-keys mill-hill
cp mill-hill.public sites
site-alarms order journals mill-hill "restart cell 4"
site-alarms serve 127.0.0.1:34830 centre.secret sites journals
```

On the site, with or without a line, `raise` keeps an alarm. `call` tells what waits, and takes the orders:

```sh
site-alarms raise box critical "the power is out"
site-alarms raise box major "on batteries"
site-alarms call box 127.0.0.1:34830 mill-hill.secret centre.public
site-alarms call box 127.0.0.1:34830 mill-hill.secret centre.public
```

It says:

```text
alarm 1 waits for the line
alarm 2 waits for the line
2 alarms told
obeyed: restart cell 4
0 alarms told
```

`site-alarms list journals` shows every alarm of every site, in the order in which they happened, and says beside them, on the standard error, the orders that no site has taken yet. An order for a site that never called says so: `order 1 waits for mill-hill to call for the first time: its key is mill-hill.public, or this name has a wrong letter`.

### In your project

**In one command:** [`cookbook add site-alarms`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-private-line --features fast-signatures
cargo add bitcoin2050-primitives
```

**2. Copy eight files in your folder `src`**: [site.rs](site-alarms/site.rs), [centre.rs](site-alarms/centre.rs), [counted.rs](../compact-encoding/shared/counted.rs), [outbox.rs](shared/outbox.rs), [whole_lines.rs](shared/whole_lines.rs), [turn.rs](shared/turn.rs), and [files.rs](../shrincs/shared/files.rs) of the page [shrincs](../shrincs/README.md), which writes files whole or not at all. They need [held_file.rs](../zstd/shared/held_file.rs) too. On the site, an order goes through three questions: was it done already, is it fresh, and is it written that we do it?

```rust
if number <= last_obeyed {
    // Obeyed in a call that was cut before its answer.
    centre.say("obeyed", number.to_string().as_bytes()).map_err(line)?;
    continue;
}
if centre.said_ago() > self.oldest_order {
    centre.say("too old", number.to_string().as_bytes()).map_err(line)?;
    told.refused.push(order);
    continue;
}
// Written first: after a power cut, an order that restarts a cell is not done a second time.
self.write_obeyed(number)?;
last_obeyed = number;
run(&order);
centre.say("obeyed", number.to_string().as_bytes()).map_err(line)?;
told.obeyed.push(order);
```

At the top of your `main.rs`:

```rust,ignore
mod centre;
mod counted;
mod files;
mod held_file;
mod outbox;
mod site;
mod turn;
mod whole_lines;

use std::io::{self, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_private_line::{Caller, Door, OwnKey, PeopleInFolder, read_person, serve};

use centre::{Centre, PURPOSE, Severity};
use counted::counted;
use site::Site;
```

**3. Call it.** On the site, an alarm is kept at once, then told when the line is there. Give `report` what an order does: in [main.rs](site-alarms/main.rs) it does nothing, `|_| ()`, and yours restarts the cell:

```rust,ignore
let site = Site::open(Path::new("memory"))?;
site.raise(now_ms()?, Severity::Critical, "the power is out")?;

let caller = Caller::new(PURPOSE, OwnKey::from_file("mill-hill.secret")?);
let line = caller.call("centre.my-network.example:7200", &read_person("centre.public")?)?;
let told = site.report(line, now_ms()?, |order| println!("do {order}"))?;
println!("{} told, {} orders done", counted(told.alarms, "alarm"), told.obeyed.len());
```

At the centre, each call has its thread:

```rust,ignore
let centre = Centre::open(Path::new("journals"))?;
let door = Door::new(PURPOSE, OwnKey::from_file("centre.secret")?, PeopleInFolder::new("sites")?)?;
let listener = TcpListener::bind("0.0.0.0:7200")?;
```

```rust
serve(&listener, &Arc::new(door), move |caller, site| {
    let heard = site.map_err(|error| error.to_string()).and_then(|mut site| {
        let heard = centre.answer(&mut site, now_ms()?)?;
        Ok(format!("{}: {}", site.person().name, counted(heard.alarms, "new alarm")))
    });
    let line = heard.unwrap_or_else(|why| format!("{caller}: {why}"));
    writeln!(io::stdout(), "{line}").ok(); // nobody may be there to read it
})?;
```

`now_ms` is in [main.rs](site-alarms/main.rs).

**4. Call each minute**, and at once after a critical alarm. Put the program where `cron` finds it:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-trades --bin site-alarms
sudo cp ~/.cargo/bin/site-alarms /usr/local/bin/
```

On Linux, a line of `cron`:

```text
* * * * * /usr/local/bin/site-alarms call /var/lib/box centre.example.org:34830 /etc/box/mill-hill.secret /etc/box/centre.public
```

**5. A box is stolen?** Remove `mill-hill.public` from the folder of the sites: from the next call on, it stays outside. What it said before stays closed.

### Good to know

- We killed the boxes 18 times and the centre 12 times while three sites raised 360 alarms: each journal was what its site had raised, in the same order, with nothing missing and nothing twice.
- Hours are in universal time: `list` says 19:25 for an alarm of 20:25 in Paris, in winter.
- Two alarms closer to each other than the time of a call, some tenths of a second, may change places: the hour of a box is known no better than that.
- A box whose clock is put right between an alarm and the call tells that alarm at the wrong hour. Let its clock be, and let the centre correct it.
- An order is written as done before it is done. If the power goes at that instant, it is not done: `list` shows no news of it, and somebody orders again. The other way round, a cell would restart twice.
- Whoever takes a box has its key, and can raise false alarms in its name until you remove its file. They cannot speak for another site.
- Your equipment speaks syslog or ZeroMQ? [publish](../zmtp/README.md) shows how to hear the second one, and each message becomes a `raise`.
- To open a call takes 18,853 bytes, a minute at 300 bytes per second. On such a line, call each hour, and give `oldest_order` two minutes: an order is counted as old as the call that brings it.
- A call takes a thread at the centre, for less than a second: three hundred sites that call each minute are five calls per second.

## Keep a dossier in six towns, and lose two

![The dossier of a headquarters is kept in six towns; two posts burn and it comes back whole, and who walks out with a disk reads nothing.](sealed-posts/cover.svg)

**The situation.** An organisation has one headquarters and six posts in six towns. A dossier must outlive a fire at the headquarters, and the loss of any two posts. But a post is a room with a computer, and one night somebody walks out with it: they must not be able to read a line. And a year later, a post may give back an old version of the dossier, or half of it, and say that all is well.

**How it works.** The headquarters seals the dossier, cuts it in pieces of 256 KB, and gives each piece to three posts, turning around the circle. It writes a card, the fingerprint of every piece, and signs it; each post keeps a copy of the card too. Each night it asks the posts what they have, and has one piece of each brought back to see. What a post has lost is made again from the others, without the key. After a fire, the card comes back from the posts, and the dossier with it.

**In thirty years**: the dossier is still closed. Its pieces are sealed with a key of 256 bits (ChaCha20-Poly1305), for which nobody knows a useful attack by a quantum computer; its card is signed with SHRINCS (a draft: BIP 363), which rests on SHA-256. The calls use ML-KEM-768 and X25519 together. What still shows is how many bytes went to which post, and when.

![A dossier is sealed, cut and kept by six posts, three copies of each piece; two posts burn, the dossier comes back whole, and no post can read it.](sealed-posts/drawing.svg)

### Try it

Without anything after its name, the program plays six posts, a theft, two fires, a disk that loses bits, and a post that gives the version of last year:

```sh
sealed-posts
```

```text
a dossier of 2 MB is at six posts:
    good copies of the rarest piece: 3
brest is taken, and its disk is read:
    noise
brest and colmar are gone:
    the dossier comes back, 2098152 bytes, the same: true
a disk loses bits, and that of foix is changed:
    dijon: 1 of its 5 pieces lost or damaged
    evreux: 1 of its 4 pieces lost or damaged
    foix: 3 of its 3 pieces lost or damaged
    good copies of the rarest piece: 1
the others make it again, without the key:
    dijon: 1 piece made again
    evreux: 1 piece made again
    foix: 3 pieces made again
    good copies of the rarest piece: 3
the headquarters burns, arras gives the card and a piece of last year:
    version 2 comes back, the same: true
```

Then for real, with three posts, the fewest there can be. The keys first:

```sh
mkdir -p headquarters
sealed-posts new-keys hq && cp hq.public headquarters
sealed-posts new-keys post-1
sealed-posts new-keys post-2
sealed-posts new-keys post-3
sealed-posts new-safe safe
echo "127.0.0.1:34841 post-1.public" > posts.txt
echo "127.0.0.1:34842 post-2.public" >> posts.txt
echo "127.0.0.1:34843 post-3.public" >> posts.txt
```

Each post is a program that stays, in a terminal of its own:

```sh
sealed-posts post 127.0.0.1:34841 post-1.secret headquarters at-post-1
```

```sh
sealed-posts post 127.0.0.1:34842 post-2.secret headquarters at-post-2
```

```sh
sealed-posts post 127.0.0.1:34843 post-3.secret headquarters at-post-3
```

Then the headquarters puts a dossier away, loses its card, and finds it again:

```sh
sealed-posts put-away safe hq.secret posts.txt plan 1 trades/sealed-posts/sample/plan.txt plan.card
sealed-posts check safe hq.secret posts.txt plan.card
sealed-posts find safe hq.secret posts.txt plan found.card
sealed-posts bring-back safe hq.secret posts.txt found.card plan-again.txt
```

It says:

```text
good copies of the rarest piece: 3
good copies of the rarest piece: 3
plan, version 1, 196 bytes
plan-again.txt: 196 bytes, as they were put away
```

Stop two of the posts, and `bring-back` works the same, with a line for each one that does not answer.

### In your project

**In one command:** [`cookbook add sealed-posts`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-private-line --features fast-signatures
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives
cargo add chacha20poly1305
cargo add getrandom
```

**2. Copy seven files in your folder `src`**: [headquarters.rs](sealed-posts/headquarters.rs), [post.rs](sealed-posts/post.rs), [card.rs](sealed-posts/card.rs), [counted.rs](../compact-encoding/shared/counted.rs), and two of the page [shrincs](../shrincs/README.md), [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs). They need [held_file.rs](../zstd/shared/held_file.rs) too. Three posts for each piece, around the circle, so that any two may be lost:

```rust
fn keepers(piece: usize, posts: usize) -> impl Iterator<Item = usize> {
    (0..COPIES).map(move |copy| (piece + copy) % posts)
}
```

A copy is compared with the card before it is believed, whoever gives it:

```rust
for place in others {
    let Some(post) = &mut posts[place] else { continue };
    match ask(post, "give", &label) {
        Ok(copy) if Sha256::digest(&copy) == card.pieces[piece] => return Some(copy),
        Ok(_) | Err(CallError::Declined(_)) => {}
        Err(why) => {
            lines.push(format!("{}: {why}", self.posts[place].post.name));
            posts[place] = None;
        }
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod card;
mod counted;
mod files;
mod headquarters;
mod held_file;
mod keys;
mod post;

use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use bitcoin2050_private_line::{Caller, Door, OwnKey, PeopleInFolder, read_person, serve};

use files::{Readers, named, read, refuse_if_others_read, write_new};
use headquarters::{Address, Headquarters, KEY_BYTES};
use keys::{read_secret_key, structure_of_keys};
use post::{PURPOSE, Post};

const SEALING_KEY: &str = "sealing.key";
```

**3. Call it.** At the headquarters, with the folder `safe`, that `sealed-posts new-safe` made, and the posts that you have:

```rust,ignore
let caller = Caller::new(PURPOSE, OwnKey::from_file("hq.secret")?);
let mut posts = Vec::new();
for (name, address) in [("post-1", "10.0.1.2:7700"), ("post-2", "10.0.2.2:7700"), ("post-3", "10.0.3.2:7700")] {
    posts.push(Address { address: address.to_owned(), post: read_person(format!("{name}.public"))? });
}
let safe = Path::new("safe");
let headquarters = Headquarters::new(caller, posts, safe)?;

let signing_key = read_secret_key(&safe.join("signing.secret"), structure_of_keys()?)?;
let sealing_key = read_sealing_key(safe)?;
let dossier = Path::new("operation-7.pdf");
let (card, report) = headquarters.put_away(dossier, ("operation-7", 1), &sealing_key, &signing_key)?;
write_new(Path::new("operation-7.card"), Readers::OwnerOnly, |file| file.write_all(card.as_bytes()))?;
println!("{} copies at least of each piece", report.fewest_copies);
```

`read_sealing_key` is in [main.rs](sealed-posts/main.rs), with `check`, `mend`, `find` and `bring-back`.

At a post:

```rust,ignore
let post = Post::open(Path::new("kept"))?;
let door = Door::new(PURPOSE, OwnKey::from_file("post-1.secret")?, PeopleInFolder::new("headquarters")?)?;
let listener = TcpListener::bind("0.0.0.0:7700")?;
serve(&listener, &Arc::new(door), move |caller, headquarters| {
    if let Err(why) = headquarters.and_then(|mut one| post.answer(&mut one)) {
        println!("{caller}: {why}");
    }
})?;
```

**4. Check each night**, with `cron`, and mend when it says so: `check` ends with the code 1 as soon as one post is silent, or one piece is bad. So does `put-away`, that writes the card all the same.

**5. Copy the safe**, its three files `sealing.key`, `signing.secret` and `signing.public`, and `hq.secret`, on two USB keys in two other places. The posts give everything back but the key: without it, the dossier is noise for you too. Put dossiers away from one computer at a time: two copies of the safe do not see that the other one is at work.

### Good to know

- **Whoever has the safe reads every dossier**, and whoever has `hq.secret` can have the posts give their pieces, still sealed. Keep them apart.
- A post is stolen: take its line out of `posts.txt`, put another one in the same place, and `mend` fills it. The order of the lines says who keeps what: never change it.
- A new version of a dossier takes the next number. The posts are asked before anything leaves, and a number that one of them has is refused. The line fell while a dossier was leaving? Give the same command again: a number is taken once its card is there, and then `find` gives you the card. After a fire, the newest card that a post gives is the one that is used: one post alone, in other hands, cannot bring last year back. If every post that is left lies together, it can: write the last version number in the safe.
- One dossier leaves at a time from a safe: a second `put-away` meanwhile is refused, and says so. A post that was silent when a dossier left may have another one under the same number: `mend` writes nothing over it, and names the post.
- A post that says it has everything and has nothing is found in the check: it cannot know which piece will be asked for.
- A post that has lost nine pieces out of ten may still lie one night out of ten: check each night, not once a year.
- The posts learn the names of the dossiers, their size and their versions. Name them so that this says nothing.
- A dossier of 100 MB takes 300 MB over the line, one piece after the other. The same dossier put away twice is sealed in two different ways.

## Find the machine that somebody changed this night, among two hundred

![Two hundred pumps report each night, and the one that somebody changed is named by the morning.](watch-a-fleet/cover.svg)

**The situation.** A company has two hundred pumps at customers', and a small computer beside each. One night somebody gets into one of them, adds a program that listens, and gives it the rights of the administrator. Nobody knows until a customer calls, three weeks later. Meanwhile another machine has never received the last release, because somebody on the way hides it, and a third one has been silent since March.

**How it works.** The maker signs each release once: every file, whether it may run, a version, and a day when it is over. Each night every machine reads its own folder, compares it with that list, and calls the watch, which knows it by its key. The watch gives one line for each machine: sound, not sound and why, old, over, or silent. Each report is also in a journal, closed every evening in a signed page: whoever asks later sees that no line was taken away.

**In thirty years**: the list of a release and the journal of the watch still prove who signed them. Their signatures (SHRINCS, a draft: BIP 363) rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. The reports go by a call that uses ML-KEM-768 and X25519 together: a recorded call stays closed.

![Each machine compares itself with the list that the maker signed and reports each night; the watch says which are sound, which have changed, and which are silent.](watch-a-fleet/drawing.svg)

### Try it

Without anything after its name, the program plays six machines, a night, and somebody on the line of a seventh:

```sh
watch-a-fleet
```

```text
two in the morning: the machines report, and somebody was at three of them
    arras: sound
    brest: NOT SOUND: changed: pump.conf
    colmar: NOT SOUND: added: bin/helper
    dijon: NOT SOUND: changed: RELEASE
    evreux: OLD: it has release 6
    foix: SILENT: it never reported

somebody changes one bit of a report:
    the call ends, grenoble: SILENT: it never reported
they keep it, stop the machine, and say it again the next night:
    grenoble: SILENT since 2027-05-14 02:00
a stranger reports for arras:
    the other end does not let us in: is our public key in its list, and are the two clocks right?
in September, release 7 is over:
    arras: OVER: its release was good until 2027-08-31
somebody changes the journal of that night:
    page 1: it was changed, or was not signed by this key
```

Then for real, with one machine. The keys, the release and the watch:

```sh
mkdir -p machines
watch-a-fleet new-signer maker
watch-a-fleet new-signer journal
watch-a-fleet begin at-the-watch journal.public
watch-a-fleet new-keys watch
watch-a-fleet new-keys arras && cp arras.public machines
watch-a-fleet sign trades/watch-a-fleet/sample/v7 maker.secret v7.list
watch-a-fleet serve 127.0.0.1:34850 watch.secret machines at-the-watch
```

On the machine, each night; then at the watch, each morning:

```sh
watch-a-fleet report trades/watch-a-fleet/sample/v7 v7.list maker.public 127.0.0.1:34850 arras.secret watch.public
watch-a-fleet look machines at-the-watch 7
```

It says:

```text
told: release 7, as it was signed
arras: sound
```

Change a letter in `pump.conf`, report and look again: `arras: NOT SOUND: changed: pump.conf`, and the exit code is 1.

### In your project

**In one command:** [`cookbook add watch-a-fleet`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-private-line --features fast-signatures
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives
cargo add getrandom
cargo add unicode-normalization
```

**2. Copy ten files in your folder `src`**: [machine.rs](watch-a-fleet/machine.rs) for the machines and [watch.rs](watch-a-fleet/watch.rs) for the watch; [day_book.rs](shared/day_book.rs), [whole_lines.rs](shared/whole_lines.rs), [signed_pages.rs](shared/signed_pages.rs) and [clock.rs](shared/clock.rs); and three of the page [shrincs](../shrincs/README.md), [list.rs](../shrincs/signed-folder/list.rs), [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs). They need [held_file.rs](../zstd/shared/held_file.rs) too. This is how a machine is judged, silence first:

```rust
if now_seconds.saturating_sub(since) > LONGEST_SILENCE_SECONDS {
    return Ok(State::Silent { since: Some(since) });
}
Ok(match report {
    Report { faults, .. } if !faults.is_empty() => State::Changed(faults),
    Report { version: Some(version), good_until: Some(good_until), .. } => {
        if version < last_release {
            State::Old { version }
        } else if good_until < written_day(now_seconds) {
            State::Over { good_until }
        } else {
            State::Sound
        }
    }
    _ => State::Changed(vec!["its release is unknown".to_owned()]),
})
```

At the top of your `main.rs`:

```rust,ignore
mod clock;
mod day_book;
mod files;
mod held_file;
mod keys;
mod list;
mod machine;
mod signed_pages;
mod watch;
mod whole_lines;

use std::path::Path;

use bitcoin2050_private_line::{Caller, OwnKey, read_person};

use keys::read_public_key;
use machine::{PURPOSE, Report, inspect, tell};
use watch::{State, Watch};
```

**3. Call it.** On a machine, as [main.rs](watch-a-fleet/main.rs) does:

```rust,ignore
let maker = read_public_key(Path::new("maker.public"))?;
let report = inspect(Path::new("/opt/pump"), Path::new("/etc/pump/v7.list"), &maker);
let caller = Caller::new(PURPOSE, OwnKey::from_file("arras.secret")?);
tell(caller.call("watch.my-company.example:34850", &read_person("watch.public")?)?, &report)?;
```

**4. Put a file `RELEASE` in each release**, before you sign it. Two lines, and the machine believes them because they are signed with the rest:

```text
version 7
good until 2027-08-31
```

`sign` refuses a release without them.

**5. Run it each night.** Put the program where `cron` finds it, on each machine and at the watch:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-trades --bin watch-a-fleet
sudo cp ~/.cargo/bin/watch-a-fleet /usr/local/bin/
```

On each machine, a line of `cron`, at another minute for each: `17 2 * * * /usr/local/bin/watch-a-fleet report /opt/pump /etc/pump/v7.list …`. On the first morning, `look` says of a machine where `cron` did nothing: `SILENT: it never reported`. At the watch, `look` each morning, sent to you when it ends with 1, and `close` each evening with the key of the journal. `begin`, once, has said which key that is: with another one, `close` says so and signs nothing.

**6. Somebody asks later** what a machine said, and whether a line was taken away: `journal` reads the signed pages, with the public key of the journal and the seal that `close` gave one evening. It writes every report, a line for each, and names the pages that were changed, or that are gone:

```sh
watch-a-fleet journal at-the-watch journal.public seal-of-tuesday.txt
```

### Good to know

- **A machine whose system is in other hands can lie about what it reads.** This finds the program that was added, the file that was changed, the machine that was cut off. For the rest, the machine must start from a system that is checked before it runs.
- Silence is an answer: a report that does not come is told after 26 hours. `SILENT since` gives its last hour in universal time, as the journal does. Stopping the program does not hide anybody.
- A release that is over makes a noise on its day, even on a machine from which somebody hides every new one. Give each release three months, and sign the next one before.
- A machine is stolen: remove its public key from `machines`. Its reports are refused from the next call on, and it leaves the list.
- Whoever has the key of one machine can say that this one is sound, and nothing of the others.
- A file or a folder that every account of the machine may write is told too, `everybody may write it: bin/pump`, even when nothing in it has changed: whoever is there tonight could put another program in its place. `chmod -R o-w /opt/pump` closes them. What the group may do is not looked at.
- Windows has none of these rights, and nothing is said of them there.
- What a machine reports is shown without its control characters, twenty faults at most: a machine in other hands cannot write on your screen.
- The folder must hold what the release has, and nothing that changes: put the logs and the measures elsewhere.

## Keep a register of deeds that a judge can check in a hundred years

![The will of Anne leaves the office with a certified copy; fifty years later one changed word is refused.](deeds-register/cover.svg)

**The situation.** An office receives acts every day: a will, the sale of a field, a loan. In 2100 somebody brings a sheet of paper and says that it is the will of their great-aunt. The judge asks three things: is it the act that was received, was it that year, and did nobody add it since? The office may be gone by then, its computers certainly. And there is one more person to think of, the one who had the key of the register all those years.

**How it works.** The acts of a day become one page: the day, how many there are, one line that stands for all of them, the seal of the page before, and a signature. An act leaves with its certified copy, a small text: the signed page, and the way from this act to the line. Whoever has the act, the copy and the public key of the office checks everything alone. To add a will to an old page, the archivist would have to write every page since, and the line that was published that day would no longer be there.

**In thirty years**: a copy still proves the act, the page and the office. All of it rests on SHA-256, the signatures (SHRINCS, a draft: BIP 363) too, and nobody knows a useful attack on it by a quantum computer. In a hundred years, nobody can say: this is why the register can be sealed again by another hash, on the day when this one grows old. The day of a page is that of the clock of the office, in universal time unless you write another one.

![Each deposit makes a signed page that holds the one before; an act leaves with a certified copy that anybody checks, without the register and without the office.](deeds-register/drawing.svg)

### Try it

Without anything after its name, the program plays three deposits, fifty years, an heir who changes a word, and an archivist who has the key:

```sh
deeds-register
```

```text
fifty years later, the will of Anne and its certified copy, without the register:
    received by mill-road on 2027-03-12: act 2 of 2, page 1
an heir writes brother in the place of sister:
    this is not the act of this copy, as it was received
somebody shows the sale of the field with this copy:
    this is not the act of this copy, as it was received
the inspection of the year:
    5 acts as they were received
the archivist, who has the key, writes page 1 again with another will:
    3 acts as they were received
    page 2: it does not follow page 1 as it is here
is the SHA-512 of the register the one that was published in 2045?
    no
page 1 comes back from its copy, and page 2 is taken away:
    4 acts as they were received
    page 2: it is missing
```

Then for real, with three small acts:

```sh
deeds-register new-office mill-road
deeds-register add register mill-road.secret trades/deeds-register/sample
deeds-register copy register mill-road.public 1 will-of-anne.txt will.copy
deeds-register inspect register mill-road.public
```

```text
mill-road.secret: keep it for yourself
mill-road.public: give it to those who verify
page 1: 3 acts
will.copy: to give with will-of-anne.txt
3 acts as they were received
```

Now be the heir. `deeds-register verify <act> will.copy mill-road.public` says on which day the act was received, and refuses any other text: `this is not the act of this copy, as it was received`. In a hundred years, when nobody has this program any more, `python3 trades/deeds-register/check_copy.py <act> will.copy <line>` compares the act with its copy. It does not check the signature: `<line>` is the one that the office published on that day, and a copy that a false office made has another one.

### In your project

**In one command:** [`cookbook add deeds-register`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-primitives
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add getrandom
cargo add sha2
```

**2. Copy seven files in your folder `src`**: [register.rs](deeds-register/register.rs), [signed_pages.rs](shared/signed_pages.rs) and [clock.rs](shared/clock.rs), [batch.rs](../primitives/file-in-a-batch/batch.rs) of the page [primitives](../primitives/README.md), which makes one line of many files, and two of the page [shrincs](../shrincs/README.md), [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs). They need [held_file.rs](../zstd/shared/held_file.rs) too. This is all that a judge needs:

```rust
pub fn verify(
    act: &Path,
    copy: &str,
    office: &str,
    public_key: &[u8],
) -> Result<Certified, String> {
    let mut parts = copy.splitn(3, '\n').map(str::trim_end);
    let (Some(COPY_TITLE), Some(page), Some(proof)) = (parts.next(), parts.next(), parts.next())
    else {
        return Err("this is no certified copy".to_owned());
    };
    let page = hex::decode(page).map_err(|_| "this copy is damaged")?;
    let page =
        Page::from_bytes(&page, office, public_key).map_err(|why| format!("its page: {why}"))?;
    let deposit = Deposit::read(&page)?;
    let proof = Proof::from_text(proof)?;
    if !proof.is_right(act, &deposit.line).map_err(|error| error.to_string())? {
        return Err("this is not the act of this copy, as it was received".to_owned());
    }
    Ok(Certified { day: deposit.day, page: page.number, place: proof.place() })
}
```

At the top of your `main.rs`:

```rust,ignore
mod batch;
mod clock;
mod files;
mod held_file;
mod keys;
mod register;
mod signed_pages;

use std::path::Path;

use clock::{now_seconds, written_day};
use keys::{read_public_key, read_secret_key, structure_of_keys};
use register::{Certified, Register, verify};
```

**3. Call it.** One deposit each evening, of every file of the folder `acts`, as [main.rs](deeds-register/main.rs) does. The name of the office is that of its key. `written_day` gives the day in universal time: in New York, after seven in the evening, it is that of tomorrow. When the day of your town is the one that counts, give it yourself, `"2027-03-12"`, from the clock of the office:

```rust,ignore
let key = read_secret_key(Path::new("mill-road.secret"), structure_of_keys()?)?;
let register = Register::at(Path::new("register"), "mill-road");
let today = written_day(now_seconds()?);
let (page, deposit) = register.add(Path::new("acts"), &today, &key)?;
println!("page {page}, {} acts, the line to publish: {}", deposit.acts, deposit.line);
```

Then a certified copy for the family, and what the heir asks in fifty years:

```rust,ignore
let copy = register.certify(page, "will-of-anne.txt")?;

let public_key = read_public_key(Path::new("mill-road.public"))?;
let act = Path::new("acts/will-of-anne.txt");
let Certified { day, page, place } = verify(act, &copy, "mill-road", &public_key)?;
println!("received on {day}: {place}, page {page}");
```

**4. Publish the line, the same day.** `deeds-register line register mill-road.public 1` gives 64 characters: in a newspaper, on the door of the town hall, in the register of another office. This is what ties the hands of whoever has the key.

**5. Keep a second register in another town**, a copy of the folder each evening. Once a year, `inspect` in both. A page that is damaged in one comes back from the other.

**6. Seal it again, once in a generation.** The day when people begin to doubt SHA-256, and well before it is broken, `deeds-register renew register mill-road.public 4000` gives one number for the first four thousand pages and all their acts, by SHA-512. Publish it. Later, the same command must give the same number: what was old is then proved by the new hash. It is what archives do, and RFC 4998 describes it.

### Good to know

- **Whoever has the key can sign a page of today under the date of yesterday.** The published lines are what shows it. An office that publishes nothing asks to be believed.
- A copy proves that the act was received, not that it is true, nor that the person who brought it was Anne.
- An act is its bytes: the same will saved again by a word processor is another file. Give the file that was received.
- A copy tells how many acts came that day, and nothing else of the other ones. The files `.list` have the names and the salts: they stay at the office.
- Every program that reads a text and computes SHA-256 can check a copy. `check_copy.py` does it in a page: print it, and keep it with the register and the lines that were published. They are what a false office cannot make.
- A qualified signature, where the law asks for one, goes in the act. This one comes beside it, and says what the office received.
- The register keeps a copy of each act. Whoever has the disk reads them: encrypt the disk, or give the register acts that are encrypted already.

## Give an order to a device that nobody will touch again

![Two operators sign an order for a satellite, and it obeys once; a stranger who sends it again gets nothing.](satellite-orders/cover.svg)

**The situation.** A small satellite passes over its antenna for eight minutes a day. It will fly for fifteen years, and nobody will ever plug a cable in it. Whoever has a radio hears what the ground sends, can record it, and can send it again. One wrong order, turn the panels away, and the mission is over. And in fifteen years one of the three operators will lose a laptop.

**How it works.** An order is a line of text with the name of the device, a number that only goes up, and an hour after which it is worth nothing. Two of the three operators sign it, each on their own computer. It goes up sealed, 1.2 KB in all. The device checks the two signatures, its name, the number and the hour, writes the number down, then obeys. At each pass it says the last number that it did. A key that was stolen is changed by an order too, that the two others sign.

**In thirty years**: the device still refuses what two operators did not sign. The signatures (SHRINCS, a draft: BIP 363) rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. The orders cross the air sealed with a key of 256 bits that the ground and the device share, and no public key travels with them: an order that was recorded stays closed, unless that key is stolen.

![Two operators out of three sign an order, it crosses the air sealed, and the device obeys it once, in time, and never goes back.](satellite-orders/drawing.svg)

### Try it

Without anything after its name, the program plays a pass of the satellite, and somebody who has an antenna of their own:

```sh
satellite-orders
```

```text
order 17, signed by ana and ben:                   OBEYED: open the shutter for 40 s
somebody recorded it, and sends it again:          it is order 17, and the last one was 17
they change one bit of order 18:                   noise: nothing that was sealed for us
they jam it, and let it go the next day:           it was good until 2031-06-03 06:00
ben alone signs an order:                          2 operators must sign it, and 1 did
an order for its twin:                             it is for swallow-3
the key of ben is stolen, ana and chloe change it: OBEYED: a new key for operator 1
the thief signs in the place of ben:               operator 1 did not sign this
what the satellite says at the next pass:          swallow-2 has done order 18

order 17 on the air: 1238 bytes, 1.3 s at 9600 bauds, 10.4 s at 1200 bauds
    94 of text, 1104 of signatures, 40 for the seal
```

Then for real. The folder `swallow` is the device, and `signal-1` is what goes on the air:

```sh
satellite-orders new-operator op-1
satellite-orders new-operator op-2
satellite-orders new-operator op-3
satellite-orders team operators.keys op-1 op-2 op-3
satellite-orders build swallow swallow-2 operators.keys
satellite-orders write order-1 swallow-2 1 12 "open the shutter for 40 s"
satellite-orders sign order-1 operators.keys op-1
satellite-orders sign order-1 operators.keys op-3
satellite-orders send order-1 swallow/radio.key signal-1
satellite-orders hear swallow signal-1
```

```text
…
order-1: order 1 for swallow-2, to sign by two operators
operator 0 signs order 1: open the shutter for 40 s; 255 short signatures left
operator 2 signs order 1: open the shutter for 40 s; 255 short signatures left
signal-1: 1237 bytes, 1.3 s at 9600 bauds, 10.4 s at 1200 bauds
swallow-2 does order 1: open the shutter for 40 s
```

Let the device hear `signal-1` again: `it is order 1, and the last one was 1`.

### In your project

**In one command:** [`cookbook add satellite-orders`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives
cargo add chacha20poly1305
cargo add getrandom
```

On Windows, `cargo add --target 'cfg(windows)' winapi-util` too: `key_folder.rs` asks it whether a file is still the same one.

**2. Copy the files in your folder `src`.** On both sides, [order.rs](satellite-orders/order.rs), [clock.rs](shared/clock.rs), and three of the page [shrincs](../shrincs/README.md), [files.rs](../shrincs/shared/files.rs), [keys.rs](../shrincs/shared/keys.rs) and [key_folder.rs](../shrincs/shared/key_folder.rs). This last one counts the signatures of an operator, and `order.rs` does not build without it. On board, [device.rs](satellite-orders/device.rs) and [turn.rs](shared/turn.rs) too. They need [held_file.rs](../zstd/shared/held_file.rs) too. This is all that stands between the radio and the thrusters:

```rust
pub fn hear(&mut self, heard: &[u8], now_seconds: u64) -> Result<String, NotObeyed> {
    let message = open(heard, &self.radio_key).ok_or(NotObeyed::Noise)?;
    let signed = Signed::from_bytes(&message).ok_or(NotObeyed::Noise)?;
    // Two programs that hear the same signal would both obey it: one at a time, and what the other one has done counts.
    let _alone = hold(&self.folder).map_err(NotObeyed::Failed)?;
    (self.name, self.last_number, self.team) =
        memory_of(&self.folder).map_err(NotObeyed::Failed)?;
    signed.check(&self.team).map_err(NotObeyed::NotSigned)?;
    let order = &signed.order;
    if order.device != self.name {
        return Err(NotObeyed::ForAnotherDevice(order.device.clone()));
    }
    if order.number <= self.last_number {
        let (number, last_number) = (order.number, self.last_number);
        return Err(NotObeyed::Behind { number, last_number });
    }
    if now_seconds >= order.until_seconds {
        return Err(NotObeyed::Late { until_seconds: order.until_seconds });
    }
    self.last_number = order.number;
    if let Some((operator, key)) = order.as_new_key() {
        self.team[operator] = key;
    }
    self.remember().map_err(NotObeyed::Failed)?;
    Ok(order.text.clone())
}
```

At the top of your `main.rs`:

```rust,ignore
mod clock;
mod device;
mod files;
mod held_file;
mod key_folder;
mod keys;
mod order;
mod turn;

use std::path::Path;

use clock::now_seconds;
use device::Device;
use files::read_small;

const MOST_SIGNAL_BYTES: usize = 20_000;
```

**3. Call it.** On board, for each signal that the radio gives. The folder is the one that `satellite-orders build` made:

```rust,ignore
let mut device = Device::wake(Path::new("aboard"))?;
let heard = read_small(Path::new("signal"), MOST_SIGNAL_BYTES)?;
match device.hear(&heard, now_seconds()?) {
    Ok(text) => println!("{} does order {}: {text}", device.name, device.last_number),
    Err(why) => println!("not obeyed: {why}"),
}
```

The ground writes the order, has two operators sign it, and seals it for the radio: `write`, `sign` and `send` of [main.rs](satellite-orders/main.rs).

**4. Your device has no files?** `hear` needs three things of it: the radio key, the memory that `remember` writes, some 400 bytes in two copies, and a clock. Put them in two pages of its flash. The check itself, in C, takes 27 KB of code and 14 KB of stack on a Cortex-M4: [shrincs](https://github.com/bitcoin-2050/shrincs) is one source file, and [calibration-gate](#let-a-calibration-leave-only-when-two-engineers-have-signed-it) shows how to call it.

**5. Listen to where it is.** `say_where_it_is` gives a message for each pass: the ground opens it with `where_it_is`, sees that order 18 was lost in the noise, and sends the same signal again. Nothing is done twice.

### What goes on the air

| | Bytes | At 9,600 bauds | At 1,200 bauds |
| --- | ---: | ---: | ---: |
| an order, with its first two signatures | 1,238 | 1.3 s | 10.4 s |
| the same, with the 100th signature of each operator | 4,406 | 4.6 s | 36.8 s |
| the same, once each has made 256 | 11,696 | 12.2 s | 97.5 s |
| where the device is | 52 | 0.1 s | 0.5 s |

A short signature uses up a number of its key, and each one is 16 bytes longer than the last. After a hundred orders, have each operator make a new key and send `change`: the next signatures are short again.

### Good to know

- **Two operators who sign without reading have signed.** The program shows the order in full before each signature.
- Two receivers may hear the same signal at the same instant, and each start a program: the order is done once. `hear` holds the folder and reads the number again before it obeys; another program waits up to two seconds for its turn, then answers `aboard: another program hears for this device`, and the ground says the order again. A program that was killed holds nothing.
- The device believes its clock. If it can be wrong by minutes, give the orders some hours; if it can be wrong by days, the number alone protects you.
- Whoever holds two keys out of three holds the device. Keep them in three places, and change one as soon as it has left its place.
- Whoever steals the radio key reads the orders, and cannot give any.
- Somebody can still cover your radio with noise: nothing is obeyed then, and nothing is lost either. The ground sees it at the next pass that goes through.
- The number is written before the order is done. If the power goes in between, it is not done: the device says that number at the next pass, and its telemetry says the rest.
- **The account of an operator remembers how far each key went**, in `~/.local/state/signing-counts`, or in the folder that `XDG_STATE_HOME` names, apart from the key (on Windows, in a folder of `%PROGRAMDATA%` that has their name and is closed to the others): a key that comes back from a copy is known there. An operator who changes computers makes a new key, and the team sends `change`. With the old key on the new computer, every signature is a long one, and an order takes ten times as long on the air.
- An operator never copies their folder: two copies would sign two orders under one number, and the program then makes long signatures.

## Give an inquiry ten minutes of a flight, twelve years later

![Twelve years after a flight, the airline gives ten minutes of it with their proof, and a minute from another flight is refused.](flight-vault/cover.svg)

**The situation.** An airline keeps the recordings of forty aircraft until long after they have left the fleet. An inquiry asks for ten minutes of a flight of twelve years ago. The archive is a disk of compressed files: to find ten minutes, somebody opens a whole day. And then comes the question that nobody prepared for: how do we know that these numbers are those of that day? The airline had the disk all those years, and it has a reason to like other numbers better.

**How it works.** Each flight is cut in minutes, and each minute is made small by itself. The flight gets a page: its name, its hour, one line that stands for all its minutes, the seal of the page before, and a signature. The same day, the seal of the vault, 64 characters, goes to somebody else. An extract is the page, ten small pieces, and for each one the way to the line of the page: the inquiry checks it with the public key of the airline, and nothing else.

**In thirty years**: ten minutes still prove which flight they are of, and that no number in them has changed. This rests on SHA-256 alone, the signatures (SHRINCS, a draft: BIP 363) too; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. The recordings are not hidden: whoever has the vault reads them.

![Each flight goes in a vault under a signed page; ten minutes of one leave with their proof, and a change, a flight taken away or an old vault shows.](flight-vault/drawing.svg)

### Try it

Without anything after its name, the program plays three flights, an inquiry, and those who would like the vault to say something else:

```sh
flight-vault
```

```text
a flight of ninety minutes:
    135146 bytes as a table, 7304 in the vault
twelve years later, an inquiry asks for ten minutes:
    600 seconds of aircraft-12_flight-1047 from 2027-06-12 09:41, as heron-air recorded them
somebody puts the minutes of a quiet flight in their place:
    minute 21 is not the one that was recorded
the vault, with the last seal that the authority has:
    3 flights as recorded
one bit of the second flight changes:
    2 flights as recorded
    page 2: aircraft-07_flight-2210: minute 46 is not the one that was recorded
the vault of the day before is put back:
    2 flights as recorded
    the seal that you kept is not here: flights are gone, or this is an old vault
the second flight is taken away:
    2 flights as recorded
    page 2: it is missing
```

Then for real, with a very short flight, 210 seconds in a table:

```sh
flight-vault new-airline heron-air
flight-vault add vault heron-air.secret aircraft-12_flight-1047 "2027-06-12 09:20" trades/flight-vault/sample/short-flight.csv > seal-of-the-vault.txt
flight-vault extract vault heron-air.public aircraft-12_flight-1047 "2027-06-12 09:21" 2 two-minutes > given.txt
flight-vault open two-minutes heron-air.public two-minutes.csv
flight-vault inspect vault heron-air.public seal-of-the-vault.txt
```

```text
heron-air.secret: keep it for yourself
heron-air.public: give it to those who verify
120 seconds of aircraft-12_flight-1047 from 2027-06-12 09:21, as heron-air recorded them
1 flight as recorded
```

`two-minutes.csv` has the 120 lines of these two minutes, as they were in the table.

### In your project

**In one command:** [`cookbook add flight-vault`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-zstd
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-primitives
cargo add bitcoin2050-compact-encoding
cargo add getrandom
```

**2. Copy the files in your folder `src`**: [vault.rs](flight-vault/vault.rs) and [recording.rs](flight-vault/recording.rs); [signed_pages.rs](shared/signed_pages.rs) and [clock.rs](shared/clock.rs); [batch.rs](../primitives/file-in-a-batch/batch.rs) of the page [primitives](../primitives/README.md), that makes one line of many pieces; and two of the page [shrincs](../shrincs/README.md), [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs). They need [held_file.rs](../zstd/shared/held_file.rs), [seal.rs](shared/seal.rs) and [counted.rs](../compact-encoding/shared/counted.rs) too. A minute is small because each measure is beside itself, and only what changes is written:

```rust
fn into_columns(minute: &[Vec<i64>], columns: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for column in 0..columns {
        let mut before = 0_i64;
        for second in minute {
            write_signed_leb128(&mut bytes, second[column].wrapping_sub(before));
            before = second[column];
        }
    }
    bytes
}
```

At the top of your `main.rs`:

```rust,ignore
mod batch;
mod clock;
mod counted;
mod files;
mod held_file;
mod keys;
mod recording;
mod seal;
mod signed_pages;
mod vault;

use std::fs;
use std::path::Path;

use clock::seconds_of;
use keys::{read_public_key, read_secret_key, structure_of_keys};
use recording::Recording;
use vault::{Vault, open_extract};
```

**3. Call it** when an aircraft gives its recording, as [main.rs](flight-vault/main.rs) does. The name of the airline is that of its key:

```rust,ignore
let key = read_secret_key(Path::new("northair.secret"), structure_of_keys()?)?;
let recording = Recording::read(&fs::read_to_string("NA204.csv")?)?;
let vault = Vault::at(Path::new("vault"), "northair");
let start = seconds_of("2027-06-12 08:14")?;
let (_, seal) = vault.add("NA204-2027-06-12", start, &recording, &key)?;
```

Then ten minutes of it for an inquiry, and what the inquiry does with them:

```rust,ignore
let public_key = read_public_key(Path::new("northair.public"))?;
let extract = vault.extract("NA204-2027-06-12", seconds_of("2027-06-12 08:20")?, 10, &public_key)?;

let minutes = open_extract(&extract, "northair", &public_key)?;
print!("{}", minutes.recording.csv());
```

**4. Send the seal away, the same day**: to the authority, in a mail, in a register that somebody else keeps. It is what shows that the vault of last month was put back, or that the last flights are gone.

**5. Your recorder gives another format?** Turn it into rows of whole numbers, one for each second, and fill a `Recording`. A measure that comes eight times a second is eight columns. Keep the original file beside the vault if the rules ask for it, and its SHA-256 in a column title or in another page.

### Good to know

- **A file whose last line has no end is refused**, and nothing of it is kept: the recorder may still be writing it, or a copy was cut, and `88` in the place of `884` would pass for the true number. An editor left the end out? Add an empty line.
- **The airline has the key**: on the day of the flight, it can sign a false recording. From the next day on, the seal in other hands ties it.
- The flights of the demonstration are smooth, and shrink to a twentieth. Those of a real aircraft have more noise: count on a fifth of a table that is packed already in 16 bits, and try with yours.
- An extract tells which measures there are, how long the flight was and how many bytes each minute takes, and no other number of it.
- A minute that is damaged is refused, and those around it are still good: ask for them apart.
- A flight that was put in twice is there twice, and `extract` gives the last one.
- `extract` reads every page to find the flight: open a vault each year, and it stays a matter of seconds.
- Numbers are whole ones: write an altitude in feet or in tenths of a foot, and say it in the title. Nothing is rounded.
- Two vaults in two towns: when a flight is damaged in one, bring its three files back from the other. The flights added meanwhile stay good: the vault remembers what its last page was, in `last.seal`.
- `inspect` reads everything. Play it once a year, and each time that the vault moves to another disk.

## Keep the index of ten thousand meters, each once, and close the day

![Ten thousand electricity meters are read each quarter of an hour; a reading sent twice counts once, and one that somebody lowers raises an alarm.](meter-readings/cover.svg)

**The situation.** Forty posts, ten thousand meters, an index every quarter of an hour: 960,000 a day. The concentrators repeat themselves, a line falls at the wrong second, a program is stopped in the middle. The month is billed to the watt-hour, and a customer asks why. Is any quarter missing? Is one there twice? And who can say it without comparing a million lines every evening?

**How it works.** A post sends its readings and calls again after a cut, with the same ones: the centre keeps the first index of each meter and quarter, and answers when the disk has it. In the evening each side puts the day in 256 drawers and makes a sum of each. Equal sums close the day. Otherwise the readings of the drawers that differ are sent again, and no others. An index that contradicts the one that is kept replaces nothing and makes an alarm.

**In thirty years**: what the posts said is still closed. To open a call that was recorded, somebody must break both ML-KEM-768 and X25519, or take the secrets from one of the two computers during the call. The folder of the centre is neither encrypted nor signed: whoever may write in it may write another index.

![Each post sends its readings as often as it takes, and the centre keeps each once; in the evening both compare 256 sums, and only what differs is said again.](meter-readings/drawing.svg)

### Try it

Without anything after its name, the program plays two posts, a line that is cut, and those who would rather pay less:

```sh
meter-readings
```

```text
post-07 sends its day:
    24000 new, 0 known
the answer was lost, it sends the day again:
    0 new, 24000 known
in the evening:
    closed, both ends have the same 24000 readings
somebody changes one bit of what post-12 sends:
    the call ends
post-12 calls again, somebody listens, and says it all again later:
    9599 new, 0 known, and they read nothing
in the evening, with a reading that never left:
    closed, both ends have the same 9600 readings, after 1 of 256 drawers was said again
post-12 loses that line of its file:
    OPEN
      only at the centre: 1 reading
somebody takes 900 Wh off a meter at post-07:
    OPEN
      meter 7011, 2027-06-12 10:00: 7011744 Wh, and 7012644 Wh is kept
with the key of post-12, a meter of post-07 at zero:
    1 new, 0 known
and the index of the day after tomorrow:
    the other end says no: meter 12006, 2027-06-14 07:00: 12006721 Wh: this hour has not come yet
the table of the centre:
    post-07  24000 readings  250 meters  1162.825 kWh  closed
    post-12  9601 readings  101 meters  453.350 kWh  OPEN
its alarms:
    post-07: meter 7011, 2027-06-12 10:00: 7011744 Wh, and 7012644 Wh is kept
```

Then for real, in two terminals. The centre first, with the key of the post in a folder:

```sh
mkdir -p stations
meter-readings new-keys grid
meter-readings new-keys lakeside
cp lakeside.public stations
meter-readings serve 127.0.0.1:34860 grid.secret stations june
```

The post sends three meters, sends them again as if the answer had been lost, then closes the day:

```sh
meter-readings send 127.0.0.1:34860 lakeside.secret grid.public trades/meter-readings/sample/lakeside.csv
meter-readings send 127.0.0.1:34860 lakeside.secret grid.public trades/meter-readings/sample/lakeside.csv
meter-readings close 127.0.0.1:34860 lakeside.secret grid.public trades/meter-readings/sample/lakeside.csv
```

It says:

```text
12 new, 0 known
0 new, 12 known
2026-06-12: closed, both ends have the same 12 readings
```

Stop the centre, and `meter-readings table june` shows each day of each post: `2026-06-12  lakeside  12 readings  3 meters  1.436 kWh  closed`.

### In your project

**In one command:** [`cookbook add meter-readings`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-private-line --features fast-signatures
cargo add bitcoin2050-utxo-store
cargo add bitcoin2050-swiftsync
cargo add bitcoin2050-primitives
```

**2. Copy the files in your folder `src`**: [readings.rs](meter-readings/readings.rs), [centre.rs](meter-readings/centre.rs) and [post.rs](meter-readings/post.rs); [clock.rs](shared/clock.rs) and [whole_lines.rs](shared/whole_lines.rs); [things.rs](../utxo-store/shared/things.rs) of the page [utxo-store](../utxo-store/README.md), which holds things that exist once; [lists.rs](../swiftsync/shared/lists.rs) of the page [swiftsync](../swiftsync/README.md), which makes the sums; [counted.rs](../compact-encoding/shared/counted.rs) of the page [compact-encoding](../compact-encoding/README.md); and [files.rs](../shrincs/shared/files.rs) of the page [shrincs](../shrincs/README.md). They need [held_file.rs](../zstd/shared/held_file.rs) too. This is what decides, for each reading of a message:

```rust
match there.map(|thing| thing.number).or(in_this_message) {
    None => {
        put.insert(*key, *reading);
    }
    Some(kept_wh) if kept_wh == reading.index_wh => kept.known += 1,
    Some(kept_wh) => {
        kept.contradicted.push(Contradiction { said: *reading, kept_wh });
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod centre;
mod clock;
mod counted;
mod files;
mod held_file;
mod lists;
mod post;
mod readings;
mod things;
mod whole_lines;

use std::fs;
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

use bitcoin2050_private_line::{Caller, Door, OwnKey, PeopleInFolder, read_person, serve};

use centre::{Centre, PURPOSE, answer_a_post};
use clock::{SECONDS_IN_A_DAY, now_seconds, written_day};
use counted::counted;
use post::{Evening, Line};
use readings::Reading;
```

**3. Call it** at the centre, with one `Centre` for all the calls:

```rust,ignore
let centre = Mutex::new(Centre::open(Path::new("june"))?);
let door = Door::new(PURPOSE, OwnKey::from_file("centre.secret")?, PeopleInFolder::new("posts")?)?;
let listener = TcpListener::bind("0.0.0.0:7400")?;
```

The name of the post comes from its key. From [main.rs](meter-readings/main.rs):

```rust
serve(&listener, &Arc::new(door), move |caller, post| {
    let answered = post.and_then(|mut post| {
        let name = post.person().name.clone();
        answer_a_post(&centre, &mut post, now_seconds).map(|new| (name, new))
    });
    let line = match answered {
        Ok((name, new)) => format!("{name}: {}", counted(new, "new reading")),
        Err(error) => format!("{caller}: {error}"),
    };
    writeln!(io::stdout(), "{line}").ok(); // nobody may be there to read it
})?;
```

And at the post, the readings of the day, then the evening:

```rust,ignore
let readings = Reading::read_all(&fs::read_to_string("today.csv")?)?;
let caller = Caller::new(PURPOSE, OwnKey::from_file("post-07.secret")?);
let mut line = Line::new(caller.call("centre.my-network.example:7400", &read_person("centre.public")?)?)?;

let kept = line.send(&readings)?;
for (day, evening) in line.close(&readings)? {
    if let Evening::Open { contradicted, .. } = evening {
        let day = written_day(u64::from(day) * SECONDS_IN_A_DAY);
        println!("{day} stays open: {} not the same there", counted(contradicted.len(), "reading"));
    }
}
line.hang_up();
```

**4. Send every quarter of an hour, and when the line is back.** Keep the file of a day at the post until its evening is closed: it is what the two sides compare. Then look at the table: a day that stays `OPEN` is for somebody to read, with the lines of `alarms.txt`.

**5. Your concentrator gives another format?** Fill a `Reading`: the number of the meter, the quarter of an hour since 1970, the index in watt-hours.

### Good to know

- **A file whose last line has no end is refused**, and nothing of it is kept: the post may still be writing it, or a copy was cut, and `2045` in the place of `2045940` would pass for the true number. An editor left the end out? Add an empty line.
- **The centre keeps the first index that it hears.** If a post says a false one from the start, nothing here shows it: only the meter knows. A meter that signs its month is on this page too: [the bill that the customer checks](#send-a-bill-of-electricity-that-nobody-has-to-believe).
- The key of a post that was stolen speaks for that post alone: its meters are in its own part of the table, and those of the others do not move. Take its file out of the folder of the keys, and it says nothing more.
- An index that was right the second time? Nobody can replace it from a post. Decide at the centre, with both numbers in front of you.
- Times are in UTC: a day has 96 quarters, also when the clocks change. A reading more than a quarter of an hour ahead of the clock of the centre is refused.
- The energy of the table goes from the first to the last index of the day. A meter that was replaced in the day starts again lower: it is left out of the sum, and named at the end of the line, `NOT COUNTED, the index went back: meter 4711`. Read both meters by hand. For a month, subtract the first index of the month from the first one of the next.
- A day of ten thousand meters takes 70 megabytes on the disk of the centre. Take another folder each month, once every day of the last one is closed.
- One program at a time has the folder: `table` waits until the centre stops. In your own program, ask the open `Centre` instead.
- The licence of `bitcoin2050-utxo-store` and of `bitcoin2050-swiftsync` is the AGPL: a service that you run with them gives its source to those who use it.

## Give the port what the ship lived

![A ship signs each watch of the voyage and gives them all to the port; a night changed for the insurer is refused.](ship-to-port/cover.svg)

**The situation.** A ship is ten days without a network, then two hours at the quay. The port, the insurer and the owner all want the record of the voyage: the course, the holds, the alarms. One night the cold stopped in hold 3. Everybody has a reason to like another night better, the ship first. And the record is on the computer of the bridge, the one that a wave, a fire or a virus takes away with everything else.

**How it works.** At the end of each watch, the bridge signs its lines, with the seal of the watch before, and two other computers get a copy, in turn: any two computers may burn. Once a day the last seal, 64 characters, goes ashore by radio. At the quay the port asks any computer for the watches that it does not have; when the line is cut it goes on from the last byte, with the same computer or another one. It believes a watch once the signature is good.

**In thirty years**: a watch still proves that this ship signed it, and that no line of it has changed. The signatures (SHRINCS, a draft: BIP 363) rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. What was said at the quay is still closed: to open it, somebody must break both ML-KEM-768 and X25519. On the computers of the ship, the watches are not hidden: whoever has one of them reads them.

![Each watch is signed when it ends and kept on three computers of the ship; at the quay the port takes them all, goes on after a cut, and sees a night that was changed or is missing.](ship-to-port/drawing.svg)

### Try it

Without anything after its name, the program plays a ship, a fire, a port, and somebody who would rather that a night had not been:

```sh
ship-to-port
```

```text
two days at sea, six watches a day, each signed at its end:
    12 watches aboard
two of the five computers burn, and are replaced:
    12 watches, 18 copies made again
at the quay the line is cut, and the port calls again:
    every watch came, and no byte twice
with the last seal, that the ship told by radio:
    12 watches as the ship signed them
somebody changes a night on the bridge, for the insurer:
    10 watches taken, 387207 bytes
    refused: watch 7: it was changed, or was not signed by this key
    refused: watch 8: it is watch 6, not 8
the insurer asks the other computers too:
    12 watches as the ship signed them
a voyage without that night, and without its end:
    9 watches as the ship signed them
    watch 7: it is missing
    the watch of the last seal is not here
somebody listens at the quay:
    they read nothing
a stranger calls the bridge:
    the other end does not let us in: is our public key in its list, and are the two clocks right?
```

Then for real, with the folders of three computers. The end of a watch says on the screen how many computers have it, `watch 1 is on 3 computers`, and its seal goes in a file:

```sh
mkdir -p bridge engine-room lifeboat ashore
ship-to-port new-ship swallow-2
ship-to-port watch swallow-2.secret trades/ship-to-port/sample/night-watch.txt bridge engine-room lifeboat > last-seal.txt
ship-to-port mend swallow-2.public bridge engine-room lifeboat
```

```text
swallow-2.secret: keep it for yourself
swallow-2.public: give it to those who verify
1 watch, 0 copies made again
```

At the quay, the bridge answers those whose keys are in the folder `ashore`, in another terminal:

```sh
ship-to-port new-keys bridge-call
ship-to-port new-keys harbour
cp harbour.public ashore
ship-to-port serve 127.0.0.1:34870 bridge-call.secret ashore bridge
```

The port takes the voyage, and checks it with the last seal:

```sh
ship-to-port take voyage-31 swallow-2.public harbour.secret 127.0.0.1:34870 bridge-call.public > came.txt
ship-to-port check voyage-31 swallow-2.public last-seal.txt
ship-to-port read voyage-31 swallow-2.public 1 > watch-1.txt
```

It says:

```text
1 watch as the ship signed them
```

### In your project

**In one command:** [`cookbook add ship-to-port`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-private-line --features fast-signatures
cargo add bitcoin2050-primitives
cargo add getrandom
```

**2. Copy the files in your folder `src`**: [ship.rs](ship-to-port/ship.rs), for the ship, and [quay.rs](ship-to-port/quay.rs), for both ends; [signed_pages.rs](shared/signed_pages.rs), [seal.rs](shared/seal.rs) and [turn.rs](shared/turn.rs); and two of the page [shrincs](../shrincs/README.md), [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs). They need [held_file.rs](../zstd/shared/held_file.rs) too. This is the end of a watch:

```rust
pub fn end_watch(&self, lines: &[u8], key: &SecretKey) -> Result<(u64, Seal, usize), String> {
    if lines.is_empty() {
        return Err("a watch without a line: write at least who was there".to_owned());
    }
    let bridge = &self.computers[0];
    let mut binder = Binder::open(bridge, &self.name)?;
    // A new bridge that began again at 1 would write over the first watches of the others.
    let is_ahead = |computer: &&PathBuf| last_number(computer).unwrap_or(0) > binder.count();
    if let Some(computer) = self.computers.iter().find(is_ahead) {
        let why = format!("it has later watches than {}: mend first", bridge.display());
        return Err(named(computer, &why));
    }
    let seal = binder.add(lines, key)?;
    let watch = binder.count();
    let page = read_small(&page_file(bridge, watch), MOST_PAGE_BYTES)?;
    let others = self.in_turn(watch).into_iter().skip(1);
    let kept = others.filter(|computer| keep(computer, watch, &page).is_ok()).take(COPIES - 1);
    Ok((watch, seal, 1 + kept.count()))
}
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod keys;
mod quay;
mod seal;
mod ship;
mod signed_pages;
mod turn;

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bitcoin2050_primitives::hex;
use bitcoin2050_private_line::{Caller, Door, OwnKey, PeopleInFolder, Person, read_person, serve};

use keys::{read_public_key, read_secret_key, structure_of_keys};
use quay::{NotTaken, PURPOSE, Taken, Voyage, answer_the_port};
use ship::Ship;
```

**3. Call it** when the watch is over, with the folders of the other computers as your network shows them. As in [main.rs](ship-to-port/main.rs):

```rust,ignore
let key = read_secret_key(Path::new("swallow.secret"), structure_of_keys()?)?;
let computers = ["bridge", "engine", "radio"].map(PathBuf::from).to_vec();
let ship = Ship::new("swallow", computers)?;
let (watch, seal, copies) = ship.end_watch(&fs::read("night-watch.txt")?, &key)?;
println!("watch {watch} is on {copies} computers, seal {}", hex::encode(&seal));
```

On the ship, one computer answers the port, from its own folder:

```rust,ignore
let door = Door::new(PURPOSE, OwnKey::from_file("bridge.secret")?, PeopleInFolder::new("people")?)?;
let listener = TcpListener::bind("0.0.0.0:7900")?;
serve(&listener, &Arc::new(door), |caller, port| {
    if let Err(why) = port.and_then(|mut port| answer_the_port(Path::new("bridge"), &mut port)) {
        println!("{caller}: {why}");
    }
})?;
```

And at the port, for each computer that answers:

```rust,ignore
let voyage = Voyage::open(Path::new("voyage"), "swallow", &read_public_key(Path::new("swallow.public"))?)?;
let caller = Caller::new(PURPOSE, OwnKey::from_file("port.secret")?);
let mut taken = Taken::default();
take_from_one(&voyage, &caller, "10.0.0.2:7900", &read_person("bridge.public")?, &mut taken)
    .map_err(|why| why.to_string())?;
let (good, faults) = voyage.check(None)?;
println!("{} watches came, {good} are as the ship signed them", taken.watches.len());
```

```rust
fn take_from_one(
    voyage: &Voyage,
    caller: &Caller,
    address: &str,
    person: &Person,
    taken: &mut Taken,
) -> Result<(), NotTaken> {
    let mut line = caller.call(address, person)?;
    voyage.take_from(&mut line, taken)?;
    line.hang_up().ok(); // everything came: a goodbye that is lost changes nothing
    Ok(())
}
```

**4. Say the last seal ashore each day**: by radio, in the noon report, to somebody who writes it down. It is what shows that the end of a voyage is missing, or that the ship signed another story once it was at the quay.

**5. Play `mend` once a day**, and after every replaced computer. A bridge with an empty folder signs nothing before that: it would begin again at watch 1.

### Good to know

- **The ship has the key**: during a watch it can write what it likes. Once the seal is ashore, that watch and those before it are tied.
- Take the key away with the bridge? A thief signs new watches, and changes none of those whose seal is ashore. Give the ship new keys, and tell the port which seal was the last one of the old key.
- The lines are any text, 64 megabytes at most for a watch: sentences of instruments, a table, what the officer writes.
- Two computers burn on the same day, then a third one before `mend`? The watches whose three copies were there are lost, and `mend` gives their numbers.
- A copy that is damaged is refused, and the same watch comes from the next computer that you name.
- The computers of the ship see each other's folders here. Give each program the right to write in them, and nobody else.
- The port has every line. Somebody who may see one watch only? Give them its file, that proves itself with the public key of the ship.

## Send the reads of a sequencer to the hospital that waits for them

![A hospital receives the genome of its patients over a line that falls, and a file of somebody else is refused.](send-run/cover.svg)

**The situation.** A sequencing centre has 800 gigabytes for three hospitals, and a line that falls each night. Today a checksum goes beside each file: one wrong byte, and the whole file comes again. A name is typed wrong, and a patient gets the reads of somebody else. And the line is one that anybody may record: a genome says as much in thirty years as it does today, of the patient and of their children.

**How it works.** The centre packs 8,192 reads at a time: the names together, then the bases, then the qualities, each beside its like. The hash of each block goes in a list with the name of its sample and of the hospital, and the centre signs that list: one line of 64 digits stands for the whole delivery. The hospital calls, checks the list, looks at what it has, and asks for the blocks that are missing or not right. It does the same after a cut, and after a disk that failed.

**In thirty years**: a genome is still private, and so is the call that carried it. To open a call that was recorded, somebody must break both ML-KEM-768 and X25519, or take the secrets from one of the two computers during the call. The signature of the centre (SHRINCS, a draft: BIP 363) rests on SHA-256 alone. On the disks of both ends the reads are not encrypted: that is for the disk to do.

![The reads of a run are packed in blocks under one signed line; a hospital takes them over a line that falls, asks again only for what is missing or damaged, and a block of another patient is refused.](send-run/drawing.svg)

### Try it

Without anything after its name, the program plays a centre, two hospitals, a line that falls, and those who would mix up two patients:

```sh
send-run
```

```text
the centre packs two samples for the north:
    6 blocks, under one signed line
the line falls in the middle, and the north calls again:
    the blocks that came are not sent again
at the hospital:
    run-17 for north: 6 blocks, as the centre signed them
one of the two samples, taken out alone:
    as it left the sequencer
a disk changes one bit:
    run-17 for north: 6 blocks
    block 5, of S-042: missing or damaged
the north calls again:
    1 block taken, 5 here already
at the centre, a block of another patient is in the place of the second one:
    5 blocks taken, 0 here already
    refused: block 2: not what the centre signed
the south asks for the run of the north:
    the centre says no: there is no delivery of this name for you
somebody copies it in the folder of the south:
    this delivery is for north, not for south
somebody keeps every byte of a call:
    they read nothing
the delivery of last month comes under the same name:
    this is not the line that the centre told
```

Then for real, in two terminals. The centre packs a small sample for the hospital, and serves it:

```sh
mkdir -p hospitals
send-run new-centre sequencing
send-run new-keys sequencing-call
send-run new-keys north-hospital
cp north-hospital.public hospitals
send-run pack sequencing.secret to-give north-hospital run-17 trades/send-run/sample/S-101.fastq > line-of-the-run.txt
send-run serve 127.0.0.1:34880 sequencing-call.secret hospitals to-give
```

The hospital takes it, with the line that the centre told on the phone or in a letter, then takes one sample out:

```sh
send-run take 127.0.0.1:34880 north-hospital.secret sequencing-call.public sequencing.public received run-17 line-of-the-run.txt
send-run check received run-17 sequencing.public line-of-the-run.txt
send-run reads received run-17 sequencing.public S-101 S-101.fastq
```

It says:

```text
1 block taken, 0 here already
run-17 for north-hospital: 1 block, as the centre signed them
S-101: 6 reads
```

`received/run-17.zst` is an ordinary zstd file: `zstd -dc received/run-17.zst` shows six names, six lines of bases and six of qualities, without this program.

### In your project

**In one command:** [`cookbook add send-run`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-zstd
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add bitcoin2050-private-line --features fast-signatures
cargo add bitcoin2050-primitives
cargo add getrandom
```

**2. Copy the files in your folder `src`**: [block.rs](send-run/block.rs), [delivery.rs](send-run/delivery.rs) and [call.rs](send-run/call.rs); [turn.rs](shared/turn.rs); and two of the page [shrincs](../shrincs/README.md), [files.rs](../shrincs/shared/files.rs) and [keys.rs](../shrincs/shared/keys.rs). They need [held_file.rs](../zstd/shared/held_file.rs) too. This is what the hospital accepts:

```rust
fn accepted(&self, signed: &[u8], expected: Option<&Digest>) -> Result<List, String> {
    let list = List::read(&String::from_utf8_lossy(signed), &self.public_key)?;
    if list.hospital != self.hospital {
        return Err(format!(
            "this delivery is for {}, not for {}",
            list.hospital, self.hospital
        ));
    }
    if list.run != self.run {
        return Err(format!("this is {}, not {}", list.run, self.run));
    }
    if expected.is_some_and(|expected| *expected != list.line) {
        return Err("this is not the line that the centre told".to_owned());
    }
    Ok(list)
}
```

At the top of your `main.rs`:

```rust,ignore
mod block;
mod call;
mod delivery;
mod files;
mod held_file;
mod keys;
mod turn;

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bitcoin2050_primitives::hex;
use bitcoin2050_private_line::{Caller, Door, OwnKey, PeopleInFolder, read_person, serve};

use call::{PURPOSE, Shelf, answer_a_hospital};
use delivery::Delivery;
use keys::{read_public_key, read_secret_key, structure_of_keys};
```

**3. Call it** at the centre when a run is over: a hospital finds what is in the folder of its name, and nothing else. As in [main.rs](send-run/main.rs):

```rust,ignore
let key = read_secret_key(Path::new("centre.secret"), structure_of_keys()?)?;
let folder = Path::new("to-give/north-hospital");
fs::create_dir_all(folder)?;
let samples = [PathBuf::from("S-101.fastq"), PathBuf::from("S-102.fastq")];
let list = Delivery::at(folder, "run-17")?.pack("run-17", "north-hospital", &samples, &key)?;
println!("the line to tell on the phone: {}", hex::encode(&list.line));
```

Then the centre waits for the hospitals:

```rust,ignore
let hospitals = PeopleInFolder::new("hospitals")?;
let door = Door::new(PURPOSE, OwnKey::from_file("centre-call.secret")?, hospitals)?;
let listener = TcpListener::bind("0.0.0.0:7800")?;
serve(&listener, &Arc::new(door), |caller, hospital| {
    let answered = hospital.and_then(|mut one| answer_a_hospital(Path::new("to-give"), &mut one));
    if let Err(why) = answered {
        println!("{caller}: {why}");
    }
})?;
```

And at the hospital. When the line falls, call again with the same shelf: the blocks that came are kept. In the place of `None`, `Some(&line)`, the line that the centre told on the phone:

```rust,ignore
let public_key = read_public_key(Path::new("centre.public"))?;
let shelf = Shelf::open(Path::new("received"), ("run-17", "north-hospital"), &public_key)?;
let caller = Caller::new(PURPOSE, OwnKey::from_file("north-hospital.secret")?);
let mut line = caller.call("centre.example:7800", &read_person("centre-call.public")?)?;
let taken = shelf.take_from(&mut line, None).map_err(|why| why.to_string())?;
line.hang_up().ok(); // everything came: a goodbye that is lost changes nothing
println!("{} blocks came, {} were refused", taken.blocks, taken.refused.len());
```

**4. Tell the line by another way**: on the phone, on the paper that goes with the invoice. A delivery of last month was signed too: this line is what tells them apart.

**5. Give a sample a number, and never the name of a person.** The name of its file is written in the list.

### Good to know

- The program says that these reads are those that the centre packed under this number. Whether the right tube was in the machine, only the laboratory knows.
- A read is four lines, with `+` alone on the third one, and ends of line of one byte. An older file repeats the name after the `+`: take it off with `sed '3~4s/.*/+/'` (GNU sed), or the program says at which line it stops.
- A file that was cut on its way from the sequencer is refused when it is packed, with its line.
- `reads` checks and opens the blocks of one sample alone, and gives its file back to the byte.
- `take` reads what is here before it asks: count some minutes for a terabyte. Nothing is lost if you stop it.
- The files are for their owner alone on a system that knows owners. Give the program an account of its own, and a disk that is encrypted.
- The rules on the data of patients ask for more than a closed line: who may read, until when, and in which country. This program answers none of it.

## Count each ticket once, and sign the evening

![A till sends its ticket twice and the stock moves once; the evening is signed, and a day that the manager lowers shows.](till-closing/cover.svg)

**The situation.** A bookshop has three tills, 4,000 articles, gift cards and a point for each euro. A till that loses the network sends its ticket again, and the lamp leaves the stock twice. The power goes between the payment and the points, and Ada has paid with a card that is full again the next morning. And in six years an inspector comes with one question: is the total of that Tuesday the one of that Tuesday? The manager has the computer and its password.

**How it works.** A ticket is one step. Every row that it names, the article, the card, the customer, goes out of the ledger and comes back changed, with the number of the ticket, or nothing moves: a ticket that comes again finds its number and is refused, and so is one that does not balance to the cent. In the evening, the totals of the day and a fingerprint of every row make a page. A key that the manager does not have signs it, and each page holds the one before.

**In thirty years**: a closing still shows a change, and proves who signed it. The pages hold one another by SHA-256, and the signatures of SHRINCS rest on it too: as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. The ledger on its disk is not encrypted: whoever has the folder reads the stock and the points. It has the SHA-256 of each gift card and not its code; a code is as hard to find as it is long, so take those of [gift-cards](../utxo-store/README.md#sell-gift-cards-that-never-pay-twice), 160 random bits.

![Tickets of three tills, some sent twice: each one is one step on the stock, the cards and the points, and the evening is signed; the same ticket again and a closing that somebody changed are refused.](till-closing/drawing.svg)

### Try it

Without a word more, the program plays two days, then the manager, who would like the first one to have sold less:

```sh
till-closing
```

```text
ticket R-1: taken, step 1, 0 cents sold, 0 returned
ticket T1-1: taken, step 2, 8998 cents sold, 0 returned
ticket T1-1: REFUSED, ticket T1-1 came before: nothing was done again
ticket T1-2: REFUSED, lamp: 8 in stock, and 9 asked
ticket T1-3: REFUSED, the ticket does not balance: 1500 cents owed, 1499 paid
ticket T1-4: taken, step 3, 1500 cents sold, 0 returned
day 1 is closed: 3 tickets, 10498 cents sold, 0 returned
ticket T2-1: taken, step 5, 0 cents sold, 1999 returned
day 2 is closed: 1 ticket, 0 cents sold, 1999 returned
the inspector, with the public key:      the ledger is as closing 2 signed it
the manager lowers the first day:         closing 1: BAD, it was changed, or was not signed by this key
puts the second closing in its place:     closing 1: BAD, it is page 2 in its place
signs it again with a key of their own:   closing 1: BAD, it was changed, or was not signed by this key
puts back the ledger of the first morning: the ledger is NOT the one that closing 2 signed: a row was changed outside a ticket, or an older ledger was put back
```

Now for real. A key, a delivery, and the tickets of the day, which are in the folder of the recipe:

```sh
till-closing keygen shop.secret shop.public
till-closing begin my-shop shop.public
till-closing take my-shop trades/till-closing/sample/delivery.txt
till-closing take my-shop trades/till-closing/sample/tickets.txt
```

```text
shop.secret: keep it for yourself
shop.public: give it to those who verify
my-shop: closed by the key of shop.public, and by no other
ticket R-1: taken, step 1, 0 cents sold, 0 returned
ticket T1-1: taken, step 2, 8998 cents sold, 0 returned
ticket T1-1: REFUSED, ticket T1-1 came before: nothing was done again
ticket T1-2: REFUSED, lamp: 8 in stock, and 9 asked
ticket T1-3: REFUSED, the ticket does not balance: 1500 cents owed, 1499 paid
ticket T1-4: taken, step 3, 1500 cents sold, 0 returned
2 tickets refused
```

The second ticket is the first one, sent again. The third sells nine lamps when eight are left, and the fourth is one cent short: for these two, the command ends with 1. A ticket that came before, line for line, is no fault. Other lines under a number that was taken are one: `came before with other lines`. Then close the day, and check it as the inspector will, with the public key alone:

```sh
till-closing close my-shop shop.secret
till-closing check my-shop shop.public
```

```text
day 1 is closed: 3 tickets, 10498 cents sold, 0 returned
closing 1, seal 4066f660e719d0eb0f308f91ba8d3ef860d5ee062cb11c9ca016f94dc767bece
day 2 is open
closing 1: day 1, 3 tickets, 10498 cents sold
the ledger is as closing 1 signed it
the last seal is 4066f660e719d0eb0f308f91ba8d3ef860d5ee062cb11c9ca016f94dc767bece: compare it with the one that you kept
```

The seal is the SHA-256 of the page without its signature: the same tickets give the same one. Keep it somewhere else, on paper or with your accountant.

### In your project

**In one command:** [`cookbook add till-closing`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-utxo-store bitcoin2050-primitives getrandom
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
```

**2. Copy [till.rs](till-closing/till.rs), [things.rs](../utxo-store/shared/things.rs) and [counted.rs](../compact-encoding/shared/counted.rs) in your folder `src`.** A ticket reads every row that it names in one call, plays its lines on what they hold, and puts everything back in one step:

```rust
/// Takes a ticket: one step, on the disk before this returns. Refused, it changes nothing.
pub fn take(&mut self, ticket: &Ticket) -> Result<Taken, Refusal> {
    let mut touched = self.touched_by(ticket)?;
    if let Some(row) = self.things.get(&key(Kind::Ticket, &ticket.number))? {
        // A ledger of before has the number alone: such a ticket passes for the same one, as it did.
        let is_of_before = row.text == row_of_ticket_before(&ticket.number);
        let is_the_same = is_of_before || row.text.ends_with(&ticket.print());
        let why = if is_the_same { Refusal::Known } else { Refusal::OtherLines };
        return Err(why(ticket.number.clone()));
    }
    let mut sums = Sums::default();
    for line in &ticket.lines {
        play(line, &mut touched, &mut sums)?;
    }
    // …
```

Your own rules go in `play`: a price that the till may not go under, an article that is sold by weight.

At the top of your `main.rs`:

```rust,ignore
mod counted;
mod files;
mod held_file;
mod keys;
mod signed_pages;
mod things;
mod till;

use std::path::Path;

use keys::{read_secret_key, structure_of_keys};
use signed_pages::Binder;
use till::{Refusal, Ticket, Till};

const CLOSINGS: &str = "closings";
const OWNER: &str = "shop";
const LEDGER: &str = "ledger";
```

**3. Call it from your till**, as [main.rs](till-closing/main.rs) does. Open the ledger once, when your program starts:

```rust,ignore
let shop = Path::new("my-shop");
let mut till = Till::open_or_make(&shop.join(LEDGER))?;
```

A ticket is a text: its number, then a line for each thing. The one of a customer who takes two lamps at 19.99, puts 50.00 on a gift card, pays in cash, and earns 89 points:

```rust,ignore
let ticket = Ticket::read("ticket T1-1\nsell lamp 2 1999\nload K7QM-3F0T-9XBA-52WE 5000\ncash 8998\npoints ada +89\n");
match ticket.and_then(|ticket| till.take(&ticket)) {
    Ok(taken) => println!("taken, step {}, {} cents sold", taken.step, taken.sold_cents),
    Err(Refusal::Failed(why)) => return Err(why.into()), // the disk: open the ledger again
    Err(refusal) => println!("REFUSED, {refusal}"),
}
```

| A line | What it does |
| --- | --- |
| `receive lamp 10` | ten lamps come in the stock |
| `sell lamp 2 1999`, `return lamp 1 1999` | two leave at 19.99 each, one comes back |
| `load <code> 5000`, `card <code> 1400` | puts 50.00 on a gift card, pays 14.00 with it |
| `cash 8998`, `change 1999` | cash that comes in, cash that goes out |
| `points ada +89`, `points ada -89` | she earns 89 points, she pays 0.89 with them |

What is sold and what pays it must be equal, to the cent. Print the number of the step on the receipt: it is what you ask for, the day when a disk fails.

**4. Sign the evening.** Copy [signed_pages.rs](shared/signed_pages.rs), with [files.rs](../shrincs/shared/files.rs), [keys.rs](../shrincs/shared/keys.rs) and [held_file.rs](../zstd/shared/held_file.rs), and write your own words in the place of `signed pages of my-company v1`: a signature made for your closings is then good for nothing else. The program of the till holds the ledger, and no other one can close the day while it runs. So it closes the day itself, when the shop shuts:

```rust,ignore
let secret_key = read_secret_key(Path::new("shop.secret"), structure_of_keys()?)?;
```

The first time, `begin_with_key(&shop.join(CLOSINGS), &secret_key.public_key().to_bytes())?` says that no other key closes this shop. Then, each evening, with the `till` that is open since the morning. The page is on the disk before the next day opens:

```rust
let mut binder = Binder::open(&shop.join(CLOSINGS), OWNER)?;
let seal = binder.add(till.closing()?.as_bytes(), &secret_key)?;
let next = till.next_day()?;
```

**5. The key is on another computer?** Stop the program of the till each evening, and close the day from there, by hand or with `cron`. As long as the till runs, `close` answers `another program is using this folder`, ends with 1, and signs nothing. Put the program where `cron` finds it:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-trades --bin till-closing
sudo cp ~/.cargo/bin/till-closing /usr/local/bin/
```

Then, with `sudo crontab -e`, at an hour when no till is open:

```text
55 23 * * * /usr/local/bin/till-closing close /var/lib/shop /root/shop.secret
```

After the first evening, `till-closing check /var/lib/shop shop.public` counts one day that is closed.

### Good to know

- **A file whose last line has no end is refused**, and nothing of it is kept: the till may still be writing it, or a copy was cut, and `+1` in the place of `+19` would pass for the true number. An editor left the end out? Add an empty line.
- **Say whose key closes the shop, before its first evening**, with `begin`: a `cron` that has the key of another shop is then told `this is not the key that signs here`, that very evening, and the day stays open. Without it, the first closing decides.
- The key that signs is not the manager's. Keep `shop.secret` on another computer, that mounts the folder of the shop in the evening, or with whoever keeps the accounts. The inspector needs `shop.public`, and gets it from you, not from the shop.
- Whoever removes the last closing, or every one of them, leaves a ledger that is too far, and `check` says so. Whoever removes the last three and puts back the ledger of that evening leaves nothing that shows it. So `close` prints a seal, and `check` says the last one that it has: keep yours somewhere else, and compare.
- A signature takes a twentieth of a second with the instructions of the processor, and a third of a second without. It has 5,777 bytes: a year of evenings is 2 MB.
- Between two closings, a row that somebody changes in the folder with another program is seen at the next `check` only if no ticket came since. A ledger that is older than a closing is always seen: it knows fewer tickets than were signed.
- After a power cut between the page and the next day, the day is signed and still open. The next closing signs it again, with what came since: the binder then has two pages for that day, and the last one counts. `check` shows both: whoever reads them asks what happened that evening.
- The tickets themselves are not kept here: the ledger remembers their numbers, and what they left. Keep the files that the tills send, a folder for each day, and sign them with [signed-folder](../shrincs/README.md#sign-a-whole-folder) if the law of your country asks for them.
- Each till has numbers of its own, `T1-`, `T2-`. When a ticket `came before with other lines`, look at both: another sale takes another number, and a ticket whose first copy was cut on the way is put right by a ticket for the difference.
- One program at a time has the ledger. Three tills send their tickets to the one that has it, as [sell-seats](../utxo-store/README.md#sell-the-seats-when-everybody-comes-at-once) takes its buyers.
- The amounts are whole cents, and a point pays one cent: change `play` for another rule. An empty gift card is forgotten; an article and a customer stay at zero.
- The crate behind the ledger is under the GNU AGPL: read [what it asks](../README.md#license) before you put it in a till that you sell.
