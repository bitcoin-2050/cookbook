#!/bin/sh
# Gives the saved blocks to the new node, which copies them. Nothing is removed: do it yourself, once the node is at the last block of the network.
saved=/mnt/new/rescued
node=/mnt/new/node
program=/usr/local/bin/my-node
chain=main

if ! [ -e "$saved/blk00000.dat" ]; then
    echo "$saved: no saved blocks are there"
    exit 1
fi
# When the names of the files do not fit in one command, `xargs` starts the node again with the others: so the node stays in front, whatever its `bitcoin.conf` says.
printf -- '-loadblock=%s\0' "$saved"/blk*.dat |
    xargs -0 "$program" -datadir="$node" -chain="$chain" -networkactive=0 -listen=0 -daemon=0 -daemonwait=0 -stopafterblockimport
