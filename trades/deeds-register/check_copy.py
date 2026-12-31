"""Checks an act against its certified copy, for the day when nobody has the first program any more.

    python3 check_copy.py <act> <copy> [<the line that was published on that day>]

It needs nothing but SHA-256, and does not check the signature of the office: anybody can make a copy that says "mill-road". What
nobody can make is a line that was published years ago. Without it, compare by yourself.
"""
import hashlib
import sys


def twice(content: bytes) -> bytes:
    return hashlib.sha256(hashlib.sha256(content).digest()).digest()


act = open(sys.argv[1], "rb").read()
title, page, _, salt, place, *beside = open(sys.argv[2], encoding="ascii").read().split("\n")
position, count = (int(number) for number in place.split())
found = twice(b"a file of a sealed batch\n" + bytes.fromhex(salt) + position.to_bytes(4, "big") + count.to_bytes(4, "big") + act)
for digits in filter(None, beside):
    other = bytes.fromhex(digits)[::-1]
    found = twice(other + found if position % 2 else found + other)
    position //= 2
# The page is a text of eight lines, then its signature.
kind, office, number, before, day, acts, line = bytes.fromhex(page).split(b"\n")[:7]
if line.decode() != "line " + found[::-1].hex():
    sys.exit("this is not the act of this copy")
if len(sys.argv) > 3 and line.decode() != "line " + sys.argv[3]:
    sys.exit("this is not the line that was published: another office made this copy")
if len(sys.argv) == 3:
    print("the signature is not checked: is this the line that the office published on that day?", file=sys.stderr)
print(f"{day.decode()} by {office.decode()}, page {number.decode()}, {line.decode()}")
