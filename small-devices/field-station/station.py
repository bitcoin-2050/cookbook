"""The other end of the field station, in Python: opens the sealed messages, and prints the readings as CSV. The first two numbers of a line are the name of
the reading: the start of the station, and the place since this start. Make them the key of your table: a reading that is said again has the same name.

python3 station.py <key> <messages, one a line, in hexadecimal>

What came is kept beside the key, in the file that key_files.rs writes too: a message is taken once, today and after a restart.
"""
import contextlib
import os
import struct
import sys
import zlib

try:
    try:
        from compression import zstd
    except ImportError:
        from backports import zstd
    from cryptography.exceptions import InvalidTag
    from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
except ImportError as error:
    sys.exit(f"{error}. This is Python {sys.version.split()[0]}, in {sys.executable}. station.py takes Python 3.14 with the package "
             "cryptography, or an older one with cryptography and backports.zstd")

MAGIC = bytes.fromhex("28b52ffd")  # the four bytes of zstd that the station does not send
COLUMNS = 7
MOST_OPENED_BYTES = 16 * 1024
KEY_BYTES, NUMBER_BYTES, SEAL_BYTES, CHECK_BYTES = 32, 4, 16, 4
FROM_DEVICE, ANSWER, NEXT_KEY, FIRST_OF_A_TURN, MARK = 1, 3, 4, 6, 7  # what a key is used for, as in sealed.rs
WHEELS, POSITIONS = 8, 16  # the number of a key, read as a mileage counter


class Refused(Exception):
    """Nothing to answer: the station sends its readings again, and a stranger learns nothing."""


def check_of(content):
    """Against a disk that loses a bit, as key_files.rs does."""
    return zlib.crc32(content).to_bytes(CHECK_BYTES, "little")


def without_its_check(written, refusal):
    content, check = written[:-CHECK_BYTES], written[-CHECK_BYTES:]
    if check != check_of(content):
        sys.exit(refusal)
    return content


def nonce(use, number):
    return bytes([use]) + bytes(7) + number.to_bytes(NUMBER_BYTES, "big")


def derived(key, use):
    """Another key out of this one. Nobody goes back."""
    return ChaCha20Poly1305(key).encrypt(nonce(use, 0), bytes(KEY_BYTES), None)[:KEY_BYTES]


def position_of(number, wheel):
    return number // POSITIONS**wheel % POSITIONS


class Keys:
    """A key for each message. The first wheel holds the present one; each other one, the key of its next position, from which come all
    those that the wheels before it will hold. So a jump costs little, and nobody goes back."""

    def __init__(self, wheels, number):
        self.wheels, self.number = wheels, number

    @classmethod
    def starting_from(cls, first):
        keys = cls([first] * WHEELS, 0)
        keys.turn(WHEELS - 1, 0, 0)
        return keys

    def at(self, number):
        """The keys of a message that comes later. These do not move."""
        later = Keys(list(self.wheels), self.number)
        if number > self.number:
            wheel = max(wheel for wheel in range(WHEELS) if position_of(number, wheel) != position_of(self.number, wheel))
            later.turn(wheel, position_of(self.number, wheel) + (wheel > 0), number)
        return later

    def turn(self, wheel, position, number):
        """Turns this wheel, that holds the key of `position`, then all those before it."""
        key = self.wheels[wheel]
        for wheel in range(wheel, -1, -1):
            for _ in range(position, position_of(number, wheel)):
                key = derived(key, NEXT_KEY)
            if wheel > 0:
                self.wheels[wheel], key = derived(key, NEXT_KEY), derived(key, FIRST_OF_A_TURN)
            position = 0
        self.wheels[0], self.number = key, number


class Line:
    """The messages of one station, each opened once, however late it comes. Each has a key of its own."""

    def __init__(self, key_path):
        with open(key_path, "rb") as key_file:
            pairing_key = key_file.read()
        if len(pairing_key) == KEY_BYTES + CHECK_BYTES:  # as device-keys writes it
            pairing_key = without_its_check(pairing_key, f"{key_path}: this key was changed on the disk: take the copy that you saved")
        if len(pairing_key) != KEY_BYTES or len(set(pairing_key)) == 1:
            sys.exit(f"{key_path}: this is no key of {KEY_BYTES} bytes")
        self.path = f"{key_path}.from-device"
        self.mark = derived(pairing_key, MARK)
        self.keys = Keys.starting_from(derived(pairing_key, FROM_DEVICE))
        self.missing, self.late_keys = [], None  # the numbers that did not come, first and end, and the keys of the first one
        self.last, self.answer = b"", b""
        try:
            with open(self.path, "rb") as line_file:
                kept = without_its_check(line_file.read(), f"{self.path}: this is no key of a line")
        except FileNotFoundError:
            return
        # A station that had the same name left another mark: the line begins.
        if kept[:KEY_BYTES] == self.mark:
            self.read(kept[KEY_BYTES:])

    def open(self, message):
        """What the message holds. Write the readings down, then call `keep`, and only then send `answer`."""
        if len(message) < NUMBER_BYTES + SEAL_BYTES:
            raise Refused("cut short")
        number = int.from_bytes(message[:NUMBER_BYTES], "big")
        is_late = number < self.keys.number
        place = next((place for place, (first, end) in enumerate(self.missing) if first <= number < end), None)
        if is_late and place is None:
            raise Refused("it came already")
        keys = (self.late_keys if is_late else self.keys).at(number)
        try:
            content = ChaCha20Poly1305(keys.wheels[0]).decrypt(nonce(FROM_DEVICE, number), message[NUMBER_BYTES:], None)
        except InvalidTag:
            raise Refused("changed on the way, or not from the other end") from None
        if is_late:
            first, end = self.missing[place]
            self.missing[place:place + 1] = [(start, stop) for start, stop in ((first, number), (number + 1, end)) if start < stop]
        else:
            if number > self.keys.number:
                self.late_keys = self.late_keys if self.missing else self.keys
                self.missing.append((self.keys.number, number))
            self.keys = keys.at(number + 1)
        self.late_keys = self.late_keys.at(self.missing[0][0]) if self.missing else None
        self.last, self.answer = message, ChaCha20Poly1305(keys.wheels[0]).encrypt(nonce(ANSWER, number), b"", None)
        return content

    def keep(self):
        """Under another name, down to the disk, and then under its own: a cut of power leaves the line of before, or this one."""
        unfinished = f"{self.path}.unfinished"
        with contextlib.suppress(FileNotFoundError):
            os.remove(unfinished)  # left by a cut of power, or a link that somebody put there: the next line follows none
        with open(os.open(unfinished, os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_BINARY", 0), 0o600), "wb") as line_file:
            line = self.mark + self.to_bytes()
            line_file.write(line + check_of(line))
            line_file.flush()
            os.fsync(line_file.fileno())
        os.replace(unfinished, self.path)

    def to_bytes(self):
        numbers = [number for missing in self.missing for number in missing]
        return b"".join([
            struct.pack(">B4I", FROM_DEVICE, 1, self.keys.number, 0, 0),  # a key for one message, and no number that was given up
            *self.keys.wheels,
            struct.pack(f">{1 + len(numbers)}I", len(self.missing), *numbers),
            *(self.late_keys.wheels if self.missing else []),
            struct.pack(">I", len(self.last)), self.last, self.answer,
        ])

    def read(self, kept):
        def take(count):
            nonlocal kept
            taken, kept = kept[:count], kept[count:]
            if len(taken) < count:
                sys.exit(f"{self.path}: this is no key of a line")
            return taken

        def take_keys(number):
            return Keys([take(KEY_BYTES) for _ in range(WHEELS)], number)

        _use, _messages_per_key, number, _first, _end = struct.unpack(">B4I", take(17))
        self.keys = take_keys(number)
        count, = struct.unpack(">I", take(4))
        self.missing = [struct.unpack(">2I", take(8)) for _ in range(count)]
        self.late_keys = take_keys(self.missing[0][0]) if self.missing else None
        length, = struct.unpack(">I", take(4))
        self.last = take(length)
        self.answer = kept


def readings_of(number, content):
    """The rows of the message that has this number, each after its name."""
    since_start, after = first_number(content, "a message without a start")
    first_place, packed = first_number(after, "a message without a place")
    start = number - (since_start >> 1)
    if start < 0:
        raise Refused("a start after the message")
    is_compressed = since_start & 1
    rows = rows_of(opened_frame(packed) if is_compressed else packed)
    return [(start, place, *row) for place, row in enumerate(rows, first_place)]


def first_number(content, missing):
    """The number that numbers.rs put first, seven bits in a byte, and what comes after it."""
    end = next((place for place, byte in enumerate(content) if byte < 0x80), None)
    if end is None:
        raise Refused(missing)
    number = sum((byte & 0x7F) << 7 * place for place, byte in enumerate(content[:end + 1]))
    if number > 0xFFFF_FFFF:
        raise Refused(missing)
    return number, content[end + 1:]


def opened_frame(packed):
    """What the station compressed."""
    decompressor = zstd.ZstdDecompressor()
    try:
        opened = decompressor.decompress(MAGIC + packed, max_length=MOST_OPENED_BYTES)
    except zstd.ZstdError as error:
        raise Refused(error) from None
    if not decompressor.eof:
        raise Refused("a message that does not open whole")
    return opened


def rows_of(opened):
    """The numbers come column after column, each as what changed since the row before, seven bits in a byte: as numbers.rs writes them."""
    changes, number, shift = [], 0, 0
    for byte in opened:
        number |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:  # the last byte of this number
            number &= 0xFFFF_FFFF
            changes.append((number >> 1) ^ -(number & 1))
            number, shift = 0, 0
        elif shift > 28:
            raise Refused("a number that is too long")
    if shift > 0 or len(changes) % COLUMNS:
        raise Refused("a message with a part of a reading")
    count = len(changes) // COLUMNS
    columns = []
    for column in range(COLUMNS):
        value, values = 0, []
        for change in changes[column * count:(column + 1) * count]:
            value = as_32_bits(value + change)
            values.append(value)
        columns.append(values)
    return zip(*columns)


def as_32_bits(number):
    """Past the greatest number of 32 bits, the smallest one follows, as on the station."""
    return (number + 2**31) % 2**32 - 2**31


def main(key_path, messages_path):
    line = Line(key_path)
    with open(messages_path) as messages:
        for place, text in enumerate(messages, 1):
            try:
                message = bytes.fromhex(text)
                if message == line.last:
                    continue  # the station did not hear the answer: send it the same again, `line.answer`
                before = line.to_bytes()
                content = line.open(message)
                try:
                    readings = readings_of(int.from_bytes(message[:NUMBER_BYTES], "big"), content)
                except Refused:
                    line.read(before)  # it did not come: it opens again once this program and the station agree
                    raise
                for reading in readings:
                    print(*reading, sep=",")
                sys.stdout.flush()
                line.keep()  # and now `line.answer` may leave
            except (Refused, ValueError) as reason:
                print(f"message {place}: refused, {reason}", file=sys.stderr)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("usage: station.py <key> <messages, one a line, in hexadecimal>")
    try:
        main(*sys.argv[1:])
    except BrokenPipeError:  # whoever reads us has enough, as `head` does
        os.dup2(os.open(os.devnull, os.O_WRONLY), sys.stdout.fileno())
    except OSError as error:
        sys.exit(f"{error.filename}: {error.strerror}")
