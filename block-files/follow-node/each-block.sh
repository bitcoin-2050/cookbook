#!/bin/sh
# Calls a command of yours for each block that comes or goes. Stopped at any moment, it goes on from there.
set -e
touch last-line
follow-node ~/.bitcoin/blocks mainnet 1 $(cat last-line) | while read -r sign height hash; do
    case $sign in
    +) until ./block-came "$height" "$hash"; do sleep 10; done ;;
    -) until ./block-went "$height" "$hash"; do sleep 10; done ;;
    esac
    # Under another name first, and down to the disk: a cut of power never leaves half a line.
    echo "$sign $height $hash" > last-line.new
    sync last-line.new
    mv last-line.new last-line
done
exit 1 # it ends only when something is wrong, and `follow-node` has said what
