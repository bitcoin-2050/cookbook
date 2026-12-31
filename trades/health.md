# Health and research

What a patient tells you stays closed for a whole life, and a result can still be shown to be true years later.

**A star**: one of its crates is under the GNU AGPL. A program that holds it goes to others [with its source](../README.md#license).

| You have | Play | You see | In thirty years |
| --- | --- | --- | --- |
| the reads of a sequencer, for the hospital that waits | [send-run](README.md#send-the-reads-of-a-sequencer-to-the-hospital-that-waits-for-them) | only what is missing comes again, and a block of another patient is refused | a genome is still private, and so is the call that carried it |
| morphine, two doctors, and a pharmacy without a network | [ward-orders](README.md#give-a-medicine-that-two-doctors-agreed-on-once-and-prove-it-in-twenty-years) | it is given once; 140 tablets for 14, one doctor alone, a second time: refused | what the pharmacy delivered can still be proved, by its own signature (SHRINCS, a draft: BIP 363) |
| a sensor on the heart of a patient, and their phone | [heart-patch](../small-devices/README.md#record-a-heart-for-a-week-and-lose-nothing) | an hour of heart, ten seconds missing and named, and a stranger who opens 0 of 395 packets | still closed, as long as the key stays yours |
| a small reader in the pocket of somebody with diabetes | [glucose-meter](../small-devices/README.md#keep-five-months-of-glucose-in-32-kb) | a year in a memory of 32 KB: the screen shows two weeks, the doctor reads five months | still closed, as long as the key stays yours |
| the scans of a patient, for another hospital | [send-file](../private-line/README.md#send-a-file-encrypted) | the file arrives whole and encrypted, and a stranger who calls gets nothing in | still closed |
| the records of a practice, on a rented disk | [backup-folder](../zstd/README.md#save-a-folder-every-night-on-a-disk-that-is-not-yours) | the key of home alone opens the backup, and one changed byte is refused | still closed |
| the list of who opened which record | [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites) | three lines, the first two signed; then somebody changes one, and it is named | still shows a change, and proves who signed |
| two treatments to compare, and patients to share between them | [trial-draw](README.md#draw-who-receives-which-treatment-and-prove-that-nobody-chose)[\*](../README.md#license) | each patient has an arm that nobody chose, and a line changed is named at the end | still shows that nobody chose |
| an order that two people out of three must sign | [release-gate](../script/README.md#let-two-people-out-of-three-decide)[\*](../README.md#license) | with one signature the answer is NO, with two it is yes | still proves who signed |
| the results of a trial, or the variants of a genome | [sealed-table](../snapshot/README.md#seal-a-table-of-your-own)[\*](../README.md#license) | the table opens with its seal, and two months apart you read which rows changed | still shows a change |
| a telescope, and three sites to tell within the minute | [night-alerts](README.md#tell-the-other-sites-at-once-and-prove-later-which-frame-showed-it) | the alert is heard, its frame is proved in the morning, and a changed frame is refused | the proof still holds |
| a delivery of the sequencer, to check | [folder-fingerprints](../primitives/README.md#know-which-files-of-a-folder-changed) | a file that changed is named, and so is one that was added | still shows a change |

Also: [many-files-in-one](../zstd/README.md#put-thousands-of-files-in-one), [hour-of-a-log](../zstd/README.md#find-an-hour-in-the-log-of-a-year), [safe-backup](../together/README.md#keep-a-backup-for-thirty-years), [file-in-a-batch](../primitives/README.md#prove-that-a-file-was-in-a-batch), [compare-tables](../swiftsync/README.md#compare-two-copies-of-a-table)[\*](../README.md#license), [compress-files](../zstd/README.md#make-files-smaller-and-open-them-again).

## Play it, test it, take it

Once, with [Rust](https://rustup.rs) 1.89 or later:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder, with the name of any example:

```sh
cookbook play send-run
cookbook test send-run
cookbook take send-run
```

`play` shows it at work, in a folder that goes away. `test` plays its tests, those of what it refuses too. `take` makes a project of it, for you to change. Each builds what it needs the first time, a minute or two. On Windows, type them in Git Bash, that Git installs.

**In thirty years** says what is left the day when a large quantum computer is there: [what each rests on](../README.md#will-it-hold-against-a-quantum-computer). Where it is empty, nothing is closed or signed.

[The other trades](../README.md#what-do-you-do), or [every program](all.md), by what you have or by a word.
