# Trust a chain without trusting anybody: eight programs with consensus

Some work is long to do and checked in an instant. Ask for a little of it, and robots leave your contact form alone. Take the result of the work of others, and you have a number that nobody chose: for a raffle that everybody can check, or to say which machines and which accounts are inspected this month.

Bitcoin rests on the same idea. A block starts with 80 bytes, its header, and nobody makes a false one without paying for the electricity. The crate [`bitcoin2050-consensus`](https://github.com/bitcoin-2050/consensus) tells whether a header is good, and gives the numbers that go with it: the difficulty, the work done, the coins created.

**Its speed**: a chain of 50,000 headers is checked by every rule in 31 thousandths of a second. The work of the headers is checked 6.3× faster than with the crate `bitcoin` on ARM, and 1.3× on x86-64: [the table of the crate](https://github.com/bitcoin-2050/consensus). [All the measures](#how-fast).

**Against a quantum computer**: these programs rest on SHA-256 alone, and show no public key that such a computer could start from. As far as is known, it would only try faster, and still need far too many tries to find another list, or another block, with the same hash. The payments that they look at are another matter: a bitcoin is signed on a curve, and such a computer, large enough, would sign in the place of its owner. The work that a form asks for is a price, and no secret: a faster machine, that one or another, pays less.

## Before you start

**You want one of them alone?** [`cookbook take form-guard`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes less than a minute:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-consensus
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `form-guard`, `public-draw`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, on a small chain that is in `sample`. It is of `regtest`, a network that runs on one computer, for tests.

The crate is under the GNU AGPL: if you give others a program built with it, or let them use it over a network, you owe them its source. Yours is closed? The draw of `public-draw` is [a line of Python](#for-your-own-draw), that takes nothing of the crate.

## What do you have?

| You have | Take |
| --- | --- |
| a form that robots fill | [form-guard](#keep-robots-away-from-a-form) |
| machines, accounts or shops to inspect, that nobody must have chosen | [public-draw](#draw-winners-that-nobody-can-choose) |
| a raffle, and people who doubt it | [public-draw](#draw-winners-that-nobody-can-choose) |
| a customer who says that they paid | [was-i-paid](#know-that-you-were-paid-without-a-node) |
| headers from one source or several | [check-headers](#check-a-chain-of-headers-and-choose-between-several) |
| headers that come all day long, and branches that disagree | [follow-branches](#follow-the-right-branch-when-sources-disagree) |
| a payment signed for a later day | [dated-payment](#know-when-a-dated-payment-can-leave) |
| a question about the next halving | [next-halving](#show-the-next-halving) |
| a question about miners who leave | [miners-leave](#see-what-happens-when-miners-leave) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| check a chain of 50,000 headers | 31 ms | 0.14 s |

Each time is the middle one of five. For those of your computer: `python3 speed.py consensus`. It builds what it needs.

## Keep robots away from a form

![A customer writes to a bicycle shop and waits two seconds; a robot that sends ten thousand messages works for hours.](form-guard/cover.svg)

**The situation.** You repair bicycles, and your site has a contact form. Every night, robots fill it with three hundred messages that sell something. You do not want your customers to read deformed letters, nor to send their address to the service of somebody else. With this form, the browser works for some seconds before each message. The customer sees "one moment…". A robot that sends ten thousand messages through a browser works for hours. One that somebody wrote for your form alone does it in much less: against that one, it is the price that goes up.

**How it works.** The server gives a question. The browser tries numbers until the hash of the question, the number and the message is low enough: 65,536 tries on average. The server checks it with one hash. The work covers the message, so it is worth nothing for another one, and each question serves once. The first three messages of a visitor in a minute have this price. The next three cost twice as much, then it doubles again every three messages, up to sixteen times.

![The browser works two seconds before a message is taken: nothing for a person, too much for a robot.](form-guard/drawing.svg)

### Try it

```sh
form-guard serve 8090 messages
```

Open http://127.0.0.1:8090/, write something, send it: it becomes a file in the folder `messages`. In a second terminal, this does the same without a browser:

```sh
form-guard send 127.0.0.1:8090 "Are you open on Sunday?"
```

It answers `thank you, it is sent`.

### On your site

You need a server with Nginx, and a site in `https`: browsers do this work on a secure page alone.

**1. Install the program.** [Rust](https://rustup.rs) builds it, then it goes where programs live:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-consensus --bin form-guard
sudo cp ~/.cargo/bin/form-guard /usr/local/bin/
```

**2. Keep it running.** This writes [form-guard.service](form-guard/form-guard.service) where systemd looks for it. The messages go in `/var/lib/form-guard`, and only the administrator reads them:

```sh
sudo tee /etc/systemd/system/form-guard.service > /dev/null <<'END'
[Unit]
Description=The contact form of my site
After=network.target

[Service]
ExecStart=/usr/local/bin/form-guard serve 8090 /var/lib/form-guard
StateDirectory=form-guard
Restart=always
DynamicUser=yes

[Install]
WantedBy=multi-user.target
END
sudo systemctl daemon-reload && sudo systemctl enable --now form-guard
```

**3. Give it an address of your site.** The program listens to its own machine alone, on the port 8090. In the file of your site, for instance `/etc/nginx/sites-available/my-site`, add this:

```nginx
location /contact/ {
    proxy_pass http://127.0.0.1:8090/;
    proxy_set_header X-Real-IP $remote_addr;
}
```

The second line says who asks: without it, all your visitors pay for the one who sends too much.

```sh
sudo nginx -t && sudo systemctl reload nginx
```

**4. Look.** Open `https://my-site.example/contact/` and send yourself a word, then `sudo ls /var/lib/form-guard`. To give the page the look of your site, change [page.html](form-guard/page.html) and build again.

When the program stops while somebody writes, or when its disk is full, they read a sentence and not the error of Nginx, and their message is still in the box. `journalctl -u form-guard` gives you the reason.

### In your project

**In one command:** [`cookbook add form-guard`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-consensus bitcoin2050-primitives bitcoin2050-timed-stream getrandom
```

**2. Copy [guard.rs](form-guard/guard.rs) in your folder `src`.** It knows nothing of the web: it asks a question, and takes a message or says why not. This is the check:

```rust
use std::collections::VecDeque;
use std::fmt;
use std::net::IpAddr;
use std::num::NonZeroU64;

use bitcoin2050_consensus::{
    NetworkParameters, U256, check_proof_of_work_of_hash, derive_target, encode_compact,
};
use bitcoin2050_primitives::{BlockHash, Hash256, HmacSha256, hex};
```

```rust
/// The message of `stamped`, once its work was checked: one hash. `stamped` is the question, a number and the message, with a space
/// between them.
pub fn take<'text>(
    &mut self,
    stamped: &'text str,
    now: u64,
    address: &str,
) -> Result<&'text str, Refusal> {
    let mut parts = stamped.splitn(3, ' ');
    let (Some(question), Some(_number), Some(message)) =
        (parts.next(), parts.next(), parts.next())
    else {
        return Err(Refusal::Unreadable);
    };
    if message.trim().is_empty() {
        return Err(Refusal::Empty);
    }
    let Ours { signed, asked_at, bits } =
        self.read_question(question).ok_or(Refusal::NotOurQuestion)?;
    if asked_at + LIFE_OF_A_QUESTION_SECONDS < now {
        return Err(Refusal::TooLate);
    }
    if self.taken.iter().any(|taken| taken.signed == signed) {
        return Err(Refusal::SentAlready);
    }
    check_proof_of_work_of_hash(stamp_of(stamped), bits, &RULES)
        .map_err(|_| Refusal::WithoutItsWork)?;
    // The price is that of now. Without this, a robot asks for a thousand questions while they are cheap, and answers them all.
    if target_of(bits) > target_of(self.bits(now, address)) {
        return Err(Refusal::PriceWentUp);
    }
    self.taken.retain(|taken| taken.time + LIFE_OF_A_QUESTION_SECONDS >= now);
    let (signed, visitor) = (signed.to_owned(), visitor_at(address));
    self.taken.push_back(Taken { time: now, signed, visitor });
    Ok(message)
}
```

**3. Call it** from your own server, at two addresses: one that gives a question, and one that takes the message. Put the header `X-Form-Guard: 1` on both answers: the page shows what comes with it, and for anything else says that the server does not answer. With no server yet, copy [server.rs](form-guard/server.rs), [page.html](form-guard/page.html) and [http_message.rs](../utxo-store/shared/http_message.rs) too, with `mod server;` and `mod http_message;` beside `mod guard;`. This is how it calls the guard, and [main.rs](form-guard/main.rs) starts it all:

```rust
let taken = locked(guard).take(body, now, visitor);
Ok(match taken {
    Ok(message) => match keep(message) {
        Ok(()) => Answer::text("200 OK", "thank you, it is sent".to_owned()),
        // The disk is full, or the folder is gone. The reason is for you, and a sentence for the customer.
        Err(error) => {
            writeln!(io::stderr(), "a message could not be kept: {error}").ok();
            Answer::text("500 Internal Server Error", NOT_KEPT.to_owned())
        }
    },
    // The page knows by this number that it must ask again.
    Err(refusal @ Refusal::PriceWentUp) => Answer::text("409 Conflict", refusal.to_string()),
    Err(refusal) => Answer::text("403 Forbidden", refusal.to_string()),
})
```

### Good to know

- **For a login page**, the same questions slow down those who try passwords. In `price`, count the wrong passwords of the last minute in place of the messages.
- It slows robots down, and does not stop somebody who wants you in particular: a program written for your form does in some milliseconds what a browser does in seconds. What it changes is the price of ten thousand messages.
- The price is the one of the moment when the message arrives. A robot that asks for a thousand questions in advance gains nothing, and the page asks for another question by itself when the price went up on the way.
- A flood that comes from a thousand places at once raises the price for everybody, up to sixteen times, for as long as it lasts: a customer then waits for some twenty seconds, sometimes a minute.
- The program gives questions, and takes messages. Nobody reads a message through it, from any page: they are files on your server.
- Each client has a thread, and five seconds for its whole request. Nginx passes a request on once it is whole, so those who send a letter now and then hold nothing here. With something else in front, that passes them on, 200 of them may keep the program waiting at once: then the first one gives its place to the next who comes.
- A message holds 64 KB at most. The box of the page stops at 10,000 letters, which a robot does not see.
- The time depends on the device: an old telephone needs several times that of a new computer. Change `TRIES` if your customers wait too long.

## Draw winners that nobody can choose

![A club gives away three bicycles; the winners come from a number that did not exist when the list was published, and everybody finds the same names.](public-draw/cover.svg)

**The situation.** Your club gives away three bicycles, and two hundred people take part. Last year somebody said that the cousin of the president won. This year, you announce on Monday: "the winners come from the block 983,000 of Bitcoin", and you publish the list. That block does not exist yet, and nobody in the world can say what it will be. On Friday it is there, and anybody draws the same three names at home.

**How it works.** Each line of the list is hashed with the block, and the lowest hashes win. What you announce has a fingerprint, of the list, the block and the number of winners together: whoever changes one of the three afterwards is seen.

**In thirty years**: still shows a change. The fingerprint and the draw rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to find another list with the same one. It says neither who announced it nor when: the page where you publish it does.

![A block that does not exist yet is announced; once it is there, everyone draws the same winners.](public-draw/drawing.svg)

### Try it

First, the block and how many win. It gives two lines, to publish with the list. Here it is the block 110 of the sample, and there are three winners:

```sh
public-draw announce consensus/public-draw/entrants.txt 110 3
```

```text
block 110, winners 3, entrants 20, list 13a09f7445dca778f1d8e871f6edcf78e9ccf9333fd66240fce82e9e9eba425e
fingerprint 6f0ce276e44812df511c762ed9540f99c63b3d88ae51d80366749e11c80ef22f
```

Then, once the block is there, the draw. With another list, another block or four winners, it says "this is not what was announced":

```sh
public-draw draw regtest sample/headers.hex 110 consensus/public-draw/entrants.txt 6f0ce276e44812df511c762ed9540f99c63b3d88ae51d80366749e11c80ef22f 3
```

```text
block 110: 09cd8e5c8b0f9c69c219be357acb41ed7a74caa28826811db41b6a2d768e48a0
1: Rosa
2: Omar
3: Samuel
```

### For your own draw

1. **Choose the block.** Any site that shows blocks says the height of the last one. Add 144 for each day to wait.
2. **Publish**, before that block, the list and the two lines of `announce`, where everybody sees the day: a poster, a newspaper, a mail to all.
3. **Wait** until six more blocks came after it. The last ones can still be replaced, and the program refuses to draw before.
4. **Draw**, with the headers of the chain, 80 MB: [get-headers](../p2p/README.md#get-the-headers-of-the-whole-chain-and-keep-them) asks the network for them, which takes about a minute. Everybody uses their own: nobody has to believe the file of the organizer. One file serves for every draw: the next time, only the headers since then are fetched, 11 KB a day.

Somebody without this program checks it with Python. First the fingerprint. That of the list is of the names alone, one a line, and that of the announcement of its first line. It leaves out the spaces around a name as the program does, and the program refuses the few characters that Python alone takes for spaces:

```sh
python3 -c "from hashlib import sha256 as h; names = [n.strip() for n in open('consensus/public-draw/entrants.txt', encoding='utf-8-sig') if n.strip()]; l = h('\n'.join(names).encode()).hexdigest(); print(h(f'block 110, winners 3, entrants {len(names)}, list {l}'.encode()).hexdigest())"
```

Then a line. For Rosa, the 17th name, this must give the lowest of the twenty numbers. An empty line does not count:

```sh
python3 -c "from hashlib import sha256 as h; print(h(h(b'09cd8e5c8b0f9c69c219be357acb41ed7a74caa28826811db41b6a2d768e48a0 17').digest()).hexdigest())"
```

### In your project

**In one command:** [`cookbook add public-draw`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-consensus bitcoin2050-primitives unicode-normalization
```

**2. Copy [raffle.rs](public-draw/raffle.rs), [checked_chain.rs](shared/checked_chain.rs) and [counted.rs](../compact-encoding/shared/counted.rs) in your folder `src`.** The first draws, the second makes sure that the block is one of the real chain, and the last one writes `1 winner`, or `2 winners`. Here is the draw:

```rust
use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;

use bitcoin2050_primitives::{BlockHash, Hash256, Sha256, hex};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
```

```rust
/// Each line of the list is hashed with the block: the lowest hashes win, in their order.
pub fn draw<'list>(
    block: &BlockHash,
    entrants: &'list Entrants,
    winners: usize,
) -> Result<Vec<&'list str>, String> {
    refuse_a_bad_number(winners, entrants.names.len())?;
    let mut tickets: Vec<(Hash256, &str)> = (1..)
        .zip(&entrants.names)
        .map(|(line, name)| (ticket_of(block, line), name.as_str()))
        .collect();
    tickets.sort_by_key(|(hash, _)| *hash.as_bytes());
    Ok(tickets.into_iter().take(winners).map(|(_, name)| name).collect())
}
```

At the top of your `main.rs`:

```rust,ignore
mod counted;
mod raffle;

use std::path::Path;
use std::{fs, io};

use raffle::{Announcement, Entrants, draw, fingerprint_in};
```

**3. Call it,** as [main.rs](public-draw/main.rs) does, here with the files of the draw above. For the real chain, the network is `mainnet`:

```rust,ignore
mod checked_chain;
use checked_chain::{CheckedChain, block_of_the_draw, now, parameters_of, read_headers};
```

```rust,ignore
let entrants = read_list("entrants.txt")?;
let (height, winners) = (110, 3);
let announced = "6f0ce276e44812df511c762ed9540f99c63b3d88ae51d80366749e11c80ef22f";
Announcement::new(&entrants, height, winners)?.check(&fingerprint_in(announced)?)?;
// The whole chain, with all its work: a few headers made for this draw are refused.
let headers = read_headers(Path::new("headers.hex"))?;
let chain = CheckedChain::check_whole(headers, parameters_of("regtest")?, now()?)?;

let block = block_of_the_draw(&chain, height)?;
println!("{}", draw(&block, &entrants, winners)?.join("\n"));
```

`Entrants::read` makes the entrants of a text that has a name a line, and refuses those that could be taken for one another:

```rust
fn read_list(file: &str) -> Result<Entrants, String> {
    let list = fs::read_to_string(file).map_err(|error| match error.kind() {
        io::ErrorKind::InvalidData => {
            format!("{file}: save it as UTF-8, so that all read the same names")
        }
        _ => format!("{file}: {error}"),
    })?;
    Entrants::read(&list).map_err(|error| format!("{file}: {error}"))
}
```

`read_list` is in [main.rs](public-draw/main.rs).

### Good to know

- **One name, one ticket.** `announce` refuses a name that is there twice, and says where, however it is written: `Ana` and `ANA`, a space more, the `é` of another keyboard, the bold letters of a social network, or a letter that shows nothing. Two people have the same name? Write what tells them apart: `Ana, of the bakery`.
- The first letter of `Аna` may come from a Russian keyboard, and look the same. A word with letters of two such alphabets is refused, and a whole word that looks like one of ours is the same name. The names of every country are taken, in their own letters.
- **People are yours to check.** The program compares names. It does not know that `Ana` and `Ana Maria` are one person, nor that `lan` is Ian, written with a small L. Publish the list some days before the block: everybody looks for their neighbor in it.
- The headers must be those of the whole chain, with all its work. An organizer who makes nine headers at home, and chooses the winner with them, is refused.
- A miner who finds the block and dislikes the result can throw it away, and loses its reward, more than three bitcoins. Do not draw something worth more than that.
- The same serves for the order of speakers, the accounts to inspect this month, or who goes first. A list of numbers has no neighbor to look at it: `BAL-0` and `BAL-O` are two entrants here. Compare it with the register that it comes from before you announce it.
- **Two groups of the same size**, for the trial of a medicine: draw 120 winners among 240 patients. They are the first group, and the others the second one. Neither the doctor nor who pays has chosen. Somebody who comes later is in another draw, with another block.
- Your program is closed, and cannot take the AGPL? The draw itself is the line of Python above: a hash of the block, a space and a number. What the crate adds is to know, without believing anybody, that the block is of the real chain.

## Know that you were paid, without a node

![You sell cheese at a market; your phone checks by itself that a payment is in the chain, and counts each payment once.](was-i-paid/cover.svg)

**The situation.** You sell cheese at a market, with a telephone. A customer pays, and shows you their screen: "sent". Your telephone cannot hold a node, which takes hundreds of gigabytes. The site that you ask could lie, or be the site of the customer. With the headers of the chain, 80 MB, a proof of a few hundred bytes is enough, whoever gives it. And the next customer, who read that payment in the chain, cannot show it as their own.

**How it works.** The transactions of a block are hashed two by two, up to one hash that is in the header. The proof has the hashes that lead from your payment to that one. To make a false one, somebody would have to find a block. A payment that was counted goes in a list, and does not count again.

**One address for each sale.** Your wallet makes a new one each time that you ask for it, for nothing, and a payment then says by itself whose it is. With the same address for everybody, two people can show you the same payment: the program counts it once, and cannot say which of the two made it.

**In thirty years**: still shows that the payment is in its block. The proof rests on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to make a false one. It does not say who paid.

![A server gives a proof of a few hundred bytes; your headers say whether it is true.](was-i-paid/drawing.svg)

### Try it

The first command plays the server, which has the blocks. The second one is yours, with the address that you gave to this customer, and your list:

```sh
was-i-paid prove sample/blocks.hex fd0bb53138ce92850f101f2b431eb81f53b2140ecb83644543c2498cbd264308 proof.json
was-i-paid check regtest sample/headers.hex sample/transaction.hex proof.json bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa counted.txt
```

```text
proof.json proves fd0bb53138ce92850f101f2b431eb81f53b2140ecb83644543c2498cbd264308
bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa received 1.25000000 under 10 blocks
```

Somebody shows you this payment again. The second command, a second time, ends with an error:

```text
was-i-paid: counted.txt, line 1: this payment was counted already
```

### In your project

**In one command:** [`cookbook add was-i-paid`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-consensus bitcoin2050-primitives serde_json
```

**2. Copy [payment.rs](was-i-paid/payment.rs), [counted.rs](was-i-paid/counted.rs), [checked_chain.rs](shared/checked_chain.rs), [whole_file.rs](shared/whole_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one checks the payment, the second one keeps your list, the third one checks the headers, and the last one writes a file that is whole after a power cut:

```rust
use std::error::Error;

use bitcoin2050_primitives::address::{AddressPrefixes, decode_destination};
use bitcoin2050_primitives::{
    Hash256, MerkleProof, SerializedAmount, Transaction, TransactionOutput, Txid,
};
use serde_json::Value;

use crate::checked_chain::CheckedChain;
```

```rust
/// How many blocks would have to be made again to undo this payment. An error when the proof does not lead to a block of `chain`.
pub fn confirmations(&self, chain: &CheckedChain) -> Result<usize, Box<dyn Error>> {
    let height = self.proof["block_height"].as_u64().ok_or("the proof has no block_height")?;
    let height = usize::try_from(height).map_err(|_| "no chain has such a block_height")?;
    let header = chain
        .headers
        .get(height)
        .ok_or_else(|| format!("the header of block {height} is not here yet"))?;

    // The hash of the transaction is computed here, from the whole of it, and never taken from who gives the proof.
    let (txid, proof) = (self.transaction.txid(), self.merkle_proof()?);
    if proof.root_from(&txid) != header.merkle_root {
        return Err(format!("the proof does not lead to block {height}").into());
    }
    if has_a_transaction_on_its_way(&txid, &proof) {
        return Err("this proof goes through another transaction: it is a trick".into());
    }
    Ok(chain.headers.len() - height)
}
```

At the top of your `main.rs`:

```rust,ignore
mod checked_chain;
mod counted;
mod held_file;
mod payment;
mod whole_file;

use std::fs;
use std::path::Path;

use bitcoin2050_primitives::{Transaction, hex};

use checked_chain::{CheckedChain, now, parameters_of, read_headers};
use counted::count_once;
use payment::Payment;
```

**3. Call it.** Electrum servers give the proof in this form, in answer to `blockchain.transaction.get_merkle`, and the transaction in answer to `blockchain.transaction.get`. Six blocks here, then the payment counts, once:

```rust,ignore
let transaction = hex::decode(fs::read_to_string("payment.hex")?.trim())?;
let payment = Payment {
    transaction: Transaction::decode_exact(&transaction)?,
    proof: serde_json::from_str(&fs::read_to_string("proof.json")?)?,
};
let headers = read_headers(Path::new("headers.hex"))?;
let chain = CheckedChain::check_whole(headers, parameters_of("mainnet")?, now()?)?;
let address = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq";
let received = payment.amount_to(address)?.to_decimal();
if payment.confirmations(&chain)? < 6 {
    return Err("not counted yet, look again in an hour".into());
}
// The last thing to do: from here on, whoever shows this payment again is refused.
count_once(Path::new("counted.txt"), &payment.coins_to(address)?, &format!("{received} {address}"))?;
println!("{address} received {received}");
```

The whole program is in [main.rs](was-i-paid/main.rs).

### Good to know

- The proof, the transaction and the headers may come from anybody: the amount and the address are read in the transaction itself, its hash is computed on your side, and the headers must hold the work of the real chain. The price is yours to compare with the amount.
- Keep `counted.txt`, and copy it with the rest of your accounts: a new list knows nothing of the payments of yesterday. Several tills on one computer may share it, and a payment shown to two of them at the same moment counts once. The power failed while you were looking at a payment? If it was counted, it is the last line of the list, with its amount and its address.
- **A server can still hide something**: the last blocks, or a payment. Ask two of them.
- One block is enough for a cheese. For a car, wait for six: write `6` after the list. Until then the command ends with an error, and the payment is not counted yet.
- Keep your headers in a file, and ask for the new ones each day: a year of them takes 4 MB.

## Check a chain of headers, and choose between several

![Three servers tell you three stories about the chain; you check the work behind each one and follow the true one.](check-headers/cover.svg)

**The situation.** You start a wallet, a bridge or an explorer, and three servers each send you the headers of the chain. They do not agree, and one of them may lie. The longest chain is not the one to follow: a long one can be easy to make. Check each header by every rule, add up the work, and follow the one that has the most.

![Headers from several sources are checked by every rule, and the chain with the most work wins.](check-headers/drawing.svg)

### Try it

Give one file for each source. A second one is made here, which stops too early, and a third one, which lies:

```sh
sed 100q sample/headers.hex > short.hex
sed '51s/^00/01/' sample/headers.hex > lies.hex
check-headers regtest lies.hex short.hex sample/headers.hex
```

```text
lies.hex: refused: header 50: its hash 9bd13d58c72ba8f64c5b7265045534916ee96c671451b2e4846beb022bbb9aac is above the target of its difficulty 0x207fffff: the work was not done
short.hex: height 99, 200 hashes of work
sample/headers.hex: height 122, 246 hashes of work
follow sample/headers.hex: its last block is 5611dd35aad5e6bb5dbb83e3f23057a77020c59ca068250c13b6ac982564632a
```

### In your project

**In one command:** [`cookbook add check-headers`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-consensus bitcoin2050-primitives
```

**2. Copy [checked_chain.rs](shared/checked_chain.rs) in your folder `src`.** It reads headers and checks them:

```rust
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, ChainParameters, HeaderContext, U256, UnixTimeSeconds,
    check_header,
};
use bitcoin2050_primitives::{BlockHash, BlockHeader, ChainWork, hex};
```

```rust
/// `now` is your clock: a header more than two hours ahead of it is refused today, and good tomorrow.
pub fn check(
    headers: Vec<BlockHeader>,
    network: &ChainParameters,
    now: UnixTimeSeconds,
) -> Result<Self, String> {
    let first = headers.first().ok_or("no header")?;
    // Nothing comes before the first header: it is known, not checked.
    if first.block_hash() != network.genesis_block_hash() {
        return Err("the first header is not that of this network".to_owned());
    }
    let mut accepted = vec![AncestorHeader::from(first)];
    let (mut last_hash, mut work) = (first.block_hash(), ChainWork::of_target(first.bits));
    for (parent_height, header) in (0..).zip(headers.iter().skip(1)) {
        let height = parent_height + 1;
        if header.previous_block_hash != last_hash {
            return Err(format!("header {height} does not follow header {parent_height}"));
        }
        let context = HeaderContext {
            network: network.consensus(),
            parent_height: BlockHeight::new(parent_height),
            ancestry: &accepted,
            current_time: now,
        };
        check_header(header, &context)
            .map_err(|error| format!("header {height}: {}", error.explanation()))?;
        accepted.push(AncestorHeader::from(header));
        last_hash = header.block_hash();
        work = work.plus(ChainWork::of_target(header.bits));
    }
    let is_whole = U256::from(work) >= network.minimum_chain_work();
    Ok(Self { headers, work, is_whole })
}
```

At the top of your `main.rs`:

```rust,ignore
mod checked_chain;

use std::path::Path;

use checked_chain::{CheckedChain, now, parameters_of, read_headers};
```

**3. Call it** for each source, and follow the chain that took the most work, not the longest. At equal work, the first one seen stays:

```rust,ignore
let (network, now) = (parameters_of("mainnet")?, now()?);
let mut best: Option<CheckedChain> = None;
for source in ["node-1.hex", "node-2.hex", "node-3.hex"] {
    let headers = read_headers(Path::new(source));
    match headers.and_then(|headers| CheckedChain::check(headers, network, now)) {
        Ok(chain) if !chain.is_whole => println!("{source}: too few: not the whole chain"),
        Ok(chain) => {
            if best.as_ref().is_none_or(|best| chain.work > best.work) {
                best = Some(chain);
            }
        }
        Err(refusal) => println!("{source}: refused: {refusal}"), // the others still count
    }
}
let chain = best.ok_or("no source has the whole chain")?;
println!("follow the one that ends at block {}", chain.height());
```

The whole program is in [main.rs](check-headers/main.rs).

### Good to know

- `check` tells whether the headers follow the rules, and `is_whole` whether they hold the work of the real chain. Anybody makes a short and easy chain that follows every rule: for money, call `check_whole`, which refuses it.
- You give the time, since the crate reads no clock. A header more than two hours ahead is refused today, and good tomorrow.
- A node gives such lines with `getblockheader <hash> false`, and [get-headers](../p2p/README.md) asks the network for them.
- A million headers take less than a second, and 90 MB of memory.

## Follow the right branch when sources disagree

![For ten minutes there are two versions of the chain; when one wins, you know at once which customer to look at again.](follow-branches/cover.svg)

**The situation.** Your service credits a customer when a block arrives. One evening, two miners find a block at the same moment, and for ten minutes there are two chains. You credited a payment that is in one of them, and the other one wins. A service that keeps both branches knows at once which blocks to undo, and which payment to look at again.

![Two branches are kept for a while; when one wins, the blocks of the other are undone.](follow-branches/drawing.svg)

### Try it

A first source sends a branch that will lose, a second one the chain that wins:

```sh
follow-branches regtest sample/other-branch.hex sample/headers.hex
```

```text
sample/headers.hex: more work on another branch: undo the blocks after 114
follow the chain that ends at block 122, 5611dd35aad5e6bb5dbb83e3f23057a77020c59ca068250c13b6ac982564632a
```

### In your project

**In one command:** [`cookbook add follow-branches`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-consensus bitcoin2050-primitives
```

**2. Copy [branches.rs](follow-branches/branches.rs) in your folder `src`,** and [checked_chain.rs](shared/checked_chain.rs) if you read headers from files, as here. Give `HeaderStore` each header as it comes, the first block of the network before the others. Its answer says what to do with the header, and with who sent it:

```rust
use std::cell::Cell;
use std::collections::HashMap;

use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, ChainParameters, ContextError, HeaderAncestry, HeaderCheckError,
    HeaderContext, U256, UnixTimeSeconds, check_header,
};
use bitcoin2050_primitives::{BlockHash, BlockHeader, ChainWork};
```

```rust
/// What to do with a header, and with who sent it.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    AlreadyKnown,
    /// On the branch to follow, or on one that has less work.
    Accepted,
    /// Its branch now has the most work: the blocks after that height are no longer the same.
    NewChain {
        undo_after: u32,
    },
    /// It leaves the chain too long ago to win: it is not kept.
    TooFarBehind,
    /// The headers before this one are not here: ask for them.
    AskForItsParent,
    /// It may be good later: nobody is to blame.
    AskAgainLater,
    /// It breaks a rule, said in words: do not listen to who sent it any more.
    Refused(String),
}
```

At the top of your `main.rs`:

```rust,ignore
mod branches;
mod checked_chain;

use std::path::Path;

use branches::{Answer, HeaderStore};
use checked_chain::{now, parameters_of, read_headers};
```

**3. Call it.** Give the store each header as it comes, and look at the answer. Here they come from two files, the first one with the whole chain of the network:

```rust,ignore
let mut store = HeaderStore::new(parameters_of("regtest")?);
let now = now()?;
for source in ["other-branch.hex", "headers.hex"] {
    for header in &read_headers(Path::new(source))? {
        let hash = header.block_hash();
        match store.receive(header, now)? {
            Answer::AlreadyKnown | Answer::Accepted => {}
            Answer::NewChain { undo_after } => println!("undo the blocks after {undo_after}"),
            Answer::TooFarBehind => println!("{hash} leaves the chain too long ago to win"),
            Answer::AskForItsParent => println!("{hash} follows a block that nobody sent"),
            Answer::AskAgainLater => println!("{hash} is ahead of the clock: ask again later"),
            Answer::Refused(why) => println!("{hash} is refused: {why}"),
        }
    }
}
let (height, hash) = store.tip().ok_or("no source sent the whole chain")?;
println!("follow the chain that ends at block {height}, {hash}");
```

A source of which one header is refused is not worth the next ones: leave it there. `receive_all` does it, and [main.rs](follow-branches/main.rs) calls it with whole files.

### Good to know

- **Strangers cannot fill the memory.** A branch that leaves the chain more than a week ago is not kept: the first blocks were easy, and false ones after them would cost nearly nothing. And a source counts only once its chain has the work of the real one.
- It keeps everything in memory: 490 MB at most for a million headers, the time to read them, five seconds, included.
- An error of `receive` is no verdict: it says that a header is missing in the store.

## Know when a dated payment can leave

![You sign the rent before you leave for the sea; the payment waits for its day, and the network refuses it before.](dated-payment/cover.svg)

**The situation.** You will be at sea on the first of February, and the rent is due that day. You sign the payment now, dated, and leave it with a friend. Until its day, the network refuses it. Your friend has a file, and one question: can it leave today?

**How it works.** The network does not read the clock on the wall. It takes the middle one of the last eleven times written in the blocks, which is about an hour late. So a payment for midnight leaves near one in the morning.

![A payment signed today for a later day: the program says when the network will take it.](dated-payment/drawing.svg)

### Try it

```sh
dated-payment regtest sample/headers.hex sample/transaction.hex
```

```text
it can leave now, in block 123
```

For one that must wait, it says `it can leave in 30 days and 2 hours`, or in how many blocks, and ends with an error. So a script tries every hour, and sends the payment the first time that it can:

```sh
dated-payment mainnet headers.hex rent.hex && <the command that sends a transaction with your node>
```

### In your project

**In one command:** [`cookbook add dated-payment`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-consensus bitcoin2050-primitives
```

**2. Copy [dates.rs](dated-payment/dates.rs), [checked_chain.rs](shared/checked_chain.rs) and [counted.rs](../compact-encoding/shared/counted.rs) in your folder `src`.** The first reads the date, the second gives the clock of the blocks, and the last one writes `1 day`, or `2 days`:

```rust
use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, HeaderContext, LOCKTIME_THRESHOLD, NetworkParameters,
    SEQUENCE_FINAL, UnixTimeSeconds, is_final_lock_time, median_time_past,
};
use bitcoin2050_primitives::{Transaction, TransactionInput};

use crate::checked_chain::CheckedChain;
```

```rust
pub fn departure_of(transaction: &Transaction, clock: Clock) -> Departure {
    let lock_time = transaction.lock_time;
    let sequences = || transaction.inputs.iter().map(|input| input.sequence);
    // The mistake that loses the date: a wallet that writes the last sequence, ffffffff, in every input.
    if lock_time != 0 && sequences().all(|sequence| sequence == SEQUENCE_FINAL) {
        return Departure::NowWhateverItsDate;
    }
    if is_final_lock_time(lock_time, sequences(), clock.next_height, clock.median_time) {
        return Departure::Now;
    }
    // The same field holds a height or a time in seconds: the small numbers are heights.
    if lock_time < LOCKTIME_THRESHOLD {
        let height = lock_time + 1;
        let blocks_to_wait = height.saturating_sub(clock.next_height.value());
        return Departure::InBlock { height, blocks_to_wait };
    }
    Departure::InSeconds(i64::from(lock_time) + 1 - clock.median_time.seconds())
}
```

At the top of your `main.rs`:

```rust,ignore
mod checked_chain;
mod counted;
mod dates;

use std::fs;
use std::path::Path;

use bitcoin2050_primitives::{Transaction, hex};

use checked_chain::{CheckedChain, now, parameters_of, read_headers};
use counted::counted;
use dates::{Age, Clock, Departure, age_wanted_by, departure_at_age, departure_of};

const TOO_EARLY: &str = "too early: the network would refuse it";
const DATE_IS_LOST: &str = "nothing holds this payment until its date: sign it again, or send it yourself if it may leave today";
```

**3. Call it,** as [main.rs](dated-payment/main.rs) does. The headers are those of the whole chain, in hexadecimal, one a line:

```rust,ignore
let text = fs::read_to_string("rent.hex")?;
let transaction = Transaction::decode_exact(&hex::decode(text.trim())?)?;
let (network, headers) = ("mainnet", "headers.hex");
// For a payment that waits for the age of its coins: the heights of the blocks where they came, one for each input.
let coin_heights: &[String] = &[];
```

```rust
let headers = read_headers(Path::new(headers))?;
let chain = CheckedChain::check_whole(headers, parameters_of(network)?, now()?)?;
let clock = Clock::of_chain(&chain)?;

// It leaves once its day has come, and once each of its coins is old enough: the last of these counts.
let date = departure_of(&transaction, clock);
let coins = waits_of_the_coins(&transaction, coin_heights, &chain)?;
```

```rust,ignore
may_be_sent(&date, &coins)?;
```

Send the payment after this line, and not when `date` says that it can leave: a date that was lost says so too. `waits_of_the_coins` and `may_be_sent` are in [main.rs](dated-payment/main.rs). The first asks `departure_at_age` for each input that wants an old coin.

### Good to know

- **A dated payment is a promise, not a deposit.** Until its day, whoever signed can spend the same coins elsewhere.
- The date of a transaction is one number, for two things: under 500,000,000 it is the height of a block, above it is a time in seconds.
- The program finds the mistake that loses the date: when every input carries the last sequence, `ffffffff`, the date is written and does not count. The network would take the payment today, months too soon. So the program says it, and ends with an error: a script sends nothing before you have read why.
- An input may also wait for its coin to have a certain age. The program then asks in which block each coin came, and counts from there: give the heights after the transaction, one for each input. Until it knows, it ends with an error, so that a script does not send too early.
- When a payment waits for the age of a coin and for its date, the program says both, one a line. It leaves after the last one.

## Show the next halving

![Readers ask when the new bitcoins of each block are cut in half; your site says how many days are left.](next-halving/cover.svg)

**The situation.** Your site shows the price, and readers ask every day when the next halving is. Every four years or so, the coins that a block creates are cut in half. You want three lines that are right the day before, the day itself and the day after, when everybody looks.

![From the height of the last block: what it creates, and when that is cut in half.](next-halving/drawing.svg)

### Try it

Give the height of the last block:

```sh
next-halving 981000
```

```text
20128128.12500000 bitcoins were created up to block 981000
block 981001 creates 3.12500000
it is cut in half at block 1050000, in 69000 blocks: about 479 days
```

### In your project

**In one command:** [`cookbook add next-halving`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The second one writes an amount as people read it:

```sh
cargo add bitcoin2050-consensus bitcoin2050-primitives
```

**2. Copy [halving.rs](next-halving/halving.rs) in your folder `src`.** It has the date, what a block creates, and the total:

```rust
use bitcoin2050_consensus::{BlockHeight, NetworkParameters, block_subsidy_sats};

const NETWORK: NetworkParameters = NetworkParameters::MAINNET;
```

```rust
/// When what the block after `last_height` creates is cut in half. Nothing once there is nothing left to cut.
pub fn next_halving(last_height: u32) -> Option<Halving> {
    if created_after(last_height) == 0 {
        return None;
    }
    let interval = NETWORK.subsidy_halving_interval_blocks().get();
    let next_block = last_height.checked_add(1)?;
    let height = (next_block / interval + 1).checked_mul(interval)?;
    let blocks_left = height - last_height;
    let seconds = u64::from(blocks_left) * u64::from(NETWORK.target_spacing_seconds().get());
    Some(Halving { height, blocks_left, days_left: seconds / SECONDS_PER_DAY })
}
```

At the top of your `main.rs`:

```rust,ignore
mod halving;

use bitcoin2050_primitives::SerializedAmount;

use halving::{created_after, next_halving};
```

**3. Call it,** with the height of the last block:

```rust,ignore
let height = 900_000;
let created = SerializedAmount(created_after(height).try_into()?);
println!("the next block creates {} BTC", created.to_decimal());
match next_halving(height) {
    Some(halving) => println!("cut in half at block {}, in about {} days", halving.height, halving.days_left),
    None => println!("nothing is left to cut"),
}
```

`created_up_to` gives all that there is, in satoshis too. The whole program is in [main.rs](next-halving/main.rs).

### Good to know

- The days are counted at ten minutes a block. The real date moves by weeks, since miners come and go: say "about".
- The total is what the rules allow. A few miners claimed less than their due, and what they left does not exist.
- The amounts are in satoshis, whole numbers: a bitcoin is 100,000,000 of them. `SerializedAmount(satoshis.try_into()?).to_decimal()` writes them in bitcoins.

## See what happens when miners leave

![Nineteen miners out of twenty leave in one day; you tell your director how long payments will be slow.](miners-leave/cover.svg)

**The situation.** You run the treasury of a company that is paid in bitcoins. In the summer of 2021, a country where half of the machines were turned them off within weeks. Your director asks what a day like that would do to you: how long would a payment take, and until when?

**How it works.** Every 2,016 blocks, the network looks at how long they took, and changes the difficulty so that the next ones take ten minutes each. It never changes it by more than four times at once. The program makes up the times of the blocks, and asks this rule itself.

![Nineteen miners out of twenty leave: blocks get slow, then the difficulty follows.](miners-leave/drawing.svg)

### Try it

Give the difficulty of the last block, as it is written in its header, in hexadecimal, and the percentage of the miners that stay. Here, one out of twenty:

```sh
miners-leave 17021369 5
```

```text
after block difficulty     a block    it lasts
          0   135.59 T   200.0 min  280.0 days
       2016    33.90 T    50.0 min   70.0 days
       4032     8.47 T    12.5 min   17.5 days
       6048     6.78 T    10.0 min   14.0 days
```

Blocks are slow for a year. With half of the miners, it is over in four weeks. Above 100, miners come instead of leaving.

### In your project

**In one command:** [`cookbook add miners-leave`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-consensus bitcoin2050-primitives
```

**2. Copy [simulation.rs](miners-leave/simulation.rs) in your folder `src`.** This part asks the rule of the network for the next difficulty:

```rust
use std::error::Error;
use std::ops::RangeInclusive;
use std::time::Duration;

use bitcoin2050_consensus::{
    AncestorHeader, BlockHeight, HeaderContext, NetworkParameters, UnixTimeSeconds, derive_target,
    expected_bits,
};
use bitcoin2050_primitives::ChainWork;
```

```rust
/// The rule of the network itself, on the times that the simulation wrote.
fn next_bits(chain: &[AncestorHeader]) -> Result<u32, Box<dyn Error>> {
    let last = chain.last().ok_or("no block")?;
    let context = HeaderContext {
        network: &NETWORK,
        parent_height: BlockHeight::new(u32::try_from(chain.len())? - 1),
        ancestry: chain,
        current_time: UnixTimeSeconds::new(last.time.into()),
    };
    Ok(expected_bits(last.time, &context)?)
}
```

At the top of your `main.rs`:

```rust,ignore
mod simulation;

use std::io::{self, Write};

use bitcoin2050_consensus::difficulty_of;

use simulation::{Period, simulate};

const MINUTE: f64 = 60.0;
```

**3. Call it,** as [main.rs](miners-leave/main.rs) does. The difficulty is in hexadecimal: `17021369`, that has no letter in it, is `0x1702_1369` in Rust. Without the `0x`, the simulation starts from another difficulty, and says nothing of it:

```rust,ignore
let (bits, percentage) = (0x1702_1369, 5.0);
```

```rust
let periods = simulate(bits, percentage)?;
let mut output = io::stdout().lock();
writeln!(
    output,
    "{:>11} {:>10} {:>11} {:>11}",
    "after block", "difficulty", "a block", "it lasts"
)?;
for period in &periods {
    writeln!(output, "{}", line_of(period))?;
}
```

`line_of` and `short` are in [main.rs](miners-leave/main.rs).

### Good to know

- They all leave at once here, just after a change of the difficulty: this is the worst case.
- A block takes ten minutes on average, and any one of them may take an hour. The table gives the average.
- `17021369` is the field `bits` of a header, in hexadecimal. Every site that shows blocks has it. In a header of 80 bytes, it is the bytes 73 to 76, the last one first.
