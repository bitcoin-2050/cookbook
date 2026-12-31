# Changelog

Versions follow [semantic versioning](https://semver.org).

## 1.0.0

First version: 201 programs in Rust that do one useful thing each, with their page, their tests and the files to try them on.

### The command `cookbook`

- Play a program in a folder that goes away: `cookbook play`. Play its tests: `cookbook test`.
- Make a project of a program, that builds as it is: `cookbook take`.
- Put a program in a project of yours, with its crates: `cookbook add`.
- Make the firmware of a device for its board: `cookbook take <program> --board <board>`.
- Find a program by what you want to do: `cookbook find`. See them all: `cookbook list`. Read a page: `cookbook show`.
- See what each trade does with them: `cookbook trades` and `cookbook trade`.

### With block-codec

- `block-archive`: make a folder of blocks smaller, and give them back.
- `blocks-in-memory`: hold more blocks in the same memory.
- `one-file`: keep all your blocks in one file.
- `send-blocks`: copy blocks to another computer.

### With block-files

- `fees-by-day`: make a table of every day, with its fees.
- `find-transaction`: find the block of a transaction.
- `follow-node`: know each new block, without asking the node.
- `list-chain`: list every block, with its height.
- `rescue-blocks`: save the blocks of a damaged disk.
- `save-block`: take one block out.
- `sealed-files`: show that your files have not changed.
- `search-chain`: find a text in the whole chain.

### With block-template

- `chain-simulator`: mine a chain in memory, without a node.
- `job-queue`: give each worker the best job.
- `mine-by-hand`: mine a block by hand.
- `mine-next-block`: mine the next block of a node, on regtest.
- `pool-payouts`: pay a hundred miners in one block.
- `private-chain`: test your application on a Bitcoin of your own.

### With compact-encoding

- `message-server`: make two programs talk.
- `payments-file`: keep the payments of blocks in a file.
- `plugin-needs`: see what a plugin asks for, before you run it.
- `search-files`: search a folder of texts.
- `sensor-readings`: keep years of sensor readings.
- `shared-ids`: find who is in two lists.

### With consensus

- `check-headers`: check a chain of headers, and choose between several.
- `dated-payment`: know when a dated payment can leave.
- `follow-branches`: follow the right branch when sources disagree.
- `form-guard`: keep robots away from a form.
- `miners-leave`: see what happens when miners leave.
- `next-halving`: show the next halving.
- `public-draw`: draw winners that nobody can choose.
- `was-i-paid`: know that you were paid, without a node.

### With ipc

- `ask-table`: read a large file once, for all your scripts.
- `few-at-a-time`: run many tasks, three of them at a time and no more.
- `follow-work`: know at once when there is a better block to mine.
- `node-command`: give any command to a node.
- `node-health`: know that your node is well.
- `run-on-block`: run a command at each new block.
- `settings-daemon`: share settings between programs.
- `solo-miner`: mine on the blocks that a node prepares.

### With mempool-cluster

- `compare-plans`: choose between two plans.
- `fail-fast`: see a failed build sooner.
- `fill-block`: fill a block from the transactions that wait.
- `free-a-transaction`: free a transaction that is stuck.
- `offline-pack`: choose what to carry offline.
- `order-tasks`: know which task to do first.
- `replace-a-transaction`: replace a transaction that waits.

### With obfuscation

- `join-folders`: bring two folders into one.
- `keep-uploads`: keep the files that strangers send.
- `readable-copy`: copy the block files as other programs read them.
- `serve-videos`: play a masked video from any moment.
- `shared-log`: write a log that no antivirus removes.

### With p2p

- `fetch-block`: ask a node for one block.
- `find-nodes`: find the nodes of a network.
- `get-headers`: get the headers of the whole chain, and keep them.
- `record-messages`: see what two nodes say to each other.
- `serve-chain`: test without a node.
- `watch-blocks`: see each new block as it comes.

### With p521-schnorr

- `api-tokens`: give the tokens of an API.
- `make-key-together`: make a key that nobody ever has.
- `sell-a-file`: sell a file to a stranger.
- `sign-messages`: sign a message, and verify it.
- `sign-together`: sign one contract, both of you.
- `signed-readings`: sign what a fleet of sensors measures.
- `two-of-three`: let two out of three people sign.

### With partial-archives

- `blocks-to-keep`: know which blocks to keep, for the room that you have.
- `keep-logs`: keep each old log on two servers instead of four.
- `my-part`: share a long list between several machines.
- `rescue-parts`: save the part that nobody keeps.
- `share-records`: add a server without moving everything.
- `spread-file`: keep a file when a disk dies.
- `who-has`: know which peer to ask for a block.

### With primitives

- `fee-of`: compute the fee of a transaction.
- `file-in-a-batch`: prove that a file was in a batch.
- `find-duplicates`: find the photos that you have twice.
- `folder-fingerprints`: know which files of a folder changed.
- `login-codes`: ask for the six digits of a phone.
- `payment-form`: check an address that somebody typed.
- `payments-to`: find the payments to an address, and add them up.
- `read-transaction`: see what a transaction spends and whom it pays.
- `signed-webhooks`: take messages only from who knows the secret.

### With private-line

- `attack-a-call`: attack your own call.
- `private-chat`: talk in private.
- `private-line`: let two programs of yours talk, and nobody else.
- `send-file`: send a file, encrypted.

### With script

- `check-withdrawal`: check a withdrawal before it leaves.
- `release-gate`: let two people out of three decide.
- `sign-elsewhere`: sign with a key that stays in its safe.
- `user-rules`: run the rules that your users write.
- `verify-transaction`: know whether a transaction is valid, and why not.
- `who-can-spend`: see who can empty a vault, and when.

### With shrincs

- `device-update`: update a device.
- `license-keys`: make license keys.
- `safe-key`: change a key that was stolen.
- `sign-files`: sign the files that you publish.
- `sign-with-state`: make short signatures.
- `signed-folder`: sign a whole folder.
- `signed-journal`: keep a journal that nobody rewrites.

### With snapshot

- `balances`: find what addresses own.
- `check-snapshot`: check a snapshot before you trust it.
- `coins-by-age`: know what has not moved for years.
- `coins-to-csv`: open the coins in a spreadsheet.
- `load-snapshot`: start from a snapshot, and not from the first block.
- `receive-snapshot`: take a snapshot from anybody.
- `richest-scripts`: see who owns the most.
- `sealed-table`: seal a table of your own.
- `what-moved`: see what moved between two days.

### With swiftsync

- `check-in-any-order`: check where every coin goes, from the last block to the first.
- `check-stock`: check the yearly count of a shop.
- `check-with-lent-coins`: check a chain with the coins of somebody else.
- `compare-tables`: compare two copies of a table.
- `make-hints`: make the hints of a chain.
- `who-came`: keep who came each day.

### With utxo-store

- `follow-chain`: keep the coins of a chain up to date.
- `gift-cards`: sell gift cards that never pay twice.
- `invitations`: send invitations that work once, and end.
- `is-it-spent`: know whether a coin is still there.
- `load-parts`: load millions of things from a CSV file.
- `loyalty-points`: count loyalty points, and take a day back.
- `seen-before`: drop what was seen already.
- `sell-seats`: sell the seats, when everybody comes at once.
- `ticket-doors`: let each ticket in once, at any door.

### With validation

- `check-candidate`: check a block before you send it.
- `compare-backup`: know whether a backup is good.
- `second-opinion`: have a second opinion on each block.
- `validate-blocks`: check a chain that somebody gives you.
- `validate-each-night`: check the new blocks, every night.
- `validate-node-files`: check the chain that a node keeps on its disk.

### With zmtp

- `carry-news`: listen from another machine.
- `collect-logs`: bring every log to one place.
- `game-server`: show every player where the others are.
- `live-page`: show in a web page what your programs publish, as it happens.
- `price-table`: keep the same prices in every shop.
- `publish`: tell every program of a machine what just happened.
- `sensor-hub`: bring the measures of many sensors to your screens.
- `share-work`: share a night of work between your computers.
- `stock-service`: sell from two places, without selling twice.
- `watch-node`: hear of blocks and transactions, for days.

### With zstd

- `backup-folder`: save a folder every night, on a disk that is not yours.
- `change-dictionary`: change the dictionary, keep the old records.
- `choose-level`: choose the level with your own file.
- `compress-files`: make files smaller, and open them again.
- `compressed-log`: compress a log while it is written.
- `export-table`: write a table of millions of rows.
- `hour-of-a-log`: find an hour in the log of a year.
- `keep-in-memory`: keep several times more in memory.
- `live-prices`: send messages as they come, to those that you chose.
- `many-files-in-one`: put thousands of files in one.
- `pack-old-logs`: pack the old logs, every night.
- `pack-site`: send a smaller site from the server that you have.
- `receive-uploads`: take files from strangers.
- `search-logs`: find a word in compressed logs.
- `send-update`: send only what changed.
- `serve-pages`: answer with smaller pages, from your own server.
- `small-messages`: shrink messages of a few hundred bytes.
- `tar-archive`: make and open an archive, without the tar program.
- `zstd-proxy`: compress what your PHP, Python or Node server says.

### Small devices

- `device-keys`: give each device its key, and take it back.
- `drone-telemetry`: fly more drones on one radio.
- `field-station`: send an hour of readings in one LoRa message.
- `firmware-update`: update a device by radio, with what changed.
- `flight-recorder`: keep the last minutes before a crash.
- `glucose-meter`: keep five months of glucose in 32 KB.
- `gps-collar`: follow a wild animal, and answer to the rangers alone.
- `heart-patch`: record a heart for a week, and lose nothing.
- `rescue-messages`: send the reports of a rescue team.
- `ship-report`: report from the sea, and pay for three times fewer messages.
- `smart-meter`: read an electricity meter over a line that is cut.

### Several crates together

- `archive-new-blocks`: keep every new block.
- `remote-switch`: open a door from afar.
- `safe-backup`: keep a backup for thirty years.
- `shop-watch`: know which orders are paid.
- `weather-stations`: measure where the network comes and goes.

### By trade

- `account-statements`: keep ten years of statements, and give any month back at once.
- `bill-to-check`: send a bill of electricity that nobody has to believe.
- `branch-ledger`: keep one balance for three branches, whatever the line does.
- `calibration-gate`: let a calibration leave only when two engineers have signed it.
- `cold-chain`: know who is right when a pallet is refused.
- `custody-log`: say who had an exhibit, two years later.
- `deeds-register`: keep a register of deeds that a judge can check in a hundred years.
- `election-results`: publish the results of an election, that anybody counts again.
- `flight-vault`: give an inquiry ten minutes of a flight, twelve years later.
- `lot-inspection`: draw which meters to inspect, without warning whoever set them.
- `meter-readings`: keep the index of ten thousand meters, each once, and close the day.
- `night-alerts`: tell the other sites at once, and prove later which frame showed it.
- `night-sync`: bring the day of each bus home, and send it out with the blocked cards of tomorrow.
- `rushes-shuttle`: carry a day of rushes to another studio, and know that it arrived.
- `satellite-orders`: give an order to a device that nobody will touch again.
- `satellite-pass`: send down the most useful first, while the satellite is in sight.
- `sealed-posts`: keep a dossier in six towns, and lose two.
- `sealed-readings`: seal each day of readings, and let an inspector check them in twenty years.
- `send-run`: send the reads of a sequencer to the hospital that waits for them.
- `ship-to-port`: give the port what the ship lived.
- `site-alarms`: know which antenna fell first, when the line fell too.
- `test-bench`: keep what each part measured on the bench, with every try.
- `till-closing`: count each ticket once, and sign the evening.
- `trade-items`: let two players exchange a sword for gold, and never make two swords.
- `train-recorder`: keep what happened on a train, for three parties that do not trust one another.
- `trial-draw`: draw who receives which treatment, and prove that nobody chose.
- `ward-orders`: give a medicine that two doctors agreed on, once, and prove it in twenty years.
- `watch-a-fleet`: find the machine that somebody changed this night, among two hundred.
