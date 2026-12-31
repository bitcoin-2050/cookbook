"""Makes the seal of a table without sealed-table, on any computer that has Python.

    python3 make_seal.py <table.csv> [lines on top] [cells that name a row] [comma|semicolon|tab|nothing]
"""
import csv
import hashlib
import io
import re
import sys
import unicodedata

SEPARATORS = ",;\t"
# Where each line is one cell: a letter that no text has.
NOTHING_BETWEEN = "\x1f"
NAMES_OF_SEPARATORS = {"comma": ",", "semicolon": ";", "tab": "\t", "nothing": NOTHING_BETWEEN}
# Excel writes it before a table, and nobody sees it.
MARK = "\ufeff"
QUOTED_CELL = '(?<![^,;\t\n\ufeff])"(?:[^"]|"")*"'
PIECE_BYTES = 9_999
# Unicode takes these letters of old names for the usual ones, and they are not the same on the screen.
OLD_FORMS = re.compile("([\uf900-\ufaff\U0002f800-\U0002fa1f])")


def composed(cell: str) -> str:
    """An accent is a part of its letter, and not a letter of its own."""
    return "".join(part if OLD_FORMS.fullmatch(part) else unicodedata.normalize("NFC", part) for part in OLD_FORMS.split(cell))


def quoted(cell: str) -> str:
    return '"' + cell.replace('"', '""') + '"' if any(letter in cell for letter in SEPARATORS + '"\r\n') else cell


def without_the_empty_end(cells: list[str]) -> list[str]:
    """Some spreadsheets write empty cells at the end of a row, and others do not."""
    while cells and not cells[-1]:
        cells = cells[:-1]
    return cells


def seal_of(rows: list[list[str]], top_count: int = 1, key_count: int = 1) -> str:
    on_top, keyed = [], []
    for row in rows:
        cells = without_the_empty_end([composed(cell) for cell in [*(cell.lstrip(MARK) for cell in row[:1]), *row[1:]]])
        text = ",".join(map(quoted, cells))
        if cells and len(on_top) < top_count:
            on_top.append(text)
        elif cells:
            key = cells[0] if key_count == 1 else ",".join(map(quoted, without_the_empty_end(cells[:key_count])))
            keyed.append((hashlib.sha256(key.encode()).digest(), text.encode()))
    keyed.append((bytes(32), "\n".join(on_top).encode()))
    sealed = hashlib.sha256()
    for key, text in sorted(keyed):
        for number, start in enumerate(range(0, len(text), PIECE_BYTES)):
            piece = b"\0" + text[start:start + PIECE_BYTES]
            length = bytes([len(piece)]) if len(piece) < 253 else b"\xfd" + len(piece).to_bytes(2, "little")
            sealed.update(key + number.to_bytes(4, "little") + (2).to_bytes(4, "little") + bytes(8) + length + piece)
    return hashlib.sha256(sealed.digest()).digest()[::-1].hex()


def separator_of(table: str, top_count: int) -> str:
    """The lines on top tell, or every line when there are none. Empty ones do not count, and what is between quotes says nothing."""
    lines = [line for line in re.sub(QUOTED_CELL, "x", table).split("\n") if line.strip("\r" + SEPARATORS)]
    told, below = "".join(lines[:top_count] if top_count else lines), "".join(lines[top_count:])
    if not any(letter in told for letter in SEPARATORS):
        if any(letter in below for letter in SEPARATORS):
            sys.exit("the lines on top do not tell what is between the cells: say it last: comma, semicolon or tab, or nothing where each line is one cell")
        return NOTHING_BETWEEN
    return max(SEPARATORS, key=told.count)


def without_marks(table: str) -> str:
    """Two tables put end to end have a mark before the first row of each. Between quotes, it is a letter."""
    return re.sub(f"(?P<start>^|\n){MARK}+|{QUOTED_CELL}", lambda found: found[0] if found["start"] is None else found["start"], table)


def rows_in(table: str, separator: str) -> list[list[str]]:
    csv.field_size_limit(len(table) + 1)
    return [row for row in csv.reader(io.StringIO(table, newline=""), delimiter=separator, strict=True) if any(row)]


def refuse_a_piece_of_a_row(counts: list[int], top_count: int) -> None:
    """Without quotes around it, a text of several lines is cut: two rows could exchange the ends of theirs, and the seal would be the same."""
    most = max(counts, default=0)
    for number, (above, below) in enumerate(zip(counts, counts[1:])):
        if most > 1 and number >= top_count - 1 and above + below <= most + 1:
            sys.exit(f"row {number + 2} may be a piece of the one above: put a text of several lines between quotes")


if __name__ == "__main__":
    if not 2 <= len(sys.argv) <= 5:
        sys.exit(__doc__)
    said = sys.argv[2:]
    separator = NAMES_OF_SEPARATORS.get(said[-1]) if said else None
    counts = [int(word) for word in (said[:-1] if separator else said)]
    top_count, key_count = (counts + [1, 1][len(counts):])[:2]
    with open(sys.argv[1], encoding="utf-8", newline="") as file:
        # An end of line in a cell is that of Linux, whatever the computer that saved the table.
        table = without_marks(re.sub("\r+\n", "\n", file.read()))
    rows = rows_in(table, separator or separator_of(table, top_count))
    refuse_a_piece_of_a_row([len(row) for row in rows], top_count)
    print(seal_of(rows, top_count, key_count))
