# Farms, food and nature

The station stands in a field on two batteries, and not one measure is lost.

| You have | Play | You see | In thirty years |
| --- | --- | --- | --- |
| a truck of frozen fish, and a pallet that is refused | [cold-chain](README.md#know-who-is-right-when-a-pallet-is-refused) | which probe was too warm and for how long, and a journey signed again is refused | a page still proves which truck signed it, and an hour that was changed or taken away still shows |
| a station in an orchard, and one message an hour | [field-station](../small-devices/README.md#send-an-hour-of-readings-in-one-lora-message) | 1,440 readings in 28 radio messages, none missing, and a stranger refused each time | still closed, as long as the key stays yours |
| a wild animal to follow for months | [gps-collar](../small-devices/README.md#follow-a-wild-animal-and-answer-to-the-rangers-alone) | two short meetings bring back three weeks of positions, and the poacher gets silence | still closed, as long as nobody finds the key of the collar |
| a greenhouse, and a gardener with a phone | [sensor-hub](../zmtp/README.md#bring-the-measures-of-many-sensors-to-your-screens) | the screen follows the door, and nobody can say "closed" in its place | still closed, as long as the key of the sensor stays yours |
| cold rooms, and an inspector who asks for three years | [sensor-readings](../compact-encoding/README.md#keep-years-of-sensor-readings) | a week of five thermometers in 28 KB, in place of 1.2 MB | the readings are there, and prove nothing by themselves |
| a weather station where the network comes and goes | [weather-stations](../together/README.md#measure-where-the-network-comes-and-goes) | the station measures while the office is closed, and all of it arrives once it opens | still closed, on the line |
| a pump at the end of a field | [remote-switch](../together/README.md#open-a-door-from-afar) | an order is obeyed once; recorded and given again, it is refused | still closed |
| the height of a river, that everybody must be able to check | [signed-readings](../p521-schnorr/README.md#sign-what-a-fleet-of-sensors-measures) | 20,000 readings, all good; then one is changed, three are taken out, and each is named | not made for that |

Also: [smart-meter](../small-devices/README.md#read-an-electricity-meter-over-a-line-that-is-cut), [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed), [glucose-meter](../small-devices/README.md#keep-five-months-of-glucose-in-32-kb), [firmware-update](../small-devices/README.md#update-a-device-by-radio-with-what-changed).

## Play it, test it, take it

Once, with [Rust](https://rustup.rs) 1.89 or later:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder, with the name of any example:

```sh
cookbook play cold-chain
cookbook test cold-chain
cookbook take cold-chain
```

`play` shows it at work, in a folder that goes away. `test` plays its tests, those of what it refuses too. `take` makes a project of it, for you to change. Each builds what it needs the first time, a minute or two. On Windows, type them in Git Bash, that Git installs.

**In thirty years** says what is left the day when a large quantum computer is there: [what each rests on](../README.md#will-it-hold-against-a-quantum-computer). Where it is empty, nothing is closed or signed.

[The other trades](../README.md#what-do-you-do), or [every program](all.md), by what you have or by a word.
