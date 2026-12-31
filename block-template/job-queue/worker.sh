#!/bin/sh
# A worker: asks for a job, does it, says so, and starts again. Change the address, and the names of the two keys.
queue() { job-queue ask queue.example:7400 ana.secret queue.public "$@"; }
while true; do
    if ! job=$(queue next); then
        sleep 10 # nothing is ready, or the queue does not answer
        continue
    fi
    if ./run-job "$job"; then
        for pause in 0 5 15 30 60; do # the queue may be away for a moment: do not do it again for this
            sleep $pause
            queue done "$job" && break
        done
    else
        queue again "$job"
        sleep 60 # it may be the disk, or the network: give it some time
    fi
done
