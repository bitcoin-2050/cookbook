#!/bin/sh
# /usr/local/bin/keep-my-logs, on the first server.
set -eu
logs=/var/log/shop
keep_logs=/usr/local/bin/keep-logs
lists=$(mktemp -d)
trap 'rm -r "$lists"' EXIT

# Which of these logs does that server have and keep? Its name, then its own share.
ask() {
    ssh "$1" "$keep_logs" "$logs" "$2" show < "$lists/mine" > "$lists/$1"
}

"$keep_logs" "$logs" 4:0,1 > "$lists/mine"
ask web-2 4:1,2
ask web-3 4:2,3
ask web-4 4:3,0
"$keep_logs" "$logs" 4:0,1 delete "$lists/web-2" "$lists/web-3" "$lists/web-4"
