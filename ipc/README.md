# Let the programs of one machine work together: eight programs with ipc

Three video conversions at a time and no more, one table in memory for all your scripts, a setting that every window has at once: one program holds the thing, and the others ask it. They speak through a socket, which is a file: no port, no password, and nobody but you can open it. The crate [`bitcoin2050-ipc`](https://github.com/bitcoin-2050/ipc) makes the calls and answers them, in plain Rust, and a call takes less than a tenth of a millisecond. What goes wrong stays where it is: a question whose answer fails is an error for the one who asked, a program that sends nonsense loses its own line, one that does not read is made to wait, and the others see nothing of it.

**Its speed**: on a 64-bit ARM processor, a question of 32 bytes and its answer take 13 µs, 3.5× faster than with `capnp-rpc`, which speaks the same language. On x86-64, they take 29 µs, 1.2× faster, and for 64 KB `capnp-rpc` is ahead by a twentieth. For short texts, a line of JSON that you write by hand is faster still. [All the measures](#beside-the-other-ways).

**Against a quantum computer**: nothing here crosses a network, so nobody can record today what they would open in twenty years. Nothing is encrypted and nothing is signed: the rights of a file say who may call. Between two computers, take [a call made for that](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else).

## Before you start

**You want one of them alone?** [`cookbook take few-at-a-time`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

These programs are for Linux and macOS. Build them, once. It takes a minute:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
chmod go-w .
cargo build --release -p cookbook-ipc
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name: `few-at-a-time`, `ask-table`. Everything runs in the folder of the cookbook. `regtest` is a Bitcoin network for tests, on your computer alone, where blocks cost nothing. `chmod` closes this folder to your group, which some systems, Ubuntu for one, let write in all that you make: [here is why](#who-can-call).

## What do you have?

| You have | Take |
| --- | --- |
| commands that freeze the machine when they run together | [few-at-a-time](#run-three-of-them-at-a-time-and-no-more) |
| a large file that every script reads again | [ask-table](#read-a-large-file-once-for-all-your-scripts) |
| programs that share settings | [settings-daemon](#share-settings-between-programs) |
| two programs of yours that must talk, whatever about | [the words of the crate](#an-interface-of-your-own) |
| something to do at each new Bitcoin block | [run-on-block](#run-a-command-at-each-new-block) |
| a script that asks a Bitcoin node for things | [node-command](#give-any-command-to-a-node) |
| a node that must not stop without you knowing it | [node-health](#know-that-your-node-is-well) |
| miners who need the best block at once | [follow-work](#know-at-once-when-there-is-a-better-block-to-mine) |
| a wish to mine a block yourself | [solo-miner](#mine-on-the-blocks-that-a-node-prepares) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| find an hour in a log of a million lines, 46 MB, that another program holds | **8 ms**, instead of 0.23 s with grep | **3 ms**, instead of 20 ms with grep |
| give 3,000 pieces of a film, 64 KB each, to another program, and have them back | **0.26 s**, instead of 0.70 s with a line of JSON for each | **0.21 s**, instead of 1.28 s with a line of JSON for each |
| ask another program 40,000 short questions, 32 letters each, and hear the answers | 0.41 s, and 0.23 s with a line of JSON for each | 1.22 s, and 0.49 s with a line of JSON for each |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py ipc`. It builds what it needs.

Where the usual tool is ahead:

- **Ask another program 40,000 short questions, 32 letters each, and hear the answers**: The lines of JSON are written by hand, one question at a time. Here ten may be on their way at once, and a slow one holds up none of the others.

## Beside the other ways

A question and the same words back, where each side has a thread of its own. The times are those of [the crate](https://github.com/bitcoin-2050/ipc), whose page says how to take them again:

| | | This crate | `capnp-rpc` 0.25.1 | |
| --- | --- | ---: | ---: | ---: |
| 64-bit ARM | 32 bytes | **13 µs** | 45.8 µs | 3.5× faster |
| | 64 KB | **106 µs** | 167 µs | 1.6× faster |
| x86-64 | 32 bytes | **28.7 µs** | 34.8 µs | 1.2× faster |
| | 64 KB | 64.4 µs | 61.5 µs | 1.05× slower |

- **A long text on x86-64** takes a little longer here: one more thread has to wake, the one that reads the answers, and the text is checked to be UTF-8 at both ends, and not at one.
- **A line of JSON for each question, written by hand**, is faster for short texts. That is a choice: here a thread reads the answers, and gives each one to whoever waits for it, so ten questions may be on their way at once, and a slow one holds up none of the others. A short question pays for it: this thread wakes up at each answer. For large pieces JSON is behind, since it has to write their bytes as letters.
- **D-Bus**, as desktops use it, has a program in the middle, that every message goes through. Take it when you must talk to those of the desktop. Here there are two programs, and a file between them.
- **HTTP on `127.0.0.1`** is for a browser, or for a language that has no Cap'n Proto. Any program of the machine may call a port. A socket has the rights of a file.

`python3 speed.py ipc` measures this crate and the lines of JSON on your computer. It builds what it needs.

## Who can call

A socket is a file, so the rules of files are the rules here. The first three programs create theirs for you alone, and `ls -l` shows it, `srw-------`: those who call run as the same user.

Somebody who can write in its folder, or in one above it, could put a socket of their own in its place, and your programs would tell them everything. So the program that answers and those that call refuse a folder where your group or everybody can write, and say how to close it:

```text
few-at-a-time: /home/ana/shop: others can write there, and could answer in the place of your service: chmod go-w "/home/ana/shop"
```

`/tmp` is open to all, and not yours to close: make a folder in it, or anywhere else, with `mkdir -m 700`.

The programs that call are yours, and each of them could stop the service as well: it takes their word, and counts nobody's lines. For another account of the machine, start another service, that this account runs in a folder of its own.

## Run three of them at a time, and no more

![Twenty people send a film in the same minute; three are converted at a time, the others wait their turn, and the site stays up.](few-at-a-time/cover.svg)

**The situation.** Your site converts the films that people send, with ffmpeg. One is converted in a minute. On Sunday evening twenty people send theirs in the same minute, twenty conversions start, the memory is full, and the whole site is down. Here three run at a time, whoever starts them: the site, a night script, you in a terminal. The others wait, in the order in which they came.

**How it works.** One small program holds the places. A command asks for one, waits, runs, and gives it back. When a program is killed, and what it started with it, its line is closed, and its place is free. A file that says "busy" would stay there for ever.

![Twenty people send a film at once: three are converted, and the others wait their turn.](few-at-a-time/drawing.svg)

### Try it

In one terminal:

```sh
few-at-a-time serve places.sock video=2 backup=1
```

In another one, three videos at once, where `sleep` stands for the work:

```sh
for film in 1 2 3; do
    few-at-a-time run places.sock video sh -c "echo film $film; sleep 5" &
done
sleep 3
few-at-a-time look places.sock
```

Two films start, and the third one five seconds later. Meanwhile, `look` says:

```text
backup: taken 0 of 1, waiting 0
video: taken 2 of 2, waiting 1
```

### On your server

You write no Rust for this: `few-at-a-time run <socket> <name>` goes before a command, and nothing else changes.

**1. Install it.** Rust comes from [rustup.rs](https://rustup.rs), then:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-ipc --bin few-at-a-time
sudo cp ~/.cargo/bin/few-at-a-time /usr/local/bin/
```

**2. Start it with the machine.** Put this in `/etc/systemd/system/few-at-a-time.service`. `www-data` is the user of PHP and of Nginx on Debian and on Ubuntu, and `RuntimeDirectory` makes the folder `/run/places` for it:

```text
[Unit]
Description=Three videos at a time

[Service]
ExecStart=/usr/local/bin/few-at-a-time serve /run/places/socket video=3 backup=1
User=www-data
RuntimeDirectory=places
TasksMax=4096
Restart=always

[Install]
WantedBy=multi-user.target
```

Then `sudo systemctl enable --now few-at-a-time`, and `sudo few-at-a-time look /run/places/socket` shows the places. `TasksMax` is for a day of crowd: each program that waits takes two threads, and systemd gives few of them on a small server.

**3. Say it where the films are converted.** Give them a folder, for the user of PHP:

```sh
sudo install -d -o www-data /srv/films
```

The page that receives a film answers at once, and the conversion waits for its place without it:

```text
<?php
$name = bin2hex(random_bytes(16));
$film = "/srv/films/$name.upload";
// PHP removes the file that came when this page ends: it moves first.
if (!move_uploaded_file($_FILES['film']['tmp_name'], $film)) {
    http_response_code(400);
    exit('No film came.');
}
$command = '/usr/local/bin/few-at-a-time run /run/places/socket video /usr/bin/ffmpeg -nostdin -i '
    . escapeshellarg($film) . ' ' . escapeshellarg("/srv/films/$name.mp4");
exec("$command >> /srv/films/log 2>&1 &");
echo 'Your film is being converted.';
```

Keep the end of the line, `>> /srv/films/log 2>&1 &`: PHP waits for whatever can still write to it, and your visitor would wait for the whole film. What goes wrong is in this file.

**4. In the `crontab` of the administrator**, that `sudo crontab -e` opens, the backup of tonight waits until the one of yesterday is over. The socket is for `www-data` and for the administrator: from the `crontab` of anybody else, the backup would never start.

```text
0 3 * * * /usr/local/bin/few-at-a-time run /run/places/socket backup /usr/local/bin/backup.sh
```

The code that it ends with is that of your command, so a script sees no difference.

### In your project

**In one command:** [`cookbook add few-at-a-time`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-ipc
cargo add rustix --features process
```

**2. Copy [places.rs](few-at-a-time/places.rs) and [socket.rs](shared/socket.rs) in your folder `src`.** In `places.rs`, a place is an object that the server hands over, and that comes back when nobody has it any more:

```rust
/// The place of one program. It comes back when this disappears: the program let it go, ended, or was killed, and its line is closed.
struct Given {
    shared: Arc<Shared>,
    name: String,
}

impl Drop for Given {
    fn drop(&mut self) {
        if let Ok(group) = self.shared.lock().group(&self.name) {
            group.taken -= 1;
        }
        self.shared.changed.notify_all();
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod places;
mod socket;

use std::path::Path;
use std::process::Command;

use places::take;
```

**3. Take a place in your program**, and keep it as long as you work, as [main.rs](few-at-a-time/main.rs) does for a command. `few-at-a-time serve` is on, and gives the places:

```rust,ignore
let place = take(Path::new("places.sock"), "video")?;
let ended = Command::new("ffmpeg").args(["-i", "film.mov", "film.mp4"]).status()?;
drop(place); // it is free for the next one
```

If your program stops in the middle, its place is free at once, or when the command that it had started ends: the server sees that nobody has it any more.

### Good to know

- Start the service again whenever you like. The films that are being converted go on, and those who wait keep their turn. For its first two seconds, a server gives no place: those who had one before say so first. There are never four at once.
- Who leaves the queue is forgotten, and the next one goes up.
- A program that waits costs the service two files and two threads. The service asks the system for as many files as it needs, and takes a thousand programs at once, those that work and those that wait. Whoever comes after them waits at the door, for as long as it takes: nobody is sent away. A system that gives fewer files, as `ulimit -Hn` says, makes the door close sooner: 1,024 files are 500 programs.
- You kill `few-at-a-time run`, and not the command that it started? The command goes on, and its place stays taken until it ends. Only if the service starts again meanwhile is it forgotten, and one more command may run beside it.

## Read a large file once, for all your scripts

![One program reads the large file once and keeps it, and each order has the addresses of its postcode in four milliseconds.](ask-table/cover.svg)

**The situation.** You have a file of four million addresses, 162 MB, and a script that needs those of one postcode. It runs for each order, and each time it reads the whole file: 0.6 seconds with `grep`, a hundred times an hour, and more every month. A database would do, with its server, its password and its import every night. Here one program reads the file once and keeps it, and the scripts ask it: 4 milliseconds, the start of the program included.

**How it works.** The program keeps a list of the lines in alphabetical order. Those that start with `75011` are side by side in it, and it finds them as you find a name in a telephone book, without reading the others.

![One program reads a large file once, and the others have the lines that they need in milliseconds.](ask-table/drawing.svg)

### Try it

In one terminal, with the log of a web shop from the sample:

```sh
ask-table serve table.sock sample/access.log
```

In another one, what happened between ten and eleven on 14 July:

```sh
ask-table find table.sock 2026-07-14T10
```

It prints the lines that start so, all of them, in the order of the file, as `grep '^2026-07-14T10'` does:

```text
2026-07-14T10:05:09Z GET /cart 200 50 ms
2026-07-14T10:18:49Z GET /cart 200 152 ms
2026-07-14T10:31:05Z GET /products/76 200 132 ms
```

Any file will do, whose lines start with what you look for: a postcode, a reference, a name, a time. A strange byte in one of them changes nothing for the others, and each line comes as it is in the file, without the end of line of Windows when there is one.

### In your project

**In one command:** [`cookbook add ask-table`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-ipc
cargo add rustix --features process
```

**2. Copy [table.rs](ask-table/table.rs), [socket.rs](shared/socket.rs) and [counted.rs](../compact-encoding/shared/counted.rs) in your folder `src`**, in both programs: the one that has the file, and the one that asks. [An interface of your own](#an-interface-of-your-own), just below, goes through `table.rs` word by word.

At the top of your `main.rs`:

```rust,ignore
mod counted;
mod socket;
mod table;

use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use counted::counted;
use socket::{Caller, in_words, open_door, serve};
use table::{Table, find};

const PATIENCE: Duration = Duration::from_secs(10);
```

**3. Serve it from the program that has the data**, as in [main.rs](ask-table/main.rs). `note(x)` is our `println!("{x}")`. `warn(x)` is our `eprintln!("{x}")`. Ours stop nothing when nobody is there to read:

```rust,ignore
let table = Arc::new(Table::open(Path::new("year.log"))?);
let door = open_door(Path::new("table.sock"))?;
```

One thread looks at the file, and reads it again when somebody has written it. Another one, this one here, answers for ever:

```rust
let looking = Arc::clone(&table);
thread::spawn(move || {
    looking.keep_up_to_date(|read| match read {
        Ok(count) => note(format_args!("read again: {}", counted(count, "line"))),
        Err(error) => warn(format_args!("the lines of before stay: {error}")),
    })
});
serve(&door, "ask-table", || table.clone());
```

**4. Ask from the others.** Each line is given to a function of yours. It comes as bytes, `&[u8]`, since a log may hold any:

```rust,ignore
let table = Caller::new(Path::new("table.sock"), Some(PATIENCE))?;
let count = find(&table, "2026-07-14T10", |line| println!("{}", String::from_utf8_lossy(line)))
    .map_err(in_words)?;
println!("{count} lines start so");
```

### Good to know

- When the file is written again, the program reads it again a second after the end. The questions go on meanwhile, on the lines of before, and an answer that has begun is of one version to its last line. A log, which is written without an end, is read again every ten seconds. A file that was taken away, and that is not back after ten seconds, is told once by `serve`: the lines of before go on answering.
- A long answer goes in pieces of 1 MB, and the first lines are there at once. One message of this crate has 64 MB at most: do the same for your own large contents.
- The memory that it takes is that of the file, and sixteen bytes for each line: 171 MB for 108 MB and four million lines. A log that gets longer adds what is new, and no more. A file that another one replaces is there twice while the new one is read, since the questions still go to the old one.
- A thousand programs may ask at once, and those who come after wait for their turn.

## An interface of your own

**The situation.** Two programs of yours must talk: a window and the service behind it, a script and the program that has the data. You know what one asks and what the other answers. Here is how `table.rs` says it: a question with one text, the start of the lines, and an answer that comes in pieces, as bytes.

Both programs have the same file, `table.rs` here. It says, once for both, what can be asked, and where each value goes:

```rust
/// Any numbers will do, as long as both sides have the same ones.
const TABLE: InterfaceId = InterfaceId(0xb7c1_04d2_5e88_0004);
const FOUND: InterfaceId = InterfaceId(0xb7c1_04d2_5e88_0005);
/// To the table: which lines start with this text? It answers with an object, that has them.
const FIND: Method =
    Method { interface: TABLE, ordinal: 0, name: "find", execution: Execution::OnEventLoop };
/// To this object: the next lines, or nothing once there are none.
const NEXT: Method =
    Method { interface: FOUND, ordinal: 0, name: "next", execution: Execution::OnEventLoop };

/// Every message here has no number, and one thing: the text, the object, or lines. A file may hold any bytes, and lines come as they are.
const MESSAGE: StructSize = StructSize::new(0, 1);
const TEXT: PointerField = PointerField::new(0);
const OBJECT: PointerField = PointerField::new(0);
```

| Word | What it is |
| --- | --- |
| `InterfaceId` | the number of a kind of object. Draw one at random for each of yours |
| `Method` | one thing that you may ask of it: its place in the list, from 0, and its name, for the errors |
| `Execution::OnEventLoop` | it answers at once. For one that waits, or that works for long, take `OnItsOwnThread` |
| `StructSize::new(2, 1)` | a message with room for two numbers and one text |
| `DataField::<u64>::new(1, 0)` | its second number, which is 0 when nobody has written it |
| `PointerField::new(0)` | its first text, or bytes, a list, an object |

A number may be a `bool`, `u8`, `u16`, `u32`, `u64`, `i32`, `i64` or `f64`. **A small one counts its places in its own size**, so `DataField::<u32>::new(2, 0)` is in the second number, and not after it. This is the same room, `StructSize::new(2, 0)`, for each of them:

```text
u64  |           0           |           1           |
u32  |     0     |     1     |     2     |     3     |
u16  |  0  |  1  |  2  |  3  |  4  |  5  |  6  |  7  |
u8   |0 |1 |2 |3 |4 |5 |6 |7 |8 |9 |10|11|12|13|14|15|
```

**The side that answers** has a type of its own, with the trait `Capability`. The crate gives it each question, `call.params()`, and sends what it writes in `call.results()`:

```rust
impl Capability for Table {
    fn interface(&self) -> InterfaceId {
        TABLE
    }

    fn method(&self, ordinal: u16) -> Option<Method> {
        (ordinal == FIND.ordinal).then_some(FIND)
    }

    fn call(&self, call: &mut IncomingCall<'_>) -> Result<(), ExceptionInfo> {
        let start = call.params().pointer(TEXT).text()?;
        let lines = self.lines();
        let places = lines.find(start);
        let found = Found { lines, places, given: Mutex::new(0) };
        let root = call.results().init_root(MESSAGE)?;
        Ok(call.results().set_capability(root, OBJECT, Arc::new(found))?)
    }
}
```

An answer may be an object, as here: the caller then asks it for the lines, a piece at a time, and it goes away with them. When your answer is a text, the last line is `set_text(root, TEXT, "the answer")`, and for a number, `set(root, COUNT, 42)`. To say no, and why: `Err(ExceptionInfo::failed("there is no such customer"))`.

The caller may give this object back in a later question, an account that you opened for them for example. They write it with `params.set_remote(root, OBJECT, &account)`. You read it with `call.capability(&call.params().pointer(OBJECT))?`, which is `ParamCapability::Local(object)` when it is one of yours. To have your own type again, `let object: Arc<dyn Any + Send + Sync> = object;`, then `object.downcast::<Account>()`.

**The side that asks** writes the question, and reads the answer:

```rust
let answer = table.service.call(FIND, |params| {
    let root = params.init_root(MESSAGE)?;
    params.set_text(root, TEXT, start)
})?;
```

```rust
let piece = found.call(NEXT, |params| params.init_root(MESSAGE).map(|_| ()))?;
let lines = piece.read(|results| {
    let lines = results.pointer(LINES).data()?;
    Ok(lines.unwrap_or_default().to_vec())
})?;
```

**A `PointerField` holds one of these.** What one side writes, in a question or in an answer, the other reads with the word beside it:

| | Write | Read, after `.pointer(FIELD)` |
| --- | --- | --- |
| a text | `set_text(root, FIELD, "ana")` | `text()?` |
| bytes | `set_data(root, FIELD, &bytes)` | `data()?`, none when nothing was written |
| a list of bytes, or of texts as bytes | `set_data_list(root, FIELD, &items)` | `pointer_list()?`, then `data()?` on each |
| a list of numbers of 64 bits | `set_eight_byte_list(root, FIELD, &numbers)` | `eight_byte_list()?` |

A list is read item by item. Here somebody asks for the notes of Ana, and has their number and the list:

```rust
/// The items of a list, each as the bytes that it holds.
fn list_in(pointer: &PointerReader<'_>) -> Result<Vec<Vec<u8>>, WireError> {
    let mut items = Vec::new();
    // None when the other side wrote no list. An empty one is a list.
    if let Some(list) = pointer.pointer_list()? {
        for item in (0..list.len()).filter_map(|place| list.get(place)) {
            items.push(item.data()?.unwrap_or_default().to_vec());
        }
    }
    Ok(items)
}
```

```rust
let answer = service.call(NOTES_OF, |params| {
    let root = params.init_root(MESSAGE)?;
    params.set_text(root, NAME, name)
})?;
answer.read(|results| Ok((results.get(COUNT), list_in(&results.pointer(LIST))?)))
```

The other side wrote it in one line, `call.results().set_data_list(root, LIST, &notes)?`. Both are whole in [lists.rs](tests/lists.rs), which imports `PointerReader` from `bitcoin2050_ipc::wire::reader`.

**A message has 64 MB at most**, and a list that gets longer every day is there one day. The question is then an error for whoever asked, and the line goes on. Give what may get long in pieces from the first day, as `table.rs` does with `next`.

**Between the two**, [socket.rs](shared/socket.rs) opens the socket, and has a thread for each program that calls:

```rust
/// Answers for ever, a thread for each program that calls. `service` gives what each of them is served.
pub fn serve(door: &Door, name: &str, service: impl Fn() -> Arc<dyn Capability>) -> ! {
    let room = Arc::new(Room { free: Mutex::new(room_for_callers()), changed: Condvar::new() });
    loop {
        // Before somebody comes in: at the door, the system keeps those who wait in their order.
        let place = Room::enter(&room);
        let Ok((stream, _address)) = door.listener.accept() else {
            thread::sleep(TIME_BETWEEN_CALLS);
            continue;
        };
        let (service, settings) = (service(), ServerSettings::new(name));
        let answer = move || {
            let _ = serve_connection(stream, service, settings); // an error is a program that left in the middle of a word
            drop(place);
        };
        if thread::Builder::new().spawn(answer).is_err() {
            thread::sleep(TIME_BETWEEN_CALLS); // the system has no more threads: whoever called calls again
        }
    }
}
```

A program that calls costs two files, and a system gives few of them to a program that does not ask, 256 on a Mac. So `room_for_callers` asks for more, for a thousand programs. When they are all there, the next one waits at the door, and `Caller::new` does not take a service that is full for one that is gone.

Later, you want one value more? Give it the next number, and make the message larger. A program that was not built again goes on: it does not see what is new, and what it does not send is 0, or an empty text. Never give the number of a value to another one: the two sides would misread each other without an error.

## Share settings between programs

![Somebody chooses the dark theme in one window, and the four other programs have it at once.](settings-daemon/cover.svg)

**The situation.** Your product is five programs: a window, an icon, a service that prints, two more. Somebody chooses the dark theme in the window, and the four others stay white until they are started again. So each reads the same file every second, and one day two of them write it at the same moment, and it is empty. Here one program holds the file, and the others are told.

**How it works.** A program that wants to hear of a change asks "what is the theme, once it is no longer `dark`?", and the daemon answers when it changes. Nobody asks every second, and everybody knows at once.

![One program changes a setting, and the others have it at once.](settings-daemon/drawing.svg)

### Try it

In one terminal:

```sh
settings-daemon serve settings.sock settings.txt
```

In a second one:

```sh
settings-daemon watch settings.sock theme
```

In a third one:

```sh
settings-daemon set settings.sock theme dark
settings-daemon set settings.sock theme light
settings-daemon get settings.sock theme
```

The second terminal shows `dark`, then `light`, at the moment of each change, and `settings.txt` holds `theme=light`. Change this file by hand if you like: put `theme=blue` with an editor, and the second terminal shows `blue`.

### In your project

**In one command:** [`cookbook add settings-daemon`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-ipc
cargo add rustix --features process
```

**2. Copy [settings.rs](settings-daemon/settings.rs), [socket.rs](shared/socket.rs), [whole_file.rs](shared/whole_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The daemon calls none of the others: one that wants to hear of a change asks, and the answer waits for the change. Such a method runs on a thread of its own, and hears when its caller has left:

```rust
/// The setting once its version is no longer `known_version`, or after the longest wait, or once nobody waits any more.
fn read(&self, name: &str, known_version: u64, caller: &Cancellation) -> Setting {
    let shared = Arc::clone(&self.0);
    caller.add_waker(Arc::new(move || {
        drop(shared.lock()); // whoever waits has looked, or will look after this
        shared.changed.notify_all();
    }));
    let is_too_early = |known: &mut Known| {
        known.setting(name).version == known_version && !caller.is_canceled()
    };
    let waited = self.0.changed.wait_timeout_while(self.0.lock(), LONGEST_WAIT, is_too_early);
    let (known, _) = waited.unwrap_or_else(PoisonError::into_inner);
    known.setting(name)
}
```

Do both in a method of yours that waits: say what wakes it, then look at `is_canceled` before each wait. A caller may have left before you had said anything: nobody would wake this thread, and it would sleep until the end of the longest wait.

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod settings;
mod socket;
mod whole_file;

use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use settings::{Settings, UNKNOWN_VERSION, read, set, watch};
use socket::{Caller, in_words, open_door, serve};
```

**3. In the program that holds the settings**, a thread that serves them, as in [main.rs](settings-daemon/main.rs), and another one that looks at the file every second, for those who change it by hand:

```rust,ignore
let settings = Arc::new(Settings::open(Path::new("settings.txt"))?);
let door = open_door(Path::new("settings.sock"))?;
let looking = Arc::clone(&settings);
thread::spawn(move || {
    looking.look_at_the_file(|mistake| {
        eprintln!("{mistake}; until it is corrected, nothing changes");
    })
});
serve(&door, "settings-daemon", || settings.clone());
```

**4. In each of the others**, the same files, and one function for each thing. `set` writes a setting, and `read` gives one, with its version:

```rust,ignore
let daemon = Caller::new(Path::new("settings.sock"), Some(Duration::from_secs(10)))?;
set(&daemon, "theme", "dark").map_err(in_words)?;
let theme = read(&daemon, "theme", UNKNOWN_VERSION).map_err(in_words)?;
println!("{}", theme.value);
```

`watch` gives each new value to a function of yours, for ever: give it a thread. When the daemon is started again, it calls it again by itself:

```rust,ignore
let trouble = |reason| eprintln!("{reason}: calling the daemon again");
watch(Path::new("settings.sock"), "theme", |value| println!("{value}"), trouble);
```

### Good to know

- A setting is on the disk before `set` comes back. A power cut leaves the old file or the new one, never half of one.
- The file keeps its rights, even when somebody removes it and the program writes it again. When there is a password in it, `chmod 600 settings.txt`, once.
- Your comments stay, lines that start with `#`, and so does the order of the lines.
- What you write in the file by hand counts as what a program sets, and `theme = blue` is the same as `theme=blue`. A mistake in it, a line without `=` or a name that is there twice, is told with its number, and nothing is written over it until you have corrected it.
- Take the line away, and nobody has set the theme any more: those who watch it are told an empty text.
- You remove the file by mistake? The daemon still has everything, and writes it again at the next change.
- A second daemon on the same file, or on the same socket, is refused: each would write over what the other keeps.
- A thousand programs may watch at once, and each costs the daemon two files and two threads.
- Who watches is told the last value. When something changes ten times in a millisecond, they may see the last change alone.
- A value is one line of text.

## Before the recipes for a Bitcoin node

The five that follow talk to a node through the socket that it opens itself. `regtest` is a Bitcoin network that your computer plays alone, where blocks are worth nothing: try them there first. This starts a node on it. The program `bitcoin` is in the download of the node since version 30, beside the one that you know, which refuses `-ipcbind`:

```sh
bitcoin -m node -regtest -ipcbind=unix -fallbackfee=0.0001
```

In another terminal, make a wallet, and 101 blocks that pay it:

```sh
bitcoin rpc -regtest createwallet savings
bitcoin rpc -regtest -rpcwallet=savings -generate 101
```

The place of the socket depends on the system, and the commands below have that of Linux:

| | On regtest | On the main network |
| --- | --- | --- |
| Linux | `~/.bitcoin/regtest/node.sock` | `~/.bitcoin/node.sock` |
| macOS | `"$HOME/Library/Application Support/Bitcoin/regtest/node.sock"`, with its quotation marks: there is a space in it | `"$HOME/Library/Application Support/Bitcoin/node.sock"` |
| a node with `-datadir=/srv/node` | `/srv/node/regtest/node.sock` | `/srv/node/node.sock` |

Whoever opens this socket can do all that the node can, spending included: leave it in the folder of the node, for you alone.

## Run a command at each new block

![At each new block, the node says it and your phone rings, instead of a script that asks every ten seconds.](run-on-block/cover.svg)

**The situation.** You want a message on your phone at each block, or your page of statistics made again, or your payments checked. A script that asks the node every ten seconds is late half of the time, and fills the log of the node. Here the node says it, and your command runs, with the height and the hash.

![At each new block of your node, your own command runs.](run-on-block/drawing.svg)

### Try it

With `echo` in the place of your command:

```sh
run-on-block ~/.bitcoin/regtest/node.sock echo
```

You see what your command would receive:

```text
up 118 6a0fe32da3ba0d48b4ca55f6e98c5a7aa8fe5466525f14c9efc625a2b4512583
block 119 3196db0807bdbe06b6a7075d4448ea7838ac5920dc03ab5a18a594f02fcea9b2
block 120 366f98660ef5afcb8538922896466f292e3393f326d1011dcc221afccd26ed7e
block 121 5689b12f03c98c66aa5c40a3ed310560da7033ef7efa694c9cd6a0ecd75db50d
block 122 5611dd35aad5e6bb5dbb83e3f23057a77020c59ca068250c13b6ac982564632a
down it stops
```

A script that sends you a message, `new-block.sh`, reads them as its arguments:

```text
#!/bin/sh
tell() { curl -s --max-time 20 -d "$1" https://ntfy.example/my-node; }
case "$1" in
    block) tell "block $2" ;;
    up) tell "the node is here, at block $2" ;;
    down) tell "the node is gone: $2" ;;
esac
```

```sh
run-on-block ~/.bitcoin/node.sock ./new-block.sh
```

### In your project

**In one command:** [`cookbook add run-on-block`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate**, with `cargo add bitcoin2050-ipc`.

**2. Copy [blocks.rs](run-on-block/blocks.rs) in your folder `src`.** It is short:

```rust
use std::path::Path;
use std::thread;
use std::time::Duration;

use bitcoin2050_ipc::node_client::NodeConnection;
use bitcoin2050_ipc::rpc::client::ClientError;

/// How long the node may take to answer. A node that is frozen closes nothing: only this tells.
const PATIENCE: Duration = Duration::from_secs(10);
/// The node answers after a minute even without a block, which shows that it is still there.
const LONGEST_WAIT_MS: f64 = 60_000.0;
pub const PAUSE_BEFORE_CALLING_AGAIN: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum News {
    /// The node is there, and this is its last block.
    Up {
        height: i32,
        hash: String,
    },
    Block {
        height: i32,
        hash: String,
    },
    /// The node is gone, for this reason. It is called again until it comes back.
    Down {
        reason: String,
    },
}

/// Follows the node behind this socket for ever, and gives what happens to `tell`.
pub fn watch(socket: &Path, mut tell: impl FnMut(&News)) -> ! {
    let mut is_down = false;
    loop {
        let ended = follow(socket, |news| {
            is_down = false;
            tell(news);
        });
        // A node that is away for an hour is one piece of news, and not one each second.
        if !is_down {
            let reason = ended.map_or_else(|error| error.to_string(), |()| "it stops".to_owned());
            tell(&News::Down { reason });
            is_down = true;
        }
        thread::sleep(PAUSE_BEFORE_CALLING_AGAIN);
    }
}

/// Tells each new block, until the node stops.
fn follow(socket: &Path, mut tell: impl FnMut(&News)) -> Result<(), ClientError> {
    let node = NodeConnection::connect_within(socket, "run-on-block", PATIENCE)?;
    let mining = node.make_mining()?;
    // Of no block: the node answers at once with its last one.
    let mut known_hash = vec![0; 32];
    let mut is_first = true;
    while let Some(block) = mining.wait_tip_changed(&known_hash, Some(LONGEST_WAIT_MS))? {
        if block.hash == known_hash {
            continue; // a minute without a block
        }
        let (height, hash) = (block.height, block.shown_hash());
        tell(&if is_first { News::Up { height, hash } } else { News::Block { height, hash } });
        (known_hash, is_first) = (block.hash, false);
    }
    Ok(())
}
```

At the top of your `main.rs`:

```rust,ignore
mod blocks;

use std::path::Path;

use blocks::{News, watch};
```

**3. Call it**, on a thread of its own if your program does something else:

```rust,ignore
watch(Path::new("/home/me/.bitcoin/node.sock"), |news| match news {
    News::Up { height, hash } => println!("the node is there, at block {height}: {hash}"),
    News::Block { height, hash } => println!("block {height}: {hash}"),
    News::Down { reason } => eprintln!("{reason}: calling the node again"),
});
```

[main.rs](run-on-block/main.rs) runs your command there, with the height and the hash.

### Good to know

- When several blocks come together, or while your command runs, you hear of the last one: compare its height with the one before.
- A node that is frozen closes nothing and says nothing. So the node answers once a minute at least, and ten seconds later without an answer you are told `down`.
- The next block waits until your command has finished. Give a limit to what may wait for ever, as `--max-time` above, and start what is long in the background.

## Give any command to a node

![A script asks the node for the balance through a file of the machine, without a password that changes at each start.](node-command/cover.svg)

**The situation.** A script reads the balance of the shop every hour. It goes through HTTP, with a password in a file that the node writes again at each start, and one night it reads the old one. Through the socket there is no password, and no port that another program could reach.

![Any question goes to the node through a file of the machine, without a password.](node-command/drawing.svg)

### Try it

```sh
node-command ~/.bitcoin/regtest/node.sock getblockhash 113
```

```sh
node-command ~/.bitcoin/regtest/node.sock -wallet=savings getbalances
```

Text comes without quotes, ready for a script, and the rest on several lines:

```text
643fcf553d9d89d42492de7e284a9e2143f118b49fe32d400cc0d7425ac0a1eb
```

```text
{
  "mine": {
    "trusted": 0.00000100,
    "untrusted_pending": 0.00000000,
    "immature": 150.00000000,
    "nonmempool": 0.00000000
  },
  "lastprocessedblock": {
    "hash": "5611dd35aad5e6bb5dbb83e3f23057a77020c59ca068250c13b6ac982564632a",
    "height": 122
  }
}
```

### In your project

**In one command:** [`cookbook add node-command`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The feature of `serde_json` keeps the text of a number:

```sh
cargo add bitcoin2050-ipc
cargo add serde_json --features raw_value
```

**2. Copy [command.rs](node-command/command.rs) in your folder `src`.** Amounts are the trap here. Read as an ordinary number, `0.00000100` comes out as `1e-6`, and a script that compares it is wrong. So the answer stays as the node wrote it:

```rust
let text = node.execute(&request.to_string(), &address, "")?;
// The parts of the answer stay as text: read as a number, `0.00000100` would become `1e-6`.
let answer: BTreeMap<String, Box<RawValue>> = serde_json::from_str(&text)?;
let part = |name: &str| answer.get(name).map_or("null", |part| part.get());
```

The other trap is a word that looks like a number and is a text: a label `2026`, a password `1234`. The node refuses it before it does anything, and says which one it is. It is sent again as text:

```rust
let answer = match self.ask(node, &arguments)? {
    Err(refusal) if refusal.starts_with(WRONG_TYPE) => {
        // A label or a password may look like a number, `2026`. The node says which: they are sent again as text.
        for place in expected_as_text(&refusal) {
            if let Some(word) = self.arguments.get(place) {
                arguments[place] = Value::from(word.as_str());
            }
        }
        self.ask(node, &arguments)?
    }
    answer => answer,
};
```

At the top of your `main.rs`:

```rust,ignore
mod command;

use std::error::Error;
use std::path::Path;
use std::time::Duration;

use bitcoin2050_ipc::node_client::NodeConnection;

use command::Command;

const PATIENCE_FOR_AN_ANSWER: Duration = Duration::from_secs(600);
const PATIENCE_FOR_A_HELLO: Duration = Duration::from_secs(10);
```

**3. Call it.** This is `ask`, of [main.rs](node-command/main.rs):

```rust
fn ask(socket: &str, words: &[&str]) -> Result<String, Box<dyn Error>> {
    let command = Command::read(words)?;
    let node =
        NodeConnection::connect_within(Path::new(socket), "node-command", PATIENCE_FOR_A_HELLO)
            .map_err(|error| format!("{socket}: {error}"))?;
    let commands = node.make_rpc()?;
    node.set_patience(Some(PATIENCE_FOR_AN_ANSWER));
    command.give_to(&commands)
}
```

```rust,ignore
let hash = ask("/home/me/.bitcoin/node.sock", &["getblockhash", "113"])?;
```

### Good to know

- A word that looks like a number, `true` or a list is sent as one, unless the node wants a text there. Any other is sent as text.
- A password in a command stays in the history of your shell, and the other users of the machine see it in `ps` while the command runs.
- Some commands take minutes, `scantxoutset` for example: the program waits ten. A node that is frozen does not even say hello, and you know it after ten seconds.

## Know that your node is well

![The node of the shop stops on Friday, and the phone of its owner says so on Friday, instead of a customer on Monday.](node-health/cover.svg)

**The situation.** Your shop takes payments through a node. It stopped on Friday, and you heard of it on Monday, from a customer. Services such as Uptime Kuma or a load balancer can call an address every minute, and wake you up when the answer is not 200. The node has no such address. This program is one.

![A page says that the node is well, or why it is not.](node-health/drawing.svg)

### Try it

```sh
node-health ~/.bitcoin/regtest/node.sock 127.0.0.1:8080
```

In another terminal:

```sh
curl -i http://127.0.0.1:8080/health
```

A node that is well answers `200 OK`. Otherwise the answer is `503`, with the reason: `the node does not answer`, `the node is catching up`, `the node is alone: no peer`, `no block for 130 minutes`. For you, `http://127.0.0.1:8080/` shows the height, the peers and the payments that wait. It refuses the address of another machine, unless you say `--unprotected` first: nothing is encrypted, and anybody can read it then.

### In your project

**In one command:** [`cookbook add node-health`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**, with `cargo add bitcoin2050-ipc serde_json`.

**2. Copy [health.rs](node-health/health.rs) and [counted.rs](../compact-encoding/shared/counted.rs) in your folder `src`**, and decide in the first one what is worth waking somebody up for:

```rust
/// What is worth waking somebody up for.
pub fn check(&self) -> Result<(), String> {
    if self.is_catching_up {
        return Err(format!("the node is catching up, at height {}", self.height));
    }
    if self.peers == 0 {
        return Err("the node is alone: no peer".to_owned());
    }
    if self.block_age > LONGEST_TIME_WITHOUT_A_BLOCK {
        return Err(format!("no block for {} minutes", self.block_age.as_secs() / 60));
    }
    Ok(())
}
```

At the top of your `main.rs`:

```rust,ignore
mod counted;
mod health;

use std::net::TcpListener;
use std::path::Path;
```

**3. Call it.** `look` asks the node how it is at this moment, and `check` says what is worth waking somebody up for:

```rust,ignore
let socket = Path::new("/home/me/.bitcoin/node.sock");
let troubles = health::look(socket)?.check();
```

The page, as [main.rs](node-health/main.rs) serves it, has a thread for itself:

```rust,ignore
let listener = TcpListener::bind("127.0.0.1:8080")?;
health::serve(&listener, socket);
```

### Good to know

- Two hours without a block happen once in three years.
- The node is asked at each visit, so nothing on the page is old.
- A hundred visitors are answered at once, and those who come after them wait a few seconds: nobody is hung up on, which would look like a node that is dead. A line that asks nothing is closed after two seconds.
- The program answers this machine alone, and refuses another address. To open the page to others, put your web server in front, with its certificate and a password.

## Know at once when there is a better block to mine

![The node says when a better block is worth a change of work, so miners spend no second on an old one, and move for no small change.](follow-work/cover.svg)

**The situation.** You run a small pool. Each second that your miners spend on an old block is lost, and changing their work for ten satoshis of fees costs them more than it brings. The node knows both, the new block and the fees, and says when it is worth a change.

![The node says at once when there is a better block to mine, and why.](follow-work/drawing.svg)

### Try it

```sh
follow-work ~/.bitcoin/regtest/node.sock 1000
```

A new block, then a payment that waits for the next one:

```text
new block: after 613ee2fc3fe2534eedfede88f6f9d30c3f03d85bcd9a52058fee82c51cae9920, 0 transactions, 0 satoshis
better fees: after 613ee2fc3fe2534eedfede88f6f9d30c3f03d85bcd9a52058fee82c51cae9920, 1 transaction, 1410 satoshis
```

The number is how many more satoshis are worth a line: smaller fees add up until they are. On a test network, a third line may come, `easier block`: after twenty minutes without a block, the difficulty falls, on `testnet4` for example.

### In your project

**In one command:** [`cookbook add follow-work`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**, with `cargo add bitcoin2050-ipc bitcoin2050-primitives`.

**2. Copy [work.rs](follow-work/work.rs) in your folder `src`.** The wait happens inside the node:

```rust
pub fn follow_on(
    node: &NodeConnection,
    fees_sats: i64,
    mut see: impl FnMut(Reason, &Work, &BlockTemplateClient),
) -> Result<(), Box<dyn Error>> {
    let mut template = block_to_mine(&node.make_mining()?)?;
    let (mut work, mut bits) = work_of(&template)?;
    see(Reason::FirstWork, &work, &template);
    let options =
        WaitOptions { timeout_ms: Some(LONGEST_WAIT_MS), fee_threshold_sats: Some(fees_sats) };
    loop {
        // Nothing after a minute without a better block, or when the node stops: then the next call is an error.
        let Some(better) = template.wait_next(options)? else {
            template.get_block_header()?;
            continue;
        };
        let (better_work, better_bits) = work_of(&better)?;
        let new_fees_sats = better_work.fees_sats.saturating_sub(work.fees_sats);
        let reason = if better_work.previous_block != work.previous_block {
            Reason::NewBlock
        } else if new_fees_sats > 0 && new_fees_sats >= fees_sats {
            Reason::BetterFees
        } else if better_bits != bits {
            Reason::EasierBlock
        } else {
            // On a test network, when the last block is old, a node answers each second: small fees add up until they are worth a change.
            continue;
        };
        see(reason, &better_work, &better);
        (template, work, bits) = (better, better_work, better_bits);
    }
}
```

At the top of your `main.rs`:

```rust,ignore
mod work;

use std::path::Path;
use std::thread;
use std::time::Duration;

use work::{Work, follow};
```

**3. Call it**, and give the template to your miners in the place of the line that is printed. 1,000 is how many more satoshis are worth a change. `follow` comes back when the node is gone: call it again, as [main.rs](follow-work/main.rs) does.

```rust,ignore
loop {
    let ended = follow(Path::new("/home/me/.bitcoin/node.sock"), 1_000, |reason, work, _template| {
        let Work { previous_block, transaction_count, fees_sats } = work;
        println!("{reason}: after {previous_block}, {transaction_count} transactions, {fees_sats} satoshis");
    });
    if let Err(error) = ended {
        eprintln!("{error}: calling the node again");
    }
    thread::sleep(Duration::from_secs(1));
}
```

### Good to know

- Too low a number, and your miners change their work all the time.
- When the node restarts, the program says it, calls again, and starts with `first work`.

## Mine on the blocks that a node prepares

![The node prepares a block and your own computer finds its number, on a test chain; when another block comes first, you start again.](solo-miner/cover.svg)

**The situation.** You want to understand mining by doing it, or to write a miner for machines that you have. The node prepares the block. What is left is yours: the transaction that pays you, the root, the number to find, and giving the block back in time. On a test chain, your processor finds one at once.

![The node prepares a block; you look for the number, and give the block back.](solo-miner/drawing.svg)

### Try it

```sh
solo-miner ~/.bitcoin/regtest/node.sock regtest <your address> 2
```

It says when the node takes a block, and when it leaves one for a better one:

```text
block 643fcf553d9d89d42492de7e284a9e2143f118b49fe32d400cc0d7425ac0a1eb accepted
better work: starting again
block 5f0dabd1958813f34d2ed4a3e9a37ba4ba3732a5a48fcf9eb41adad268c314e1 accepted
```

### In your project

**In one command:** [`cookbook add solo-miner`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**, with `cargo add bitcoin2050-ipc bitcoin2050-primitives bitcoin2050-consensus`. The last one is under the GNU AGPL: whoever receives your program, or uses it over a network, may ask for its source.

**2. Copy [miner.rs](solo-miner/miner.rs) in your folder `src`.** The heart of it:

```rust
/// Searches a nonce for the block of `template`, and gives the block to the node.
pub fn mine(
    template: &BlockTemplateClient,
    network: &NetworkParameters,
    payout: &[u8],
    better_work: &Receiver<()>,
) -> Result<Outcome, Box<dyn Error>> {
    let coinbase = coinbase_paying(&template.get_coinbase_tx()?, payout)?;
    let mut header = BlockHeader::decode_exact(&template.get_block_header()?)?;
    header.merkle_root = merkle_root(&coinbase, &template.get_coinbase_merkle_path()?)?;
    for nonce in 0..=u32::MAX {
        if nonce % NONCES_PER_BATCH == 0 {
            match better_work.try_recv() {
                Ok(()) => return Ok(Outcome::BetterWork),
                Err(TryRecvError::Disconnected) => return Err("the node is gone".into()),
                Err(TryRecvError::Empty) => {}
            }
        }
        header.nonce = nonce;
        if check_proof_of_work(&header, network).is_ok() {
            return submit(template, &header, &coinbase);
        }
    }
    Ok(Outcome::NoNonceLeft)
}
```

At the top of your `main.rs`:

```rust,ignore
mod miner;

use std::path::Path;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use bitcoin2050_consensus::NetworkParameters;
use bitcoin2050_ipc::node_client::NodeConnection;
use bitcoin2050_primitives::address::{AddressPrefixes, decode_destination};

use miner::{Outcome, mine, new_template, watch};
```

**3. Call it.** While one client searches, another one waits for better work, because the calls of a client follow each other. As in [main.rs](solo-miner/main.rs), for one block on `regtest`:

```rust,ignore
let payout = decode_destination("bcrt1q…", &AddressPrefixes::REGTEST)?.script_pubkey();
let socket = Path::new("/home/me/.bitcoin/regtest/node.sock");
let node = NodeConnection::connect_within(socket, "my-miner", Duration::from_secs(10))?;

let watched = new_template(&node.make_mining()?)?;
let (sender, better_work) = channel();
thread::spawn(move || watch(watched, &sender));

let mining = node.make_mining()?;
loop {
    let template = new_template(&mining)?;
    match mine(&template, &NetworkParameters::REGTEST, &payout, &better_work)? {
        Outcome::Accepted(header) => break println!("block {} accepted", header.block_hash()),
        Outcome::BetterWork | Outcome::CameSecond | Outcome::NoNonceLeft => {} // again, on a new template
    }
}
```

### Good to know

- On the main network a processor would search for centuries: there, send the header to your machines in the place of the loop.
- Two miners find a block at the same moment, and the node keeps the one that came first: the other one says `another block came first: starting again`, and goes on.
- Your mark in the block, `/my-miner/`, is a constant at the top of `miner.rs`.
