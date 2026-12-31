# Planes, trains, ships and cars

A vehicle is far away, its line is cut, and what it recorded has to be whole when it comes back.

**A star**: one of its crates is under the GNU AGPL. A program that holds it goes to others [with its source](../README.md#license).

| You have | Play | You see | In thirty years |
| --- | --- | --- | --- |
| the recordings of forty aircraft, and an inquiry | [flight-vault](README.md#give-an-inquiry-ten-minutes-of-a-flight-twelve-years-later) | ten minutes of a flight leave with their proof; a number changed is named | ten minutes still prove which flight they are of, and that no number in them has changed |
| a ship, days without a network, and a port | [ship-to-port](README.md#give-the-port-what-the-ship-lived) | two computers burn, the line is cut, and every watch comes; a changed night is refused | a watch still proves that this ship signed it, and that no line of it has changed |
| a train that passed a signal at danger, and three inquiries | [train-recorder](README.md#keep-what-happened-on-a-train-for-three-parties-that-do-not-trust-one-another) | the four events around 14:32, then a day changed or taken away is named | a page still proves which train wrote it, and a change still shows |
| a truck, four probes, and a client at the dock | [cold-chain](README.md#know-who-is-right-when-a-pallet-is-refused) | which probe was too warm and for how long, and a journey signed again is refused | a page still proves which truck signed it, and an hour that was changed or taken away still shows |
| the calibration of a brake, and one stolen laptop | [calibration-gate](README.md#let-a-calibration-leave-only-when-two-engineers-have-signed-it) | two engineers of three release it; an old one, or one engineer alone, is refused | a controller still refuses what the engineers did not sign |
| a machine that must say what happened before it broke | [flight-recorder](../small-devices/README.md#keep-the-last-minutes-before-a-crash) | the power is cut in the middle of a write, and the log is read up to its last lines | still closed, as long as the key stays yours |
| a ship, and a satellite that bills each message | [ship-report](../small-devices/README.md#report-from-the-sea-and-pay-for-three-times-fewer-messages) | a week at sea in 21 messages in place of 60, none missing | still closed, as long as the key stays yours |
| four hundred buses to bring home each night, over a poor Wi-Fi | [night-sync](README.md#bring-the-day-of-each-bus-home-and-send-it-out-with-the-blocked-cards-of-tomorrow) | each validation is kept once, the bus leaves with its list, and a stranger gets nothing | what a bus and the depot said tonight is still closed |
| tickets, and several gates | [ticket-doors](../utxo-store/README.md#let-each-ticket-in-once-at-any-door)[\*](../README.md#license) | a ticket is welcome once, and its copy is stopped at the other gate | still closed |
| a machine on board, to update in the night | [device-update](../shrincs/README.md#update-a-device) | version 2 is installed, and version 1, sent again, is refused | still installs what you signed, and nothing else |
| sensors on a truck, with a network one hour a day | [weather-stations](../together/README.md#measure-where-the-network-comes-and-goes) | the station measures while the office is closed, and all of it arrives once it opens | still closed, on the line |
| the papers of a ship, that must survive a fire | [spread-file](../partial-archives/README.md#keep-a-file-when-a-disk-dies) | one place out of three is lost, then two out of five, and the file comes back | still closed |

Also: [sell-seats](../utxo-store/README.md#sell-the-seats-when-everybody-comes-at-once)[\*](../README.md#license), [order-tasks](../mempool-cluster/README.md#know-which-task-to-do-first), [firmware-update](../small-devices/README.md#update-a-device-by-radio-with-what-changed), [safe-key](../shrincs/README.md#change-a-key-that-was-stolen), [remote-switch](../together/README.md#open-a-door-from-afar), [smart-meter](../small-devices/README.md#read-an-electricity-meter-over-a-line-that-is-cut), [offline-pack](../mempool-cluster/README.md#choose-what-to-carry-offline), [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites), [drone-telemetry](../small-devices/README.md#fly-more-drones-on-one-radio).

## Play it, test it, take it

Once, with [Rust](https://rustup.rs) 1.89 or later:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder, with the name of any example:

```sh
cookbook play flight-vault
cookbook test flight-vault
cookbook take flight-vault
```

`play` shows it at work, in a folder that goes away. `test` plays its tests, those of what it refuses too. `take` makes a project of it, for you to change. Each builds what it needs the first time, a minute or two. On Windows, type them in Git Bash, that Git installs.

**In thirty years** says what is left the day when a large quantum computer is there: [what each rests on](../README.md#will-it-hold-against-a-quantum-computer). Where it is empty, nothing is closed or signed.

[The other trades](../README.md#what-do-you-do), or [every program](all.md), by what you have or by a word.
