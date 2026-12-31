# Energy, water and factories

A meter, a pump or a controller obeys you alone, and its measures can be trusted.

**A star**: one of its crates is under the GNU AGPL. A program that holds it goes to others [with its source](../README.md#license).

| You have | Play | You see | In thirty years |
| --- | --- | --- | --- |
| forty posts, ten thousand meters, an index every quarter of an hour | [meter-readings](README.md#keep-the-index-of-ten-thousand-meters-each-once-and-close-the-day)[\*](../README.md#license) | each index is kept once, the day is closed, and 900 Wh taken off are named | what the posts said is still closed |
| a bill of electricity that a customer does not believe | [bill-to-check](README.md#send-a-bill-of-electricity-that-nobody-has-to-believe) | the customer checks it alone; 200 kWh too many, or a dearer price, are refused | still proves what the meter counted |
| the settings of a controller, that two engineers must release | [calibration-gate](README.md#let-a-calibration-leave-only-when-two-engineers-have-signed-it) | two engineers of three release it; an old one, or one engineer alone, is refused | a controller still refuses what the engineers did not sign |
| controllers in plants that you do not see | [watch-a-fleet](README.md#find-the-machine-that-somebody-changed-this-night-among-two-hundred) | one line for each: sound, not sound and why, old, or silent | the list of a release and the journal of the watch still prove who signed them |
| meters to read, over a line that is cut | [smart-meter](../small-devices/README.md#read-an-electricity-meter-over-a-line-that-is-cut) | a month of a house in 2.3 KB, and a neighbour refused each time | still closed, as long as the key stays yours |
| readings that the law keeps for twenty years | [sealed-readings](README.md#seal-each-day-of-readings-and-let-an-inspector-check-them-in-twenty-years)[\*](../README.md#license) | two days are sealed and signed; then one digit is changed, and its day is named | still shows a change, and proves which key signed |
| meters that a contractor has set, and an inspector | [lot-inspection](README.md#draw-which-meters-to-inspect-without-warning-whoever-set-them)[\*](../README.md#license) | 36 meters are drawn out of 208, and a bad one left out of the results is named | still shows that nobody chose the meters |
| parts at the end of a line, and a customer who doubts | [test-bench](README.md#keep-what-each-part-measured-on-the-bench-with-every-try) | the register says that a valve was good at its third try, and with which limits | still shows which bench signed, and a changed measure |
| three thousand sensors to update by radio | [firmware-update](../small-devices/README.md#update-a-device-by-radio-with-what-changed) | the power goes twice in the middle, and the device starts on the new version | still proves who signed |
| a pump or a valve to command from afar | [remote-switch](../together/README.md#open-a-door-from-afar) | an order is obeyed once; recorded and given again, it is refused | still closed |
| the limits that a control room watches | [user-rules](../script/README.md#run-the-rules-that-your-users-write)[\*](../README.md#license) | a rule of one line picks 3 lines out of 20,000, and a wrong one is refused before it runs | |
| the measures of many machines, and screens that show them | [sensor-hub](../zmtp/README.md#bring-the-measures-of-many-sensors-to-your-screens) | the screen follows the door, and nobody can say "closed" in its place | still closed, as long as the key of the sensor stays yours |

Also: [device-update](../shrincs/README.md#update-a-device), [sensor-readings](../compact-encoding/README.md#keep-years-of-sensor-readings), [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites), [weather-stations](../together/README.md#measure-where-the-network-comes-and-goes), [flight-recorder](../small-devices/README.md#keep-the-last-minutes-before-a-crash), [device-keys](../small-devices/README.md#give-each-device-its-key-and-take-it-back), [spread-file](../partial-archives/README.md#keep-a-file-when-a-disk-dies), [release-gate](../script/README.md#let-two-people-out-of-three-decide)[\*](../README.md#license), [safe-key](../shrincs/README.md#change-a-key-that-was-stolen), [signed-readings](../p521-schnorr/README.md#sign-what-a-fleet-of-sensors-measures).

## Play it, test it, take it

Once, with [Rust](https://rustup.rs) 1.89 or later:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder, with the name of any example:

```sh
cookbook play meter-readings
cookbook test meter-readings
cookbook take meter-readings
```

`play` shows it at work, in a folder that goes away. `test` plays its tests, those of what it refuses too. `take` makes a project of it, for you to change. Each builds what it needs the first time, a minute or two. On Windows, type them in Git Bash, that Git installs.

**In thirty years** says what is left the day when a large quantum computer is there: [what each rests on](../README.md#will-it-hold-against-a-quantum-computer). Where it is empty, nothing is closed or signed.

[The other trades](../README.md#what-do-you-do), or [every program](all.md), by what you have or by a word.
