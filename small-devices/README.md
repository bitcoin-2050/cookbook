# Small devices and radios: send less, and let nobody else read it

A drone, a patch on a heart, a station in a field, a collar on an ibex: each has a small battery, a slow radio, and something to say all day long. Ten programs of this page make it two to eight times smaller before it leaves, and an update eleven times. They seal it, and put it together at the other end, whatever the radio lost on the way. The eleventh, `device-keys`, gives each device its key.

Each of the ten comes in two halves. `device.rs` goes in your microcontroller, and needs no operating system. The other file is for the ground, the phone or the server. Behind them is the crate [`bitcoin2050-zstd`](https://github.com/bitcoin-2050/zstd).

**Its speed**: a ship that reports by satellite pays for 21 messages a week, sealed, where its plain numbers take 60, and protobuf 86. For a battery, what counts is how long the radio is on: ten seconds of heart are 5,000 bytes for a sensor that sends them as they are, and 1,627 here for a calm heart, 1,925 for one whose rhythm varies, 3.1× and 2.6× less time on the air. [What each one takes on the air](#how-much-smaller), and [on a chip](#1-see-if-it-fits).

**Against a quantum computer**: each device shares 32 random bytes with you, which came by cable and never go on the air. As far as is known, such a computer would only try faster, and still need far too many tries to find them, or to open what they seal.

- Seven of the ten devices stop there. What they said stays closed as long as the file of their key is yours.
- The drone, the collar and the update also call, and take a new key for each call with X25519. If the file, or the device, is stolen one day, X25519 alone protects the calls recorded before, and a quantum computer would open them. The few words that open a call, an hour or a version number, are open to the thief at once.
- The updates are signed with SHRINCS, which rests on SHA-256 alone: as far as is known, a quantum computer would only try faster, and still need far too many tries to forge such a signature.

[The table](#what-do-you-have) says it for each one. What you guard for the life of a patient is one file, at home.

## Before you start

**You want one of them alone?** [`cookbook take device-keys`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

They all play on your computer, with simulated sensors, a radio that loses things, and a stranger who listens. So you see each one work before you touch a board. Build them once:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-small-devices
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `drone-telemetry`, `field-station`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook. To put one on a board, take its recipe first: it says which files, and leads to [the steps](#put-one-on-your-board) that are the same for all.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

## What do you have?

| You have | Take | In thirty years | Built with |
| --- | --- | --- | --- |
| a drone, and a radio that others use too | [drone-telemetry](#fly-more-drones-on-one-radio) | closed, unless its key is found | `zstd` |
| a station in a field, and one message an hour | [field-station](#send-an-hour-of-readings-in-one-lora-message) | closed | `zstd` |
| a sensor on the heart of a patient, and its phone, without losing a beat | [heart-patch](#record-a-heart-for-a-week-and-lose-nothing) | closed | `zstd` |
| a machine that must say what happened before it broke | [flight-recorder](#keep-the-last-minutes-before-a-crash) | closed | `zstd` |
| devices to update by radio | [firmware-update](#update-a-device-by-radio-with-what-changed) | still proves who signed | `zstd`, `shrincs` |
| a ship or a buoy, and a satellite that bills each message | [ship-report](#report-from-the-sea-and-pay-for-three-times-fewer-messages) | closed | `zstd` |
| a wild animal to follow for months | [gps-collar](#follow-a-wild-animal-and-answer-to-the-rangers-alone) | closed, unless its key is found | `zstd` |
| months of measures, and a memory of 32 KB | [glucose-meter](#keep-five-months-of-glucose-in-32-kb) | closed | `zstd` |
| meters to read, over a line paid by the byte | [smart-meter](#read-an-electricity-meter-over-a-line-that-is-cut) | closed | `zstd` |
| a team in the mountains, and a radio mesh | [rescue-messages](#send-the-reports-of-a-rescue-team) | closed | `zstd` |
| devices to pair, and one that was stolen | [device-keys](#give-each-device-its-key-and-take-it-back) | its keys are still good | `zstd` |
| a gate, a pump or a lamp to command from far | [remote-switch](../together/README.md#open-a-door-from-afar), and [what an order needs](#to-command-a-device) | closed | `p2p`, `shrincs` |

**In thirty years** is for somebody who records everything today, and has a quantum computer then. Closed means as long as the key stays yours. Three devices call and are answered, and there X25519 alone protects what was recorded before their key was found.

**In health**: [heart-patch](#record-a-heart-for-a-week-and-lose-nothing) and [glucose-meter](#keep-five-months-of-glucose-in-32-kb), then [firmware-update](#update-a-device-by-radio-with-what-changed) and [device-keys](#give-each-device-its-key-and-take-it-back). [What a true medical device needs beside them](#for-a-medical-device). **For something that moves**: drone-telemetry, flight-recorder, ship-report, gps-collar. **For something that stays in its place for years**: field-station, smart-meter.

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| read the log of a black box, 4 MB, from its chip of 1 MB, sealed | 21 ms, and 15 ms with openssl and gzip, that see no change |  |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py small-devices`. It builds what it needs.

Where the usual tool is ahead:

- **Read the log of a black box, 4 MB, from its chip of 1 MB, sealed**: `openssl` and `gzip` open what somebody has changed, and say nothing. Here each page is checked before it is opened.

## How much smaller

| | As it is | On the air, sealed | |
| --- | ---: | ---: | ---: |
| ten seconds of heart, whose rhythm varies | 5,000 bytes | 1,925 | 2.6× |
| a message of a drone, in JSON | 165 bytes | 70 | 2.4× |
| a month of a meter, by the quarter of an hour | 5,760 bytes | 2,312 | 2.5× |
| a week of a ship | 60 messages | 21 | 2.9× |
| a day of glucose | 576 bytes | 196 | 2.9× |
| the report of a rescuer | 538 bytes | 156 | 3.4× |
| an hour of a station in a field | 840 bytes | 221 | 3.8× |
| a megabyte of log, on its chip | 4.3 MB | 1 MB | 4.1× |
| three weeks of an animal | 65,952 bytes | 8,612 | 7.7× |
| an update of 291 KB, signed | 290,830 bytes | 26,411 | 11× |

Nothing is lost or rounded on the way. A number counts here for the two bytes that a plain protocol gives it, that of the meters for example. `gzip -9` makes 3,082 bytes of the same month, open to all. The week of the ship in protobuf, with a message for each report, is 86 messages. These are the bytes of the demonstrations, that you see again when you play them. No time is given for a chip, nor what it draws from its battery: that was not measured on a true one.

## Who can listen, who can speak

A radio speaks to everybody. Whoever buys the same one, for thirty euros, hears your drone, and can tell it to land in their garden. So each of these programs seals what it says, and in each demonstration a stranger tries: they listen, they change a message, they send a true one again, they make one of their own.

A message that is *sealed*, on this page, is both hidden and protected. The seal of [a table](../snapshot/README.md#seal-a-table-of-your-own) hides nothing: it is a fingerprint, that everybody can make again.

- **Nobody reads.** What leaves is encrypted.
- **Nobody speaks in the place of your device, or in yours.** Each message has a seal, that only the two ends can make. One changed bit, and it is refused.
- **Nobody says it twice.** Each message has a number. A true "return home", recorded and sent again the next day, is refused.
- **A device that falls in other hands does not open the past.** The key moves forward with the messages, and the device forgets the one before.
- **No silence ends anything.** A radio behind a mountain for a day, a station that nobody heard for years: the next message opens.

[sealed.rs](shared/sealed.rs) does this for the ten, with ChaCha20-Poly1305 (RFC 8439), which the lock of your browser uses too, from the crate `chacha20poly1305`.

### Pair a device, once

Both ends need the same 32 random bytes, a key for each device. [device-keys](#give-each-device-its-key-and-take-it-back) makes it:

```sh
device-keys new ground-keys drone-1
```

```text
ground-keys/drone-1.key: put it in drone-1 by cable, then keep it here
```

The file holds these 32 bytes, then 4 more that say whether they are still as they were: the disk of the ground may lose a bit one day, and the program then says so, instead of taking your drone for a stranger. Give it to the device by cable, at your desk: over the debug connector or the serial port, never by radio. The computer of the ground keeps the file. No key is in the code of these programs, and yours should not be either: a key in the code is in every device, and in your repository.

The device puts it in its own flash, and closes the door behind:

| Your chip | Random bytes | What closes its flash |
| --- | --- | --- |
| nRF52840 | the peripheral `RNG` | `APPROTECT`: the debug port says nothing any more |
| STM32F405 | the peripheral `RNG` | readout protection, level 1 |
| ESP32, ESP32-C3, ESP32-C6 | `Trng` in `esp-hal`, with the radio on | flash encryption |
| RP2040 | a kilobyte of `RoscRng` in `embassy-rp`, the noise of an oscillator, through SHA-256 | nothing: its flash is another chip, that a thief can read |

This stops a curious person, not a laboratory with time. That is why each device has a key of its own, and why the keys go forward.

### The keys go forward

Somebody records everything that your drone says, for months. Then it falls in a field, they find it, and read its key. With one key for all, they would now open all that they had recorded.

Here the key changes: after each message for a device that speaks seldom, after 224 for a drone. The next key comes out of the cipher under the present one, as in the encrypted connections of Bitcoin nodes (BIP 324), then the present one is wiped. Nobody goes from a key to the one before.

The other end follows, and a hundred steps lead it to any key ahead, even a million messages later: the number of a key turns as a mileage counter does, eight wheels of sixteen positions, and each wheel holds the key of its next position. So a message that comes after a long silence opens, and a false one, with any number in front of it, costs little to refuse.

A device that waits for years in a field erases its pairing key too, and keeps the present one alone:

```rust
/// The first key of a direction, for a device that has no way back to agree on a new one. The device keeps what this gives and
/// erases the pairing key: from then on, its keys only go forward.
pub fn start(&self, direction: Direction, messages_per_key: u32) -> Option<Saved> {
    Saved::new(&derived(&self.0, direction.key_use())?, direction, messages_per_key)
}
```

A device that hears as well as it speaks does better against a thief: a drone before each flight, a collar when a ranger comes near. Each end takes 32 bytes at random, they exchange what X25519 makes of them (RFC 7748), and the key of this flight comes out. Somebody who copied the pairing key, and only listened, does not find it: [session.rs](shared/session.rs) does this part. Without random bytes from the chip, the device refuses to start.

**Why no ML-KEM there?** Two computers of this book add it to their call, for [the day of the quantum computer](../private-line/README.md#what-a-quantum-computer-would-see). It takes 2.3 KB more at each call: four tenths of a second of the radio of the drone, eleven LoRa messages for a collar. Here the 32 bytes that came by cable do this work already, and their weak place is the one of any key: a device that is found with it inside.

### To command a device

An order is more than a measure: somebody may drown the radio in noise, record the true "open" that your gate did not hear, and let it go in the night. A number does not help, since this order never came. So the device must know that the order is of now, and two recipes of this page show how.

- A gate or a pump waits to be called, as the [collar](#follow-a-wild-animal-and-answer-to-the-rangers-alone) does. The two ends agree on a key at each call, then you say your order. Some seconds later the device calls `hang_up`, and what was kept back is worth nothing.
- The [drone](#fly-more-drones-on-one-radio) calls once, before it flies, and then each order says when it was given.

### When the other end starts again

A phone closes its applications, a server takes an update. The device goes on, and the other end must find its place:

| The other end | What it keeps, in this order | What it does then |
| --- | --- | --- |
| the server of a [station](#send-an-hour-of-readings-in-one-lora-message) or a [meter](#read-an-electricity-meter-over-a-line-that-is-cut), the [phone](#record-a-heart-for-a-week-and-lose-nothing) | the readings in your database, then its `KeptLine`, then the answer leaves: `receive_in_database` and `receive_in_file` do it in this order | goes on; a message that got no answer comes again, and gets one |
| the [office](#report-from-the-sea-and-pay-for-three-times-fewer-messages) of a ship | each message in the database, then `keep` | goes on, and still takes the messages that are late |
| the [command post](#send-the-reports-of-a-rescue-team) | each message, as it comes | reads them all again |
| the receiver of the [rangers](#follow-a-wild-animal-and-answer-to-the-rangers-alone) | `known`, after each walk | asks for what it does not have |
| the ground of a [drone](#fly-more-drones-on-one-radio), the server of an [update](#update-a-device-by-radio-with-what-changed) | the pairing keys alone | waits: the device calls again |

`KeptLine`, in [key_files.rs](shared/key_files.rs), writes the present key of a device beside its pairing key, in a file that a cut of power leaves whole. The order counts: a message that is written twice is no harm, and one that is said to be there before it is written is lost, since the device throws it away. So the first step is never yours to remember: you give these functions what writes in your database, and they call it at the right moment.

### When a device is lost

Tell its other end to forget it, and start your program again. Nothing that has its key passes any more:

```sh
device-keys forget ground-keys drone-1
```

This removes its pairing key, and the present key beside it. You find the device again, or a key may have been copied? Do the same, then pair it again: `new`, and the cable. It has the same name, and nothing else in common with the one before, even when `forget` or `new` was stopped in the middle: what your program wrote for the old one does not count for the new one.

### What it costs

Twenty bytes in each message, its number and its seal, and sixteen for an answer. Seven more for an answer that says how much came, as that of the [meter](#read-an-electricity-meter-over-a-line-that-is-cut). In the device, a kilobyte of memory, 7 KB of flash for the seal and 48 more for the session. Sealing takes less time than packing.

### Limits

- Who holds a stolen device opens the last messages of its present key, and speaks in its place until you forget it.
- At home, nothing is closed. The folder of the pairing keys opens all that somebody recorded of these devices, since the first day, and speaks in their place: guard this computer as you guard what they say.
- Who copied a pairing key can call in the place of the device, or stand between both ends of a new flight. Pair again when you are in doubt.
- Everybody sees that you speak, when, and how long the message is. A meter that has little to say is an empty house: where it counts, the recipe says so.
- A seal says that a message comes from one of the two ends, and not which one, since both have the key. It proves nothing to a judge. When a record must show who wrote it and that nobody changed it since, sign it at home: [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites).
- Anybody can drown a radio in noise. Decide what your device does when it hears nothing: a drone comes home by itself after ten seconds, and it is a setting of its autopilot.
- The ten devices have run on the processor of an nRF52840, and some of them on that of an ESP32-C3 and of an RP2040, played by emulators: [what was tried](#run-them-on-emulators) says which, and how to run them again. None has run on a true board yet, nor over a true radio, nor on a battery. Try yours on a table first, for some days, before anything flies or anybody's health hangs on it.

## Give each device its key, and take it back

![Each drone has a key of its own: one is stolen on Sunday, its key is forgotten, and the others fly on Monday.](device-keys/cover.svg)

You have a drone today, and twelve next year. One of them is stolen on a Sunday. The other eleven must fly on Monday, and the thief must not speak to any of them. So each device has a key of its own, in a folder that this program makes for your account alone.

**In thirty years**: still good. A key is 32 bytes drawn at random; as far as is known, a quantum computer would only try faster, and still need far too many tries to find them. What it opens is open to whoever has its file: this folder is what you guard.

![Each device receives a key of its own by cable; the one that was stolen is forgotten, and the others go on.](device-keys/drawing.svg)

### Try it

```sh
device-keys new drones drone-1
device-keys new drones drone-2
device-keys list drones
```

```text
drones/drone-1.key: put it in drone-1 by cable, then keep it here
drones/drone-2.key: put it in drone-2 by cable, then keep it here
drone-1
drone-2
```

`drone-2` is stolen:

```sh
device-keys forget drones drone-2
device-keys list drones
```

```text
drone-2: forgotten. Start your program again: nothing that has its key passes any more
drone-1
```

And here is a gate that speaks to a program at home. A thief takes it, with its key, and another gate gets its name:

```sh
device-keys try lost
```

```text
3 messages of the gate are taken, and your program starts again before each
the gate is stolen: you forget it, and pair another one under the same name
the thief says: refused, changed on the way, or not from the other end
the new gate says: closed
```

### In your project

**In one command:** [`cookbook add device-keys`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Copy [key_files.rs](shared/key_files.rs), [sealed.rs](shared/sealed.rs) and [held_file.rs](../zstd/shared/held_file.rs)** in the folder `src` of your ground station, with these crates:

```sh
cargo add getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
```

At the top of your `main.rs`:

```rust,ignore
extern crate alloc;

mod held_file;
mod key_files;
mod sealed;

use std::error::Error;
use std::path::Path;

use key_files::{KeptLine, read_key};
use sealed::{Direction, Opener};

/// Of a gate that speaks some times a day.
const MESSAGES_PER_KEY: u32 = 1;
```

**2. For a device that calls**, the drone, the collar or an update, read its key when your program starts, and give it to the recipe, that has the same `key_files.rs`:

```rust,ignore
let key = read_key(Path::new("drones/drone-1.key"))?;
```

**3. For a device whose keys go forward**, a station, a meter, a patch or a ship, start with `KeptLine::beside`. It gives the present key, and `kept`, that writes the next ones in `gate.key.from-device`, beside `gate.key`. The recipes take both, as in `Field::new(saved, kept, readings)`. Without a recipe, for a device of yours:

```rust
/// Your program, for one device whose keys go forward.
struct Home {
    opener: Opener,
    kept: KeptLine,
}

impl Home {
    /// When it starts, for the first time or not: the pairing key is in its file, and what came already is written beside it.
    fn start(key_file: &Path) -> Result<Self, Box<dyn Error>> {
        let (saved, kept) = KeptLine::beside(key_file, Direction::FromDevice, MESSAGES_PER_KEY)?;
        Ok(Self { opener: Opener::at_home(saved), kept })
    }

    /// What the device says, once.
    fn take(&mut self, message: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
        let content = self.opener.open(message)?;
        // Write it in your database here. `answer` then writes in `kept` that it came, before it gives the answer to send.
        let _answer = self.opener.answer(b"", &mut self.kept)?;
        Ok(content)
    }
}
```

`message` is a `Vec<u8>`, that your radio has just heard:

```rust,ignore
let mut home = Home::start(Path::new("drones/gate.key"))?;
let said = home.take(&message)?;
```

To play both ends on one computer, give each one a copy of the key in a folder of its own, as the cable would.

**Two of these recipes in one program?** Each brings its own `sealed`, and the types of one are not those of the other. Pass the bytes: `glucose_meter::sealed::PairingKey::new(key.bytes()).map_err(|_| "no key")?` takes a key that `heart_patch` has read.

You keep something else of a device, in a database for example? Write there the `mark` of its pairing key, that `PairingKey::mark` gives: it says nothing of the key, and when it changes, another device has taken the name.

The commands are in [device-keys/main.rs](device-keys/main.rs).

### Good to know

- A key is never written over. To give a device a new one: `forget`, then `new`, then the cable.
- Keep a copy of the keys, `gate.key` and its likes. A key that lost a bit is refused, "this key was changed on the disk", and its copy puts it right.
- **An old file of a line is refused.** `gate.key.from-device` says which messages came already: that of yesterday would take those of today a second time, and among them the "open" that somebody recorded at the gate. So your account also counts what each line said, in `~/.local/state/line-counts`, or in the folder that `XDG_STATE_HOME` names, apart from the keys. On Windows it is in a folder of `%PROGRAMDATA%` that has your name, and that the program closes to the other accounts. An old file is told: `this is an old copy of the line`. Give this device a new key then: `forget`, `new`, and the cable. A server that has each message under its number counts nothing twice, and may go on from the copy: the error says which file to remove. Never remove it for an end that seals: two messages would have one number, and that opens both.
- The count is for this folder, and for this account. On another computer nobody knows how far a line went: after a disk that died, give each device a new key.
- A line that lost a bit is refused too, "this is no key of a line": a new key, again.
- The files are readable by you alone, and so is the folder when `new` makes it. One that was there keeps its rights: `chmod 700 drones` closes it. Save it as you save your passwords: with it, somebody speaks to all your devices.
- `forget` works at the next start of your station. In the program itself, `Ground::forget` and its likes work at once.
- `forget` wipes the only key that opens what this device has stored, a log or months of measures: read them first.
- One program at a time takes a line: a second one is refused. Two that seal with one key would open both messages.
- `list` names each file that is no key, a copy that was cut for example, after the devices that are good.

## Fly more drones on one radio

![Eight drones speak on a radio that three used to fill, and an order from a stranger is refused.](drone-telemetry/cover.svg)

You survey fields with six drones. They all speak on one telemetry radio of 57,600 bits a second, and each sends its position, its angles and its battery ten times a second, as 165 bytes of JSON. With three drones the radio is full: the fourth one shows up late, then not at all. Packets are lost too, behind a hill or a tree, so each must be read without the one before. And anybody beside the field, with the same radio, can read where your drones are, and tell one of them to land.

With this program a message takes 70 bytes, sealed, and eight drones fit: yours, with room for the orders and for the silence between two radios. An order is obeyed when it comes from you, once, and within five seconds.

**How it works.** A message of 165 bytes is too short to have anything to repeat. But all of them look alike: the same names, the same commas. A dictionary of 1 KB, learned from earlier flights, holds what they share. The drone and the ground both have it, and only what is new goes on the air. On the grass, the drone calls the ground, and they agree on a key for this flight. It takes off once the ground has heard it under this key, and said so.

**In thirty years**: still closed, as long as nobody finds the key of the drone. Who has it, from a drone that fell, and a quantum computer that breaks X25519, opens the flights that they recorded.

![A drone speaks sealed, two times smaller, and obeys its own ground station, not the stranger who listens.](drone-telemetry/drawing.svg)

### Try it

One minute of flight, with a radio that loses one packet out of twenty. Then a stranger tries to take the drone. Then it falls, and the stranger finds it:

```sh
drone-telemetry
```

```text
a message: 165 bytes of JSON, 70 on the radio, sealed
a radio of 57600 bits a second: 3 drones
the same radio, with these packets: 8 drones
600 messages: 566 opened, 34 lost

a stranger listens, and reads nothing
a stranger changes an order: refused, changed on the way, or not from the other end
the ground says to return home: obeyed, ReturnHome
a stranger sends it again: refused, it came already
a stranger says to land: refused, changed on the way, or not from the other end
they keep back a true order, and let it go ten seconds later: refused, too late
the ground heard nothing for ten seconds, and says to return home: obeyed, ReturnHome

the drone falls, and a stranger reads its memory: of the 701 messages recorded, they open the last 30
the stranger speaks in its place: the ground believes it
the ground forgets this drone: refused, a drone that is not ours
```

On this radio a byte takes ten bits, as on a serial port. The stranger had recorded 701 messages: those of the present key open, here the last 30, and never more than 224, the last 22 seconds. Then they speak in the place of this drone, until you forget it.

### In your project

**In one command:** [`cookbook add drone-telemetry`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. For the board, `cookbook take drone-telemetry --board nrf52840` makes a project of its own. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

The drone calls `call` before it flies, `say` for each message, and `hear` for each packet that comes. The ground gives each packet to `receive`, and speaks with `order`. [main.rs](drone-telemetry/main.rs) plays both ends on a computer: read it first.

**1. Learn the dictionary from your own flights.** Put a thousand messages or more in a file, one a line, and give your dictionary a number from 1 to 255. Lines of eight bytes or more teach something, shorter ones do not:

```sh
drone-telemetry learn my-flights.txt 1 flight.dictionary
```

It says from how many messages it learned, and never writes over a dictionary: your drones may hold the one before.

**2. On the drone**, follow [these steps](#put-one-on-your-board), then copy `flight.dictionary`, [device.rs](drone-telemetry/device.rs), [sealed.rs](shared/sealed.rs) and [session.rs](shared/session.rs) in `src`. A drone keeps its pairing key, and nothing of a flight. Make it once, when the power comes:

```rust
pub struct Drone {
    id: u8,
    compressor: Compressor,
    dictionary: EncoderDictionary,
    /// The SHA-256 of the dictionary, that the call says: a ground that holds another one does not answer, and the drone stays on the grass.
    dictionary_digest: [u8; 32],
    line: Calling,
    /// When the ground answered the call: the flight begins there.
    began: Duration,
    is_ready: bool,
}
```

```rust
/// The dictionary is a file that the ground holds too. The pairing key came by cable.
pub fn new(
    id: u8,
    pairing_key: PairingKey,
    dictionary: &[u8],
) -> Result<Self, DictionaryError> {
    let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
    // The seal covers everything: no need for a second checksum.
    let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
    Ok(Self {
        id,
        compressor: Compressor::new(options),
        dictionary: EncoderDictionary::parse(dictionary)?,
        dictionary_digest: Sha256::digest(dictionary).into(),
        line: Calling::new(pairing_key, Direction::FromDevice),
        began: Duration::ZERO,
        is_ready: false,
    })
}
```

**3. Call it in your loop.** Before each flight, send `call`, the same one every second, until `hear` says `Answered`. Then `say` something, and `hear` says `Ready`: the ground has the same key, and the drone may take off. No `Ready` within a second? Call again. In the air, `say` for each message, and `hear` for all that the radio hears, with the time of your clock:

```rust
/// Before each flight, and in the air when the ground is silent for three seconds: the packet that asks it for a new key. Send the same
/// one again until `hear` says `Answered`.
pub fn call(&mut self, random: Random) -> Option<Vec<u8>> {
    let call = self.line.call(random, &self.dictionary_digest)?;
    Some(self.packet(&call))
}
```

```rust
/// The packet for the radio: which drone speaks, then its message, made small, then sealed.
pub fn say(&mut self, message: &[u8]) -> Result<Vec<u8>, NotSaid> {
    let mut packed = Vec::new();
    self.compressor.compress_with_dictionary_into(message, &self.dictionary, &mut packed);
    let sealed = self.line.seal(packed.get(MAGIC_BYTES..).unwrap_or_default())?;
    Ok(self.packet(&sealed))
}
```

```rust
/// Give it all that the radio hears, and the time since the power came. What comes back is to do now.
pub fn hear(&mut self, packet: &[u8], now: Duration) -> Result<Heard, Ignored> {
    let message = packet.strip_prefix(&[self.id]).ok_or(Ignored::ForAnotherDrone)?;
    match self.line.open(message).map_err(Ignored::Refused)? {
        session::Heard::Ready => {
            (self.began, self.is_ready) = (now, false);
            Ok(Heard::Answered)
        }
        session::Heard::Message(content) => {
            // The first word of the ground comes at once: the two clocks start together.
            let lasts = if self.is_ready { ORDER_LASTS } else { CLOCKS_DIFFER };
            let order = order(&content, now.saturating_sub(self.began), lasts)?;
            self.is_ready = true;
            Ok(if order == Order::GoOn { Heard::Ready } else { Heard::Order(order) })
        }
    }
}
```

**4. On the ground**, copy [station.rs](drone-telemetry/station.rs), [device.rs](drone-telemetry/device.rs), [sealed.rs](shared/sealed.rs), [session.rs](shared/session.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in `src`, with these crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
cargo add curve25519-dalek@5.1 --features zeroize
cargo add hkdf@0.13 sha2@0.11
```

At the top of the `main.rs` of the ground:

```rust,ignore
extern crate alloc;

mod device;
mod held_file;
mod key_files;
mod sealed;
mod session;
mod station;

use std::path::Path;
use std::time::Instant;

use device::Order;
use key_files::read_key;
use station::{Ground, Received};
```

`pair` a drone with its key, that [device-keys](#give-each-device-its-key-and-take-it-back) makes. Then give `receive` all that comes, and send at once each `answer` that it gives. `radio_hears()` is yours, and gives a `Vec<u8>`, one packet; `radio_says(packet)` is yours, and gives a `()`:

```rust,ignore
let dictionary = std::fs::read("flight.dictionary")?;
let mut ground = Ground::new(&dictionary)?;
ground.pair(1, read_key(Path::new("drones/drone-1.key"))?);
let started = Instant::now();
loop {
    match ground.receive(&radio_hears(), started.elapsed()) {
        Ok(Received::Call { answer }) => radio_says(answer),
        Ok(Received::First { answer, .. }) => radio_says(answer),
        Ok(Received::Message(message)) => println!("{}", String::from_utf8_lossy(&message)),
        Err(refusal) => eprintln!("{refusal}"), // noise, or a stranger
    }
}
```

`order` makes the packet of an order. Give `GoOn` every second: the drone hears `Ready`, and knows that you are there.

```rust,ignore
radio_says(ground.order(1, Order::ReturnHome, started.elapsed())?);
```

The whole flight is in [main.rs](drone-telemetry/main.rs), with both ends and a stranger.

### Good to know

- A message has 4 KB at most once opened: the ground refuses a longer one. Change `LARGEST_MESSAGE_BYTES`, in [station.rs](drone-telemetry/station.rs), if yours are longer.
- **Why the drone waits for a word before it takes off.** Somebody recorded your call of yesterday, and sends it again. The ground cannot tell, and answers: this answer is of no use to them. It keeps the place of four calls that wait, so that the one of today is still there, and with its first message the drone shows which one is true. With enough old calls they can drive yours out, as noise would. Then the drone never hears `Ready`, stays on the grass, and calls again.
- **Why an order dies after five seconds.** Somebody can drown the radio in noise, record your "land" that the drone did not hear, and let it go when the drone is above a road. So an order says when it was given, since the beginning of the flight, and the drone compares with its own clock. The ground may hear nothing at all, with noise around it: its orders pass.
- **When the drone hears nothing.** No `Ready` for three seconds: the computer of the ground may have started again, and does not know this flight any more. Send `call` from the air: the ground answers, and the flight goes on under a new key. No `Ready` for ten seconds: come home.
- Your messages are not JSON? It works as well with the text or the bytes of any protocol: learn from what you send.
- Changing the dictionary: give the new one another number, and put it on the ground and on the drones on the same day. The call of a drone says the SHA-256 of its dictionary. When the ground holds another one, even under the same number, it says "this drone holds another dictionary" and does not answer: the drone stays on the grass, and no message is read as something else in the air.
- Do not learn from messages that hold a secret: the dictionary keeps pieces of them.
- After a cut of power in the air, the drone calls again too, and the ground answers.

## Send an hour of readings in one LoRa message

![A station in an orchard sends an hour of readings in one radio message, and keeps them while the farm has no power.](field-station/cover.svg)

You grow apricots, and frost kills the flowers in one night. A station stands in the orchard, three kilometres from the farm, on two batteries: the moisture and the temperature of the soil, the temperature, the humidity and the pressure of the air, every minute. LoRa goes that far, but a message holds 222 bytes at most, and in Europe the law leaves each device 1 % of the time on the air. One message for each reading would empty the batteries by spring.

Here the station sends one message an hour, with its sixty readings in it: 221 bytes, sealed, instead of 840. It keeps the readings until your server says that it has them, and nobody else can say so.

**In thirty years**: still closed, as long as the key stays yours. No public key goes over the air; as far as is known, a quantum computer would only try faster, and still need far too many tries to open a seal of ChaCha20-Poly1305 without its 32 bytes.

![Sixty readings of a station in a field leave in one sealed LoRa message, and none is missing.](field-station/drawing.svg)

### Try it

One day. The gateway has no power from six to nine in the evening, one of its answers is lost, and a stranger answers in its place:

```sh
field-station
```

```text
1440 readings of 7 numbers: 20160 bytes
28 messages, 221 bytes each, sealed
holes on the server: 0
at 23:59, soil 27.7 %, air 15.23 °C

a stranger said "received" 3 times: the station kept its readings
a stranger reads a message: refused, changed on the way, or not from the other end
they send it again: refused, it came already
they send a frost of their own: refused, changed on the way, or not from the other end
they steal the station, and read its memory: it opens 0 of its messages
```

Three hours were sent again, none is missing, and what came twice counts once.

### In your project

**In one command:** [`cookbook add field-station`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. For the board, `cookbook take field-station --board nrf52840` makes a project of its own. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

The station calls `add` every minute, and `send_waiting` every hour. The server gives each message to `receive_in_database`, and sends back what this gives. [main.rs](field-station/main.rs) plays both ends on a computer: read it first.

**1. On the station**, follow [these steps](#put-one-on-your-board), copy [device.rs](field-station/device.rs), [sealed.rs](shared/sealed.rs) and [numbers.rs](shared/numbers.rs) in `src`, and say what your sensors are in the line `Reading`:

```rust
use alloc::vec::Vec;

use bitcoin2050_zstd::{ChecksumOption, CompressionLevel, EncoderOptions, compress};

use crate::numbers;
use crate::sealed::{ADDED_BYTES, Kept, NotSealed, Saved, Sealer};

/// Whole numbers, one for each sensor: the minute of the reading, that LoRaWAN gives when it is asked, the moisture of the soil in tenths of a percent, its temperature
/// and that of the air in hundredths of a degree, the humidity in tenths of a percent, the pressure in pascals, the battery in
/// millivolts. Yours has other sensors? Change this line.
pub type Reading = [i32; 7];
```

```rust
impl<K: Kept> FieldStation<K> {
    pub fn new(sealer: Sealer<K>) -> Self {
        // All its room at once: a memory that grows needs twice the room, on the day when the gateway is out.
        let waiting = Vec::with_capacity(MOST_WAITING);
        Self {
            start: sealer.next_number(),
            waiting,
            first_place: 0,
            in_message: 0,
            tries: 0,
            sealer,
        }
    }

    /// Every minute.
    pub fn add(&mut self, reading: Reading) {
        if self.waiting.len() == MOST_WAITING {
            self.waiting.remove(0);
            self.first_place += 1;
            self.in_message = self.in_message.saturating_sub(1);
        }
        self.waiting.push(reading);
    }

    /// Every hour. `exchange` gives a message to the radio, and gives back what the radio heard after it. When this is not the answer of the
    /// server, the readings wait for the next hour. The radio knows how long a message may be today.
    pub fn send_waiting(
        &mut self,
        largest_message_bytes: usize,
        mut exchange: impl FnMut(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<(), NotSealed<K::Error>> {
        while !self.waiting.is_empty() {
            let message = self.next_message(largest_message_bytes)?;
            let heard = exchange(&message);
            if heard.is_none_or(|answer| self.sealer.open_answer(&answer).is_err()) {
                break; // the same message leaves again in the next hour
            }
            self.waiting.drain(..self.in_message);
            self.first_place += self.in_message as u32;
            if self.waiting.len() < READINGS_PER_MESSAGE {
                break; // the few that did not fit leave in the next hour
            }
        }
        Ok(())
    }

    /// What a thief finds in the station, beside the readings that still wait.
    pub fn memory(&self) -> &Saved {
        self.sealer.saved()
    }

    /// The message that got no answer, or a new one.
    fn next_message(
        &mut self,
        largest_message_bytes: usize,
    ) -> Result<Vec<u8>, NotSealed<K::Error>> {
        self.tries += 1;
        let may_leave_again = self.tries <= TRIES_OF_A_MESSAGE;
        let fits = |message: &&[u8]| may_leave_again && message.len() <= largest_message_bytes;
        if let Some(message) = self.sealer.unanswered().filter(fits) {
            return Ok(message.to_vec());
        }
        let (count, packed) = self.fill(largest_message_bytes.saturating_sub(ADDED_BYTES));
        self.in_message = count;
        self.tries = 1;
        self.sealer.ask(&packed)
    }

    /// The oldest readings, as many as fit, and how many they are.
    fn fill(&self, room_bytes: usize) -> (usize, Vec<u8>) {
        let messages_since_start = self.sealer.next_number().wrapping_sub(self.start);
        let name = Name { messages_since_start, first_place: self.first_place };
        let mut count = self.waiting.len().min(READINGS_PER_MESSAGE);
        loop {
            let packed = pack(name, self.waiting.get(..count).unwrap_or_default());
            if packed.len() <= room_bytes || count == 1 {
                return (count, packed);
            }
            count = (count * room_bytes / packed.len()).max(1);
        }
    }
}
```

A reading is a row of whole numbers: 21.43 degrees is written 2143. The few that do not fit in a message leave in the next one.

Call `add` every minute, and `send_waiting` every hour. The closure gives the message to your radio, listens for two seconds, and gives back what it heard, or `None`:

```rust,ignore
station.add(reading);
if minute % 60 == 59 {
    station.send_waiting(222, |message| radio_sends_then_listens(message))?;
}
```

The driver of the radio knows how long a message may be: 222 bytes near the gateway, 51 far from it. Without an answer, the same readings leave again in the next hour.

**Far from the gateway, measure less often.** 51 bytes hold two readings, their name and their seal, and at the slowest speed a message stays 2.8 seconds on the air. Here is a day with a reading every minute, then every five minutes:

```sh
field-station air 1
field-station air 5
```

```text
1440 readings a day
SF7, 222 bytes at most: 24 messages, 0.4 s an hour on the air
SF8, 222 bytes at most: 24 messages, 0.6 s an hour on the air
SF9, 115 bytes at most: 78 messages, 2.2 s an hour on the air
SF10, 51 bytes at most: 669 messages, 18.4 s an hour on the air
SF11, 51 bytes at most: 669 messages, 41.2 s an hour on the air, more than the 36 of the law
SF12, 51 bytes at most: 669 messages, 73.6 s an hour on the air, more than the 36 of the law
288 readings a day
SF7, 222 bytes at most: 24 messages, 0.2 s an hour on the air
SF8, 222 bytes at most: 24 messages, 0.3 s an hour on the air
SF9, 115 bytes at most: 24 messages, 0.6 s an hour on the air
SF10, 51 bytes at most: 93 messages, 2.6 s an hour on the air
SF11, 51 bytes at most: 93 messages, 5.8 s an hour on the air
SF12, 51 bytes at most: 93 messages, 10.5 s an hour on the air
```

SF7 is the speed of a station that the gateway hears well, and SF12 that of one at the end of its reach. A radio that has used its time gives nothing back, and the readings wait for the next hour: too many of them, and after a day the oldest ones go.

**2. On the server**, copy [station.rs](field-station/station.rs), [device.rs](field-station/device.rs) for the line `Reading`, [sealed.rs](shared/sealed.rs), [numbers.rs](shared/numbers.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in `src`, with these crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
```

At the top of the `main.rs` of the server:

```rust,ignore
extern crate alloc;

mod device;
mod held_file;
mod key_files;
mod numbers;
mod sealed;
mod station;

use std::path::Path;

use station::{Field, Readings};
```

`Field::beside` starts from the key of this station, that [device-keys](#give-each-device-its-key-and-take-it-back) makes, and from the readings of your database: those of the last day are enough. Give each message to `receive_in_database`, with what writes the new readings in your table, and send its answer back at once. The order is the whole point: your table, then the file beside the key, then the answer. Wherever the power goes, the station still has what your table lacks. `message` is a `Vec<u8>`, that the gateway gives. Here the table is in the memory:

```rust,ignore
let mut table = Readings::new();
let mut field = Field::beside(Path::new("stations/field-1.key"), table.clone())?;
let answer = field.receive_in_database(&message, |new| {
    table.extend(new);
    Ok(())
})?;
```

And this is what `receive_in_database` does with it:

```rust
/// Takes a message, and gives the answer to send back at once: without it, the station sends these readings again. `write` puts the new ones in your
/// database before that. When it gives an error, a disk that is full for example, there is no answer, and the station keeps them.
pub fn receive_in_database(
    &mut self,
    message: &[u8],
    write: impl FnOnce(&Readings) -> Result<(), Box<dyn Error>>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    if let Some(answer) = self.opener.answer_again(message) {
        return Ok(answer.to_vec()); // it did not hear the answer
    }
    let number = number_of(message)?;
    let before = self.opener.saved().clone();
    let content = self.opener.open(message)?;
    let said = unpack(number, &content).map(|said| self.not_there_yet(said));
    let new = said.and_then(|new| write(&new).map(|()| new)).inspect_err(|_| {
        // It is not in your database, or the station has another line `Reading` than this server. This message opens again when it comes again.
        self.opener = Opener::at_home(before);
    })?;
    self.readings.extend(new);
    // The readings are in your database. `answer` now writes in `kept` that they came, before it gives the answer.
    Ok(self.opener.answer(b"", &mut self.kept)?)
}
```

**Your server is in Python?** [station.py](field-station/station.py) does the same: it takes each message once, however late it comes, says which ones it refuses, and writes what came in the same file beside the key. Install first what it needs. The second package is for a Python older than 3.14, which opens zstd by itself:

```sh
python3 -m pip install cryptography "backports.zstd; python_version < '3.14'"
```

Try it with the key and the messages of the day above:

```sh
field-station station.key messages.hex
python3 small-devices/field-station/station.py station.key messages.hex
```

It prints 1,440 lines, one for each minute: `0,0,0,312,1378,1524,640,101325,3918`. The first two numbers are the name of the reading, for the key of your table. Call it again, and no reading comes: these messages came already. No program writes over a file that is there: to play the day a second time, remove `station.key` and `messages.hex` first. The whole program is in [main.rs](field-station/main.rs).

### Good to know

- **Each reading has a name**, that the station says: the start of the station, and the place of the reading since this start. Make it the key of your table, as in `Readings`, and never the minute, nor what was measured: with fresh batteries, the minutes count from zero again, and a calm night says the same as the one before. A reading that is said again, since the answer was lost, has the same name, and counts once.
- `holes` says what is missing: the minutes that never came, and where the station started again without the time. LoRaWAN gives the time to a station that asks (`DeviceTimeReq`): count the minutes since 1970, and a new battery loses its place no more. What waited in its memory is lost all the same.
- `station.py` prints a reading again when the station did not hear three answers, since it says it in another message: the same line, with the same name. A table with this key takes it once.
- LoRaWAN encrypts too, but the company that runs the network has one of its keys, and its answer only says that the gateway heard. This seal goes from your station to your server.
- The Things Network and ChirpStack give you the message in base64: decode it, then give the bytes. The Things Network lets a device have ten answers a day: there, near the gateway, measure every fifteen minutes and call `send_waiting` every three hours. With a gateway of your own and ChirpStack, nobody counts the answers.
- The station keeps a day of readings when the gateway is silent. It takes the 40 KB for them when it starts: if the memory is too short, you see it on your table, and not on the night of a storm.
- The readings that wait are in the memory: a cut of power loses them. Write them in flash when an hour counts.
- For frost, one hour is long. Call `send_waiting` at once when the air goes under two degrees.

## Record a heart for a week, and lose nothing

![A patch records a heart for a week, catches up when the phone comes back, and says nothing to whoever finds it.](heart-patch/cover.svg)

A doctor suspects a rhythm that shows up twice a week, for thirty seconds. So the patient wears a patch on the chest for seven days, which measures the heart 250 times a second and sends it to their phone by Bluetooth. The phone stays in the kitchen while the patient is in the garden, and it is of course in the garden that it happens. A hole of ten seconds may be the ten seconds that count. And a heart is private: an insurer or an employer has no business there.

The patch packs ten seconds at a time: 1,925 bytes instead of 5,000 for an ordinary heart, 1,627 for a calm one. The radio is on two and a half to three times less, and it is what empties the battery. A patient who runs gives more noise, and larger packets. Each packet is sealed at once, under a key that the patch forgets, and waits until the phone says that it has it.

**In thirty years**: still closed, as long as the key stays yours. No public key goes over the air; as far as is known, a quantum computer would only try faster, and still need far too many tries to open a seal of ChaCha20-Poly1305 without its 32 bytes. It does not prove who measured, since both ends have the key, nor when: write the hour in the record of each day, and sign it at home, with [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites).

![A patch seals each packet and keeps it until the phone has it; whoever finds the patch reads nothing.](heart-patch/drawing.svg)

### Try it

One hour of heart. The phone is in another room for twenty minutes, its system closes the application, the radio damages packets or loses answers now and then, the chip has two worn sectors, an electrode comes off for a minute, and a stranger in the same room tries:

```sh
heart-patch
```

```text
900000 measures of 2 bytes: 1800 KB
ten seconds, sealed: 1627 bytes for this calm heart, 1925 for one whose rhythm varies
395 packets sent, 652 KB, sealed
sent again: 30, of which 18 damaged on the way
a new battery while 60 packets waited
worn sectors in the chip, that the patch went past: 2
the application of the phone was closed, and started again
an electrode was off for a minute: its noise took 12 packets, and each says when it began
missing on the phone: from 30:00 to 30:10, when the battery was changed

a stranger answered 120 times in the place of the phone: the patch kept its packets
a stranger made 3 packets of their own: the phone answers 0
a stranger recorded the 395 packets: they open 0
a stranger steals the patch, and reads its memory: they open 0
```

The last line is a patch that somebody finds in the changing room of a pool: even what still waits in it stays shut.

### In your project

**In one command:** [`cookbook add heart-patch`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. For the board, `cookbook take heart-patch --board nrf52840` makes a project of its own. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

The patch calls `add` with its measures, says what `to_send` gives, and gives the answer to `hear`. The phone gives each packet to `receive_in_file`, and sends back what this gives. [main.rs](heart-patch/main.rs) plays both ends on a computer: read it first.

**1. On the patch**, follow [these steps](#put-one-on-your-board), and copy [device.rs](heart-patch/device.rs), [sealed.rs](shared/sealed.rs) and [numbers.rs](shared/numbers.rs) in `src`. The packets wait in a flash chip, that you reach with seven functions:

```rust
/// Where the packets wait for the phone: a flash chip, with one sector of 4 KB for each packet.
///
/// Sectors wear out, one after the other. Do nothing about it here: when the driver gives an error, give it, and when it gives none, the bytes that
/// come back are wrong, and the patch sees it. It reads back each packet, and one that is not whole goes in the next sector.
pub trait Store {
    type Error;

    /// How many packets it holds. A chip of 16 MB has 4,096 sectors: more than eleven hours without the phone.
    fn packets(&self) -> u32;
    /// The longest packet that fits.
    fn packet_bytes(&self) -> usize;
    /// Writes the packet, and only then its number: a packet that a cut of power left in pieces has none.
    fn write(&mut self, place: u32, number: u32, packet: &[u8]) -> Result<(), Self::Error>;
    fn read(&self, place: u32) -> Result<Vec<u8>, Self::Error>;
    /// The phone has this packet. A few zeros beside its number say so: a flash takes them without an erase.
    fn mark_received(&mut self, place: u32) -> Result<(), Self::Error>;
    /// This sector is worn out: zeros over the number say so, also after a cut of power.
    fn mark_worn_out(&mut self, place: u32) -> Result<(), Self::Error>;
    fn find(&self, place: u32) -> Result<Found, Self::Error>;
}
```

```rust
/// What there is in a sector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// No whole packet: it was erased, or the power went in the middle.
    Nothing,
    Packet {
        number: u32,
        is_received: bool,
    },
    WornOut,
}
```

[firmware.rs](heart-patch/firmware.rs) has these functions for any flash whose driver has the trait `NorFlash`.

Then the patch has three calls: `add` for what the sensor measured, `to_send` for the packet that the radio must send, `hear` for the answer. The phone answers with a receipt, sixteen bytes that nobody else can make. The patch forgets the key of a packet at once, and keeps the receipt that it expects:

```rust
/// Every ten seconds, what the sensor measured.
pub fn add(&mut self, measures: &[i16]) -> Result<(), NotKept<S::Error, K::Error>> {
    let content = content_of(self.next_number, self.measured, measures);
    let packed = pack(&content);
    let fits = packed.len() + ADDED_BYTES + BEHIND_BYTES <= self.store.packet_bytes()
        && content.len() <= MOST_OPENED_BYTES;
    if !fits && measures.len() > 1 {
        // An electrode that comes off measures noise, and noise does not get smaller: it takes two packets.
        let (first, second) = measures.split_at(measures.len() / 2);
        let first = self.add(first);
        return self.add(second).and(first);
    }
    let number = self.next_number;
    self.next_number = number.saturating_add(1); // in 1,300 years
    self.measured += measures.len() as u64;
    self.keep(number, &packed)
}
```

```rust
/// Writes a packet in the next sector that takes it.
fn keep(&mut self, number: u32, packed: &[u8]) -> Result<(), NotKept<S::Error, K::Error>> {
    // The sectors whose packet did not stay whole serve again.
    if let Ok(oldest) = self.oldest_whole() {
        self.oldest = oldest.map(|whole| whole.waiting);
    }
    self.next_free().ok_or(NotKept::NoRoom)?;
    let (mut packet, receipt) =
        self.sealer.seal_with_receipt(packed).map_err(NotKept::NotSealed)?;
    // The receipt stays here, behind the packet: it is how the patch knows the answer of the phone.
    packet.extend(receipt.0);
    packet.extend(self.measured.to_be_bytes());
    packet.extend(check_of(&packet));

    let mut refused = NotKept::WornOut;
    for _ in 0..SECTORS_PER_PACKET {
        let step = self.next_free().ok_or(NotKept::NoRoom)?;
        let place = (self.next_place + step) % self.store.packets();
        match self.write_and_read_back(place, number, &packet) {
            Ok(()) => {
                self.oldest.get_or_insert(Waiting { number, place });
                (self.next_place, self.passed) = ((place + 1) % self.store.packets(), 0);
                return Ok(());
            }
            Err(reason) => refused = reason,
        }
        self.passed = step + 1;
        // When the chip refuses this too, the sector stays without a mark, and is tried again in its turn.
        self.store.mark_worn_out(place).ok();
    }
    Err(refused)
}
```

```rust
/// The answer of the phone. The receipt of the oldest packet says that it is there for good. Anything else changes nothing.
pub fn hear(&mut self, answer: &[u8]) -> Result<(), NotHeard<S::Error>> {
    let sent = self.oldest_whole().map_err(NotHeard::Store)?;
    let sent = sent.filter(|sent| sent.receipt.is(answer)).ok_or(NotHeard::NoReceipt)?.waiting;
    // A chip that refuses this mark loses nothing: the mark of the next packet says that the phone has this one too.
    self.store.mark_received(sent.place).ok();
    self.oldest = self.behind(sent);
    Ok(())
}
```

An error of `add` says that these ten seconds are lost: light a lamp, and go on with the next ones. They had a number and a time, so the phone sees when they are missing.

Each packet says how many measures there were before it, since the patch was put on. This is its time: a number does not give it, since an electrode that comes off makes noise, and noise takes two packets for ten seconds. Your sensor does not measure 250 times a second? Change `MEASURES_PER_SECOND`.

Call it in your loop, every ten seconds:

```rust,ignore
patch.add(&measures)?;
while let Some(packet) = patch.to_send()? {
    let answer = bluetooth_exchange(&packet);
    if answer.is_none_or(|answer| patch.hear(&answer).is_err()) {
        break; // no answer, or that of a stranger: the same packet leaves in ten seconds
    }
}
```

`bluetooth_exchange` is yours: it sends the packet, and waits for the receipt, for a tenth of a second for example. None came, or something else? The radio sleeps, and the same packet leaves in ten seconds: a phone that is away empties no battery.

**2. On the phone**, copy [phone.rs](heart-patch/phone.rs), [device.rs](heart-patch/device.rs), [sealed.rs](shared/sealed.rs), [numbers.rs](shared/numbers.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in `src`, with these crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
cargo add sha2@0.11
```

At the top of the `main.rs` of the phone:

```rust,ignore
extern crate alloc;

mod device;
mod held_file;
mod key_files;
mod numbers;
mod phone;
mod sealed;

use std::path::PathBuf;

use device::MESSAGES_PER_KEY;
use key_files::{KeptFile, read_key};
use phone::{Heart, Phone};
use sealed::Direction;
```

When the application starts, for the first time or not, it has the key of the patch and what it wrote last. `files` is a `PathBuf`, the folder of your application:

```rust,ignore
let key = read_key(&files.join("patch.key"))?;
let first = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;
let mark = key.mark().ok_or("no mark for this key")?;
let kept = KeptFile(files.join("patch.line"));
let saved = kept.saved()?.unwrap_or(first);
let mut phone = Phone::new(mark, saved, kept, Heart::of(mark))?;
```

Then for each packet that comes, a receipt to send back at once:

```rust,ignore
let receipt = phone.receive_in_file(&packet, |number, packet| {
    // In your table, a row for each packet is enough: these four.
    println!("{number}, {}, {}, {:?}", packet.start, packet.count, packet.measures);
    Ok(())
})?;
```

`packet` is a `Vec<u8>`. Whatever comes, `receive_in_file` gives the receipt to send back, or a refusal, and then there is nothing to send. It gives you the measures to write before that, and keeps none of them: a week is 300 MB.

```rust
/// The same, for a week, which is 300 MB. `write` puts the measures in your file, under the number of their packet, and they do not stay in the memory. When
/// it gives an error, a disk that is full for example, there is no receipt, and the patch sends this packet again.
pub fn receive_in_file(
    &mut self,
    packet: &[u8],
    write: impl FnOnce(u32, &Packet) -> Result<(), Box<dyn Error>>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    self.receive_with(packet, |number, packet| {
        write(number, packet)?;
        packet.measures = Vec::new();
        Ok(())
    })
}
```

```rust
fn take(
    &mut self,
    packet: &[u8],
    keep: impl FnOnce(u32, &mut Packet) -> Result<(), Box<dyn Error>>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let before = self.opener.saved().clone();
    let (number, mut packet) = unpack(&self.opener.open(packet)?)?;
    if let Err(error) = keep(number, &mut packet) {
        self.opener = Opener::at_home(before); // it opens again when it comes again
        return Err(error);
    }
    self.heart.packets.insert(number, packet);
    // The measures are in your file. `answer` now writes in `kept` that they came, before it gives the receipt.
    Ok(self.opener.answer(b"", &mut self.kept)?)
}
```

The system closes the application when it likes, and the patient starts it again. `Phone::new` goes on from what `kept` wrote and from a `Heart`: fill its `packets` from the rows of your table, without their measures, and its `receipts` from a file that you write now and then. Taken from the table, the packets have the last one too, even when the application was closed a moment after it: from an older copy of the heart, the doctor would hear of a hole that is not there. Next week the patient gets a new patch, that counts its packets from zero: give it a new file for its heart. The heart holds the mark of its patch, that `PairingKey::mark` gives, and `Phone::new` refuses the one of another patch instead of writing over it.

On a computer that takes the place of the phone, `KeptLine::beside(key_file, Direction::FromDevice, MESSAGES_PER_KEY)`, of the same `key_files.rs`, gives both `saved` and `kept`, and refuses an old copy. The whole hour is in [main.rs](heart-patch/main.rs), with how both ends start from the pairing key.

### Good to know

- `Packet::began` says when each packet begins, since the patch was put on, and `holes` when nothing was recorded: no room, a chip that lost a packet, a new battery. Show both to the doctor: "at 50 minutes and 10 seconds" is half of the answer. Write the hour when the patch was put on beside them.
- A hole at a new battery may be longer than it says: the clock of the patch is its sensor, and it does not know how long it was without power. When the battery is changed, write the hour again. `missing` counts the packets that never came.
- After a cut of power, the patch reads in its chip which packets it has, and which ones the phone has: it goes on, and none is lost. Only the ten seconds that were being measured are.
- A sector of the chip that wears out loses nothing: the packet goes in the next one, and a mark says not to come back. When one wears out later, while its packet waits, these ten seconds alone are lost.
- A chip of 16 MB holds more than eleven hours without the phone. When it is full, `add` says `NoRoom`: light a lamp, so that the patient takes the phone back.
- An electrode that comes off measures noise, and noise does not get smaller: ten seconds of it go in two packets, of five seconds each.
- One week is 300 MB of measures, and 98 to 116 MB on the air. `receive` keeps them in the memory, for some hours; `receive_in_file` gives them to your file.
- A new phone, that has the pairing key and nothing else, takes what comes from there on. `missing` says how many packets it never had: tell it to the doctor.
- The length of a packet says a little of the heart: a fast one packs less well. Where this is too much, fill every packet up to 2 KB with zeros before the seal.
- This code is an example, and no certified medical device: [what is left to do](#for-a-medical-device).

### For a medical device

These programs carry the measures and hide them. A device for a patient needs more, that its maker writes and has checked by an authority:

- **An alarm when nothing comes.** The phone shows `holes`, and says after a minute that the patch is silent: loose, far, or without a battery.
- **The true hour.** The patch counts from the moment when it was put on. The phone writes this hour, and again at each new battery.
- **What ran.** The number of the version, in the record of each patient: [firmware-update](#update-a-device-by-radio-with-what-changed) gives one to each.
- **Who and when.** Sign the record of each day, with [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites): a seal says neither.
- **What is a standard, and what is not.** ChaCha20-Poly1305 is RFC 8439, X25519 is RFC 7748, HKDF is RFC 5869. The way in which the keys go forward, in `sealed.rs`, is ours, and SHRINCS is BIP 363, still a draft. If your certifier wants FIPS alone, take AES-256-GCM in the place of the cipher, and ML-DSA (FIPS 204) in the place of the signature.
- **Its own tests**, on its own board, with its own battery.

## Keep the last minutes before a crash

![A drone falls in a lake, and its small chip still holds the last five and a half minutes, up to the crash.](flight-recorder/cover.svg)

Your drone fell in a lake, or a machine stopped in the night with a noise. What happened in the last minutes? The log knows, if it is still there: written in a file, it was in the memory when the power went. An aircraft has a black box for that. Here is yours: a flash chip that costs less than a coffee, and a log that says everything, 200 lines a second. Whoever finds the machine before you takes the chip off, and reads nothing.

The chip holds four times more this way: 1 MB keeps the last five and a half minutes instead of a minute and a quarter. The power may go at any moment: what was written stays, and only the last piece, a third of a second, is lost.

**In thirty years**: still closed, as long as the key stays yours. No public key goes over the air; as far as is known, a quantum computer would only try faster, and still need far too many tries to open a seal of ChaCha20-Poly1305 without its 32 bytes. It proves nothing to a judge, since you have the key too: the day of the crash, before anybody, sign the copy of the chip with [sign-files](../shrincs/README.md#sign-the-files-that-you-publish).

![The log of a machine fills a flash chip in small sealed pieces; after a crash, you read it up to the last one.](flight-recorder/drawing.svg)

### Try it

Ten minutes of flight, then a shock that cuts the power in the middle of a write. `machine.key` is the key that the machine had received, and `crash.bin` the copy of its chip:

```sh
flight-recorder fly machine.key crash.bin
flight-recorder read machine.key crash.bin flight.log
```

```text
7976189 bytes of log were written on a chip of 1048576
crash.bin: the copy of the chip, after the crash
sector 40: worn out: the recorder went past it
sector 213: a piece that was cut, or worn out, or that this key did not write
flight.log: 65279 lines, 4338755 bytes from 255 sectors
```

The log goes up to a few lines before the shock: look at the end with `tail flight.log`. Its last line ends with `[…]`, since the power went in the middle of it, and its first one begins so: what came before is not on the chip any more. This chip has flown for a year, and its sector 40 no longer keeps what is written there: the recorder saw it, and wrote the same lines in the next one.

Somebody finds the chip before you, and erases a sector. Nothing is put together over the hole: the log says where it is, and so does the screen.

```sh
flight-recorder erase crash.bin 100 hole.bin
flight-recorder read machine.key hole.bin hole.log
```

```text
hole.bin: the same chip, with nothing in sector 100
sector 40: worn out: the recorder went past it
sector 100: nothing is there any more: somebody erased it, or it is worn out
sector 213: a piece that was cut, or worn out, or that this key did not write
hole.log, line 36110: a part of the log is missing here, between sector 99 and sector 101
hole.log: 65022 lines, 4321678 bytes from 254 sectors
```

`grep -C1 missing hole.log` shows the place:

```text
00453855 IMU ax=0.026 ay=-0.034 az=9.770 gx=-0.19 gy=0.07[…]
[a part of the log is missing here, between sector 99 and sector 101]
[…]455150 IMU ax=-0.017 ay=0.003 az=9.850 gx=0.09 gy=-0.12 gz=0.16
```

No program writes over a file that is there: to fly a second time, remove `machine.key` and the others first, or give other names. With another key, the chip says nothing:

```sh
device-keys new keys other-machine
flight-recorder read keys/other-machine.key crash.bin nothing.log
```

### In your project

**In one command:** [`cookbook add flight-recorder`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. For the board, `cookbook take flight-recorder --board nrf52840` makes a project of its own. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

The machine calls `write_line` for each line, and `save` when it stops or feels a shock. At your desk, `read` opens a copy of the chip. [main.rs](flight-recorder/main.rs) plays both ends on a computer: read it first.

**1. In the machine**, follow [these steps](#put-one-on-your-board), and copy [device.rs](flight-recorder/device.rs) and [sealed.rs](shared/sealed.rs) in `src`. Write four functions with the driver of your chip, a W25Q for example:

```rust
/// The flash chip: write these four functions with the driver of yours.
///
/// Sectors wear out, one after the other. Do nothing about it here: when the driver gives an error, give it, and when it gives none, the bytes that
/// come back are wrong, and the recorder sees it. It reads back all that it writes, and goes to the next sector.
pub trait Flash {
    type Error;

    fn sectors(&self) -> u32;
    /// Reads a part of a sector, `offset` bytes after its start.
    fn read(&self, sector: u32, offset: usize, bytes: &mut [u8]) -> Result<(), Self::Error>;
    fn erase(&mut self, sector: u32) -> Result<(), Self::Error>;
    /// Writes in an erased part of a sector, or zeros over what is written.
    fn write(&mut self, sector: u32, offset: usize, bytes: &[u8]) -> Result<(), Self::Error>;
}
```

[firmware.rs](flight-recorder/firmware.rs) has them for any flash whose driver has the trait `NorFlash`.

**2. Write your lines.** Any text will do, and `write_line` decides when a piece goes to the chip:

```rust
pub fn write_line(&mut self, line: &str) -> Written<(), F, K> {
    self.waiting.extend(line.as_bytes());
    self.waiting.push(b'\n');
    while self.waiting.len() >= PIECE_TEXT_BYTES {
        self.write_piece(SECTORS_PER_LINE).inspect_err(|_| self.keep_the_last_lines())?;
    }
    Ok(())
}
```

```rust
fn try_piece(&mut self) -> Written<(), F, K> {
    if self.room_bytes < SMALLEST_ROOM_BYTES {
        self.start_sector()?;
    }
    let (text_bytes, packed) = self.fill_room();
    let number = self.sealer.next_number();
    let before = self.last_piece.unwrap_or(number);
    let link = [before, self.since].map(u32::to_be_bytes).concat();
    let sealed = self.sealer.seal(&[link, packed].concat()).map_err(NotWritten::NotSealed)?;
    let length = sealed.len() as u16;
    let piece = [&length.to_le_bytes()[..], &(!length).to_le_bytes(), &sealed].concat();

    let offset = SECTOR_BYTES - self.room_bytes;
    // If the chip does not take it, a part of it may be there: the next piece starts another sector.
    let room_bytes = core::mem::take(&mut self.room_bytes);
    self.write_and_read_back(offset, &piece)?;
    self.room_bytes = room_bytes - piece.len();
    (self.last_piece, self.since) = (Some(number), GOES_ON);
    self.waiting.drain(..text_bytes);
    Ok(())
}
```

```rust
/// A sector that does not take the piece is left there, and the same text goes in the next one.
fn write_piece(&mut self, most_sectors: u32) -> Written<(), F, K> {
    let mut tries = 1;
    loop {
        match self.try_piece() {
            Err(NotWritten::Flash(_) | NotWritten::WornOut) if tries < most_sectors => {
                tries += 1;
            }
            written => return written,
        }
    }
}
```

Each piece holds, under its seal, the number of the piece before it: this is how the reader knows that one is missing. What does not come back as it was written goes in the next sector, and the one that is worn out gets a mark, that stays when the power goes. Call `save` when the machine stops by itself, or when it feels a shock: it writes what still waits.

`write_line` gives an error when four sectors one after the other take nothing. Light a lamp, and go on: the line waits in the memory with those before it, and goes with the next one. When the chip takes nothing for longer, the last 8,000 bytes stay, and the log says how many are lost.

**3. After the crash**, read the whole chip in a file. A clip and a reader for a few euros do it with `flashrom -r crash.bin`, even when the rest of the board is dead. Then `flight-recorder read` with the key that you kept at home, as above.

To do it in a program of yours, copy [reader.rs](flight-recorder/reader.rs), [device.rs](flight-recorder/device.rs), [sealed.rs](shared/sealed.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in `src`, with these crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
```

At the top of the `main.rs` of your desk:

```rust,ignore
extern crate alloc;

mod device;
mod held_file;
mod key_files;
mod reader;
mod sealed;

use std::path::Path;

use device::MESSAGES_PER_KEY;
use key_files::read_key;
use reader::read;
use sealed::Direction;
```

`read` takes the bytes of the chip and the first key of the machine:

```rust,ignore
let chip = std::fs::read("crash.bin")?;
let key = read_key(Path::new("machine.key"))?;
let first = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;
let recording = read(&chip, first);
if recording.sectors == 0 {
    return Err("nothing that this key opens".into());
}
for hole in &recording.holes {
    eprintln!("line {}: {}", hole.line, hole.reason);
}
println!("{}", String::from_utf8_lossy(&recording.text));
```

The rest is in [main.rs](flight-recorder/main.rs).

### Good to know

- The machine erases its pairing key once it is paired. Even with all that is left in it, a thief does not open what is on the chip: you do, with the file that you kept.
- The numbers of the pieces are in the flash of the microcontroller, and not on the chip of the log. Otherwise somebody could erase the chip, and make the machine use a number twice.
- The chip is a ring. When it is full, the oldest sector goes, and the last minutes are always there.
- After a cut of power the machine writes on, and the log says so between the two flights: "the recorder starts again here, and what it had not written yet is lost".
- A sector that wears out stops nothing and loses nothing: its lines go in the next one, and the reader names it. When it wears out later, once its lines are there, the piece with the wrong bit is lost, a third of a second, and none of the others. A chip that begins to wear out is near its end: change it.
- When somebody erases the last sectors, nothing on the chip says how far the log went: it ends with a line that is cut, `[…]`, as after any crash.
- Each sector is erased as often as the others: at this pace, once every five and a half minutes on a chip of 1 MB. A chip that stands 100,000 erasures lasts a year of flight, and sixteen when it has 16 MB.

## Update a device by radio, with what changed

![A repair goes by radio to three thousand sensors, eleven times smaller, and a program that is not yours never starts.](firmware-update/cover.svg)

You have sold three thousand water sensors, and one of them reports a leak that does not exist: a bug. Nobody will drive to three thousand cellars. The new version is 291 KB, over a radio that sends a few hundred bytes a second, and the devices have no room to hold it in memory. If one of them starts on half a program, it is dead. If a stranger sends a program of their own, it is worse. And if they send back your own version of last year, with the hole that you have closed since, it is as bad.

What you send here is the difference with the version that the devices have, and your signature: 26 KB in all. First comes the offer, 5.8 KB: the number of the version, its length and its SHA-256, signed by you. The device erases nothing before it has verified it. Then come the blocks, 20.6 KB, for 4 KB of program each, the size that a flash chip erases, so the device never holds more than one of them. It starts on the new version when all of it is there, and is what you signed.

**In thirty years**: still proves who signed. The signature is that of SHRINCS, that rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. What travels is closed as the words of the [drone](#fly-more-drones-on-one-radio) are.

![Only what changed goes by radio, and the device starts on it if it is yours, and newer.](firmware-update/drawing.svg)

### Try it

One message out of ten is lost, and the power goes in the middle. Then a stranger tries, without the key of the device, then with it:

```sh
firmware-update
```

```text
the new version: 290830 bytes
the update: 26411 bytes in 73 messages, sealed
of which 5837 are the offer, with your signature, and 20574 what changed
after 2 cuts of power, the device starts on version 3

a stranger offers a program of their own, without the key: the device calls, and gets no answer
the same, by one who copied the pairing key: refused, it is not signed by you
they offer your version 1, that you signed: refused, it is not newer than the version that runs
they say that it is version 9: refused, it is not signed by you
the device is stolen, and you forget it: the device calls, and gets no answer
```

And with two versions of a program of yours, as they are in the flash. The compiler gives a file that holds more than that: `arm-none-eabi-objcopy -O binary <program> old.bin` makes one for an ARM chip, and `espflash save-image`, [below](#in-your-project-5), for an ESP32:

```sh
firmware-update measure old.bin new.bin
```

The program of the [station](#send-an-hour-of-readings-in-one-lora-message) for an ESP32-C3 has 569 KB. With another number in one of its constants, the update takes 12 to 18 KB, your signature included. With one line more, that moves all that comes after it, 18 KB. A new compiler moves everything: keep the same one between two versions.

### In your project

**In one command:** [`cookbook add firmware-update`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. For the board, `cookbook take firmware-update --board nrf52840` makes a project of its own. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

The server makes a `release` once for each version, and gives each message of a device to `receive`. The device says what `call` gives, gives what comes to `hear`, and calls `ask_again` when nothing comes. [main.rs](firmware-update/main.rs) plays both ends on a computer: read it first.

There are two keys here. The pairing key, one for each device, says who speaks. The signature, one for all, says that the program is yours: its secret half never leaves your desk.

**1. On your side, once**, make the key that signs, and put its public half in each device at the factory. [sign-files](../shrincs/README.md#before-you-start) shows how to make one and keep it.

**2. For each version**, copy in the folder `src` of your server [server.rs](firmware-update/server.rs), [device.rs](firmware-update/device.rs), [sealed.rs](shared/sealed.rs), [session.rs](shared/session.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs), then [keys.rs](../shrincs/shared/keys.rs) and [files.rs](../shrincs/shared/files.rs), that read the key that signs. If you took this recipe with the command, `cookbook add sign-files` brings these two. By hand, with these crates:

```sh
cargo add bitcoin2050-shrincs bitcoin2050-primitives bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
cargo add curve25519-dalek@5.1 --features zeroize
cargo add hkdf@0.13 sha2@0.11
```

At the top of the `main.rs` of the server:

```rust,ignore
extern crate alloc;

mod device;
mod files;
mod held_file;
mod key_files;
mod keys;
mod sealed;
mod server;
mod session;

use std::path::Path;

use key_files::read_key;
use keys::{read_secret_key, structure_of_keys};
use server::{Server, numbered, release};
```

Give a number to each version with `numbered`, which puts it at the end of the program. Then `release` makes the update once, for all. Tell it how much room a half of the flash has in your devices: a version that does not fit is refused here, and not in three thousand cellars.

```rust
/// `older` and `newer` are two programs with their numbers, and `room` what a half of the flash holds in your devices.
pub fn release(
    older: &[u8],
    newer: &[u8],
    room: usize,
    secret_key: &SecretKey,
) -> Result<Release, Box<dyn Error>> {
    let (older_version, version) =
        version_of(older).zip(version_of(newer)).ok_or("a version without a number")?;
    if version <= older_version {
        return Err(format!("version {version} is not newer than {older_version}").into());
    }
    if newer.len() > room {
        let length = newer.len();
        return Err(format!(
            "version {version} has {length} bytes, and a device has room for {room}"
        )
        .into());
    }
    let mut offer = version.to_be_bytes().to_vec();
    offer.extend(u32::try_from(newer.len())?.to_be_bytes());
    offer.extend(Sha256::digest(newer));
    let offer = sign(&offer, secret_key)?;
    Ok(Release { older_version, offer, blocks: blocks(older, newer)?, length: newer.len() })
}
```

Here 262,144 bytes are a half of the flash, and `my.secret` is the key of step 1:

```rust,ignore
let older = numbered(&std::fs::read("older.bin")?, 2);
let newer = numbered(&std::fs::read("newer.bin")?, 3);
let secret_key = read_secret_key(Path::new("my.secret"), structure_of_keys()?)?;
let release = release(&older, &newer, 262_144, &secret_key)?;
```

Then the server answers to each device under a key of its own. `message` is a `Vec<u8>`, that the device 42 has just sent, and what comes back is to send to it, in order:

```rust,ignore
let mut server = Server::new(release);
server.pair(42, read_key(Path::new("devices/pump-42.key"))?);
let answers = server.receive(42, &message)?;
```

**3. In the device**, follow [these steps](#put-one-on-your-board), with these crates:

```sh
cargo add bitcoin2050-zstd --no-default-features --features decompress
cargo add bitcoin2050-shrincs sha2 --no-default-features
```

Copy [device.rs](firmware-update/device.rs), `sealed.rs` and `session.rs`. Your flash has two halves: the version that runs is in one, and the new one is written in the other. Seven functions reach it:

```rust
/// The half of the flash that does not run. Write these seven functions with the driver of your chip.
///
/// A program needs all its sectors, and one that is worn out cannot be left out. Do nothing about it here: the SHA-256 of the whole says it, with
/// `NotWhole`, and the device stays on the version that runs.
pub trait Spare {
    type Error;

    /// How long a version may be. What comes after this half, the keys for example, is not for it.
    fn room(&self) -> usize;
    /// Erases the place of a block, then writes it.
    fn write(&mut self, block: u16, bytes: &[u8]) -> Result<(), Self::Error>;
    /// The first bytes of this half. A microcontroller reads its flash as memory: nothing is copied.
    fn bytes(&self, length: usize) -> &[u8];
    /// A sector apart: the number of the version that is coming, then four bytes for each block, that become zeros once it is there.
    fn mark(&mut self, block: u16) -> Result<(), Self::Error>;
    fn is_marked(&self, block: u16) -> bool;
    /// The version that these marks are about.
    fn version(&self) -> Option<u32>;
    /// Erases the marks, and writes the number of another version.
    fn start(&mut self, version: u32) -> Result<(), Self::Error>;
}
```

[firmware.rs](firmware-update/firmware.rs) has them for any flash whose driver has the trait `NorFlash`.

**4. Once a day**, send `call`, and give `hear` all that comes. It says what to do next: wait, send a message, or start on the other half. When nothing comes for a while, `ask_again`, and after five times `call`: your server may have started again. The blocks that are there stay there:

```rust
/// Give it all that comes.
pub fn hear(&mut self, message: &[u8]) -> Result<Next, NotTaken<S::Error>> {
    match self.line.open(message).map_err(NotTaken::Refused)? {
        Heard::Ready => return Ok(self.ask(&[])),
        Heard::Message(content) if self.offer.is_none() => self.take_offer(&content)?,
        Heard::Message(content) => {
            self.take_block(&content)?;
            self.asked = self.asked.saturating_sub(1);
            if self.asked > 0 {
                return Ok(Next::Wait);
            }
        }
    }
    self.ask_or_start()
}
```

This is where a version is accepted, before anything is erased. Somebody who copied the pairing key can say what they like here, and has no signature of yours:

```rust
fn take_offer(&mut self, content: &[u8]) -> Result<(), NotTaken<S::Error>> {
    let (signed, signature) =
        content.split_first_chunk::<OFFER_BYTES>().ok_or(NotTaken::NotExpected)?;
    let (numbers, _) = signed.as_chunks();
    let [version, length] = [numbers[0], numbers[1]].map(u32::from_be_bytes);
    let digest = *signed.last_chunk().ok_or(NotTaken::NotExpected)?;
    if version_of(self.running).is_none_or(|running| version <= running) {
        return Err(NotTaken::OldVersion);
    }
    if signature.len() > LONGEST_SIGNATURE_BYTES {
        return Err(NotTaken::NotSigned);
    }
    let public_key = self.public_key.to_bytes();
    verify(signed, signature, PURPOSE, &public_key).map_err(|_| NotTaken::NotSigned)?;
    let length = length as usize;
    if length > self.spare.room() {
        return Err(NotTaken::TooLong);
    }
    // From here on, it is a version of yours, newer than what runs, and that fits.
    if self.spare.version() != Some(version) {
        self.spare.start(version).map_err(NotTaken::Flash)?;
    }
    self.offer = Some(Offer { version, length, digest });
    Ok(())
}
```

The whole story, with the cuts of power and the stranger, is in [main.rs](firmware-update/main.rs).

**5. Try it on an ESP32-C3.** Its loader chooses between two halves of the flash, 640 KB each, and [its project](boards/esp32c3/src/chip.rs) says how to tell it which one. Load the program, then make two versions of it, that fill a half with their number at the end:

This is in [the book](../README.md), and not in a project taken from it:

```sh
cd small-devices/boards/esp32c3
cargo build --release --bin firmware-update
espflash save-image --chip esp32c3 --flash-size 4mb target/riscv32imc-unknown-none-elf/release/firmware-update older.bin
cargo build --release --bin firmware-update --features next-version
espflash save-image --chip esp32c3 --flash-size 4mb target/riscv32imc-unknown-none-elf/release/firmware-update newer.bin
firmware-update fill older.bin 655360 2 older.half
firmware-update fill newer.bin 655360 3 newer.half
```

The first one goes by cable, after `cargo run --release --bin firmware-update`, which writes the loader and the partitions. The second one goes by radio, that the computer plays:

```sh
espflash write-bin 0x10000 older.half
firmware-update board /dev/ttyUSB0 older.half newer.half
```

On the emulator, 13 KB pass, with your signature, and the board says at the end:

```text
you offer your version 3: the device starts on it
the board runs version 3: no leak: the pump was running
```

An nRF52840 has no such loader: take one, `embassy-boot-nrf` for example. To try the update without it, put the version that runs in the flash first: `firmware-update running running.bin`, then `probe-rs download --chip nRF52840_xxAA --binary-format bin --base-address 0x38000 running.bin`.

### Good to know

- The signature is made to resist quantum computers: it rests on SHA-256 alone; as far as is known, such a computer would only try faster, and still need far too many tries to forge one. The scheme is BIP 363, still a draft. The line of the radio is another matter: see [who can listen](#who-can-listen-who-can-speak).
- The version that runs is only read. Until the last moment, the device can go back to it.
- Two programs under one number confuse everybody, you first: a device that has some blocks of the one starts over when it gets the other. Give a new number to each program that leaves your desk.
- The signature takes 5,777 bytes, once for each version. If your radio is slow, sign with [sign-with-state](../shrincs/README.md#make-short-signatures): 548 bytes, and the devices take these too, as they are. For its call and its requests, a device sends less than 500 bytes itself. What the radio loses comes on top.
- After a cut of power, the device calls again, and asks only for the blocks that it does not have. When your server starts again, it needs the pairing keys and the release, and nothing else.
- A block that is all new takes up to 4 KB. When your radio carries less at once, let its protocol cut the message, as Bluetooth and the file transfer of LoRaWAN do.
- A device that runs another version than the older one gets nothing: make a release for each version that is still out there.

## Report from the sea, and pay for three times fewer messages

![A ship tells its position all week in 21 satellite messages instead of 60, and a pirate who reads the mail finds nothing.](ship-report/cover.svg)

A cargo sails from Lisbon to the south-west. The office wants its position, its speed and the weather around it every ten minutes. Out there only the satellite answers: a message holds 340 bytes at most, and each one is on the bill, full or not. As plain numbers, seventeen reports fill a message, and a week takes sixty. They arrive in the mail of the office, where a pirate who has the password knows each day where the ship is.

Here a message leaves when it is full, with about fifty reports in it, and the week takes twenty-one. When something is wrong, it does not wait. At the quay, where nothing changes and nothing fills a message, one leaves each day all the same. In the mail there is only noise. The box of the ship is a small board, or an ordinary computer: a Raspberry Pi, the PC of the bridge.

**In thirty years**: still closed, as long as the key stays yours. No public key goes over the air; as far as is known, a quantum computer would only try faster, and still need far too many tries to open a seal of ChaCha20-Poly1305 without its 32 bytes.

![Reports from a ship gather until a satellite message is full: twenty-one to pay for instead of sixty.](ship-report/drawing.svg)

### Try it

One week at sea. One try out of three fails, because the ship rolls and the antenna loses the satellite. A pirate reads the mail of the office, and writes there too:

```sh
ship-report
```

```text
1008 reports in 7 days
messages to pay for: 60 as they are, 86 in protobuf, 21 packed and sealed
tries that the satellite did not take: 10
missing in the office, where the last one came first: 0
after three days: 27.355, -23.705

a pirate looks for the position: refused, changed on the way, or not from the other end
they send an old message again: refused, it came already
they say that the ship is in the harbour: refused, changed on the way, or not from the other end
again, after the office has started again: refused, it came already
they board the ship, and read the memory of the box: it opens 0 of its messages
```

And a day with an ordinary computer on board, whose power is cut every two hours. Its key and what waits are in the folder `at-sea/ship`, and the office has its own copy of the key in `at-sea/office`:

```sh
ship-report files at-sea
```

```text
144 reports in a day, and the computer started 13 times
messages to pay for: 3
missing in the office: 0
numbers that the computer may have left out when it started: 30
```

No program writes over a file that is there: to play it a second time, remove `at-sea` first.

### In your project

**In one command:** [`cookbook add ship-report`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. For the board, `cookbook take ship-report --board nrf52840` makes a project of its own. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

The ship calls `add` for each report, and `send` when a satellite passes. The office gives each message to `receive`, writes it in its database, then calls `keep`. [main.rs](ship-report/main.rs) plays both ends on a computer: read it first.

**1. Say what you measure**, in the line `Report` of [device.rs](ship-report/device.rs). The ship and the office have the same file:

```rust
use alloc::collections::VecDeque;
use alloc::vec::Vec;

use bitcoin2050_zstd::{ChecksumOption, CompressionLevel, EncoderOptions, compress};

use crate::numbers;
use crate::sealed::{ADDED_BYTES, Kept, NotSealed, Saved, Sealer};

/// Whole numbers: the minute of the report, that the GPS or the satellite gives, the latitude and the longitude in hundred-thousandths of a
/// degree, which is a metre, the speed in tenths of a knot, the course in degrees, the wind in tenths of a knot, the pressure in pascals.
/// Change this line for yours.
pub type Report = [i32; 7];
```

```rust
impl<K: Kept> Reporter<K> {
    /// `waiting` is what you kept when the box stopped, or `Waiting::default()`.
    pub fn new(sealer: Sealer<K>, mut waiting: Waiting) -> Self {
        // All its room at once: a memory that grows needs twice the room.
        waiting.gathered.reserve_exact(MOST_GATHERED.saturating_sub(waiting.gathered.len()));
        Self { waiting, started_at: sealer.next_number(), sealer }
    }

    /// Each time that you measure. The reports leave once they fill a message, or once a day.
    pub fn add(&mut self, report: Report) -> Result<(), NotSealed<K::Error>> {
        self.waiting.gathered.push(report);
        if self.content().len() + ADDED_BYTES > LARGEST_MESSAGE_BYTES {
            // This one is too much: the others leave, and it starts the next message.
            self.waiting.gathered.pop();
            self.close_message()?;
            self.waiting.gathered.push(report);
        }
        let first = self.waiting.gathered.first().map_or(0, |first| first[0]);
        // A clock that goes back says nothing of how long the first one has waited: they leave.
        let is_recent = (0..LONGEST_SILENCE_MINUTES).contains(&report[0].saturating_sub(first));
        if self.waiting.gathered.len() >= MOST_GATHERED || !is_recent {
            self.close_message()?;
        }
        Ok(())
    }

    /// Does not wait for a full message: when the anchor drags, or water comes in.
    pub fn close_message(&mut self) -> Result<(), NotSealed<K::Error>> {
        if self.waiting.gathered.is_empty() {
            return Ok(());
        }
        let message = self.sealer.seal(&self.content())?;
        self.waiting.gathered.clear();
        if self.waiting.messages.len() == MOST_WAITING {
            self.waiting.messages.pop_front();
        }
        self.waiting.messages.push_back(message);
        Ok(())
    }

    /// Each time that the modem sees a satellite. `send` says whether the message went; if not, it is still here next time.
    /// Gives how many messages are left.
    pub fn send(&mut self, mut send: impl FnMut(&[u8]) -> bool) -> usize {
        while let Some(message) = self.waiting.messages.front() {
            if !send(message) {
                break;
            }
            self.waiting.messages.pop_front();
        }
        self.waiting.messages.len()
    }

    /// What a cut of power would take now.
    pub fn waiting(&self) -> &Waiting {
        &self.waiting
    }

    /// What a thief finds in the box, beside what waits.
    pub fn memory(&self) -> &Saved {
        self.sealer.saved()
    }

    /// How many messages the box sealed before this one since it started, then the reports. A box that starts again leaves out some numbers, and
    /// this is how the office tells those that never were from those that are lost.
    fn content(&self) -> Vec<u8> {
        let since_start = self.sealer.next_number() - self.started_at;
        let mut content = Vec::from([u8::try_from(since_start).unwrap_or(u8::MAX)]);
        content.extend(pack(&self.waiting.gathered));
        content
    }
}
```

**2. On the ship**, with an ordinary computer, copy [aboard.rs](ship-report/aboard.rs), `device.rs`, [sealed.rs](shared/sealed.rs), [numbers.rs](shared/numbers.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in `src`, with these crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
```

At the top of the `main.rs` of the ship:

```rust,ignore
extern crate alloc;

mod aboard;
mod device;
mod held_file;
mod key_files;
mod numbers;
mod sealed;

use std::path::Path;

use aboard::Aboard;
```

`Aboard` starts from the key of the ship, that [device-keys](#give-each-device-its-key-and-take-it-back) made and that came by cable. What waits is in a file beside it before anything leaves. Then `add` every ten minutes, `send` when the modem sees a satellite, and `close_message` when the report must leave now, for water in the hold:

```rust,ignore
let mut aboard = Aboard::start(Path::new("box.key"))?;
aboard.add([10, 4_329_000, 537_000, 0, 214, 80, 101_300])?;
let left = aboard.send(|message| modem_sends(message))?;
```

`modem_sends(message)` is yours, and gives a `bool`: it gives the message to the modem, with `AT+SBDWB` on an Iridium 9602, and says whether it went. `left` is how many messages still wait.

On a board, [these steps](#put-one-on-your-board) make a `Reporter`, that has the same three calls.

**3. In the office**, copy [office.rs](ship-report/office.rs), `device.rs`, [sealed.rs](shared/sealed.rs), [numbers.rs](shared/numbers.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in `src`, with the same crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
```

At the top of the `main.rs` of the office:

```rust,ignore
extern crate alloc;

mod device;
mod held_file;
mod key_files;
mod numbers;
mod office;
mod sealed;

use std::path::Path;

use office::{Came, Messages, Voyage};
```

The satellite company sends you each message by mail or to your server, not always in order: `receive` takes it an hour late or a month late, and after your computer has started again too. It gives the number of the message, its reports, and whether it `is_late`:

```rust
/// Takes a message, however late, and after a restart too. One that somebody made or changed, or that came already, is refused.
pub fn receive(&mut self, message: &[u8]) -> Result<Came<'_>, Box<dyn Error>> {
    let number = number_of(message)?;
    let is_late = number < self.opener.next_number();
    let before = self.opener.saved().clone();
    let content = self.opener.open(message)?;
    let unpacked = unpack(&content).inspect_err(|_| {
        // The ship has another line `Report` than this office. Once they agree, this message opens.
        self.opener = Opener::at_home(before);
    })?;
    self.messages.insert(number, unpacked);
    Ok(Came { number, message: &self.messages[&number], is_late })
}
```

Write them in your database under this number, then call `keep`. `Voyage::beside` takes the key of this ship and the messages of your database, that is in the memory here. `message` is a `Vec<u8>`:

```rust,ignore
let mut database = Messages::new();
let mut voyage = Voyage::beside(Path::new("ships/ship-7.key"), database.clone())?;
let Came { number, message, .. } = voyage.receive(&message)?;
database.insert(number, message.clone()); // yours: a row for each report, with this number
voyage.keep()?;
```

`reports` gives them all in the order in which the ship made them, `missing` how many messages to ask the satellite company for. The whole week is in [main.rs](ship-report/main.rs), where the office starts again after each message.

### Good to know

- **Take the minute from the GPS**, or from the modem: an Iridium 9602 says the time with `AT-MSSTM`. A box that counts for itself begins at zero again when its battery is changed. No report takes the place of another even then, since each one is kept under the number of its message, and `clock_went_back` gives those where it happened.
- An alarm in the minute of the usual report is a second report: both are there.
- The satellite is out of sight? The message is still the first to leave. On a computer, a cut of power takes nothing, neither the messages nor the reports that gather. On a board, they are in the memory, and go with the power: `waiting()` gives them, for a flash or a memory card, and `Reporter::new` takes them back. The messages are sealed already; the reports that gather are not.
- **A day without a message is an alarm**: the box is dead, or it has lost the sky. Look at the minute of the last report, `reports().last()`. `LONGEST_SILENCE_MINUTES` in `device.rs` says how long a calm sea may be silent.
- Without a satellite for more than a week, the oldest messages go, and the office sees that they are missing. `MOST_WAITING` says how many the box keeps.
- After a cut of power, the box leaves out up to fifteen numbers, never to use one twice. `missing` tells them apart: `messages` left the box, and you can ask for them; `at_most_more` counts the numbers just before a start, that perhaps never were.
- The file `box.key.waiting` lost a bit? It goes aside, as `box.key.waiting.damaged`, and the box goes on: nobody repairs it at sea.
- Your instruments speak NMEA 0183? Their sentence `RMC` has the time, the position, the speed and the course: put them in `Report` as whole numbers. Nothing here reads it for you.
- Your modem takes another length? Change `LARGEST_MESSAGE_BYTES`.
- A buoy that drifts, a lorry in the desert, a pipeline: the same program, with another line `Report`, whose first number is the minute.

## Follow a wild animal, and answer to the rangers alone

![The collar of an ibex gives three weeks of its path to the ranger, and stays silent when a poacher calls.](gps-collar/cover.svg)

Twelve ibex wear a collar, in a valley where no telephone works. The collar writes a position every five minutes, and its battery must last two winters, so it never calls. Once or twice a month, a ranger walks up with a receiver, comes within some hundred metres, and has a minute or two before the animal is behind the ridge. A poacher has the same receiver. If the collar answered them too, it would kill the animal.

Three weeks of positions are 66 KB, and 8.6 KB here: they pass in one meeting. If the animal leaves too early, the next walk goes on from there. To anybody but a ranger, the collar stays silent.

**In thirty years**: still closed, as long as nobody finds the key of the collar. Who has it, and a quantum computer that breaks X25519, opens the walks that they recorded.

![A collar keeps weeks of positions, gives them to the ranger who walks near, and stays silent for a poacher.](gps-collar/drawing.svg)

### Try it

Three weeks, and two walks. On the first one, the ibex leaves before the end. Then a poacher tries:

```sh
gps-collar track.gpx
```

```text
first walk: 6612 bytes, 15 days
second walk: 3184 bytes, 21 days
5496 positions: 65952 bytes, 8612 in the collar, sealed
track.gpx: open it in your map

a poacher calls the collar: silence, changed on the way, or not from the other end
the ranger calls: the collar answers
an hour later, the poacher sends this call again: silence, this call is too old
an hour later, the poacher sends what the collar did not hear: silence, the meeting is over
they find a collar in the snow, and read its memory: it opens 0 of the 20 days
```

`track.gpx` is the way of the animal. Drop it in [gpx.studio](https://gpx.studio), QGIS or the map of your phone.

### In your project

**In one command:** [`cookbook add gps-collar`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. For the board, `cookbook take gps-collar --board nrf52840` makes a project of its own. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

The collar calls `add` for each position, and gives to `hear` what the rangers say. Their receiver says what `call` gives, then gives to `hear` what the collar answers, and the track comes out of `to_gpx`. [main.rs](gps-collar/main.rs) plays both ends on a computer: read it first.

**1. In the collar**, follow [these steps](#put-one-on-your-board), and copy [device.rs](gps-collar/device.rs), [sealed.rs](shared/sealed.rs), [session.rs](shared/session.rs) and [numbers.rs](shared/numbers.rs) in `src`. The pairing key gives two keys, and the collar erases it: one seals the days, the other speaks with the rangers.

```rust
impl<K: Kept> Collar<K> {
    /// The two keys come from the pairing key, that the collar does not keep: `start` seals the days, `for_sessions` speaks with the rangers.
    pub fn new(sealer: Sealer<K>, for_sessions: PairingKey) -> Self {
        let line = Answering::new(for_sessions, Direction::FromDevice);
        Self { days: Vec::new(), today: Vec::new(), shown: None, sealer, line, called_at: None }
    }

    /// Each time that the GPS finds the animal. Under trees or in a burrow it does not: nothing to add then.
    pub fn add(&mut self, fix: Fix) -> Result<(), NotSealed<K::Error>> {
        if self.today.last().is_some_and(|last| day_of(last) != day_of(&fix)) {
            let day = self.sealer.seal(&pack(&self.today))?;
            self.today.clear();
            if self.days.len() == MOST_DAYS {
                self.days.remove(0);
            }
            self.days.push(day);
        }
        self.today.push(fix);
        self.shown = None;
        Ok(())
    }

    /// Give it all that the radio hears, and the minute of now. What comes back is to send; without it, the collar must stay silent.
    pub fn hear(
        &mut self,
        message: &[u8],
        minute: i32,
        random: &Random,
    ) -> Result<Vec<u8>, Silent<K::Error>> {
        let is_now = |words: &[u8]| {
            let called_at = words.try_into().map(i32::from_be_bytes);
            called_at.is_ok_and(|called_at| called_at.abs_diff(minute) <= CALL_LASTS_MINUTES)
        };
        let is_over = |called_at: i32| called_at.abs_diff(minute) > MEETING_LASTS_MINUTES;
        if self.called_at.is_some_and(is_over) {
            self.line.hang_up();
        }
        let wanted = match self.line.open_if(message, random, is_now) {
            Ok(Received::Call { answer, .. }) => {
                self.called_at = Some(minute);
                return Ok(answer);
            }
            Ok(Received::Message { content, .. }) => content,
            Err(Refusal::Unwanted) => return Err(Silent::OldCall),
            Err(_) if self.called_at.is_some_and(is_over) => return Err(Silent::HungUp),
            Err(refusal) => return Err(Silent::Refused(refusal)),
        };
        let wanted = wanted.try_into().map(u32::from_be_bytes).map_err(|_| Silent::NothingMore)?;
        let day = self.day_from(wanted)?;
        self.line.seal(&day).map_err(|_| Silent::NothingMore)
    }

    /// What a poacher finds in a collar, beside the positions of today: the sealed days, and the two keys.
    pub fn memory(&self) -> (&[Vec<u8>], &Saved, &PairingKey) {
        (&self.days, self.sealer.saved(), self.line.pairing_key())
    }

    /// The first sealed day that has this number or a later one. Today comes last, as far as it went. The numbers go on after a cut of
    /// power, when the days begin again: the ranger still gets each new one.
    fn day_from(&mut self, wanted: u32) -> Result<Vec<u8>, Silent<K::Error>> {
        let is_wanted = |day: &&Vec<u8>| number_of(day).is_ok_and(|number| number >= wanted);
        if let Some(day) = self.days.iter().find(is_wanted) {
            return Ok(day.clone());
        }
        if self.shown.is_none() && !self.today.is_empty() {
            self.shown = Some(self.sealer.seal(&pack(&self.today)).map_err(Silent::NotSealed)?);
        }
        self.shown.as_ref().filter(is_wanted).cloned().ok_or(Silent::NothingMore)
    }
}
```

Call `add` each time that the GPS has a position, and `hear` for all that the radio hears, with the minute of a clock that goes on when the sky is hidden. It gives something to send, or a reason to stay silent. Count the minutes since 1970, on both sides: when the animal gets another collar one day, its way goes on.

**2. In the receiver**, a phone or a small computer, copy [receiver.rs](gps-collar/receiver.rs), [device.rs](gps-collar/device.rs) for the line `Fix`, [sealed.rs](shared/sealed.rs), [session.rs](shared/session.rs), [numbers.rs](shared/numbers.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in `src`, with these crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
cargo add curve25519-dalek@5.1 --features zeroize
cargo add hkdf@0.13 sha2@0.11
```

At the top of the `main.rs` of the receiver:

```rust,ignore
extern crate alloc;

mod device;
mod held_file;
mod key_files;
mod numbers;
mod receiver;
mod sealed;
mod session;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use device::MESSAGES_PER_KEY;
use key_files::read_key;
use receiver::{Known, Track};
use sealed::Direction;
use session::Random;
```

`track.known` is what you wrote after the last walk, and is not there before the first one:

```rust,ignore
let key = read_key(Path::new("collars/lynx-3.key"))?;
let start = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;
let for_sessions = key.for_sessions().ok_or("no key for the sessions")?;
let known = Known::read(Path::new("track.known"))?;
let mut track = Track::new(start, for_sessions, known).ok_or("no mark for this key")?;
```

Near the animal, `radio_exchange(bytes)` is yours, and gives a `Option<Vec<u8>>`: what the collar answers, or nothing when it is too far.

```rust,ignore
let mut random = [0; 32];
getrandom::fill(&mut random)?;
let random = Random::new(random).map_err(|_| "no random bytes")?;
let minute = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() / 60;
let mut to_say = track.call(minute.try_into()?, random).ok_or("the receiver cannot call")?;
while let Some(answer) = radio_exchange(to_say) {
    to_say = track.hear(&answer)?;
}
track.known().write(Path::new("track.known"))?;
std::fs::write("track.gpx", track.to_gpx())?;
```

`hear` says what to ask next. A day that was cut comes again, whole, on the next walk:

```rust
/// Takes what the collar said, and gives what to send next: the number of the first day that did not come yet.
pub fn hear(&mut self, message: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    if let Heard::Message(sealed) = self.line.open(message)? {
        let (number, fixes) = self.open(&sealed)?;
        self.known.fixes.extend(fixes);
        self.known.wanted = number.saturating_add(1);
    }
    let wanted = self.known.wanted.to_be_bytes();
    Ok(self.line.seal(&wanted).map_err(|_| "the collar did not answer")?)
}
```

With what is in `track.known`, the collar gives what is new on the next walk, and nothing twice. The file says which collar it is about: from a new one, the receiver asks for everything. `write` leaves it whole, whatever happens: a battery that dies in the middle, or a disk that is full, leaves the file of the walk before. A file that the disk has changed is told, `track.known: this file was changed on the disk`, and nothing is written over it: put a copy back, or remove it, and the collar gives again its last three months. `track.gpx` is made from it each time. The rest is in [main.rs](gps-collar/main.rs).

### Good to know

- **Why a call says the time.** A poacher records the call of a ranger, and sends it again the next day, to hear whether an animal answers. The collar knows the time from its GPS, and a call is good for two minutes. Near the animal, and silence? Look at the clock of the receiver first.
- **Why the collar hangs up.** The poacher may drown in noise what the ranger asks, keep it, and let it go once the ranger is gone. Ten minutes after a call the collar answers nothing any more. The ranger who is still there calls again.
- A collar that is found in the snow holds sealed days, and no key that opens them. The positions of the present day are in its memory while it has power.
- A day without a position, in a burrow or under thick trees, takes no room. On the map the line stops there, and begins again where the positions do: nobody saw which way the animal went. It stops after fifteen minutes without a position: a collar that takes one every half hour needs a larger `LONGEST_STEP_MINUTES`, in [receiver.rs](gps-collar/receiver.rs).
- The collar keeps three months, 40 KB: when nobody comes for longer, the oldest day goes. Put the days in flash when you want years.
- The days are in the memory of the collar: a cut of power loses those that no ranger took. It goes on with new ones, and the receiver gets them as before.

## Keep five months of glucose in 32 KB

![A small reader keeps five months of glucose where plain numbers fill it in eight weeks, so the doctor sees them all.](glucose-meter/cover.svg)

A person with diabetes wears a sensor on the arm, that measures the glucose every five minutes. The small reader in their pocket shows it, and keeps it for the doctor, whom they see every three months, and sometimes they miss the day. The memory of the reader is an EEPROM of 32 KB, the size of a grain of rice. Written as they are, the measures fill it in eight weeks. And a reader gets lost, on a train, with a name on it.

Here a day takes 196 bytes, sealed, and five months fit. Each day is written on its own, so a flat battery costs one day at most. The screen shows the last two weeks, and only the doctor opens those before.

**In thirty years**: still closed, as long as the key stays yours. No public key goes over the air; as far as is known, a quantum computer would only try faster, and still need far too many tries to open a seal of ChaCha20-Poly1305 without its 32 bytes. It does not prove who measured, since both ends have the key: sign what the doctor reads, with [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites).

![Five months of glucose fit in the 32 KB of a small reader; the screen shows two weeks, and the doctor sees them all.](glucose-meter/drawing.svg)

### Try it

A reader worn for a year, and what the doctor sees in it:

```sh
glucose-meter wear reader.key 365 reader.bin
glucose-meter read reader.key reader.bin
```

```text
365 days: 210240 bytes of measures, in a memory of 32768
the screen shows the last 14
days 199 to 365: 167 days
17 days from day 199: average 126 mg/dL; below 70: 0.0 %, in target: 97.9 %, above 180: 2.1 %
30 days from day 216: average 125 mg/dL; below 70: 0.0 %, in target: 98.3 %, above 180: 1.7 %
30 days from day 246: average 125 mg/dL; below 70: 0.0 %, in target: 98.5 %, above 180: 1.5 %
30 days from day 276: average 126 mg/dL; below 70: 0.0 %, in target: 98.0 %, above 180: 2.0 %
30 days from day 306: average 125 mg/dL; below 70: 0.0 %, in target: 98.4 %, above 180: 1.6 %
30 days from day 336: average 125 mg/dL; below 70: 0.0 %, in target: 98.2 %, above 180: 1.8 %
```

A few minutes too low in a month are told as "less than 0.1 %", and never as none. When days are missing in the middle, a line says which ones: `missing: 212, 230 to 232`. A last day that does not open is told too. A flat battery set the clock of the reader back, and it counts from day 1 again? The days of before and those of after are told apart, and no average mixes them. No program writes over a file that is there: to wear it a second time, remove `reader.key` and `reader.bin` first. The chip was read as one of 64 KB, and gives its 32 KB twice? Each day counts once.

### In your project

**In one command:** [`cookbook add glucose-meter`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. For the board, `cookbook take glucose-meter --board nrf52840` makes a project of its own. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

The reader gathers the measures of the day, calls `add` with all of them at midnight, and `last_days` for its screen. At the doctor's, `read` opens a copy of its memory. [main.rs](glucose-meter/main.rs) plays both ends on a computer: read it first.

**1. In the reader**, follow [these steps](#put-one-on-your-board), with both halves of the crate, since the reader opens its days too:

```sh
cargo add bitcoin2050-zstd --no-default-features --features compress,decompress
```

Copy [device.rs](glucose-meter/device.rs), [sealed.rs](shared/sealed.rs) and [numbers.rs](shared/numbers.rs) in `src`. At midnight, the day goes in the memory, after the one before, and the key of the day that leaves the screen is wiped:

```rust
impl<K: Kept> Diary<K> {
    /// When the reader starts, from what its memory holds. `shown` is what `shown_kept` wrote last, or what the pairing gave.
    pub fn new(memory: &[u8], sealer: Sealer<K>, shown: Saved, shown_kept: K) -> Self {
        let mut shown = Archive::new(shown);
        let mut found: Vec<(u32, usize)> =
            days(memory, &mut shown).map(|found| (found.seal_number, found.end)).collect();
        found.sort_unstable();
        let next_place = found.last().map_or(0, |(_, end)| *end);
        let shown_numbers = found.into_iter().map(|(number, _)| number).collect();
        Self { sealer, shown, shown_numbers, shown_kept, next_place }
    }

    /// At midnight. `write` puts one byte in one place of the memory.
    pub fn add(
        &mut self,
        day: &Day,
        mut write: impl FnMut(usize, u8),
    ) -> Result<(), NotWritten<K::Error>> {
        let packed = pack(day).ok_or(NotWritten::TooLong)?;
        let number = self.sealer.next_number();
        let sealed = self.sealer.seal(&packed).map_err(NotWritten::NotSealed)?;
        let [low, high] = (sealed.len() as u16).to_le_bytes();
        for byte in [DAY_STARTS, low, high].into_iter().chain(sealed) {
            write(self.next_place, byte);
            self.next_place = (self.next_place + 1) % MEMORY_BYTES;
        }
        self.shown_numbers.push_back(number);
        let too_many = self.shown_numbers.len().saturating_sub(SHOWN_DAYS);
        self.shown_numbers.drain(..too_many);
        self.forget_the_oldest().map_err(NotWritten::NotSealed)
    }

    /// Wipes the key of the day that leaves the screen.
    fn forget_the_oldest(&mut self) -> Result<(), NotSealed<K::Error>> {
        let oldest = self.shown_numbers.front().copied().unwrap_or(0);
        self.shown.forget_before(oldest).ok_or(NotSealed::KeyWornOut)?;
        self.shown_kept.write(self.shown.saved()).map_err(NotSealed::Kept)
    }

    /// For the screen: the last days, from the oldest. Draw each one as it comes: a small chip has no room for two weeks at once.
    pub fn last_days<'all>(
        &'all mut self,
        memory: &'all [u8],
    ) -> impl Iterator<Item = Day> + use<'all, K> {
        let found = days(memory, &mut self.shown);
        let mut places: Vec<(u32, usize)> =
            found.map(|found| (found.seal_number, found.start)).collect();
        places.sort_unstable();
        places.into_iter().filter_map(|(_, start)| Some(open(memory, start, &mut self.shown)?.day))
    }
}
```

When the reader starts, `Diary::new` takes what the memory holds, and the two keys that two sectors of the flash of the chip keep, that of the next day and that of the oldest day on the screen. Then, at midnight, `add` for the whole day: its closure writes one byte in the EEPROM. `Reader`, in [main.rs](glucose-meter/main.rs), does it on a computer.

**2. On the computer of the doctor**, copy [doctor.rs](glucose-meter/doctor.rs), [device.rs](glucose-meter/device.rs), [sealed.rs](shared/sealed.rs), [numbers.rs](shared/numbers.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in `src`, with these crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
```

At the top of the `main.rs` of the doctor:

```rust,ignore
extern crate alloc;

mod device;
mod doctor;
mod held_file;
mod key_files;
mod numbers;
mod sealed;

use std::path::Path;

use device::MESSAGES_PER_KEY;
use doctor::{missing, read, stretches, summary};
use key_files::read_key;
use sealed::Direction;
```

The patient gives a copy of the memory of the reader, and the pairing key:

```rust,ignore
let memory = std::fs::read("reader.bin")?;
let key = read_key(Path::new("reader.key"))?;
let first = key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?;
let days = read(&memory, first);
let summary = summary(&days).ok_or("no day in this memory")?;
for hole in stretches(&days).flat_map(missing) {
    println!("missing: days {} to {}", hole.start(), hole.end());
}
println!("in the target: {} %", summary.percent(summary.in_target));
```

`read` takes a copy of the memory and the pairing key, that the patient gives, and gives the days in order. `summary` counts the time spent below, in and above the target. The rest is in [main.rs](glucose-meter/main.rs).

### Good to know

- The memory is a ring: a new day takes the place of the oldest ones. How many fit depends on the person: a glucose that jumps more takes more room.
- A day holds up to 2 KB in the memory, and 16 once opened: a measure every twenty seconds fits, or three sensors every minute. `add` refuses a longer one, that the reader would not find again. With more measures, fewer days fit, and packing takes more: a measure each minute fits in the heap of the example for the nRF52840, and one every twenty seconds takes 168 KB of it. Then change `HEAP_BYTES`.
- `last_days` gives the days of the screen one after the other: draw each one before you take the next, and two weeks need no more memory than a day.
- When the sensor said nothing, the measure is 0: a hole is shown as a hole, and does not count in the average.
- Who finds the reader, and gets past its flash, reads two weeks. `SHOWN_DAYS` says how many: one, if the screen shows one.
- This code is an example, and no certified medical device: [what is left to do](#for-a-medical-device).

## Read an electricity meter over a line that is cut

![The meters of a village send a month of electricity in less than half the room, and a false month is refused.](smart-meter/cover.svg)

You run the solar panels and the batteries of a village far from the network: four hundred houses, a meter in each, one satellite modem for all, billed by the kilobyte. To plan the batteries you need the consumption of each quarter of an hour, so 5.8 KB a month for each house: 2.3 MB to pay for. The line is cut every few minutes. A burglar on the same line would like to know who is away, and a customer would like to pay less.

Here a month of a house takes 2.3 KB, sealed: 0.9 MB for the village. When the line is cut, the report goes on where it was. And before a bill is made, the meter, then the server, verify that the quarters add up to what the counter shows.

**In thirty years**: still closed, as long as the key stays yours. No public key goes over the air; as far as is known, a quantum computer would only try faster, and still need far too many tries to open a seal of ChaCha20-Poly1305 without its 32 bytes. It proves nothing against you: the company has the key too, and could have written this month itself.

![A month of electricity goes in sealed pieces over a line that is cut, and must add up before a bill is made.](smart-meter/drawing.svg)

### Try it

The month of one house, over a line that loses pieces, with a neighbour who has a modem:

```sh
smart-meter
```

```text
2880 quarters of an hour, 2 bytes each: 5760 bytes
sent: 2312 bytes in 5 pieces, sealed
and 3 of them again, that the line had lost
month 12: 303.925 kWh, and the quarters add up to it
at night: 24.200 kWh

a neighbour listens to the line: refused, changed on the way, or not from the other end
they send December again in January: refused, it came already
again, after the server has started again: refused, it came already
they send a month of 1 Wh: refused, changed on the way, or not from the other end
they answer in the place of the server: refused, changed on the way, or not from the other end
they open the meter, and read its keys: they open 0 of the 8 pieces
```

### In your project

**In one command:** [`cookbook add smart-meter`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. For the board, `cookbook take smart-meter --board nrf52840` makes a project of its own. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

The meter calls `close_month` on the first of the month, then `send` every hour until it gives `true`. The company gives each piece to `receive_in_database`, and sends back what this gives. [main.rs](smart-meter/main.rs) plays both ends on a computer: read it first.

**1. In the meter**, follow [these steps](#put-one-on-your-board), and copy [device.rs](smart-meter/device.rs), [sealed.rs](shared/sealed.rs) and [numbers.rs](shared/numbers.rs) in `src`. The pairing key serves once, on the day of the cable. After that, the `Sealer` starts from [what the flash kept](#5-what-the-flash-keeps): begun again from the pairing key, it would count from zero, and the server would refuse the month.

```rust
impl<K: Kept> Meter<K> {
    pub fn new(sealer: Sealer<K>) -> Self {
        Self { sealer, waiting: VecDeque::new(), received: 0, tries: 0 }
    }

    /// On the first of the month: its number, what the meter showed when the last one began and when it ended, in watt-hours, then what each
    /// quarter of an hour consumed. A month whose quarters do not add up to that does not leave, and the error says it.
    pub fn close_month(
        &mut self,
        month: u16,
        first_index: i64,
        last_index: i64,
        quarters: &[i32],
    ) -> Result<(), NotClosed> {
        let numbers = quarters.iter().copied().map(i64::from);
        let content = numbers::large_to_bytes([first_index, last_index].into_iter().chain(numbers));
        if content.len() > MOST_REPORT_BYTES {
            return Err(NotClosed::TooLong);
        }
        consumed(first_index, last_index, quarters.iter().copied())
            .map_err(NotClosed::DoesNotAddUp)?;
        let level = CompressionLevel::new(LEVEL).unwrap_or(CompressionLevel::DEFAULT);
        // The seal covers everything: no need for a second checksum.
        let options = EncoderOptions::new(level).with_checksum(ChecksumOption::Omitted);
        let bytes = compress(&content, &options).split_off(MAGIC_BYTES);
        // Noise gets longer by some bytes, and the length of what leaves is on two of them.
        if bytes.len() > MOST_REPORT_BYTES {
            return Err(NotClosed::TooLong);
        }
        if self.waiting.len() == MOST_WAITING {
            self.waiting.pop_front();
            (self.received, self.tries) = (0, 0);
        }
        self.waiting.push_back(Report { month, bytes });
        Ok(())
    }

    /// Once the month is closed, then every hour until it gives `true`: the server has everything. `exchange` gives a piece to the modem, and
    /// gives back what came after it. The line may be cut anywhere: the report goes on where it was.
    pub fn send(
        &mut self,
        mut exchange: impl FnMut(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<bool, NotSealed<K::Error>> {
        let mut silences = 0;
        while let Some(message) = self.next_message()? {
            let answer = exchange(&message);
            if answer.is_some_and(|answer| self.hear(&answer).is_ok()) {
                silences = 0;
                continue;
            }
            silences += 1;
            if silences == MOST_SILENCES {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The next piece, or the same one when no answer came. None when the server has everything.
    pub fn next_message(&mut self) -> Result<Option<Vec<u8>>, NotSealed<K::Error>> {
        let Some(Report { month, bytes }) = self.waiting.front() else {
            return Ok(None);
        };
        self.tries += 1;
        let may_leave_again = (2..=TRIES_OF_A_MESSAGE).contains(&self.tries);
        if let Some(message) = self.sealer.unanswered().filter(|_| may_leave_again) {
            return Ok(Some(message.to_vec()));
        }
        self.tries = 1;
        let mut piece = Vec::with_capacity(LARGEST_PIECE_BYTES);
        for number in [*month, bytes.len() as u16, self.received as u16] {
            piece.extend(number.to_be_bytes());
        }
        let left = bytes.iter().skip(self.received);
        piece.extend(left.take(LARGEST_PIECE_BYTES - ADDED_BYTES - HEADER_BYTES));
        self.sealer.ask(&piece).map(Some)
    }

    /// The answer of the server says how many bytes it has: the meter goes on from there.
    pub fn hear(&mut self, answer: &[u8]) -> Result<(), Refusal> {
        let received = self.sealer.open_salted_answer(answer)?;
        let received = received.as_slice().try_into().map_err(|_| Refusal::TooShort)?;
        self.received = usize::from(u16::from_be_bytes(received));
        self.tries = 0;
        if self.waiting.front().is_some_and(|report| report.bytes.len() <= self.received) {
            self.waiting.pop_front();
            self.received = 0;
        }
        Ok(())
    }

    /// The months that the server does not have yet. They are in the memory alone: keep their quarters in your flash, and after a cut of power close
    /// these months again.
    pub fn waiting(&self) -> impl Iterator<Item = u16> + '_ {
        self.waiting.iter().map(|report| report.month)
    }

    /// What a thief finds in the meter, beside the months that wait.
    pub fn memory(&self) -> &Saved {
        self.sealer.saved()
    }
}
```

**Send it piece by piece.** On the first of the month, `close_month`, then `send` every hour until it gives `true`. `close_month` refuses a month that would make no bill, while the quarters are still in the meter: "the quarters add up to 90 Wh, and the meter says 100". A power failure may have cut one of them short: count what is missing in the quarter when the power came back, and close the month again. The answer of the server says how many bytes it has, and the meter gives what follows. No answer? It says the same message again, twice, then the same piece in a new message, since the server may have lost the answer that it had ready. An answer to the first one that comes after that is refused, and the piece is paid again. After five in all the modem sleeps until the next hour:

```rust,ignore
let has_everything = meter.send(|message| modem_exchanges(message))?;
```

`modem_exchanges` is yours: it gives the message to the modem, and gives back what came after it, or `None`.

**2. At the company**, copy [server.rs](smart-meter/server.rs), [device.rs](smart-meter/device.rs), [sealed.rs](shared/sealed.rs), [numbers.rs](shared/numbers.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in `src`, with these crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
```

At the top of the `main.rs` of the company:

```rust,ignore
extern crate alloc;

mod device;
mod held_file;
mod key_files;
mod numbers;
mod sealed;
mod server;

use std::collections::BTreeMap;
use std::path::Path;

use server::{Month, Receiving, Report};
```

`Receiving::beside` starts from the key of a meter, that [device-keys](#give-each-device-its-key-and-take-it-back) makes, and from the last report of your database, or `Report::default()`. Give each piece to `receive_in_database`, with what writes in your tables, and send its answer back at once. Here the tables are in the memory:

```rust
/// What the company keeps of one meter: in the memory here, and in your tables with you.
#[derive(Default)]
struct Database {
    /// By the number of their month, each as far as it came. One that does not open stays here, for who looks into it.
    reports: BTreeMap<u16, Vec<u8>>,
    months: BTreeMap<u16, Month>,
}

impl Database {
    fn write(&mut self, report: &Report) {
        self.reports.insert(report.month, report.to_bytes());
        if let Ok(month) = report.open() {
            self.months.insert(month.number, month);
        }
    }

    /// For `Receiving::beside`, when your server starts.
    fn last_report(&self) -> Report {
        let last = self.reports.values().next_back();
        last.and_then(|bytes| Report::from_bytes(bytes)).unwrap_or_default()
    }
}
```

`message` is a `Vec<u8>`, one piece of the meter:

```rust,ignore
let mut database = Database::default();
let mut meter = Receiving::beside(Path::new("meters/12-oak-street.key"), database.last_report())?;
let answer = meter.receive_in_database(&message, |report| {
    database.write(report);
    Ok(())
})?;
```

`report.to_bytes()` fits in one field, and `report.open()` gives the month once every byte is there and the quarters add up. This is what `receive_in_database` does: your tables, then the file beside the key, then the answer. Wherever the power goes, the meter still has what your tables lack:

```rust
/// Takes a piece, and gives the answer to send back at once: how many bytes are here. `write` puts the report in your database before that, as far as it
/// came, and the month once it is whole. When it gives an error, a disk that is full for example, there is no answer, and the meter says this
/// piece again. A piece that a stranger made or changed gets none either.
pub fn receive_in_database(
    &mut self,
    message: &[u8],
    write: impl FnOnce(&Report) -> Result<(), Box<dyn Error>>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    // The meter did not hear the answer. A server that has lost its report does not say that it is here.
    let has_a_report = self.report.length > 0;
    if let Some(answer) = self.opener.answer_again(message).filter(|_| has_a_report) {
        return Ok(answer.to_vec());
    }
    let before = self.opener.saved().clone();
    let piece = self.opener.open(message)?;
    let report = self.report_with(&piece)?;
    if let Err(error) = write(&report) {
        self.opener = Opener::at_home(before); // it opens again when it comes again
        return Err(error);
    }
    self.report = report;
    // The day when the disk of the server is put back as it was, this piece comes again, and the count is another one.
    let mut salt = [0; SALT_BYTES];
    getrandom::fill(&mut salt)?;
    let received = u16::try_from(self.report.bytes.len())?.to_be_bytes();
    // The report is in your database. This now writes in `kept` that the piece came, before it gives the answer.
    Ok(self.opener.answer_salted(salt, &received, &mut self.kept)?)
}
```

The whole month is in [main.rs](smart-meter/main.rs).

### Good to know

- **Four hundred meters**: open the line of a meter when it speaks, with `Receiving::beside`, and let it go after its answer. Each line that stays open holds a file, its lock, and a program has 256 of them on a Mac and 1,024 on Linux, unless `ulimit -n` says more.
- **A counter that comes back to zero** after 99,999 keeps its month: the last index is then below the first one, and `consumed` says the truth. It works for any number of digits, and for a counter of 32 bits. The indexes have 64 bits, so the feeder of a town fits too.
- The modem is billed both ways: the answers of the server take 25 bytes each, 125 for this month, and a piece that is lost is paid again.
- The disk of the server dies, and you put back the copy of last night? Put back `~/.local/state` of the account that runs the server too, or its lines are refused as [old copies](#give-each-device-its-key-and-take-it-back), and the error says which file to remove. A piece may come again, and this time the server has less of the report. The answer starts with seven random bytes for that day: a neighbour who recorded both cannot make a third one that says "I have everything". For the month that comes, the meter goes on from what the server has. A month that ended since that copy is not in the meter any more: the next one shows it, since its first index is not the last one that you have. Close it again in the meter if its flash still has the quarters, and copy the database each time that a month ends.
- The line is dead for a season? The meter keeps the last three months, and gives them one after the other once it is back. They wait in its memory, that a cut of power empties. So keep the quarters of a month in the flash of the meter as long as `waiting` names it, and after a cut close these months again: one that comes twice counts once.
- The month of an empty house is shorter, and the length is seen on the line. Fill the report up to 3 KB with zeros when this is too much.
- Number the months from the first one, and not from 1 to 12: in your database, December of next year would take the place of this one.
- Water, gas, heat, an electric car: any meter that counts up works the same way.
- Read the clock of the meter in universal time. Otherwise the night when the hour changes has 92 or 100 quarters.
- **A bill that the customer can check** needs a signature of the meter, that the company cannot make: a [short one](../shrincs/README.md#make-short-signatures) a month, over the two indexes and the SHA-256 of the quarters, with the public key printed on the meter. One key makes 256 of them, for twenty-one years.
- What a house consumes tells when its people sleep. Do not keep it longer than you need.

## Send the reports of a rescue team

![A rescue team sends its whole report in one sealed radio message, and nobody hears the joker who says that it is over.](rescue-messages/cover.svg)

An avalanche above the last village, and no telephone network. Four teams have small LoRa radios that pass messages from one to the next, across the mountain. A message holds 237 bytes, and takes a second or two on the air, while everybody else waits. "Two people found, one with a broken leg", with all that the doctor asks, is 538 bytes: three messages, and if the second one is lost, what is left makes no sense. Journalists listen too, before the family knows. And "everyone home, search is over" must not come from a joker.

Here this report is one message of 156 bytes, sealed. The rescuers write plain words, as they always do.

**How it works.** Every radio holds the same small text, [words.txt](rescue-messages/words.txt): the words and the sentences that rescuers use. A report says mostly the same things in the same words, and only what is new goes on the air. At the car park, before they leave, the computer of the post gives each radio new keys by cable: one to speak, and those of the others to listen.

**In thirty years**: still closed, as long as the key stays yours. No public key goes over the air; as far as is known, a quantum computer would only try faster, and still need far too many tries to open a seal of ChaCha20-Poly1305 without its 32 bytes.

![A report in plain words takes one sealed radio message instead of three, because all the radios hold the same words.](rescue-messages/drawing.svg)

### Try it

One morning in the mountains. One message out of five is lost, so each is said twice, and comes by two ways. A stranger has the same radio, and finds one that a rescuer lost in the snow:

```sh
rescue-messages
```

```text
team 2: 193 bytes of text, 89 on the air, sealed
team 4: 125 bytes of text, 63 on the air, sealed
team 2: 538 bytes of text, 156 on the air, sealed
team 2: 230 bytes of text, 81 on the air, sealed
team 1: 340 bytes of text, 160 on the air, sealed
5 reports: 8 messages as they are, 5 packed and sealed
copies lost: 4, copies that came: 16, and each report was read once
messages that the post did not hear: 0

team 3: 374 bytes of text, 2 messages
team 3, a report lacks a part: …0 %, lamps full. Below the serac somebody answe[…]
team 3 says it in other words: Third person found, at the foot of the ridge. Send the doctor.
reports that lack a part: 0

a stranger listened all morning, and read 0 of the 5 messages
they say "everyone home" for the post: nothing is shown, changed on the way, or not from the other end
they send a true report again: nothing is shown
they find the radio of team 4: with its keys, they read 0 of these messages
they speak in its place: shown, "Team 4: all well."
the others forget this radio: nothing is shown, nobody of this mission
```

And with a report of yours:

```sh
rescue-messages small-devices/rescue-messages/words.txt "Person 1: man, conscious, fracture of the left arm, can walk."
```

```text
61 bytes of text, messages: 1, 60 bytes
```

### In your project

**In one command:** [`cookbook add rescue-messages`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. For the board, `cookbook take rescue-messages --board nrf52840` makes a project of its own. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

A radio says the packets that `say` gives for a report. The command post gives each one to `receive`, which gives the report once it is whole. [main.rs](rescue-messages/main.rs) plays both ends on a computer: read it first.

**1. Write your words.** Take the reports of the last months, and put in `words.txt` what comes back in them, one or two kilobytes. What you say most goes at the end. Every radio must have the same file.

**2. In each radio**, follow [these steps](#put-one-on-your-board), with both halves of the crate, since a radio speaks and listens:

```sh
cargo add bitcoin2050-zstd --no-default-features --features compress,decompress
```

Copy `words.txt`, [device.rs](rescue-messages/device.rs), [listener.rs](rescue-messages/listener.rs) and [sealed.rs](shared/sealed.rs) in `src`. To speak:

```rust
/// One message most of the time, more for a long report. Send them twice when you can: they are read once.
pub fn say(&mut self, report: &str) -> Result<Vec<Vec<u8>>, NotSaid<K::Error>> {
    let parts = self.parts(report);
    if parts.len() > MOST_PARTS {
        return Err(NotSaid::TooLong);
    }
    let count = parts.len() as u8;
    let mut messages = Vec::new();
    for (part, packed) in (0..count).zip(parts) {
        let mut content = Vec::from([part, count]);
        content.extend(packed);
        let mut message = Vec::from([self.who]);
        message.extend(self.sealer.seal(&content).map_err(NotSaid::NotSealed)?);
        messages.push(message);
    }
    Ok(messages)
}
```

**3. To listen**, in the radios and at the command post, which is the same `listener.rs` on a computer. There, copy `words.txt`, [listener.rs](rescue-messages/listener.rs), [device.rs](rescue-messages/device.rs), [sealed.rs](shared/sealed.rs), [key_files.rs](shared/key_files.rs) and [held_file.rs](../zstd/shared/held_file.rs) in `src`, with these crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
```

At the top of the `main.rs` of the command post:

```rust,ignore
extern crate alloc;

mod device;
mod held_file;
mod key_files;
mod listener;
mod sealed;

use std::path::Path;

use device::MESSAGES_PER_KEY;
use key_files::read_key;
use listener::Listener;
use sealed::Direction;
```

Tell it who is in the team, with `add`, then give `receive` all that comes. `message` is a `Vec<u8>`:

```rust,ignore
let mut post = Listener::at_home(include_str!("words.txt"));
for who in 1..=4 {
    let key = read_key(Path::new(&format!("radios/team-{who}.key")))?;
    post.add(who, key.start(Direction::FromDevice, MESSAGES_PER_KEY).ok_or("no first key")?);
}
match post.receive(&message) {
    Ok(Some(heard)) => println!("team {}: {}", heard.who, heard.report),
    Ok(None) => {} // the other parts of this report come behind
    Err(refusal) => eprintln!("{refusal:?}"), // a stranger, or a copy of a message that came already
}
```

A radio starts with `Listener::new`, and a computer with `Listener::at_home`, that takes a message however late it is.

```rust
/// Gives a report once all its parts are here. In a mesh the same message comes by several ways: it is read once.
pub fn receive(&mut self, message: &[u8]) -> Result<Option<Heard>, NotShown> {
    let (who, sealed) = message.split_first().ok_or(NotShown::Unknown)?;
    let radio = self.team.get_mut(who).ok_or(NotShown::Unknown)?;
    let content = match radio.opener.open(sealed) {
        Ok(content) => content,
        Err(Refusal::AlreadySeen) => return Ok(None),
        Err(refusal) => return Err(NotShown::Refused(refusal)),
    };
    let number = number_of(sealed).map_err(NotShown::Refused)?;
    let Some((header, packed)) = content.split_first_chunk::<HEADER_BYTES>() else {
        return Ok(None);
    };
    let [part, count] = *header;
    let mut text = Vec::new();
    self.decoder
        .decompress_into(&[&MAGIC, packed].concat(), Some(&self.words), &mut text)
        .map_err(NotShown::OtherWords)?;

    let first = number.saturating_sub(u32::from(part));
    let mut parts = radio.waiting.remove(&first).unwrap_or_default();
    parts.count = count;
    parts.texts.insert(part, text);
    if parts.texts.len() < usize::from(count) {
        radio.waiting.insert(first, parts);
        if radio.waiting.len() > MOST_INCOMPLETE {
            radio.waiting.pop_first();
        }
        return Ok(None);
    }
    // They said it again: the first time, that lacked a part, is not waited for any more.
    radio.waiting.retain(|_, other| !other.are_in(&parts));
    let is_late = radio.opener.next_number() > first.saturating_add(count.into());
    Ok(Some(Heard { who: *who, report: parts.text(), is_late }))
}
```

**4. When a radio is lost**, each of the others calls `forget` with its number. Give it a button.

The whole morning is in [main.rs](rescue-messages/main.rs).

### Good to know

- Make new keys for each mission, with [device-keys](#give-each-device-its-key-and-take-it-back): the radio that was lost last month is worth nothing today.
- Who finds a radio during the mission listens to what comes next, until the team has new keys. What was said before stays shut.
- A report too long for one message goes in several, and is shown when all are there. `incomplete` gives those that lack a part, with what came of them: ask to say them again. Said again, a report is shown once, and nothing is missing any more. Said in other words, `set_aside` takes the first one away.
- A radio that was behind a ridge for a day hears the next message, and `unheard` says how many it missed: ask whether they counted. A new battery leaves out up to fifteen numbers, that nobody said.
- Say the hour in each report, as rescuers do. Somebody may drown a true one in noise, keep it, and let it go an hour later. When newer ones came in between, the report is shown with `is_late`.
- At the post, write each message that comes in a file, before anything else. After a restart, `add` the first keys, then give `receive` the whole file again: it finds everything, and what still lacks a part.
- A radio with another `words.txt` refuses the messages. It never shows a report that nobody wrote.

## Put one on your board

These steps are the same for the ten. Each recipe then says what it adds.

### 1. See if it fits

Packing takes memory. Here is the most that each program takes of an nRF52840, in KB, built with Rust 1.100.1, on its worst day: a station whose gateway is out from morning to night, a device that receives a program that is all new, a ship without a satellite for weeks, then at the quay, a reader that measures each minute, a collar that nobody visited for three months:

| Recipe | Heap | Stack | Flash | | Recipe | Heap | Stack | Flash |
| --- | ---: | ---: | ---: | --- | --- | ---: | ---: | ---: |
| ship-report | 55 | 24 | 344 | | flight-recorder | 86 | 24 | 346 |
| firmware-update | 64 | 26 | 130 | | rescue-messages | 88 | 43 | 459 |
| glucose-meter | 67 | 23 | 417 | | gps-collar | 88 | 27 | 365 |
| drone-telemetry | 74 | 46 | 392 | | smart-meter | 94 | 23 | 345 |
| field-station | 76 | 23 | 344 | | heart-patch | 94 | 24 | 347 |

Give 8 KB more to the stack than the table says. The two that hold a dictionary, the drone and the rescue radio, take twice the stack of the others. On the two other chips of these pages, the heap is the same, and the rest is a little more:

| Chip | Recipe | Stack | Flash |
| --- | --- | ---: | ---: |
| ESP32-C3 | field-station | 25 | 556 |
| ESP32-C3 | drone-telemetry | 52 | 616 |
| ESP32-C3 | firmware-update | 25 | 253 |
| RP2040 | field-station | 23 | 397 |
| RP2040 | drone-telemetry | 53 | 450 |

These boards have the room: ESP32 (520 KB of memory), ESP32-C3 (400), RP2040, which is the Raspberry Pi Pico (264), nRF52840 (256), STM32F405 (192, of which 64 are apart: put the stack there). An Arduino Uno has 2 KB: there, [the gateway packs](#your-firmware-is-in-c-or-for-arduino).

### 2. Install the tools, on your computer

Rust, from [rustup.rs](https://rustup.rs), 1.100 or later for an ESP32, then what it needs to write for your chip, and what loads the program on the board:

| Your chip | The target | The loader |
| --- | --- | --- |
| nRF52840, STM32F4, most Cortex-M4 | `thumbv7em-none-eabihf` | `probe-rs-tools` |
| RP2040 | `thumbv6m-none-eabi` | `probe-rs-tools` |
| ESP32-C3 | `riscv32imc-unknown-none-elf` | `espflash` |
| ESP32-C6 | `riscv32imac-unknown-none-elf` | `espflash` |

```sh
rustup target add thumbv7em-none-eabihf
cargo install probe-rs-tools --locked
```

`probe-rs` loads the program through the debug connector of the board, `espflash` through its USB connector. The first ESP32 and the ESP32-S3 need the compiler of Espressif: `cargo install espup --locked`, then `espup install`.

### 3. Load the example

The book has a whole project for three chips: [boards/nrf52840](boards/nrf52840), [boards/esp32c3](boards/esp32c3) and [boards/rp2040](boards/rp2040). Plug the board, and:

```sh
cd small-devices/boards/nrf52840
cargo run --release --bin field-station
```

Now the board waits at the end of its serial port. Your computer plays its sensors, its radio and the server, over two days, and a second station on the computer verifies that the board says the same, to the last byte. In another terminal, with the name that your system gives to this port:

```sh
field-station board /dev/ttyACM0
```

It ends with these lines:

```text
2880 readings went through the board
76 messages, 220 bytes each, sealed
a station on the computer says the same, to the last byte
holes on the server: 0
```

The others do the same: `drone-telemetry board`, `heart-patch board`. `firmware-update` wants [one step more](#update-a-device-by-radio-with-what-changed). On a Mac the port is `/dev/tty.usbmodem` and some numbers. On Windows it is `COM3`, after `mode COM3 baud=115200 parity=n data=8 stop=1`. A Pico has its serial port on its first two pins: put there the wires of its debug probe.

### 4. Make it yours

Out of the book, a project is one folder. [The command `cookbook`](../README.md#take-one-home) makes it, for the station of a field on an nRF52840:

```sh
cookbook take field-station --board nrf52840 my-device
cd my-device && cargo build --release
```

It holds the files of this device, and the crates that it needs. `memory.x` and [chip.rs](boards/nrf52840/src/chip.rs) are what changes with the chip: how much memory it has, where the keys go in its flash, which pins the serial port takes. Your chip is not one of the three? Start from the nearest, and take the crate of its maker or of [Embassy](https://embassy.dev) in `chip.rs`.

`firmware.rs` is the loop of the device. This is where your sensors and your radio go. Here is that of the station:

```rust
/// `keys_start` is where the two sectors of its key start, in the flash.
pub fn run<W: Wire, F: NorFlash>(
    cable: Cable<W>,
    flash: &RefCell<F>,
    keys_start: u32,
) -> Result<Infallible, Stopped> {
    let mut computer = Computer(cable);
    let (key, sectors) = computer.present_key(flash, keys_start, MESSAGES_PER_KEY)?;
    let mut station = FieldStation::new(Sealer::new(key, sectors));
    loop {
        match computer.asks()? {
            // Every minute.
            (Kind::Measure, content) => {
                for reading in numbers::from_bytes(&content).unwrap_or_default() {
                    station.add(reading);
                }
            }
            // Every hour.
            _ => station.send_waiting(LARGEST_MESSAGE_BYTES, |message| {
                computer.exchange(message).unwrap_or_default()
            })?,
        }
        computer.done(b"")?;
    }
}
```

- `computer.asks()` waits for a reading, or for the end of an hour. Put your sensors and your clock there.
- `computer.exchange(message)` gives a message to the radio, and gives back what it heard. Put the driver of your radio there.
- `computer.present_key` stays: the first time, it waits for the pairing key on the serial port.

### 5. What the flash keeps

The device writes its next keys in its own flash, once for sixteen keys, always ahead: after a cut of power, no message has the number of another one. [key_sectors.rs](shared/key_sectors.rs) does it, in two sectors of 4 KB. What it writes goes after the last time, with a check at its end, and only then the last one is wiped. When a sector is full, after 224 keys, the next one goes in the other sector. So a cut of power, at any moment, leaves the last keys or the new ones, whole. An nRF52840 stands 10,000 erases of a sector: five centuries, at a message an hour, and a year and a half for the patch, that has a key every ten seconds. Then it wears out: a place that does not give back what was written is left for the next one, and when a whole sector is worn out, the other one goes on alone. From there on it is erased under the present key, so a cut of power in that tenth of a second would lose it: pair the device again, or change it before.

It works with every chip whose crate gives its flash the trait `NorFlash` of `embedded-storage`, and whose flash takes zeros over what is written: the nRF52, the RP2040, the ESP32, the STM32F4. The STM32H7 and the STM32L5 take each place once: there, keep the key in a memory of its own, an FRAM for example.

To pair a board again, erase its flash first: `probe-rs erase --chip nRF52840_xxAA --allow-erase-all`, or `espflash erase-flash`. Then always give it another key, with `device-keys forget` and `new`. Under the same one it would count from zero again, and two messages under one number open both.

A program that fails starts again by itself, and goes on with its key. What waited in its memory is lost: write it in flash when it counts, as the [black box](#keep-the-last-minutes-before-a-crash) and the [patch](#record-a-heart-for-a-week-and-lose-nothing) do.

With Embassy, FreeRTOS or any other system with tasks, give to the task that packs the stack of the table, and 8 KB more.

### Run them on emulators

No board yet? One command runs everything on the processors of these chips, with their other half on your computer. It needs [Renode](https://renode.io), [QEMU for Espressif](https://github.com/espressif/qemu/releases), `cargo install espflash --locked` and [Node](https://nodejs.org), and gives their place in the variables `RENODE`, `QEMU_RISCV32`, `ESPFLASH` and `NODE` when they have another name. Rust needs the target of each chip, and version 1.100 for the ESP32-C3:

```sh
rustup target add thumbv7em-none-eabihf thumbv6m-none-eabi riscv32imc-unknown-none-elf
emulated-boards
emulated-boards esp32c3 rp2040
```

| Chip | Emulator | What was tried |
| --- | --- | --- |
| nRF52840 | Renode 1.17.1 | the ten devices, with their keys in the flash |
| three nRF52840 | Renode 1.17.1 | the drone and its ground, then two rescue radios, by the radio of the chip, with a stranger who has the same one, and one packet lost out of twenty |
| nRF52840 | Renode 1.17.1 | the station, whose power is cut 200 times, half of them in the middle of a write or an erase of the flash |
| ESP32-C3 | QEMU 9.2 of Espressif | the station, the drone, and an update: the board receives the next version of its own program, and starts on it |
| RP2040 | rp2040js 1.4.4 | the station and the drone |

Some parts are not in these emulators, and are played by files of the book: the flash controller, the serial port and the EEPROM of the nRF52840 ([renode](boards/nrf52840/renode)), the ROM and the noise of the RP2040 ([board.js](boards/rp2040/emulator/board.js)). An emulator says nothing of the true speed, of the current that is drawn, or of a true antenna. The STM32F405 and the ESP32-C6 were not run: `device.rs` compiles for them. The serial port of the computer was tried on a Unix system, and not on Windows.

### The other end

`station.rs`, `phone.rs`, `server.rs` or `office.rs` runs on a computer, a Raspberry Pi or a phone, with the whole crates:

```sh
cargo add bitcoin2050-zstd getrandom zeroize
cargo add chacha20poly1305@0.11 --features zeroize
```

The drone, the collar and the update have a session, in `session.rs`, which asks for three more:

```sh
cargo add curve25519-dalek@5.1 --features zeroize
cargo add hkdf@0.13 sha2@0.11
```

Copy the files that the recipe names in its folder `src`, with `sealed.rs`, and say at the top of `main.rs` that they are there: `mod station;`, `mod device;`, `mod sealed;`, `mod numbers;`, `mod session;` when there is one, and `extern crate alloc;`, which they ask for. [key_files.rs](shared/key_files.rs) reads the pairing keys of a folder, and keeps the present key of a device in a file. What to write, and when: [when the other end starts again](#when-the-other-end-starts-again).

Your server is in Python, or your app in Kotlin? ChaCha20-Poly1305 and zstd are in the libraries of every language. The [field station](#send-an-hour-of-readings-in-one-lora-message) has its server in Python too, in two hundred and fifty lines: start from it.

### Your firmware is in C, or for Arduino

Leave it as it is: let your board send its plain readings over a wire to a gateway, a Raspberry Pi for example. The same `device.rs` runs there, since it asks nothing of the system, and the gateway packs, seals and sends the messages far away. It is the only way with the 2 KB of an Arduino Uno. What goes over the air between the two is not sealed: keep to the wire, or to a Bluetooth link that is paired.

If the board itself must pack, a Rust library can be called from C: a project of the kind `staticlib`, with two functions `extern "C"`, one that takes a reading and one that gives a message. Such a door between two languages needs `unsafe` code, which this book does not use. The [Embedded Rust Book](https://docs.rust-embedded.org/book/interoperability/rust-with-c.html) shows how to write it.

## What makes them small

Nothing here is lost or rounded. Three ideas do it all, and the ten programs share them.

**Send what changes.** The air at 21.4, 21.4, 21.5 degrees is a row of whole numbers, 214, 214, 215, and what changes is 214, 0, 1. Small numbers take one byte instead of four, and they look like one another. [numbers.rs](shared/numbers.rs) does it, one column after the other:

```rust
/// One column after the other, each number as what changed since the row before. Measures move slowly: most changes take one
/// byte, and they look alike, which is what zstd shrinks.
pub fn to_bytes<const COLUMNS: usize>(rows: &[[i32; COLUMNS]]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2 * COLUMNS * rows.len());
    for column in 0..COLUMNS {
        let mut before = 0_i32;
        for row in rows {
            let change = row[column].wrapping_sub(before);
            before = row[column];
            // 0, -1, 1, -2, 2… become 0, 1, 2, 3, 4…: a small change stays a small number, whatever its sign.
            push(&mut bytes, ((change << 1) ^ (change >> 31)).cast_unsigned());
        }
    }
    bytes
}
```

**Then zstd, then the seal.** zstd finds what comes back, and gives the shortest codes to what comes most. A whole block at once, at level 9: from 7 to 10, packing takes 69 KB of memory for ten seconds of heart, and 125 at level 3, for the same size. The order counts: what is encrypted looks like noise, and nothing shrinks it any more.

**No room for that on your chip?** Leave zstd out. `numbers.rs` alone takes ten seconds of heart from 5,000 bytes to 2,610, a seal adds twenty, and it needs neither these 69 KB nor most of the flash: it is half of the way for nearly nothing.

**Leave out what never changes.** Every zstd frame starts with the same four bytes, `28 B5 2F FD`. The device takes them off, and the other end puts them back. In a message of fifty bytes, it counts. The checksum of the frame goes too: the seal does better.
