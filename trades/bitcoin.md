# Bitcoin

A small chain is here to try with: nothing is spent, and most of these need no node.

**A star**: one of its crates is under the GNU AGPL. A program that holds it goes to others [with its source](../README.md#license).

| You have | Play | You see | In thirty years |
| --- | --- | --- | --- |
| a field where customers type a Bitcoin address | [payment-form](../primitives/README.md#check-an-address-that-somebody-typed) | a wrong letter is seen, and so is an address for tests | |
| orders to be paid in bitcoins | [shop-watch](../together/README.md#know-which-orders-are-paid)[\*](../README.md#license) | order 17 is paid, and order 18 lacks the fee that somebody forgot | |
| a customer who says that they paid | [was-i-paid](../consensus/README.md#know-that-you-were-paid-without-a-node)[\*](../README.md#license) | a proof of a few hundred bytes, and a payment shown twice counts once | still shows that the payment is in its block |
| a transaction that you cannot read | [read-transaction](../primitives/README.md#see-what-a-transaction-spends-and-whom-it-pays) | what it spends, whom it pays, and how much | |
| a withdrawal that is about to leave | [check-withdrawal](../script/README.md#check-a-withdrawal-before-it-leaves)[\*](../README.md#license) | it can leave; then an address that nobody asked for stops it | not made for that |
| a vault with several keys and a delay | [who-can-spend](../script/README.md#see-who-can-empty-a-vault-and-when)[\*](../README.md#license) | who opens the vault, and from what day | |
| addresses, and no idea of what they hold | [balances](../snapshot/README.md#find-what-addresses-own)[\*](../README.md#license) | what an address owns, and nobody is told that you asked | |
| something to count in the whole chain | [list-chain](../block-files/README.md#list-every-block-with-its-height) | every block with its height, its size and its transactions | |
| a node, and a doubt about its disk | [validate-node-files](../validation/README.md#check-the-chain-that-a-node-keeps-on-its-disk)[\*](../README.md#license) | every block is checked again, from the first one | |
| a wallet or a shop to test | [private-chain](../block-template/README.md#test-your-application-on-a-bitcoin-of-your-own)[\*](../README.md#license) | a chain in memory, and 101 blocks as soon as you ask | |
| mining to understand, or to teach | [mine-by-hand](../block-template/README.md#mine-a-block-by-hand)[\*](../README.md#license) | a block is found and taken, and one bitcoin too many is refused | |
| a pool, and a hundred miners to pay | [pool-payouts](../block-template/README.md#pay-a-hundred-miners-in-one-block)[\*](../README.md#license) | the reward of one block, shared by what each one did | |

More, by what you have: [payments, addresses and vaults](all.md#bitcoin-payments-addresses-and-vaults), [test your program without the real network](all.md#bitcoin-test-your-program-without-the-real-network), [the blocks of a node](all.md#bitcoin-the-blocks-of-a-node), [the coins](all.md#bitcoin-the-coins), [check the chain yourself](all.md#bitcoin-check-the-chain-yourself), [talk to a node, and to the network](all.md#bitcoin-talk-to-a-node-and-to-the-network), [mining](all.md#bitcoin-mining).

## Play it, test it, take it

Once, with [Rust](https://rustup.rs) 1.89 or later:

```sh
cargo install --git https://github.com/bitcoin-2050/cookbook cookbook
```

Then, in any folder, with the name of any example:

```sh
cookbook play payment-form
cookbook test payment-form
cookbook take payment-form
```

`play` shows it at work, in a folder that goes away. `test` plays its tests, those of what it refuses too. `take` makes a project of it, for you to change. Each builds what it needs the first time, a minute or two. On Windows, type them in Git Bash, that Git installs.

**In thirty years** says what is left the day when a large quantum computer is there: [what each rests on](../README.md#will-it-hold-against-a-quantum-computer). Where it is empty, nothing is closed or signed.

[The other trades](../README.md#what-do-you-do), or [every program](all.md), by what you have or by a word.
