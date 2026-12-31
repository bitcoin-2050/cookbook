# Banks and shops

A payment counts once, a stock falls right, and a line that is cut changes nothing.

**A star**: one of its crates is under the GNU AGPL. A program that holds it goes to others [with its source](../README.md#license).

| You have | Play | You see | In thirty years |
| --- | --- | --- | --- |
| tills, gift cards and points, and a day to close | [till-closing](README.md#count-each-ticket-once-and-sign-the-evening)[\*](../README.md#license) | a ticket sent again counts once, and a total that the manager lowers is named | a closing still shows a change, and proves who signed it |
| three branches, one balance, and a line that is cut | [branch-ledger](README.md#keep-one-balance-for-three-branches-whatever-the-line-does)[\*](../README.md#license) | 250 euros leave once, though asked twice, and the sum of all accounts never moves | what the branches said is still closed |
| gift cards, and two tills | [gift-cards](../utxo-store/README.md#sell-gift-cards-that-never-pay-twice)[\*](../README.md#license) | a card of 50.00 pays 30.00, and is refused the second time | still closed, for a code of 160 random bits, as the program draws them |
| one stock, sold by a shop and by a web site | [stock-service](../zmtp/README.md#sell-from-two-places-without-selling-twice) | the same order, asked twice, leaves once, and 20 lamps are refused when 8 are left | still closed, as long as the key file stays yours |
| messages of a payment service | [signed-webhooks](../primitives/README.md#take-messages-only-from-who-knows-the-secret) | order 41 is taken once; sent again, changed or kept from yesterday, it is refused | not made for that, a message is good for five minutes |
| a payment that is announced twice | [seen-before](../utxo-store/README.md#drop-what-was-seen-already)[\*](../README.md#license) | the event of Monday, sent again on Tuesday, goes through once | still closed, with [a secret](../utxo-store/README.md#hide-which-numbers-you-have-seen) of 256 bits |
| the prices of a market, for those who pay | [live-prices](../zstd/README.md#send-messages-as-they-come-to-those-that-you-chose) | ten thousand trades arrive, and somebody who listens reads nothing | still closed |
| a list of prices that every shop must have | [price-table](../zmtp/README.md#keep-the-same-prices-in-every-shop) | the shop follows the office, and a price changed on the way never arrives | still closed, as long as the key file stays yours |
| points that end after a year | [loyalty-points](../utxo-store/README.md#count-loyalty-points-and-take-a-day-back)[\*](../README.md#license) | two days are closed, and the second one is taken back | |
| two copies of a table of orders, to reconcile | [compare-tables](../swiftsync/README.md#compare-two-copies-of-a-table)[\*](../README.md#license) | the row that differs and the one that is missing, without sorting | still shows a change, between two tables that you compare then |
| ten years of statements, that the law keeps | [account-statements](README.md#keep-ten-years-of-statements-and-give-any-month-back-at-once) | a year in 2 KB in place of 27, one month at once, and a changed amount refused | still opens, and still gives the same letters |
| a new bank account, to tell your customers | [sign-messages](../p521-schnorr/README.md#sign-a-message-and-verify-it) | a letter is signed and checked; with one digit changed, it is refused | not made for that: take [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) instead |

Also: [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites), [check-stock](../swiftsync/README.md#check-the-yearly-count-of-a-shop)[\*](../README.md#license), [load-parts](../utxo-store/README.md#load-millions-of-things-from-a-csv-file)[\*](../README.md#license), [shared-ids](../compact-encoding/README.md#find-who-is-in-two-lists), [private-line](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else), [export-table](../zstd/README.md#write-a-table-of-millions-of-rows), [sell-seats](../utxo-store/README.md#sell-the-seats-when-everybody-comes-at-once)[\*](../README.md#license), [invitations](../utxo-store/README.md#send-invitations-that-work-once-and-end)[\*](../README.md#license), [job-queue](../block-template/README.md#give-each-worker-the-best-job)[\*](../README.md#license), [small-messages](../zstd/README.md#shrink-messages-of-a-few-hundred-bytes), [sell-a-file](../p521-schnorr/README.md#sell-a-file-to-a-stranger), [change-dictionary](../zstd/README.md#change-the-dictionary-keep-the-old-records).

## Play it, test it, take it

Once, with [Rust](https://rustup.rs) 1.89 or later:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder, with the name of any example:

```sh
cookbook play till-closing
cookbook test till-closing
cookbook take till-closing
```

`play` shows it at work, in a folder that goes away. `test` plays its tests, those of what it refuses too. `take` makes a project of it, for you to change. Each builds what it needs the first time, a minute or two. On Windows, type them in Git Bash, that Git installs.

**In thirty years** says what is left the day when a large quantum computer is there: [what each rests on](../README.md#will-it-hold-against-a-quantum-computer). Where it is empty, nothing is closed or signed.

[The other trades](../README.md#what-do-you-do), or [every program](all.md), by what you have or by a word.
