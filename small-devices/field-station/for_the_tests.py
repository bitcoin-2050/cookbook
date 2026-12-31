"""Plays station.py on any Python, for the tests: what it lacks is played here. The cipher is written from RFC 8439, slowly, and the messages were
opened by the crate.

python3 for_the_tests.py <opened> station <key> <messages>    `opened`: each frame of zstd and what it holds, in hexadecimal
python3 for_the_tests.py <opened> rows                        the readings of each line of the standard input, in hexadecimal
"""
import os
import runpy
import struct
import sys
import types


class InvalidTag(Exception):
    pass


def turned(number, bits):
    return (number << bits | number >> 32 - bits) & 0xFFFF_FFFF


def block(key, counter, nonce):
    """RFC 8439, 2.3."""
    start = [0x61707865, 0x3320646E, 0x79622D32, 0x6B206574, *struct.unpack("<8I", key), counter, *struct.unpack("<3I", nonce)]
    state = list(start)
    rows = [(0, 4, 8, 12), (1, 5, 9, 13), (2, 6, 10, 14), (3, 7, 11, 15), (0, 5, 10, 15), (1, 6, 11, 12), (2, 7, 8, 13), (3, 4, 9, 14)]
    for a, b, c, d in rows * 10:
        for first, second, third, bits in ((a, b, d, 16), (c, d, b, 12), (a, b, d, 8), (c, d, b, 7)):
            state[first] = (state[first] + state[second]) & 0xFFFF_FFFF
            state[third] = turned(state[third] ^ state[first], bits)
    return struct.pack("<16I", *((one + other) & 0xFFFF_FFFF for one, other in zip(state, start)))


class ChaCha20Poly1305:
    def __init__(self, key):
        self.key = key

    def stream(self, nonce, content):
        blocks = b"".join(block(self.key, 1 + place, nonce) for place in range((len(content) + 63) // 64))
        return bytes(one ^ other for one, other in zip(content, blocks))

    def tag(self, nonce, sealed):
        """RFC 8439, 2.5 and 2.8, without additional data."""
        first = block(self.key, 0, nonce)
        r, s = int.from_bytes(first[:16], "little") & 0x0FFFFFFC0FFFFFFC0FFFFFFC0FFFFFFF, int.from_bytes(first[16:32], "little")
        whole = sealed + bytes(-len(sealed) % 16) + struct.pack("<2Q", 0, len(sealed))
        sum_ = 0
        for start in range(0, len(whole), 16):
            sum_ = (sum_ + int.from_bytes(whole[start:start + 16] + b"\1", "little")) * r % (2**130 - 5)
        return ((sum_ + s) % 2**128).to_bytes(16, "little")

    def encrypt(self, nonce, content, _additional):
        sealed = self.stream(nonce, content)
        return sealed + self.tag(nonce, sealed)

    def decrypt(self, nonce, sealed, _additional):
        sealed, tag = sealed[:-16], sealed[-16:]
        if tag != self.tag(nonce, sealed):
            raise InvalidTag
        return self.stream(nonce, sealed)


class ZstdDecompressor:
    opened: dict[str, str] = {}
    eof = True

    def decompress(self, frame, max_length):
        return bytes.fromhex(self.opened[frame.hex()])[:max_length]


def play(name, **parts):
    """A module of this name, with these parts, when the true one is not there."""
    try:
        __import__(name)
    except ImportError:
        for end in (place for place, letter in enumerate(name + ".") if letter == "."):
            sys.modules.setdefault(name[:end], types.ModuleType(name[:end]))
        vars(sys.modules[name]).update(parts)
        parent, _, child = name.rpartition(".")
        setattr(sys.modules[parent], child, sys.modules[name])


if __name__ == "__main__":
    opened_path, what, *arguments = sys.argv[1:]
    with open(opened_path) as opened:
        ZstdDecompressor.opened = dict(line.rstrip("\n").split(" ") for line in opened)
    play("compression.zstd", ZstdDecompressor=ZstdDecompressor, ZstdError=ValueError)
    play("cryptography.exceptions", InvalidTag=InvalidTag)
    play("cryptography.hazmat.primitives.ciphers.aead", ChaCha20Poly1305=ChaCha20Poly1305)
    station = os.path.join(os.path.dirname(os.path.abspath(__file__)), "station.py")
    sys.argv = [station, *arguments]
    played = runpy.run_path(station, run_name="__main__" if what == "station" else "station")
    if what == "rows":
        for line in sys.stdin:
            try:
                print(" ".join(",".join(map(str, row)) for row in played["rows_of"](bytes.fromhex(line))))
            except played["Refused"]:
                print("refused")
