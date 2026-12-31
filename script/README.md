# Rules that anybody may write, and that cannot hurt you: six programs with script

A customer of yours writes a rule, or the operator of a pump gives its limits, and your server runs it: it cannot loop, open a file, or reach the network, and it always ends. Two people out of three must agree before a program goes online. Both are done with the small language in which Bitcoin says who may spend a coin, and neither has anything to do with money. The four other programs do: they check a payment before it leaves, and a vault before any money is in it.

Behind them is the crate [`bitcoin2050-script`](https://github.com/bitcoin-2050/script), which runs these scripts and checks their signatures, with the answer that every node gives.

**Its speed**: on ARM, the rule of a customer goes through a million lines 1.8× faster than `awk`. On x86-64, `awk` is 3.5× faster: it puts no limit on what a rule may do, where this one counts each step and lets it touch nothing. On ARM, the crate verifies payments 1.07× faster than the C++ library of the nodes. [All the measures](#how-fast), and [those of the crate](https://github.com/bitcoin-2050/script).

**Against a quantum computer**: the signatures of [release-gate](#let-two-people-out-of-three-decide) rest on SHA-256 alone; as far as is known, such a computer would only try faster, and still need far too many tries to forge one. Their scheme is BIP 363, still a draft. Those of Bitcoin rest on a curve, secp256k1, and it would forge them: the four programs for payments judge them as the nodes do today. The rules of your users hold nothing secret, and sign nothing.

## Before you start

**You want one of them alone?** [`cookbook take user-rules`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. The crate has a small part in C, so a C compiler has to be there: `sudo apt install build-essential` on Debian or Ubuntu, `xcode-select --install` on a Mac, the Build Tools of Visual Studio on Windows.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-script
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `user-rules`, `release-gate`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, which has files to try in `sample`.

A key that a program makes is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account of the computer can read it.

These programs are under the Apache License 2.0. The crate is under the GNU AGPL: if you give others a program built with it, or let them use it over a network, you owe them its source.

## What do you have?

| You have | Take |
| --- | --- |
| users who want to write their own rules | [user-rules](#run-the-rules-that-your-users-write) |
| a program to put online, and several people who must agree | [release-gate](#let-two-people-out-of-three-decide) |
| a withdrawal that is about to leave | [check-withdrawal](#check-a-withdrawal-before-it-leaves) |
| a vault with several keys and a delay | [who-can-spend](#see-who-can-empty-a-vault-and-when) |
| a transaction that a node refuses | [verify-transaction](#know-whether-a-transaction-is-valid-and-why-not) |
| a key in a safe that knows nothing of Bitcoin | [sign-elsewhere](#sign-with-a-key-that-stays-in-its-safe) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| pick lines of a log by the rule of a user, among a million | **0.43 s**, instead of 0.79 s with awk | 0.57 s, and 0.16 s with awk |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py script`. It builds what it needs.

Where the usual tool is ahead:

- **Pick lines of a log by the rule of a user, among a million**: The `awk` of Debian, `mawk`, is much faster than that of macOS. It also runs whatever it is given: here a rule can neither loop for ever nor touch a file.

## Run the rules that your users write

![Three hundred customers each write the alert that they want; your server runs their rules, which can neither loop nor touch a file.](user-rules/cover.svg)

**The situation.** You host the shops of three hundred customers, and each wants another alert. "Tell me when the login page fails." "When the cart takes more than a second, in the daytime." You cannot add a button for each wish, and you cannot run their code on your server either: one of them would loop for ever, by mistake or not. So they write a rule, and your server runs it on each line of their log.

**How it works.** What is compared comes first, then the comparison, as on old calculators: `ms 1000 GREATERTHAN` asks whether `ms` is greater than 1,000. A rule has 201 operations at most, reads the fields that you give it, and answers yes or no. It can do nothing else.

| Your customer wants | The rule |
| --- | --- |
| a page that failed | `failed` |
| the status 404 | `status 404 NUMEQUAL` |
| more than a second | `ms 1000 GREATERTHAN` |
| from 8 in the morning to 6 in the evening | `hour 8 18 WITHIN` |
| one page | `path "/login" EQUAL` |
| both, one of the two, the contrary | `… … BOOLAND`, `… … BOOLOR`, `… NOT` |

A line has the fields `day`, `hour`, `method`, `path`, `status`, `ms` and `failed`, a yes or a no. The words in capitals are the operations.

![Your customer writes a rule; it runs on your server without any risk, and picks the lines.](user-rules/drawing.svg)

### Try it

```sh
user-rules 'path "/login" EQUAL status 500 NUMEQUAL BOOLAND' sample/access.log
```

```text
2026-01-06T07:58:41Z POST /login 500 81 ms
2026-03-18T23:17:00Z POST /login 500 117 ms
2026-10-29T15:18:51Z POST /login 500 59 ms
3 out of 20000 lines
```

The 20,000 lines take a hundredth of a second. A mistake is said at once, even in a branch that no line would take before Christmas:

```sh
user-rules 'status 500 NUMEQUAL IF ADD ELSE 0 ENDIF' sample/access.log
```

It answers `this rule cannot be run: an operation has nothing to work on`. The same goes for a text that is compared with a number, as `path 500 GREATERTHAN`: no line is needed to see it.

### The words of a rule

A rule is read from left to right. A number, a text or a field is put on a pile; an operation takes what it needs from the top of the pile, and puts its answer there. One yes or no must be left at the end. Each rule below picks this line:

```text
2026-07-14T10:05:09Z GET /cart 500 1200 ms
```

| Word | It leaves | A rule |
| --- | --- | --- |
| `NUMEQUAL`, `NUMNOTEQUAL` | whether two numbers are the same, or not | `status 200 NUMNOTEQUAL` |
| `LESSTHAN`, `LESSTHANOREQUAL` | whether the first number is smaller | `hour 12 LESSTHAN` |
| `GREATERTHAN`, `GREATERTHANOREQUAL` | whether it is larger | `ms 1200 GREATERTHANOREQUAL` |
| `WITHIN` | whether a number is from the second to the third, without the third | `status 500 600 WITHIN` |
| `EQUAL` | whether two texts are the same | `path "/cart" EQUAL` |
| `SIZE` | the text, and its size in bytes above it: `SWAP DROP` takes the text away | `path SIZE SWAP DROP 5 NUMEQUAL` |
| `NOT` | the contrary | `method "POST" EQUAL NOT` |
| `BOOLAND`, `BOOLOR` | yes when both are, or one of the two | `status 500 NUMEQUAL ms 5000 GREATERTHAN BOOLOR` |
| `ADD`, `SUB` | the sum of two numbers, or the first without the second | `ms 1000 SUB 200 NUMEQUAL` |
| `MIN`, `MAX` | the smaller one, or the larger one | `ms 1000 MAX 1200 NUMEQUAL` |
| `ABS` | a number without its minus | `ms 1300 SUB ABS 100 NUMEQUAL` |
| `IF`, `NOTIF`, `ELSE`, `ENDIF` | what comes after `IF` for a yes, and after `ELSE` for a no; `NOTIF` is the contrary | `method "GET" EQUAL IF ms 1000 GREATERTHAN ELSE ms 9000 GREATERTHAN ENDIF` |
| `VERIFY` | nothing: the entry is not picked when it takes a no | `status 500 NUMEQUAL VERIFY path "/cart" EQUAL` |
| `DUP`, `OVER` | one more of the last item, or of the one below | `ms DUP 1000 GREATERTHAN SWAP 2000 LESSTHAN BOOLAND` |
| `SWAP`, `DROP` | the last two the other way round; all but the last one | `1 path DROP` |

A yes counts for 1 and a no for 0, so conditions may be added up. Two out of three: `hour 8 LESSTHAN status 500 NUMEQUAL ADD ms 1000 GREATERTHAN ADD 2 GREATERTHANOREQUAL`.

### In your project

**In one command:** [`cookbook add user-rules`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-script
```

**2. Copy [rule.rs](user-rules/rule.rs) in your folder `src`.** It starts with what it imports:

```rust
use std::fmt::Display;

use bitcoin2050_script::{
    InputScripts, NoTransactionChecker, ScriptError, ScriptWriter, SignatureVerifier,
    VerificationFlag, VerificationFlags, operation_named, verify_script,
};
```

A rule is read once, when your customer saves it. Every branch is followed, with the kind of each field: a number, or a text. So they see their mistake on the page where they wrote it, whatever the first entries are:

```rust
/// Refuses a rule that means nothing, in any of its branches: the person who writes it sees why at once. `example` is an entry
/// like those to come: it says which fields are numbers, and which are texts. Its values do not matter.
pub fn read(text: &str, example: &Fields) -> Result<Self, String> {
    let steps: Result<Vec<Step>, String> =
        words_of(text)?.into_iter().map(|word| Step::read(word, example)).collect();
    let one_answer =
        [VerificationFlag::P2sh, VerificationFlag::Witness, VerificationFlag::CleanStack];
    let flags = VerificationFlags::new(&one_answer).map_err(|error| error.to_string())?;
    let rule = Self { steps: steps?, verifier: SignatureVerifier::new(), flags };
    let conditions = rule.conditions_within_the_limits()?;
    let drop = Step::read("DROP", example)?;
    // An example with a very large number is no reason to refuse a rule: it is tried on a small entry.
    let entry: Vec<_> = example.iter().map(|(name, value)| (*name, value.small())).collect();
    for branch in 0..1_u32 << conditions {
        let way = rule.way_through(branch).map_err(cannot_run)?;
        check_kinds(&way)?;
        // The way is chosen, so its questions are not asked. What is left to see is a number that grows too large.
        let steps = way.iter().map(|step| if step.is_a_question() { &drop } else { *step });
        rule.run(steps, &entry).map_err(cannot_run)?;
    }
    Ok(rule)
}
```

At the top of your `main.rs`:

```rust,ignore
mod rule;

use rule::{Rule, Value};

const FIRST_FAILURE: i64 = 500;
```

**3. Say what a rule may read.** Here, the fields of a line of a log. Put your own: the temperature of a room, the price of an order, the country of a visitor, a door that is open or not. Every entry has the same ones, in the same order. This is in [main.rs](user-rules/main.rs):

```rust
/// What a rule may read in a line. Yours holds the temperature of a room, or the price of an order.
fn fields_of(line: &str) -> Option<[(&'static str, Value<'_>); 7]> {
    let mut words = line.split(' ');
    let (day, time) = words.next()?.split_once('T')?;
    let hour = time.get(..2)?.parse().ok()?;
    let (method, path) = (words.next()?, words.next()?);
    let status: i64 = words.next()?.parse().ok()?;
    let duration = words.next()?.parse().ok()?;
    Some([
        ("day", Value::Text(day)),
        ("hour", Value::Number(hour)),
        ("method", Value::Text(method)),
        ("path", Value::Text(path)),
        ("status", Value::Number(status)),
        ("ms", Value::Number(duration)),
        ("failed", Value::YesOrNo(status >= FIRST_FAILURE)),
    ])
}
```

**4. Run it.** The rule is read once, with a line like those to come. `rule.picks(&fields)` says yes or no. An error is about this entry, and not about the rule, so it is counted and nothing stops:

```rust,ignore
let example = fields_of("2026-07-14T10:05:09Z GET / 200 12 ms").ok_or("the example is not a line of a log")?;
let rule = Rule::read("status 499 GREATERTHAN", &example)?;
let mut not_judged = 0;
for line in std::fs::read_to_string("access.log")?.lines() {
    match fields_of(line).map(|fields| rule.picks(&fields)) {
        Some(Ok(true)) => println!("{line}"),
        Some(Ok(false)) => {}
        Some(Err(_)) | None => not_judged += 1,
    }
}
println!("could not be judged: {not_judged}");
```

The whole program is in [main.rs](user-rules/main.rs).

### Good to know

- With `awk`, you run words of your own, and on some computers it is faster. Never give it those of a customer: a rule of `awk` may start any program of your server.
- Few customers will write `BOOLAND` by hand. Let a form write the rule: a field, a comparison and a value give `ms 1000 GREATERTHAN`, and one `BOOLAND` more for each line of the form.
- **The limits of a control room** are such rules, on the fields that your sensors give: too high, `pressure 900 GREATERTHAN`; out of its range, `pressure 100 900 WITHIN NOT`; two sensors that disagree, `left right SUB ABS 5 GREATERTHAN`.
- A rule reads one line, and knows nothing of those before. For "too low during fifteen minutes", count in your program for how long it has been so, and give the count as a field: `minutes_low 15 GREATERTHANOREQUAL`. An alarm that waits so does not ring each time that a sensor trembles.
- There is no operation to multiply nor to divide, so that no number of a rule grows without a limit. Give the product as a field too.
- A field that is a yes or a no, `Value::YesOrNo`, is a condition by itself: `open tenths -150 GREATERTHAN BOOLAND`, for a freezer whose door is open.
- Numbers go up to two billion, on both sides of zero, without decimals: count in cents, or in tenths of a degree. A zip code or a telephone is a text, even when it is made of digits: `zip "75001" EQUAL`.
- `SIZE` counts bytes, and not letters: `é` has two.
- Anybody can ask your server for a page with a name of a thousand letters. Such a line is counted apart, "could not be judged", and the rules go on for the others. The same goes for a number above two billion, in a field that the rule names, even in a branch that this line does not take.
- The order of the rules does not matter, and one never sees the others: keep them in a table, one for each customer.

## Let two people out of three decide

![Two developers out of three must sign before an update goes out; one stolen laptop publishes nothing.](release-gate/cover.svg)

**The situation.** A thief steals the laptop of one of your three developers, with everything that it can do: write to your repository, and publish. That night, your 40,000 customers receive an update that you never made. One stolen laptop must not be enough. So each developer has a key, and the machine that publishes wants the signatures of two of them on the very file that goes out.

**It need not be a program.** The evidence of a case leaves its room when two of the clerk, the judge and the expert agree: the project is the number of the case, and the file the list of what leaves. That is [an order](#an-order-that-must-be-obeyed-once).

**How it works.** A policy of a few lines says who must agree. Each line is one way to say yes. The machine turns it into a script, and runs it with the signatures that it has. Each signature is for one file, one project and one number, so that nobody can bring an old version back with its old signatures.

**In thirty years**: still proves who signed. These signatures rest on SHA-256 alone; as far as is known, a quantum computer would only try faster, and still need far too many tries to forge one. They do not say when: the number of a release says what came before it, and no more. Each signature is long, 5,777 bytes.

![Two people out of three sign a release; the machine that publishes checks, and refuses an older one.](release-gate/drawing.svg)

### Try it

Three people and the founder make their keys. In real life, each on their own computer:

```sh
release-gate key alice
release-gate key bob
release-gate key carol
release-gate key founder
```

```text
keep alice.secret for you, give alice.public
keep bob.secret for you, give bob.public
keep carol.secret for you, give carol.public
keep founder.secret for you, give founder.public
```

The folder `gate` belongs to the machine that publishes. It has the policy, and the public keys:

```sh
mkdir gate && cp alice.public bob.public carol.public founder.public gate
echo "2 of alice bob carol" >> gate/policy.txt
echo "1 of founder from 2027-03-01" >> gate/policy.txt
release-gate explain gate
```

```text
2 of alice bob carol
    alice + bob
    alice + carol
    bob + carol
1 of founder from 2027-03-01
    founder
```

`explain` tries every group of people, and names the smallest ones that are enough: whoever joins them changes nothing. Read it each time that you change the policy.

**A signature can only say yes.** "The judge, unless the expert objects" cannot be a line: whoever asks for the "yes" brings the signatures, and would leave that of the expert at home. `explain` refuses such a line, and so does the gate:

```text
gate/policy.txt, line 1, judge CHECKSIG SWAP expert CHECKSIG NOT BOOLAND: it says yes to judge, and no when expert signs too. A signature can only say yes: whoever asks would take this one away
```

Write who must agree instead, `1 of judge and 1 of expert`. Somebody must be able to stop everything? They take the policy out of the folder of the gate: without it, nothing goes out.

Now release 12 of `my-shop`. Before anybody signs, all of them ask for the hash of the file that they have, and compare its 64 letters by voice: a thief may have given one of them another file.

```sh
cp sample/chain.txt app.tar
release-gate hash app.tar
```

```text
71d45021b6d35b328f5cfdb7c47b3f576420c29f7add6827f7037bb3c510308c
```

`sha256sum app.tar` gives the same ones. They agree, so Alice signs, alone, then Carol too:

```sh
release-gate sign alice app.tar my-shop 12
release-gate allow gate app.tar my-shop 12
release-gate sign carol app.tar my-shop 12
release-gate allow gate app.tar my-shop 12
```

```text
you signed my-shop 12 71d45021b6d35b328f5cfdb7c47b3f576420c29f7add6827f7037bb3c510308c
NO: no line of the policy is satisfied
you signed my-shop 12 71d45021b6d35b328f5cfdb7c47b3f576420c29f7add6827f7037bb3c510308c
yes: 2 of alice bob carol
```

What each of them signed is the line that they read: the project, the number, and the hash.

### On your machines

**1. Install the program** on the computers of those who sign, and on the machine that publishes:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook-script --bin release-gate
sudo cp ~/.cargo/bin/release-gate /usr/local/bin/
```

**2. Make the folder of the gate** on the machine that publishes, out of reach of those who sign: whoever writes in it decides alone. A second folder is for what goes out.

```sh
sudo mkdir /etc/release-gate /srv/release
sudo cp alice.public bob.public carol.public founder.public policy.txt /etc/release-gate/
```

**3. Ask it in your deployment**, and publish the copy that it makes. It ends with 1 when the answer is no, and a script with `set -e` stops there:

```text
set -e
sudo /usr/local/bin/release-gate allow /etc/release-gate app.tar my-shop 12 /srv/release/app.tar
rsync /srv/release/app.tar deploy@my-shop.example:/srv/app/
```

`sudo`, because the gate writes in these two folders, and nobody else may. The copy holds the very bytes that were judged: whoever changes `app.tar` after the "yes" changes nothing of what goes out. Two deployments at the same moment do not mix: each writes its copy under a name of its own, one decides after the other, and an older release never comes after a newer one. After a "NO", the copy of the last release stays, and nothing is copied of a file that lacks a signature. People send their signature, `app.tar.12.alice.signature`, by any way, beside `app.tar`: it is no secret.

### An order, that must be obeyed once

"Open the antenna", "wire this money", "delete these files": it need not be a program. But the same release may go out again, because a deployment may be cut. Whoever recorded an order would send it a second time, with its true signatures, and it would be obeyed twice. So for an order, ask `allow-once`:

```sh
echo "open the antenna" > order.txt
release-gate sign alice order.txt antenna 7
release-gate sign carol order.txt antenna 7
release-gate allow-once gate order.txt antenna 7 to-obey.txt
```

```text
you signed antenna 7 b965f11b58202d591a02c04c80e9f545204b3a2aee4afc6db0bac163298ec9e5
you signed antenna 7 b965f11b58202d591a02c04c80e9f545204b3a2aee4afc6db0bac163298ec9e5
yes: 2 of alice bob carol
```

The second time, the answer is no:

```sh
release-gate allow-once gate order.txt antenna 7 to-obey.txt
```

```text
NO: antenna 7 went out already: sign a larger number
```

Your script for orders has `allow-once`, and never `allow`: that one says "yes" to the last order again, as to a program whose deployment was cut.

Obey what the copy holds, here `to-obey.txt`: it has the very bytes that were judged. A machine that stops between the "yes" and the work has not obeyed, and nobody is told "yes" again: the people sign the order once more, under a new number.

### In your project

**In one command:** [`cookbook add release-gate`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-script bitcoin2050-primitives getrandom
cargo add bitcoin2050-shrincs --features arm-sha2,x86-avx2
```

**2. Copy [gate.rs](release-gate/gate.rs), [policy.rs](release-gate/policy.rs), [release.rs](release-gate/release.rs) and [held_file.rs](../zstd/shared/held_file.rs)** in your folder `src`, with [given_files.rs](../block-files/shared/given_files.rs), which opens nothing but files, and [new_file.rs](../zstd/shared/new_file.rs), which gives a file its name once it is whole. This is the decision: the policy is read, each signature is verified, and each line of the policy is asked.

```rust
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use bitcoin2050_shrincs::PublicKey;

use crate::policy::{Way, read_policy};
use crate::release::{Copy, Release, Released, SecondTime, read_public_key, read_signature};
```

```rust
/// Every line is tried, so that one that cannot be run is seen before the day when it is needed.
fn way_that_says_yes(
    folder: &str,
    file: &str,
    release: &Release,
    now_seconds: i64,
) -> Result<Option<String>, Box<dyn Error>> {
    let gate = Gate::open(folder)?;
    let has_signed = |name: &str| {
        let signature = read_signature(&signature_file(file, release, name)).unwrap_or_default();
        gate.keys.get(name).is_some_and(|key| release.is_signed_by(key, &signature))
    };
    let mut yes = None;
    for way in &gate.policy {
        if way.says_yes(now_seconds, has_signed)? {
            yes = yes.or(Some(&way.line));
        }
    }
    Ok(yes.cloned())
}
```

At the top of your `main.rs`:

```rust,ignore
mod gate;
mod given_files;
mod held_file;
mod new_file;
mod policy;
mod release;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use gate::{allow_once, publish};
use release::Release;
```

**3. Call it.** `decide` says yes or no. `publish` makes the copy too, once enough people have signed:

```rust,ignore
let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs().try_into()?;
let release = Release::of_file("shop.tar", "shop", "12")?;
match publish("gate", "shop.tar", &release, Path::new("public/shop.tar"), now)? {
    Ok(yes) => println!("published: {yes}"),
    Err(refusal) => println!("NO: {refusal}"),
}
```

For an order, a transfer for example, `allow_once` says yes once, and never again for the same number:

```rust,ignore
let order = Release::of_file("order.txt", "transfers", "1041")?;
match allow_once("gate", "order.txt", &order, Path::new("orders/1041.txt"), now)? {
    Ok(yes) => println!("carry it out: {yes}"),
    Err(refusal) => println!("NO: {refusal}"),
}
```

The whole program is in [main.rs](release-gate/main.rs).

**You have signatures of your own?** Take [policy.rs](release-gate/policy.rs) alone, with the crate `bitcoin2050-script`. It knows nothing of files or keys. Read the policy once with `read_policy`, then ask each line, and say who signed:

```rust
/// Whether the line is satisfied. `has_signed` is asked about a name, once for each person of the line.
pub fn says_yes(
    &self,
    now_seconds: i64,
    has_signed: impl Fn(&str) -> bool,
) -> Result<bool, Box<dyn Error>> {
    // …
}
```

### Good to know

- The scheme of these signatures is BIP 363, still a draft. [Which signature?](../README.md#which-signature) compares it with the others.
- **Two signatures take 11.6 KB**: ten seconds of a radio at 9,600 bits a second. For a line that slow, one machine that keeps a count makes [short ones](../shrincs/README.md#make-short-signatures), from 548 bytes.
- You keep a list of the cryptography in your product? The crate brings a library in C for the curve of Bitcoin, secp256k1. `release-gate` never calls it.
- Two groups at once: `1 of alice bob and 1 of dave erin`, somebody of the team and somebody of the security.
- For the rules that `of` cannot say, write the words of a script: `carol CHECKSIG IF 1 ELSE alice CHECKSIG SWAP bob CHECKSIG BOOLAND ENDIF`. A line that would say yes when nobody signs is refused before anything else, and so are a line where a signature says no and a name without its `CHECKSIG`. A wait is a day, `from 2027-03-01`: `CHECKSEQUENCEVERIFY` measures the age of a coin, and is refused here.
- To go back to an older version, sign it again under a new number. The gate remembers the last one in `released.txt`, and writes the SHA-256 of these lines at the end. If this file is damaged by a single bit, cut or gone, it says no until you put its last copy back: without it, an old release would pass for the first one, and an order would be obeyed again. A machine that stops in the very first call loses nothing, and the next call goes on.
- You built `app.tar` again under the same number, and `sign` says that the signature is there already? Remove it, and sign again: the old one is worth nothing for the new file.
- A name is made of small letters, digits and dashes, a letter first: `jean-2`. Each name has its own key: the gate refuses two names with the same one, since that person would count for two.
- The file may be larger than the memory of the machine: it is read piece by piece. The answer itself takes less than a tenth of a second.
- Somebody loses their key, or leaves? Make a new key, replace the `.public` file in the folder, or take the name out of the policy. It counts from the next release on.
- A key is a file that only its owner reads. Keep a copy of it elsewhere: nobody can make it again.

## Check a withdrawal before it leaves

![Before each withdrawal leaves, a second program looks at who is paid, how much, and the fee; an address that nobody asked for stops it.](check-withdrawal/cover.svg)

**The situation.** Your company pays its customers in bitcoins, two hundred withdrawals a day. A payment that has left never comes back. The program that builds them had one bug last spring, and a thief who gets into that machine would change one address in a hundred. So another program, which did not build the withdrawal, takes a last look at it: the signatures, what each customer receives, where the change goes, the fee, whether it can leave today, and whether nodes would pass it on.

**In thirty years**: not made for that. It looks at a payment on the day when it leaves, with the signatures of Bitcoin, that a quantum computer large enough would forge. For what must be signed for long, take [release-gate](#let-two-people-out-of-three-decide) instead.

![A last look before the money leaves: the signatures, the customer, the change, the fee, the date.](check-withdrawal/drawing.svg)

### Try it

Give the withdrawal, the transactions that made its coins, the height of the last block, and the largest fee that you accept. Then `address=amount` for each customer, and your own addresses:

```sh
check-withdrawal sample/transaction.hex sample/parents.hex 122 0.0001 bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa=1.25 bcrt1qcaffqvzjv09lxg86nfgwa80h9k5zerm64hurqs
```

```text
fd0bb53138ce92850f101f2b431eb81f53b2140ecb83644543c2498cbd264308 can leave, its fee is 0.00003450
```

Now forget your own address, as if somebody had put theirs in its place, and ask twelve blocks earlier:

```sh
check-withdrawal sample/transaction.hex sample/parents.hex 110 0.0001 bcrt1qjy4eldg62rj0sdh42sykakh0hw9u06wcdycesa=1.25
```

```text
output 0: 0.99992870 goes to an address that nobody asked for
it cannot leave before block 112, and this is 110
DO NOT SEND it
```

It ends with 1, so that a script stops there.

### In your project

**In one command:** [`cookbook add check-withdrawal`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-script bitcoin2050-primitives
```

**2. Copy three files in your folder `src`**: [withdrawal.rs](check-withdrawal/withdrawal.rs), which judges, [relay.rs](shared/relay.rs), which knows what nodes refuse, and [transactions.rs](shared/transactions.rs), which reads the files. The first one imports:

```rust
use std::error::Error;

use bitcoin2050_primitives::address::{AddressPrefixes, decode_destination};
use bitcoin2050_primitives::{SerializedAmount, Transaction};
use bitcoin2050_script::{
    InputError, SignatureVerifier, SpentOutput, TransactionDigests, VerificationFlags,
    verify_input_with_flags,
};

use crate::relay::{fee_of, refusal_of_every_block, refusal_of_input, refusals, total};
```

and does this:

```rust
/// Looks at the signatures, the outputs, the fee, the dates, and what nodes ask before they pass a transaction on. `coins` are those
/// that the inputs spend, in order.
pub fn check(
    withdrawal: &Transaction,
    coins: &[SpentOutput],
    order: &Order,
    now: &Now,
) -> Result<Verdict, Box<dyn Error>> {
    let mut faults = faults_of_signatures(withdrawal, coins)?;
    faults.extend(faults_of_outputs(withdrawal, &order.outputs));
    faults.extend(faults_of_dates(withdrawal, now));
    let fee = fee_of(withdrawal, coins);
    if let Some(paid) = fee.filter(|paid| *paid > order.largest_fee) {
        let largest = order.largest_fee.to_decimal();
        faults.push(format!("its fee is {}, more than {largest}", paid.to_decimal()));
    }
    if let Some(why) = refusal_of_every_block(withdrawal, coins) {
        faults.push(format!("no block would take it: {why}"));
        return Ok(Verdict { fee, faults });
    }
    faults.extend(refusals(withdrawal, coins).iter().map(|why| not_relayed(why)));
    Ok(Verdict { fee, faults })
}
```

At the top of your `main.rs`:

```rust,ignore
mod relay;
mod transactions;
mod withdrawal;

use std::time::{SystemTime, UNIX_EPOCH};

use transactions::{coins_of, read_one, read_transactions};
use withdrawal::{Now, Order, check};
```

**3. Call it between the program that signs and the node that sends.** `withdrawal.hex` is what was signed, and `earlier.hex` has the transactions that it spends. The order is what you asked for: the largest fee, each customer with their amount, then an address of yours for the change. `height` is the last block of your node, what `getblockcount` answers:

```rust,ignore
let withdrawal = read_one("withdrawal.hex")?;
let coins = coins_of(&withdrawal, &read_transactions("earlier.hex")?)?;
let customer = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq=0.25";
let change = "bc1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qccfmv3";
let order = Order::read("0.0005", &[customer, change])?;
let seconds = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
let verdict = check(&withdrawal, &coins, &order, &Now { height: 900_000, seconds })?;
for fault in &verdict.faults {
    println!("{fault}");
}
```

`verdict.faults` has one sentence for each fault. When there is none, give the transaction to your node with `sendrawtransaction`. The whole program is in [main.rs](check-withdrawal/main.rs).

**4. Where the arguments come from.** The amounts of the customers, from your own records, and never from the program that built the withdrawal. The coins, from your node: `getrawtransaction` for each transaction that the withdrawal spends. The height, from `getblockcount`.

### Good to know

- An output that is in nobody's list is a fault: that is how a wallet that was tampered with takes the change.
- The amounts of the coins are read in the transactions that made them. A wrong one, believed, can hide an enormous fee.
- Many wallets date a transaction with the last block, so give the height of now. A node that is late would say that it cannot leave yet.
- A fee of less than a tenth of a satoshi for each virtual byte, an amount that costs more to spend than it brings (294 satoshis at an address `bc1q…` of 42 letters), an unknown version: the withdrawal would stay on your own node, and the program says `the nodes would not relay it`. A customer who asks for so little has to wait for a second withdrawal.
- What only a node knows: whether the coins are still there and old enough, and whether its memory is full, when it wants a larger fee. `testmempoolaccept` asks it, without sending anything.

## See who can empty a vault, and when

![Before any money goes in a vault, you read who can open it and when; one word forgotten, and it opens for anybody.](who-can-spend/cover.svg)

**The situation.** An association keeps its bitcoins in a vault: two directors out of three, or the treasurer alone after a month, in case two directors die in the same car. Such a vault is a script, and somebody wrote it. If a word is missing, the money goes to the first passer-by, or stays there until the end of time. You find out when it is too late, unless you ask before any money is in it.

**How it works.** The program reads the script word after word, before anybody gives it anything. Each time that the script asks a question, about a signature, a size or a number, both answers are followed, so that no way out is forgotten. Then it takes each way with the simplest items that do, and the rules of the network say whether it opens. No key is needed: a signature here is only the name of who would sign.

![A vault is tried with every signature before any money is in it: who opens it, and when.](who-can-spend/drawing.svg)

### Try it

Your wallet calls this script the witness script, and shows it in hexadecimal. One is here to try:

```sh
who-can-spend script/who-can-spend/vault.hex
```

```text
vault: bc1qgpu2fvfu7df46fq50nz9wruyzfczha009ghfzyaxs3a7g66ck9vst9s0w2
key 1: 03e33ced4a88ffa812d4c4e40e87a6a4e6149d544142577c7252457a2587f535a7
key 2: 0399adefe7e150269abf74a0bac0936e7388bc715c3caa5e8aa82cba3e318ae9fb
key 3: 027a60ee7100c65350b18addf164d7d9b3b398b01913e31ab2680dbd036c08e993
key 4: 0357d7d15d009b4b43109f01fd826201d57460f0a9a31a884b36a79f95a1edc183
key 1 + key 2: at any time
key 1 + key 3: at any time
key 2 + key 3: at any time
key 4: once the coin is 4320 blocks old, about 30 days
```

Beyond ten ways that differ by the people alone, one line says them all: `any 8 of 16 (key 1, key 2, …)`.

Compare the first line with the address that your wallet shows, and the keys with those of your people. Then read the last lines aloud: is that what you wanted? Send nothing there if one of them says:

- `ANYBODY`: a branch without a key, or one that ends without an answer, as an `IF` whose `ELSE` was forgotten.
- `if a miner takes it`: nodes do not pass such a payment on, but a miner may put it in a block, for himself or for whoever pays him.
- `NOBODY`: no transaction can ever satisfy the script. One that waits for a height and for a date does this: a transaction says one or the other. So does one that is too long to run.
- `LOOK CLOSER`: something stands where a key should, and nobody can sign for it: one mistyped letter does this half of the time. Or the script asks a question that the program does not follow, and a way may be hidden there.

In these four cases, the program ends with 1.

### In your project

**In one command:** [`cookbook add who-can-spend`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-script bitcoin2050-primitives
```

**2. Copy seven files in your folder `src`**: [vault.rs](who-can-spend/vault.rs), which answers, with [reading.rs](who-can-spend/reading.rs), which finds the ways, [answers.rs](who-can-spend/answers.rs), which finds what to give, [words.rs](who-can-spend/words.rs), [numbers.rs](who-can-spend/numbers.rs), [groups.rs](who-can-spend/groups.rs), which says many ways in few lines, and [report.rs](who-can-spend/report.rs), which puts the answer in words. The first one imports:

```rust
use std::cell::RefCell;
use std::collections::BTreeSet;

use bitcoin2050_primitives::{Sha256, hex};
use bitcoin2050_script::{
    InputScripts, ScriptError, ScriptFlags, SignatureChecker, SignatureVersion, TaprootSpendData,
    VerificationFlags, verify_script,
};

use crate::answers::{Answers, Item, Stop, Test, hash_with};
use crate::reading::{Path, Reading, read};
use crate::words::{Word, words_of};
```

What it gives back for each way out:

```rust
/// One way to spend: who has to sign, who has to tell a secret, and what must have passed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Way {
    pub signers: BTreeSet<Signer>,
    /// The hashes whose secret must be told, by their place in the vault.
    pub secrets: BTreeSet<usize>,
    pub waits: Waits,
    /// A block may hold this payment, and nodes do not pass it on: a miner has to take it.
    pub needs_a_miner: bool,
}
```

At the top of your `main.rs`:

```rust,ignore
mod answers;
mod groups;
mod numbers;
mod reading;
mod report;
mod vault;
mod words;

use report::report;
use vault::Vault;
```

**3. Call it when a customer makes a vault**, and show them the answer before the address. `script` is a `Vec<u8>`, the bytes of the script. The second argument has the keys and the secrets behind its hashes, when you know them:

```rust,ignore
let (said, is_good) = report(&Vault::new(script, &[])?);
println!("{said}");
if !is_good {
    println!("do not send money there");
}
```

Say it in your own words? `vault.every_way()` gives each way to spend, with who has to sign and what must have passed, and `vault.wrong_keys()` the keys that are none. The whole program is in [main.rs](who-can-spend/main.rs).

### Good to know

- A key is often in the script by its hash alone. The program then says "the key of hash 1", and it is for you to know whose it is. Give the key after the file: `who-can-spend vault.hex <key>` shows it beside its hash, `hash 1: …, that of 03e3…`, and refuses one that no hash comes from. The same goes for the secret of a payment of Lightning.
- A key that is a point of the curve is one that somebody may have, and no more: the program cannot know that the secret was lost.
- An age in blocks and an age in hours are two different waits, and both are shown: nobody knows which one ends first.
- It judges the scripts behind an address of 62 letters, `bc1q…`, and not those of taproot, `bc1p…`.
- Ten keys take a hundredth of a second, fifteen less than a second, and sixteen three seconds. Beyond, there may be too many groups to try them all: the program stops, and says so.

## Know whether a transaction is valid, and why not

![A payment of six coins is refused with a code name; the program names the coin that is wrong, and says why in a sentence.](verify-transaction/cover.svg)

**The situation.** Your program builds a transaction, and the node answers `mempool-script-verify-flag-failed`. It has six inputs. Which one is wrong, and what is wrong with it? This program judges each input alone, then the whole, and says it in a sentence.

![A node says no with a code name; this program judges each input and says why in a sentence.](verify-transaction/drawing.svg)

### Try it

Give the transaction, then the file of those that it spends, one a line:

```sh
verify-transaction sample/transaction.hex sample/parents.hex
```

```text
input 0: valid
input 1: valid
input 2: valid
```

Change one digit of an amount, and each of them says `refused: its script answers no: most often, the signature is wrong, or of another transaction or amount (NULLFAIL)`. The name at the end is that of the rule. A node answers the same in its own words: `mempool-script-verify-flag-failed (Signature must be zero for failed CHECK(MULTI)SIG operation)`. There is a third answer, `valid, not relayed`: a miner could put it in a block, but nodes do not pass it on.

What is wrong with the transaction itself comes on a line of its own, `the whole:`, as a fee too small, or outputs that are worth more than the coins.

### In your project

**In one command:** [`cookbook add verify-transaction`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-script bitcoin2050-primitives
```

**2. Copy three files in your folder `src`**: [verdicts.rs](verify-transaction/verdicts.rs), which judges, [relay.rs](shared/relay.rs), which knows what nodes refuse, and [transactions.rs](shared/transactions.rs), which reads the files. The first one imports:

```rust
use std::error::Error;
use std::fmt::{self, Display};

use bitcoin2050_primitives::Transaction;
use bitcoin2050_script::{
    InputError, ScriptFlags, SignatureVerifier, SpentOutput, TransactionDigests, VerificationFlags,
    verify_input, verify_input_with_flags,
};

use crate::relay::{refusal_of_every_block, refusal_of_input, refusals};
```

and judges:

```rust
/// One verdict for each input. `coins` are those that the inputs spend, in order. In a server, make one `SignatureVerifier` when it
/// starts, and share it between threads.
pub fn judge(
    verifier: &SignatureVerifier,
    transaction: &Transaction,
    coins: &[SpentOutput],
) -> Result<Vec<Verdict>, Box<dyn Error>> {
    let digests = TransactionDigests::new(transaction, coins)?;
    let mut verdicts = Vec::new();
    for (input, (spends, coin)) in transaction.inputs.iter().zip(coins).enumerate() {
        // The rules of a block of today: no node accepts an input that breaks them.
        let in_a_block = verify_input(verifier, &digests, input, ScriptFlags::POST_TAPROOT);
        // What nodes ask besides, before they pass a transaction on.
        let relayed =
            verify_input_with_flags(verifier, &digests, input, VerificationFlags::STANDARD);
        verdicts.push(match (in_a_block, relayed) {
            (Ok(()), Ok(())) => match refusal_of_input(spends, coin) {
                None => Verdict::Valid,
                Some(why) => Verdict::NotRelayed(why.to_owned()),
            },
            (Ok(()), Err(why)) => Verdict::NotRelayed(in_words(&why)),
            // A node answers with the first rule of its own that is broken: its name is the one that you look for here.
            (Err(_), Err(why)) | (Err(why), Ok(())) => Verdict::Refused(in_words(&why)),
        });
    }
    Ok(verdicts)
}
```

At the top of your `main.rs`:

```rust,ignore
mod relay;
mod transactions;
mod verdicts;

use bitcoin2050_script::SignatureVerifier;

use transactions::{coins_of, read_one, read_transactions};
use verdicts::{judge, judge_the_whole};
```

**3. Call it**, with the transaction and those that it spends, each in hexadecimal on a line:

```rust,ignore
let transaction = read_one("transaction.hex")?;
let coins = coins_of(&transaction, &read_transactions("parents.hex")?)?;
for (input, verdict) in judge(&SignatureVerifier::new(), &transaction, &coins)?.iter().enumerate() {
    println!("input {input}: {verdict}");
}
for verdict in judge_the_whole(&transaction, &coins) {
    println!("the whole: {verdict}");
}
```

Both have to be `Verdict::Valid`, each input and the whole. The whole program is in [main.rs](verify-transaction/main.rs).

### Good to know

- Your node gives the transactions that are spent, with `getrawtransaction <name>`. If one is missing, the program says its name.
- Valid does not mean that it can leave today: for a payment with a date, see [dated-payment](../consensus/README.md#know-when-a-dated-payment-can-leave). Nor that the coins are still there: only a node knows it.
- In a server, make one `SignatureVerifier` when it starts, and share it between threads.

## Sign with a key that stays in its safe

![The key of a company stays in its safe; the payment goes to the safe to be signed, and the key never comes out.](sign-elsewhere/cover.svg)

**The situation.** The key of your company is in a hardware module, or at a cloud provider that signs for you. It never comes out: that is why you pay for it. But the module knows nothing of Bitcoin, and only signs 32 bytes. You have a payment to make tonight.

**How it works.** The program says which 32 bytes to sign for each input. The safe signs them. The program puts the signatures in the payment, and verifies the whole as a node does before it gives it to you.

**In thirty years**: not made for that. Bitcoin asks for a signature on the curve secp256k1, that a quantum computer large enough would forge. For what must be signed for long, take [release-gate](#let-two-people-out-of-three-decide) instead.

![The program says what to sign, the safe signs without its key ever leaving, and the transaction is made.](sign-elsewhere/drawing.svg)

### Try it

First, what to sign, with the public key of each input, in their order. This sample spends three coins, of two keys: the first and the last coin have the same one. For your payment, the safe shows its public key:

```sh
sign-elsewhere hashes sample/transaction.hex sample/parents.hex 03e33ced4a88ffa812d4c4e40e87a6a4e6149d544142577c7252457a2587f535a7 0399adefe7e150269abf74a0bac0936e7388bc715c3caa5e8aa82cba3e318ae9fb 03e33ced4a88ffa812d4c4e40e87a6a4e6149d544142577c7252457a2587f535a7
```

```text
input 0: a2e2f01f340e0f3da46230228b30494a9ecd0ae3f90c3124285f7eec1f8c8a65
input 1: c9081de5f2cb5fecd7be37dbd4d224fe864a6f1312b9476ce6c5705c38399f2f
input 2: 1f4b753befe44d3dcb019c785ac710e17589f675b2bf1b2ae45131d4564104c5
```

### With your own safe

**1. Make a payment without its signatures.** Your node does it, from the coins that you spend and the addresses that you pay, and the file with the transactions that made these coins comes from it too. Two commands of the node, whose answers go in two files:

| Command | File |
| --- | --- |
| `createrawtransaction '[{"txid":"<name>","vout":0}]' '[{"<address>":0.1}]'` | `unsigned.hex` |
| `getrawtransaction <name>`, one for each coin | `parents.hex` |

What the outputs do not take is the fee: count your change twice. Without a fee, or with an amount too small for the nodes, the program refuses here, before the safe signs.

**2. Ask for the hashes**, as above, with `unsigned.hex`.

**3. Have the safe sign each one as it is.** Most services call this "signing a digest": the safe must not hash it again. The curve of the key must be `secp256k1`. OpenSSL can play the safe, to try the whole on a test network:

```sh
openssl ecparam -name secp256k1 -genkey -noout -out key.pem
openssl ec -in key.pem -pubout -conv_form compressed -outform DER | tail -c 33 | xxd -p -c 33
echo "<the hash>" | xxd -r -p > hash
openssl pkeyutl -sign -inkey key.pem -in hash | xxd -p -c 80
```

The second line shows the public key, and the last one the signature.

**4. Put the signatures back**, one for each input:

```sh
sign-elsewhere attach unsigned.hex parents.hex <key>:<signature> <key>:<signature>
```

You get the signed transaction, ready for `sendrawtransaction`. A signature of another payment, or by another key, is refused here, with the number of its input.

### In your project

**In one command:** [`cookbook add sign-elsewhere`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-script bitcoin2050-primitives
```

**2. Copy [safe.rs](sign-elsewhere/safe.rs), [relay.rs](shared/relay.rs) and [transactions.rs](shared/transactions.rs)** in your folder `src`. The first one imports:

```rust
use std::error::Error;

use bitcoin2050_primitives::{Sha256, Transaction, ripemd160};
use bitcoin2050_script::sighash::SIGHASH_ALL;
use bitcoin2050_script::{
    InputError, SignatureVerifier, SpentOutput, TransactionDigests, VerificationFlags,
    verify_input_with_flags,
};

use crate::relay::{refusal_of_every_block, refusal_of_input, refusals};
```

About one signature out of two would be refused without this function: of the two numbers that sign the same thing, nodes only pass on the smaller one, and a safe gives either.

```rust
/// The same signature, with the smaller of its two possible S. Safes give either one, and nodes pass on only that one (BIP146).
pub fn with_low_s(signature: &[u8]) -> Result<Vec<u8>, String> {
    let (r, s) =
        numbers_of(signature).ok_or("this is not a signature: give it in DER, or as 64 bytes")?;
    let other = curve_order_minus(&s);
    let numbers = [der_number(&r), der_number(&s.min(other))].concat();
    Ok([&[DER_LIST, numbers.len() as u8], numbers.as_slice()].concat())
}
```

At the top of your `main.rs`:

```rust,ignore
mod relay;
mod safe;
mod transactions;

use bitcoin2050_primitives::{TransactionEncoding, hex};

use safe::{Signed, attach, hashes_to_sign};
use transactions::{coins_of, read_one, read_transactions};
```

**3. Call it,** before and after the safe. `key` is a `Vec<u8>`, the public key of the safe, one for each input:

```rust,ignore
let transaction = read_one("transaction.hex")?;
let coins = coins_of(&transaction, &read_transactions("earlier.hex")?)?;
for hash in hashes_to_sign(&transaction, &coins, &[key.clone()])? {
    println!("to sign: {}", hex::encode(&hash));
}
```

`signature` is a `Vec<u8>`, what the safe answers:

```rust,ignore
let transaction = attach(transaction, &coins, &[Signed { key, signature }])?;
println!("{}", hex::encode(&transaction.encode(TransactionEncoding::WithWitness)));
```

The whole program is in [main.rs](sign-elsewhere/main.rs).

### Good to know

- The safe signs what it is given, and does not know what it pays. Look at the payment before, with [check-withdrawal](#check-a-withdrawal-before-it-leaves).
- Each hash covers the amounts of the coins. If somebody lied to you about an amount, to make you pay a large fee, the signature is worth nothing.
- The coins must be at addresses `bc1q…` of 42 letters, or `3…` around one.
