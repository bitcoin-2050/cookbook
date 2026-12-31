# Every program of the book

By a word, then by what you have. [Your trade](../README.md#what-do-you-do) has a shorter list. With the name of any program, `cookbook play` shows it at work, and `cookbook take` makes a project of it: [how](../README.md#play-one).

A star says that one of its crates is under the GNU AGPL: a program that holds it goes to others [with its source](../README.md#license).

## Find it by a word

| You search for | Look at |
| --- | --- |
| alarm, limits, threshold, telemetry | [site-alarms](README.md#know-which-antenna-fell-first-when-the-line-fell-too), [test-bench](README.md#keep-what-each-part-measured-on-the-bench-with-every-try), [user-rules](../script/README.md#run-the-rules-that-your-users-write)[\*](../README.md#license), [drone-telemetry](../small-devices/README.md#fly-more-drones-on-one-radio), [sensor-hub](../zmtp/README.md#bring-the-measures-of-many-sensors-to-your-screens) |
| alert in the same second, notification, pub/sub, broker | [publish](../zmtp/README.md#tell-every-program-of-a-machine-what-just-happened), [night-alerts](README.md#tell-the-other-sites-at-once-and-prove-later-which-frame-showed-it), [sensor-hub](../zmtp/README.md#bring-the-measures-of-many-sensors-to-your-screens), [price-table](../zmtp/README.md#keep-the-same-prices-in-every-shop), [live-prices](../zstd/README.md#send-messages-as-they-come-to-those-that-you-chose) |
| API, REST, JSON | [serve-pages](../zstd/README.md#answer-with-smaller-pages-from-your-own-server), [zstd-proxy](../zstd/README.md#compress-what-your-php-python-or-node-server-says), [api-tokens](../p521-schnorr/README.md#give-the-tokens-of-an-api) |
| archive, deed, notary, certified copy, register | [flight-vault](README.md#give-an-inquiry-ten-minutes-of-a-flight-twelve-years-later), [deeds-register](README.md#keep-a-register-of-deeds-that-a-judge-can-check-in-a-hundred-years), [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed), [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites), [file-in-a-batch](../primitives/README.md#prove-that-a-file-was-in-a-batch), [signed-folder](../shrincs/README.md#sign-a-whole-folder), [safe-backup](../together/README.md#keep-a-backup-for-thirty-years) |
| astronomy, observatory, telescope, the images of a night, FITS | [night-alerts](README.md#tell-the-other-sites-at-once-and-prove-later-which-frame-showed-it), [folder-fingerprints](../primitives/README.md#know-which-files-of-a-folder-changed), [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed), [many-files-in-one](../zstd/README.md#put-thousands-of-files-in-one), [spread-file](../partial-archives/README.md#keep-a-file-when-a-disk-dies) |
| ballot, vote, election, tally, recount, polling station | [election-results](README.md#publish-the-results-of-an-election-that-anybody-counts-again), [sealed-table](../snapshot/README.md#seal-a-table-of-your-own)[\*](../README.md#license), [release-gate](../script/README.md#let-two-people-out-of-three-decide)[\*](../README.md#license), [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites), [public-draw](../consensus/README.md#draw-winners-that-nobody-can-choose)[\*](../README.md#license), [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed) |
| bill, tariff, meter reading that can be proved | [bill-to-check](README.md#send-a-bill-of-electricity-that-nobody-has-to-believe) |
| binary file, file format, parser | [plugin-needs](../compact-encoding/README.md#see-what-a-plugin-asks-for-before-you-run-it), [sensor-readings](../compact-encoding/README.md#keep-years-of-sensor-readings), [payments-file](../compact-encoding/README.md#keep-the-payments-of-blocks-in-a-file) |
| booking, reservation, calendar | [sell-seats](../utxo-store/README.md#sell-the-seats-when-everybody-comes-at-once)[\*](../README.md#license), [stock-service](../zmtp/README.md#sell-from-two-places-without-selling-twice) |
| brute force, spam, captcha | [form-guard](../consensus/README.md#keep-robots-away-from-a-form)[\*](../README.md#license) |
| blocked cards, deny list, the same list in every machine, sync at night, depot | [night-sync](README.md#bring-the-day-of-each-bus-home-and-send-it-out-with-the-blocked-cards-of-tomorrow), [price-table](../zmtp/README.md#keep-the-same-prices-in-every-shop), [send-update](../zstd/README.md#send-only-what-changed) |
| bus, validator, turnstile, fare, barcode, NFC, anti-passback | [ticket-doors](../utxo-store/README.md#let-each-ticket-in-once-at-any-door)[\*](../README.md#license), [night-sync](README.md#bring-the-day-of-each-bus-home-and-send-it-out-with-the-blocked-cards-of-tomorrow), [price-table](../zmtp/README.md#keep-the-same-prices-in-every-shop), [sell-seats](../utxo-store/README.md#sell-the-seats-when-everybody-comes-at-once)[\*](../README.md#license) |
| cache | [keep-in-memory](../zstd/README.md#keep-several-times-more-in-memory), [ask-table](../ipc/README.md#read-a-large-file-once-for-all-your-scripts) |
| calibration, ECU, automotive, controller, firmware in C | [calibration-gate](README.md#let-a-calibration-leave-only-when-two-engineers-have-signed-it) |
| call records, CDR, a file for a partner every day | [send-file](../private-line/README.md#send-a-file-encrypted) |
| chat, end-to-end encryption | [private-chat](../private-line/README.md#talk-in-private), [private-line](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else) |
| clinical trial, randomisation, randomization, blocks, strata, arms | [trial-draw](README.md#draw-who-receives-which-treatment-and-prove-that-nobody-chose)[\*](../README.md#license), [sealed-table](../snapshot/README.md#seal-a-table-of-your-own)[\*](../README.md#license) |
| cold chain, refrigerated truck, temperature, HACCP, vaccine | [cold-chain](README.md#know-who-is-right-when-a-pallet-is-refused) |
| configuration, settings | [settings-daemon](../ipc/README.md#share-settings-between-programs), [price-table](../zmtp/README.md#keep-the-same-prices-in-every-shop) |
| copies on several disks or servers (RAID 1), split a file between computers, sharding | [sealed-posts](README.md#keep-a-dossier-in-six-towns-and-lose-two), [spread-file](../partial-archives/README.md#keep-a-file-when-a-disk-dies), [keep-logs](../partial-archives/README.md#keep-each-old-log-on-two-servers-instead-of-four), [share-records](../partial-archives/README.md#add-a-server-without-moving-everything) |
| coupon, voucher, credit | [gift-cards](../utxo-store/README.md#sell-gift-cards-that-never-pay-twice)[\*](../README.md#license), [loyalty-points](../utxo-store/README.md#count-loyalty-points-and-take-a-day-back)[\*](../README.md#license), [till-closing](README.md#count-each-ticket-once-and-sign-the-evening)[\*](../README.md#license) |
| CSV, TSV, columns, a table of measures | [sealed-table](../snapshot/README.md#seal-a-table-of-your-own)[\*](../README.md#license), [export-table](../zstd/README.md#write-a-table-of-millions-of-rows), [compare-tables](../swiftsync/README.md#compare-two-copies-of-a-table)[\*](../README.md#license) |
| compression, a large file, terabytes | [compress-files](../zstd/README.md#make-files-smaller-and-open-them-again), [many-files-in-one](../zstd/README.md#put-thousands-of-files-in-one), [choose-level](../zstd/README.md#choose-the-level-with-your-own-file) |
| cron job, every night | [pack-old-logs](../zstd/README.md#pack-the-old-logs-every-night), [backup-folder](../zstd/README.md#save-a-folder-every-night-on-a-disk-that-is-not-yours), [validate-each-night](../validation/README.md#check-the-new-blocks-every-night)[\*](../README.md#license) |
| dashboard, live, push, server-sent events | [live-page](../zmtp/README.md#show-it-in-a-web-page-as-it-happens), [sensor-hub](../zmtp/README.md#bring-the-measures-of-many-sensors-to-your-screens), [live-prices](../zstd/README.md#send-messages-as-they-come-to-those-that-you-chose) |
| database, key-value store | [load-parts](../utxo-store/README.md#load-millions-of-things-from-a-csv-file)[\*](../README.md#license), [seen-before](../utxo-store/README.md#drop-what-was-seen-already)[\*](../README.md#license), [loyalty-points](../utxo-store/README.md#count-loyalty-points-and-take-a-day-back)[\*](../README.md#license) |
| deduplicate, exactly once, idempotent | [meter-readings](README.md#keep-the-index-of-ten-thousand-meters-each-once-and-close-the-day)[\*](../README.md#license), [branch-ledger](README.md#keep-one-balance-for-three-branches-whatever-the-line-does)[\*](../README.md#license), [till-closing](README.md#count-each-ticket-once-and-sign-the-evening)[\*](../README.md#license), [seen-before](../utxo-store/README.md#drop-what-was-seen-already)[\*](../README.md#license), [find-duplicates](../primitives/README.md#find-the-photos-that-you-have-twice) |
| delta, diff, patch | [send-update](../zstd/README.md#send-only-what-changed), [firmware-update](../small-devices/README.md#update-a-device-by-radio-with-what-changed), [compare-tables](../swiftsync/README.md#compare-two-copies-of-a-table)[\*](../README.md#license) |
| dependencies, priority, planning, schedule, maintenance, topological sort | [order-tasks](../mempool-cluster/README.md#know-which-task-to-do-first), [job-queue](../block-template/README.md#give-each-worker-the-best-job)[\*](../README.md#license), [fail-fast](../mempool-cluster/README.md#see-a-failed-build-sooner) |
| ECG, heart rate, wearable | [heart-patch](../small-devices/README.md#record-a-heart-for-a-week-and-lose-nothing) |
| event recorder, black box, inquiry, accident | [train-recorder](README.md#keep-what-happened-on-a-train-for-three-parties-that-do-not-trust-one-another) |
| evidence, tamper-evident log, chain of custody, forensic, court | [custody-log](README.md#say-who-had-an-exhibit-two-years-later), [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites), [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed), [signed-folder](../shrincs/README.md#sign-a-whole-folder), [sealed-table](../snapshot/README.md#seal-a-table-of-your-own)[\*](../README.md#license) |
| flight data, aircraft recording, ten minutes of a long table | [flight-vault](README.md#give-an-inquiry-ten-minutes-of-a-flight-twelve-years-later) |
| full-text search | [search-files](../compact-encoding/README.md#search-a-folder-of-texts), [search-logs](../zstd/README.md#find-a-word-in-compressed-logs) |
| electricity, gas, water, smart grid | [bill-to-check](README.md#send-a-bill-of-electricity-that-nobody-has-to-believe), [smart-meter](../small-devices/README.md#read-an-electricity-meter-over-a-line-that-is-cut), [firmware-update](../small-devices/README.md#update-a-device-by-radio-with-what-changed), [sealed-readings](README.md#seal-each-day-of-readings-and-let-an-inspector-check-them-in-twenty-years)[\*](../README.md#license), [device-update](../shrincs/README.md#update-a-device), [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites) |
| game, inventory, item duplication, trade between players | [trade-items](README.md#let-two-players-exchange-a-sword-for-gold-and-never-make-two-swords)[\*](../README.md#license) |
| genome, FASTQ, VCF, bgzip, sequencing, laboratory | [send-run](README.md#send-the-reads-of-a-sequencer-to-the-hospital-that-waits-for-them), [hour-of-a-log](../zstd/README.md#find-an-hour-in-the-log-of-a-year), [sealed-table](../snapshot/README.md#seal-a-table-of-your-own)[\*](../README.md#license), [folder-fingerprints](../primitives/README.md#know-which-files-of-a-folder-changed), [many-files-in-one](../zstd/README.md#put-thousands-of-files-in-one) |
| health, patient, hospital, glucose | [heart-patch](../small-devices/README.md#record-a-heart-for-a-week-and-lose-nothing), [glucose-meter](../small-devices/README.md#keep-five-months-of-glucose-in-32-kb) |
| HMAC, webhook | [signed-webhooks](../primitives/README.md#take-messages-only-from-who-knows-the-secret), [seen-before](../utxo-store/README.md#drop-what-was-seen-already)[\*](../README.md#license) |
| home automation, garage door | [remote-switch](../together/README.md#open-a-door-from-afar), [sensor-hub](../zmtp/README.md#bring-the-measures-of-many-sensors-to-your-screens) |
| IBAN, reconcile, screening of a list | [shared-ids](../compact-encoding/README.md#find-who-is-in-two-lists), [compare-tables](../swiftsync/README.md#compare-two-copies-of-a-table)[\*](../README.md#license), [check-stock](../swiftsync/README.md#check-the-yearly-count-of-a-shop)[\*](../README.md#license) |
| integrity, checksum, md5, md5sum, bit rot, a delivery that arrived whole | [folder-fingerprints](../primitives/README.md#know-which-files-of-a-folder-changed), [signed-folder](../shrincs/README.md#sign-a-whole-folder), [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed) |
| intrusion detection, file integrity, fleet of machines | [watch-a-fleet](README.md#find-the-machine-that-somebody-changed-this-night-among-two-hundred) |
| invoice, PDF, contract | [sign-files](../shrincs/README.md#sign-the-files-that-you-publish), [sign-together](../p521-schnorr/README.md#sign-one-contract-both-of-you) |
| IoT, LoRa, microcontroller | [field-station](../small-devices/README.md#send-an-hour-of-readings-in-one-lora-message), [device-keys](../small-devices/README.md#give-each-device-its-key-and-take-it-back), [firmware-update](../small-devices/README.md#update-a-device-by-radio-with-what-changed) |
| JWT, session, link to sign in | [api-tokens](../p521-schnorr/README.md#give-the-tokens-of-an-api), [invitations](../utxo-store/README.md#send-invitations-that-work-once-and-end)[\*](../README.md#license), [login-codes](../primitives/README.md#ask-for-the-six-digits-of-a-phone) |
| knapsack, what fits in | [satellite-pass](README.md#send-down-the-most-useful-first-while-the-satellite-is-in-sight), [offline-pack](../mempool-cluster/README.md#choose-what-to-carry-offline), [fill-block](../mempool-cluster/README.md#fill-a-block-from-the-transactions-that-wait) |
| ledger, balance, overdraft | [branch-ledger](README.md#keep-one-balance-for-three-branches-whatever-the-line-does)[\*](../README.md#license), [till-closing](README.md#count-each-ticket-once-and-sign-the-evening)[\*](../README.md#license), [account-statements](README.md#keep-ten-years-of-statements-and-give-any-month-back-at-once), [gift-cards](../utxo-store/README.md#sell-gift-cards-that-never-pay-twice)[\*](../README.md#license), [loyalty-points](../utxo-store/README.md#count-loyalty-points-and-take-a-day-back)[\*](../README.md#license), [check-stock](../swiftsync/README.md#check-the-yearly-count-of-a-shop)[\*](../README.md#license) |
| license, serial number, activation | [license-keys](../shrincs/README.md#make-license-keys) |
| link that ends after an hour | [api-tokens](../p521-schnorr/README.md#give-the-tokens-of-an-api), [invitations](../utxo-store/README.md#send-invitations-that-work-once-and-end)[\*](../README.md#license), [serve-videos](../obfuscation/README.md#play-a-masked-video-from-any-moment) |
| lottery, giveaway, random inspection | [trial-draw](README.md#draw-who-receives-which-treatment-and-prove-that-nobody-chose)[\*](../README.md#license), [lot-inspection](README.md#draw-which-meters-to-inspect-without-warning-whoever-set-them)[\*](../README.md#license), [public-draw](../consensus/README.md#draw-winners-that-nobody-can-choose)[\*](../README.md#license) |
| Merkle tree, proof, a log that nobody can change | [deeds-register](README.md#keep-a-register-of-deeds-that-a-judge-can-check-in-a-hundred-years), [file-in-a-batch](../primitives/README.md#prove-that-a-file-was-in-a-batch), [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed), [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites) |
| message queue, ZeroMQ, something in the place of MQTT | [publish](../zmtp/README.md#tell-every-program-of-a-machine-what-just-happened), [sensor-hub](../zmtp/README.md#bring-the-measures-of-many-sensors-to-your-screens), [job-queue](../block-template/README.md#give-each-worker-the-best-job)[\*](../README.md#license), [share-work](../zmtp/README.md#share-a-night-of-work-between-your-computers) |
| meter reading, concentrator, DLMS, billing data | [meter-readings](README.md#keep-the-index-of-ten-thousand-meters-each-once-and-close-the-day)[\*](../README.md#license) |
| monitoring, heartbeat, is it still there | [watch-a-fleet](README.md#find-the-machine-that-somebody-changed-this-night-among-two-hundred), [sensor-hub](../zmtp/README.md#bring-the-measures-of-many-sensors-to-your-screens), [node-health](../ipc/README.md#know-that-your-node-is-well) |
| multisig, quorum, minutes signed by several, approval by two people, a command, an order, a prescription | [ward-orders](README.md#give-a-medicine-that-two-doctors-agreed-on-once-and-prove-it-in-twenty-years), [release-gate](../script/README.md#let-two-people-out-of-three-decide)[\*](../README.md#license), [two-of-three](../p521-schnorr/README.md#let-two-out-of-three-people-sign), [sign-together](../p521-schnorr/README.md#sign-one-contract-both-of-you) |
| offline, retry, store and forward | [ship-to-port](README.md#give-the-port-what-the-ship-lived), [site-alarms](README.md#know-which-antenna-fell-first-when-the-line-fell-too), [satellite-pass](README.md#send-down-the-most-useful-first-while-the-satellite-is-in-sight), [weather-stations](../together/README.md#measure-where-the-network-comes-and-goes), [send-file](../private-line/README.md#send-a-file-encrypted), [ship-report](../small-devices/README.md#report-from-the-sea-and-pay-for-three-times-fewer-messages) |
| post-quantum, quantum computer, ML-KEM | [private-line](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else), [send-file](../private-line/README.md#send-a-file-encrypted), [sign-files](../shrincs/README.md#sign-the-files-that-you-publish), [release-gate](../script/README.md#let-two-people-out-of-three-decide)[\*](../README.md#license), [safe-backup](../together/README.md#keep-a-backup-for-thirty-years) |
| prescription, narcotic, pharmacy, ward | [ward-orders](README.md#give-a-medicine-that-two-doctors-agreed-on-once-and-prove-it-in-twenty-years) |
| point of sale, cash register, closing, end of day, receipt, refund, void | [till-closing](README.md#count-each-ticket-once-and-sign-the-evening)[\*](../README.md#license), [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites), [stock-service](../zmtp/README.md#sell-from-two-places-without-selling-twice), [gift-cards](../utxo-store/README.md#sell-gift-cards-that-never-pay-twice)[\*](../README.md#license) |
| QR code, short signature | [sign-with-state](../shrincs/README.md#make-short-signatures) |
| queue, jobs, workers | [job-queue](../block-template/README.md#give-each-worker-the-best-job)[\*](../README.md#license), [share-work](../zmtp/README.md#share-a-night-of-work-between-your-computers), [few-at-a-time](../ipc/README.md#run-three-of-them-at-a-time-and-no-more), [my-part](../partial-archives/README.md#share-a-long-list-between-several-machines) |
| random access, read the middle of a compressed file, index, region | [hour-of-a-log](../zstd/README.md#find-an-hour-in-the-log-of-a-year), [many-files-in-one](../zstd/README.md#put-thousands-of-files-in-one) |
| ranking, leaderboard, top scores | [loyalty-points](../utxo-store/README.md#count-loyalty-points-and-take-a-day-back)[\*](../README.md#license) |
| remote control, telecommand | [remote-switch](../together/README.md#open-a-door-from-afar), [drone-telemetry](../small-devices/README.md#fly-more-drones-on-one-radio) |
| render farm, transcode, convert, batch | [share-work](../zmtp/README.md#share-a-night-of-work-between-your-computers), [job-queue](../block-template/README.md#give-each-worker-the-best-job)[\*](../README.md#license), [few-at-a-time](../ipc/README.md#run-three-of-them-at-a-time-and-no-more) |
| replay, fraud, a true message sent again | [attack-a-call](../private-line/README.md#attack-your-own-call), [private-line](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else), [signed-webhooks](../primitives/README.md#take-messages-only-from-who-knows-the-secret), [ticket-doors](../utxo-store/README.md#let-each-ticket-in-once-at-any-door)[\*](../README.md#license), [sign-messages](../p521-schnorr/README.md#sign-a-message-and-verify-it) |
| resume a download, only what is missing | [send-run](README.md#send-the-reads-of-a-sequencer-to-the-hospital-that-waits-for-them) |
| resume, a large file on a bad network | [send-file](../private-line/README.md#send-a-file-encrypted) |
| revoke, rotate a key, a key that was stolen | [device-keys](../small-devices/README.md#give-each-device-its-key-and-take-it-back), [api-tokens](../p521-schnorr/README.md#give-the-tokens-of-an-api), [license-keys](../shrincs/README.md#make-license-keys) |
| sampling, acceptance, quality control, lot, AQL, ISO 2859 | [lot-inspection](README.md#draw-which-meters-to-inspect-without-warning-whoever-set-them)[\*](../README.md#license), [test-bench](README.md#keep-what-each-part-measured-on-the-bench-with-every-try), [public-draw](../consensus/README.md#draw-winners-that-nobody-can-choose)[\*](../README.md#license) |
| satellite, cubesat, downlink, telemetry, CCSDS | [satellite-pass](README.md#send-down-the-most-useful-first-while-the-satellite-is-in-sight), [drone-telemetry](../small-devices/README.md#fly-more-drones-on-one-radio), [ship-report](../small-devices/README.md#report-from-the-sea-and-pay-for-three-times-fewer-messages) |
| scheduler, semaphore, limit what runs at once | [few-at-a-time](../ipc/README.md#run-three-of-them-at-a-time-and-no-more), [job-queue](../block-template/README.md#give-each-worker-the-best-job)[\*](../README.md#license) |
| SSH, tunnel, mTLS | [private-line](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else), [remote-switch](../together/README.md#open-a-door-from-afar) |
| statement, bank export, bookkeeping, CSV to keep for ten years | [account-statements](README.md#keep-ten-years-of-statements-and-give-any-month-back-at-once), [export-table](../zstd/README.md#write-a-table-of-millions-of-rows), [sealed-table](../snapshot/README.md#seal-a-table-of-your-own)[\*](../README.md#license) |
| sync, rsync, mirror, a copy between two sites, the same files on two disks | [folder-fingerprints](../primitives/README.md#know-which-files-of-a-folder-changed), [spread-file](../partial-archives/README.md#keep-a-file-when-a-disk-dies), [send-file](../private-line/README.md#send-a-file-encrypted), [send-update](../zstd/README.md#send-only-what-changed) |
| syslog, the logs of many machines | [collect-logs](../zmtp/README.md#bring-every-log-to-one-place) |
| telecommand, satellite, uplink, an order to a device far away | [satellite-orders](README.md#give-an-order-to-a-device-that-nobody-will-touch-again) |
| test bench, calibration, factory, traceability | [sign-files](../shrincs/README.md#sign-the-files-that-you-publish), [signed-readings](../p521-schnorr/README.md#sign-what-a-fleet-of-sensors-measures), [two-of-three](../p521-schnorr/README.md#let-two-out-of-three-people-sign), [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites) |
| time series, the history of a sensor | [sensor-readings](../compact-encoding/README.md#keep-years-of-sensor-readings), [sealed-readings](README.md#seal-each-day-of-readings-and-let-an-inspector-check-them-in-twenty-years)[\*](../README.md#license), [hour-of-a-log](../zstd/README.md#find-an-hour-in-the-log-of-a-year), [weather-stations](../together/README.md#measure-where-the-network-comes-and-goes) |
| timestamp, trail, a vote that nobody changes | [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites), [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed), [sealed-table](../snapshot/README.md#seal-a-table-of-your-own)[\*](../README.md#license) |
| traceability, end of line, test bench, serial number of a part | [test-bench](README.md#keep-what-each-part-measured-on-the-bench-with-every-try), [signed-readings](../p521-schnorr/README.md#sign-what-a-fleet-of-sensors-measures) |
| two-factor, TOTP, authenticator | [login-codes](../primitives/README.md#ask-for-the-six-digits-of-a-phone) |
| update of a machine, firmware, secure boot, PLC, code signing, supply chain | [sign-files](../shrincs/README.md#sign-the-files-that-you-publish), [device-update](../shrincs/README.md#update-a-device), [release-gate](../script/README.md#let-two-people-out-of-three-decide)[\*](../README.md#license), [firmware-update](../small-devices/README.md#update-a-device-by-radio-with-what-changed) |
| video, film, footage, dailies, rushes, tape, LTO, MHL, MXF, DPX | [rushes-shuttle](README.md#carry-a-day-of-rushes-to-another-studio-and-know-that-it-arrived)[\*](../README.md#license), [serve-videos](../obfuscation/README.md#play-a-masked-video-from-any-moment), [many-files-in-one](../zstd/README.md#put-thousands-of-files-in-one), [folder-fingerprints](../primitives/README.md#know-which-files-of-a-folder-changed), [share-work](../zmtp/README.md#share-a-night-of-work-between-your-computers) |
| virus, antivirus, quarantine | [keep-uploads](../obfuscation/README.md#keep-the-files-that-strangers-send), [shared-log](../obfuscation/README.md#write-a-log-that-no-antivirus-removes) |
| voyage data recorder, ship's log, watch, NMEA | [ship-to-port](README.md#give-the-port-what-the-ship-lived) |
| VPN, TLS, talk without being heard | [private-line](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else), [private-chat](../private-line/README.md#talk-in-private), [send-file](../private-line/README.md#send-a-file-encrypted) |

## What do you have?

- [Files and folders](#files-and-folders): 18 programs
- [Logs, measures and tables](#logs-measures-and-tables): 23 programs
- [Sites, servers and messages](#sites-servers-and-messages): 32 programs
- [Small devices and radios](#small-devices-and-radios): 13 programs
- [Signatures, keys and logins](#signatures-keys-and-logins): 22 programs
- [Things to count, to share, or to decide](#things-to-count-to-share-or-to-decide): 24 programs
- [Bitcoin: payments, addresses and vaults](#bitcoin-payments-addresses-and-vaults): 14 programs
- [Bitcoin: test your program without the real network](#bitcoin-test-your-program-without-the-real-network): 3 programs
- [Bitcoin: the blocks of a node](#bitcoin-the-blocks-of-a-node): 15 programs
- [Bitcoin: the coins](#bitcoin-the-coins): 13 programs
- [Bitcoin: check the chain yourself](#bitcoin-check-the-chain-yourself): 8 programs
- [Bitcoin: talk to a node, and to the network](#bitcoin-talk-to-a-node-and-to-the-network): 9 programs
- [Bitcoin: mining](#bitcoin-mining): 7 programs

### Files and folders

| You have | Take |
| --- | --- |
| files to make smaller | [compress-files](../zstd/README.md#make-files-smaller-and-open-them-again) |
| a doubt about the level | [choose-level](../zstd/README.md#choose-the-level-with-your-own-file) |
| a folder or a database to save, on a disk that is not yours | [backup-folder](../zstd/README.md#save-a-folder-every-night-on-a-disk-that-is-not-yours) |
| a backup that must last thirty years | [safe-backup](../together/README.md#keep-a-backup-for-thirty-years) |
| an archive to make or open inside your program | [tar-archive](../zstd/README.md#make-and-open-an-archive-without-the-tar-program) |
| thousands of files to ship as one | [many-files-in-one](../zstd/README.md#put-thousands-of-files-in-one) |
| a new version to send to people who have the old one | [send-update](../zstd/README.md#send-only-what-changed) |
| a folder that must not change | [folder-fingerprints](../primitives/README.md#know-which-files-of-a-folder-changed) |
| a file that must survive a dead disk, or two, and a thief | [spread-file](../partial-archives/README.md#keep-a-file-when-a-disk-dies) |
| papers and photos that must not change | [sealed-files](../block-files/README.md#show-that-your-files-have-not-changed) |
| files that strangers send | [keep-uploads](../obfuscation/README.md#keep-the-files-that-strangers-send) |
| compressed files that strangers send | [receive-uploads](../zstd/README.md#take-files-from-strangers) |
| two masked folders, a key each | [join-folders](../obfuscation/README.md#bring-two-folders-into-one) |
| a folder of texts to search | [search-files](../compact-encoding/README.md#search-a-folder-of-texts) |
| photos that are there two or three times | [find-duplicates](../primitives/README.md#find-the-photos-that-you-have-twice) |
| a day of rushes, for another studio | [rushes-shuttle](README.md#carry-a-day-of-rushes-to-another-studio-and-know-that-it-arrived)[\*](../README.md#license) |
| a dossier that must survive a fire and two thefts | [sealed-posts](README.md#keep-a-dossier-in-six-towns-and-lose-two) |
| large files for a client who must have every byte, and only theirs | [send-run](README.md#send-the-reads-of-a-sequencer-to-the-hospital-that-waits-for-them) |

### Logs, measures and tables

| You have | Take |
| --- | --- |
| old logs that fill the disk | [pack-old-logs](../zstd/README.md#pack-the-old-logs-every-night) |
| a server that writes a log | [compressed-log](../zstd/README.md#compress-a-log-while-it-is-written) |
| something to find in compressed logs | [search-logs](../zstd/README.md#find-a-word-in-compressed-logs) |
| an hour to find in the log of a year | [hour-of-a-log](../zstd/README.md#find-an-hour-in-the-log-of-a-year) |
| logs on ten machines, and nowhere to read them all | [collect-logs](../zmtp/README.md#bring-every-log-to-one-place) |
| the same old logs on four full servers | [keep-logs](../partial-archives/README.md#keep-each-old-log-on-two-servers-instead-of-four) |
| a log that holds what strangers typed | [shared-log](../obfuscation/README.md#write-a-log-that-no-antivirus-removes) |
| sensors that send a value every minute | [sensor-readings](../compact-encoding/README.md#keep-years-of-sensor-readings) |
| many devices that measure, and screens that show | [sensor-hub](../zmtp/README.md#bring-the-measures-of-many-sensors-to-your-screens) |
| sensors where the network comes and goes | [weather-stations](../together/README.md#measure-where-the-network-comes-and-goes) |
| a table of millions of rows | [export-table](../zstd/README.md#write-a-table-of-millions-of-rows) |
| a list of millions of things, in a CSV file | [load-parts](../utxo-store/README.md#load-millions-of-things-from-a-csv-file)[\*](../README.md#license) |
| two lists of millions of customers | [shared-ids](../compact-encoding/README.md#find-who-is-in-two-lists) |
| two copies of a table | [compare-tables](../swiftsync/README.md#compare-two-copies-of-a-table)[\*](../README.md#license) |
| a table that nobody may change | [sealed-table](../snapshot/README.md#seal-a-table-of-your-own)[\*](../README.md#license) |
| readings that the law keeps for twenty years | [sealed-readings](README.md#seal-each-day-of-readings-and-let-an-inspector-check-them-in-twenty-years)[\*](../README.md#license) |
| the counts of every polling station, that anybody may add up again | [election-results](README.md#publish-the-results-of-an-election-that-anybody-counts-again) |
| the statements of an account, to keep for ten years | [account-statements](README.md#keep-ten-years-of-statements-and-give-any-month-back-at-once) |
| parts at the end of a line, and a customer who doubts the bench | [test-bench](README.md#keep-what-each-part-measured-on-the-bench-with-every-try) |
| the events of a vehicle, and three parties that do not trust one another | [train-recorder](README.md#keep-what-happened-on-a-train-for-three-parties-that-do-not-trust-one-another) |
| goods that must stay cold, and a client who refuses them | [cold-chain](README.md#know-who-is-right-when-a-pallet-is-refused) |
| recordings that an inquiry asks for twelve years later | [flight-vault](README.md#give-an-inquiry-ten-minutes-of-a-flight-twelve-years-later) |
| a record that three parties want, and two hours to give it | [ship-to-port](README.md#give-the-port-what-the-ship-lived) |

### Sites, servers and messages

| You have | Take |
| --- | --- |
| a site on Nginx, Apache or Caddy | [pack-site](../zstd/README.md#send-a-smaller-site-from-the-server-that-you-have) |
| a server in PHP, Python or Node | [zstd-proxy](../zstd/README.md#compress-what-your-php-python-or-node-server-says) |
| a web server to write in Rust, for pages or for an API | [serve-pages](../zstd/README.md#answer-with-smaller-pages-from-your-own-server) |
| videos to show to those that you choose | [serve-videos](../obfuscation/README.md#play-a-masked-video-from-any-moment) |
| prices, positions or a game to send as they come | [live-prices](../zstd/README.md#send-messages-as-they-come-to-those-that-you-chose) |
| a list of prices that every shop must have | [price-table](../zmtp/README.md#keep-the-same-prices-in-every-shop) |
| programs of one machine, in several languages | [publish](../zmtp/README.md#tell-every-program-of-a-machine-what-just-happened) |
| thousands of small messages, in the queue of somebody else | [small-messages](../zstd/README.md#shrink-messages-of-a-few-hundred-bytes) |
| small records that change over the years | [change-dictionary](../zstd/README.md#change-the-dictionary-keep-the-old-records) |
| two programs that must talk | [message-server](../compact-encoding/README.md#make-two-programs-talk) |
| two programs of yours, on two computers | [private-line](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else) |
| a program that listens, and a doubt | [attack-a-call](../private-line/README.md#attack-your-own-call) |
| a conversation to keep private | [private-chat](../private-line/README.md#talk-in-private) |
| a file for somebody, and nobody else | [send-file](../private-line/README.md#send-a-file-encrypted) |
| a publisher on one machine, and listeners on another | [carry-news](../zmtp/README.md#listen-from-another-machine) |
| something that happens, to show in a web page | [live-page](../zmtp/README.md#show-it-in-a-web-page-as-it-happens) |
| a door, a pump or a machine to command from afar | [remote-switch](../together/README.md#open-a-door-from-afar) |
| two programs that do not understand each other | [record-messages](../p2p/README.md#see-what-two-nodes-say-to-each-other) |
| validators on four hundred buses, and a depot with a poor Wi-Fi | [night-sync](README.md#bring-the-day-of-each-bus-home-and-send-it-out-with-the-blocked-cards-of-tomorrow) |
| a telescope, and three sites to tell within the minute | [night-alerts](README.md#tell-the-other-sites-at-once-and-prove-later-which-frame-showed-it) |
| one stock, sold by a shop and by a web site | [stock-service](../zmtp/README.md#sell-from-two-places-without-selling-twice) |
| a game, or anything where all see all move | [game-server](../zmtp/README.md#show-every-player-where-the-others-are) |
| a thousand files to convert, and several computers | [share-work](../zmtp/README.md#share-a-night-of-work-between-your-computers) |
| a server that takes messages from another, or from GitHub or Stripe | [signed-webhooks](../primitives/README.md#take-messages-only-from-who-knows-the-secret) |
| a form that robots fill | [form-guard](../consensus/README.md#keep-robots-away-from-a-form)[\*](../README.md#license) |
| a cache that no longer fits in memory | [keep-in-memory](../zstd/README.md#keep-several-times-more-in-memory) |
| a large file that every script reads again | [ask-table](../ipc/README.md#read-a-large-file-once-for-all-your-scripts) |
| customers or orders to share between servers | [share-records](../partial-archives/README.md#add-a-server-without-moving-everything) |
| programs that share settings | [settings-daemon](../ipc/README.md#share-settings-between-programs) |
| alarms from many sites, over a line that falls | [site-alarms](README.md#know-which-antenna-fell-first-when-the-line-fell-too) |
| machines at customers', and one that somebody changed this night | [watch-a-fleet](README.md#find-the-machine-that-somebody-changed-this-night-among-two-hundred) |
| ten thousand meters to read, and a month to bill | [meter-readings](README.md#keep-the-index-of-ten-thousand-meters-each-once-and-close-the-day)[\*](../README.md#license) |

### Small devices and radios

| You have | Take |
| --- | --- |
| a drone, and a radio that others use too | [drone-telemetry](../small-devices/README.md#fly-more-drones-on-one-radio) |
| a station in a field, and one message an hour | [field-station](../small-devices/README.md#send-an-hour-of-readings-in-one-lora-message) |
| a sensor on the heart of a patient, and its phone, without losing a beat | [heart-patch](../small-devices/README.md#record-a-heart-for-a-week-and-lose-nothing) |
| a machine that must say what happened before it broke | [flight-recorder](../small-devices/README.md#keep-the-last-minutes-before-a-crash) |
| devices to update by radio | [firmware-update](../small-devices/README.md#update-a-device-by-radio-with-what-changed) |
| a ship or a buoy, and a satellite that bills each message | [ship-report](../small-devices/README.md#report-from-the-sea-and-pay-for-three-times-fewer-messages) |
| a wild animal to follow for months | [gps-collar](../small-devices/README.md#follow-a-wild-animal-and-answer-to-the-rangers-alone) |
| months of measures, and a memory of 32 KB | [glucose-meter](../small-devices/README.md#keep-five-months-of-glucose-in-32-kb) |
| meters to read, over a line paid by the byte | [smart-meter](../small-devices/README.md#read-an-electricity-meter-over-a-line-that-is-cut) |
| a team in the mountains, and a radio mesh | [rescue-messages](../small-devices/README.md#send-the-reports-of-a-rescue-team) |
| devices to pair, and one that was stolen | [device-keys](../small-devices/README.md#give-each-device-its-key-and-take-it-back) |
| a satellite, a balloon or a buoy that is in sight for a few minutes | [satellite-pass](README.md#send-down-the-most-useful-first-while-the-satellite-is-in-sight) |
| a device that nobody will touch again, and orders for it | [satellite-orders](README.md#give-an-order-to-a-device-that-nobody-will-touch-again) |

### Signatures, keys and logins

| You have | Take |
| --- | --- |
| files that others download | [sign-files](../shrincs/README.md#sign-the-files-that-you-publish) |
| an archive to keep for years | [signed-folder](../shrincs/README.md#sign-a-whole-folder) |
| a record that nobody may rewrite | [signed-journal](../shrincs/README.md#keep-a-journal-that-nobody-rewrites) |
| a device to update from afar | [device-update](../shrincs/README.md#update-a-device) |
| a program to sell, that works without a network | [license-keys](../shrincs/README.md#make-license-keys) |
| a key that could be stolen, in products that you no longer reach | [safe-key](../shrincs/README.md#change-a-key-that-was-stolen) |
| so little room that a signature of 5,777 bytes is too long | [sign-with-state](../shrincs/README.md#make-short-signatures) |
| a message or a file to sign | [sign-messages](../p521-schnorr/README.md#sign-a-message-and-verify-it) |
| an API, a site where people log in, a link that must end in an hour | [api-tokens](../p521-schnorr/README.md#give-the-tokens-of-an-api) |
| devices that send measures that all may check | [signed-readings](../p521-schnorr/README.md#sign-what-a-fleet-of-sensors-measures) |
| a contract between two people or more | [sign-together](../p521-schnorr/README.md#sign-one-contract-both-of-you) |
| a key too important for one person | [two-of-three](../p521-schnorr/README.md#let-two-out-of-three-people-sign) |
| nobody to trust with that key, even for a moment | [make-key-together](../p521-schnorr/README.md#make-a-key-that-nobody-ever-has) |
| a file to sell to someone you do not know | [sell-a-file](../p521-schnorr/README.md#sell-a-file-to-a-stranger) |
| a file to prove, among others that you keep to yourself | [file-in-a-batch](../primitives/README.md#prove-that-a-file-was-in-a-batch) |
| a login with a password alone | [login-codes](../primitives/README.md#ask-for-the-six-digits-of-a-phone) |
| a program to put online, and several people who must agree | [release-gate](../script/README.md#let-two-people-out-of-three-decide)[\*](../README.md#license) |
| an exhibit that passes from hand to hand, and a court that asks who had it | [custody-log](README.md#say-who-had-an-exhibit-two-years-later) |
| a medicine that two doctors must agree on | [ward-orders](README.md#give-a-medicine-that-two-doctors-agreed-on-once-and-prove-it-in-twenty-years) |
| a bill that the customer does not believe | [bill-to-check](README.md#send-a-bill-of-electricity-that-nobody-has-to-believe) |
| a file for a machine, that two engineers must release | [calibration-gate](README.md#let-a-calibration-leave-only-when-two-engineers-have-signed-it) |
| acts that somebody will ask for in a hundred years | [deeds-register](README.md#keep-a-register-of-deeds-that-a-judge-can-check-in-a-hundred-years) |

### Things to count, to share, or to decide

| You have | Take |
| --- | --- |
| events delivered twice, or logs sent again | [seen-before](../utxo-store/README.md#drop-what-was-seen-already)[\*](../README.md#license) |
| gift cards, vouchers, credit to use bit by bit | [gift-cards](../utxo-store/README.md#sell-gift-cards-that-never-pay-twice)[\*](../README.md#license) |
| tickets, and several doors | [ticket-doors](../utxo-store/README.md#let-each-ticket-in-once-at-any-door)[\*](../README.md#license) |
| a sale where everybody comes at the same second | [sell-seats](../utxo-store/README.md#sell-the-seats-when-everybody-comes-at-once)[\*](../README.md#license) |
| invitations, links to sign in, sessions that end | [invitations](../utxo-store/README.md#send-invitations-that-work-once-and-end)[\*](../README.md#license) |
| loyalty points that end after a year | [loyalty-points](../utxo-store/README.md#count-loyalty-points-and-take-a-day-back)[\*](../README.md#license) |
| a stock to check, with what came in and what went out | [check-stock](../swiftsync/README.md#check-the-yearly-count-of-a-shop)[\*](../README.md#license) |
| lists of numbers to keep for years | [who-came](../swiftsync/README.md#keep-who-came-each-day)[\*](../README.md#license) |
| a raffle, and people who doubt it | [public-draw](../consensus/README.md#draw-winners-that-nobody-can-choose)[\*](../README.md#license) |
| a project, and a date when it may stop | [order-tasks](../mempool-cluster/README.md#know-which-task-to-do-first) |
| two plans, and one team | [compare-plans](../mempool-cluster/README.md#choose-between-two-plans) |
| a build that takes half an hour to say that it failed | [fail-fast](../mempool-cluster/README.md#see-a-failed-build-sooner) |
| more contents than a telephone holds, or than a cache keeps | [offline-pack](../mempool-cluster/README.md#choose-what-to-carry-offline) |
| jobs that need one another, and workers | [job-queue](../block-template/README.md#give-each-worker-the-best-job)[\*](../README.md#license) |
| commands that freeze the machine when they run together | [few-at-a-time](../ipc/README.md#run-three-of-them-at-a-time-and-no-more) |
| a long list of tests or files, and several machines | [my-part](../partial-archives/README.md#share-a-long-list-between-several-machines) |
| users who want to write their own rules | [user-rules](../script/README.md#run-the-rules-that-your-users-write)[\*](../README.md#license) |
| a WebAssembly plugin from somebody else | [plugin-needs](../compact-encoding/README.md#see-what-a-plugin-asks-for-before-you-run-it) |
| an archive that volunteers keep together | [rescue-parts](../partial-archives/README.md#save-the-part-that-nobody-keeps) |
| patients to share between two treatments, by chance | [trial-draw](README.md#draw-who-receives-which-treatment-and-prove-that-nobody-chose)[\*](../README.md#license) |
| meters, welds or invoices to inspect, that nobody must have chosen | [lot-inspection](README.md#draw-which-meters-to-inspect-without-warning-whoever-set-them)[\*](../README.md#license) |
| one balance for each client, and several branches | [branch-ledger](README.md#keep-one-balance-for-three-branches-whatever-the-line-does)[\*](../README.md#license) |
| a shop with several tills, gift cards and points, and a day to close | [till-closing](README.md#count-each-ticket-once-and-sign-the-evening)[\*](../README.md#license) |
| two players who exchange what they have | [trade-items](README.md#let-two-players-exchange-a-sword-for-gold-and-never-make-two-swords)[\*](../README.md#license) |

### Bitcoin: payments, addresses and vaults

| You have | Take |
| --- | --- |
| a field where customers type a Bitcoin address | [payment-form](../primitives/README.md#check-an-address-that-somebody-typed) |
| a customer who says that they paid | [was-i-paid](../consensus/README.md#know-that-you-were-paid-without-a-node)[\*](../README.md#license) |
| a shop that takes bitcoins | [shop-watch](../together/README.md#know-which-orders-are-paid)[\*](../README.md#license) |
| an address, and blocks | [payments-to](../primitives/README.md#find-the-payments-to-an-address-and-add-them-up) |
| a transaction that you cannot read | [read-transaction](../primitives/README.md#see-what-a-transaction-spends-and-whom-it-pays) |
| a transaction whose fee you want | [fee-of](../primitives/README.md#compute-the-fee-of-a-transaction) |
| a transaction that a node refuses | [verify-transaction](../script/README.md#know-whether-a-transaction-is-valid-and-why-not)[\*](../README.md#license) |
| a withdrawal that is about to leave | [check-withdrawal](../script/README.md#check-a-withdrawal-before-it-leaves)[\*](../README.md#license) |
| a key in a safe that knows nothing of Bitcoin | [sign-elsewhere](../script/README.md#sign-with-a-key-that-stays-in-its-safe)[\*](../README.md#license) |
| a vault with several keys and a delay | [who-can-spend](../script/README.md#see-who-can-empty-a-vault-and-when)[\*](../README.md#license) |
| a payment signed for a later day | [dated-payment](../consensus/README.md#know-when-a-dated-payment-can-leave)[\*](../README.md#license) |
| a transaction that nobody mines | [free-a-transaction](../mempool-cluster/README.md#free-a-transaction-that-is-stuck) |
| a transaction to send again, with a better fee | [replace-a-transaction](../mempool-cluster/README.md#replace-a-transaction-that-waits) |
| the payments of many blocks | [payments-file](../compact-encoding/README.md#keep-the-payments-of-blocks-in-a-file) |

### Bitcoin: test your program without the real network

| You have | Take |
| --- | --- |
| a wallet or a shop to test | [private-chain](../block-template/README.md#test-your-application-on-a-bitcoin-of-your-own)[\*](../README.md#license) |
| a program that needs a chain to read | [chain-simulator](../block-template/README.md#mine-a-chain-in-memory-without-a-node)[\*](../README.md#license) |
| a node on regtest, and blocks to make | [mine-next-block](../block-template/README.md#mine-the-next-block-of-a-node-on-regtest)[\*](../README.md#license) |

### Bitcoin: the blocks of a node

| You have | Take |
| --- | --- |
| something to count in the whole chain | [list-chain](../block-files/README.md#list-every-block-with-its-height) |
| a block to take out | [save-block](../block-files/README.md#take-one-block-out) |
| a transaction, and no idea of its block | [find-transaction](../block-files/README.md#find-the-block-of-a-transaction) |
| a text to find in the chain | [search-chain](../block-files/README.md#find-a-text-in-the-whole-chain) |
| a spreadsheet to fill, day by day, with the fees | [fees-by-day](../block-files/README.md#make-a-table-of-every-day-with-its-fees) |
| something to do at each new block | [follow-node](../block-files/README.md#know-each-new-block-without-asking-the-node) |
| a node on a disk that fails | [rescue-blocks](../block-files/README.md#save-the-blocks-of-a-damaged-disk)[\*](../README.md#license) |
| the block files of a Bitcoin node | [readable-copy](../obfuscation/README.md#copy-the-block-files-as-other-programs-read-them) |
| many blocks, and one of them to find now and then | [one-file](../block-codec/README.md#keep-all-your-blocks-in-one-file) |
| blocks to put away for years | [block-archive](../block-codec/README.md#make-a-folder-of-blocks-smaller-and-give-them-back) |
| blocks to copy to another computer, over a slow line | [send-blocks](../block-codec/README.md#copy-blocks-to-another-computer) |
| an explorer that opens the same blocks all day | [blocks-in-memory](../block-codec/README.md#hold-more-blocks-in-the-same-memory) |
| new blocks to keep, for years | [archive-new-blocks](../together/README.md#keep-every-new-block) |
| a Bitcoin node, and a small disk | [blocks-to-keep](../partial-archives/README.md#know-which-blocks-to-keep-for-the-room-that-you-have) |
| a Bitcoin block to find, and several peers | [who-has](../partial-archives/README.md#know-which-peer-to-ask-for-a-block) |

### Bitcoin: the coins

| You have | Take |
| --- | --- |
| a file of coins from somebody else | [check-snapshot](../snapshot/README.md#check-a-snapshot-before-you-trust-it)[\*](../README.md#license) |
| strangers who offer you snapshots | [receive-snapshot](../snapshot/README.md#take-a-snapshot-from-anybody)[\*](../README.md#license) |
| a server that needs every coin, today | [load-snapshot](../snapshot/README.md#start-from-a-snapshot-and-not-from-2009)[\*](../README.md#license) |
| addresses, and no idea of what they hold | [balances](../snapshot/README.md#find-what-addresses-own)[\*](../README.md#license) |
| a question about who owns the most | [richest-scripts](../snapshot/README.md#see-who-owns-the-most)[\*](../README.md#license) |
| a question about coins asleep for years | [coins-by-age](../snapshot/README.md#know-what-has-not-moved-for-years)[\*](../README.md#license) |
| two snapshots, some days apart | [what-moved](../snapshot/README.md#see-what-moved-between-two-days)[\*](../README.md#license) |
| a spreadsheet to fill with coins | [coins-to-csv](../snapshot/README.md#open-the-coins-in-a-spreadsheet)[\*](../README.md#license) |
| a Bitcoin node, and a need for its coins | [follow-chain](../utxo-store/README.md#keep-the-coins-of-a-chain-up-to-date)[\*](../README.md#license) |
| one coin to look up | [is-it-spent](../utxo-store/README.md#know-whether-a-coin-is-still-there)[\*](../README.md#license) |
| a node, and somebody who wants to check its chain fast | [make-hints](../swiftsync/README.md#make-the-hints-of-a-chain)[\*](../README.md#license) |
| hints, and a chain to check on every processor | [check-in-any-order](../swiftsync/README.md#check-where-every-coin-goes-from-the-last-block-to-the-first)[\*](../README.md#license) |
| the blocks alone, and somebody who lends the rest | [check-with-lent-coins](../swiftsync/README.md#check-a-chain-with-the-coins-of-somebody-else)[\*](../README.md#license) |

### Bitcoin: check the chain yourself

| You have | Take |
| --- | --- |
| a node, and a doubt about its disk | [validate-node-files](../validation/README.md#check-the-chain-that-a-node-keeps-on-its-disk)[\*](../README.md#license) |
| a file of blocks that somebody gave you | [validate-blocks](../validation/README.md#check-a-chain-that-somebody-gives-you)[\*](../README.md#license) |
| a node that runs all year | [validate-each-night](../validation/README.md#check-the-new-blocks-every-night)[\*](../README.md#license) |
| a backup of a node | [compare-backup](../validation/README.md#know-whether-a-backup-is-good)[\*](../README.md#license) |
| a node that you do not want to trust | [second-opinion](../validation/README.md#have-a-second-opinion-on-each-block)[\*](../README.md#license) |
| a block that you built, or that was refused | [check-candidate](../validation/README.md#check-a-block-before-you-send-it)[\*](../README.md#license) |
| headers from one source or several | [check-headers](../consensus/README.md#check-a-chain-of-headers-and-choose-between-several)[\*](../README.md#license) |
| headers that come all day long, and branches that disagree | [follow-branches](../consensus/README.md#follow-the-right-branch-when-sources-disagree)[\*](../README.md#license) |

### Bitcoin: talk to a node, and to the network

| You have | Take |
| --- | --- |
| a Bitcoin node | [watch-node](../zmtp/README.md#hear-of-blocks-and-transactions-for-days) |
| something to do at each new Bitcoin block | [run-on-block](../ipc/README.md#run-a-command-at-each-new-block) |
| a script that asks a Bitcoin node for things | [node-command](../ipc/README.md#give-any-command-to-a-node) |
| a node that must not stop without you knowing it | [node-health](../ipc/README.md#know-that-your-node-is-well) |
| a node, and a wish to know the others | [find-nodes](../p2p/README.md#find-the-nodes-of-a-network) |
| a need for the whole chain, block by block | [get-headers](../p2p/README.md#get-the-headers-of-the-whole-chain-and-keep-them) |
| a block to read, and only its hash | [fetch-block](../p2p/README.md#ask-a-node-for-one-block) |
| a screen that shows the new blocks | [watch-blocks](../p2p/README.md#see-each-new-block-as-it-comes) |
| a wallet to test, and no node | [serve-chain](../p2p/README.md#test-without-a-node) |

### Bitcoin: mining

| You have | Take |
| --- | --- |
| to understand mining, or to teach it | [mine-by-hand](../block-template/README.md#mine-a-block-by-hand)[\*](../README.md#license) |
| a wish to mine a block yourself | [solo-miner](../ipc/README.md#mine-on-the-blocks-that-a-node-prepares)[\*](../README.md#license) |
| miners who need the best block at once | [follow-work](../ipc/README.md#know-at-once-when-there-is-a-better-block-to-mine) |
| a block to fill | [fill-block](../mempool-cluster/README.md#fill-a-block-from-the-transactions-that-wait) |
| a pool, and a hundred miners to pay | [pool-payouts](../block-template/README.md#pay-a-hundred-miners-in-one-block)[\*](../README.md#license) |
| a question about the next halving | [next-halving](../consensus/README.md#show-the-next-halving)[\*](../README.md#license) |
| a question about miners who leave | [miners-leave](../consensus/README.md#see-what-happens-when-miners-leave)[\*](../README.md#license) |

## What is not here

A rate limit for each client of an API, a file locked with a password, an e-mail to send, a database that answers SQL, a folder kept the same on two computers whichever one changes, the past versions of a document, a timetable of who works when, a tunnel for a program that is not yours, the secret of a vote, that hides who chose what, a scientific format, as FITS or HDF5, the protocol of contactless cards, or that of a trade, as Modbus, DLMS or IEC 61850. Other crates do these well. Against robots that try passwords, there is [form-guard](../consensus/README.md#keep-robots-away-from-a-form)[\*](../README.md#license).

## Which one of these?

Four programs send something to many at once: [price-table](../zmtp/README.md#keep-the-same-prices-in-every-shop) keeps the same table everywhere, [sensor-hub](../zmtp/README.md#bring-the-measures-of-many-sensors-to-your-screens) gathers measures and shows them, [publish](../zmtp/README.md#tell-every-program-of-a-machine-what-just-happened) tells the programs of one machine, and [live-prices](../zstd/README.md#send-messages-as-they-come-to-those-that-you-chose) sends a stream to those that you chose.

Three share out work: [job-queue](../block-template/README.md#give-each-worker-the-best-job)[\*](../README.md#license) gives the job that is worth the most, with those that it needs before it, [share-work](../zmtp/README.md#share-a-night-of-work-between-your-computers) gives the files of a folder one by one, and [order-tasks](../mempool-cluster/README.md#know-which-task-to-do-first) writes the order for people to follow.
