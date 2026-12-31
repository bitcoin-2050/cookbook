# Several crates, one product: five programs

A backup that proves what it is, a door that knows who is calling, stations that lose nothing when the network is down: one crate compresses, another signs, a third carries messages, and a product needs several. These five are whole, each ready to take home.

**Its speed**: `safe-backup` packs, signs, locks and reads back a folder of 250 MB in 0.71 s on ARM, 8.8× faster than `tar` and `gzip`, which neither sign nor lock; on x86-64, 3.5×. [All the measures](#how-fast).

**Against a quantum computer**: the signature of a backup is that of SHRINCS (BIP 363, still a draft). It rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. Its lock is a secret key of 256 bits, with no public key that such a computer could start from. The calls of `remote-switch` and of `weather-stations` take their secret from ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519. The last two programs keep no secret, and sign nothing: they read payments of Bitcoin, whose signatures such a computer would forge.

## Before you start

**You want one of them alone?** [`cookbook take safe-backup`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes two minutes, and a C compiler: the crate `p2p` has a small part in C. `sudo apt install build-essential` on Debian or Ubuntu, `xcode-select --install` on a Mac, the Build Tools of Visual Studio on Windows. `safe-backup` calls nobody: taken alone, it needs none.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-together -p cookbook-p2p -p cookbook-private-line
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `safe-backup`, `remote-switch`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, which has files to try in `sample`. `regtest` is a Bitcoin network for tests, made of machines of yours: with a node of the real one, say `mainnet`. The programs of two other pages help to try them: one of [`p2p`](../p2p/README.md) plays a Bitcoin node, and one of [`private-line`](../private-line/README.md) attacks your calls.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

`Address already in use`? Another program has this port on your computer. Take another number, 5577 for example, in each command that names it.

## What do you have?

| You have | Take | In thirty years | With our crates |
| --- | --- | --- | --- |
| a backup that must last thirty years | [safe-backup](#keep-a-backup-for-thirty-years) | still signed, still closed | `zstd`, `shrincs`, `primitives` |
| a door, a pump or a machine to command from afar | [remote-switch](#open-a-door-from-afar) | closed, even if a key is found one day | `private-line` |
| sensors where the network comes and goes | [weather-stations](#measure-where-the-network-comes-and-goes) | closed, even if a key is found one day | `private-line`, `compact-encoding`, `zstd` |
| a shop that takes bitcoins | [shop-watch](#know-which-orders-are-paid) | nothing is secret | `p2p`, `consensus`, `primitives` |
| new blocks to keep, for years | [archive-new-blocks](#keep-every-new-block) | nothing is secret | `p2p`, `block-codec`, `primitives` |

Some crates of others come with them, for the random bytes, the lock or the archives: the steps of each recipe name them all.

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| a backup of 250 MB: packed, signed and locked | **0.71 s**, instead of 6.23 s with tar and gzip, neither signed nor locked | **1.80 s**, instead of 9.88 s with tar and gzip, neither signed nor locked |
| the same, against the usual tools that sign and lock too | 0.75 s, the same as with tar, zstd on all processors, AES and ECDSA | 1.84 s, and 1.15 s with tar, zstd on all processors, AES and ECDSA |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py together`. It builds what it needs.

Where the usual tool is ahead:

- **The same, against the usual tools that sign and lock too**: Half a second there goes to reading the backup back from the disk and checking every byte, before the program says that it is done. The signature takes a seventh of a second. The usual one is ECDSA, that a quantum computer would forge.

## Keep a backup for thirty years

![The photos of a family are signed and kept on three disks; thirty years later one command says which copy is good, and the brother who keeps one reads nothing.](safe-backup/cover.svg)

**The situation.** The photos of a family, the accounts of a company, the files of a trial. You have three copies: a disk at home, another at the office, the third at your brother's. In thirty years, somebody opens the drawer and asks two questions: is this copy still good, and is it really ours? And today, a third one: can your brother read the accounts?

**How it works.** The folder becomes one compressed file, signed with your key, with its label and its date. A disk loses a bit now and then, and says nothing: `check` reads the whole file and tells you, while another copy is still good. The copy that goes to somebody else has a lock too, and they can check it without being able to read it.

**In thirty years**: still proves who signed, and a locked one is still closed. The signature rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one, or to open the lock without its key, 32 bytes at random that you give to nobody. SHRINCS (BIP 363) is still a draft, and no standard of NIST: it aims at the first of its [five levels](../shrincs/README.md). The date in the signature is that of the clock of whoever signed.

![A folder is compressed and signed in one file; thirty years later, one command says whether it is whole, yours and the last one, and the copy of your brother is locked.](safe-backup/drawing.svg)

### Try it

Make a key, and save a folder:

```sh
safe-backup new-key backup.secret backup.public
safe-backup save backup.secret sample sample-safe.tar.zst "the sample, first copy"
```

```text
backup.secret: keep it for yourself
backup.public: put a copy beside each backup
sample-safe.tar.zst: signed, and read back
```

Check the copy, and take the folder out:

```sh
safe-backup check backup.public sample-safe.tar.zst
safe-backup restore backup.public sample-safe.tar.zst sample-again
```

Both say when it was made, in universal time:

```text
sample-safe.tar.zst: whole, signed as "the sample, first copy", made 2026-12-27T17:31:05Z
sample-again: "the sample, first copy", as it was on 2026-12-27T17:31:05Z
```

A backup of last year has a good signature too. Somebody puts it in the place of the last one, to hide what changed since? Give `check` the date of the last one, or its day. Here, the last one would be of 2030:

```sh
safe-backup check backup.public sample-safe.tar.zst 2030-01-01
```

It says so, and a script knows it, since its exit code is 1:

```text
sample-safe.tar.zst: this is an older backup, made 2026-12-27T17:31:05Z, before 2030-01-01
```

For the copy that leaves the house, make a lock, and give it as the last word:

```sh
safe-backup new-lock backup.lock
safe-backup save backup.secret sample sample-away.tar.zst "the sample, for my brother" backup.lock
```

```text
backup.lock: without it, a locked backup is lost: keep it in two places
sample-away.tar.zst: signed, and read back
```

`check` needs no lock, and says that there is one. `restore` needs it:

```sh
safe-backup check backup.public sample-away.tar.zst
safe-backup restore backup.public sample-away.tar.zst sample-home backup.lock
```

One photo is wanted, and not the forty thousand others? `list` says what is in a backup, and `take` gives one file of it, or one folder:

```sh
safe-backup save backup.secret sample sample-one.tar.zst "the sample, for one file"
safe-backup list backup.public sample-one.tar.zst
```

```text
sample-one.tar.zst: signed, and read back
.
…
utxo.json
```

```sh
safe-backup take backup.public sample-one.tar.zst utxo.json found
```

What is taken comes in a new folder, `found` here, at the place that it had: `found/utxo.json`. The whole backup is read and checked first, for one file too: with 80 GB, that is ten minutes on an ordinary disk.

### Three copies, once a year

Install the program for good. Rust comes from [rustup.rs](https://rustup.rs), then:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-together --bin safe-backup
sudo cp ~/.cargo/bin/safe-backup /usr/local/bin/
```

Save on each disk, and run `check` on each of them once a year, on the first of January for example, with `crontab -e`. The date is that of your last backup: change it there each time that you make one.

```text
0 9 1 1 * /usr/local/bin/safe-backup check /home/ana/backup.public /mnt/copy/photos.tar.zst 2026-12-27 || echo "take another copy"
```

One copy is damaged, or older than it should be? Copy a good one over it. That is all there is to do for thirty years, but for changing the disks.

### In your project

**In one command:** [`cookbook add safe-backup`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-zstd bitcoin2050-primitives getrandom tar filetime
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
cargo add chacha20poly1305@0.11 --no-default-features --features alloc,zeroize
cargo add sha2@0.11 --no-default-features
cargo add zeroize@1.8 --no-default-features --features alloc
cargo add hkdf@0.13
```

**2. Copy seven files in your folder `src`**: [backup.rs](safe-backup/backup.rs), which saves, checks and restores, [keys.rs](safe-backup/keys.rs), [lock.rs](safe-backup/lock.rs), [sealed.rs](shared/sealed.rs), which `lock.rs` calls, [days.rs](../zstd/shared/days.rs), which writes the date, and [files.rs](../shrincs/shared/files.rs), which writes a file whole, and never through a link that somebody put there. They need [held_file.rs](../zstd/shared/held_file.rs) too. This is what goes in a backup:

```rust
fn write_backup(
    secret_key: &SecretKey,
    folder: &Path,
    contents: &[PathBuf],
    file: &mut File,
    label: &str,
    lock: Option<&LockKey>,
) -> Result<(), Box<dyn Error>> {
    let mut seal = Seal {
        is_locked: lock.is_some(),
        archive_sha256: [0; SHA256_BYTES],
        made_at: timestamp_of(seconds_now()),
        label: label.to_owned(),
    };
    // The SHA-256 is known at the end only. Until then, zeros keep its place, and that of the signature.
    file.write_all(&seal.to_frame(&[0; SIGNATURE_BYTES])?)?;
    seal.archive_sha256 = write_hashed(folder, contents, file, lock)?;

    let signature = sign_stateless(&seal.to_bytes(), CONTEXT, secret_key, None)?;
    file.seek(SeekFrom::Start(0))?;
    Ok(file.write_all(&seal.to_frame(signature.as_bytes())?)?)
}
```

At the top of your `main.rs`:

```rust,ignore
extern crate alloc;

mod backup;
mod days;
mod files;
mod held_file;
mod keys;
mod lock;
mod sealed;

use std::path::Path;

use backup::{Date, check, restore, save};
use keys::{read, read_secret_key};
use lock::LockKey;
```

**3. Call it.** `None` in place of the lock makes a backup that is open. Show `left_out` to whoever saves: these files are not in it.

```rust,ignore
let secret_key = read_secret_key(Path::new("me.secret"))?;
let lock = LockKey::read(Path::new("home.lock"))?;
let (folder, backup) = (Path::new("photos"), Path::new("photos-2026-12.backup"));
let left_out = save(&secret_key, folder, backup, "photos", Some(&lock))?;
```

To get it back, with the public key alone. The backup knows its date, and `refuse_if_older_than` compares it with that of the last one that you made:

```rust,ignore
let checked = check(&read(Path::new("me.public"))?, Path::new("photos-2026-12.backup"))?;
checked.refuse_if_older_than(&Date::read("2026-12-27")?)?;
restore(checked, Path::new("photos-again"), Some(&lock))?;
```

The rest is in [main.rs](safe-backup/main.rs).

### Good to know

- **What the signature proves**: whoever has `backup.secret` saved this folder, under this label, at this date by the clock of their computer. No byte, no letter of the label and no digit of the date changes after that without being seen.
- **What it cannot know**: that you made another backup since. Only you do: this is why `check` takes a date. Keep this date where whoever holds the copies cannot change it: at home, in your `crontab`, or on paper.
- For a judge, the date is worth what your word is worth: whoever has the key sets their clock as they like. Send the SHA-256 of the backup the same day, `sha256sum photos.tar.zst`, to somebody who does not depend on you, and keep their answer.
- This program is lost in thirty years? The signature is in a part of the file that other programs skip: `zstd -dc sample-safe.tar.zst | tar -x` takes everything out of an open backup. A locked one needs this program, or its source.
- And to check the signature without this program: the file starts with 8 bytes of zstd, then `SAFEBAK2`, or `SAFELOK2` when there is a lock, the SHA-256 of all that comes after the signature (32 bytes), the date (20 letters), the label, and the signature (5,777 bytes). What is signed goes from `SAFEBAK2` to the end of the label, under the context `safe-backup v2`, with the stateless signature of SHRINCS, version 0.2.0 of BIP 363. Keep the source of [`bitcoin2050-shrincs`](https://github.com/bitcoin-2050/shrincs-rs) beside the backups: a later draft may change.
- Somebody stole `backup.secret`? They sign in your name from then on, with the date that they like. Make another key, sign what you still have under it, and tell those who check to take the new `backup.public`. [A main key in a safe](../shrincs/README.md#change-a-key-that-was-stolen) lets you name the new one in a way that they can check too.
- Keep `backup.secret` apart from the backups: whoever has it signs in your name.
- Your brother sees the label, the date and the size of the file. Do not write a secret in the label.
- What comes back: names, contents, symbolic links, rights and dates, to the last digit of a second. The owner is whoever takes it out. A pipe, a socket or a device holds nothing, and stays out: `save` names it.
- A file that cannot be read stops the backup before it starts, and is named, `accounts/2024.ods: Permission denied`, with those like it. Beyond twenty, the others are counted. One that a program is still writing, a log for example, is saved as it was when its turn came. For a database that runs, save the file that it exports.
- An open backup is for your account alone (`600`), since whoever reads the file reads the photos. A locked one is readable by all the accounts of the computer (`644`): it is closed already, and your brother, or the program that sends it to a cloud, must be able to take it. For you alone all the same? `chmod 600 sample-away.tar.zst`.
- A backup each night, and the last fourteen kept? That is [backup-folder](../zstd/README.md#save-a-folder-every-night-on-a-disk-that-is-not-yours).
- Nothing is opened before it is checked, and nothing of yours is written over. If the power fails, `save` starts again by itself. A `restore` that was cut leaves a folder that ends in `.unfinished`: remove it, and start again.

## Open a door from afar

![Ana opens the garage from the office; a thief who recorded her order and says it again opens nothing.](remote-switch/cover.svg)

**The situation.** A garage door, a pump at the end of a field, a machine to stop on Sunday. You want to command it from your computer, at home or at the office. The order crosses the internet, and somebody on the way could learn it, keep it, and let it go when you are on holiday: that is how cars are stolen, with a small box that records their key.

**An order may come fifteen seconds late, and still be obeyed.** Somebody who holds the line can keep it for that long, and a bad network too. For a pump it is nothing. For the arm of a crane, a press or a gate above somebody, a movement that comes when nobody expects it any more is an accident: do not command it from where you do not see it, and lower two constants of [switch.rs](remote-switch/switch.rs), `TIME_TO_COME_IN`, ten seconds, and `TIME_TO_ORDER`, five. With three and one, an order is obeyed within four seconds, or never. Try it with your own computers: the first order of the day waits for a signature, which may take a second on a small one. When that takes all the time, the order is not given, the program says it, and the next one goes.

**How it works.** The switch has a key, and so has each person. At each call, the switch proves who it is, then the person does. The secrets are made for this call alone, and an order that somebody recorded is worth nothing in another one. [This page](../private-line/README.md#who-is-at-the-other-end) says how. What if they keep the real one, that the switch has not heard yet? They can make it late, by fifteen seconds at most. Ana's program waits ten seconds to be let in, then gives up, and the order is never given. Once it has let her in, the switch waits for her order five seconds by its own clock, then hangs up. And the last order that she types counts: after `off`, the switch refuses an older `on`, even one second later.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM and X25519, or take the secrets from one of the two computers during the call. The signatures rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![An order crosses the internet, signed and encrypted; only those that you chose may open the door.](remote-switch/drawing.svg)

### Try it

Make keys for the switch and for Ana. Her public key goes in the folder of those who may come in:

```sh
mkdir -p door/people
remote-switch new-keys door/switch
remote-switch new-keys door/ana
cp door/ana.public door/people
remote-switch serve 127.0.0.1:5566 door/switch.secret door/people door/pump.state
```

In another terminal, Ana, who was given `switch.public`:

```sh
remote-switch ask 127.0.0.1:5566 door/ana.secret door/switch.public on
```

She reads `on`, the order that was done, and the switch writes `ana: on`. With `off`, she stops the pump; with `state`, she only looks. Here the switch writes the last order in the file `door/pump.state`; [below](#on-a-raspberry-pi-with-a-relay), it moves a relay.

Now somebody on the line records her next order, and gives it again:

```sh
attack-a-call replay 127.0.0.1:7200 127.0.0.1:5566
```

```sh
remote-switch ask 127.0.0.1:7200 door/ana.secret door/switch.public off
```

The switch obeyed once. On its screen, the recorded call is refused before it could ask for anything:

```text
waiting for orders on 127.0.0.1:5566
ana: on
ana: off
127.0.0.1:55901: this was changed on the way, or was not made for this call
```

And if somebody answers in the place of the switch? They have a key too, their own, and a folder where Ana may come in. In a third terminal:

```sh
remote-switch new-keys door/thief
remote-switch serve 127.0.0.1:7201 door/thief.secret door/people door/thief.state
```

Ana calls there:

```sh
remote-switch ask 127.0.0.1:7201 door/ana.secret door/switch.public on
```

She is told before she gives her order:

```text
another key answers, or a program of another name, or somebody stands in the middle
```

The thief has not even learnt who called. Whoever stands between the two and speaks to each fares no better: they have to show the key of the switch, and have only their own.

Somebody who keeps the order for ten seconds gets a line in the journal, with her name, and nothing moves:

```text
ana: no order: the other end says nothing any more
```

### On a Raspberry Pi, with a relay

**1. Install it** on the Raspberry Pi, and on the computer of each person. Rust comes from [rustup.rs](https://rustup.rs), then:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-together --bin remote-switch
```

**2. Make the keys**, each on the computer that uses it, and exchange the public ones.

**3. Connect the relay.** Its input goes on a pin, 17 for example. The switch gives each order to a command of yours, with `on`, `off` or `state` as its last word. For a pump, it is this small script, [turn-pump](remote-switch/turn-pump). Put it in `/usr/local/bin/turn-pump`, then `sudo chmod +x` it:

```text
#!/bin/sh
# For remote-switch: a relay on pin 17 runs the pump as long as it is on.
is_high() {
    case "$(pinctrl get "$1")" in
        *'| hi'*) return 0 ;;
        *'| lo'*) return 1 ;;
        *) exit 2 ;; # nobody knows: not on, and not off
    esac
}

case "$1" in
    on) pinctrl set 17 op dh ;;
    off) pinctrl set 17 op dl ;;
    state) is_high 17 ;;
esac
```

A garage door has one button, that opens it and closes it in turn. For it, take [turn-door](remote-switch/turn-door): it pushes the button for half a second, and only when a contact says that the door is not there yet. So `on` given twice does not close it again. `off` answers once the contact says that the door is closed, and `on` after `travel`, the time that yours may take, 25 seconds: a push would stop a door that still moves, so the next order waits. An error means that something stopped it: look, and give `off` again. Try both with a lamp on the relay first.

**4. Start it with the machine**, with a file `/etc/systemd/system/remote-switch.service`:

```text
[Unit]
Description=The pump at the end of the field
After=network.target

[Service]
ExecStart=/home/pi/.cargo/bin/remote-switch serve 0.0.0.0:5566 /home/pi/switch.secret /home/pi/people run /usr/local/bin/turn-pump
User=pi
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
```

Then `sudo systemctl enable --now remote-switch`. Who opened the door, and when? `journalctl -u remote-switch` has a line for each order.

**5. Let the calls in**: in your router, send the port 5566 to the Raspberry Pi.

### In your project

**In one command:** [`cookbook add remote-switch`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-private-line --features fast-signatures
```

After `cookbook add` too, give this line to your project: the door and the keys, that your own program names in the step 3, are of this crate.

**2. Copy four files in your folder `src`**: [switch.rs](remote-switch/switch.rs), which takes the orders, and the two that it calls, [whole_file.rs](shared/whole_file.rs) and [on_screen.rs](../private-line/shared/on_screen.rs). They need [held_file.rs](../zstd/shared/held_file.rs) too. Here an order that is older than the last one is stopped:

```rust
fn turn(&self, order: Order, call: u64) -> Result<Order, String> {
    let mut last_call = self.last_call.lock().unwrap_or_else(PoisonError::into_inner);
    if order != Order::State {
        if call < *last_call {
            return Err("a newer order was obeyed meanwhile".to_owned());
        }
        *last_call = call;
    }
    match &self.target {
        Target::File(file) => turn_in_file(file, order),
        Target::Command(words) => run_command(words, order),
    }
}
```

What is switched is a `Target`: a file, a command, or what you add there.

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod on_screen;
mod switch;
mod whole_file;

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use bitcoin2050_private_line::{Door, OwnKey, PeopleInFolder, read_person, serve};

use switch::{Order, PURPOSE, Switch, Target, ask};
```

**3. Call it.** The switch waits for orders, a thread for each person. `people` is the folder of the public keys of those who may:

```rust,ignore
let people = PeopleInFolder::new(Path::new("people"))?;
let door = Door::new(PURPOSE, OwnKey::from_file("switch.secret")?, people)?;
let listener = TcpListener::bind("127.0.0.1:5566")?;
let switch = Switch::new(Target::File("pump.state".into()));
serve(&listener, &Arc::new(door), move |caller, person| match person {
    Ok(person) => switch.obey(person, |line| println!("{line}")),
    Err(error) => println!("{caller}: {error}"),
})?;
```

`Target::Command` takes a command of yours instead of a file. And in the program of a person, this gives an order, and shows what the switch answers:

```rust,ignore
let switch = read_person(Path::new("switch.public"))?;
match ask("127.0.0.1:5566", Path::new("ana.secret"), &switch, Order::On) {
    Ok(state) => println!("{state}"),
    Err(error) => eprintln!("{error}"), // "the other end does not let us in"
}
```

`Order::called` reads the word that somebody typed. The whole program is in [main.rs](remote-switch/main.rs).

### Good to know

- The door opens for whoever has the key of Ana, as with a key of metal. She loses her computer? Remove `ana.public`: from the next call on, whoever has it is a stranger. To let Ben in, add `ben.public` to the folder.
- **On the computer that calls**, that of Ana, beside `ana.secret`, comes `ana.day-….secret`: the keys that a program signs once or twice a day, in a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and in five to seven times as long without it. Keep both files out of your copies. The one that waits for the calls has `switch.secret` alone.
- The switch does not let her in? Her program gives up after ten seconds and says so, and this order will never be given. She may also stop it, or type another order, which takes its place: a file beside her key, `ana.secret.last-order`, tells her program which one is the last.
- She stops her program once she was let in, before the answer? Her order may still be obeyed within five seconds, and a door needs some more to get there. `state` tells.
- Two people, or one with two computers, may give two orders in the same seconds. The last one whom the switch let in has the last word.
- Somebody who holds the line can always cut it: then nothing moves, and she is told that no answer came. They cannot open the door, nor say that it is closed when it is not.
- Say `on` and `off`, and never "the other way round": when the answer is lost on the way, you may give the same order again.
- After a power cut, the relay is off, and `state` says so: nothing starts by itself.
- Made to resist quantum computers: the secret of each call comes out of ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519, and the signatures are those of SHRINCS. See [what such a computer would see](../private-line/README.md#what-a-quantum-computer-would-see).

## Measure where the network comes and goes

![A weather station keeps every measure while the network is away and sends them all when it is back.](weather-stations/cover.svg)

**The situation.** A weather station on a hill, meters in a cellar, sensors on a truck. The network is there an hour a day, and no measure may be lost: a farmer decides with them when to spray, and an insurance asks for them after the hail. Nobody else should read them, and above all nobody should send false ones.

**How it works.** The station measures every second and keeps a small packed file for each minute. When the office answers, it sends what waits, and a file leaves the station once the office has it on its disk, never before. Stop it when you like, for a new version for example: it finds the measures of the minute that it had begun.

**What it costs on the line**: a call takes 19 KB for its keys and its signatures, whatever it brings. A call each minute is 27 MB a day, and 3 MB with a batch every ten minutes. That is nothing for a cable or a telephone. For a satellite that bills each message, take [ship-report](../small-devices/README.md#report-from-the-sea-and-pay-for-three-times-fewer-messages): 21 messages of 340 bytes for a week.

**In thirty years**: still closed, on the line. To open a call that was recorded, somebody must break both ML-KEM and X25519, or take the secrets from one of the two computers during the call. In the folder of the office, the measures are ordinary files, neither closed nor signed: [seal them](../block-files/README.md#show-that-your-files-have-not-changed) if somebody may doubt them one day.

![A station keeps its measures while the network is down, and sends them, signed and encrypted, when it is back.](weather-stations/drawing.svg)

### Try it

The office and the station each have keys, and the office has a folder with those of its stations. Start the station alone, without any office:

```sh
mkdir -p weather/stations
weather-stations new-keys weather/office
weather-stations new-keys weather/hill-1
cp weather/hill-1.public weather/stations
weather-stations station 127.0.0.1:5567 weather/hill-1.secret weather/office.public weather/waiting
```

After a minute, it says that a batch waits:

```text
measuring: the first batch is ready in a minute
batches waiting here: 1, 127.0.0.1:5567: connection refused
```

Now open the office, in another terminal. The station calls again within a minute, and everything leaves:

```sh
weather-stations office 127.0.0.1:5567 weather/office.secret weather/stations weather/measures
```

In a third one, look at the measures, exactly as they were:

```sh
weather-stations show weather/measures hill-1
```

Its first lines:

```text
time_ms,wind_cm_per_s,temperature_c_x100,pressure_pa
1798327626939,428,165,101307
1798327627949,410,162,101306
1798327628949,412,162,101306
```

A moment without any measure, a station that was off for example, is told below the table. So is a batch that the disk of the office has damaged since: its file is named, the others are shown, and the command ends with 1.

### In your project

**In one command:** [`cookbook add weather-stations`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-compact-encoding bitcoin2050-zstd bitcoin2050-primitives
cargo add bitcoin2050-private-line --features fast-signatures
```

After `cookbook add` too, give the last line to your project: the caller and the keys, that your own program names in the step 4, are of this crate.

**2. Copy the files of each side in its folder `src`**, as steps 4 and 5 say. Both have the same [batch.rs](weather-stations/batch.rs).

**3. Say what you measure.** Your columns are in `batch.rs`, in whole numbers so that they come back exactly:

```rust
pub const COLUMNS: [&str; 4] = ["time_ms", "wind_cm_per_s", "temperature_c_x100", "pressure_pa"];
```

The first one stays the time, in milliseconds. With other columns, change two more lines of the same file: `FORMAT_VERSION`, so that a batch of before is never read as one of today, and `PURPOSE`, the name that both ends give, so that a station and an office of two versions refuse each other.

**4. Start the station.** Copy [station.rs](weather-stations/station.rs), `batch.rs`, [nodes.rs](../p2p/shared/nodes.rs), [whole_file.rs](shared/whole_file.rs), [leftovers.rs](shared/leftovers.rs) and [held_file.rs](../zstd/shared/held_file.rs) in its folder `src`.

At the top of the `main.rs` of the station:

```rust,ignore
mod batch;
mod held_file;
mod leftovers;
mod nodes;
mod station;
mod whole_file;

use std::path::{Path, PathBuf};
use std::thread;

use bitcoin2050_private_line::{Caller, OwnKey, read_person};

use batch::{Measure, PURPOSE, folder_for_us_alone};
use station::{Station, measure_for_ever, send_for_ever};
```

This function reads your instruments. It gets the time in milliseconds, and gives one number for each column, the time first:

```rust,ignore
fn measure(time_ms: i64) -> Measure {
    [time_ms, 420, 1_850, 101_325] // yours: the wind, the temperature and the pressure
}
```

The station holds its folder, that `folder_for_us_alone` makes: a second one started by mistake says so. One thread sends, and the other goes on measuring whatever happens to the network:

```rust,ignore
let folder = Path::new("waiting");
let _held = folder_for_us_alone(folder)?;
let station = Station {
    address: "203.0.113.7:7300".to_owned(),
    caller: Caller::new(PURPOSE, OwnKey::from_file("station-1.secret")?),
    office: read_person(Path::new("office.public"))?,
    folder: PathBuf::from(folder),
};
thread::spawn(move || send_for_ever(&station));
measure_for_ever(folder, measure)?;
```

**5. Start the office.** Copy [office.rs](weather-stations/office.rs), `batch.rs`, [nodes.rs](../p2p/shared/nodes.rs), [whole_file.rs](shared/whole_file.rs), [leftovers.rs](shared/leftovers.rs) and [held_file.rs](../zstd/shared/held_file.rs) in its folder `src`.

At the top of the `main.rs` of the office:

```rust,ignore
mod batch;
mod held_file;
mod leftovers;
mod nodes;
mod office;
mod whole_file;

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use bitcoin2050_private_line::{Door, OwnKey, PeopleInFolder, serve};

use batch::{PURPOSE, folder_for_us_alone};
use office::Office;
```

It answers the stations whose public keys are in the folder `stations`, a thread for each:

```rust,ignore
let folder = Path::new("measures");
let _held = folder_for_us_alone(folder)?;
let office = Office::in_folder(folder);
office.remove_leftovers()?;
let stations = PeopleInFolder::new(Path::new("stations"))?;
let door = Door::new(PURPOSE, OwnKey::from_file("office.secret")?, stations)?;
let listener = TcpListener::bind("0.0.0.0:7300")?;
serve(&listener, &Arc::new(door), move |caller, station| {
    match station.and_then(|station| office.take_batches(station)) {
        Ok(line) => println!("{line}"),
        Err(error) => println!("{caller}: {error}"),
    }
})?;
```

**6. Keep the measures where you like**, in your database for example: `keep`, in `office.rs`, writes a file for each minute. The two ends are in [main.rs](weather-stations/main.rs).

### Good to know

- Made to resist quantum computers: the secret of each call comes out of ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519, and the signatures are those of SHRINCS. See [what such a computer would see](../private-line/README.md#what-a-quantum-computer-would-see).
- Beside `hill-1.secret` comes `hill-1.day-….secret`: the keys that a program signs once or twice a day, in a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and in five to seven times as long without it. Keep both files out of your copies.
- A day of one station, 86,400 lines, is 2.5 MB as this table and 420 KB in its batches. A wind of 387 after one of 426 is written as -39, in one byte; then zstd finds what repeats.
- A batch every ten minutes, on a line that you pay by the megabyte? Put 600 in `MEASURES_PER_BATCH`.
- The disk of the office is full? It says "later", and the station keeps everything. A batch that is damaged is put aside, with the ending `.refused`, for somebody to look at, and the others do not wait behind it. One that a worn memory card no longer gives stays where it is: the station says so, sends the others, and tries that one again at each call.
- If the answer of the office is lost, the batch is sent again, and kept once. A power cut costs the last minute at most. The zeros that it leaves in the file of this minute are never taken for measures: 0.00 °C, signed, would be a cold room that has thawed. The name of a batch has its time and the start of its SHA-256: two minutes to which a wrong clock gives one time are both kept.
- A Raspberry Pi has no clock that runs without power: after a cut, its time is wrong until the network is back, and so are the times of the measures. Where the network is rare, add a clock module, a DS3231 for example. With more than ten hours between the clocks, the office and the station refuse each other.
- A station is stolen? Remove its public key from the folder `stations`. What it sent before stays closed to the thief; what still waited on its disk does not.
- The station and the office each hold their folder: a second one started by mistake says so, and stops.

## Know which orders are paid

![A shop knows by itself which orders are paid in bitcoins, and a thief who breaks into its server finds no key.](shop-watch/cover.svg)

**The situation.** You sell maps and compasses, some of your customers pay in bitcoins, and a payment company takes 1 % and may close your account. You want to know by yourself which orders are paid. The server that knows it is on the internet: the day somebody breaks into it, there must be nothing to steal, and no way to make it believe in a payment that never was.

**How it works.** You make the addresses at home, in your wallet, one for each order. The server has the addresses alone, no key. It asks any Bitcoin node for each block, and looks for payments to them. It believes no block because a node says so: each must have cost the electricity that the network asks for. To invent a payment, somebody would have to mine three blocks, and lose what they are worth.

![The shop asks any node for the blocks, checks what each one cost, and learns which orders are paid; it has no key to steal.](shop-watch/drawing.svg)

### Try it

Two orders, with their price:

```sh
mkdir -p my-orders
echo "order-17 bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa 1.75" >> my-orders/orders
echo "order-18 bcrt1qcaffqvzjv09lxg86nfgwa80h9k5zerm64hurqs 1" >> my-orders/orders
```

[serve-chain](../p2p/README.md#test-without-a-node) plays the node, and has a new block every five seconds:

```sh
serve-chain 127.0.0.1:18460 regtest sample/blocks.hex
```

In another terminal, at once: a payment that was there before the shop opened is not new.

```sh
shop-watch watch 127.0.0.1:18460 regtest my-orders
```

A customer pays, another one forgets the fee, and ten seconds later the first payment is deep enough to be sure:

```text
calling 127.0.0.1:18460
order-17: 1.75000000 BTC came, sure at block 115
order-18: 0.99992870 BTC came, 0.00007130 BTC to come
order-17: paid, 1.75000000 BTC
```

### In your project

**In one command:** [`cookbook add shop-watch`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-p2p bitcoin2050-consensus bitcoin2050-primitives
```

**2. Copy ten files in your folder `src`**: [shop.rs](shop-watch/shop.rs), which knows the orders, [whole_file.rs](shared/whole_file.rs), which keeps them through a power cut, [difficulty.rs](shop-watch/difficulty.rs), which checks what each block cost, [headers.rs](../p2p/get-headers/headers.rs) and [watch.rs](../p2p/watch-blocks/watch.rs), which follow the chain and miss nothing, [nodes.rs](../p2p/shared/nodes.rs) and [networks.rs](../p2p/shared/networks.rs), which read the address of a node and the name of a network, [calls.rs](shared/calls.rs), which says when to take another node, [leftovers.rs](shared/leftovers.rs), which takes away the halves of files that a power cut left, and [held_file.rs](../zstd/shared/held_file.rs), that the others need. This is the check:

```rust
pub fn check_difficulty(chain: &HeaderChain, above: u32) -> Result<(), Box<dyn Error>> {
    let network = match chain.network() {
        Network::Mainnet => ChainParameters::MAINNET,
        Network::Testnet3 => ChainParameters::TESTNET3,
        Network::Testnet4 => ChainParameters::TESTNET4,
        Network::Signet => ChainParameters::SIGNET,
        Network::Regtest => ChainParameters::REGTEST,
        Network::Own(_) => {
            return Err("the rules of a network of your own are not known here".into());
        }
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    for height in above + 1..=chain.tip_height() {
        let header = chain.header_at(height).ok_or("a header is missing")?;
        let context = HeaderContext {
            network: network.consensus(),
            parent_height: BlockHeight::new(height - 1),
            ancestry: &Ancestry(chain),
            current_time: UnixTimeSeconds::new(now.try_into()?),
        };
        check_header(header, &context)
            .map_err(|error| format!("block {height}: {}", error.explanation()))?;
    }
    // A whole chain that somebody made alone follows the rules too. It does not have the work of thousands of miners.
    if U256::from(chain.work_above(0)) < network.minimum_chain_work() {
        return Err(
            "this node gives a chain with too little work: it is not that of the network".into()
        );
    }
    Ok(())
}
```

At the top of your `main.rs`:

```rust,ignore
mod calls;
mod difficulty;
mod headers;
mod held_file;
mod leftovers;
mod networks;
mod nodes;
mod shop;
mod watch;
mod whole_file;

use std::error::Error;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use bitcoin2050_p2p::client::call_node;
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::session::LocalNode;

use calls::EmptyCalls;
use difficulty::check_difficulty;
use headers::Headers;
use leftovers::remove_leftovers;
use networks::network_called;
use nodes::{node_at, note, tell};
use shop::Shop;
use watch::{News, Watcher, catch_up, watch};

const PATIENCE: Duration = Duration::from_secs(60);
const PAUSE_BEFORE_CALLING_AGAIN: Duration = Duration::from_secs(5);
```

**3. Give the check to what follows the chain**, before anything else, as [main.rs](shop-watch/main.rs) does. **Without `with_check`, your shop believes a chain that cost nothing**: a node that lies invents a payment, and `orders` answers `paid`:

```rust
/// Follows the chain, and believes no block that cost less than the network asks. It goes on from the last block in `payments`, even if `headers.dat` was
/// lost.
fn watcher_in(shop: &Shop) -> Result<Watcher, Box<dyn Error>> {
    let read_up_to = shop.read_up_to()?;
    let path = shop.headers_path();
    let headers = Headers::open(&path, shop.network)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let headers = headers.with_check(check_difficulty);
    let is_new = read_up_to == 0;
    Ok(if is_new { Watcher::new(headers) } else { Watcher::after(headers, read_up_to) })
}
```

**4. Start it** beside your site. It calls the node, and calls again when the line falls. A block of the network, or a branch that lost, goes to the shop:

```rust
/// Ends for a mistake in the folder alone.
fn watch_for_ever(address: &str, shop: &Shop) -> Result<(), Box<dyn Error>> {
    let mut watcher = watcher_in(shop)?;
    remove_leftovers(&shop.folder)?; // the headers are ours alone: nobody else writes here
    let me = LocalNode::client(UserAgent::new(b"/my-shop:0.1/".to_vec())?);
    note(format_args!("calling {address}"));
    let mut empty_calls = EmptyCalls::default();
    loop {
        let ended = node_at(address)
            .map_err(Box::from)
            .and_then(|node| Ok(call_node(node, shop.network, &me, PATIENCE)?))
            .and_then(|mut node| {
                let mut tell_us = |news| {
                    empty_calls.forget();
                    tell_the_shop(shop, news)?.iter().for_each(note);
                    Ok(())
                };
                catch_up(&mut node, &mut watcher, PATIENCE, &mut tell_us)?;
                shop.begin_at(watcher.height())?; // the first time, no block was told
                watch(&mut node, &mut watcher, PATIENCE, tell_us)
            });
        if let Err(gone) = ended {
            tell(format_args!("{address}: {gone}; {}", empty_calls.advice()));
        }
        thread::sleep(PAUSE_BEFORE_CALLING_AGAIN);
    }
}
```

```rust
fn tell_the_shop(shop: &Shop, news: News) -> Result<Vec<String>, Box<dyn Error>> {
    match news {
        News::Block { height, block } => shop.read_block(height, &block),
        News::Replaced { above } => shop.forget_above(above),
        // A payment may be in one of them: better to stop than to miss it.
        News::TooOld { up_to } => Err(format!(
            "this node no longer has the blocks up to {up_to}: call one that keeps them all"
        )
        .into()),
    }
}
```

```rust,ignore
let shop = Shop { folder: PathBuf::from("my-orders"), network: network_called("mainnet")? };
shop.states()?; // a mistake in the file is told at once, not at the next block
watch_for_ever("127.0.0.1:8333", &shop)?;
```

**5. Ask it from your site**, in the language that it is written in:

```sh
shop-watch orders regtest my-orders
```

There is a line for each order, and the last one says when a block was read:

```text
order-17: paid, 1.75000000 BTC
order-18: 0.99992870 BTC came, 0.00007130 BTC to come
block 118 was read last, 2 minutes ago
```

An order is paid when a line starts with its name and `: paid`. In PHP:

```php
exec('/usr/local/bin/shop-watch orders mainnet /srv/my-orders', $lines, $code);
$is_paid = $code === 0 && preg_grep('/^order-17: paid/', $lines) !== [];
```

In Python:

```python
command = ["/usr/local/bin/shop-watch", "orders", "mainnet", "/srv/my-orders"]
answer = subprocess.run(command, capture_output=True, text=True, check=True)
is_paid = any(line.startswith("order-17: paid") for line in answer.stdout.splitlines())
```

In Node:

```js
const { execFileSync } = require("node:child_process");
const lines = execFileSync("/usr/local/bin/shop-watch", ["orders", "mainnet", "/srv/my-orders"], { encoding: "utf8" });
const isPaid = lines.split("\n").some((line) => line.startsWith("order-17: paid"));
```

`cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-together --bin shop-watch`, then `sudo cp ~/.cargo/bin/shop-watch /usr/local/bin/`, puts the program there.

### Good to know

- Write the order in the file before you show its address to the customer. The file is read again at each block. When a program writes it, let it write `orders.new` and then `mv orders.new orders`: a block that comes in the middle would not be read for the orders that are not there yet. While the file is empty, the blocks wait: an export that failed leaves it so. When every order is served, write `no order` in it, and the blocks are read: a node that prunes does not keep them for long.
- Somebody pays twice, or types one zero too many? `order-17: paid, 1.75000000 BTC, 0.50000000 BTC too much`: that is for you to give back.
- A payment is sure when two blocks are on top of its own, half an hour on the main network. Change `CONFIRMATIONS` for a coffee, or for a car.
- The last blocks may lose their place to others. A payment that was in one of them counts no more, and the program says it.
- Stop it for a week: it goes on from the last block that it read, and finds what was paid meanwhile. The first time, it gets the headers of the whole chain, which takes a minute.
- **Copy `payments` elsewhere each night**, with your other backups. Its first line ends with a sum: when the disk has changed it, or when it is gone, `watch` and `orders` say so and end with an error, and no order is said to be paid. Put the last copy back and start `watch` again: it reads the blocks that came since. No copy? Write one line in it, `read-up-to 870000` with the height of a block before your first order, then Enter, and call a node that keeps all its blocks.
- A node cannot invent a payment, but it can say nothing, or lie. The program believes no lie, calls again, and after half a minute without anything good, tells you to call another node. If `orders` says that the last block was read more than two hours ago, call another one too.
- `consensus` is under the AGPL license: if you change this program and others use it over the network, you owe them its source.

## Keep every new block

![Every new block of Bitcoin is kept a third smaller, so that a payment of today can still be shown in five years.](archive-new-blocks/cover.svg)

**The situation.** You write about Bitcoin, or your company must be able to show, in five years, a payment of today. A node throws old blocks away to save room, and keeping them all takes 700 GB. Here you keep those from today on, a third smaller, on an ordinary disk: 50 GB a year.

![Each new block is fetched, checked, and kept a third smaller; none is missing.](archive-new-blocks/drawing.svg)

### Try it

With `serve-chain` in another terminal, started just before:

```sh
archive-new-blocks watch 127.0.0.1:18460 regtest archive
```

A line comes for each block, with the room that it takes:

```text
calling 127.0.0.1:18460
113.block: 832 bytes instead of 1066
114.block: 767 bytes instead of 923
```

`check` reads everything again, to the last signature, and names what is missing. `read` gives a block back as it came; take the number of one that you have seen:

```sh
archive-new-blocks check archive
archive-new-blocks read archive 113 113.raw
```

The first one says how many there are, and the second:

```text
113.raw: 1066 bytes, block 643fcf553d9d89d42492de7e284a9e2143f118b49fe32d400cc0d7425ac0a1eb
```

### In your project

**In one command:** [`cookbook add archive-new-blocks`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-p2p bitcoin2050-block-codec bitcoin2050-primitives
```

**2. Copy eight files in your folder `src`**: [archive.rs](archive-new-blocks/archive.rs), [whole_file.rs](shared/whole_file.rs), [leftovers.rs](shared/leftovers.rs), which takes away the halves of blocks that a power cut left, [calls.rs](shared/calls.rs), which says when to take another node, [headers.rs](../p2p/get-headers/headers.rs) and [watch.rs](../p2p/watch-blocks/watch.rs), which follow the chain, [nodes.rs](../p2p/shared/nodes.rs), which reads the address of a node, and [held_file.rs](../zstd/shared/held_file.rs), that the others need. This keeps a block:

```rust
pub fn keep(&self, height: u32, block: &Block) -> Result<(usize, usize), Box<dyn Error>> {
    let bytes = block.encode(TransactionEncoding::WithWitness);
    let compression = BlockCompression::Zstd(CompressionLevel::DEFAULT);
    let stored = store_block(&bytes, BlockLayout::PackedWhenSmaller, compression)?;
    if let StoredLayout::Serialized(SerializedReason::PackingRefused(why)) = stored.layout {
        return Err(format!("this is not a whole block: {why}").into());
    }
    write_whole(&self.path_of(height), &stored.record)?;
    Ok((bytes.len(), stored.record.len()))
}
```

At the top of your `main.rs`:

```rust,ignore
mod archive;
mod calls;
mod headers;
mod held_file;
mod leftovers;
mod nodes;
mod watch;
mod whole_file;

use std::path::Path;
use std::thread;
use std::time::Duration;

use bitcoin2050_p2p::client::call_node;
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::LocalNode;

use archive::Archive;
use headers::Headers;
use nodes::node_at;
use watch::{News, Watcher, watch};

const PATIENCE: Duration = Duration::from_secs(60);
```

**3. Call it** for each block. `watch` ends when the node hangs up: call again, after a few seconds. If the disk refuses, the error goes back to `watch`, and the same block comes again at the next call: the archive has no hole.

```rust,ignore
let folder = Path::new("my-blocks");
std::fs::create_dir_all(folder)?;
let archive = Archive::in_folder(folder);
let headers = Headers::open(&folder.join("headers.dat"), Network::Mainnet)?;
let mut watcher = match archive.last_height()? {
    Some(last) => Watcher::after(headers, last),
    None => Watcher::new(headers), // the first time
};
let me = LocalNode::client(UserAgent::new(b"/my-archive:0.1/".to_vec())?);
loop {
    let mut node = call_node(node_at("127.0.0.1:8333")?, Network::Mainnet, &me, PATIENCE)?;
    let ended = watch(&mut node, &mut watcher, PATIENCE, |news| {
        match news {
            News::Block { height, block } => {
                let (before, after) = archive.keep(height, &block)?;
                println!("{height}.block: {after} bytes instead of {before}");
            }
            News::Replaced { above } => println!("another branch follows block {above}"),
            News::TooOld { up_to } => {
                let advice = "call one that keeps them all";
                return Err(format!("this node no longer has the blocks up to {up_to}: {advice}").into());
            }
        }
        Ok(())
    });
    if let Err(gone) = ended {
        eprintln!("{gone}");
    }
    thread::sleep(Duration::from_secs(5));
}
```

Keep the last one of the three: a node that has thrown its old blocks away gives none, and the archive would stay empty without a word. [main.rs](archive-new-blocks/main.rs) does the same, and calls again when the node does not answer at all.

### Good to know

- The blocks of this sample are tiny. On the main network, 1.5 MB becomes 0.94.
- Your computer was off, or several blocks came at once? The program goes on from the last one that it kept, even when you had to delete `headers.dat`.
- When another branch wins, its blocks take the place of those that lost.
- A node that throws old blocks away has the last two days at least. After a longer stop, the program asks you for one that keeps them all, rather than leave a hole.
