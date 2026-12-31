# Sign with P-521: seven programs

A signature tells everybody who wrote something, and that nobody changed it since: a mail that gives a bank account, the measures of a river, a contract, a login. The crate [`bitcoin2050-p521-schnorr`](https://github.com/bitcoin-2050/p521-schnorr-rs) makes signatures of 131 bytes, and checks one in 57 millionths of a second. Two people, or ten, make a single one together: anybody checks it as that of one, with one key and without a network.

It hides nothing: whoever has the text reads it. To hide what you send, see [a file for another computer](../private-line/README.md#send-a-file-encrypted) or [a device and its radio](../small-devices/README.md#who-can-listen-who-can-speak). The last three programs of this page talk to one another over the network, and there both are done: nobody else reads, and nobody else speaks.

**Its speed**: on a 64-bit ARM processor, a signature is checked 3.8× faster than with the functions of OpenSSL on the same curve, and made 4.5× faster. Ed25519 and P-256 are ahead of both, on curves half as wide: [which signature for what](#which-signature-for-what). [All the measures](#how-fast).

**Against a quantum computer**: nothing on this page holds. Such a computer, large enough, would find your secret key in the public one, and sign in your place, as it would for most web sites today. A login, a reading, or a contract that is over in a year asks for no more. For what must be believed in thirty years, sign alone with [sign-files](../shrincs/README.md#sign-the-files-that-you-publish), or two people out of three with [release-gate](../script/README.md#let-two-people-out-of-three-decide), whose crate is under the GNU AGPL: these signatures rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. It would also open the calls of the last three programs, that rest on the same key as the signature: each person has one key to keep, and one to read out by telephone. A text that must stay secret for years does not go in there: sign its SHA-256, and give the text with [send-file](../private-line/README.md#send-a-file-encrypted), whose calls are made to resist such a computer.

## Before you start

**You want one of them alone?** [`cookbook take sign-messages`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute, and a C compiler for the three where several people sign: their calls have a small part in C. `sudo apt install build-essential` on Debian or Ubuntu, `xcode-select --install` on a Mac, the Build Tools of Visual Studio on Windows.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-p521-schnorr
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `sign-messages`, `api-tokens`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

## What do you have?

| You have | Take |
| --- | --- |
| a message or a file to sign | [sign-messages](#sign-a-message-and-verify-it) |
| an API, a site where people log in, a link that must end in an hour | [api-tokens](#give-the-tokens-of-an-api) |
| devices that send measures that all may check | [signed-readings](#sign-what-a-fleet-of-sensors-measures) |
| a file to sell to someone you do not know | [sell-a-file](#sell-a-file-to-a-stranger) |
| a contract between two people or more | [sign-together](#sign-one-contract-both-of-you) |
| a key too important for one person | [two-of-three](#let-two-out-of-three-people-sign) |
| nobody to trust with that key, even for a moment | [make-key-together](#make-a-key-that-nobody-ever-has) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| check the signature of a log of 46 MB | **25 ms**, instead of 29 ms with openssl, ECDSA on P-521 | 0.16 s, and 0.13 s with openssl, ECDSA on P-521 |
| check 20,000 readings, each signed | 0.12 s | 0.32 s |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py p521-schnorr`. It builds what it needs.

Where the usual tool is ahead:

- **Check the signature of a log of 46 MB**: Nearly all of it is the SHA-256 of the log, that OpenSSL has in assembly.

## Which signature for what

| You need | Take | A signature |
| --- | --- | ---: |
| the fastest, or one that a certifier knows | Ed25519 or ECDSA on P-256, in OpenSSL and in many chips. Both are faster than this crate, to sign and to verify | 64 to 72 bytes |
| ECDSA on P-521, because a standard says so | OpenSSL. The signatures here are those of Schnorr, that no standard has on this curve | 139 bytes at most |
| one signature for several people, a key cut in shares, a payment that opens a file | this page. FROST is in RFC 9591 on Ed25519 and P-256: take the crate `frost-ed25519` if you must follow it | 131 bytes |
| twenty thousand signatures checked at once | this page: together, each takes [a third less time](https://github.com/bitcoin-2050/p521-schnorr-rs) | 131 bytes |
| one that holds against a quantum computer, and a standard | ML-DSA (FIPS 204), in OpenSSL 3.5 and later. It is faster to verify than those of this page | 3,309 bytes |
| the same, on a hash alone and nothing else | [sign-files](../shrincs/README.md#sign-the-files-that-you-publish), or [release-gate](../script/README.md#let-two-people-out-of-three-decide) for two people out of three. A tenth of a second to make one. With the SHA-256 instructions of the processor, as in this book, one is checked faster than here | 5,777 bytes |

One thread of a 64-bit ARM processor, each in turn, on the same short message:

| | Public key | Signature | Verify | Sign |
| --- | ---: | ---: | ---: | ---: |
| **this page** | 66 bytes | 131 bytes | 57 µs | 84 µs |
| ECDSA on P-521, OpenSSL 4.1.1 | 67 bytes | 132 bytes | 250 µs | 139 µs |
| ECDSA on P-521, the crate `p521` 0.14.1 | 67 bytes | 132 bytes | 273 µs | 87 µs |
| ECDSA on P-256, OpenSSL 4.1.1 | 33 bytes | 64 bytes | 35 µs | 12 µs |
| Ed25519, the crate `ring` 0.17.14 | 32 bytes | 64 bytes | 22 µs | 7.6 µs |

- The crate `p521` signs in the same time, without a check. Here each signature is verified before it is given out, which takes more than half of the time, so one that was computed wrong never leaves.
- P-256 and Ed25519 are faster on both sides, on a curve half as wide. Take them when one person signs, and 128 bits of security are enough.

`openssl speed ecdsap256 ed25519 ecdsap521` says how fast the first ones are on your computer.

**Who can check these signatures?** Whoever has this crate, or [its library in C](https://github.com/bitcoin-2050/p521-schnorr), one file that allocates nothing. No other tool knows them: not OpenSSL, not a smart card, not the security chip of a car. When yours must do it, take ECDSA.

## What the recipes share

**You took one with `cookbook add`?** Then its files are there, and yours starts with `use signed_readings::{…}`. Where the steps below say `mod keys;`, there is nothing to write, and where they say `use keys::…`, write `use signed_readings::keys::…`.

By hand, start with these two steps, once:

**1. Add the crates.** `bitcoin2050-primitives` is there for the SHA-256 of a large file, and to write bytes as digits:

```sh
cargo add bitcoin2050-p521-schnorr bitcoin2050-primitives getrandom
```

Some recipes need one more feature of the first crate, and say which: run their line instead.

**2. Copy [files.rs](shared/files.rs) and [keys.rs](shared/keys.rs) in your folder `src`**, with [held_file.rs](../zstd/shared/held_file.rs), that the first one needs, and write `mod files;`, `mod keys;` and `mod held_file;` at the top of your `main.rs`. The first one writes files whole or not at all, and never over another one. The second one makes the keys and reads them back. Both keys are 66 bytes, and nothing in them says which one is secret: one public key in two would sign, and everybody has it. So they go in two files, only you can read the secret one, and it starts with the word `secret`. Each is refused in the place of the other. The secret one ends with the SHA-256 of its digits: a disk that loses a bit would make another key of it, that nobody knows, and the program says "this key is not whole" instead. The power went off between the two files? Asked again, it finishes the same key. Your script runs twice at the same time? One of the two makes the pair, and the other one is refused:

```rust
/// Makes a key: `secret`, that only its owner reads, and `public`, to give to everybody. Neither is ever written over another file. If the power
/// went off between the two, the public one is made from the secret one that is there.
pub fn make_keys(secret: &Path, public: &Path) -> Result<(), Box<dyn Error>> {
    if refuse_if_there(secret).is_err() && refuse_if_there(public).is_ok() {
        refuse_if_held(secret)?; // another program makes this pair now
        let key = read_secret_key(secret).map_err(|error| format!("{error}. {HALF_A_KEY}"))?;
        return Ok(write_public_key(public, key.public_key())?);
    }
    refuse_if_there(secret)?;
    refuse_if_there(public)?;
    let key = random_key()?;
    // We hold it until the public one is there: nobody takes it for the half of a pair that a power cut left.
    let held = write_secret_key(secret, &key)?;
    let written = write_public_key(public, key.public_key());
    drop(held);
    // `Ana.key` and `ana.key` are one file on many disks. Then nothing was written over, and this new key goes. In any other case it stays: a secret
    // key is never erased.
    if written.is_err()
        && read_secret_key(public).is_ok_and(|same| same.public_key() == key.public_key())
    {
        fs::remove_file(secret).map_err(|error| named(secret, &error))?;
    }
    Ok(written?)
}
```

## Sign a message, and verify it

![You sign the mail that gives your bank account, so the false one that says "our account has changed" fools nobody.](sign-messages/cover.svg)

**The situation.** You send invoices to forty customers. One morning, one of them pays 12,000 euros to somebody else: they had received a mail in your name, with your logo, that said "our bank account has changed". It is one of the most common frauds, and nothing in a mail shows it. Give your public key to your customers once, face to face or by telephone. From then on, a line under your mail proves that it is yours, and a new account without that line is a lie.

**In thirty years**: not made for that: take [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) instead. A quantum computer large enough would write in your name. What stays here is the length: 262 digits go under a mail, and those signatures have 11,554.

![You sign with the key that you keep, and anybody checks with the one that you gave.](sign-messages/drawing.svg)

### Try it

```sh
sign-messages keygen invoices.secret invoices.public
sign-messages sign invoices.secret "Our account is FR76 3000 4000 0312 3456 7890 143" account.signature
sign-messages verify invoices.public "Our account is FR76 3000 4000 0312 3456 7890 143" account.signature
```

```text
invoices.secret: keep it for yourself
invoices.public: give it to those who verify
account.signature: signed
a good signature
```

Keep `invoices.secret` for yourself: a copy that others can read is refused, with the command that closes it, `chmod 600 invoices.secret`.

The signature is one line of 262 digits, that you paste under the mail. A mail program that cuts it in several lines does no harm, nor one that cuts the text, or changes its spaces. Every other character counts: change one digit of the account, and `verify` answers "this is not a signature of this message by this key", with the exit code 1.

**A list is a file.** An order, a prescription, a table: there, the end of a line counts, and a mail moves it. `5 mg`, then `1 paracetamol` on the next line, could be read `5 mg 1`, then `paracetamol`. So `sign` refuses a text of several lines, or with columns, made with tabs or with spaces: two spaces side by side are enough. Put it in a file, and sign the file.

**A text is what it shows.** Somebody sends you a contract to sign, and your screen shows `pay 5 €100`. One character that nobody sees turns the end around: the text says `pay 5 €001`. `sign` refuses it, and shows where the character is:

```text
this text has characters that nobody sees, or that turn the others around: pay 5 €<U+202E>001. Write it again without them
```

Those that a word needs, in Persian or in Hindi, and those that make one picture of two, are signed where they are seen.

A file is signed the same way, whatever its size:

```sh
sign-messages sign-file invoices.secret sample/access.log log.signature
sign-messages verify-file invoices.public sample/access.log log.signature
```

```text
log.signature: signed
a good signature
```

### In your project

**In one command:** [`cookbook add sign-messages`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1.** and **2.** are [above](#what-the-recipes-share).

**3. Copy [signing.rs](shared/signing.rs) in your folder `src`:**

```rust
/// In front of what is signed, it says what for: nobody shows the signature of a file as that of a text. Write your own, the same on
/// both sides.
const TEXT: &[u8] = b"text of my-product v1\n";
const FILE: &[u8] = b"SHA-256 of a file of my-product v1\n";

/// A mail cuts a text in other lines, and changes its spaces: between two words, all of them count as one. Every other character counts.
pub fn text_to_sign(text: &str) -> Vec<u8> {
    let words: Vec<&str> = text.split_whitespace().collect();
    [TEXT, words.join(" ").as_bytes()].concat()
}

/// The SHA-256 stands for the file, which may be larger than the memory.
pub fn file_to_sign(path: &Path) -> Result<Vec<u8>, String> {
    let (_, sha256) = hash_of(path)?;
    Ok([FILE, &sha256].concat())
}

pub fn sign(key: &SecretKey, to_sign: &[u8]) -> Result<[u8; SIGNATURE_BYTES], Box<dyn Error>> {
    Ok(key.sign(to_sign, &fresh_bytes()?)?) // 32 fresh bytes for each signature
}
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod keys;
mod signing;

use std::path::Path;

use keys::{read_public_key, read_secret_key};
use signing::{check, file_to_sign, sign, write_signature};
```

**4. Call it.** `secret` is a `&Path`, `public` is a `&Path`, `report` is a `&Path` and `report_sig` is a `&Path`: the two keys, the file to sign and its signature, `Path::new("report.pdf")` for example.

```rust,ignore
// On the side that signs.
let key = read_secret_key(secret)?;
write_signature(report_sig, &sign(&key, &file_to_sign(report)?)?)?;
// On the side that verifies. An error says why.
let key = read_public_key(public)?;
check(&key, &file_to_sign(report)?, report_sig)?;
```

For a text, `text_to_sign` takes the place of `file_to_sign`. Call `refuse_an_unclear_text(text)?` before you sign it, and verify it with `check_text(&key, text, signature)?`: [main.rs](sign-messages/main.rs) does both.

### Good to know

- Your public key must reach the others by a way that nobody can change: by hand, by telephone. A key that comes in the same mail as the signature proves nothing.
- You lost `invoices.public`, or the power went off while the keys were made? The same `keygen` makes it again from the secret one.
- You give `invoices.public` to `sign` by mistake? It signs nothing, and says "this is a public key: only the secret one signs".
- Some mail programs make the quotes prettier, `"` into `”`, or two hyphens into a dash: then the text is another one, and `verify` asks whether it is as it was signed. Sign a sentence without quotes, or sign the invoice itself, with `sign-file`.
- A signature has no date. Somebody may send your message of last year again, with its good signature: write the day in the text.
- Your secret key was stolen? Whoever trusts it cannot know: tell them all. For products that you no longer reach, see [a key that can be changed](../shrincs/README.md#change-a-key-that-was-stolen).

## Give the tokens of an API

![Ana logs in once and every service of the site knows her until four o'clock; her phone is stolen, and the thief is out.](api-tokens/cover.svg)

**The situation.** Your site has one server where people log in, and five others: orders, invoices, photos. Each of them must know who is asking, at each request. If they all ask the database of the first one, it does nothing else, and when it stops everything stops. With a token, the server of the logins signs "this is Ana, until four o'clock", her browser shows it everywhere, and each service checks it by itself, with a public key.

The same thing makes [a link that ends](#a-link-that-ends-in-an-hour): "the film 42, for one hour".

**In thirty years**: not made for that, and a token need not be: it ends in an hour. A signature of [shrincs](../shrincs/README.md) has 5,777 bytes, and a cookie holds 4,096. The day such a computer is near, change this signature for another one, and nothing of before is lost.

![Someone logs in and gets a token; every service checks it alone, without a database.](api-tokens/drawing.svg)

### Try it

```sh
api-tokens new-key keys
```

```text
the key 1 signs from now on
```

Then Ana logs in:

```sh
api-tokens issue keys ana@example.org 60
```

This prints a token that is good for 60 minutes, `1.0.1798330044.ana@example.org.01f12417…`: the number of the key, how many times Ana was signed out before, the end, the user and the signature, in 293 characters that go in a cookie, a header or a link. Whoever is `ana+shop@example.org` is written `ana~shop@example.org` in there, since a server reads the `+` of a link as a space, and `check` gives their name back. Copy the token here:

```sh
api-tokens check keys <token>
```

It prints `ana@example.org`. Change any character, or add one, and the token is refused, a small letter made a capital one too: "this is not a token", "this token is false", or a key that is not accepted.

Her telephone is stolen, with a token in it? This takes back all those that she has now:

```sh
api-tokens sign-out keys ana@example.org
```

```text
ana@example.org: signed out. This name is new in the list, and capitals count: is it written as in the token? Copy keys/signed-out to your services
```

She logs in again, in the same second if she likes, and gets a new one. Nobody has a list of all the users here, so a name that you mistype is signed out as any other, and the thief stays in. That is why a name that comes for the first time is told: `Ana` is not `ana`.

### A link that ends in an hour

You sell films, and whoever paid gets a link. The "user" is then the film. Give the links a folder of their own, which is a key of their own:

```sh
api-tokens new-key films
api-tokens issue films film-42 60
```

Put what it prints at the end of the address, `https://films.example/film-42?token=…`, and give the film if `check` answers `film-42`. In the folder of the logins, somebody who signs up under the name `film-42` would have a token that opens the film. Here theirs is refused, "this token is false", since each folder has its own key.

### In your project

**In one command:** [`cookbook add api-tokens`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1.** and **2.** are [above](#what-the-recipes-share).

**3. Copy [tokens.rs](api-tokens/tokens.rs) and [list.rs](shared/list.rs) in your folder `src`**, on the server of the logins and in the services. Change the word in `PURPOSE`: one for the logins, and another one in the program that makes links.

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod keys;
mod list;
mod tokens;

use std::path::Path;

use tokens::{Checker, Issuer, seconds_since_1970};

const SECONDS_PER_MINUTE: u64 = 60;
```

**4. Where people log in**, make the first key, once: `api-tokens new-key keys`, or `tokens::new_key(Path::new("keys"))?` in your program. Then make one `Issuer` when the server starts, and call `issue` once the password is right. This token is good for an hour:

```rust,ignore
let issuer = Issuer::open(Path::new("keys"))?;
let token = issuer.issue("ana@example.com", seconds_since_1970()? + 60 * SECONDS_PER_MINUTE)?;
```

**5. In each service**, make one `Checker` when it starts, and share it between your threads. For each request, `check` gives the user, or why the token is refused. `token` is a `String`, that came with the request:

```rust,ignore
let checker = Checker::open(Path::new("keys"))?;
let user = checker.check(&token, seconds_since_1970()?)?;
```

Both are in [main.rs](api-tokens/main.rs).

**6. Give each service the files `1.public` and `signed-out`**, and never `1.secret`. Whoever enters a service then finds nothing to make a token with. Copy `signed-out` again after each `sign-out`. Its last line is the SHA-256 of the others: a copy that was cut on the way, or a list that is not there, lets nobody back in. A service that starts refuses it, and one that runs goes on with what it had, and says so on the standard error.

**7. Change the key now and then**: run `new-key`, copy `2.public` to the services, then start again the server that signs. The services look at their folder every five seconds, so nobody is logged out and nothing else is started again. Remove `1.public` once its last token is over.

**8. The list `signed-out` is lost, and nobody has a copy? Or somebody has stolen a secret key?** Then every token must end:

```sh
api-tokens start-over keys
```

```text
every token is over, and the key 2 signs from now on. Copy keys/2.public and keys/signed-out to your services
```

Everybody logs in again. The new list says which keys are over, so a service that still has `1.public` takes nothing of it.

### Good to know

- Whoever holds a token is the user. Send it over HTTPS only, by Nginx or Caddy in front of your program, and in a cookie `Secure` and `HttpOnly`.
- `sign-out` counts once the file `signed-out` has reached a service, and five seconds later at most. For the rest, keep the end near: an hour, not a year.
- The clocks of your servers must agree within a few seconds.
- The user can read what the token says. Put nothing secret in the name. It has 254 characters at most, as the address of a mail, and is made of letters without accents, digits and `@ . _ + -`. For any other name, give the number of the user. Longer than that, a browser forgets a cookie of more than 4,096 bytes without a word.
- The list `signed-out` only grows, a line for each name that was ever signed out, and each new token reads it: with a hundred thousand names, this takes longer than the signature. One night, `start-over` begins an empty one, and everybody logs in again.

## Sign what a fleet of sensors measures

![Forty gauges sign the height of a river, everybody can check them, and a false level is refused.](signed-readings/cover.svg)

**The situation.** Forty gauges along a river send the height of the water every minute. The mayors decide on them to empty a street, the newspapers print them, and an insurer reads them a year later. So these measures are for everybody, and everybody must be able to check them. But the gauges speak over a network that anybody can enter: with one false line, a street is emptied for nothing, and with one line of a calm day sent again, a street is not emptied at all.

**How it works.** Each gauge has a key of its own, and signs its number, the number of the reading and the reading. The server, the newspaper and the insurer have the list of the public keys, and no secret. A line that was changed is refused, whatever it is, and stops none of the others. A line that comes twice is refused. A line that never came leaves a hole in the numbers, and if it comes later, it is good and marked as late.

**In thirty years**: not made for that. The gauges sign each minute, in 131 bytes, for today. For the insurer of 2055, sign the file of the good readings each evening with [sign-files](../shrincs/README.md#sign-the-files-that-you-publish), whose signature rests on SHA-256 alone: from that evening on, nobody changes a line of it without being seen.

![Each sensor signs its measures with a key of its own; the server finds the false ones.](signed-readings/drawing.svg)

### Try it

A log stands for the measures:

```sh
signed-readings new-fleet fleet
signed-readings list fleet 100
signed-readings key fleet 7
signed-readings sign fleet/sensor-7.secret 7 sample/access.log signed.log
signed-readings check fleet/sensors signed.log last-numbers
```

```text
fleet/fleet.seed: save it, and show it to nobody
fleet/sensors: 100 public keys, for the server
fleet/sensor-7.secret: for this sensor alone, from the number 1
signed.log: 20000 readings signed
20000 readings, all good
```

Now be the one who wants a street to stay full. Change a reading, take three lines out, and send the result:

```sh
sed -e "4s/200/500/" -e "10,12d" signed.log > false.log
signed-readings check fleet/sensors false.log
```

It answers:

```text
line 4: this is not a signature of this message by this key
sensor 7: number 4 never came
sensor 7: numbers 10 to 12 never came
19997 readings: 1 refused, 4 missing
```

You want the good lines alone? This writes them in `good.log`, as they came:

```sh
signed-readings check fleet/sensors false.log false-numbers good.log
```

And the true file, sent a second time with `check fleet/sensors signed.log last-numbers`, is refused from its first line: "number 1 of sensor 7 came already".

The gauge falls in the river. The last number that came from it is 20000, and the new one takes its place, with the same key:

```sh
signed-readings replace fleet 7 20000
```

```text
fleet/sensor-7.secret: for this sensor alone, from the number 1000020001
```

### In your project

**In one command:** [`cookbook add signed-readings`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The feature `derivation` makes every key of the fleet from one seed:

```sh
cargo add bitcoin2050-p521-schnorr --features derivation
cargo add bitcoin2050-primitives bitcoin2050-timed-stream getrandom
```

**2.** is [above](#what-the-recipes-share).

**3. In the sensor**, copy [sensor.rs](signed-readings/sensor.rs) and [list.rs](shared/list.rs) in `src`. Put its key beside the program, with the small file `sensor-7.secret.next` that `signed-readings key` made too: it says whose key it is, and which number comes next. Copy [command.rs](shared/command.rs) too: what it tells goes to the error output, and not to the server.

At the top of the `main.rs` of the sensor:

```rust,ignore
mod command;
mod files;
mod held_file;
mod keys;
mod list;
mod sensor;

use std::io;
use std::path::Path;

use keys::read_secret_key;
use sensor::{live, numbers_are_missing};
```

Then call `live`, with the connection to your server in the place of the standard output:

```rust,ignore
let kept = Path::new("sensor-7.secret.next");
let key = read_secret_key(Path::new("sensor-7.secret"))?;
if let Some(line) = numbers_are_missing(kept, 7) {
    eprintln!("{line}");
}
live(7, key, kept, io::stdin().lock(), &mut io::stdout().lock())?;
```

Here the readings come on the standard input, one a line, and the signed ones leave on the standard output. `live` is in `sensor.rs`, and shows how to do it reading by reading: one `Sensor` when it starts, `sign` for each one, `stop` at the end.

```rust
/// All that a sensor does, from its start to its stop: each line of `readings` is signed, and goes to the server at once. `kept` is a file beside its
/// key, `sensor-7.secret.next` for example, where it finds its next number when it starts again.
pub fn live(
    sensor: u32,
    key: SecretKey,
    kept: &Path,
    readings: impl BufRead,
    server: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    let mut sensor = Sensor::start(sensor, key, kept, Leaving::OneByOne)?;
    for reading in readings.split(b'\n') {
        server.write_all(&sensor.sign(without_return(&reading?))?)?;
        server.flush()?;
    }
    Ok(sensor.stop()?)
}
```

```rust
/// The line to send, with its end: `<sensor> <number> <reading> <signature in hexadecimal>`.
pub fn sign(&mut self, reading: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    let after = self.next.checked_add(1).ok_or("this sensor has no number left")?;
    let start = format!("{} {} ", self.number, self.next);
    let around = start.len() + " ".len() + 2 * SIGNATURE_BYTES + "\n".len();
    if reading.contains(&b'\n') || around + reading.len() > MOST_LINE_BYTES {
        let most = MOST_LINE_BYTES - around;
        return Err(format!("a reading is one line of {most} bytes at most").into());
    }
    if self.leaving == Leaving::OneByOne && self.next == self.reserved_until {
        self.keep(self.next.saturating_add(NUMBERS_AT_ONCE))?;
    }
    let to_sign = signed_bytes(self.number, self.next, reading);
    let signature = self.key.sign(&to_sign, &fresh_bytes()?)?;
    self.next = after;
    Ok([start.as_bytes(), reading, b" ", hex::encode(&signature).as_bytes(), b"\n"].concat())
}
```

Your gauge has a program already, that prints what it measures? Then write nothing at all: put the program `signed-readings` beside the two files on its computer, and `my-gauge | ./signed-readings live sensor-7.secret 7` gives the lines to send.

`live` keeps nothing of them. The line to your server may be cut, so put them in a file first, and send from this file:

```sh
my-gauge | ./signed-readings live sensor-7.secret 7 >> signed.log
```

After a cut, send the end of the file again, or all of it: what the server has is refused, "came already", and the rest is good.

**4. In the server**, copy [listener.rs](signed-readings/listener.rs), [server.rs](signed-readings/server.rs), [fleet.rs](signed-readings/fleet.rs), [sensor.rs](signed-readings/sensor.rs), [list.rs](shared/list.rs) and [command.rs](shared/command.rs) in `src`. `listen` hears all the sensors at once, each on a line that stays open. A good reading is in the folder `readings`, down to the disk, before you are told. The server has no key to guard: it takes the public ones, that `read_public_keys` finds in the file `sensors`.

At the top of the `main.rs` of the server:

```rust,ignore
mod command;
mod files;
mod fleet;
mod held_file;
mod keys;
mod list;
mod listener;
mod sensor;
mod server;

use std::net::TcpListener;
use std::path::Path;

use fleet::read_public_keys;
use listener::{Readings, listen};
use server::Line;
```

This hears them for ever:

```rust,ignore
let keys = read_public_keys(Path::new("sensors"))?;
let readings = Readings::open(Path::new("readings"))?;
listen(&TcpListener::bind("0.0.0.0:7400")?, keys, readings, |from, line| match line {
    Line::Good(reading) => println!("{}", String::from_utf8_lossy(reading.line)), // your screen, your alarm
    Line::Refused(why) => eprintln!("{from}: {why}"),
});
```

A reading has `sensor`, `number`, `measured`, `is_late`, and `line` for whoever wants to check it again. `readings/readings.log` has every good line as it came: `signed-readings check` reads it like the file of a sensor. The program itself is a server too: `signed-readings listen fleet/sensors 0.0.0.0:7400 readings`, and `nc my-server.example 7400 < signed.log` sends it the lines of a sensor.

- **What somebody does on their line stops no sensor.** One that is cut in the middle, or that says nothing true for two minutes and a half, is let go, and the others go on. Do your sensors measure every hour? Give `TIME_FOR_A_TRUE_LINE` and `LONGEST_SILENCE`, at the top of `listener.rs`, more than that.
- There is room for 500 lines, `MOST_LINES_OPEN`. One more, and somebody who has given no new reading leaves: strangers who take every place put out no sensor that has given a reading. One that calls and says nothing yet looks like a stranger: let it call when it has a reading to give, and call again if it loses its line.
- **After a stop, what came yesterday is still known**, and is refused if somebody sends it again: the numbers are found in the folder. To keep `readings.log` elsewhere, stop the server, and let the program move it: `signed-readings put-away readings march.log`. Give a place on the same disk, and copy the file elsewhere after. Do not move it by hand: it has the numbers of the last readings, and the server does not start without them. `Readings::last_numbers` gives the holes too, `last_numbers()[&7].holes` for the sensor 7.
- The disk is full? The line of the sensor ends, none of what it was saying has come, and it says it again later.

You have one file, or one line alone? `check`, in `server.rs`, reads it to its end and tells you each line, with the numbers that you keep yourself.

**5. On your own computer**, keep `fleet.seed`, and make the key of each sensor with `signed-readings key` when you build it. The whole program is in [main.rs](signed-readings/main.rs).

### Good to know

- A sensor is stolen? `signed-readings forget fleet 7` takes its key out of the list for ever. Give the list to the server again, start it again, and give a new number to the new sensor. The thief learns nothing of the other keys.
- The key of one sensor under the number of another signs nothing: the file beside the key says whose it is.
- A sensor broke? Its last number is in `last-numbers`. `replace` gives the key again, and the number where the new one goes on, in the file beside the key: copy both. It is a thousand million further, since the broken one may have signed much more than the server received, and somebody may have kept these lines: they come in as late, and take the place of no new one. The next `check` says once that the numbers in between never came. To hear nothing more of the old one, `forget` it, and give the new one a number that never served.
- `fleet.seed`, the keys, `sensors` and the numbers each end with a SHA-256. A copy that was cut, or a disk that lost a bit, is refused, and makes no false key.
- Each power cut skips a hundred numbers at most, and no number comes twice. Two programs sign with its key at the same time? The second one waits until the first has ended.
- A program changed the ends of the lines for those of Windows? Each line is refused, "this line ends as on Windows": check the file as the gauge made it.
- A late line is true, but it is not the level of the river now. Somebody may have kept a line of a calm day back, to let it go on the day of the flood: for an alarm, take the highest number of each gauge, and nothing that is told as late.
- A hole is seen when the next line comes. A gauge that says nothing at all leaves none: look at the time of its last line too. When nobody says anything, and the file is empty, `check` calls it a failure.
- These measures are for everybody. If yours are not, the numbers of a patient or of a factory, seal them: see [who can listen, who can speak](../small-devices/README.md#who-can-listen-who-can-speak).
- A signature adds 262 characters to a line. If your radio is slow, sign ten measures together.
- All the cores of the computer check a long file, some thousands of lines at a time. You have receipts or tickets to check, and not readings? Take `refuse_the_false` from [server.rs](signed-readings/server.rs): it is `verify_batch`, on several threads. Give it some thousands at a time, as here: each signature takes 1.2 KB of memory while it is checked, 120 MB for a hundred thousand.

## Sell a file to a stranger

![Ana sells a photograph to a newspaper that she does not know: the payment that she cashes is what opens the photograph.](sell-a-file/cover.svg)

**The situation.** Ana took the only photograph of an accident, and a newspaper that she does not know wants it for 500 euros. They will not pay before they have it, and she will not send it before she is paid. No common friend holds the money. Here neither has to go first: when Ana cashes the payment, the newspaper gets what opens the photograph.

**How it works.**

1. Ana makes an **offer**: the photograph, encrypted, and the order to pay that she wants signed. Her signature is on both.
2. The newspaper reads it, and gives a **promise**: nearly a signature of this order, that no bank takes yet.
3. Ana adds a secret of hers to the promise. It becomes an ordinary signature of the newspaper, and the bank pays.
4. The newspaper compares the promise and the signed order. The difference is the secret, and it opens the photograph.

**In thirty years**: not made for that. A quantum computer large enough would find the secret in the offer, and open the photograph without paying. Sell this way what loses its price in some years. No program of the book does the same against such a computer.

![The buyer promises, the seller cashes the payment, and cashing it reveals what opens the file.](sell-a-file/drawing.svg)

### Try it

Each makes a key, and gives the public one to the other. When they agree on the price, by telephone, each reads the last 32 digits of theirs: `tail -c 33 ana.public` shows them. That of the buyer must be the one that their bank knows: Ana asks the bank, before she cashes anything.

```sh
sign-messages keygen ana.secret ana.public
sign-messages keygen buyer.secret buyer.public
sell-a-file offer ana.secret sample/access.log "pay 500 euros to Ana" stall
sell-a-file read ana.public stall/offer
sell-a-file promise buyer.secret ana.public stall/offer "pay 500 euros to Ana" promise
sell-a-file cash buyer.public stall promise paid
sell-a-file check buyer.public stall/offer paid
sell-a-file open stall/offer promise paid bought.log
```

```text
ana.secret: keep it for yourself
ana.public: give it to those who verify
buyer.secret: keep it for yourself
buyer.public: give it to those who verify
…
promise: for the seller alone, who may cash it from now on. Keep it: it opens the file
paid: signed by the buyer, for the bank
…
bought.log: opened
```

The folder `stall/offer` goes to the buyer, and nothing else of `stall`: `stall/lock.secret` opens the photograph. `promise` comes back to Ana, and `paid` goes to the bank, that does the `check`. The order that the bank reads ends with `for the encrypted file` and a SHA-256: that of `stall/offer/file.encrypted`, which both of them have, and not that of the photograph. Somebody on the way puts their own offer in the place of hers, with the same words and another file? Ana would be paid, and the buyer would get what the stranger sent. So `read` and `promise` take the public key of Ana, and answer "this offer is not signed by this seller". The buyer also types what they agree to pay, and to whom: when Ana writes another price, the program answers "the seller asks for something else".

**A stranger promises.** The offer is public, and anybody draws a key and promises with it. If Ana cashed that, no bank would pay for it, and the stranger who sees the signed order would open the photograph for nothing. So `cash` takes the public key of the buyer:

```sh
sign-messages keygen thief.secret thief.public
sell-a-file promise thief.secret ana.public stall/offer "pay 500 euros to Ana" false-promise
sell-a-file cash buyer.public stall false-promise false-order
```

The last line answers "this promise is not that of this buyer: nobody pays for it, and to cash it would give the file away", and signs nothing.

### In your project

**In one command:** [`cookbook add sell-a-file`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates:**

```sh
cargo add bitcoin2050-p521-schnorr --features adaptor
cargo add bitcoin2050-primitives getrandom chacha20poly1305
```

**2.** is [above](#what-the-recipes-share).

**3. Copy [sale.rs](sell-a-file/sale.rs), [pieces.rs](sell-a-file/pieces.rs) and [signing.rs](shared/signing.rs) in your folder `src`.** Each step is a function of `sale.rs`. This is the last one, for the buyer:

```rust
/// 5. The buyer compares the promise and the signed order. The difference is the secret, and it opens the file.
pub fn open(
    offer: &Offer,
    promise: &Path,
    signed_order: &Path,
    file: &Path,
) -> Result<(), Box<dyn Error>> {
    let (_, promised) = read_promise(promise)?;
    let secret = promised.extract(&offer.lock, &read_signature(signed_order)?)?;
    // …
```

At the top of your `main.rs`:

```rust,ignore
mod files;
mod held_file;
mod keys;
mod pieces;
mod sale;
mod signing;

use std::path::Path;

use keys::{read_public_key, read_secret_key};
use sale::{cash, make_offer, make_promise, open, read_offer};
```

**4. Call them**, one after the other. The seller makes the offer, in a new folder of theirs, `stall`:

```rust,ignore
let seller = read_secret_key(Path::new("seller.secret"))?;
let to_send = make_offer(&seller, Path::new("photos.zip"), "300 euros", Path::new("stall"))?;
println!("{}: send this folder to the buyer, and nothing else", to_send.display());
```

`make_offer` gives the folder to send, `stall/offer`. **The seller keeps the rest: `stall/lock.secret` opens the file**, and a buyer who has it does not need to pay.

The buyer receives the folder `offer`, reads it, checks who made it, and makes a promise:

```rust,ignore
let offer = read_offer(Path::new("offer"))?;
let buyer = read_secret_key(Path::new("buyer.secret"))?;
let seller = read_public_key(Path::new("seller.public"))?;
make_promise(&buyer, &seller, &offer, "300 euros", Path::new("promise"))?;
```

The seller turns the promise into a signed order, that the bank pays:

```rust,ignore
let buyer = read_public_key(Path::new("buyer.public"))?;
cash(&buyer, Path::new("stall"), Path::new("promise"), Path::new("order.sig"))?;
```

And with the signed order, the buyer opens the file:

```rust,ignore
let offer = read_offer(Path::new("offer"))?;
open(&offer, Path::new("promise"), Path::new("order.sig"), Path::new("photos.zip"))?;
```

All of this is in [main.rs](sell-a-file/main.rs).

### Good to know

- **Send the promise by a way that only the seller reads**, [send-file](../private-line/README.md#send-a-file-encrypted) for example. Whoever has the offer, the promise and the signed order opens the file as the buyer does. The offer can be public. When the other accounts of your computer can read the promise, `cash` and `open` refuse it: `chmod 600 promise`.
- From the moment when the promise leaves, count the money as spent. Ana cashes it when she wants, and does not have to tell you.
- Keep `stall/offer` and `promise` until the photograph is open: the signed order alone opens nothing, and nobody can make the same promise again.
- The buyer must be able to see the signed order, on the statement of the bank for instance. Without it, no secret.
- Nobody knows what an encrypted file holds before it is open: the buyer is sure to get the secret, and not to like the photograph. Show a small one first.
- A promise has no end. Write one in the order: "before Friday".
- Each sale has its own secret, so an order pays for one file and one buyer. The bank must refuse to pay the same order twice.
- A file of 400 MB takes 13 MB of memory.

## Sign one contract, both of you

![Ana and Ben sell and buy a boat from two towns with one signature for both, and nothing is signed when their texts differ.](sign-together/cover.svg)

**The situation.** Ana sells her boat to Ben. She lives in Marseille, he lives in Brest, and nobody wants to take a train for a signature. With two signatures by mail, the first one who signs is bound, and waits for days while the other can still change their mind. Here there is one signature for the two, made in a second, when both are there and have the same words in front of them. It works for three people or ten as well: heirs, partners, neighbours.

**Who has it first?** At the last step, each gives their part, and whoever has the parts of both has the contract. The two parts cross on the way: somebody has it first, and if the line is cut at this moment, or if Ana keeps her part to herself, she has the contract and Ben has not. No program can avoid it, whatever the order of the messages. This one tells Ben when that moment comes, and writes it on his disk before his part leaves. The line comes back? The programs call each other again, and he gets the signature. It does not? He reads that Ana may have it, and that he must count the contract as signed. The next day, both run the same command, and he has it. If you fear that the other keeps it from you, write an end in the text: "to be shown before 31 December".

**In thirty years**: not made for that: take [release-gate](../script/README.md#let-two-people-out-of-three-decide) instead, where each signs with a signature that rests on SHA-256 alone. A quantum computer large enough would sign here in the place of both. It would also open the call, if somebody recorded it, and read the text.

![Two people, each with a key at home, make one signature that anybody checks as one.](sign-together/drawing.svg)

### Try it

Without a second computer, the program plays Ana, Ben, and somebody on the line between them who tries everything. It takes about half a minute: in two of these tries, somebody waits for a line that does not come back.

```sh
sign-together
```

```text
Ana and Ben sign:         a good signature
somebody listens:         a good signature, and they read nothing
they say it all again:    nobody comes in. Ana learns: ben did not come
they change one bit:      no signature. Ana learns: ben did not come. Ben learns: ana did not come
they cut the last word:   a good signature, once the line is back
it never comes back:      Ana has a good signature. Ben learns: ana did not come back. You gave your part: ana may have the signature, and you do not. Count this text as signed, and run this again to get it
they stand in the middle: Ben learns: ana: this is not ana: another program answers here, or somebody stands in the middle
they call with their key: not let in, and a good signature
Ben reads another price:  ben has another text: Ana sells the boat to Ben for 900 euros
```

### Sign for real, on two computers

**1. Each makes a key**, Ana on her computer and Ben on his, and sends the public one, `ana.public`, to the other:

```sh
mkdir boat
sign-messages keygen boat.secret boat/ana.public
```

Then read the last 32 digits of both keys to each other by telephone. This is the only thing that you have to trust. `tail -c 33 boat/ana.public` shows them. The first eight would not do: somebody makes a key that starts like yours in an hour.

**2. Both make the same folder**, `boat`, with `ana.public`, `ben.public`, and a file `addresses` that says where Ana is called:

```text
ana 203.0.113.7:7521
```

Ben is the last one in the alphabet, capitals or not: he calls, and is never called. He opens no port, and needs no line. With three people, the two first ones have a line each. 7521 is an example: any port will do, as long as both folders say the same. Ana's computer is behind a router? Open this port on it, or meet on a private network.

**3. Both run this, at the same time**, each with their own secret key:

```sh
sign-together boat.secret boat "Ana sells the boat to Ben for 9,000 euros" agreed
```

It waits ten minutes for the other, and says at the end that the other has the signature too. Each has `agreed.public`, a key that stands for the two, and `agreed.signature`. Whoever checks them uses `sign-messages verify agreed.public`, and sees one signer: nothing says that you were two.

The line is cut, or a computer stops? The programs call each other again for ten minutes, and go on. After that, run the same command again, both of you: whoever has the signature gives it to the other.

### In your project

**In one command:** [`cookbook add sign-together`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates:**

```sh
cargo add bitcoin2050-p521-schnorr --features musig2
cargo add bitcoin2050-primitives bitcoin2050-p2p getrandom
```

**2.** is [above](#what-the-recipes-share).

**3. Copy [contract.rs](sign-together/contract.rs), [paper.rs](shared/paper.rs), [meeting.rs](shared/meeting.rs), [known_peer.rs](shared/known_peer.rs), [signing.rs](shared/signing.rs) and [command.rs](shared/command.rs) in your folder `src`.** `known_peer.rs` makes the encrypted calls, and checks who is at the other end. `meeting.rs` brings everybody together, and when a line is cut, it goes on from the last word that each has heard. `paper.rs` knows whether you gave your part, and gives the signature to whoever misses it. `contract.rs` signs. These are its last lines, and the second one is the moment that counts:

```rust
let share = session.sign_share(&mut my_nonce, my_key)?.to_bytes().to_vec();
paper.my_part_leaves(meeting)?;
let shares = meeting.exchange("share", |_| Ok(share.clone()))?;
```

At the top of your `main.rs`:

```rust,ignore
mod command;
mod contract;
mod files;
mod held_file;
mod keys;
mod known_peer;
mod meeting;
mod paper;
mod signing;

use std::path::Path;

use contract::sign;
use meeting::Patience;
```

**4. Call it**, each on their own computer and at the same moment:

```rust,ignore
let told = |line: &str| println!("{line}");
let (secret, people) = (Path::new("ana.secret"), Path::new("people"));
let text = "Ana sells the boat to Ben, for 9,000 euros";
let outcome = sign(secret, people, text, Path::new("boat"), Patience::USUAL, &told)?;
println!("{outcome}");
```

The signature is then in `boat.signature`, and the key of the two together in `boat.public`. `sign` gives the line to show at the end, that says who has the signature: print it. `told` gets a line each time that something happens: show it to who waits. In `contract.rs`, write another `PURPOSE`: two programs that do not have the same one never talk to each other. The whole program is in [main.rs](sign-together/main.rs).

### Good to know

- Something went wrong? Read the last line. It says that you gave your part: the other may have the signature. Count the text as signed, sign nothing else in its place, and run the same command again. It does not say so: nobody has a signature from you.
- Until you have the signature, `agreed.signature.given` holds the text for which you gave your part. With it there, the program refuses to sign another text under the name `agreed`.
- A key is lost or stolen? Take its file out of the folder of everybody, and put the new one: from that moment the old one does not come in. The joint key is then another one too.
- The text goes over the call, and stays in `agreed.signature.given`, that only you can read, until you have the signature.
- A text is one line, so that nobody moves the end of another. For a contract of ten pages, or one that must stay secret for years, sign its SHA-256: "the contract of 12 March, SHA-256 9f86d0…". `sha256sum contract.pdf` gives it.

## Let two out of three people sign

![Two of the three people of a club sign each payment together, and one share alone, lost or stolen, takes nothing.](two-of-three/cover.svg)

**The situation.** The account of your club needs a signature for each payment. If the treasurer alone has the key, everything stops when they are ill, and everything goes when they leave with it. If three people have a copy, each of them can empty the account alone. So the key is cut in three shares. Any two of them sign together, one alone can do nothing, and one that is lost or stolen harms nobody.

**In thirty years**: not made for that: take [release-gate](../script/README.md#let-two-people-out-of-three-decide) instead, which is made for two people out of three. Its crate is under the GNU AGPL. Your product cannot take it? Let each one sign with [sign-files](../shrincs/README.md#sign-the-files-that-you-publish), and ask for two of the three signatures.

![Three people hold a share each; any two of them sign, and one alone can do nothing.](two-of-three/drawing.svg)

### Try it

The three of them on your computer, with somebody who wants to sign in their place. It takes about ten seconds:

```sh
two-of-three
```

```text
Ana and Eve sign:         a good signature
Ben and Eve sign:         a good signature
somebody listens:         a good signature, and they read nothing
they cut the last word:   a good signature, once the line is back
they stand in the middle: Eve learns: ana: this is not ana: another program answers here, or somebody stands in the middle
they call with their key: not let in, and a good signature
one share, twice:         two of you have the same share: each needs their own
```

### For your club

These steps are for three people on three computers. To see them first on yours, run them as they are, with `127.0.0.1` for everybody.

**1. Make the folder of the people**, `club`. Each makes their key on their own computer, keeps the secret one, and sends the public one. Read the last 32 digits of the keys to one another by telephone, with `tail -c 33 club/ana.public`: it is the only thing that you have to trust. The file `addresses` says where each is called; the last one in the alphabet calls the others, and needs none. The three have the same folder:

```sh
mkdir club
sign-messages keygen ana-club.secret club/ana.public
sign-messages keygen ben-club.secret club/ben.public
sign-messages keygen eve-club.secret club/eve.public
echo "ana 127.0.0.1:7521" > club/addresses
echo "ben 127.0.0.1:7522" >> club/addresses
```

**2. Deal the shares**, on a computer that you trust. `2` is how many must sign. For five people of whom three sign, put five keys in the folder and write `3`:

```sh
two-of-three deal club 2 dealt
```

It says "dealt: a share for ana, ben, eve, and 2 of them sign".

**3. Give each their folder**, `dealt/ana` to Ana, by hand, on a USB key. Most USB keys do not know who may read a file, so Ana copies the folder on her disk and closes the share, `chmod 600 dealt/ana/share`: one that others can read is refused. Then erase `dealt`: whoever has two of these folders has the key. Nobody should hold them all, even for a moment? Take [the next recipe](#make-a-key-that-nobody-ever-has) in the place of these two steps.

**4. Two of them sign**, at the same time, and each names the other. Ana runs this:

```sh
two-of-three sign ana-club.secret club dealt/ana "payment 118: 1,200 euros to the plumber" ana.signature eve
```

And Eve this, in another terminal if you try it alone:

```sh
two-of-three sign eve-club.secret club dealt/eve "payment 118: 1,200 euros to the plumber" eve.signature ana
```

**5. The bank has one ordinary key**, `key.public`, which is in each folder. It checks, and does not see who signed:

```sh
sign-messages verify dealt/ben/key.public "payment 118: 1,200 euros to the plumber" ana.signature
```

### In your project

**In one command:** [`cookbook add two-of-three`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates:**

```sh
cargo add bitcoin2050-p521-schnorr --features frost
cargo add bitcoin2050-primitives bitcoin2050-p2p getrandom
```

**2.** is [above](#what-the-recipes-share).

**3. Copy [order.rs](two-of-three/order.rs), [board.rs](two-of-three/board.rs), [paper.rs](shared/paper.rs), [meeting.rs](shared/meeting.rs), [known_peer.rs](shared/known_peer.rs), [signing.rs](shared/signing.rs) and [command.rs](shared/command.rs) in your folder `src`.** A share is checked each time it is read, before anybody is called:

```rust
(Some(number), Ok(secret)) => KeyShare::accept(group, number, secret).map_err(Into::into),
```

At the top of your `main.rs`:

```rust,ignore
mod board;
mod command;
mod files;
mod held_file;
mod keys;
mod known_peer;
mod meeting;
mod order;
mod paper;
mod signing;

use std::path::Path;

use meeting::Patience;
use order::Order;
```

**4. Call it**, on the computers of two of the three, at the same moment. Here Ana signs with Ben, whose key is `ben.public` in the folder `people`. `share` is the whole folder that Ana was given, `dealt/ana` above, with the files `group` and `share` in it:

```rust,ignore
let order = Order {
    secret: Path::new("ana.secret"),
    people: Path::new("people"),
    share: Path::new("share"),
    text: "pay 1,200 euros to the plumber",
    signature: Path::new("order.sig"),
    with: vec!["ben"],
};
println!("{}", order.sign(Patience::USUAL, &|line| println!("{line}"))?);
```

`sign` gives the line to show at the end, that says who has the signature: print it. `with` holds the names of the others who sign. In `order.rs`, write another `PURPOSE`: two programs that do not have the same one never talk to each other. The whole program is in [main.rs](two-of-three/main.rs).

### Good to know

- Give each order a number, as `payment 118` here, and ask the bank to pay each number once. Whoever has a signature can show it twice, and so can you by mistake.
- The line is cut at the last moment? One of the two may have the signature, and [the other not](#sign-one-contract-both-of-you). Your program says so, and running the same command again brings it. Do not sign the same payment with Ben in the meantime.
- One share is lost or stolen: the two others still sign. Make a new key that day, and tell the bank: with a second one stolen, the key belongs to the thief, and with a second one lost, it is gone.
- Read the text before you sign. The program shows it when the other one has another text, and it cannot know which of the two is right.
- The order of the names is that of the alphabet, capitals or not: `Ben` comes after `ana`. A letter with an accent comes after `z`.
- One signature comes out, and it does not say which two of the three made it. Where their names must be read, on the minutes of a meeting for instance, take [release-gate](../script/README.md#let-two-people-out-of-three-decide), that counts a signature for each.
- Anybody verifies the signature as any other one of this page. The shares, and what two people say to each other to sign, are read by this crate and its library in C alone: FROST has no standard on this curve.
- Each share goes with a number, the place of the name on the day when the key was made. Do not give the share of Ana to Eve: make a new key.
- The shares are files that only their owner reads. On a computer that others use, keep yours away from it.

## Make a key that nobody ever has

![Three people make the key of their club together: each has a share, and nobody ever had the whole key.](make-key-together/cover.svg)

**The situation.** The same club, the same three people. But whoever deals the shares has the whole key for a moment, and has to be believed when they say that they erased it. Two years later, money is missing, and everybody looks at that person, who can prove nothing. Here the three computers make the key together. Each one has its share at the end, and the key was never whole anywhere, not even in the memory of a machine.

**In thirty years**: not made for that. The key was never whole anywhere, and yet a quantum computer large enough would find it in `key.public`, or in the calls where the shares were made, if somebody recorded them. For what must last, nobody needs a common key: [release-gate](../script/README.md#let-two-people-out-of-three-decide) counts the signatures.

![Three people make a key together: each has a share, and nobody ever has the key.](make-key-together/drawing.svg)

### Try it

The three of them on your computer. It takes up to half a minute, since they wait for Ben, who does not come in the last try:

```sh
make-key-together
```

```text
the three make a key:     a share for each, and one key
somebody listens:         a share for each, and one key, and they read nothing
they cut the last word:   a share for each, and one key, once the line is back
they stand in the middle: Eve learns: ana: this is not ana: another program answers here, or somebody stands in the middle
they call with their key: not let in, and a share for each, and one key
Ben does not come:        no key. Ana learns: ben did not come
```

### For your club

**1. Make the folder of the people**, `club`, as in the first step of [the recipe before](#for-your-club).

**2. The three run this at the same time**, each with their own secret key, here Ana. `2` is how many must sign, and the three must write the same:

```sh
make-key-together ana-club.secret club 2 ana-share
```

The line is cut, or a computer stops? They call one another again for ten minutes. After that, all three run the same command again: it finishes this key if each has a share, and makes another one if somebody has none.

**3. Sign** with `two-of-three sign`, as in [the recipe before](#for-your-club): `ana-share` is the same folder as the one that a dealer gives.

### In your project

**In one command:** [`cookbook add make-key-together`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1.** and **2.** are those of [the recipe before](#let-two-out-of-three-people-sign).

At the top of your `main.rs`:

```rust,ignore
mod board;
mod command;
mod creation;
mod files;
mod held_file;
mod keys;
mod known_peer;
mod meeting;
mod paper;
mod signing;

use std::path::Path;

use creation::make;
use meeting::Patience;
```

**3. Copy [creation.rs](make-key-together/creation.rs) in your folder `src`**, beside [command.rs](shared/command.rs), [known_peer.rs](shared/known_peer.rs), [meeting.rs](shared/meeting.rs), [paper.rs](shared/paper.rs), [signing.rs](shared/signing.rs) and [board.rs](two-of-three/board.rs) of the recipe before. Each draws keys of their own, and gives a part of them to each of the others, over a call that only these two read:

```rust
// 4. Each deals a part of their own keys to each of the others, over the call that only these two read.
let dealt = meeting.exchange("secret", |name| {
    let mut part = [0; SECRET_SHARE_BYTES];
    deal_share(&mut part, &my_keys, number_of(members, name)?)?;
    let bytes = part.to_vec();
    wipe(&mut part);
    Ok(bytes)
})?;
```

**4. Call it**, each on their own computer and at the same moment. Here two of the people are needed to sign, and `share` is the folder that it makes, for [two-of-three](#let-two-out-of-three-people-sign):

```rust,ignore
let told = |line: &str| println!("{line}");
let (secret, people, share) = (Path::new("ana.secret"), Path::new("people"), Path::new("share"));
let outcome = make(secret, people, 2, share, Patience::USUAL, &told)?;
println!("{outcome}");
```

The last line says whether all have their share. `told` gets a line each time that something happens. The whole program is in [main.rs](make-key-together/main.rs).

### Good to know

- `key.public` comes last, once all have their share. It is not in your folder? Somebody may miss a share, so do not use this key yet. But another one of you may have `key.public` already, and use it: never erase your share. Run the same command again, all three.
- Everybody must be there, once. Afterwards, two are enough.
- Before you use the key, compare the last 32 digits of your `key.public` by telephone. They are the same for the three.
