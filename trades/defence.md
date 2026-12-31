# Space, defence and rescue

Somebody listens, sends your words again, or holds a device of yours: here is what they get.

**A star**: one of its crates is under the GNU AGPL. A program that holds it goes to others [with its source](../README.md#license).

| You have | Play | You see | In thirty years |
| --- | --- | --- | --- |
| a satellite, and somebody who has an antenna too | [satellite-orders](README.md#give-an-order-to-a-device-that-nobody-will-touch-again) | an order is obeyed once; sent again, changed, late or signed by one alone: refused | the device still refuses what two operators did not sign |
| seized equipment that goes from one team to another | [custody-log](README.md#say-who-had-an-exhibit-two-years-later) | who had it, that its content is the same, and each act that was changed is named | still shows a change, and still proves who signed |
| a dossier that six towns keep, and that none may read | [sealed-posts](README.md#keep-a-dossier-in-six-towns-and-lose-two) | two posts burn and it comes back; a post that lies or gives an old piece is named | the dossier is still closed |
| a team in the mountains, and a radio mesh | [rescue-messages](../small-devices/README.md#send-the-reports-of-a-rescue-team) | a long report in one message in place of three, and a false "everyone home" never shown | still closed, as long as the key stays yours |
| a small satellite, and nine minutes above its station | [satellite-pass](README.md#send-down-the-most-useful-first-while-the-satellite-is-in-sight) | the alarms come first, what was lost comes again, and whoever listens reads nothing | still closed, unless the key is found |
| a drone, and somebody who wants to take it | [drone-telemetry](../small-devices/README.md#fly-more-drones-on-one-radio) | eight drones where three filled the radio, and a stranger whose orders are refused | still closed, as long as nobody finds the key of the drone |
| two programs of yours, on two sites | [private-line](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else) | somebody listens, changes a bit, says it all again, stands in the middle: nothing passes | still closed |
| a device that was stolen, among twelve | [device-keys](../small-devices/README.md#give-each-device-its-key-and-take-it-back) | the thief is refused, and the new device that has the same name is heard | still good |
| a call of your own, to attack | [attack-a-call](../private-line/README.md#attack-your-own-call) | the attacker has every byte, reads none, and gives the call again for nothing | |
| a key too important for one person | [two-of-three](../p521-schnorr/README.md#let-two-out-of-three-people-sign) | any two of the three sign, and one alone does nothing, even with a share twice | not made for that: take [release-gate](../script/README.md#let-two-people-out-of-three-decide) instead |
| a file that must survive the loss of a site | [spread-file](../partial-archives/README.md#keep-a-file-when-a-disk-dies) | one place out of three is lost, then two out of five, and the file comes back | still closed |

Also: [make-key-together](../p521-schnorr/README.md#make-a-key-that-nobody-ever-has), [firmware-update](../small-devices/README.md#update-a-device-by-radio-with-what-changed), [flight-recorder](../small-devices/README.md#keep-the-last-minutes-before-a-crash), [ship-report](../small-devices/README.md#report-from-the-sea-and-pay-for-three-times-fewer-messages), [carry-news](../zmtp/README.md#listen-from-another-machine), [sign-files](../shrincs/README.md#sign-the-files-that-you-publish), [release-gate](../script/README.md#let-two-people-out-of-three-decide)[\*](../README.md#license), [private-chat](../private-line/README.md#talk-in-private).

## Play it, test it, take it

Once, with [Rust](https://rustup.rs) 1.89 or later:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder, with the name of any example:

```sh
cookbook play satellite-orders
cookbook test satellite-orders
cookbook take satellite-orders
```

`play` shows it at work, in a folder that goes away. `test` plays its tests, those of what it refuses too. `take` makes a project of it, for you to change. Each builds what it needs the first time, a minute or two. On Windows, type them in Git Bash, that Git installs.

**In thirty years** says what is left the day when a large quantum computer is there: [what each rests on](../README.md#will-it-hold-against-a-quantum-computer). Where it is empty, nothing is closed or signed.

[The other trades](../README.md#what-do-you-do), or [every program](all.md), by what you have or by a word.
