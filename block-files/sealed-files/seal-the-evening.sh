#!/bin/sh
# Adds the photos of the day to the register, and signs its last seal. Each program has its whole path: `cron` looks in /usr/bin and in /bin alone.
cd /home/me/site || exit 1
# A seal that is signed is never written over.
set -C
evening=seals/$(date +%F-%H%M%S)
photos=photos/$(date +%F)
added=0
if [ -d "$photos" ]; then
    /usr/local/bin/sealed-files register add "$photos"
    added=$?
else
    echo "no photo today: there is no folder $photos"
fi
/usr/local/bin/sealed-files register list | tail -1 > "$evening.txt"
# No seal, no file: an empty one would look like an evening that is sealed.
if [ ! -s "$evening.txt" ]; then
    rm "$evening.txt"
    exit 1
fi
/usr/local/bin/sign-files sign /home/me/keys/my.secret "$evening.txt" "$evening.sig" || exit 1
# What was added is signed. A photo that is missing, or that changed, is still a failure.
exit $added
