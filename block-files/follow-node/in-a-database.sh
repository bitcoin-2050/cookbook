#!/bin/sh
# Keeps the list of the blocks in the database of a shop. The change and the line that asked for it are written together, or not at all.
set -e
sqlite3 shop.db "CREATE TABLE IF NOT EXISTS chain (height INTEGER PRIMARY KEY, hash TEXT);
                 CREATE TABLE IF NOT EXISTS last_line (line TEXT)"
last=$(sqlite3 shop.db "SELECT line FROM last_line")
follow-node ~/.bitcoin/blocks mainnet 1 $last | while read -r sign height hash; do
    case $sign in
    at) change="" ;;
    +) change="INSERT INTO chain VALUES ($height, '$hash');" ;; # and your orders
    -) change="DELETE FROM chain WHERE height = $height;" ;;    # and your orders, the other way
    esac
    until sqlite3 shop.db "BEGIN; $change DELETE FROM last_line;
                           INSERT INTO last_line VALUES ('$sign $height $hash'); COMMIT"; do
        sleep 10
    done
done
exit 1 # it ends only when something is wrong, and `follow-node` has said what
