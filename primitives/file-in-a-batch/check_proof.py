"""Checks a proof of file-in-a-batch without file-in-a-batch, on any computer that has Python.

    python3 check_proof.py <file> <proof> <published line>
"""
import hashlib
import sys

TITLE = "a proof that a file was in a sealed batch, version 1"
MARK = b"a file of a sealed batch\n"


def twice(content: bytes) -> bytes:
    return hashlib.sha256(hashlib.sha256(content).digest()).digest()


def was_in_the_batch(content: bytes, proof: str, published: str) -> bool:
    title, salt, place, *others = [line.strip() for line in proof.splitlines() if line.strip()]
    if title != TITLE:
        raise ValueError("this is not a proof")
    position, count = map(int, place.split())
    here = twice(MARK + bytes.fromhex(salt) + position.to_bytes(4, "big") + count.to_bytes(4, "big") + content)
    for other in others:
        # The line and the hashes of the proof are written with their last byte first. The salt is not.
        beside = bytes.fromhex(other)[::-1]
        # An even place is on the left of the other one, and an odd place on its right.
        here = twice(beside + here) if position % 2 else twice(here + beside)
        position //= 2
    return position == 0 and here[::-1].hex() == published.strip().lower()


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    with open(sys.argv[1], "rb") as file, open(sys.argv[2], encoding="utf-8") as proof:
        is_right = was_in_the_batch(file.read(), proof.read(), sys.argv[3])
    print("it was in the batch, exactly as it is" if is_right else "it was not in this batch, or it has changed, or this is not its proof")
    sys.exit(0 if is_right else 1)
