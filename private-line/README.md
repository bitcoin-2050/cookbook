# Let two computers talk, and nobody else: four programs with private-line

A file for a friend, a conversation, the till of a shop and its warehouse: these programs join two computers directly, with no service in between. Nobody reads what they say, and each knows who is at the other end. They call each other with the crate [`bitcoin2050-private-line`](https://github.com/bitcoin-2050/private-line). There is no certificate to buy: each has a key in a file, and to keep somebody out you remove theirs.

**Against a quantum computer**: the calls are made to resist one. Their secret comes out of ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519: to open a call that was recorded, somebody must break both, or take the secrets from one of the two computers during the call. A quantum computer large enough would break X25519, and nobody knows today how it would break ML-KEM. It would see [no more than anybody who listens today](#what-a-quantum-computer-would-see). NIST counts five levels of strength: ML-KEM-768 is of the third, and the signatures aim at the first. Where a rule asks for the fifth, or for a certified program, this is none.

**Its speed**: on ARM, a call opens, asks and hears its answer 3.4× faster than TLS 1.3 with OpenSSL, and 1.3× faster than with rustls, when the certificates of TLS resist such a computer too; on x86-64, 2.9× and 1.1×. With ordinary certificates, which it would forge, rustls opens faster than a call. Nobody signs during a call: each program does it once or twice a day, and the calls of the day open without waiting for it. [Beside TLS](#a-call-beside-tls), and [all the measures](#how-fast).

Before you trust it, attack it: [`private-line`](#let-two-programs-of-yours-talk-and-nobody-else), without a word more, plays the two programs and somebody on the line, who listens, changes a bit, says the call again, stands in the middle, and learns nothing.

## Before you start

**You want one of them alone?** [`cookbook take send-file`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. The first three bring no code in C with them. What follows is to try them all, in the book.

Build the programs, once. It takes a minute, and a C compiler: `attack-a-call` also speaks as the nodes of Bitcoin do, with the crate `p2p`, which has a small part in C. `sudo apt install build-essential` on Debian or Ubuntu, `xcode-select --install` on a Mac, the Build Tools of Visual Studio on Windows.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-private-line
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `send-file`, `private-chat`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, which has files to try in `sample`.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

## What do you have?

| You have | Take |
| --- | --- |
| a file for somebody, and nobody else | [send-file](#send-a-file-encrypted) |
| a conversation to keep private | [private-chat](#talk-in-private) |
| two programs of yours, on two computers | [private-line](#let-two-programs-of-yours-talk-and-nobody-else) |
| a program that listens, and a doubt | [attack-a-call](#attack-your-own-call) |

Other pages have programs that call in the same way: [a door or a pump to open from afar](../together/README.md#open-a-door-from-afar), [stations where the network comes and goes](../together/README.md#measure-where-the-network-comes-and-goes), [jobs for several workers](../block-template/README.md#give-each-worker-the-best-job), [prices that you send as they come](../zstd/README.md#send-messages-as-they-come-to-those-that-you-chose).

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| send a film of 1 GB to another program, encrypted | 1.23 s | 4.54 s |
| start a program that calls another, proves who calls, asks, and hears the answer | 8 ms | 5 ms |
| the same the first time of the day, when the program signs its keys | 71 ms | 0.18 s |

Each time is the middle one of five. For those of your computer: `python3 speed.py private-line`. It builds what it needs.

## A call beside TLS

| | **A call** | TLS 1.3 of OpenSSL | TLS 1.3 of rustls |
| --- | ---: | ---: | ---: |
| open it, ask, and hear the answer | **0.33 ms** | 1.13 ms | 0.44 ms |
| the same, from a program that has just started | **4.0 ms** | 6.3 ms | 25 ms |
| 1 GiB in messages of 1 MiB | 4,180 MB/s | 2,980 MB/s | **4,360 MB/s** |

Both sides of TLS have X25519MLKEM768 and certificates of ML-DSA-65, that resist a quantum computer, and AES-256-GCM. One 64-bit ARM processor. With ordinary certificates, which such a computer would forge, rustls opens in 0.20 ms: it makes one exchange of keys, and a call makes three. [The crate](https://github.com/bitcoin-2050/private-line#how-fast) has the other lines, and the command that measures them.

## Who is at the other end

Encryption hides what is said, and does not tell to whom. Somebody on the way can answer in place of your friend, call your friend in yours, and read everything in the middle. So here, each person and each computer has two keys:

- `lea.secret` never leaves Lea's computer. Whoever has it is Lea. The file is for her alone to read, and the programs refuse it when others can.
- `lea.public` is for the others, by mail or on paper: it only serves to recognize her.

`new-keys` makes both:

```sh
send-file new-keys lea
```

It prints digits that stand for the public one:

```text
lea.secret: keep it here
lea.public: for your friend, 1037 4683 069b 71d9 2755 4b52 26d3 8fb2
```

Yours will differ. When a public key came by mail, read these digits to each other by telephone. That is the one moment when somebody could put their key in place of hers.

The one who waits for calls keeps a folder with the public key of each person who may come in. At each call, the one who answers proves first who they are, and the caller next. Nobody signs for that: each one opens a secret that only they can open, with keys that last for a day and that they signed with [`shrincs`](../shrincs/README.md). The proof is for this call alone: it is worth nothing as soon as somebody stands between them, and nothing else is said before. A computer is lost, or somebody leaves? Remove their file from the folder: from the next call on, they stay outside. What was said before stays closed too, even for somebody who recorded it and finds the key later: each call has encryption keys of its own, that are never written anywhere.

## Send a file, encrypted

![The payslips go from your computer to the one of your accountant, encrypted, and no company keeps a copy.](send-file/cover.svg)

**The situation.** Ben is your accountant. Every month you send him the bank statements and the payslips, 200 MB of them, too large for a mail. A transfer site would take them, and keep a copy: the salaries of eleven people on the disk of a company that neither of you chose. Here the file goes from your computer to his, and exists nowhere else.

**How it works.** Ben's computer waits for calls, and lets in those whose key he has. You call it, both prove who they are, and the file leaves in small pieces. If the line is cut at 180 MB, send it again: only the last 20 go. If it was cut at the very end, and Ben has it all, you are told so.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM and X25519, or take the secrets from one of the two computers during the call. The signatures rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![A file goes from your computer to the one of your friend, encrypted; a stranger who calls is refused.](send-file/drawing.svg)

### Try it

Both of you on one computer, in two terminals. Each has keys, Ben has yours in a folder, and you have his:

```sh
mkdir -p friends
send-file new-keys ana
send-file new-keys ben
cp ana.public friends
send-file receive 127.0.0.1:7100 ben.secret friends inbox
```

In the other terminal:

```sh
send-file send 127.0.0.1:7100 ana.secret ben.public sample/access.log
```

You read this once the file is whole on his disk, in the folder of what comes from you:

```text
sample/access.log: ben has it, as access.log
```

And on his screen:

```text
waiting for files on 127.0.0.1:7100
inbox/ana/access.log has arrived
```

Now be somebody else. A stranger makes a key of their own, and calls Ben:

```sh
send-file new-keys stranger
send-file send 127.0.0.1:7100 stranger.secret ben.public sample/chain.txt
```

They get nothing in, and are not told why:

```text
sample/chain.txt: the other end does not let us in: is our public key in its list, and are the two clocks right?
```

[attack-a-call](#attack-your-own-call) does worse: it listens on the line, changes a bit, plays the call again, and stands in the middle.

### Between two homes

**1. Install it at both ends.** Rust comes from [rustup.rs](https://rustup.rs), then:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-private-line --bin send-file
```

**2. Exchange your public keys**, and check them [by telephone](#who-is-at-the-other-end).

**3. Open the way to Ben.** His router must send what comes on one port, 7100 for example, to his computer. It is called "port forwarding" in its settings. Then he waits for calls from outside:

```sh
send-file receive 0.0.0.0:7100 ben.secret friends inbox
```

**4. Send**, with the address of his home, which any site that shows "my address" tells him, or a name: `ben.example:7100`.

To keep it running on a server, `/etc/systemd/system/send-file.service`:

```text
[Unit]
Description=Files from my clients
After=network.target

[Service]
ExecStart=/usr/local/bin/send-file receive 0.0.0.0:7100 /home/ben/ben.secret /home/ben/friends /home/ben/inbox
User=ben
Restart=always

[Install]
WantedBy=multi-user.target
```

```sh
sudo cp ~/.cargo/bin/send-file /usr/local/bin/
sudo systemctl daemon-reload && sudo systemctl enable --now send-file
```

### In your project

**In one command:** [`cookbook add send-file`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The last one is for Windows alone, where it tells two names of one file:

```sh
cargo add bitcoin2050-primitives
cargo add bitcoin2050-private-line --features fast-signatures
cargo add --target 'cfg(windows)' winapi-util
```

**2. Copy three files in your folder `src`**: [transfer.rs](send-file/transfer.rs), which carries a file, and [on_screen.rs](shared/on_screen.rs), which takes out of a name what would trouble a screen. They need [held_file.rs](../zstd/shared/held_file.rs) too. Here is how a file leaves:

```rust
pub fn send(mut friend: KnownPeer, path: &Path) -> Result<String, Box<dyn Error>> {
    let (mut file, name) = open_to_send(path)?;
    let offered = file.metadata()?;
    let size = offered.len();
    friend.say("file", &[&size.to_le_bytes(), name.as_bytes()].concat())?;

    // They may have the beginning, or all of it, from a call that was cut. If it is the same as ours, only the rest goes.
    friend.set_patience(PATIENCE);
    let (there, their_hash) = read_place(&friend.hear("have")?).ok_or("a strange answer")?;
    let (mut sent, mut hasher) = at_work(&mut friend, || hashed(&mut (&file).take(there)))??;
    if sent != there || hasher.clone().finalize() != their_hash {
        (sent, hasher) = (file.seek(SeekFrom::Start(0))?, Sha256::new());
    }
    friend.say("from", &sent.to_le_bytes())?;

    let mut window = Window::from(sent);
    while sent < size {
        let mut piece = Vec::new();
        (&file).take(PIECE_BYTES.min(size - sent)).read_to_end(&mut piece)?;
        if piece.is_empty() {
            return Err(CHANGED.into());
        }
        hasher.update(&piece);
        friend.say("piece", &piece)?;
        sent += piece.len() as u64;
        window.has_left_at(sent, Instant::now());
        while window.is_full() {
            window.has_arrived(read_number(&friend.hear("arrived")?).ok_or("a strange answer")?);
        }
    }
    while window.arrived < size {
        window.has_arrived(read_number(&friend.hear("arrived")?).ok_or("a strange answer")?);
    }
    if has_changed(&offered, &file.metadata()?) {
        return Err(CHANGED.into()); // without this last word, it has no name on their disk
    }
    friend.say("end", &hasher.finalize())?;
    let name = friend.hear("kept")?;
    // It is whole on their disk: a line that falls during the goodbye takes nothing away.
    friend.hang_up().or_else(|error| if error.is_a_cut() { Ok(()) } else { Err(error) })?;
    Ok(on_screen(name))
}
```

**3. Send**, from one side. `Caller` has your key, `call` gives somebody whose key was checked, and `send` wants nobody else.

At the top of the `main.rs` of the sender:

```rust,ignore
mod held_file;
mod on_screen;
mod transfer;

use std::path::Path;

use bitcoin2050_private_line::{Caller, OwnKey, read_person};

use transfer::send;

/// Both ends give this name.
const PURPOSE: &str = "send-file v3";
```

```rust,ignore
let caller = Caller::new(PURPOSE, OwnKey::from_file("ana.secret")?);
let friend = caller.call("203.0.113.7:7200", &read_person(Path::new("ben.public"))?)?;
let kept = send(friend, Path::new("holidays.mp4"))?;
println!("they have it, as {kept}");
```

**4. Receive**, on the other side. `serve` takes the calls, a thread for each, and your code is given those who came in.

At the top of the `main.rs` of the receiver:

```rust,ignore
mod held_file;
mod on_screen;
mod transfer;

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use bitcoin2050_private_line::{Door, OwnKey, PeopleInFolder, serve};

use transfer::{Received, receive};

/// Both ends give this name.
const PURPOSE: &str = "send-file v3";
```

```rust,ignore
let friends = PeopleInFolder::new(Path::new("friends"))?;
let door = Door::new(PURPOSE, OwnKey::from_file("ben.secret")?, friends)?;
let listener = TcpListener::bind("0.0.0.0:7200")?;
serve(&listener, &Arc::new(door), |caller, friend| match friend {
    Ok(mut friend) => {
        match receive(&mut friend, Path::new("inbox")) {
            Ok(Received::Now(path)) => println!("{} has arrived", path.display()),
            Ok(Received::Before(path)) => println!("{} was there already", path.display()),
            Err(error) => println!("{}: {error}", friend.person().name),
        }
        friend.hang_up().ok(); // the outcome is known, whatever becomes of the call
    }
    Err(refusal) => println!("{caller}: {refusal}"),
})?;
```

Both are in [main.rs](send-file/main.rs).

### Good to know

- What arrives is for the account of Ben alone: nobody else who uses his computer reads the payslips. On Windows, the rights are those of the folder: put `inbox` under `C:\Users\ben`.
- A name is refused before Ben is called, with the reason, when it begins with a point, since the file would be hidden from him; when it has `:` or `\` in it, that Windows does not keep; above 200 bytes; and when a sign in it turns its letters around, so that `invoice<U+202E>fdp.exe` would look like `invoiceexe.pdf`. Give it another one.
- Nothing of yours is ever written over. Another file of that name that is there already stays, and yours is refused; one that appears while yours is on its way keeps its name, and yours becomes `access-2.log`.
- A file that somebody still writes, the log of today for example, is refused at its last byte: `it changed while it was sent: send it again once nobody writes in it, or send a copy of it`. What came is kept aside, and the next call goes on from there.
- Until it is whole, a file is called `access.log.unfinished`. It is compared with the original, by its SHA-256, before it takes its name. When the disk of Ben is full, this half goes away, so that a smaller file still comes in, and both of you are told.
- The line dies in the middle? After a minute without a word, the program says so and ends, and you send the file again. An end that has a long work to do, such as reading the first half of 90 GB again, says every twenty seconds that it goes on.
- It follows the line, from 2 KB a second to the speed of your disk: more goes at once when it arrives quickly.
- A script sends the same file again while the first call still runs? The two are never mixed. The second hears that Ben has the file, or `another call is still sending access.log: try again in a minute`.
- Beside `ana.secret` comes `ana.day-….secret`: the keys that the program signs once or twice a day, in a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and in five to seven times as long without it. Keep both files out of your copies: whoever has the second one is Ana until the day ends.
- One file at a time, up to 100 GB, from a disk. For a folder, or for what comes out of a pipe, make [one file of it](../zstd/README.md#make-and-open-an-archive-without-the-tar-program) first.
- Whoever watches the line sees that you call Ben, when, and how much you send. Not what.

## Talk in private

![Two people talk through a network that belongs to somebody else, and who listens reads nothing, today or in thirty years.](private-chat/cover.svg)

**The situation.** Two partners in two cities are selling their company, and want to speak of it in writing. Any messaging company knows who talks to whom, and keeps it for years. Here there is no company, no account and no telephone number: two terminals, and when you close them, nothing is left.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM and X25519, or take the secrets from one of the two computers during the call. The signatures rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![Two people write to each other on an encrypted line, and each knows the key of the other.](private-chat/drawing.svg)

### Try it

Two terminals. Ada waits, and has the key of Bob in a folder:

```sh
mkdir -p friends
private-chat new-keys ada
private-chat new-keys bob
cp bob.public friends
private-chat wait 127.0.0.1:7000 ada.secret friends
```

Bob calls, and has the key of Ada:

```sh
private-chat call 127.0.0.1:7000 bob.secret ada.public
```

Type in either one. Here is the screen of Ada:

```text
waiting for a friend on 127.0.0.1:7000
bob is here
bob: thank you
bob has left
```

The name comes from the key, and not from what the caller says. A stranger who calls is refused, and Ada goes on waiting for Bob. Between two homes, do as for [send-file](#between-two-homes), with the name `private-chat`.

### In your project

**In one command:** [`cookbook add private-chat`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-private-line --features fast-signatures
```

**2. Copy two files in your folder `src`**: [chat.rs](private-chat/chat.rs) and [on_screen.rs](shared/on_screen.rs). A connection belongs to one thread, and here it must listen and speak. So it listens for a twentieth of a second, sends what was typed, and listens again. When the time is over in the middle of a message, nothing is lost: the next turn goes on from there. Both may paste a whole book at the same time: each says 64 KB of it, hears what has come, and goes on.

```rust
match friend.hear_within(turn) {
    Ok(Some((word, text))) => {
        last_heard = Instant::now();
        if word == "line" {
            show(format!("{name}: {}", on_screen(&text)));
        }
        turn = SHORT_TURN;
    }
    Ok(None) if last_heard.elapsed() <= longest_silence => break,
    Ok(None) => return Err(CallError::Silence),
    Err(CallError::HungUp) => {
        show(format!("{name} has left"));
        return Ok(());
    }
    Err(error) => return Err(error),
}
```

At the top of your `main.rs`:

```rust,ignore
mod chat;
mod on_screen;

use std::io::stdin;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread;

use bitcoin2050_private_line::{Caller, Door, OwnKey, PeopleInFolder, read_person};

use chat::{LONGEST_SILENCE, talk, wait_for_a_friend};

/// Both ends give this name.
const PURPOSE: &str = "private-chat v2";
```

**3. Call it.** `talk` takes the lines that somebody types, from a thread of their own, and a function that shows a line. This calls Ben:

```rust,ignore
let (sender, typed) = channel();
thread::spawn(move || {
    for line in stdin().lines().map_while(Result::ok) {
        if sender.send(line).is_err() {
            return; // the conversation is over
        }
    }
});
let caller = Caller::new(PURPOSE, OwnKey::from_file("ana.secret")?);
let friend = caller.call("203.0.113.7:7000", &read_person(Path::new("ben.public"))?)?;
talk(friend, &typed, LONGEST_SILENCE, |line| println!("{line}"))?;
```

And this waits for a friend whose key is in the folder `friends`, in the place of the two lines of the call:

```rust,ignore
let friends = PeopleInFolder::new(Path::new("friends"))?;
let door = Door::new(PURPOSE, OwnKey::from_file("ben.secret")?, friends)?;
let listener = TcpListener::bind("0.0.0.0:7000")?;
let refused = |caller, refusal| println!("{caller}: {refusal}");
let friend = wait_for_a_friend(listener, Arc::new(door), refused).ok_or("nobody can call any more")?;
```

The whole program is in [main.rs](private-chat/main.rs).

### Good to know

- A computer that sleeps does not hang up. Each side says every twenty seconds that it is there, and after a minute without a sign, the conversation ends.
- What comes from the other end cannot move your cursor, erase your screen, nor show its letters in another order than it wrote them: such characters are shown as spaces.
- One conversation at a time: a third person hears that the line is busy.
- `bob.day-….secret`, beside `bob.secret`, holds the keys that Bob signed for the day: the one who calls has such a file, and the one who waits, here Ada, has none. Keep both files out of your copies.

## Let two programs of yours talk, and nobody else

![The till of a shop asks its warehouse over the internet, and somebody on the line reads nothing and gets no answer.](private-line/cover.svg)

**The situation.** Your shop has two addresses: the till in town, the warehouse twenty kilometers away. Before it sells a mug, the till asks the warehouse how many are left. The question crosses the internet a thousand times a day. You could rent a VPN, or put a web server, a certificate and passwords in between. Or give each program a key, and let them call each other.

**In thirty years**: still closed. To open a call that was recorded, somebody must break both ML-KEM and X25519, or take the secrets from one of the two computers during the call. The signatures rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.

![The till of a shop asks its warehouse over the internet: each knows who the other is, and nobody else reads it or asks.](private-line/drawing.svg)

### Try it

Without anything after its name, the program plays the till, the warehouse, and somebody on the line who tries everything:

```sh
private-line
```

```text
the till asks:              12
somebody listens:           12, and they read nothing
they change one bit:        the call ends, without an answer
they say it all again:      answered 0 times
they stand in the middle:   another key answers, or a program of another name, or somebody stands in the middle
they call with their key:   the other end does not let us in: is our public key in its list, and are the two clocks right?
the till asks again:        12
```

Then for real, in two terminals. The warehouse first:

```sh
mkdir -p people
echo "blue mug: 12" > mugs.txt
private-line new-keys warehouse
private-line new-keys till
cp till.public people
private-line warehouse 127.0.0.1:7300 warehouse.secret people mugs.txt
```

The till reads `12`:

```sh
private-line ask 127.0.0.1:7300 till.secret warehouse.public "blue mug"
```

### In your project

**In one command:** [`cookbook add private-line`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate**, to both programs.

```sh
cargo add bitcoin2050-private-line --features fast-signatures
```

**2. Copy the same two files in the folder `src` of both**: [on_screen.rs](shared/on_screen.rs), which takes out of a name what would trouble a screen, and [stock.rs](private-line/stock.rs), which holds what the two say.

**3. Write what they say to each other**, in `stock.rs`. A message is a word, that you choose, and bytes. This is all that the two programs of the shop say:

```rust
use std::error::Error;
use std::fs;
use std::path::Path;

use bitcoin2050_private_line::{CallError, Caller, KnownPeer, Person};

use crate::on_screen::on_screen;
```
```rust
/// Both ends give this name: a call to the warehouse is worth nothing in another program that has the same keys.
pub const PURPOSE: &str = "stock of the shop v1";
```
```rust
/// The till: asks how many are left.
pub fn ask(
    address: &str,
    caller: &Caller,
    warehouse: &Person,
    item: &str,
) -> Result<String, CallError> {
    let mut warehouse = caller.call(address, warehouse)?;
    warehouse.say("how-many", item.as_bytes())?;
    let left = warehouse.hear("left")?;
    warehouse.hang_up()?;
    Ok(on_screen(left))
}
```
```rust
/// The warehouse: answers somebody who was let in, until they hang up.
pub fn answer(mut till: KnownPeer, stock: &Path) -> Result<String, CallError> {
    let item = till.hear("how-many")?;
    let mut asked = format!("{} asked for {}", till.person().name, on_screen(&item));
    match left_of(&item, stock) {
        Ok(left) => till.say("left", left.as_bytes())?,
        Err(reason) => {
            // Whoever is in the list may know why.
            till.decline(&reason.to_string())?;
            asked = format!("{asked}: {reason}");
        }
    }
    till.hang_up()?;
    Ok(asked)
}
```

**4. Wait for the calls**, on the side of the warehouse. `Door` has its secret key and the folder of those who may come in, and `serve` gives a thread to each caller.

At the top of the `main.rs` of the warehouse:

```rust,ignore
mod on_screen;
mod stock;

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use bitcoin2050_private_line::{Door, OwnKey, PeopleInFolder, serve};

use stock::{PURPOSE, answer};
```

```rust,ignore
let people = PeopleInFolder::new(Path::new("people"))?;
let door = Door::new(PURPOSE, OwnKey::from_file("warehouse.secret")?, people)?;
let listener = TcpListener::bind("0.0.0.0:7100")?;
serve(&listener, &Arc::new(door), |caller, till| {
    match till.and_then(|till| answer(till, Path::new("stock.txt"))) {
        Ok(line) => println!("{line}"),
        Err(error) => println!("{caller}: {error}"),
    }
})?;
```

**5. Ask**, on the side of the till. It reads its key and that of the warehouse.

At the top of the `main.rs` of the till:

```rust,ignore
mod on_screen;
mod stock;

use std::path::Path;

use bitcoin2050_private_line::{Caller, OwnKey, read_person};

use stock::{PURPOSE, ask};
```

```rust,ignore
let caller = Caller::new(PURPOSE, OwnKey::from_file("till.secret")?);
let warehouse = read_person(Path::new("warehouse.public"))?;
println!("{}", ask("203.0.113.7:7100", &caller, &warehouse, "blue mug")?);
```

Both are in [main.rs](private-line/main.rs).

**6. Give the keys.** `new_key_files("till")` makes them, or the command above. Each secret key is made on the computer that uses it, and stays there.

### Good to know

- The warehouse proves who it is first, so the till never tells who it is to somebody else. A stranger is refused, and is not told why.
- You add a till? Let it call once while you are there. A file of `people` that is no key, one that a full disk left empty for example, is nobody for a warehouse that runs: this till alone stays outside. The next time that the warehouse starts, it does not open at all, for anybody, and names the file: `people/till.public: this is no key`. Copy the key again, or remove the file.
- Nobody signs during a call. Each of the two does it once or twice a day: a tenth of a second with the feature `fast-signatures`, that uses the instructions of the processor, and five to seven times as long without it. The till keeps its keys of the day beside its secret key, in `till.day-….secret`: a program that runs for one question does not sign each time. Keep this file out of your copies, as the secret key. A till whose disk is read-only cannot write it, and signs at each start.
- The clocks of the two computers must agree within ten hours. Whoever steals the keys of the day from the memory of one of the two takes its place until they end, a day by the clock of the other one.
- `hang_up` says goodbye, and waits for the goodbye of the other end: then you know that it has heard all that you said. When a call ends without it, the error is `CallError::Cut`: somebody on the way may have taken the last messages away. After a `decline`, they may leave without a word: a "no" that is lost is never taken for a yes.
- A call that does not begin is an error after 45 seconds, and a line that says nothing one after a minute. In front of a customer, that is long: `caller.clone().within(time)` takes the time that you give a call to begin, and `set_patience`, once it is open, that of each answer. Call `caller.prepare()` when the till starts: it signs the keys of the day, and this time is for the call alone.
- A message holds 1 MB at most: cut what is larger in pieces, as [transfer.rs](send-file/transfer.rs) does. Both ends may speak at the same time. When each has more than 4 MB to say, `hear` something between two `say`, as [chat.rs](private-chat/chat.rs) does.
- The warehouse shows its own key to whoever calls: a stranger does not come in, but one who has this public key knows who answers here.
- The door holds 256 calls, 64 of them for one key, and 64 callers who have not said who they are yet. Two hundred tills behind the same box may call at the same second: who finds no place is not lost, `call` tries again by itself, for some five seconds. To hold more, take `Server` in the place of `serve`, with `most_calls` and `most_strangers`, and give the program more files: each call takes one. macOS gives 256 to a program, and Linux 1,024: `ulimit -n 4096` before you start it, or `LimitNOFILE=4096` in its service.
- When every place at the door is taken, who says nothing gives theirs up first, and the network that has the most of them before the others. So whoever opens a thousand lines a second and says nothing does not keep your tills out, even from the Wi-Fi of your own shop.
- The crate gives a thread to each call, which is enough for a shop. There is no version for `async`.
- In a call that stays open for hours, ask `door.still_lets_in(till.person())` now and then: the key may have been taken away since.
- A message may come late: somebody on the line can hold your last one back, and let it go after you gave up. For a question it does no harm. When it opens a door, let the side that listens wait for a few seconds alone, `set_patience`, as [remote-switch](../together/README.md#open-a-door-from-afar) does, or put the hour in the order and refuse an old one.
- Whoever breaks into one of the two computers has its key, and can speak in its place until you remove the file. Let the warehouse answer the questions that a till needs, and no other.

### What a quantum computer would see

This call is made to resist quantum computers. Its secret comes out of ML-KEM-768 (FIPS 203), the standard of NIST for this, mixed with X25519: who breaks one of the two still has the other in front of them. NIST has five levels: ML-KEM-768 is of the third, and SHRINCS aims at the first, 128 bits against an ordinary computer and 64 against a quantum one. Where a rule asks for the fifth, or for a certified program, this is none.

- A quantum computer large enough would break X25519. Nobody knows today how it would break ML-KEM.
- To open a call that was recorded, somebody must break both, or take the secrets from one of the two computers during the call.
- The keys of the day are signed with SHRINCS (BIP 363, still a draft). These signatures rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one.
- Such a computer would see what anybody who listens sees today: that two addresses have a call, when, and how many bytes each message has. Not what is said, nor who calls. Whoever has the public key of the server can tell that this is the one that answers.
- Whoever steals the keys of the day from the memory of the server takes its place until they end, and opens none of the calls that were recorded.

The other calls of this book that use the crate `private-line` are the same. Those of [zmtp](../zmtp/README.md#who-can-listen-who-can-speak) and of the [small devices](../small-devices/README.md#who-can-listen-who-can-speak) rest on a key that you carry from one to the other, and their pages say what it changes.

## Attack your own call

![You attack a call of yours in four ways before somebody else does, and see at once a program that gives its password.](attack-a-call/cover.svg)

**The situation.** You wrote a program that takes orders by the network, and somebody asks: "is it safe?" Do not answer, try. This program stands on the line, as the wireless network of a hotel or a broken router can, and does the four things that somebody there may do.

![A program stands on the line between two of yours: it listens, changes, says again, or stands in the middle.](attack-a-call/drawing.svg)

### Try it

Take the [warehouse](#let-two-programs-of-yours-talk-and-nobody-else) that waits on port 7300. In another terminal, stand in front of it:

```sh
attack-a-call replay 127.0.0.1:7200 127.0.0.1:7300
```

The till calls port 7200, and does not know:

```sh
private-line ask 127.0.0.1:7200 till.secret warehouse.public "blue mug"
```

It has its answer, and the attacker has every byte. As soon as the call is over, they say them all again. This is what they get, with some nine thousand bytes each way in the place of `[…]`. They then wait for the next call: Ctrl-C ends them, and leaves port 7200 to another attack.

```text
give 127.0.0.1:7200 to the program that calls
[…] bytes came from the caller, […] went back
no text to read in them
the same bytes again, in a new call: […] bytes came back, then the other end cut the line
[…] words of 4 to 15 signs, where chance alone writes about […]: a short secret would not stand out
```

With `change`, a call is shown several times: the till finds the line cut, and tries again. The bytes that came back are a new greeting, and not an answer: on the screen of the warehouse, the till asked once. The four attacks:

| Word | What it does | A program without protection |
| --- | --- | --- |
| `listen` | shows how much goes by, and what can be read in it | gives its passwords |
| `change` | changes one bit of what the caller says, and tells which | obeys the order that was changed |
| `replay` | says the whole call again | opens the door a second time |
| `between` | makes an encrypted call with each side, and passes on what they say | tells everything: encrypted is not enough |

`between` speaks the language of `p2p`, for a program that uses this crate alone: in front of the warehouse no call begins, it says `the connection was lost while reading`, and the till says that the other end does not speak this protocol. [The one](shared/attacker.rs) that `private-line` plays knows its language. The other three work with any program that uses TCP. Here is a small web server that comes with Python, without HTTPS, in one terminal, and the attacker in another:

```sh
python3 -m http.server 7400 --bind 127.0.0.1 --directory sample
```

```sh
attack-a-call listen 127.0.0.1:7200 127.0.0.1:7400
```

In a third one, a visitor asks for a page, with a password:

```sh
curl -so page.txt -H "Authorization: Bearer my-secret-token" http://127.0.0.1:7200/chain.txt
```

The attacker reads the request, the password, then the page:

```text
125 bytes came from the caller, 8566 went back
GET /chain.txt HTTP/1.1
Host: 127.0.0.1:7200
User-Agent: curl/8.7.1
Authorization: Bearer my-secret-token
…
```

With `change` in the place of `listen`, the same visitor asks for another page than the one they typed, and the server answers that it has none. The attacker tells what they did:

```text
one bit was changed: byte 12 of the caller, "t" became "u"
```

**Read what it shows before you say that a program is safe.**

- A text of 16 signs or more has a line of its own: all those of the caller, and the first twenty of the answer. Chance does not write them.
- A call of 1,000 bytes or less is shown in full, `the caller said "open 1234\n"`: a short password is there, and you see it.
- In a longer one, the shorter words are shown too, unless they are as many as chance writes in noise. A code of four digits would then be lost among them, so look for yours in `loot.bytes`, as the test below does.
- `change` leaves the first bytes of a call as they are when they are no text: in an encrypted call, they are a key. When the caller says nothing else, the attacker says it again in a call of their own, with one bit changed. `nothing was changed, this says nothing of your program` means what it says: try again with a caller that asks for something.

### In your project

**In one command:** [`cookbook add attack-a-call`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

Put the attacker in your tests, so that the answer stays the same next year.

**1. Add the crate**, for your tests alone:

```sh
cargo add --dev bitcoin2050-p2p
```

**2. Copy three files in your folder `src`**: [attacker.rs](attack-a-call/attacker.rs), and the two that it needs, [on_the_way.rs](shared/on_the_way.rs) and [relay.rs](../p2p/record-messages/relay.rs). They are for your tests alone. At the top of your `main.rs`, or of your `lib.rs`:

```rust,ignore
#[cfg(test)]
mod attacker;
#[cfg(test)]
mod on_the_way;
#[cfg(test)]
mod relay;
```

**3. Give its address to your program**, in place of the true one. Here `my_server` starts your server and gives its address, and `my_client` calls an address and sends a password:

```rust,ignore
use std::net::TcpListener;
use std::thread;

use crate::attacker::{Attack, attack};

#[test]
fn somebody_who_listens_reads_no_password() {
    let line = TcpListener::bind("127.0.0.1:0").unwrap();
    let (on_the_way, target) = (line.local_addr().unwrap(), my_server());
    let attacker = thread::spawn(move || {
        attack(&line, target, Attack::Listen).map_err(|error| error.to_string())
    });

    my_client(on_the_way);

    let loot = attacker.join().unwrap().unwrap();
    assert!(!loot.bytes.is_empty()); // the call did go through them
    assert!(!loot.bytes.windows(9).any(|bytes| bytes == b"my secret"));
}
```

[demonstration.rs](private-line/demonstration.rs) plays the four attacks on a shop and its till.

### Good to know

- It takes one call after the other, for this computer alone. To try between two computers, add `--from-anywhere`.
- Use it on what is yours. The four attacks are named in [main.rs](attack-a-call/main.rs).
