#!/bin/sh
# Who stops a server stops all that came with it. This one goes on until the server has said everything, then ends by itself.
trap '' TERM
exec /usr/local/bin/compressed-log "$@"
