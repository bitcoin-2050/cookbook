"""Reads a register of sealed-files without sealed-files, on any computer that has Python, and computes every seal again.

    python3 read_register.py <register> [seal]
"""
import hashlib
import struct
import sys
from datetime import datetime, timezone
from pathlib import Path

HEADER_BYTES = 80
# What would write a line of its own, hide the next words, or turn them round.
ORDERS = {*range(0x20), *range(0x7F, 0xA0), 0x200E, 0x200F, *range(0x2028, 0x202F), *range(0x2066, 0x206A)}
SHORT_ORDERS = {"\t": "\\t", "\n": "\\n", "\r": "\\r"}


def sha256(data: bytes) -> bytes:
    return hashlib.sha256(data).digest()


def pages(register: bytes):
    """The time, the seal, the fingerprint and the name of each page. The seal of the page before is in each."""
    place, last_seal = 0, bytes(32)
    while place < len(register):
        mark, length = struct.unpack_from("<4sI", register, place)
        page = register[place + 8:place + 8 + length]
        if mark != b"SEAL" or len(page) != length:
            sys.exit(f"the page at byte {place} was cut, or is no page")
        header, body = page[:HEADER_BYTES], page[HEADER_BYTES:]
        _version, seal_before, hash_of_body, time, _bits, _nonce = struct.unpack("<i32s32sIII", header)
        if seal_before != last_seal or hash_of_body != sha256(body):
            sys.exit(f"the page at byte {place} was changed, or one before it")
        last_seal = sha256(sha256(header))
        yield time, last_seal, body[:32], body[32:].decode()
        place += 8 + length


def on_one_line(name: str) -> str:
    """The name as `sealed-files` shows it."""
    return "".join(SHORT_ORDERS.get(sign, f"\\u{{{ord(sign):x}}}") if ord(sign) in ORDERS else sign for sign in name)


def main(register: str, wanted: str = "") -> int:
    seals = []
    for time, seal, fingerprint, name in pages(Path(register).read_bytes()):
        path = Path(register).parent / name
        is_the_same = path.is_file() and sha256(path.read_bytes()) == fingerprint
        # A seal is written from its last byte to its first one, as the hashes of Bitcoin are.
        seals.append(seal[::-1].hex())
        day = datetime.fromtimestamp(time, timezone.utc).strftime("%Y-%m-%dT%H:%MZ")
        print(day, seals[-1], on_one_line(name) + ("" if is_the_same else ": CHANGED"))
    if wanted and wanted not in seals:
        sys.exit("this seal is not in the register")
    return 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
