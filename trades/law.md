# Law, notaries and elections

Years later, anybody can check that a paper has not changed, and who signed it.

**A star**: one of its crates is under the GNU AGPL. A program that holds it goes to others [with its source](../README.md#license).

| You have | Play | You see | In thirty years |
| --- | --- | --- | --- |
| an exhibit, four people and two years | [custody-log](README.md#say-who-had-an-exhibit-two-years-later) | who had it, that its content is the same, and each act that was changed is named | still shows a change, and still proves who signed |
| the deeds that an office receives, for a hundred years | [deeds-register](README.md#keep-a-register-of-deeds-that-a-judge-can-check-in-a-hundred-years) | a will is proved without the office; one word changed, or an act added, is refused | a copy still proves the act, the page and the office |
| the counts of every polling station | [election-results](README.md#publish-the-results-of-an-election-that-anybody-counts-again) | anybody counts again, and a station that speaks for another is refused | still counts the same, and still shows who signed |
| the photos of a building site, or of a scene | [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed) | a photo that was replaced is named, with the hour when the true one was added | still shows a change |
| the papers of a house, on a USB key | [signed-folder](../shrincs/README.md#sign-a-whole-folder) | one signature for the folder; a plan is changed, a deed removed, and both are named | still shows a change, and proves who signed |
| one paper to prove, among others that you keep to yourself | [file-in-a-batch](../primitives/README.md#prove-that-a-file-was-in-a-batch) | one file is shown to be in the batch, and the others stay with you | still shows a change |
| the register of what enters and leaves a room | [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites) | three lines, the first two signed; then somebody changes one, and it is named | still shows a change, and proves who signed |
| the files of a trial, to keep for thirty years | [safe-backup](../together/README.md#keep-a-backup-for-thirty-years) | the copy says who signed it and when, and an older one in its place is seen | still proves who signed, and a locked one is still closed |
| the evidence of a case, that two people out of three let out | [release-gate](../script/README.md#let-two-people-out-of-three-decide)[\*](../README.md#license) | with one signature the answer is NO, with two it is yes | still proves who signed |
| one contract, and two people in two towns | [sign-together](../p521-schnorr/README.md#sign-one-contract-both-of-you) | Ana and Ben sign as one, and Ben is told when his copy has another price | not made for that: take [release-gate](../script/README.md#let-two-people-out-of-three-decide) instead |
| a draw, and people who doubt it | [public-draw](../consensus/README.md#draw-winners-that-nobody-can-choose)[\*](../README.md#license) | a draw is announced, and whoever draws it at home finds the same three names | still shows a change |
| a letter that must be known as yours | [sign-messages](../p521-schnorr/README.md#sign-a-message-and-verify-it) | a letter is signed and checked; with one digit changed, it is refused | not made for that: take [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) instead |

Also: [sealed-table](../snapshot/README.md#seal-a-table-of-your-own)[\*](../README.md#license), [two-of-three](../p521-schnorr/README.md#let-two-out-of-three-people-sign), [make-key-together](../p521-schnorr/README.md#make-a-key-that-nobody-ever-has), [folder-fingerprints](../primitives/README.md#know-which-files-of-a-folder-changed), [sell-a-file](../p521-schnorr/README.md#sell-a-file-to-a-stranger), [find-duplicates](../primitives/README.md#find-the-photos-that-you-have-twice).

## Play it, test it, take it

Once, with [Rust](https://rustup.rs) 1.89 or later:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder, with the name of any example:

```sh
cookbook play custody-log
cookbook test custody-log
cookbook take custody-log
```

`play` shows it at work, in a folder that goes away. `test` plays its tests, those of what it refuses too. `take` makes a project of it, for you to change. Each builds what it needs the first time, a minute or two. On Windows, type them in Git Bash, that Git installs.

**In thirty years** says what is left the day when a large quantum computer is there: [what each rests on](../README.md#will-it-hold-against-a-quantum-computer). Where it is empty, nothing is closed or signed.

[The other trades](../README.md#what-do-you-do), or [every program](all.md), by what you have or by a word.
