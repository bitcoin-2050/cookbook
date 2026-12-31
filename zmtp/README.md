# Let programs talk: ten programs with zmtp

A web site tells the workshop that an order was paid, ten shops have the new price a second after you save it, a sensor in the cellar rings a bell in the kitchen. ZeroMQ is how many programs pass such messages, whatever their languages, and the crate [`bitcoin2050-zmtp`](https://github.com/bitcoin-2050/zmtp) speaks it in plain Rust, without a C library. Your devices speak MQTT? That is another language, that goes through a broker: nothing here speaks it. [sensor-hub](#bring-the-measures-of-many-sensors-to-your-screens) does the same work without one.

**Its speed**: the crate reads short messages 3.3× faster than `zeromq`, the other one in plain Rust. [All the measures](#how-fast), and [those of the crate](https://github.com/bitcoin-2050/zmtp).

**Against a quantum computer**: the seven programs that go from one machine to another share a key of 256 bits, that they never send. Without its file, a session stays closed, even to a quantum computer that would break X25519. If the file is stolen one day, such a computer would open the sessions recorded before. Where your keys sit in boxes in the street, take [a call](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else) that uses ML-KEM too.

## Before you start

**You want one of them alone?** [`cookbook take publish`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-zmtp
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name: `publish`, `sensor-hub`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

## What do you have?

| You have | Take | In thirty years |
| --- | --- | --- |
| programs of one machine, in several languages | [publish](#tell-every-program-of-a-machine-what-just-happened) | stays on the machine |
| something that happens, to show in a web page | [live-page](#show-it-in-a-web-page-as-it-happens) | stays on the machine |
| a publisher on one machine, and listeners on another | [carry-news](#listen-from-another-machine) | closed |
| many devices that measure, and screens that show | [sensor-hub](#bring-the-measures-of-many-sensors-to-your-screens) | closed |
| a list of prices that every shop must have | [price-table](#keep-the-same-prices-in-every-shop) | closed |
| logs on ten machines, and nowhere to read them all | [collect-logs](#bring-every-log-to-one-place) | closed |
| one stock, sold by a shop and by a web site | [stock-service](#sell-from-two-places-without-selling-twice) | closed |
| a thousand files to convert, and several computers | [share-work](#share-a-night-of-work-between-your-computers) | closed |
| a game, or anything where all see all move | [game-server](#show-every-player-where-the-others-are) | closed |
| a Bitcoin node | [watch-node](#hear-of-blocks-and-transactions-for-days) | stays on the machine |

Closed, for somebody who records everything today and has a quantum computer then, as long as the file of the key stays yours: [what it rests on](#give-a-key-to-each-machine).

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| bring a log of 46 MB to another program, encrypted, each 256 KB written down to the disk | 1.04 s | 0.49 s |
| hear 5 million messages of 32 bytes from another program | **0.10 s**, instead of 1.94 s with libzmq, in C | 0.22 s |
| hear a million messages of 1 KB from another program | **0.11 s**, instead of 0.41 s with libzmq, in C | 0.22 s |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py zmtp`. It builds what it needs.

## Who can listen, who can speak

ZeroMQ sends everything as it is. On one machine that is fine: `publish`, `live-page` and `watch-node` stay there, and refuse the address of another machine, unless you say `--unprotected` first: anybody can read them then. Between two machines, whoever holds a cable or a Wi-Fi in the middle could read your orders, and send some. So the seven others seal what they say, in both directions: nobody on the way can read it, nor change it. `try` shows you what a stranger gets. Here is the one of `stock-service`:

```sh
stock-service try
```

```text
the site asks for lamps: 10 left
somebody holds the cable, and looks for "lamp": nothing
they change a message: the line ends, a message was changed on the way, or is not from the other end
they send one twice: the line ends, a message came twice
they take one away: the line ends, a message was taken on the way
they send one of their own: the line ends, a message was changed on the way, or is not from the other end
they call with a key of their own: not let in, this is not the key of web
four orders of one lamp, each asked twice: done, lamp: 6 left
the number of the first one, for other goods: order-1 was already used, for something else
```

Whoever holds the cable can cut it, or slow it for a while, and that is all that is left to them. A message that they change, take, move or send twice ends the line at once, at the end that reads it. The program calls again, and goes on from what the other end has: nothing is missing in between, and nothing is done twice. Under its seal, each message says when it left. If they come later and later, the line ends too, or a screen could show the evening all night long: after five seconds for a game, fifteen for a measure, ten minutes for a film.

### Give a key to each machine

Each machine, or each person, has a key of its own: 32 bytes taken at random, in a file whose name says whose it is. On the machine that the others call:

```sh
stock-service new-key sellers web
```

```text
sellers/web.key: copy it to web, and keep it here
```

Copy the file to the other machine with `scp`, or on a USB stick, never by mail. Everybody whose key is in the folder may come in. A machine is stolen, or somebody leaves the company? Remove their file: they are out within ten seconds, even if they only listen, and the others notice nothing. To give them a new key, `new-key` again.

One key holds sixteen lines at most at the same time. One more, and the oldest of them ends. So whoever steals a key can speak in the name of that machine until you remove its file, and takes no line from the others. The machine itself still comes in, and the program that they all call says whose key it is:

```text
kitchen has 16 lines open, and its oldest one ends
```

You see this line, and nobody was robbed? Then more than sixteen programs share a key: give each machine its own.

At each call, both ends draw random numbers and make new keys out of them (X25519, RFC 7748), and each message is sealed with ChaCha20-Poly1305 (RFC 8439). So somebody who records everything, and finds the key file a year later, still reads nothing. What the cable shows: the name of the file, `web`, how long each message is, and when it goes.

The key in the file is 32 random bytes that the programs never send: without it, a session stays closed, even to a quantum computer that would break X25519. If the file is stolen one day, only X25519 protects the sessions recorded before, and such a computer would open them. The few words that open a call, here the name of the service, are open to the thief at once.

So the file is what you guard. Make a new key each year, and remove the old one at both ends: whoever steals the new one reads nothing of the years before. Where a key is easy to steal and what it closes counts for long, take [a call](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else) that uses ML-KEM too: whoever steals its keys one day opens none of the calls that were recorded. **Why not here too?** The key that you carried by hand does this work already, for whoever does not have its file. And most of the time a thief who has it stands in front of the machine where the logs, the prices or the stock are: they need no recording. ML-KEM would ask for one more crate, and 2.3 KB more at each call.

### In your project

These recipes share a few files. Copy these five in your folder `src`: [link.rs](shared/link.rs), the connection; [sealed.rs](shared/sealed.rs) and [session.rs](shared/session.rs), what seals it; [key_files.rs](shared/key_files.rs), the keys, and [held_file.rs](../zstd/shared/held_file.rs), that it needs. Then the crates:

```sh
cargo add bitcoin2050-zmtp bitcoin2050-timed-stream getrandom
cargo add chacha20poly1305@0.11 --no-default-features --features alloc,zeroize
cargo add curve25519-dalek@5.1 --no-default-features --features zeroize
cargo add zeroize@1.8 --no-default-features --features alloc
cargo add hkdf@0.13 sha2@0.11
```

And at the top of `main.rs`, when you write a program of your own. Each recipe below gives the whole top of its file, these lines included:

```rust,ignore
extern crate alloc;

mod held_file;
mod key_files;
mod link;
mod sealed;
mod session;
```

In our own `main.rs`, some of these lines have a `#[path = "../shared/link.rs"]` above them, because the ten programs share one folder. In your project all the files are side by side in `src`, and you do not need it.

Two functions of `link.rs` begin everything, on the machine that the others call: `new_key_for("sellers", "web")` makes the key of a machine, in the file `sellers/web.key`, and `listen_on("0.0.0.0:7100", keys)` opens the door, once there is a key in the folder.

From there you can write programs of your own. [service.rs](stock-service/service.rs), of the shop that sells from two places, shows all that there is to know. Both ends share a `Line`: the name of the service, the largest message, how long an end may be silent, and where to write who was refused and who is gone. The end that answers calls `serve`, with the folder of the keys:

```rust
pub fn line(report: Report) -> Line {
    let (largest_bytes, longest_silence) = (LARGEST_MESSAGE_BYTES, LONGEST_SILENCE);
    let longest_delay = LONGEST_DELAY;
    Line { purpose: "stock-service 1", largest_bytes, longest_silence, longest_delay, report }
}

/// Answers those whose key is in the folder, for ever.
pub fn serve(line: &Line, listener: &TcpListener, keys: &Path, stock: Stock) -> ! {
    let stock = Mutex::new(stock);
    line.serve(listener, keys, move |name, client| answer_one(name, client, &stock))
}
```

The end that asks calls `line.call(address, key_file)`. Both get a `Link`:

- `say(&[b"take", b"order-1"])` sends a message, in as many parts as you like.
- `hear()` gives the next one, however long it takes: each end says by itself that it is there. `None` is the goodbye of the other end: everything has come. An error is the end of the line. What came before it is all that was said before it, in its order. With `hear_within(time)`, you wait for so long and no longer.
- `hang_up()` says goodbye, and waits for theirs: then they have heard everything. At the end that answers, `serve` does it when your function comes back. If it comes back with an error, the other end reads why.

`say` tells you that a message left, and not that it arrived. What must not be lost gets an answer, as here. When the line ends before the answer, call again and say it again, with a number, so that the other end knows it when it has it already.

`for_ever`, in [again.rs](shared/again.rs), calls again by itself: after one second, then two, four, a minute at most, while nobody lets you in. A line that held for ten seconds was a good one, and the next call leaves after a second.

Two of these recipes in one project? `cookbook add` gives each of them its own `link.rs`, and the `Line` of one is not that of the other. To have both on one line, copy the files by hand, once.

### Let it run for months

On Linux, a small file starts a program with the machine, and again if it stops. For `sensor-hub`, `/etc/systemd/system/sensor-hub.service`:

```text
[Unit]
Description=The measures of the greenhouse
After=network-online.target

[Service]
ExecStart=/usr/local/bin/sensor-hub serve 0.0.0.0:5557 /etc/sensor-hub/sensors 0.0.0.0:5558 /etc/sensor-hub/screens
User=sensor-hub
Restart=always
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
```

```sh
sudo cp target/release/sensor-hub /usr/local/bin/
sudo useradd --system sensor-hub
sudo chown -R sensor-hub /etc/sensor-hub
sudo systemctl enable --now sensor-hub
journalctl -u sensor-hub -f
```

`0.0.0.0` means that other machines may call: open these ports in your firewall, for the addresses that you know if you can. The last command shows what the program says: who was refused, who is gone, and why.

Each line is one open file for the system, which allows a program 1,024 of them on most Linux, and 256 in a terminal of macOS. That is what `LimitNOFILE` is for. In a terminal, type `ulimit -n 1024` first. When there are too many, nobody new comes in, and the program says so: `a call could not be taken: Too many open files`.

## Tell every program of a machine what just happened

![A program says once that an order was paid, and all those that listen hear it; one that is switched off makes nobody wait.](publish/cover.svg)

**The situation.** Your shop runs on one server. Your program in Rust takes the orders. A script in Python prints the label, a third program in Go tells the workshop, and next month there will be a fourth. Today yours calls each of them, waits for each, and an order is stuck when the printer is off. With this, it says it once. Whoever listens hears it, and whoever is not there makes nobody wait.

**How it works.** These are messages between programs, over ZeroMQ: the one that speaks holds a socket `PUB`, and each one that listens calls it with a socket `SUB`. There is no server in the middle to install, as the broker of MQTT or of a message queue.

![One program says what happened, and all those who listen hear it.](publish/drawing.svg)

### Try it

In one terminal:

```sh
publish send 127.0.0.1:5556 orders
```

In two others:

```sh
publish listen 127.0.0.1:5556 orders
```

Type `1042: two lamps` in the first one. It answers `2 programs heard it`, and the two others show:

```text
orders: 1042: two lamps
```

A listener says how the topics that it wants start: `ord` hears `orders` too, and an empty text hears everything. Stop the first program and start it again: the listeners call until it is back.

### In your project

**In one command:** [`cookbook add publish`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-zmtp bitcoin2050-timed-stream
```

**2. Copy [publisher.rs](shared/publisher.rs) in your folder `src`.** It lets the listeners in, and gives each message to those who want it:

```rust
#[derive(Clone)]
pub struct Publisher(Arc<Mutex<News>>);

impl Publisher {
    /// Lets the listeners in from now on, a thread for each.
    pub fn open(listener: TcpListener) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Self::open_as(listener, now.as_nanos().to_string().as_bytes())
    }

    /// The same for one that says what another publisher says: `start` is a start of that one, or nothing when nobody knows it.
    pub fn open_as(listener: TcpListener, start: &[u8]) -> Self {
        let publisher = Self(Arc::new(Mutex::new(News { start: start.into(), ..News::default() })));
        let door = publisher.clone();
        thread::spawn(move || {
            loop {
                let Ok((stream, _address)) = listener.accept() else {
                    thread::sleep(PAUSE_AFTER_A_FAILED_CALL);
                    continue;
                };
                let publisher = door.clone();
                // An error is a listener who left, and nobody waits for them.
                thread::spawn(move || publisher.welcome(&Arc::new(stream)).map_err(|_| ()));
            }
        });
        publisher
    }

    /// Gives a message to those who listen to this topic, and says how many they are. It waits for nobody.
    pub fn publish(&self, topic: &str, message: &[u8]) -> Result<usize, TooLong> {
        let bytes = message.len().max(topic.len());
        if bytes > LARGEST_MESSAGE_BYTES {
            return Err(TooLong(bytes));
        }
        let mut news = self.lock();
        let counter = news.counters.entry(topic.to_owned()).or_default();
        let number = counter.to_le_bytes();
        *counter = counter.wrapping_add(1);
        Ok(news.tell(&[topic.as_bytes(), message, &number]))
    }
    // …
}
```

It imports:

```rust
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bitcoin2050_timed_stream::TimedReader;
use bitcoin2050_zmtp::{
    FrameReader, Ping, ReadFrameError, SocketType, Subscription, encode_message, shake_hands_as,
};
```

Each listener has a thread of its own, and a queue of 1,000 messages. One that reads too slowly, or any of them when you say thousands at once, finds its queue full and loses messages: the numbers tell it how many. The others wait for nobody.

**Call it where something happens.** Make one `Publisher` when your program starts, and keep it.

At the top of the `main.rs` of the publisher:

```rust,ignore
mod publisher;

use std::io::{BufRead, stdin};
use std::net::TcpListener;

use publisher::Publisher;
```

Here it publishes what you type:

```rust,ignore
let publisher = Publisher::open(TcpListener::bind("127.0.0.1:5556")?);
for line in stdin().lock().lines() {
    let heard = publisher.publish("orders", line?.as_bytes())?;
    println!("{heard} programs heard it");
}
publisher.finish(); // the last messages leave before the program ends
```

**3. Listen from any language.** In Python, after `pip install pyzmq`:

```python
import zmq

orders = zmq.Context().socket(zmq.SUB)
orders.connect("tcp://127.0.0.1:5556")
orders.subscribe("orders")
while True:
    topic, message, number = orders.recv_multipart()
    print(message.decode())
```

In PHP, Node, Go or C, it is the same: a `SUB` socket, `connect`, `subscribe`.

**4. Listen from Rust.** In the folder of the program that listens, type `cargo add bitcoin2050-zmtp bitcoin2050-timed-stream`, and copy [subscriber.rs](shared/subscriber.rs) in its `src`.

At the top of the `main.rs` of the listener:

```rust,ignore
mod subscriber;

use subscriber::Counters;

const LARGEST_MESSAGE_BYTES: usize = 64 * 1024;
```

Keep `counters` from one call to the next: it knows what was lost.

```rust,ignore
let mut counters = Counters::default();
let mut news = counters.call("127.0.0.1:5556", &["orders"], LARGEST_MESSAGE_BYTES)?;
while let Some(message) = news.next_message()? {
    if let Some(lost) = counters.lost_before(&message).in_words("message", "lost") {
        println!("({lost})");
    }
    println!("{}", message.text());
}
```

`None` is the end of the publisher. [again.rs](shared/again.rs) calls again when it comes back, as [main.rs](publish/main.rs) does.

### Good to know

- What was said before somebody came is gone for them, as on the radio. When each message counts, see [stock-service](#sell-from-two-places-without-selling-twice), which answers.
- The third part of a message is its number, for each topic. A listener that sees 7 after 4 knows that it lost two. `Counters` counts them from one call to the next: `(2 messages were lost)` is also what was said while the listener was away.
- What was lost after the last message that came shows with the next one alone: `0 lost` says nothing of the end. A publisher that may fall silent for long says something now and then, once a minute for instance, or how many messages it sent before it stops.
- A new topic may begin when the queue of a listener is full. Its first message has a place all the same, so the ones that are lost after it are counted too. When a topic began while the listener was away, nobody knows whether it is older than its first call: `(3 messages were lost if this topic began meanwhile)`. A publisher of another kind keeps no such place, and its new topics may begin at 3 without a word.
- A publisher that is started again counts from 0. Ours says which start it is, as the name of its ZeroMQ socket, so the count is right all the same. One of another kind says nothing. When it hangs up and is back, nobody knows, and both numbers are given: `(2 messages were lost, or 8 if it was started meanwhile)`.
- What a program had said just before it was killed, and that had not left yet, nobody counts.
- A message is any bytes. Ours show a letter that moves the cursor or clears the screen as a space: somebody else wrote it.
- A message has 64 KB at most. A longer one is refused before it leaves, or every listener would hang up on it. The other lines leave, and `publish send` ends with an error: a script that sends a file knows it.
- The address must be the one of this machine, unless you say `--unprotected` first, and then anybody can read what it says. For another machine, take [carry-news](#listen-from-another-machine).

## Show it in a web page, as it happens

![The tablet on the wall of the workshop shows an urgent order in the second when it is paid, and nobody reloads the page.](live-page/cover.svg)

**The situation.** The workshop has a tablet on the wall. Somebody reloads the page of the orders every two minutes, and the urgent one is seen late. Here the page stays open, and each order appears in the same second, on the tablet and on ten other screens.

**How it works.** The program listens to a ZeroMQ publisher. The browser keeps one connection open, and the messages go down it. That is all: no library in the page, and when the line is cut, or the program started again, the page calls again, says which line it had last, and gets those that came since.

![What a program says appears at once in every browser that has the page open.](live-page/drawing.svg)

### Try it

In two terminals:

```sh
publish send 127.0.0.1:5565 orders
```

```sh
live-page 127.0.0.1:5565 orders 127.0.0.1:8081
```

Open `http://127.0.0.1:8081/` in your browser, and type in the first terminal. Any ZeroMQ publisher will do in its place, a Bitcoin node too.

### In your project

**In one command:** [`cookbook add live-page`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zmtp bitcoin2050-timed-stream
```

**2. Copy [page.rs](live-page/page.rs) and [page.html](live-page/page.html) in your folder `src`**, with [subscriber.rs](shared/subscriber.rs) and [again.rs](shared/again.rs). This is the whole life of a visitor, in `page.rs`:

```rust
/// Lines go down this connection as they come, until the visitor leaves.
fn send_news(mut visitor: &TcpStream, board: &Board, mut next_line: u64) -> io::Result<()> {
    visitor.write_all(START_OF_THE_NEWS.as_bytes())?;
    loop {
        let (first, lines) = board.from(next_line, TIME_BETWEEN_SIGNS);
        if lines.is_empty() {
            visitor.write_all(b":\n\n")?; // nothing, in this language
            continue;
        }
        let mut events = BufWriter::new(visitor);
        if next_line > 0 && first > next_line {
            // A visitor on a slow line, or one who was away for long.
            let missed = match first - next_line {
                1 => "(1 message was missed)".to_owned(),
                count => format!("({count} messages were missed)"),
            };
            events.write_all(board.event(first - 1, &missed).as_bytes())?;
        }
        for (number, line) in (first..).zip(lines) {
            events.write_all(board.event(number, &line).as_bytes())?;
            next_line = number + 1;
        }
        events.flush()?;
    }
}
```

It imports:

```rust
use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
```

At the top of your `main.rs`:

```rust,ignore
mod again;
mod page;
mod subscriber;

use std::net::TcpListener;
use std::thread;

use page::Board;
use subscriber::Counters;

const LARGEST_MESSAGE_BYTES: usize = 64 * 1024;
```

**3. Call it.** One thread answers the visitors. The other fills the board, and calls the publisher again when it comes back:

```rust,ignore
let board = Board::default();
let shown = board.clone();
let listener = TcpListener::bind("127.0.0.1:8081")?;
thread::spawn(move || page::serve(&listener, &shown));
let mut counters = Counters::default();
again::for_ever("127.0.0.1:5556", |line| eprintln!("{line}"), || {
    let mut news = counters.call("127.0.0.1:5556", &["orders"], LARGEST_MESSAGE_BYTES)?;
    while let Some(message) = news.next_message()? {
        if let Some(lost) = counters.lost_before(&message).in_words("message", "lost") {
            board.add(format!("({lost})"));
        }
        board.add(message.text());
    }
    Ok(())
});
```

`board.add(…)` works from anywhere in your program: without ZeroMQ, you need `page.rs` and `page.html` alone. The whole program is in [main.rs](live-page/main.rs).

**4. Put it on your site.** The program answers this machine alone, when it is called `127.0.0.1` or `localhost`. Nginx, that has your certificate, lets the others in, with a password if you like. In the `server` block of your site:

```nginx
location /live/ {
    proxy_pass http://127.0.0.1:8081/;
    proxy_read_timeout 60s;

    # Leave these two lines out if the page is for everybody.
    auth_basic "Live";
    auth_basic_user_file /etc/nginx/live-page.users;
}
```

```sh
sudo sh -c 'printf "workshop:%s\n" "$(openssl passwd -apr1)" > /etc/nginx/live-page.users'
sudo nginx -t && sudo systemctl reload nginx
```

The first command asks for the password. The page is then at `https://my-site.example/live/`. Caddy gives the program the name of your site, where Nginx gives it its address: there, add `header_up Host {upstream_hostport}` in the `reverse_proxy`.

### Good to know

- Why the name counts: somebody who owns a site can make its name lead to 127.0.0.1 for an instant (DNS rebinding), and their page, open in a browser of this machine, would then read your orders. The browser says the name that it called, and any other than an address or `localhost` gets `421 Misdirected Request`.
- A message is shown as text: a customer who writes `<script>` in their name sees it written, and nothing runs.
- The program keeps the last 100 messages, and whoever opens the page sees them first. A screen that was away for longer is told how many it missed.
- When the program is started again it has no message, and the pages that are open get each new one from the first.
- 500 visitors at once, each with a thread that sleeps. One on a slow line holds nobody. Each is one open file for the system, which allows a program 1,024 of them on most Linux, and 256 in a terminal of macOS: type `ulimit -n 1024` there first.

## Listen from another machine

![The workshop in another town hears each order of the shop, and whoever listens on the way reads nothing.](carry-news/cover.svg)

**The situation.** The orders are published on the server of the site, and the workshop is in another town. You could open the ZeroMQ port to the internet: then everybody reads your orders, and a port that is open to all is found within the hour. Here two small programs hold the ends of a sealed line. On each side, your own programs speak plain ZeroMQ, in their language, to their own machine.

**In thirty years**: still closed, as long as the key file stays yours. Who has it, and a quantum computer that breaks X25519, opens what they recorded: see [what it rests on](#give-a-key-to-each-machine).

![What a publisher says goes sealed to another machine, where any program listens as if it were there.](carry-news/drawing.svg)

### Try it

```sh
carry-news try
```

```text
the workshop hears orders: two lamps
somebody holds the cable, and looks for "lamps": nothing
they change a message: the line ends, a message was changed on the way, or is not from the other end
they send one twice: the line ends, a message came twice
they take one away: the line ends, a message was taken on the way
they send one of their own: the line ends, a message was changed on the way, or is not from the other end
they call with a key of their own: not let in, this is not the key of workshop
the workshop called again each time, and hears orders: one chair, orders: a table, orders: a bed, orders: a sofa
```

Then for real, in four terminals: a publisher, the two ends, and a listener that calls its own side.

```sh
carry-news new-key machines workshop
publish send 127.0.0.1:5566 orders
```

```sh
carry-news give 127.0.0.1:5570 machines 127.0.0.1:5566
```

```sh
carry-news take 127.0.0.1:5570 machines/workshop.key orders 127.0.0.1:5580
```

```sh
publish listen 127.0.0.1:5580 orders
```

### Install it

You write no code for this one.

**1. On both machines**, build it as above, and put it where a service finds it:

```sh
sudo cp target/release/carry-news /usr/local/bin/
```

**2. On the machine of the publisher**, make the key, send it to the other one, and let `give` run, on an address that the other one reaches:

```sh
carry-news new-key machines workshop
scp machines/workshop.key workshop.example:
sudo mkdir -p /etc/carry-news
sudo mv machines /etc/carry-news/
sudo /usr/local/bin/carry-news give 0.0.0.0:5570 /etc/carry-news/machines 127.0.0.1:5556
```

**3. On the other machine**, let `take` run:

```sh
sudo mkdir -p /etc/carry-news
sudo mv workshop.key /etc/carry-news/
sudo /usr/local/bin/carry-news take server.example:5570 /etc/carry-news/workshop.key orders 127.0.0.1:5556
```

**4. Your programs there** connect to `tcp://127.0.0.1:5556`, as they would beside the publisher. Then give each end [a service](#let-it-run-for-months), with an account of its own in the place of `sudo`.

### In your project

**In one command:** [`cookbook add carry-news`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Copy [the files that seal](#in-your-project)**, with their crates.

**2. Copy [carry.rs](carry-news/carry.rs), [publisher.rs](shared/publisher.rs), [subscriber.rs](shared/subscriber.rs), [recent.rs](shared/recent.rs) and [again.rs](shared/again.rs) in your folder `src`**, on both machines. This is the side of the publisher. What it hears goes in `Recent`, that numbers the last messages, and each machine goes on from the number that it has:

```rust
/// Beside the publisher: gives its messages to the machines whose key is in the folder, for ever.
pub fn give(
    line: &Line,
    listener: &TcpListener,
    keys: &Path,
    publisher: &str,
) -> Result<(), Box<dyn Error>> {
    let news = Arc::new(News { recent: Recent::new(KEPT_BYTES)?, now: Mutex::default() });
    let (kept, own_line, publisher) = (Arc::clone(&news), line.clone(), publisher.to_owned());
    thread::spawn(move || {
        let report = |reason| (own_line.report)(reason);
        for_ever(&publisher, report, || listen(&publisher, &own_line, &kept))
    });
    line.serve(listener, keys, move |_name, machine| give_to_one(machine, &news))
}

/// Keeps what the publisher says, until it stops.
fn listen(publisher: &str, line: &Line, news: &News) -> Result<(), Box<dyn Error>> {
    let mut heard =
        Subscriber::call(publisher, &[""], LARGEST_READ_BYTES, subscriber::LONGEST_SILENCE)?;
    let mut source = std::mem::take(&mut heard.start);
    if source.is_empty() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        source = format!("\0{}", now.as_nanos()).into();
    }
    news.now.lock().unwrap_or_else(PoisonError::into_inner).clone_from(&source);
    while let Some(message) = heard.next_message()? {
        let bytes = message.0.iter().map(Vec::len).sum();
        let is_short = message.0.iter().all(|part| part.len() <= LARGEST_MESSAGE_BYTES);
        if is_short && line.check(&carried(&[0; 8], &source, &message)).is_ok() {
            news.recent.add(Arc::new((source.clone(), message)), bytes);
        } else {
            // It is left out, and the others go on. Whoever counts them sees that one is missing.
            let topic = message.topic();
            (line.report)(format!("{topic}: a message of {bytes} bytes is too long to be carried"));
        }
    }
    Ok(())
}

fn give_to_one(machine: &mut Link, news: &Arc<News>) -> Result<(), Box<dyn Error>> {
    let wanted = machine.hear()?.unwrap_or_default();
    let [topic, start, next] = wanted.as_slice() else {
        return Err("it did not say which topics it wants".into());
    };
    let (topic, known) = (topic.clone(), Place::read(start, next)?);
    let news = Arc::clone(news);
    // Each machine has a thread that speaks to it: a slow one holds nobody.
    machine.speaker().speak(move |machine| tell(machine, &news, &topic, &known))?;
    while machine.hear()?.is_some() {}
    Ok(())
}
```

It imports:

```rust
use std::error::Error;
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::again::for_ever;
use crate::link::{Line, Link, LinkError, Report, Speaker};
use crate::publisher::{LARGEST_MESSAGE_BYTES, Publisher};
use crate::recent::{Place, Recent, number_in};
use crate::subscriber::{self, Message, Subscriber};
```

At the top of your `main.rs`:

```rust,ignore
extern crate alloc;

mod again;
mod carry;
mod held_file;
mod key_files;
mod link;
mod publisher;
mod recent;
mod sealed;
mod session;
mod subscriber;

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

use link::listen_on;
use publisher::Publisher;
```

**3. Call it**, beside the publisher. `machines` is the folder of the keys of those who may listen:

```rust,ignore
let line = carry::line(Arc::new(|said| eprintln!("{said}")));
let keys = Path::new("machines");
carry::give(&line, &listen_on("0.0.0.0:7100", keys)?, keys, "127.0.0.1:5556")?;
```

And on the other machine, where your programs then call `127.0.0.1:5556` as if the publisher was there:

```rust,ignore
let line = carry::line(Arc::new(|said| eprintln!("{said}")));
// It says what the other publisher says, and knows no start of it yet.
let publisher = Publisher::open_as(TcpListener::bind("127.0.0.1:5556")?, b"");
let mut followed = carry::Followed::default();
again::for_ever("203.0.113.7:7100", |said| eprintln!("{said}"), || {
    carry::take(&line, "203.0.113.7:7100", Path::new("workshop.key"), "orders", &mut followed, &publisher)
});
```

The commands are in [carry-news/main.rs](carry-news/main.rs). They refuse to listen to a publisher of another machine, that nothing seals.

### Good to know

- When the line is cut, the other end calls again by itself. What is said meanwhile waits beside the publisher, up to 64 MB, and arrives then, each message once.
- What the publisher says while `give` or `take` is stopped, nobody has. The messages keep the numbers of the publisher, so whoever listens is told how many they were: `(2 messages were lost)`.
- When the publisher itself is started again, `take` hangs up on those who listen to it, as the publisher did. They call again, and what is said meanwhile waits for them.
- `take` begins with what is said from the moment when you start it.
- A message has 64 KB at most. A longer one is left out, `give` says so, and the others go on. The limit is `LARGEST_MESSAGE_BYTES`, in [publisher.rs](shared/publisher.rs), the same at both ends.
- A Bitcoin node announces its blocks this way: `give` beside the node, and your program runs elsewhere.

## Bring the measures of many sensors to your screens

![The heating of the greenhouse stops at night, and the phone of the gardener shows it; a neighbour who sends false measures is refused.](sensor-hub/cover.svg)

**The situation.** A greenhouse has twelve sensors, and a gardener with a phone. One night the heating stops, and nobody knows before the morning. A sensor that shouts its measures on the Wi-Fi is not enough either: a neighbour who wants to play sends "21 degrees" all night long. Here each device has a key, one program in the middle takes the measures, and each screen says which ones it wants.

**In thirty years**: still closed, as long as the key of the sensor stays yours. One in a cellar or in the street is easy to steal: who has its key, and a quantum computer that breaks X25519, opens all that it said and that they recorded. A [new key each year](#give-a-key-to-each-machine) leaves them one year. The measures do not prove who took them, since the hub has the key too.

![Many sensors send to one program, and each screen gets those that it wants.](sensor-hub/drawing.svg)

### Try it

```sh
sensor-hub try
```

```text
the screen shows the door: closed
somebody holds the cable, and looks for "closed": nothing
they change a message: the line ends, a message was changed on the way, or is not from the other end
they send one twice: the line ends, a message came twice
they take one away: the line ends, a message was taken on the way
they send one of their own: the line ends, a message was changed on the way, or is not from the other end
they call with a key of their own: not let in, this is not the key of kitchen
the sensor called again each time, and the screen shows: open, closed again, open again, closed at last
```

Somebody who recorded "closed" cannot say it again while the door is open, and nobody makes the "open" disappear. Now for real, in three terminals. The hub has two doors, with a folder of keys for each: at the first one the sensors speak, at the second one the screens look.

```sh
sensor-hub new-key house/sensors kitchen
sensor-hub new-key house/screens hall
sensor-hub serve 127.0.0.1:5557 house/sensors 127.0.0.1:5558 house/screens
```

```sh
sensor-hub show 127.0.0.1:5558 house/screens/hall.key kitchen/
```

```sh
sensor-hub send 127.0.0.1:5557 house/sensors/kitchen.key temperature
```

The screen gets a line a second:

```text
kitchen is here
kitchen/temperature 20.0
kitchen/temperature 20.3
kitchen/temperature 20.6
```

Stop the hub, wait, start it again: the sensor kept its measures, and sends them all. Stop the sensor: the screen says `kitchen is gone`.

### In your project

**In one command:** [`cookbook add sensor-hub`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Copy [the files that seal](#in-your-project)**, and add their crates.

**2. In the middle**, copy [hub.rs](sensor-hub/hub.rs) and [recent.rs](shared/recent.rs). The first one has the two doors:

```rust
/// One address, and the keys of those who come in there.
pub struct Door {
    pub line: Line,
    pub listener: TcpListener,
    pub keys: PathBuf,
}

/// Takes the measures at one door, and shows them at the other, for ever: the key of a sensor opens nothing to look at.
pub fn serve(sensors: Door, screens: Door) -> Result<(), Box<dyn Error>> {
    let hub = Arc::new(Hub { state: Mutex::default(), recent: Recent::new(KEPT_BYTES)? });
    let shown = Arc::clone(&hub);
    thread::spawn(move || {
        let Door { line, listener, keys } = screens;
        line.serve(&listener, &keys, move |_name, link| shown.welcome_a_screen(link))
    });
    let Door { line, listener, keys } = sensors;
    line.serve(&listener, &keys, move |name, link| {
        let visit = hub.arrives(name)?;
        let ended = hub.listen_to(name, link);
        hub.leaves(name, visit)?;
        ended
    })
}
```

It imports:

```rust
use std::collections::BTreeMap;
use std::error::Error;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use crate::link::{Line, Link, LinkError, Report, Speaker};
use crate::recent::{Place, Recent, number_in};
```

At the top of the `main.rs` of the hub:

```rust,ignore
extern crate alloc;

mod held_file;
mod hub;
mod key_files;
mod link;
mod recent;
mod sealed;
mod session;

use std::path::Path;
use std::sync::Arc;

use hub::{Door, line_of_the_screens, line_of_the_sensors};
use link::{Report, listen_on};
```

`sensors` and `screens` are the folders of the keys. Each screen has a thread of its own, so that a slow one holds nobody:

```rust,ignore
let report: Report = Arc::new(|said| eprintln!("{said}"));
let (sensors, screens) = (Path::new("sensors"), Path::new("screens"));
let from_the_sensors = Door {
    line: line_of_the_sensors(Arc::clone(&report)),
    listener: listen_on("0.0.0.0:5557", sensors)?,
    keys: sensors.to_owned(),
};
let to_the_screens = Door {
    line: line_of_the_screens(report),
    listener: listen_on("0.0.0.0:5558", screens)?,
    keys: screens.to_owned(),
};
hub::serve(from_the_sensors, to_the_screens)?;
```

**3. On each device**, a Raspberry Pi for example, copy the same [hub.rs](sensor-hub/hub.rs) and [recent.rs](shared/recent.rs), with [ends.rs](sensor-hub/ends.rs) and [again.rs](shared/again.rs).

At the top of the `main.rs` of the device:

```rust,ignore
extern crate alloc;

mod again;
mod ends;
mod held_file;
mod hub;
mod key_files;
mod link;
mod recent;
mod sealed;
mod session;

use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use again::for_ever;
use ends::Sensor;
use hub::line_of_the_sensors;
```

Make one `Sensor`. A thread calls the hub, and calls it again each time that the line ends: while nobody answers, the measures wait here. You give your measures from anywhere. `temperature()` is yours, and gives a `String`:

```rust,ignore
let line = line_of_the_sensors(Arc::new(|said| eprintln!("{said}")));
let sensor = Arc::new(Sensor::new(&line)?);
let calling = Arc::clone(&sensor);
thread::spawn(move || {
    let hub = "192.168.1.20:5557";
    for_ever(hub, |said| eprintln!("{said}"), || calling.deliver(hub, Path::new("door.key")))
});
loop {
    sensor.send("temperature", &temperature())?;
    thread::sleep(Duration::from_secs(1));
}
```

`send` keeps the measure and comes back at once. An error means that it refuses this one, because it is too long for example, and those that come after it leave all the same.

**4. On each screen**, copy the same four files, [hub.rs](sensor-hub/hub.rs), [recent.rs](shared/recent.rs), [ends.rs](sensor-hub/ends.rs) and [again.rs](shared/again.rs).

At the top of the `main.rs` of the screen:

```rust,ignore
extern crate alloc;

mod again;
mod ends;
mod held_file;
mod hub;
mod key_files;
mod link;
mod recent;
mod sealed;
mod session;

use std::path::Path;
use std::sync::Arc;

use again::for_ever;
use ends::Screen;
use hub::line_of_the_screens;
```

`Screen` gives a line for each measure, that you print, draw, or turn into an alarm. Keep it from one call to the next: it knows what it has shown. An empty text wants all the measures, and `door` those whose name starts so:

```rust,ignore
let line = line_of_the_screens(Arc::new(|said| eprintln!("{said}")));
let (hub, mut screen) = ("192.168.1.20:5558", Screen::default());
for_ever(hub, |said| eprintln!("{said}"), || {
    screen.show(&line, hub, Path::new("kitchen.key"), "", |measure| println!("{measure}"))
});
```

The three programs are in [main.rs](sensor-hub/main.rs).

Give the hub [a service](#let-it-run-for-months). For a microcontroller without a system, see the [small devices](../small-devices/README.md).

### Good to know

- A device speaks in its own name: the measures of `kitchen.key` all start with `kitchen/`, whatever it says. And it only speaks: whoever steals it can say false measures in its name until you remove its key. They see nothing of the house, and take the lines of nobody else.
- When the line of a sensor is cut, or its power goes, the screens say `kitchen is gone`, fifteen seconds later at most. When it is back, `kitchen is here`.
- A device keeps 10,000 measures in its memory while the hub is away. A measure leaves once the hub said that it has it. Beyond, the device gives up the oldest, and the screens say how many: `kitchen/temperature 20.3 (7 lost before)`. Those that it had in its memory when it was switched off, nobody counts.
- On a radio that loses the line every twenty seconds, a device calls again one second later, and all its measures arrive. When a line does not hold for ten seconds, the pause doubles, up to a minute: `Pauses`, in [again.rs](shared/again.rs), is yours to change.
- A hub that is started again has forgotten everything. Each sensor calls it, and tells it the last measure of each kind.
- A screen that comes sees the last measure of each sensor at once. One whose line was cut gets all that it missed, up to 16 MB. The sensor numbers its measures, and the screen counts them: if some are lost all the same, it says how many, in the same words.

## Keep the same prices in every shop

![The office saves its file of prices, and ten shops have the same one a second later; with a mail, one shop forgot it and sold at the old price for a week.](price-table/cover.svg)

**The situation.** Ten shops, and a file of prices that somebody mails every Monday. In June the lamp goes down to 11.90, one shop forgets the mail, and sells at 12.50 for a week. Here the office saves its file, as it always did, and a second later each shop has the same one, beside its cash desk.

**How it works.** The office numbers its changes. A shop says up to which one it has, and gets what comes after: two lines when it was away for an hour, everything when it is new. It shows nothing until it has them all, so it is never between two tables.

**In thirty years**: still closed, as long as the key file stays yours. Who has it, and a quantum computer that breaks X25519, opens what they recorded: see [what it rests on](#give-a-key-to-each-machine).

![The office saves a file, and every shop has the same prices, even after a message is lost.](price-table/drawing.svg)

### Try it

```sh
price-table try
```

```text
the shop has: garden chair 40, lamp 12.50
somebody holds the cable, and looks for "12.50": nothing
they change a message: the line ends, a message was changed on the way, or is not from the other end
they send one twice: the line ends, a message came twice
they take one away: the line ends, a message was taken on the way
they send one of their own: the line ends, a message was changed on the way, or is not from the other end
they call with a key of their own: not let in, this is not the key of north
the shop called again each time, and has: garden chair 40, lamp 9.90
```

Then for real. In one terminal, the office:

```sh
printf 'garden chair,40\nlamp,12.50\n' > prices.csv
price-table new-key shops north
price-table serve 127.0.0.1:5559 shops prices.csv
```

In another one, a shop, that keeps its own file:

```sh
price-table follow 127.0.0.1:5559 shops/north.key north.csv
```

Change a price in `prices.csv` and save. The office says `north has change 2`, and `north.csv` is the same as `prices.csv`.

### In your project

**In one command:** [`cookbook add price-table`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

You may take the two programs as they are: the office saves a file, and the cash desk reads another. To put them inside yours:

**1. Copy [the files that seal](#in-your-project)**, with their crates, and [whole_file.rs](shared/whole_file.rs), on both sides.

**2. In the office**, copy [table.rs](price-table/table.rs) and [office.rs](price-table/office.rs), that watches the file and speaks to the shops:

```rust
/// Gives the prices of `file` to the shops whose key is in the folder, for ever.
pub fn serve(
    line: &Line,
    listener: &TcpListener,
    keys: &Path,
    file: &Path,
) -> Result<(), Box<dyn Error>> {
    let mut start = [0; 8];
    getrandom::fill(&mut start)?;
    let mut watched = Watched { file: file.to_owned(), seen: None, taken: None };
    let mut table = Numbered::default();
    table.take(&read_file(file)?)?;
    let shared = Arc::new(Shared {
        table: Mutex::new(table),
        changed: Condvar::new(),
        start,
        report: Arc::clone(&line.report),
    });

    let watching = Arc::clone(&shared);
    thread::spawn(move || {
        let mut told = String::new();
        loop {
            thread::sleep(TIME_BETWEEN_LOOKS);
            // It is read again at each look, and the same trouble is told once.
            let trouble = watched.look(&watching).err().map(|error| error.to_string());
            let trouble = trouble.unwrap_or_default();
            if !trouble.is_empty() && trouble != told {
                (watching.report)(format!("the shops keep the prices that they have: {trouble}"));
            }
            told = trouble;
        }
    });
    line.serve(listener, keys, move |name, link| shared.speak_to(name, link))
}
```

It imports:

```rust
use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, SystemTime};

use crate::link::{Line, Link, LinkError, Report};
use crate::table::{LONGEST_LINE_BYTES, Numbered, Prices, read_prices};
```

At the top of the `main.rs` of the office:

```rust,ignore
extern crate alloc;

mod held_file;
mod key_files;
mod link;
mod office;
mod sealed;
mod session;
mod table;
mod whole_file;

use std::path::Path;
use std::sync::Arc;

use link::listen_on;
```

`shops` is the folder of the keys of the shops:

```rust,ignore
let keys = Path::new("shops");
let line = office::line(Arc::new(|said| println!("{said}")));
office::serve(&line, &listen_on("0.0.0.0:7400", keys)?, keys, Path::new("prices.txt"))?;
```

If your prices are in a database, give them to `Numbered::take` each time that they change, in the place of the thread that watches. What a shop lacks is then one question:

```rust
/// The lines that somebody who has the first `changes` lacks. No price: it is no longer sold.
pub fn since(&self, changes: u64) -> Vec<(String, Option<String>)> {
    let lines = self.lines.iter().filter(|(_, line)| line.changed_in > changes);
    lines.map(|(name, line)| (name.clone(), line.price.clone())).collect()
}
```

**3. In the shop**, copy the same [table.rs](price-table/table.rs) and [office.rs](price-table/office.rs), with [shop.rs](price-table/shop.rs) and [again.rs](shared/again.rs).

At the top of the `main.rs` of the shop:

```rust,ignore
extern crate alloc;

mod again;
mod held_file;
mod key_files;
mod link;
mod office;
mod sealed;
mod session;
mod shop;
mod table;
mod whole_file;

use std::path::Path;
use std::sync::Arc;

use shop::Copy;
```

Then say what to do with each new table. Here it goes in a file. Keep `copy` from one call to the next: only what changed comes.

```rust,ignore
let line = office::line(Arc::new(|said| eprintln!("{said}")));
let mut copy = Copy::default();
again::for_ever("203.0.113.7:7400", |said| eprintln!("{said}"), || {
    copy.follow(&line, "203.0.113.7:7400", Path::new("north.key"), |copy| {
        copy.write_to(Path::new("prices-here.txt"))?;
        println!("change {}, prices here: {}", copy.changes, copy.prices.len());
        Ok(())
    })
});
```

Both are in [main.rs](price-table/main.rs).

### Good to know

- A file with a mistake is not sent, and the shops keep the prices that they have. The office says which line it is: a name or a price is missing, a name is there twice, or `lamp,12,50`, where nobody knows what the price is.
- A name or a price that has a comma or a semicolon goes between quotes, `lamp,"12,50"`, as a spreadsheet writes it. Save the file as CSV in UTF-8, with commas.
- In the file of a shop, the lines are sorted by name.
- When the line is cut, a shop goes on with its last prices, and calls again.
- A line of the file is a name, a comma, a value, of 4,000 bytes at most. It may be the stock of each product, or the settings of a hundred machines.
- A shop that cannot write its file, because its disk is full, says so, and the office shows it.
- 60,000 products arrive in less than a second.

## Bring every log to one place

![Every line of a log is kept on another machine as it is written, so an intruder who erases the log here erases nothing there.](collect-logs/cover.svg)

**The situation.** Somebody broke into one of your four servers, and the first thing that they did was to erase its log. Or a customer has a trouble, and you open four terminals to find out on which machine. Here one machine receives every log as it is written, each in its own folder. Once a log has begun to arrive, not a line of it is lost or written twice, whatever stops in between. Syslog over UDP promises neither (RFC 5426). A switch or an antenna that speaks nothing else needs a program that writes what it says in a file, `rsyslog` for example, and this one brings the file.

**How it works.** A sender keeps no notes. It asks the collector how much it has, and goes on from there. At midnight, when `logrotate` renames the log or empties it, and a new one begins, it sends the end of the old one first.

**In thirty years**: still closed, on the line, as long as the key file stays yours. Who has it, and a quantum computer that breaks X25519, opens what they recorded. Where they arrive, the logs are ordinary files: to show one day that nobody changed them, [seal them](../block-files/README.md#show-that-your-files-have-not-changed).

![Several machines send their logs to one, and a cut loses no line and writes none twice.](collect-logs/drawing.svg)

### Try it

```sh
collect-logs try
```

```text
the collector has: 10:01 ana is in
somebody holds the cable, and looks for "ana is": nothing
they change a message: the line ends, a message was changed on the way, or is not from the other end
they send one twice: the line ends, a message came twice
they take one away: the line ends, a message was taken on the way
they send one of their own: the line ends, a message was changed on the way, or is not from the other end
they call with a key of their own: not let in, this is not the key of web-1
the sender called again each time, and the collector has:
10:01 ana is in
10:02 ana opens the safe
10:04 ana closes the safe
10:05 ana is out
10:07 the light is off
```

Then for real, in two terminals:

```sh
collect-logs new-key machines web-1
collect-logs collect 127.0.0.1:5561 machines all-logs
```

```sh
cp sample/access.log my-access.log
collect-logs send 127.0.0.1:5561 machines/web-1.key my-access.log
```

The sender says when everything is there, and stays for the lines to come:

```text
my-access.log: all of its 928006 bytes are there
```

Under the name of the machine, the collector keeps the whole path of each log. Kill either side, start it again, and compare: this says nothing.

```sh
cmp my-access.log "all-logs/web-1/$PWD/my-access.log"
```

### Install it

**1. On each machine**, build it as above, and put it where a service finds it, `sudo cp target/release/collect-logs /usr/local/bin/`.

**2. On the machine that collects**, make a key for each of the others, send it there, and let `collect` run:

```sh
collect-logs new-key machines web-1
scp machines/web-1.key web-1.example:
sudo mkdir -p /etc/collect-logs
sudo mv machines /etc/collect-logs/
sudo /usr/local/bin/collect-logs collect 0.0.0.0:5561 /etc/collect-logs/machines /var/all-logs
```

**3. On each of the others**, start one sender for each log:

```sh
sudo mkdir -p /etc/collect-logs
sudo mv web-1.key /etc/collect-logs/
sudo /usr/local/bin/collect-logs send logs.example:5561 /etc/collect-logs/web-1.key /var/log/nginx/access.log
```

It arrives in `/var/all-logs/web-1/var/log/nginx/access.log`.

**4. Look at `logrotate`**, in `/etc/logrotate.d/nginx` for example. It may rename the log, or copy it and empty it (`copytruncate`): the sender follows both. When it says `compress`, it must say `delaycompress` too: the log of yesterday is then compressed a day later, and a sender that was off for the night still finds its end. Then give each program [a service](#let-it-run-for-months). On the collector, all the nights of a log follow one another in one file, that only grows: 1 GB after three years for a log of 1 MB a day. Leave it there, whole and under its name, as long as its machine sends: the collector knows by it what it has. Compress it, rename it or take it away, and the sender gives its present log again from the first line. To keep the disk free, [pack](../zstd/README.md#pack-the-old-logs-every-night) those of the machines that no longer send.

### In your project

**In one command:** [`cookbook add collect-logs`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Copy [the files that seal](#in-your-project)**, with their crates, and for Windows `cargo add --target 'cfg(windows)' winapi-util`, that knows a log under its new name.

**2. Copy [whole_file.rs](shared/whole_file.rs), [collector.rs](collect-logs/collector.rs), [sender.rs](collect-logs/sender.rs) and [again.rs](shared/again.rs) in your folder `src`**, on both sides. The collector adds a piece only if it comes right after what is there, and its answer says how much it has, with the fingerprint of it:

```rust
/// One sender, that has one log.
fn answer(&self, machine: &str, sender: &mut Link) -> Result<(), Box<dyn Error>> {
    let mut own_log: Option<OneSender<'_>> = None;
    while let Some(message) = sender.hear()? {
        let [what, name, position, piece] = message.as_slice() else {
            return Err("a sender gives a log, a position and a piece".into());
        };
        let log = match own_log.take().filter(|own_log| own_log.log.name.as_bytes() == name) {
            Some(own_log) => own_log,
            None => {
                self.begin(Collected::named(&self.folder, machine, str::from_utf8(name)?)?)?
            }
        };
        let position = u64::from_le_bytes(position.as_slice().try_into()?);
        let has = {
            let _held = self.sent_now()?;
            log.log.take(what, position, piece)?;
            log.log.has()?
        };
        own_log = Some(log);
        sender.say(&[&has.bytes.to_le_bytes(), &has.fingerprint])?;
    }
    Ok(())
}
```

It imports:

```rust
use std::collections::HashSet;
use std::error::Error;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::link::{Line, Link, Report};
use crate::whole_file::{hold, open_ours, write_whole};
```

At the top of your `main.rs`:

```rust,ignore
extern crate alloc;

mod again;
mod collector;
mod held_file;
mod key_files;
mod link;
mod sealed;
mod sender;
mod session;
mod whole_file;

use std::path::Path;
use std::sync::Arc;

use link::listen_on;
use sender::Log;
```

**3. Collect.** `servers` is the folder of the keys, and `logs` the one where the logs go:

```rust,ignore
let line = collector::line(Arc::new(|said| eprintln!("{said}")));
let keys = Path::new("servers");
collector::serve(&line, &listen_on("0.0.0.0:7200", keys)?, keys, Path::new("logs"))?;
```

**4. Send**, from a thread of your program. Keep `followed` from one call to the next:

```rust,ignore
let line = collector::line(Arc::new(|said| eprintln!("{said}")));
let mut followed = Log::at(Path::new("/var/log/shop.log"))?;
again::for_ever("203.0.113.7:7200", |said| eprintln!("{said}"), || {
    let see = |bytes| println!("all of its {bytes} bytes are there");
    sender::send(&line, "203.0.113.7:7200", Path::new("web-1.key"), &mut followed, see)
});
```

Both are in [main.rs](collect-logs/main.rs).

### Good to know

- A machine writes in its own folder alone, under the name of its key: one that is stolen cannot change the logs of the others.
- A key is for one machine. When two of them send the same path with one key, the second one is refused, and told why.
- A line is on the disk of the collector before the sender goes on. For a large log, that is most of the time: the disk is waited for after each piece of 256 KB.
- The folder that the collector makes is for its account alone: many logs are not for everybody.
- After a new log begins, the sender waits until nothing has come in the old one for ten seconds, and sends the new one then. Some servers write in the old one for longer, when a long download ends: the sender says how many bytes came too late. With `copytruncate`, there is one log, and none is late.
- The sender begins with the log as it is when you start it, and not with those of the nights before. When there are some, it names them: if it was off on the night when its first log was renamed, the end of that one is on this machine alone. It names too, when it calls, an old log that was written after the one where the collector is, and that it does not send.
- With numbers, `access.log.1` is the log of yesterday, as `logrotate` names it. When the largest number was made and written last, the numbers go up, and the sender follows them that way.
- When the collector is away, a sender waits longer and longer between two calls, a minute at most.

## Sell from two places, without selling twice

![The shop and the web site ask the same stock before they say yes, so the last lamp is sold once.](stock-service/cover.svg)

**The situation.** The shop and the web site sell the same ten lamps. On Saturday the last one is sold twice, at 15:04 at the desk and at 15:04 on the site, and somebody has to write a mail. Here one program holds the stock, and both ask it before they say yes.

**How it works.** Each order has a number, that you choose. When an answer does not come, nobody knows whether the question arrived, so the client asks again, with the same number: the lamps leave once, and the answer is the same.

**In thirty years**: still closed, as long as the key file stays yours. Who has it, and a quantum computer that breaks X25519, opens what they recorded: see [what it rests on](#give-a-key-to-each-machine).

![Two sales points ask one program for the stock; an order asked twice leaves once.](stock-service/drawing.svg)

### Try it

`stock-service try` is [above](#who-can-listen-who-can-speak). For real, in one terminal:

```sh
stock-service new-key sellers desk
stock-service serve 127.0.0.1:5562 sellers stock.txt
```

In another one:

```sh
stock-service add 127.0.0.1:5562 sellers/desk.key delivery-1 lamp=10 chair=4
stock-service take 127.0.0.1:5562 sellers/desk.key order-1 lamp=2 chair=1
stock-service take 127.0.0.1:5562 sellers/desk.key order-1 lamp=2 chair=1
stock-service take 127.0.0.1:5562 sellers/desk.key order-2 lamp=20
```

It prints:

```text
done, chair: 4 left, lamp: 10 left
done, chair: 3 left, lamp: 8 left
done, chair: 3 left, lamp: 8 left
stock-service: only 8 lamp left
```

The last one ends with an error, code 1: a script in any language can call this program, and look at the code. When no answer comes, its last words say what to do: `ask again, with the same number`, since nobody knows whether the lamps left, or `nothing was asked`, and they did not.

### In your project

**In one command:** [`cookbook add stock-service`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Copy [the files that seal](#in-your-project)**, with their crates, and [whole_file.rs](shared/whole_file.rs).

**2. Beside the stock**, copy [stock.rs](stock-service/stock.rs) and [service.rs](stock-service/service.rs). The second one answers:

```rust
/// Answers those whose key is in the folder, for ever.
pub fn serve(line: &Line, listener: &TcpListener, keys: &Path, stock: Stock) -> ! {
    let stock = Mutex::new(stock);
    line.serve(listener, keys, move |name, client| answer_one(name, client, &stock))
}

/// Until the client says goodbye.
fn answer_one(name: &str, client: &mut Link, stock: &Mutex<Stock>) -> Result<(), Box<dyn Error>> {
    while let Some(question) = client.hear()? {
        let words: Vec<&str> =
            question.iter().map(|word| str::from_utf8(word)).collect::<Result<_, _>>()?;
        let mut stock = stock.lock().map_err(|_| "a thread stopped")?;
        let answer = match words.as_slice() {
            ["count", product] => stock.count(product).map(|left| format!("{left} left")),
            ["add", number, goods @ ..] => stock.move_goods(Way::In, name, number, goods),
            ["take", number, goods @ ..] => stock.move_goods(Way::Out, name, number, goods),
            _ => Err("a question is count, add or take".to_owned()),
        };
        drop(stock); // the others do not wait for this client to read
        match answer {
            Ok(answer) => client.say(&[b"yes", answer.as_bytes()])?,
            Err(reason) => client.say(&[b"no", reason.as_bytes()])?,
        }
    }
    Ok(())
}
```

It imports:

```rust
use std::error::Error;
use std::fmt;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use crate::link::{Line, Link, LinkError, Report};
use crate::stock::{Stock, Way};
```

And this is what an order goes through, in the first one:

```rust
/// A whole delivery or a whole order, or nothing of it. Asked twice under the same number, it is done once and answered twice: the first
/// answer may have been lost on the way.
pub fn move_goods(
    &mut self,
    way: Way,
    who: &str,
    number: &str,
    goods: &[&str],
) -> Result<String, String> {
    check_word(number)?;
    let goods = goods_of(goods)?;
    let name = format!("{who}/{number}");
    if let Some(done) = self.done.get(&name) {
        if (done.way, &done.goods) != (way, &goods) {
            return Err(format!("{number} was already used, for something else"));
        }
        return Ok(done.answer.clone());
    }
    let left = self.after(way, &goods)?;
    self.write(way, &name, &goods)?;
    Ok(self.note(way, &name, goods, left))
}
```

At the top of the `main.rs` of the stock:

```rust,ignore
extern crate alloc;

mod held_file;
mod key_files;
mod link;
mod sealed;
mod service;
mod session;
mod stock;
mod whole_file;

use std::path::Path;
use std::sync::Arc;

use link::listen_on;
use stock::Stock;
```

`sellers` is the folder of the keys of those who sell:

```rust,ignore
let keys = Path::new("sellers");
let stock = Stock::open(Path::new("stock.txt"))?;
let line = service::line(Arc::new(|said| eprintln!("{said}")));
service::serve(&line, &listen_on("0.0.0.0:7100", keys)?, keys, stock);
```

**3. In the shop and in the site**, copy the same [stock.rs](stock-service/stock.rs) and [service.rs](stock-service/service.rs).

At the top of the `main.rs` of the sellers:

```rust,ignore
extern crate alloc;

mod held_file;
mod key_files;
mod link;
mod sealed;
mod service;
mod session;
mod stock;
mod whole_file;

use std::path::Path;
use std::sync::Arc;
```

Then call `ask`. It gives back two kinds of errors: the service said no, or no answer came after three calls. The second one says whether to ask again with the same number, or that the question never left: the address is wrong, for example, or the key. Here the order 1041 takes two lamps:

```rust,ignore
let line = service::line(Arc::new(|said| eprintln!("{said}")));
let question = ["take", "order-1041", "lamp=2"];
match service::ask(&line, "203.0.113.7:7100", Path::new("web.key"), &question) {
    Ok(Ok(answer)) => println!("{answer}"),
    Ok(Err(refusal)) => println!("refused: {refusal}"),
    Err(silence) => println!("{silence}"),
}
```

Both are in [main.rs](stock-service/main.rs).

### Good to know

- An order is served whole, or not at all. It has a hundred products at most. The same number for other goods is refused, and not taken for the first order.
- Each client has its own numbers: `order-1` of the desk and `order-1` of the site are two orders.
- The stock is in `stock.txt`, a line for each delivery and each order, written down to the disk before the answer. You can read it. Do not change it while the program runs: a delivery that was wrong is another order. The empty file `stock.txt.lock` keeps a second program away.
- Each line of it ends with its sum. When the disk has changed one, `serve` says which and stops, before it sells what is not there. Put your copy of the file back, or put the line right by hand: the message gives the sum to write at its end.
- Whoever has a key may add and take.

## Share a night of work between your computers

![Four computers share the photos to shrink during the night, instead of one laptop that needs eleven hours.](share-work/cover.svg)

**The situation.** You have 4,000 photos to shrink for a site, or forty films to convert. Your laptop needs eleven hours. The old desktop, the computer of the living room and the one of a friend sleep meanwhile. Here one program holds the files, and each computer that you start takes one, works on it, gives it back, and takes the next: a queue of work, without a server for it.

**In thirty years**: still closed, as long as the key file stays yours. Who has it, and a quantum computer that breaks X25519, opens what they recorded: see [what it rests on](#give-a-key-to-each-machine).

![One program holds the files, and as many machines as you like come, take one, and give back the result.](share-work/drawing.svg)

### Try it

```sh
share-work try
```

```text
laptop: beach.jpg is done
somebody holds the cable, and looks for "the beach": nothing
they change a message: the line ends, a message was changed on the way, or is not from the other end
they send one twice: the line ends, a message came twice
they take one away: the line ends, a message was taken on the way
they send one of their own: the line ends, a message was changed on the way, or is not from the other end
they call with a key of their own: not let in, this is not the key of laptop
the laptop called again each time, and did 5 photos: all are right
```

Then for real, with the files of the sample and `gzip` in the place of a long work. In one terminal:

```sh
share-work new-key helpers laptop
share-work give 127.0.0.1:5563 helpers sample packed gz
```

In another one, or in several:

```sh
share-work help 127.0.0.1:5563 helpers/laptop.key sh -c 'gzip -c "IN" > "OUT"'
```

Each says at the end how many files it did, and `packed` has one `.gz` for each file of the folder. The folders below and the hidden files, whose name starts with a dot, are left aside, and `give` names them.

### Use it on your files

Nothing to write here either: the helpers run the command that you give them, where the words `IN` and `OUT` are the two files. Each computer that helps needs this program, built there as above, and its key: `scp helpers/laptop.key laptop.example:`. For photos, with ImageMagick, and for films, with ffmpeg:

```sh
share-work give 0.0.0.0:5563 helpers photos small webp
share-work help desk.example:5563 laptop.key magick IN -resize 1600x OUT
```

```sh
share-work give 0.0.0.0:5563 helpers films converted mp4
share-work help desk.example:5563 laptop.key ffmpeg -loglevel error -i IN -crf 24 OUT
```

A command for a shell, after `sh -c`, needs quotes around the two words, `"IN"` and `"OUT"`: the files are in the temporary folder of the system, and `C:/Users/Ana Lee` has a space in it. Here, no shell is called, and they need none.

### In your project

**In one command:** [`cookbook add share-work`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

Your work is a function, and not a command?

**1. Copy [the files that seal](#in-your-project)**, with their crates.

**2. Copy [whole_file.rs](shared/whole_file.rs), [again.rs](shared/again.rs), [giver.rs](share-work/giver.rs) and [helper.rs](share-work/helper.rs) in your folder `src`**, on all the computers. This is the last one:

```rust
/// Works until nothing is left, in `folder`, and says how many files it did. `work` is ours: the one that gives the files gives nothing
/// else. It reads the first file and writes the second one, or says why it could not.
pub fn help(
    line: &Line,
    address: &str,
    key_file: &Path,
    folder: &Path,
    work: impl Fn(&Path, &Path) -> Result<(), String> + Sync,
) -> Result<usize, Box<dyn Error>> {
    let mut helper = Helper { folder, work, finished: None, done: 0 };
    let mut giver = line.call(address, key_file)?;
    loop {
        match helper.work_for(&mut giver) {
            Ok(()) => return Ok(helper.done),
            Err(error) if !is_of_the_line(&*error) => return Err(error),
            Err(error) => (line.report)(format!("{address}: {error}, calling again")),
        }
        giver = call_again(line, address, key_file)?;
    }
}
```

It imports:

```rust
use std::error::Error;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::again::PAUSES;
use crate::giver::{check_ending, receive_file, send_file};
use crate::link::{Line, Link, LinkError};
```

At the top of your `main.rs`:

```rust,ignore
extern crate alloc;

mod again;
mod giver;
mod held_file;
mod helper;
mod key_files;
mod link;
mod sealed;
mod session;
mod whole_file;

use std::path::Path;
use std::sync::Arc;

use giver::{Folder, share};
use helper::{OwnFolder, help};
use link::listen_on;
```

**3. Give the work**, on the computer that has the files. Two folders are one after the other, that of the files and that of the results, then the ending that a result has more, `gz`:

```rust,ignore
let folder = Folder::open(Path::new("photos"), Path::new("packed"), "gz")?;
let line = giver::line(Arc::new(|said| println!("{said}")));
let keys = Path::new("helpers");
let summary = share(&line, listen_on("0.0.0.0:7500", keys)?, keys, folder)?;
println!("done: {}", summary.done);
for (file, reason) in &summary.failed {
    println!("no result for {file}: {reason}");
}
```

**4. Do it**, on the others. `help` takes your function, that reads the first file and writes the second one, or says why it could not. `work(input, output)` is yours, and gives a `Result<(), String>`:

```rust,ignore
let folder = OwnFolder::new(&std::env::temp_dir())?; // it goes away at the end
let line = giver::line(Arc::new(|said| println!("{said}")));
let key = Path::new("laptop.key");
let done = help(&line, "192.168.1.20:7500", key, &folder.path, |input, output| work(input, output))?;
println!("{done} files done here");
```

Both are in [main.rs](share-work/main.rs), where the work is to run a command.

### Good to know

- The one that gives sends files, never a command: with a key, nobody runs anything on the machine of a friend.
- What a helper sends back is believed. Give keys to people that you know.
- One key is good for sixteen helpers at the same time.
- A quick computer does more than a slow one. A helper that is switched off, or silent for thirty seconds, loses its file, which goes to another.
- When the line is cut in the middle of a work, the work goes on. The helper calls again, for ten minutes, and gives its result then.
- A result has its name once all of it is there and on the disk, and not before.
- Stopped in the middle? Start `give` again: a file that has its result is not done twice, unless it changed since, or another one took its place. The hidden file `.share-work`, in the folder of the results, notes which file each result was made from: leave it there. A result that you retouch by hand stays. A file that changes while somebody works on it is given again.
- A helper that you stop with `Ctrl-C` leaves the file that it was working on in the temporary folder of the system. The next one that starts on this machine removes it.
- A result has 20 GB at most.
- A file that fails on three tries is told at the end, with the reason, and the program ends with an error. One that cannot be read holds nobody.

## Show every player where the others are

![Every player sees where the others are, thirty times a second, and somebody who claims to be at the exit moves one step, as everybody does.](game-server/cover.svg)

**The situation.** You write a small game for your friends, or a board where a team moves cards, or a map with the robots of a warehouse. Everybody moves, and everybody must see it at once. Two things spoil it: the player with the slow phone who holds the others back, and the one who sends "I am at the exit".

**How it works.** A player sends where they want to go, never where they are. The server moves everybody, thirty times a second, and shows the world to each. Nothing waits in a queue: on a slow line a player misses a few worlds, and always sees the last one.

**In thirty years**: still closed, as long as the key file stays yours. Who has it, and a quantum computer that breaks X25519, opens what they recorded: see [what it rests on](#give-a-key-to-each-machine).

![Players say where they want to go, and all see the same world, thirty times a second.](game-server/drawing.svg)

### Try it

```sh
game-server try
```

```text
bob sees: ada 0 0, bob 0 0
somebody holds the cable of ada, and looks for "bob": nothing
they change a message: the line ends, a message was changed on the way, or is not from the other end
they send one twice: the line ends, a message came twice
they take one away: the line ends, a message was taken on the way
they send one of their own: the line ends, a message was changed on the way, or is not from the other end
they call with a key of their own: not let in, this is not the key of ada
ada called again each time, and made her four steps. bob sees: ada 4 0, bob 0 0
```

Four steps, and not one more, although her messages were sent again. For real, in three terminals:

```sh
game-server new-key players ada
game-server new-key players bob
game-server serve 127.0.0.1:5564 players
```

```sh
game-server play 127.0.0.1:5564 players/ada.key
```

```sh
game-server play 127.0.0.1:5564 players/bob.key
```

Type `north` for Bob, then `east` for Ada. Both see:

```text
ada 0 0, bob 0 0
ada 0 0, bob 0 1
ada 1 0, bob 0 1
```

### In your project

**In one command:** [`cookbook add game-server`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Copy [the files that seal](#in-your-project)**, with their crates.

**2. On the server**, copy [game.rs](game-server/game.rs), and write your own rules in `Player` and in `tick`:

```rust
/// The heart of the game: everybody moves, then everybody sees it.
fn tick(&self) -> Result<(), LinkError> {
    let mut players = lock(&self.players)?;
    players.by_name.values_mut().for_each(Player::go);
    let lines: Vec<String> = players
        .in_the_world()
        .map(|(name, player)| format!("{name} {} {}", player.x, player.y))
        .collect();
    drop(players);
    let mut shown = lock(&self.shown)?;
    *shown = (shown.0 + 1, lines.join(", ").into());
    self.ticked.notify_all();
    Ok(())
}
```

It imports:

```rust
use std::collections::BTreeMap;
use std::error::Error;
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use crate::link::{Line, Link, LinkError, Report, Speaker};
```

At the top of the `main.rs` of the server:

```rust,ignore
extern crate alloc;

mod game;
mod held_file;
mod key_files;
mod link;
mod sealed;
mod session;

use std::path::Path;
use std::sync::Arc;

use link::listen_on;
```

`players` is the folder of the keys of the players:

```rust,ignore
let keys = Path::new("players");
let line = game::line(Arc::new(|said| eprintln!("{said}")));
game::serve(&line, &listen_on("0.0.0.0:7300", keys)?, keys);
```

**3. For the players**, copy the same [game.rs](game-server/game.rs), [player.rs](game-server/player.rs) and [again.rs](shared/again.rs).

At the top of the `main.rs` of the player:

```rust,ignore
extern crate alloc;

mod again;
mod game;
mod held_file;
mod key_files;
mod link;
mod player;
mod sealed;
mod session;

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use link::Speaker;
```

`play` gives you the world each time that something moved, and a `Speaker` to send the moves with. The keyboard goes on through the calls, and speaks to the last one. The four moves are `north`, `south`, `east` and `west`:

```rust,ignore
let hand: Arc<Mutex<Option<Speaker>>> = Arc::default();
let typing = Arc::clone(&hand);
thread::spawn(move || {
    for step in std::io::stdin().lines().map_while(Result::ok) {
        if let Some(speaker) = &*typing.lock().unwrap_or_else(PoisonError::into_inner) {
            speaker.say(&[step.trim().as_bytes()]).ok(); // the line has ended, and the next one comes
        }
    }
});
let line = game::line(Arc::new(|said| eprintln!("{said}")));
again::for_ever("203.0.113.7:7300", |said| eprintln!("{said}"), || {
    let start = |speaker| *hand.lock().unwrap_or_else(PoisonError::into_inner) = Some(speaker);
    player::play(&line, "203.0.113.7:7300", Path::new("ana.key"), start, |world| println!("{world}"))
});
```

Both are in [main.rs](game-server/main.rs).

**4. Invite them**: `new-key` makes a file for each, that you send by a channel that you trust. Its name is the one that they have in the game. Remove it, and they are out.

### Good to know

- Somebody who sends a thousand moves at once goes one step at the next tick, as the others do.
- A player whose line was cut stays in the world for fifteen seconds, and comes back where they were, even after an hour.
- A step is lost when the line is cut at that moment. It is not sent later, when everything has moved: the player sees where they are, and asks again.
- A thousand players at once. The next one is told that the game is full.
- The world goes to each player sealed with their own key: for more than a few hundred players, send them only what is near them.

## Hear of blocks and transactions, for days

![After thirty seconds of silence the program asks the node whether it is still there, so a quiet node and a dead one are told apart.](watch-node/cover.svg)

**The situation.** You run a Bitcoin node, and a program that must know of each block at once. The node can say it over ZeroMQ. The first version of such a program works for an evening. Then the node restarts, or a cable is pulled, and the program waits in silence for a week, because a block can take an hour and nobody can tell a quiet node from a dead one.

![A node announces each block and each transaction; the program follows it for days.](watch-node/drawing.svg)

### Try it

Start your node with these two options:

```text
-zmqpubhashblock=tcp://127.0.0.1:28332 -zmqpubhashtx=tcp://127.0.0.1:28332
```

Then:

```sh
watch-node 127.0.0.1:28332
```

A line comes for each one, with its hash:

```text
hashtx 78d0782c39a1ba25cf2290541cb7bc1abf31fdafd16c4a152764856a40e9a069
hashblock 613ee2fc3fe2534eedfede88f6f9d30c3f03d85bcd9a52058fee82c51cae9920
```

### In your project

**In one command:** [`cookbook add watch-node`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-zmtp bitcoin2050-timed-stream
```

**2. Copy [subscriber.rs](shared/subscriber.rs), [again.rs](shared/again.rs) and [node.rs](watch-node/node.rs) in your folder `src`.** Here is the third one, whole:

```rust
use std::error::Error;

use crate::subscriber::{Counters, Lost};

const TOPICS: [&str; 2] = ["hashblock", "hashtx"];
/// A hash is far below. For whole blocks, `rawblock`, take 4 MiB: `4 << 20`.
const LARGEST_PART_BYTES: usize = 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct Announcement {
    /// `hashblock` or `hashtx`.
    pub topic: String,
    /// As explorers show it.
    pub hash: String,
    /// How many of this kind were lost just before, those that came while nobody listened included.
    pub missed: Lost,
}

/// Gives each announcement to `see`, until the node stops. Keep `counters` from one call to the next.
pub fn follow(
    address: &str,
    counters: &mut Counters,
    mut see: impl FnMut(Announcement),
) -> Result<(), Box<dyn Error>> {
    let mut node = counters.call(address, &TOPICS, LARGEST_PART_BYTES)?;
    while let Some(message) = node.next_message()? {
        let hash = message.body();
        if hash.len() != 32 {
            return Err(format!("a hash of {} bytes: this is no node", hash.len()).into());
        }
        let hash = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        see(Announcement { topic: message.topic(), hash, missed: counters.lost_before(&message) });
    }
    Ok(())
}
```

After thirty seconds without a word, `subscriber.rs` asks the node whether it is there, and hangs up if nothing comes:

```rust
if heard_before_asking == Some(self.reader.received_bytes()) {
    return Err(io::Error::other("it no longer answers"));
}
heard_before_asking = Some(self.reader.received_bytes());
self.reader.send(&Ping::new().encode())?;
```

At the top of your `main.rs`:

```rust,ignore
mod again;
mod node;
mod subscriber;

use node::follow;
use subscriber::Counters;
```

**3. Call it.** `for_ever` calls again when the node comes back. Keep `counters` from one call to the next: it knows what was missed meanwhile.

```rust,ignore
let mut counters = Counters::default();
again::for_ever("127.0.0.1:28332", |said| eprintln!("{said}"), || {
    follow("127.0.0.1:28332", &mut counters, |news| {
        if let Some(missed) = news.missed.in_words("announcement", "missed") {
            println!("{missed}");
        }
        println!("{} {}", news.topic, news.hash);
    })
});
```

The whole program is in [main.rs](watch-node/main.rs).

### Good to know

- A transaction comes twice, when it arrives and when a block takes it.
- The program says how many announcements were missed, those that came while the line was cut included. Ask the node for them, with [node-command](../ipc/README.md#give-any-command-to-a-node) for example.
- A node that is started again counts from 0, and does not say that it was. After a call that ended, both numbers are given: `3 announcements were missed, or 14 if it was started meanwhile`.
- For whole blocks, take the topic `rawblock`, and parts of 4 MB.
- A node says these things to anybody who calls, without a key, so the program refuses the address of another machine. When your node is on another one, take [carry-news](#listen-from-another-machine).
