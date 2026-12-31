# Talk to the nodes of Bitcoin: six programs with p2p

The headers of the chain, a block, the addresses of the other nodes: these programs ask the nodes of Bitcoin for them in their own language, or play a node for a wallet that you test. They speak with the crate [`bitcoin2050-p2p`](https://github.com/bitcoin-2050/p2p).

Two programs of yours have something to say to each other, and nothing to do with Bitcoin? [Another page](../private-line/README.md) is for them.

**Its speed**: `p2p` reads the headers of blocks 4.3× faster than `bitcoin` on ARM, and 1.5× on x86-64. It encrypts and opens the connection of the nodes 2.1× faster than `bip324`, and 2.4× on x86-64. [All the measures](#the-crate-beside-two-others).

**Against a quantum computer**: this connection does not resist one. It is that of the nodes of Bitcoin, and it carries what everybody may read. A call of [`private-line`](../private-line/README.md#what-a-quantum-computer-would-see) is made to resist.

## Before you start

**You want one of them alone?** [`cookbook take fetch-block`](../README.md#take-one-home) makes a project of it, ready to run, in a folder of yours. What follows is to try them all, in the book.

Build the programs, once. It takes a minute, and a C compiler: the crate `p2p` has a small part in C. `sudo apt install build-essential` on Debian or Ubuntu, `xcode-select --install` on a Mac, the Build Tools of Visual Studio on Windows.

```sh
git clone https://github.com/bitcoin-2050/cookbook
cd cookbook
cargo build --release -p cookbook-p2p
export PATH="$PWD/target/release:$PATH"
```

From here on, each one is called by its name, as any other command: `fetch-block`, `serve-chain`. On Windows, type all of this in Git Bash, that Git installs. Everything runs in the folder of the cookbook, which has files to try in `sample`. `regtest` is a Bitcoin network for tests, made of machines of yours: with a node of the real one, say `mainnet`.

## What do you have?

| You have | Take |
| --- | --- |
| a wallet to test, and no node | [serve-chain](#test-without-a-node) |
| a block to read, and only its hash | [fetch-block](#ask-a-node-for-one-block) |
| a need for the whole chain, block by block | [get-headers](#get-the-headers-of-the-whole-chain-and-keep-them) |
| a screen that shows the new blocks | [watch-blocks](#see-each-new-block-as-it-comes) |
| a node, and a wish to know the others | [find-nodes](#find-the-nodes-of-a-network) |
| two programs that do not understand each other | [record-messages](#see-what-two-nodes-say-to-each-other) |

## From your own program

The recipes below are each a file to copy, and the same three things are given to all of them:

- **The network**: `Network::Regtest`, or `Network::Mainnet`. When it is a word that somebody types, `network_called("regtest")?`, of [networks.rs](shared/networks.rs).
- **The address of a node**: `"127.0.0.1:18444".parse()?`. When it may be a name, `node_at("my-node.example:8333")?`, of [nodes.rs](shared/nodes.rs).
- **The node**, once it has answered: `call_node(address, network, &me, PATIENCE)?`, where `me` is the name that it reads, `LocalNode::client(UserAgent::new(b"/my-program:1.0/".to_vec())?)`.

## The crate beside two others

| | The crate | The other | |
| --- | ---: | ---: | ---: |
| write 2,000 headers of blocks | **65.5 µs** | 321 µs, `bitcoin` | 4.9× faster |
| read 2,000 headers | **76.6 µs** | 327 µs, `bitcoin` | 4.3× faster |
| encrypt 1 MiB, and open it | **1.8 ms** | 3.7 ms, `bip324` | 2.1× faster |
| encrypt 250 bytes, and open them | **1.2 µs** | 1.3 µs, `bip324` | 1.08× faster |

One thread of a 64-bit ARM processor. The README of the crate has the same lines on an x86-64 one. `cargo bench`, in the folder of [the crate](https://github.com/bitcoin-2050/p2p), measures it again.

## Test without a node

![A program plays the node with the blocks of a file, so the test of a wallet gives the same answer every day.](serve-chain/cover.svg)

**The situation.** You are writing a wallet or an explorer. It needs a node that answers, and always the same thing: with a true one, the blocks of this morning are not those of yesterday, and your test fails for no reason. This program plays the node, with the blocks of a file.

![A program plays the node: it gives the blocks of a file, so your wallet can be tried without one.](serve-chain/drawing.svg)

### Try it

```sh
serve-chain 127.0.0.1:18444 regtest sample/blocks.hex
```

It says `block 112 on 127.0.0.1:18444`. It starts ten blocks before the end of the file, and has a new one every five seconds, which it announces. Leave it there: the recipes that follow call it, from another terminal.

### In your project

**In one command:** [`cookbook add serve-chain`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates**, for your tests:

```sh
cargo add --dev bitcoin2050-p2p bitcoin2050-primitives
```

**2. Copy [chain.rs](serve-chain/chain.rs) in your folder `src`**, for your tests alone: write `#[cfg(test)]`, then `mod chain;`, at the top of your `main.rs`. `Chain::new` takes the blocks, how many are still to come, and the time between two: with `Duration::ZERO`, all of them are there at once. To see what your program does with a node that behaves badly, change its answers here: another block, half a chain, or nothing.

```rust
let answer = match self.height_of(BlockHash::from_hash(entry.hash)) {
    Some(height) => {
        NetworkMessage::Block(Box::new(self.blocks[height].clone()))
    }
    None => NetworkMessage::NotFound(InventoryList::new(vec![*entry])?),
};
```

**3. Start it in a test**, on a port that the system chooses, and give its address to your program:

```rust,ignore
use std::net::{SocketAddr, TcpListener};
use std::thread;
use std::time::Duration;

use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::network::Network;

use crate::chain::{Chain, read_blocks};

/// A node for one caller, that has the blocks of `src/blocks.hex`.
fn node() -> SocketAddr {
    let blocks = read_blocks(include_str!("blocks.hex"), Network::Regtest).unwrap();
    let chain = Chain::new(blocks, 0, Duration::ZERO);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let settings = ConnectionSettings::new(Network::Regtest, Duration::from_secs(30));
        let caller = PeerConnection::accept(&listener, &settings).unwrap();
        chain.serve(caller).ok(); // how they leave is no matter here
    });
    address
}
```

The blocks of the book are in [sample/blocks.hex](../sample/blocks.hex). [main.rs](serve-chain/main.rs) gives a thread to each caller.

### Good to know

- For blocks of your own, write one a line, from block 0 on, as `getblock <hash> 0` gives them.
- It checks nothing of what it serves, and answers whoever calls. So it listens on this computer alone, unless you add `--from-anywhere`.

## Ask a node for one block

![A customer says that the payment is in a block; you ask any node for this block, and see it yourself.](fetch-block/cover.svg)

**The situation.** A customer says "I paid, it is in this block", and gives you its hash. You have no node, and a site that shows blocks would know which one you look at. Any node of the network that keeps the block gives it, to anybody.

![You have a hash; any node gives the block, and it is checked when it comes.](fetch-block/drawing.svg)

### Try it

With [serve-chain](#test-without-a-node) in another terminal:

```sh
fetch-block 127.0.0.1:18444 regtest 6b5bab13355004ccc1586b5cbf3e1ed5c282185c3f6224a3538ab642d84978de
```

Each transaction comes with what it pays:

```text
block 6b5bab13355004ccc1586b5cbf3e1ed5c282185c3f6224a3538ab642d84978de, after 0961d09a985c0256d7bd9ceabda6dabd3fe1ee825f8545e6a17ef187223e7532
b3d530b806c3377dda4cd186f06bdab744f9581c5e3b84a9f8a41e1086c74ddd
    50.00000000 BTC
    0.00000000 BTC
```

### In your project

**In one command:** [`cookbook add fetch-block`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-p2p bitcoin2050-primitives
```

**2. Copy [fetch.rs](fetch-block/fetch.rs) in your folder `src`.** This is the whole of it:

```rust
use std::net::SocketAddr;
use std::time::Duration;

use bitcoin2050_p2p::client::{call_node, fetch_block};
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::{LocalNode, SessionError};
use bitcoin2050_primitives::{Block, BlockHash};
```
```rust
/// Asks the node for the block of this hash. What it sends is checked: another block, or a transaction that was changed, is an error.
/// Whether the block is in the chain, and valid, is not known.
pub fn block_from(
    address: SocketAddr,
    network: Network,
    hash: BlockHash,
    patience: Duration,
) -> Result<Block, SessionError> {
    let software = UserAgent::new(b"/my-explorer:0.1/".to_vec());
    let me = LocalNode::client(software.map_err(SessionError::OwnMessage)?);
    let mut node = call_node(address, network, &me, patience)?;
    fetch_block(&mut node, hash, patience)
}
```

At the top of your `main.rs`:

```rust,ignore
mod fetch;

use std::time::Duration;

use bitcoin2050_p2p::network::Network;
use bitcoin2050_primitives::BlockHash;

use fetch::block_from;

const PATIENCE: Duration = Duration::from_secs(30);
```

**3. Call it** with the address of a node, [its network](#from-your-own-program) and the hash:

```rust,ignore
let hash: BlockHash = "00000000000000000002a7c4c1e48d76c5a37902165a270156b7a8d72728a054".parse()?;
let block = block_from("127.0.0.1:8333".parse()?, Network::Mainnet, hash, PATIENCE)?;
println!("{} transactions", block.transactions.len());
```

The whole program is in [main.rs](fetch-block/main.rs).

### Good to know

- You need not trust the node: what comes is the block of that hash, with all its transactions, or an error.
- That does not say that the block is in the chain. [The headers](#get-the-headers-of-the-whole-chain-and-keep-them) do.
- A node that no longer has the block often says nothing: after thirty seconds, call another one. [find-nodes](#find-the-nodes-of-a-network) gives some.

## Get the headers of the whole chain, and keep them

![Eighty megabytes say which block follows which, where the whole chain is seven hundred gigabytes.](get-headers/cover.svg)

**The situation.** Your program needs to know which block is at height 800,000, or how many are on top of a payment. The whole chain is 700 GB. Its headers, 80 bytes for each block, are 80 MB: they say which block follows which, and carry the work that it took to make each.

![The headers of the whole chain, 80 bytes each, are fetched once, then only the new ones.](get-headers/drawing.svg)

### Try it

With [serve-chain](#test-without-a-node) in another terminal, twice, ten seconds apart:

```sh
get-headers 127.0.0.1:18444 regtest headers.dat
```

The second time, only the new ones are asked for:

```text
112 new headers
height 112, 1007e1a62e7db6b2161b99297f924cc84a61fb6ea8918e71ceea865fc2fa4031
2 new headers
height 114, 5f0dabd1958813f34d2ed4a3e9a37ba4ba3732a5a48fcf9eb41adad268c314e1
```

`serve-chain` has given its ten new blocks in fifty seconds. After that you read `0 new headers`: stop it, remove `headers.dat`, start it again, and call at once.

### In your project

**In one command:** [`cookbook add get-headers`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-p2p bitcoin2050-primitives
```

**2. Copy [headers.rs](get-headers/headers.rs) and [held_file.rs](../zstd/shared/held_file.rs) in your folder `src`.** `Headers::open` reads the file and checks it, `sync` asks a node for what follows, and `keep_up_to` adds it to the file.

At the top of your `main.rs`:

```rust,ignore
mod headers;
mod held_file;

use std::path::Path;
use std::time::Duration;

use bitcoin2050_p2p::client::call_node;
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::LocalNode;

use headers::Headers;

const PATIENCE: Duration = Duration::from_secs(60);
```

**3. Call it.** `headers.dat` is where the headers stay, and `127.0.0.1:8333` is [the address of a node](#from-your-own-program):

```rust,ignore
let mut headers = Headers::open(Path::new("headers.dat"), Network::Mainnet)?;
let me = LocalNode::client(UserAgent::new(b"/my-headers:0.1/".to_vec())?);
let mut node = call_node("127.0.0.1:8333".parse()?, Network::Mainnet, &me, PATIENCE)?;
headers.sync(&mut node)?;
headers.keep_up_to(headers.chain.tip_height())?;
println!("height {}, {}", headers.kept_height(), headers.chain.tip_hash());
```

Then `headers.chain.hash_at(800_000)` is the hash of that block. The whole program is in [main.rs](get-headers/main.rs).

### Good to know

- When another branch has more work, it takes the place of ours, and the program says how many headers were lost.
- A power cut in the middle of a write costs nothing: what is whole stays, and the rest is asked for again. A second program on the same file is told to wait: that is what the empty file beside, that ends in `.lock`, is for.
- A disk that changes a header is seen at the next start: "this file is damaged". Delete it, and all is asked for again.
- Each header must carry the work that it claims. Before money depends on it, ask too for the difficulty that the network wants: `Headers::with_check` takes a check of yours, and [shop-watch](../together/README.md#know-which-orders-are-paid) has one to copy.

## See each new block as it comes

![The screen of the office was off for the weekend, and on Monday it shows every block that came meanwhile.](watch-blocks/cover.svg)

**The situation.** A screen on the wall of your office shows each block of the network. Or your program must look into each one for a payment. The node restarts, your computer sleeps, the line is cut: on Monday morning, not one block of the weekend may be missing.

![Each new block of the network is shown as it comes, and those that came while you were away too.](watch-blocks/drawing.svg)

### Try it

With [serve-chain](#test-without-a-node) in another terminal:

```sh
watch-blocks 127.0.0.1:18444 regtest watched.dat
```

It says what the node is, then each block with its height and what its miner earned:

```text
/my-test-node:0.1/, height 112
113 643fcf553d9d89d42492de7e284a9e2143f118b49fe32d400cc0d7425ac0a1eb, transactions: 3, for its miner: 50.00005640 BTC
114 5f0dabd1958813f34d2ed4a3e9a37ba4ba3732a5a48fcf9eb41adad268c314e1, transactions: 3, for its miner: 50.00004200 BTC
```

Stop it, wait ten seconds, start it again: the blocks that came meanwhile are shown first. Nothing comes any more? `serve-chain` has given its ten new blocks: stop both, remove `watched.dat`, and start them again.

### In your project

**In one command:** [`cookbook add watch-blocks`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crates.**

```sh
cargo add bitcoin2050-p2p bitcoin2050-primitives
```

**2. Copy three files in your folder `src`**: [headers.rs](get-headers/headers.rs), the one of the recipe above, and [watch.rs](watch-blocks/watch.rs). They need [held_file.rs](../zstd/shared/held_file.rs) too. The file of the headers ends at the last block that you were told. So whatever stops the program, it goes on from there. When another branch won, the file says so before you hear of it, and forgets it once you have:

```rust
if headers.has_lost_blocks() {
    let above = headers.kept_height();
    tell(News::Replaced { above })?;
    headers.keep_up_to(above)?; // they have heard it: the file forgets those blocks too
}
```
```rust
for height in headers.kept_height() + 1..=tip_height {
    let hash = headers.chain.hash_at(height).ok_or("a header is missing")?;
    let block = Box::new(fetch_block(node, hash, patience)?);
    tell(News::Block { height, block })?;
    headers.keep_up_to(height)?;
}
```

At the top of your `main.rs`:

```rust,ignore
mod headers;
mod held_file;
mod watch;

use std::path::Path;
use std::time::Duration;

use bitcoin2050_p2p::client::call_node;
use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::LocalNode;

use headers::Headers;
use watch::{News, Watcher, watch};

const PATIENCE: Duration = Duration::from_secs(60);
```

**3. Say what to do with a block.** `watch` gives you each one, and two pieces of news that you should not miss: `Replaced`, when another branch won and some blocks count no more, and `TooOld`, when the node no longer has what came while you were away. The watcher has the file of the headers:

```rust,ignore
let headers = Headers::open(Path::new("headers.dat"), Network::Mainnet)?;
let mut watcher = Watcher::new(headers);
let me = LocalNode::client(UserAgent::new(b"/my-monitor:0.1/".to_vec())?);
let mut node = call_node("127.0.0.1:8333".parse()?, Network::Mainnet, &me, PATIENCE)?;
watch(&mut node, &mut watcher, PATIENCE, |news| {
    match news {
        News::Block { height, block } => println!("{height}: {} payments", block.transactions.len()),
        News::Replaced { above } => println!("the blocks above {above} count no more"),
        News::TooOld { up_to } => println!("this node no longer has the blocks up to {up_to}"),
    }
    Ok(())
})?;
```

`watch` ends when the node hangs up: call it again, as [main.rs](watch-blocks/main.rs) does.

Return an error from there, when your database is full for example, and the same news is told again the next time, a block or `Replaced`.

### Good to know

- Stopped just after a piece of news was told, the program may tell it once more. Never less than once. So write each block under its height, in place of what you have there and above: no payment is counted twice, nor stays after its block lost its place.
- The first time, no block is told: the file, `watched.dat` here, is made once the program knows where the chain is. Give a name that does not exist yet, since an empty file means that you have seen block 0 alone.
- The file is damaged or lost? Without it, the program begins again as the first time, and what came meanwhile is not told. When yours writes down the height of the last block that it has, give that height to `Watcher::after(headers, height)`, in place of `Watcher::new(headers)`: it goes on from there, and tells the last ten blocks again. So does the program with a height at the end, `watch-blocks 127.0.0.1:8333 mainnet watched.dat 870000`; a damaged file says which one its last block was.
- A node that is away is called again after a second, then two, four, and a minute at most.
- The first time, it gets the headers of the whole chain: a minute on the main network, and 100 MB of memory from then on.

## Find the nodes of a network

![The usual node is off tonight, and the program calls the others whose addresses it was given.](find-nodes/cover.svg)

**The situation.** Your program calls one node, always the same, and that one is off tonight. There are thousands of others, and each knows some of their addresses.

![You ask one node for the addresses that it knows, then those, and so on.](find-nodes/drawing.svg)

### Try it

With [serve-chain](#test-without-a-node) in another terminal:

```sh
find-nodes 127.0.0.1:18444 regtest 10
```

A line comes for each node that answers, with what it says of itself:

```text
127.0.0.1:18444 /my-test-node:0.1/ height 112, 0 ms
nodes that answered: 1
```

It ends ten seconds later: this node gives no address, and the program waits that long for them. On a test network you have one node. On the main one, give the address of a node that you know, `mainnet` and 100: most addresses lead nowhere, so it calls thirty-two at a time.

### In your project

**In one command:** [`cookbook add find-nodes`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-p2p
```

**2. Copy [explore.rs](find-nodes/explore.rs) in your folder `src`.** `explore` gives you each node as soon as it answers, and stops when you have enough. Anyone can put any address in these lists, that of your printer too, in one of its many ways of writing: `192.168.1.20` is `::ffff:192.168.1.20` as well. So only addresses of the internet are called, and none of your own house. A `regtest` network is made of machines of yours, and all of them are called:

```rust
pub fn may_call(&self, address: SocketAddr) -> bool {
    self.network == Network::Regtest
        || (is_on_the_internet(address.ip()) && !self.is_in_this_house(address.ip()))
}
```

At the top of your `main.rs`:

```rust,ignore
mod explore;

use std::time::Duration;

use bitcoin2050_p2p::message::UserAgent;
use bitcoin2050_p2p::network::Network;
use bitcoin2050_p2p::session::LocalNode;

use explore::explore;

const PATIENCE: Duration = Duration::from_secs(10);
```

**3. Call it** with the first address, how many you want, [who you are](#from-your-own-program), and what to do with each:

```rust,ignore
let me = LocalNode::client(UserAgent::new(b"/my-map:0.1/".to_vec())?);
let first = "127.0.0.1:8333".parse()?;
let count = explore(first, Network::Mainnet, 20, &me, PATIENCE, |node| {
    println!("{} {} height {}", node.address, node.software, node.height);
});
println!("{count} nodes answered");
```

The whole program is in [main.rs](find-nodes/main.rs).

### Good to know

- Nothing proves what a node says of itself, its name nor its height.
- A node may put in its name what erases a screen: `to_display_text` shows `�` in the place of each such character.
- Keep the addresses that answered in a file, and start from them the next time.

## See what two nodes say to each other

![A program between a wallet and a node shows what each one says, and you see which side is wrong.](record-messages/cover.svg)

**The situation.** Your wallet gets no block, and you do not know which side is wrong. A tool that watches the network shows encrypted bytes. Put this program between the two, and read the conversation.

![The program stands between two nodes, and shows everything that they say.](record-messages/drawing.svg)

### Try it

With [serve-chain](#test-without-a-node) in one terminal, and this in another:

```sh
record-messages 127.0.0.1:18445 127.0.0.1:18444 regtest
```

In a third one, call it in place of the node:

```sh
fetch-block 127.0.0.1:18445 regtest 6b5bab13355004ccc1586b5cbf3e1ed5c282185c3f6224a3538ab642d84978de
```

Everything passes, and is shown with its time:

```text
   0.000 call 1 -> version: /my-explorer:0.1/, height 0
   0.008 call 1 <- version: /my-test-node:0.1/, height 114
   0.011 call 1 <- wtxidrelay: 0 bytes
   0.011 call 1 <- sendaddrv2: 0 bytes
   0.011 call 1 <- verack: 0 bytes
   0.013 call 1 -> wtxidrelay: 0 bytes
   0.015 call 1 -> sendaddrv2: 0 bytes
   0.015 call 1 -> verack: 0 bytes
   0.015 call 1 -> sendheaders: 0 bytes
   0.016 call 1 -> getdata: 6b5bab13355004ccc1586b5cbf3e1ed5c282185c3f6224a3538ab642d84978de
   0.018 call 1 <- sendheaders: 0 bytes
   0.020 call 1 <- block: 6b5bab13355004ccc1586b5cbf3e1ed5c282185c3f6224a3538ab642d84978de, 1 transaction
   0.024 call 1 is over
```

### In your project

**In one command:** [`cookbook add record-messages`](../README.md#take-one-home), in the folder of your project, copies the files, adds the crates and tells you the line that takes the place of the `mod` lines at the top of your `main.rs`: keep the `use` lines that the page shows there. Then go to the step that calls it, and run your program with `cargo run --release`: several times as fast. The same by hand, step by step:

**1. Add the crate.**

```sh
cargo add bitcoin2050-p2p
```

**2. Copy [relay.rs](record-messages/relay.rs) in your folder `src`.** There are two connections, one with each side, and each has its own keys. Nodes talk to strangers, and do not mind:

```rust
let first = caller.receive()?;
see(Way::ToTheNode, &first);
let mut node = reach(node, settings, caller.transport_kind(), &first)?;
```

At the top of your `main.rs`:

```rust,ignore
mod relay;

use std::net::TcpListener;
use std::time::Duration;

use bitcoin2050_p2p::connection::{ConnectionSettings, PeerConnection};
use bitcoin2050_p2p::network::Network;

use relay::{line_for, pass_on};
```

**3. Call `pass_on`** with a function that is given each message, to write them in a file or to count them. This takes one caller, and passes on what they say to the node:

```rust,ignore
let settings = ConnectionSettings::new(Network::Mainnet, Duration::from_secs(60));
let listener = TcpListener::bind("127.0.0.1:7000")?;
let caller = PeerConnection::accept(&listener, &settings)?;
pass_on(caller, "127.0.0.1:8333".parse()?, &settings, |way, said| {
    println!("{}", line_for(way, said));
})?;
```

[main.rs](record-messages/main.rs) does it for each caller, in a thread of its own.

### Good to know

- That is what somebody in the middle does. Between two programs of yours that know the key of each other, it stops at the second message: see [private-line](../private-line/README.md#let-two-programs-of-yours-talk-and-nobody-else).
- A node that knows the older protocol alone hangs up on an encrypted call. It is then called again in the older one, as your wallet does without this program: what works without it works with it.
- A message is held for five thousandths of a second at most.
- It answers whoever calls, so it listens on this computer alone, unless you add `--from-anywhere`.
