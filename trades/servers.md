# Servers, telecoms and security

The disk fills, the line is watched and strangers send files: a small program for each.

**A star**: one of its crates is under the GNU AGPL. A program that holds it goes to others [with its source](../README.md#license).

| You have | Play | You see | In thirty years |
| --- | --- | --- | --- |
| three hundred antennas, and a storm | [site-alarms](README.md#know-which-antenna-fell-first-when-the-line-fell-too) | the alarms in their true order, though the clocks are wrong; a held order is refused | what a site and the centre said is still closed |
| two hundred machines, and one that was changed this night | [watch-a-fleet](README.md#find-the-machine-that-somebody-changed-this-night-among-two-hundred) | one line for each: sound, not sound and why, old, or silent | the list of a release and the journal of the watch still prove who signed them |
| logs on ten machines, and nowhere to read them all | [collect-logs](../zmtp/README.md#bring-every-log-to-one-place) | the line is cut again and again, and the collector has each line once, in order | still closed, on the line, as long as the key file stays yours |
| an hour to find in the log of a year | [hour-of-a-log](../zstd/README.md#find-an-hour-in-the-log-of-a-year) | three lines out of 20,000, without opening the rest | |
| old logs that fill the disk | [pack-old-logs](../zstd/README.md#pack-the-old-logs-every-night) | 928 KB of log become 167, and the log goes once its copy is read back | |
| call records, for a partner every day | [send-file](../private-line/README.md#send-a-file-encrypted) | the file arrives whole and encrypted, and a stranger who calls gets nothing in | still closed |
| a login with a password alone | [login-codes](../primitives/README.md#ask-for-the-six-digits-of-a-phone) | a code opens once, and somebody who guesses is stopped after five | not made for that, a code is good for thirty seconds |
| an API, or a link that must end in an hour | [api-tokens](../p521-schnorr/README.md#give-the-tokens-of-an-api) | a token is checked without a database, and all those of a user are taken back | not made for that, and a token need not be: it ends in an hour |
| a form that robots fill | [form-guard](../consensus/README.md#keep-robots-away-from-a-form)[\*](../README.md#license) | the sender works for a moment, then the message is taken | |
| compressed files that strangers send | [receive-uploads](../zstd/README.md#take-files-from-strangers) | a report is taken, and 9 KB that would open to 300 MB are stopped | |
| files that others download | [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) | a good signature, then a file that was changed, and it is refused | still proves who signed |
| a web server to write, for pages or for an API | [serve-pages](../zstd/README.md#answer-with-smaller-pages-from-your-own-server) | the same page in 928 KB, then in 146 for a browser that opens zstd | |

Also: [pack-site](../zstd/README.md#send-a-smaller-site-from-the-server-that-you-have), [zstd-proxy](../zstd/README.md#compress-what-your-php-python-or-node-server-says), [search-logs](../zstd/README.md#find-a-word-in-compressed-logs), [compressed-log](../zstd/README.md#compress-a-log-while-it-is-written), [keep-logs](../partial-archives/README.md#keep-each-old-log-on-two-servers-instead-of-four), [shared-log](../obfuscation/README.md#write-a-log-that-no-antivirus-removes), [send-update](../zstd/README.md#send-only-what-changed), [carry-news](../zmtp/README.md#listen-from-another-machine), [message-server](../compact-encoding/README.md#make-two-programs-talk), [few-at-a-time](../ipc/README.md#run-three-of-them-at-a-time-and-no-more), [license-keys](../shrincs/README.md#make-license-keys), [attack-a-call](../private-line/README.md#attack-your-own-call), [backup-folder](../zstd/README.md#save-a-folder-every-night-on-a-disk-that-is-not-yours).

## Play it, test it, take it

Once, with [Rust](https://rustup.rs) 1.89 or later:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder, with the name of any example:

```sh
cookbook play site-alarms
cookbook test site-alarms
cookbook take site-alarms
```

`play` shows it at work, in a folder that goes away. `test` plays its tests, those of what it refuses too. `take` makes a project of it, for you to change. Each builds what it needs the first time, a minute or two. On Windows, type them in Git Bash, that Git installs.

**In thirty years** says what is left the day when a large quantum computer is there: [what each rests on](../README.md#will-it-hold-against-a-quantum-computer). Where it is empty, nothing is closed or signed.

[The other trades](../README.md#what-do-you-do), or [every program](all.md), by what you have or by a word.
