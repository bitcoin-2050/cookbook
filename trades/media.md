# Media and games

Large files travel whole, and those who paid see them.

**A star**: one of its crates is under the GNU AGPL. A program that holds it goes to others [with its source](../README.md#license).

| You have | Play | You see | In thirty years |
| --- | --- | --- | --- |
| a sword for gold, and a server that falls in the middle | [trade-items](README.md#let-two-players-exchange-a-sword-for-gold-and-never-make-two-swords)[\*](../README.md#license) | never two swords; and the exchanges of a cheat are taken back, the last one first | nothing here waits that long, and nothing is secret |
| a day of rushes, for another studio | [rushes-shuttle](README.md#carry-a-day-of-rushes-to-another-studio-and-know-that-it-arrived)[\*](../README.md#license) | both studios read the same line, and a clip damaged on the way is named | the fingerprint of each clip, a SHA-256, still shows a change |
| films to show to those that you choose | [serve-videos](../obfuscation/README.md#play-a-masked-video-from-any-moment) | without its seal, or with another hour, a link opens nothing | not made for that |
| a photograph, and a newspaper that you do not know | [sell-a-file](../p521-schnorr/README.md#sell-a-file-to-a-stranger) | cashing the payment is what opens the file, and a stranger who promises gets nothing | not made for that |
| forty films to convert, and several computers | [share-work](../zmtp/README.md#share-a-night-of-work-between-your-computers) | five photos are shared out, and somebody on the line takes none | still closed, as long as the key file stays yours |
| photos that are there two or three times | [find-duplicates](../primitives/README.md#find-the-photos-that-you-have-twice) | two names, one picture, and the room to get back | |
| old films that volunteers keep together | [rescue-parts](../partial-archives/README.md#save-the-part-that-nobody-keeps) | the part that one person keeps is named, and two people are asked to copy it | |
| a guide of 225 MB, and a phone with 80 free | [offline-pack](../mempool-cluster/README.md#choose-what-to-carry-offline) | the best choice for the room that there is, with what each part needs | |
| a game where all see all move | [game-server](../zmtp/README.md#show-every-player-where-the-others-are) | Ada makes four steps and not one more, though her messages were sent again | still closed, as long as the key file stays yours |
| a game to update, on 20,000 computers | [send-update](../zstd/README.md#send-only-what-changed) | 6 KB for a program of 800, and a false update or an old one is refused | still proves who signed |
| players who come back, or not | [who-came](../swiftsync/README.md#keep-who-came-each-day)[\*](../README.md#license) | how many of those of the first day were back on the third | |
| a map, or the pictures of a game, by thousands | [many-files-in-one](../zstd/README.md#put-thousands-of-files-in-one) | fifteen files in one, and one of them taken out alone | |

Also: [few-at-a-time](../ipc/README.md#run-three-of-them-at-a-time-and-no-more), [live-page](../zmtp/README.md#show-it-in-a-web-page-as-it-happens), [license-keys](../shrincs/README.md#make-license-keys), [ticket-doors](../utxo-store/README.md#let-each-ticket-in-once-at-any-door)[\*](../README.md#license), [spread-file](../partial-archives/README.md#keep-a-file-when-a-disk-dies), [safe-backup](../together/README.md#keep-a-backup-for-thirty-years).

## Play it, test it, take it

Once, with [Rust](https://rustup.rs) 1.89 or later:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder, with the name of any example:

```sh
cookbook play trade-items
cookbook test trade-items
cookbook take trade-items
```

`play` shows it at work, in a folder that goes away. `test` plays its tests, those of what it refuses too. `take` makes a project of it, for you to change. Each builds what it needs the first time, a minute or two. On Windows, type them in Git Bash, that Git installs.

**In thirty years** says what is left the day when a large quantum computer is there: [what each rests on](../README.md#will-it-hold-against-a-quantum-computer). Where it is empty, nothing is closed or signed.

[The other trades](../README.md#what-do-you-do), or [every program](all.md), by what you have or by a word.
