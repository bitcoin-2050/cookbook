# Keep an antivirus away from your files: five programs with obfuscation

An antivirus knows some runs of bytes, and takes away any file that holds one. If your program keeps what strangers send, sooner or later one of them sends such a run, and your file disappears while you use it. [`bitcoin2050-obfuscation`](https://github.com/bitcoin-2050/obfuscation) mixes a file with a random key as it is written, and takes the mask off as it is read: on the disk, nothing in it looks like anything any more.

**This hides nothing from a person**: the key is beside the files. It is not encryption, and a file taken out is as dangerous as it was. Nor does it erase anything to remove the key: [it can be found again](#find-a-key-that-is-lost). To keep a secret, take [backup-folder](../zstd/README.md#save-a-folder-every-night-on-a-disk-that-is-not-yours) or [small-messages](../zstd/README.md#shrink-messages-of-a-few-hundred-bytes).

**Its speed**: you will not see the mask. One processor puts it on a gigabyte in 14 thousandths of a second; the disk takes the rest. A loop that you write yourself, eight bytes at a time, goes as fast. What you take here is what stands around it: one key for a folder, even when eight programs start together, readers that go straight to the middle of a film, and a key that is lost or damaged is told. [All the measures](#how-fast), beside `cp`, that masks nothing.

**Against a quantum computer**: nothing is hidden here, so there is nothing to break. One recipe proves something: the seal of the links of [serve-videos](#play-a-masked-video-from-any-moment) rests on a secret of 256 bits and on SHA-256; as far as is known, a quantum computer would only try faster, and still need far too many tries to make one without this secret.

## Before you start

**You want one of them alone?** [`cookbook take keep-uploads`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once:

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-obfuscation
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name: `keep-uploads`, `shared-log`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, and what the programs write there stays out of git.

The key of a mask, `xor.dat`, is no secret: every account of the computer can read it, and it opens nothing but the mask. What is secret, `links.secret`, is for your account alone. On Windows it takes the rights of its folder: keep it under `C:\Users\<your name>`, because at the root of a disk every account can read it.

**To take one by hand**, copy the files that it names in the folder `src` of your project, and name each at the top of your `main.rs`: `mod uploads;` for `uploads.rs`. Two of them come back: [key.rs](shared/key.rs) draws the key of a folder once, and never a second time, and [new_file.rs](../zstd/shared/new_file.rs), which has no crate behind it, gives a file its name only once it is whole on the disk.

## What do you have?

| You have | Take |
| --- | --- |
| files that strangers send | [keep-uploads](#keep-the-files-that-strangers-send) |
| a log that holds what strangers typed | [shared-log](#write-a-log-that-no-antivirus-removes) |
| videos to show to those that you choose | [serve-videos](#play-a-masked-video-from-any-moment) |
| two masked folders, a key each | [join-folders](#bring-two-folders-into-one) |
| the block files of a Bitcoin node | [readable-copy](#copy-the-block-files-as-other-programs-read-them) |
| masked files, and no key any more | [find it again](#find-a-key-that-is-lost) |

## How fast

| | ARM, 14 cores | x86-64, 8 cores |
| --- | --- | --- |
| a film of 1 GB, masked for the disk | 0.66 s, and 0.33 s with cp, without a mask | 1.08 s, and 0.66 s with cp, without a mask |

Each time is the middle one of five. These programs use every processor where it helps, the usual tools one. For those of your computer: `python3 speed.py obfuscation`. It builds what it needs.

Where the usual tool is ahead:

- **A film of 1 GB, masked for the disk**: `cp` only copies. Here every byte is read, masked and written.

## Keep the files that strangers send

![A customer sends the virus that they found to the support, and the antivirus of the server does not take the file away.](keep-uploads/cover.svg)

**The situation.** You run the support of a software house. Customers attach files to their messages, 400 a day, and one of them writes about a virus: he attaches it. The antivirus of the server takes the file away while your program copies it, the message shows an error, and your colleague never sees what the customer wanted to show. Turn the antivirus off for this folder, and the next scan of the whole disk finds it again. Masked, the file goes unnoticed, and comes back as it was sent.

![Files from strangers are kept masked, so that no antivirus removes them, and come back as they were.](keep-uploads/drawing.svg)

### Try it

`add` keeps a file under its SHA-256, and says it; `take` gives it back:

```sh
keep-uploads add uploads sample/coins.json
keep-uploads take uploads 98639af27f206515a4f66a12a87f857c748153a7f4ccf570283ac51adcdbcf0a my-coins.json
```

```text
98639af27f206515a4f66a12a87f857c748153a7f4ccf570283ac51adcdbcf0a
```

### In your project

**In one command:** [`cookbook add keep-uploads`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The second one makes the names, SHA-256:

```sh
cargo add bitcoin2050-obfuscation bitcoin2050-primitives
```

**2. Copy [uploads.rs](keep-uploads/uploads.rs), [key.rs](shared/key.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The first one starts with these lines:

```rust
use std::error::Error;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use bitcoin2050_obfuscation::{ObfuscatedReader, ObfuscatedWriter, ObfuscationKey};
use bitcoin2050_primitives::{Sha256, hex};

use crate::key::{KEY_FILE, KNOWN_STARTS, key_between, key_from, key_of, key_of_new};
use crate::new_file::{NewFile, named, remove_abandoned};
```

An upload is masked as it arrives, whatever its size, and its name comes at the end:

```rust
/// Keeps what `upload` gives, as it comes, and says its name. The same file sent twice is kept once.
pub fn add(&self, upload: impl Read) -> io::Result<String> {
    let mut file = NewFile::create_private(&self.folder.join("upload"))?;
    let name = copy_and_hash(upload, ObfuscatedWriter::new(&mut file, self.key))?;
    file.set_name(&self.folder.join(&name));
    // One that is there already has the same content, or was damaged by the disk: this one is good.
    file.replace()?;
    Ok(name)
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod key;
mod new_file;
mod uploads;

use std::fs::File;
use std::path::Path;

use uploads::Uploads;
```

**3. Open the folder when your server starts**, share it between your threads, and give it each upload: the body of a request, a connection, a file.

```rust,ignore
let uploads = Uploads::open(Path::new("uploads"))?;
let name = uploads.add(File::open("contract.pdf")?)?;
```

Write the name that it gives in your database, with the one that the customer chose. To give the file back, here in another file:

```rust,ignore
uploads.take(&name, File::create("contract-again.pdf")?)?;
```

The whole program is in [main.rs](keep-uploads/main.rs).

### Good to know

- **The key is in `uploads/xor.dat`: copy it with the files.** Without it, they are noise. The program keeps a copy beside it, `uploads/xor.dat.copy`. When the key is lost, or when the disk changes one bit of either, the program says so and draws no other key: that would hide the loss until the day you need a file. Both are gone? [The key can often be found](#find-a-key-that-is-lost). In a folder of before, without this copy, `Uploads::open` reads three of the smallest uploads again, and refuses a key that opens none of them.
- The server crashes in the middle of an upload? What came of it, `upload.….unfinished`, goes away when `Uploads::open` is called again. What is still coming to another program stays.
- The same file sent twice takes the room of one. If the disk damaged the first copy, the second one repairs it.
- When a file comes out, its SHA-256 is computed again, so a damage of the disk is seen. `sha256sum uploads/*` gives other names than those of the files, since it reads them with their mask: to compare a copy with another, take the files out.
- Set a limit to what one customer sends, as [receive-uploads](../zstd/README.md#take-files-from-strangers) does.

## Write a log that no antivirus removes

![An attack that failed is written in the log of the shop, and the antivirus no longer takes the whole log away.](shared-log/cover.svg)

**The situation.** The log of a web server is full of attacks that failed, written as they came: `GET /?q=<script>…`. That is enough for an antivirus to take the whole log away, one night, with the orders of the day in it. This one is masked. And the shop, the payments and the mails, three programs, write in it at the same time.

![Several programs write in one masked log, one at a time; you read it in plain.](shared-log/drawing.svg)

### Try it

```sh
echo "GET /?q=<script>steal()</script>" | shared-log write shop.log
shared-log read shop.log
```

```text
GET /?q=<script>steal()</script>
```

Your server prints its log? Give it what it prints, `my-server | shared-log write shop.log`. `grep` no longer reads the file, but it reads what `read` prints:

```sh
shared-log read shop.log | grep script
```

### In your project

**In one command:** [`cookbook add shared-log`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-obfuscation
```

**2. Copy [log.rs](shared-log/log.rs) and [key.rs](shared/key.rs) in your folder `src`.** A byte is mixed with the key by its place in the file. If two programs added a line at the same place, one of them would be lost for good. So each takes the file for itself, finds the end, writes, and gives it back:

```rust
fn alone<Done>(&self, act: impl FnOnce(&File) -> io::Result<Done>) -> io::Result<Done> {
    let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
    lock_the_one_at(&self.path, &mut file)?;
    let done = write_first_line(&file, self.key).and_then(|()| act(&file));
    file.unlock()?;
    done
}
```

`lock_the_one_at` looks at the name each time: when somebody gave the log another one, the next line begins a new log.

At the top of your `main.rs`:

```rust,ignore
mod key;
mod log;

use std::path::Path;

use log::SharedLog;
```

**3. Open the log when your program starts**, and give it a line at a time, from any thread:

```rust,ignore
let log = SharedLog::open(Path::new("shop.log"))?;
log.add(b"2026-07-14 10:05:09 order 1041 is paid")?;
```

An error says that this line is not in the log: a full disk for example. `add_together` writes several lines, and no other program puts one between them. The whole program is in [main.rs](shared-log/main.rs), and says how many lines are missing once the disk takes them again.

### Good to know

- You have a log already, in plain? It is not continued: masked lines would follow plain ones, and nobody would read the end. Start a new one with its lines, `shared-log write new.log < old.log`.
- Each `add` makes one line, whatever a stranger put in it: a line end inside is written `\x0A`, as Nginx does. Nobody can write a second line that says what they like. The other bytes that a terminal obeys are written so too, `\x0D` or `\x1B`: with them, a stranger would write over their own line, and you would read something else.
- A program that is stopped in the middle of a line spoils that line alone: the next one starts on its own.
- `add` gives the line to the system, and does not wait for the disk: when the power goes, the lines of the last seconds may be missing, with zeros in their place until a program writes there again. When none may be missing, as for a sale or an accident, take [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites), that waits.
- The disk is full? The server that prints its log goes on. The lines that had no room are counted, and once there is some again, the log says it: `12 lines are missing here`.
- The key is in `xor.dat`, beside the log, and in `xor.dat.copy`: when the disk changes one of them, the program says so. All the logs of a folder share it. If it is gone, no log is continued, and none is started with another key. Every log can give it back: `shared-log find-key shop.log`. If the key is there, this says whether it is the right one.
- Whoever takes the disk reads the log. A log that must stay closed, the readings of a house or the visits of a patient, is another work. Begin with what [small-messages](../zstd/README.md#shrink-messages-of-a-few-hundred-bytes) does to each message, and keep the key on another disk.
- The log grows for ever. To start another one each month, give it another name in the same folder, `mv shop.log shop-2026-12.log`, and stop nothing: the programs that write go on in a new `shop.log`, from their next line. `logrotate` does the same: with its option `compress`, unpack an old log before you `read` it.
- Is your log on another disk? Give its true path: a link in its place is refused. Whoever may write in the folder could put one there, and choose the file where your lines go.
- A line may be as long as a megabyte. What is longer goes on in a line of its own.

## Play a masked video from any moment

![Who paid for a course watches it from any chapter, and a link that was put on a forum soon opens nothing.](serve-videos/cover.svg)

**The situation.** You sell courses on video: eighty films, 200 MB each. The films stay masked, because the teachers send them from their own computers, with whatever is on them. Your customers jump from one chapter to the next, so the server must start anywhere without reading what comes before. And a customer who paid sends the address of the film to a forum: the next day, 3,000 strangers watch it on your line.

**How it works.** The browser asks for the bytes from the middle of the film, and the server unmasks those alone. Each customer gets a link of their own, that says which film and until when. A seal ends it: 64 letters computed from the film, the hour and the secret of your server, that nobody else can make. Whoever changes a letter of the link gets nothing, and in two days it opens nothing at all.

**In thirty years**: not made for that. A link lasts some hours; as far as is known, a quantum computer would only try faster, and still need far too many tries to make its seal without the secret of the server. The films are only masked: whoever has the disk watches them.

![A viewer who has a link jumps to the middle of a masked film, and only that part is unmasked; a link that was changed opens nothing.](serve-videos/drawing.svg)

### Try it

Any film will do, or this file that stands for one:

```sh
head -c 50000000 /dev/urandom > film.mp4
serve-videos add videos film.mp4
serve-videos link videos film.mp4 48
serve-videos serve videos
```

`link` prints what follows the address of the server: `/film.mp4?until=1798499352&seal=afe1b218…`. In a second terminal, or in your browser, open `http://127.0.0.1:8080` with this link behind it. Another program has this port already? Say which one to take, `serve-videos serve videos 127.0.0.1:9000`. Then be the stranger, without a seal or with another hour:

```sh
curl http://127.0.0.1:8080/film.mp4
curl "http://127.0.0.1:8080/film.mp4?until=9999999999&seal=00"
```

Both answer `403 Forbidden`.

### In your project

**In one command:** [`cookbook add serve-videos`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-obfuscation bitcoin2050-primitives getrandom
```

**2. Copy [videos.rs](serve-videos/videos.rs), [key.rs](shared/key.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** The reader of the crate goes where it is told, as a file does:

```rust
/// The video from this place on, in plain. What comes before is not even read.
pub fn plain_from(&self, video: File, start: u64) -> io::Result<impl Read> {
    let mut plain = ObfuscatedReader::new(video, self.key);
    plain.seek(SeekFrom::Start(start))?;
    Ok(plain)
}
```

And here is who may watch. Nothing on the disk is touched before the seal is found good:

```rust
// `matches` takes the same time wherever the first difference is: nobody finds a seal by trying.
if !is_name(name) || !self.seal_of(name, until).matches(&seal) {
    return Err(Refusal::NotOurs);
}
if seconds_now() > until {
    return Err(Refusal::TooLate);
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod key;
mod new_file;
mod videos;

use std::io::{self, Read};
use std::path::Path;

use videos::{Videos, part_of, seconds_now};
```

**3. On the page of the customer who paid**, put a link that lasts as long as you like. `until` is a time, in seconds since 1970: here in two days.

```rust,ignore
let videos = Videos::open(Path::new("videos"))?;
let name = videos.add(Path::new("lesson-1.mp4"))?; // once for each video
let link = videos.link(&name, seconds_now() + 2 * 24 * 60 * 60)?;
```

**4. When a browser asks**, find the video, then the part of it, and send it. `name` is a `String` and `query` is a `String`, the two halves of the link, around its `?`. `range` is a `String`, the header of that name:

```rust,ignore
let (video, size) = videos.of_link(&name, &query).map_err(|_| "answer 403: not a link of ours, or it ended")?;
let part = part_of(&range, size).ok_or("answer 416: no such part")?;
let mut body = videos.plain_from(video, part.start)?.take(part.length);
io::copy(&mut body, &mut io::stdout())?; // your connection, in the place of the standard output
```

The whole server is in [main.rs](serve-videos/main.rs).

**5. Put it on the Internet behind Nginx or Caddy**, with HTTPS, as [any other server](../zstd/README.md#put-your-server-on-the-internet): without it, whoever is on the way copies the link and the film. The program only listens on `127.0.0.1`, and refuses another address unless you add `--open-to-the-network`.

### Good to know

- A link can still be given to a friend for the hours that it lasts. Make it short: a page makes a new one each time that it is opened. `link` refuses more than a year, so that a zero too many in a script does not make one that lasts for ever.
- Without a link there is nothing to read, whatever the page that a browser comes from: each film is `403 Forbidden`.
- `videos/links.secret` makes the links. Remove it and start the server again: every link given before is worth nothing.
- `videos/xor.dat` is the key of the mask, and `videos/xor.dat.copy` the same key: copy them with the films. If the key is lost, or if the disk changes one of the two, the program says so, and draws no other one. One film that a teacher still has [gives it back](#find-a-key-that-is-lost).
- Browsers play `.mp4`, `.m4v`, `.webm`, and the `.MOV` of a telephone, in small letters or in capitals. They save the others, and `add` tells you: make an MP4 first, `ffmpeg -i lesson.avi lesson.mp4`. An iPhone films in a form that some browsers do not know, HEVC, unless its camera is set to "Most Compatible": the same command makes it one that they all play.
- Two films of the same name: the first one stays, and the second one is refused. Names in any language are good, with an ending: a browser knows a film by its `.mp4`.
- A film whose copy was cut, by a crash or a full disk, never shows. What came of it goes away at the next start.
- The server holds less than two megabytes for each film that it sends. A visitor who takes nothing is let go after a minute, and when 500 of them are there, whoever has been silent for the longest time gives their place to the next one. A player that was paused asks again for the rest by itself.
- Each visitor takes two files of those that the system lets a program open: the call, and the film. A Mac gives 256, for a hundred visitors or so. Type `ulimit -n 2000` before you start the server, or `LimitNOFILE=2000` in its systemd service. Without that, the places turn faster.
- A film that is there and does not open is `503 Service Unavailable`, and the line of the server says why: `GET /film.mp4: 503 Service Unavailable, videos/film.mp4: Permission denied (os error 13)`. Only one that is gone is `404 Not Found`.

## Bring two folders into one

![Two servers of a support become one folder where every file opens, instead of a copy where half of them are noise.](join-folders/cover.svg)

**The situation.** Your support had two servers, and one is enough now. Each has 90,000 files of customers, masked with its own key. Copy one folder over the other, and half of the files are noise, with nothing that says which. Take the masks off first, and for one night the disk is full of plain viruses, in front of the antivirus.

![Two folders with a key each become one, and nothing is ever plain on the disk.](join-folders/drawing.svg)

### Try it

Two folders with a file each, then all in the second one. Twice, to see that nothing is done again:

```sh
keep-uploads add server-a sample/coins.json
keep-uploads add server-b sample/utxo.json
join-folders server-a server-b
join-folders server-a server-b
```

```text
98639af27f206515a4f66a12a87f857c748153a7f4ccf570283ac51adcdbcf0a
91f70f694b2d810f5d3bc88f3b90ee845f4d4577ca90bbd55b3ec53109113838
copied: 1, there already: 0, left out: 0
copied: 0, there already: 1, left out: 0
```

### Give a folder a new key

Bring it into a folder that is not there yet, which draws its own. With `--move`, each file leaves the first folder once its copy was read again from the second one, and found the same: the disk needs room for the largest file, and not for all of them.

```sh
join-folders --move server-b server-c
```

```text
copied: 2, there already: 0, left out: 0
```

A folder that an older program made may have no `xor.dat.copy`. Then one upload must prove the key, on both sides, or nothing is copied, and the program says what to do: with a key of which the disk has changed one bit, the good files would become noise.

Stop the programs that write there first. Once it says `left out: 0`, and not before, remove the old folder, where `xor.dat` and its copy are alone, and give its name to the new one. The links that [serve-videos](#play-a-masked-video-from-any-moment) gave still open.

### When there is something else in the folder

Somebody copied a photo in it by hand, and it has no mask. To take off a mask that it never had would make noise of it. So each file is looked at first: a photo, a PDF, an archive, a database or a text reads as it is when it is in plain, and once the mask is off when it is masked. The name of what [keep-uploads](#keep-the-files-that-strangers-send) wrote says it too, since it is the SHA-256 of what the customer sent.

| The program says | What it is | What to do |
| --- | --- | --- |
| `not masked, copy it yourself` | a file that reads as it is | copy it where it belongs, or give it to `keep-uploads` |
| `nobody can tell whether it is masked` | a very short file, or one that is encrypted, or in a form that it does not know | open it. If it does not open, it is masked: start again with `--masked` |
| `it reads with a mask and without one` | a note of a few letters | the same |
| `it is not what its name says` | an upload that the disk has damaged. All of them? The key of this folder is not the good one | [find the key](#find-a-key-that-is-lost). For one file alone, start again with `--masked`: the copy is as damaged as it is |
| `copied, and nothing proves that it was masked` | one that you vouched for with `--masked` | open the copy, then remove the first one |

Whatever it says one of these lines about stays in the first folder, with `--move` too, and the command fails, so that nobody removes this folder too soon. `--masked` never copies a file that reads as it is.

### In your project

**In one command:** [`cookbook add join-folders`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The second one reads the names of the uploads, SHA-256:

```sh
cargo add bitcoin2050-obfuscation bitcoin2050-primitives
```

**2. Copy [join.rs](join-folders/join.rs), [key.rs](shared/key.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** One mask comes off as the file is read, and the other goes on as it is written. `mask_of`, in the same file, has said before that there is one:

```rust
let mut plain = ObfuscatedReader::new(original, source_key);
io::copy(&mut plain, &mut ObfuscatedWriter::new(&mut file, target_key)).map_err(in_source)?;
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod join;
mod key;
mod new_file;

use std::path::Path;

use join::{Originals, join};
```

**3. Call it**, and look at what was left out:

```rust,ignore
let joined = join(Path::new("uploads-old"), Path::new("uploads"), Originals::Keep)?;
println!("{} copied, {} already there", joined.copied, joined.already_there);
for left_out in &joined.left_out {
    println!("{left_out}");
}
```

With `Originals::Remove`, each file goes from the first folder once its copy was read again, as with `--move`. `join_as_masked` takes the same words, and does what `--masked` does. Your files begin in a way of their own? Add it to `SHORT_STARTS`: they are then known, with their mask and without it. The whole program is in [main.rs](join-folders/main.rs).

### Good to know

- Without `--move`, the files of the first folder are only read. Remove them yourself, once you have looked at the second one.
- The folders inside go too. A link, or a file whose name is taken by another one, stays where it is, and is named.
- Two folders of `serve-videos` have a `links.secret` each. That of the second one stays, so the links that the first server gave no longer open: give new ones.
- Stopped half way, it goes on when you start it again. The half of a file that it was writing goes away first.

## Copy the block files as other programs read them

![A program that draws statistics from the files of a Bitcoin node reads them again, where it found noise.](readable-copy/cover.svg)

**The situation.** You have a program that reads the blocks of a Bitcoin node from its files, `blk00000.dat` and those that follow, to draw statistics. Since version 28, a new node masks these files, for the same antivirus, and your program finds noise. It is not yours to change, or not this month. This makes a copy that it can read.

![The masked block files of a node are copied without their mask, for programs that expect them so.](readable-copy/drawing.svg)

### Try it

```sh
readable-copy sample/blocks copy
```

```text
blk00000.dat: 124 blocks, 35886 bytes
```

With your own node, give its folder: `readable-copy ~/.bitcoin/blocks /mnt/copy`. It can be running: its files are only read. Run it again when you like: only what the node wrote since is copied. For every night, put the program where `cron` finds it:

```sh
sudo cp target/release/readable-copy /usr/local/bin/
```

Then add this line with `crontab -e`:

```text
0 4 * * * /usr/local/bin/readable-copy /home/me/.bitcoin/blocks /mnt/copy
```

### In your project

**In one command:** [`cookbook add readable-copy`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.** The second one knows what a block is:

```sh
cargo add bitcoin2050-obfuscation bitcoin2050-primitives
```

**2. Copy [readable.rs](readable-copy/readable.rs), [new_file.rs](../zstd/shared/new_file.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** An older node has no key, and nothing to take away:

```rust
/// A node older than 2024 has no key, and its files are readable as they are.
pub fn key_of(blocks: &Path) -> Result<ObfuscationKey, Box<dyn Error>> {
    Ok(read_key_file(&blocks.join("xor.dat"))?.unwrap_or(ObfuscationKey::NONE))
}
```

At the top of your `main.rs`:

```rust,ignore
mod held_file;
mod new_file;
mod readable;

use std::path::Path;

use readable::{block_files, copy_if_new, key_of};
```

**3. Call it** for each file of the node:

```rust,ignore
let (blocks, copies) = (Path::new("/home/ana/.bitcoin/blocks"), Path::new("readable"));
std::fs::create_dir_all(copies)?;
let key = key_of(blocks)?;
for file in block_files(blocks)? {
    let name = file.file_name().unwrap_or_default();
    if let Some(copied) = copy_if_new(&file, &copies.join(name), key)? {
        println!("{}: {} blocks, {} bytes", name.display(), copied.blocks, copied.bytes);
    }
}
```

`None` says that this file was copied already, and has nothing new. The whole program is in [main.rs](readable-copy/main.rs).

### Good to know

- The last file ends with room for the next blocks, zeros that were never masked. The copy stops before them.
- Each block is looked at on the way: its transactions must be those that its header names, and the header must have its work. One that the disk has damaged is left out, and the command fails, that night and the next ones: `/home/me/.bitcoin/blocks/blk00060.dat: damaged: 1512344 bytes from byte 16105 hold no block. In the copy: 98 others`. The header says nothing of the signatures: a change in one of them is not seen here. Nor is every change of a header on a network of tests, where the work is next to nothing.
- Nothing that is in the copy goes away. A file is made again when the new one has every block of the one before. The folder has the files of another node already? They stay, and the command fails: `/mnt/copy/blk00000.dat: this file has something else than the blocks of this node, and stays: give another folder`. You will read it too if the node downloaded the chain again: it does not write the blocks in the same order twice.
- It holds one block file in memory at a time, 130 MB, and the copy of before when it makes one again.
- The copy takes as much room as the blocks: more than 700 GB for the whole chain.
- You write the program that reads? No need for a copy: [`block-files`](../block-files/README.md) takes the mask off by itself, and gives the blocks in the order of the chain.

## Find a key that is lost

**The situation.** A cleaning script took `xor.dat` away with the old `.dat` files, and the backup never had it. The copy that the programs of this page keep beside it, `xor.dat.copy`, went too, or the folder is older than they are. There are 90,000 files of customers in the folder, and not one that opens. Every program stops there, rather than drawing another key.

**How it works.** The key has eight bytes, and it comes back every eight bytes. Whoever knows the first eight bytes of one file has it whole. All the pictures PNG begin in the same way, and so do many PDF, photos, archives and films. The name of an upload is its SHA-256, which says whether the key is the right one.

Remove the key of the folder of [the first recipe](#keep-the-files-that-strangers-send), and find it again with the file that the customer still has:

```sh
rm uploads/xor.dat uploads/xor.dat.copy
keep-uploads find-key uploads sample/coins.json
```

It says `uploads/xor.dat is back`. When there is one picture, one PDF or one archive in the folder, no customer is needed: `keep-uploads find-key uploads` finds it alone. When there are only texts, as here, it says that no file begins as those that it knows, and you give it one, as above. For the films, take one that a teacher still has, under the same name. A log needs nothing, since its first line is always the same:

```sh
serve-videos find-key videos film.mp4
shared-log find-key shop.log
```

The key was there after all? Each of the three says `nothing is lost`, and ends with 1, since it has put nothing back. The disk had changed it, and its copy is good? They say that too, and which file to copy.

In a program of yours, `key_between` in [key.rs](shared/key.rs) gives the key of any masked file, when you have it in plain:

```rust
/// The key of a masked file, when you have the same file in plain, or its start. `None` when it is another file, or has eight bytes at most.
pub fn key_between(masked: impl Read, plain: impl Read) -> io::Result<Option<ObfuscationKey>> {
```

**Anybody can do the same.** To erase files for good, erase the files, and not their key.
