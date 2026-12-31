#!/usr/bin/env python3
"""How fast the programs of this book are, on your computer. It makes files to work on, plays each program and the usual tool beside it, five
times each, and prints the middle time.

    python3 speed.py                  every page
    python3 speed.py zstd primitives  these pages
    python3 speed.py --json           for another program
    python3 speed.py --self-test      what this file is checked with

It builds the programs that are not there yet. It needs 10 GB of disk, in `speed-files` beside it, that it leaves there for the next time. Remove the folder when you are done.
"""
import argparse
import hashlib
import json
import os
import random
import re
import shutil
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import time
import unittest
import unittest.mock
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import NamedTuple

BOOK = Path(__file__).resolve().parent
FILES = BOOK / "speed-files"
ROUNDS = 5
"""Seconds that a server has to make its keys and to open its door."""
TIME_TO_LISTEN = 2.0
SEED = 2050
"""The program of a Bitcoin node, to compare with it: `NODE=/where/it/is python3 speed.py validation`."""
NODE = os.environ.get("NODE", "")
"""How the name of a program ends that does the work of a page and that of a rival: `ipc-speeds`, in `ipc/speeds`. The book is built without it."""
WITH_A_RIVAL = "-speeds"


class Measure(NamedTuple):
    page: str
    """What it does, in the words of the table."""
    says: str
    command: str
    """How much one run treats, and of what: 100, `MB`."""
    amount: float
    unit: str
    """The files that it needs, by the function that makes them."""
    needs: tuple[Callable[[], None], ...] = ()
    """What puts things back before each run. It is not timed."""
    before: str = ""
    """The usual tool for the same work, and its name in the table."""
    usual: str = ""
    usual_name: str = ""
    """What the program answers when all went well: 1 for one that found a difference, as `diff` does."""
    answer: int = 0
    """The program at the other end of the line. It starts before the clock, and stops after it."""
    server: str = ""
    """What the usual way calls that not every computer has. Without one of them, its place in the table stays empty."""
    usual_needs: tuple[str, ...] = ()


def once(name: str) -> Path | None:
    """The place of a file that is not there yet."""
    path = FILES / name
    return None if path.exists() else path


def drawn(name: str) -> random.Random:
    return random.Random(f"{SEED} {name}")


def log() -> None:
    """A million lines like those of a web server, 46 MB."""
    if not (path := once("access.log")):
        return
    draw, now = drawn("log"), 1_767_225_600
    with path.open("w") as file:
        for _ in range(1_000_000):
            now += draw.randrange(1, 60)
            stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(now))
            page = draw.choice((f"/products/{draw.randrange(500)}", f"/images/{draw.randrange(400)}.png", "/cart", "/", f"/search?q={draw.choice(WORDS)}"))
            verb, status = ("POST", 500) if draw.random() < 0.0001 else ("GET", draw.choice((200, 200, 200, 304, 404)))
            print(f"{stamp} {verb} {page} {status} {draw.randrange(3, 400)} ms", file=file)


WORDS = tuple("carpet lamp chair table mirror vase shelf clock blanket cushion basket frame stool bench candle rug drawer kettle bowl plate".split())


def folder() -> None:
    """Five thousand files, 250 MB: texts, and pictures that do not get smaller. One in ten is there twice."""
    if not (path := once("folder")):
        return
    draw, last = drawn("folder"), b""
    for number in range(5_000):
        place = path / f"{number % 50:02}"
        place.mkdir(parents=True, exist_ok=True)
        size = int(draw.triangular(1_000, 150_000, 1_000))
        if number % 10 == 9:
            content = last
        elif number % 2:
            content = draw.randbytes(size)
        else:
            content = (" ".join(draw.choice(WORDS) for _ in range(size // 6)) + "\n").encode()
        last = content
        (place / f"{number:05}.{'png' if number % 2 else 'txt'}").write_bytes(content)


def tables() -> None:
    """A million orders, twice, in two orders of the lines: the second lacks ten of them, and has ten of its own."""
    if not (path := once("one.csv")):
        return
    draw = drawn("tables")
    rows = [f"{number},{draw.choice(WORDS)},{draw.randrange(100, 90_000)}" for number in range(1_000_000)]
    path.write_text("order,thing,cents\n" + "\n".join(rows) + "\n")
    changed = rows[10:] + [f"{number},lamp,1" for number in range(2_000_000, 2_000_010)]
    draw.shuffle(changed)
    (FILES / "other.csv").write_text("order,thing,cents\n" + "\n".join(changed) + "\n")


# The same seal in any order of the rows, and whatever stands between the cells: the rows are written in one form, sorted, kept and hashed.
SEAL_IN_PYTHON = """
import csv, hashlib, io
with open("one.csv", newline="") as table:
    titles, *rows = csv.reader(table)
rows.sort()
plain = io.StringIO()
csv.writer(plain).writerows([titles, *rows])
plain = plain.getvalue().encode()
with open("one.plain", "wb") as file:
    file.write(plain)
print(hashlib.sha256(plain).hexdigest())
"""


def events() -> None:
    """A million events, a third of them seen before."""
    if not (path := once("events")):
        return
    draw = drawn("events")
    path.write_text("".join(f"event-{draw.randrange(1_200_000):016x}\n" for _ in range(1_000_000)))


def large() -> None:
    """A gigabyte that does not get smaller: a film."""
    if not (path := once("film.mp4")):
        return
    draw = drawn("film")
    with path.open("wb") as file:
        for _ in range(1_000):
            file.write(draw.randbytes(1_000_000))


# The cipher that `spread-file` uses, without the seal of each piece: the sums say what changed.
A_PASSWORD_OF_OPENSSL = "-chacha20 -pbkdf2 -pass file:password-of-openssl"


def a_password() -> None:
    if path := once("password-of-openssl"):
        path.write_text(f"{drawn('password').randbytes(32).hex()}\n")


def a_film_in_parts() -> None:
    """The film in three places, and one copy of it by the usual tool."""
    large()
    a_password()
    if once("kept-a"):
        play("spread-file cut film.mp4 kept.key kept-a kept-b kept-c")
    if once("kept.film") and shutil.which("openssl"):
        play(f"openssl enc {A_PASSWORD_OF_OPENSSL} -in film.mp4 -out kept.film")


def numbers() -> None:
    """Two lists of a million numbers, a tenth of them in both."""
    for seed, name in enumerate(("one", "other")):
        if once(f"{name}.numbers"):
            play(f"shared-ids example {name}.numbers {seed}")


def keys() -> None:
    if once("sign.secret"):
        play("sign-files keygen sign.secret sign.public")


def ssh_key() -> None:
    if once("ssh.key"):
        play("ssh-keygen -q -t ed25519 -N '' -f ssh.key")


def signatures() -> None:
    """The same digest, signed with each scheme."""
    for scheme in ("short-shrincs", "shrincs", "slh-dsa-128s", "ml-dsa-44", "ed25519"):
        if once(f"{scheme}.signed"):
            play(f"shrincs-speeds make {scheme} {scheme}.signed")


def packed_log() -> None:
    log()
    if once("access.log.zst"):
        play("compress-files pack 9 access.log")


def year() -> None:
    """The same log, cut in parts that open alone."""
    log()
    if once("year.zst"):
        play("hour-of-a-log pack access.log year.zst")


def index() -> None:
    folder()
    if once("every-word.index"):
        play("search-files index folder every-word.index")


def readings() -> None:
    """Twenty thousand readings of a sensor, signed."""
    if not once("gauges"):
        return
    (FILES / "readings").write_text("".join(f"{number} {20 + number % 7}.{number % 10}\n" for number in range(20_000)))
    play("signed-readings new-fleet gauges && signed-readings list gauges 100 && signed-readings key gauges 7 && "
         "signed-readings sign gauges/sensor-7.secret 7 readings gauges.log")


def parts() -> None:
    """A million parts of a catalogue, and the folder where one is found."""
    if once("parts.csv"):
        play("load-parts example parts.csv 1000000")
    if once("parts"):
        play("load-parts load parts.csv parts")


def meters() -> None:
    """Two million rows, each named by 32 bytes that look like a hash, for the crate and for RocksDB."""
    for store in ("crate", "rocksdb"):
        if once(f"meters-{store}"):
            play(f"utxo-store-speeds load {store} meters-{store} 2000000")


ROWS_IN_A_ROUND, ROUNDS_OF_METERS, BYTES_OF_A_NAME = 6_000, 100, 32


def meters_in_sqlite() -> None:
    """As many rows in a table of SQLite, and the names of those that each round renews, in the order that it likes best."""
    if not (path := once("meters.sqlite")):
        return
    names = [hashlib.sha256(f"meter {number}".encode()).digest() for number in range(2_000_000)]
    draw = drawn("meters")
    (FILES / "meters.rounds").write_bytes(b"".join(name for _ in range(ROUNDS_OF_METERS) for name in sorted(draw.sample(names, ROWS_IN_A_ROUND))))
    unfinished = path.with_suffix(".unfinished")
    unfinished.unlink(missing_ok=True)
    table = sqlite3.connect(unfinished)
    table.execute("create table meters(name blob primary key, number integer, text blob) without rowid")
    table.executemany("insert into meters values (?, ?, ?)", ((name, place, name[:24]) for place, name in enumerate(sorted(names))))
    table.commit()
    table.close()
    unfinished.rename(path)


# Each round is one transaction, that is on the disk when `commit` comes back: on macOS, that takes `fullfsync`.
RENEW_IN_SQLITE = f"""
import sqlite3
names = open("meters.rounds", "rb").read()
table = sqlite3.connect("meters.sqlite", isolation_level=None)
for choice in ("journal_mode=wal", "synchronous=full", "fullfsync=1", "cache_size=-65536"):
    table.execute(f"pragma {{choice}}")
for first in range(0, len(names), {ROWS_IN_A_ROUND * BYTES_OF_A_NAME}):
    renewed = [(names[place:place + {BYTES_OF_A_NAME}],) for place in range(first, first + {ROWS_IN_A_ROUND * BYTES_OF_A_NAME}, {BYTES_OF_A_NAME})]
    table.execute("begin immediate")
    assert table.executemany("update meters set number = number + 1 where name = ?", renewed).rowcount == {ROWS_IN_A_ROUND}
    table.execute("commit")
"""


def tasks() -> None:
    """Three thousand tasks. Each needs at most three of those before it."""
    if not (path := once("tasks.csv")):
        return
    draw = drawn("tasks")
    with path.open("w") as file:
        print("task,worth,days,needs", file=file)
        for number in range(3_000):
            needs = {draw.randrange(max(0, number - 1_000), number) for _ in range(draw.randrange(4))} if number else set()
            print(f"task-{number},{draw.randrange(1_000)},{draw.randrange(1, 20)},{';'.join(f'task-{need}' for need in sorted(needs))}", file=file)


def a_night_of_jobs() -> None:
    """Twenty thousand jobs, by five: one that the three next need, and one that needs these three."""
    if not (path := once("night.jobs")):
        return
    draw = drawn("jobs")
    with path.open("w") as file:
        for night in range(4_000):
            for number, needs in enumerate(((), (0,), (0,), (0,), (1, 2, 3))):
                print(f"job-{night}-{number} {draw.randrange(100)} {draw.randrange(1, 300)}", *(f"job-{night}-{need}" for need in needs), file=file)


# The best job whose needs are done, in a table with an index for this question: each job counts what it still waits for. The table does not see that
# a job is worth more because others wait for it.
QUEUE_IN_SQLITE = """
import sqlite3
table = sqlite3.connect(":memory:")
table.executescript("create table jobs(id integer primary key, name text unique, rate real, waits_for integer, state integer default 0);"
                    "create table needs(need integer, job integer); create index who_needs on needs(need);"
                    "create index best on jobs(state, waits_for, rate desc, id)")
for line in open("night.jobs"):
    name, worth, seconds, *needs = line.split()
    job = table.execute("insert into jobs(name, rate, waits_for) values (?, ?, ?)", (name, int(worth) / int(seconds), len(needs))).lastrowid
    for need in needs:
        table.execute("insert into needs select id, ? from jobs where name = ?", (job, need))
while found := table.execute("select id, name from jobs where state = 0 and waits_for = 0 order by rate desc, id limit 1").fetchone():
    table.execute("update jobs set state = 1 where id = ?", found[:1])
    table.execute("update jobs set state = 2 where name = ?", found[1:])
    table.execute("update jobs set waits_for = waits_for - 1 where id in (select job from needs where need = ?)", found[:1])
"""


def headers() -> None:
    """Fifty thousand blocks of a chain made here, and their headers alone."""
    if once("chain.hex"):
        # The simulator begins after the first block, which is the same for everybody.
        play("chain-simulator 50000 chain.hex && (head -1 ../sample/headers.hex; cut -c1-160 chain.hex) > headers.hex")


def a_register() -> None:
    """The register of the five thousand files, its last seal, and the list of `sha256sum`."""
    folder()
    if once("sealed.seal"):
        play("rm -f sealed.register && sealed-files sealed.register add folder && sealed-files sealed.register list | tail -1 | cut -d ' ' -f 2 > last && "
             "find folder -type f -exec sha256sum {} + > sealed.sums && mv last sealed.seal")


def a_node() -> None:
    """The files of a node that holds the same fifty thousand blocks, 60 MB, and these blocks with the first one."""
    headers()
    if not (path := once("node")):
        return
    lines = [(BOOK / "sample/blocks.hex").read_text().split(maxsplit=1)[0], *(FILES / "chain.hex").read_text().split()]
    (FILES / "whole-chain.hex").write_text("\n".join(lines) + "\n")
    path.mkdir()
    with (path / "blk00000.dat").open("wb") as file:
        for block in map(bytes.fromhex, lines):
            file.write(bytes.fromhex("fabfb5da") + len(block).to_bytes(4, "little") + block)


def kept_blocks() -> None:
    a_node()
    if once("kept.archive"):
        play("one-file add kept.archive whole-chain.hex")


def a_short_node() -> None:
    """The same for ten thousand blocks: a node takes some twenty seconds to go through them."""
    a_node()
    if not (path := once("short-node")):
        return
    path.mkdir()
    lines = (FILES / "whole-chain.hex").read_text().split()[:10_001]
    with (path / "blk00000.dat").open("wb") as file:
        for block in map(bytes.fromhex, lines):
            file.write(bytes.fromhex("fabfb5da") + len(block).to_bytes(4, "little") + block)


def two_friends() -> None:
    if once("friends"):
        play("mkdir friends && send-file new-keys ana && send-file new-keys ben && cp ana.public friends")


def a_shop() -> None:
    if once("shop"):
        play("mkdir shop && private-line new-keys warehouse && private-line new-keys till && cp till.public shop && echo 'blue mug: 12' > stock.txt")


def a_machine() -> None:
    if once("machines"):
        play("collect-logs new-key machines web")


HEAR_WITH_LIBZMQ = "hear-with-libzmq"


def libzmq() -> None:
    """What `zmtp-speeds hear` does, with the library in C, where it is there."""
    if not once(HEAR_WITH_LIBZMQ):
        return
    command = f"cc -O3 ../zmtp/speeds/src/hear.c $(pkg-config --cflags --libs libzmq || echo -lzmq) -o {HEAR_WITH_LIBZMQ}"
    if subprocess.run(["sh", "-c", command], cwd=FILES, check=False, capture_output=True).returncode:
        print("libzmq is not here: `apt install libzmq3-dev`, or `brew install zeromq`", file=sys.stderr)


def backup_key() -> None:
    if once("backup.secret"):
        play("safe-backup new-key backup.secret backup.public && safe-backup new-lock backup.lock")


def openssl_keys() -> None:
    """What signs and locks in the usual way: a key on the curve P-256, and a password."""
    if once("p256.pem") and shutil.which("openssl"):
        play("openssl rand -hex 32 > password && openssl ecparam -name prime256v1 -genkey -noout -out p256.pem")


def a_log_to_ask() -> None:
    log()
    # Nobody else may write where a socket is, and some systems let a group write in what one makes.
    FILES.chmod(0o755)


def a_signed_log() -> None:
    """The log, signed on P-521 by this book and by OpenSSL. Both sign its SHA-256."""
    log()
    if once("log.public"):
        play("sign-messages keygen log.secret log.public && sign-messages sign-file log.secret access.log log.signature")
    if once("openssl.signature"):
        play("openssl ecparam -name secp521r1 -genkey -noout -out openssl.secret && openssl ec -in openssl.secret -pubout -out openssl.public && "
             "openssl dgst -sha256 -sign openssl.secret -out openssl.signature access.log")


"""For the file of OpenSSL alone, which hides nothing here."""
A_KEY_OF_OPENSSL = f"-aes-256-ctr -K {'5a' * 32} -iv {'00' * 16}"


def a_black_box() -> None:
    """The chip of a machine after ten minutes, 1 MB, and the log that it holds, 4 MB, as gzip and OpenSSL keep it."""
    if once("crash.bin"):
        play("flight-recorder fly machine.key crash.bin && flight-recorder read machine.key crash.bin flight.log && "
             f"gzip -c flight.log | openssl enc -e {A_KEY_OF_OPENSSL} -out flight.log.gz.aes")


MEASURES = (
    Measure("zstd", "compress a log of 46 MB, all processors", "compress-files pack 9 access.log", 46, "MB", (log,), "rm -f access.log.zst", "gzip -k access.log", "gzip"),
    Measure("zstd", "find a line in a compressed log of 46 MB", 'search-logs "POST /cart 500" access.log.zst', 46, "MB", (packed_log,), "", 'gzip -dc access.log.gz | grep "POST /cart 500"', "gzip and grep"),
    Measure("zstd", "a folder of 5,000 files, 250 MB, in one archive", "tar-archive create folder folder.tar.zst", 250, "MB", (folder,), "rm -f folder.tar.zst folder.tgz", "tar -czf folder.tgz folder", "tar and gzip"),
    Measure("zstd", "the same log, both on all processors and at level 9", "compress-files pack 9 access.log", 46, "MB", (log,), "rm -f access.log.zst usual.zst", "zstd -q -T0 -9 access.log -o usual.zst", "the `zstd` program", usual_needs=("zstd",)),
    Measure("zstd", "find an hour in the log of a year, a million lines", "hour-of-a-log show year.zst 2026-07-14T10 2026-07-14T11", 1, "hour", (year,), "", 'gzip -dc access.log.gz | grep "^2026-07-14T10"', "gzip and grep"),
    Measure("primitives", "the fingerprint of 5,000 files, 250 MB", "folder-fingerprints save folder folder.list", 250, "MB", (folder,), "rm -f folder.list", "find folder -type f -exec sha256sum {} +", "sha256sum"),
    Measure("primitives", "the same, with `sha256sum` on every processor too", "folder-fingerprints save folder folder.list", 250, "MB", (folder,), "rm -f folder.list",
            'find folder -type f -print0 | xargs -0 -n 256 -P "$(getconf _NPROCESSORS_ONLN)" sha256sum', "xargs and sha256sum"),
    Measure("primitives", "the same, with `md5sum`, that many deliveries still come with", "folder-fingerprints save folder folder.list", 250, "MB", (folder,), "rm -f folder.list",
            "find folder -type f -exec md5sum {} +", "md5sum", usual_needs=("md5sum",)),
    Measure("primitives", "find the files that are there twice, among 5,000", "find-duplicates folder", 5_000, "files", (folder,)),
    Measure("obfuscation", "a film of 1 GB, masked for the disk", "serve-videos add videos film.mp4", 1_000, "MB", (large,), "rm -rf videos copy.mp4", "cp film.mp4 copy.mp4", "cp, without a mask"),
    Measure("compact-encoding", "find a word in 5,000 files, once their index is made", "search-files find every-word.index carpet", 5_000, "files", (index,), "", "git grep --no-index -lw carpet -- folder", "git grep"),
    Measure("compact-encoding", "make this index, 250 MB of texts and pictures", "search-files index folder every-word.index", 5_000, "files", (index,)),
    Measure("compact-encoding", "the numbers that two texts of a million share, from the texts to the answer", "shared-ids pack one.numbers one.ids && shared-ids pack other.numbers other.ids && shared-ids both one.ids other.ids", 2_000_000, "numbers", (numbers,), "rm -f one.ids other.ids", "sort one.numbers > one.sorted; sort other.numbers > other.sorted; comm -12 one.sorted other.sorted", "sort and comm"),
    Measure("swiftsync", "compare two tables of a million rows, in any order", "compare-tables one.csv other.csv", 2_000_000, "rows", (tables,), "", "sort one.csv > one.sorted; sort other.csv > other.sorted; comm -3 one.sorted other.sorted", "sort and comm", 1),
    Measure("swiftsync", "the same, beside a database", "compare-tables one.csv other.csv", 2_000_000, "rows", (tables,), "",
            'sqlite3 :memory: ".mode csv" ".import one.csv one" ".import other.csv other" "select * from one except select * from other; select * from other except select * from one"', "sqlite3 and EXCEPT", 1, usual_needs=("sqlite3",)),
    Measure("snapshot", "seal a table of a million rows", "sealed-table save one.csv one.sealed", 1_000_000, "rows", (tables,), "rm -f one.sealed one.plain", f"python3 -c '{SEAL_IN_PYTHON}'", "the csv and hashlib of Python"),
    # `sync` on their side: `spread-file` too ends once all is on the disk.
    Measure("partial-archives", "a film of 1 GB, encrypted, written in two places out of three, and read again", "spread-file cut film.mp4 film.key part-a part-b part-c", 1_000, "MB", (large, a_password), "rm -rf film.key part-a part-b part-c one two film.sums && mkdir one two",
            f"openssl enc {A_PASSWORD_OF_OPENSSL} -in film.mp4 -out one/film && cp one/film two && sync one/film two/film && sha256sum one/film two/film > film.sums", "openssl, cp and sha256sum", usual_needs=("openssl", "sha256sum")),
    Measure("partial-archives", "give the film back, with one of the three places lost", "spread-file restore back.mp4 kept.key kept-a kept-c", 1_000, "MB", (a_film_in_parts,), "rm -rf back.mp4 other.mp4 part-a part-b part-c one two",
            f"sha256sum kept.film && openssl enc -d {A_PASSWORD_OF_OPENSSL} -in kept.film -out other.mp4 && sync other.mp4", "sha256sum and openssl", usual_needs=("openssl", "sha256sum")),
    Measure("utxo-store", "load a table of a million rows", "load-parts load parts.csv parts-again", 1_000_000, "rows", (parts,), "rm -rf parts-again"),
    Measure("utxo-store", "open it, and find one row among a million", "load-parts find parts P-0777777", 1, "row", (parts,), "", 'grep "^P-0777777," parts.csv', "grep"),
    Measure("utxo-store", "leave out those seen before, of a million events", "seen-before seen events", 1_000_000, "events", (events,), "rm -rf seen", "awk '!seen[$0]++' events", "awk, that forgets"),
    Measure("utxo-store", "renew 6,000 rows out of 2 million, a hundred times, each time on the disk before the next", "utxo-store-speeds renew crate meters-crate 100", 600_000, "rows", (meters,), "", "utxo-store-speeds renew rocksdb meters-rocksdb 100", "RocksDB"),
    Measure("utxo-store", "the same, beside a table of SQLite", "utxo-store-speeds renew crate meters-crate 100", 600_000, "rows", (meters, meters_in_sqlite), "", f"python3 -c '{RENEW_IN_SQLITE}'", "SQLite, from Python"),
    Measure("utxo-store", "load 10 million rows that are in order, on every processor", "utxo-store-speeds load crate loaded 10000000", 10_000_000, "rows", (), "rm -rf loaded", "utxo-store-speeds load rocksdb-batches loaded 10000000", "RocksDB, given a thousand rows at a time"),
    Measure("utxo-store", "the same, beside the other way of RocksDB", "utxo-store-speeds load crate loaded 10000000", 10_000_000, "rows", (), "rm -rf loaded", "utxo-store-speeds load rocksdb loaded 10000000", "RocksDB, given whole tables made apart"),
    Measure("private-line", "send a film of 1 GB to another program, encrypted", "send-file send 127.0.0.1:27181 ana.secret ben.public film.mp4", 1_000, "MB", (large, two_friends), "rm -rf inbox", server="send-file receive 127.0.0.1:27181 ben.secret friends inbox"),
    Measure("private-line", "start a program that calls another, proves who calls, asks, and hears the answer", "private-line ask 127.0.0.1:27182 till.secret warehouse.public 'blue mug'", 1, "call", (a_shop,), server="private-line warehouse 127.0.0.1:27182 warehouse.secret shop stock.txt"),
    Measure("private-line", "the same the first time of the day, when the program signs its keys", "private-line ask 127.0.0.1:27182 till.secret warehouse.public 'blue mug'", 1, "call", (a_shop,), "rm -f till.day-*.secret", server="private-line warehouse 127.0.0.1:27182 warehouse.secret shop stock.txt"),
    Measure("zmtp", "bring a log of 46 MB to another program, encrypted, each 256 KB written down to the disk", "collect-logs send 127.0.0.1:27183 machines/web.key access.log > sent & sender=$!; until grep -q 'are there' sent; do sleep 0.01; done; kill $sender", 46, "MB", (log, a_machine), "rm -rf all-logs sent", server="collect-logs collect 127.0.0.1:27183 machines all-logs"),
    Measure("zmtp", "hear 5 million messages of 32 bytes from another program", "zmtp-speeds hear 127.0.0.1:27186 32 5000000", 5_000_000, "messages", (libzmq,), "", f"./{HEAR_WITH_LIBZMQ} 127.0.0.1:27186 32 5000000", "libzmq, in C", server="zmtp-speeds say 127.0.0.1:27186 32 5000000", usual_needs=(str(FILES / HEAR_WITH_LIBZMQ),)),
    Measure("zmtp", "hear a million messages of 1 KB from another program", "zmtp-speeds hear 127.0.0.1:27187 1024 1000000", 1_000_000, "messages", (libzmq,), "", f"./{HEAR_WITH_LIBZMQ} 127.0.0.1:27187 1024 1000000", "libzmq, in C", server="zmtp-speeds say 127.0.0.1:27187 1024 1000000", usual_needs=(str(FILES / HEAR_WITH_LIBZMQ),)),
    Measure("mempool-cluster", "put 3,000 tasks in order", "order-tasks tasks.csv", 3_000, "tasks", (tasks,)),
    Measure("consensus", "check a chain of 50,000 headers", "check-headers regtest headers.hex", 50_000, "headers", (headers,)),
    Measure("block-template", "send 20,000 jobs that need one another to a queue, give each of them, and hear that it is done", "block-template-speeds night.jobs", 20_000, "jobs", (a_night_of_jobs,), "", f"python3 -c '{QUEUE_IN_SQLITE}'", "a table of SQLite, from Python"),
    Measure("block-template", "mine 50,000 blocks in memory, for tests", "chain-simulator 50000 again.hex", 50_000, "blocks", (), "rm -f again.hex"),
    Measure("block-files", "put 5,000 files, 250 MB, in a register", "sealed-files evening.register add folder", 250, "MB", (folder,), "rm -f evening.register evening.register.lock", "find folder -type f -exec sha256sum {} + > folder.sums", "sha256sum, that holds no page to the others"),
    Measure("block-files", "check these 5,000 files", "sealed-files sealed.register check $(cat sealed.seal)", 250, "MB", (a_register,), "", "sha256sum -c sealed.sums", "sha256sum"),
    Measure("block-files", "read 50,000 blocks of a node, 60 MB, in the order of the chain", "list-chain node regtest", 60, "MB", (a_node,)),
    Measure("block-files", "find a text in 50,000 blocks, 60 MB", "search-chain node regtest carpet", 60, "MB", (a_node,), answer=1),
    Measure("ipc", "find an hour in a log of a million lines, 46 MB, that another program holds", "ask-table find table.sock 2026-07-14T10", 1, "question", (a_log_to_ask,), "", 'grep "^2026-07-14T10" access.log', "grep", server="ask-table serve table.sock access.log"),
    Measure("ipc", "give 3,000 pieces of a film, 64 KB each, to another program, and have them back", "ipc-speeds crate file 65536 3000", 3_000, "calls", (), "", "ipc-speeds json file 65536 3000", "a line of JSON for each"),
    Measure("ipc", "ask another program 40,000 short questions, 32 letters each, and hear the answers", "ipc-speeds crate text 32 40000", 40_000, "calls", (), "", "ipc-speeds json text 32 40000", "a line of JSON for each"),
    Measure("validation", "check a chain of 50,000 blocks of five transactions, every rule and every script", "validate-node-files node regtest", 50_000, "blocks", (a_node,)),
    Measure("validation", "the same for 10,000 blocks, beside a node that reads its files again", "validate-node-files short-node regtest", 10_000, "blocks", (a_short_node,),
            "rm -rf again && mkdir -p again/regtest/blocks && cp short-node/blk00000.dat again/regtest/blocks",
            NODE and '"$NODE" -regtest -datadir="$PWD/again" -reindex -assumevalid=0 -stopafterblockimport -connect=0 -listen=0 -server=0 -printtoconsole=0',
            "the node, that writes its coins too"),
    Measure("script", "pick lines of a log by the rule of a user, among a million", """user-rules 'path "/cart" EQUAL status 500 NUMEQUAL BOOLAND' access.log""", 1_000_000, "lines", (log,), "", """awk '$3 == "/cart" && $4 == 500' access.log""", "awk"),
    Measure("together", "a backup of 250 MB: packed, signed and locked", "safe-backup save backup.secret folder backup.tar.zst first backup.lock", 250, "MB", (folder, backup_key), "rm -f backup.tar.zst folder.tgz", "tar -czf folder.tgz folder", "tar and gzip, neither signed nor locked"),
    Measure("together", "the same, against the usual tools that sign and lock too", "safe-backup save backup.secret folder backup.tar.zst first backup.lock", 250, "MB", (folder, backup_key, openssl_keys), "rm -f backup.tar.zst folder.locked folder.signature",
            "tar -cf - folder | zstd -q -T0 -9 --long | openssl enc -aes-256-ctr -pbkdf2 -pass file:password -out folder.locked && openssl dgst -sha256 -sign p256.pem -out folder.signature folder.locked",
            "tar, zstd on all processors, AES and ECDSA", usual_needs=("zstd", "openssl")),
    Measure("block-codec", "put 50,000 small blocks in one archive, each checked to its last signature", "one-file add chain.archive whole-chain.hex", 50_000, "blocks", (a_node,), "rm -f chain.archive chain.archive.lock"),
    Measure("block-codec", "read them all again, and check them", "one-file check kept.archive", 50_000, "blocks", (kept_blocks,)),
    Measure("shrincs", "sign a file", "sign-files sign sign.secret access.log access.signature", 1, "signature", (log, keys, ssh_key), "rm -f access.signature access.log.sig", "ssh-keygen -q -Y sign -f ssh.key -n file access.log", "ssh-keygen and Ed25519"),
    Measure("shrincs", "sign a folder of 5,000 files, 250 MB", "signed-folder sign sign.secret folder folder.signed", 250, "MB", (folder, keys), "rm -f folder.signed"),
    Measure("p521-schnorr", "check the signature of a log of 46 MB", "sign-messages verify-file log.public access.log log.signature", 46, "MB", (a_signed_log,), "", "openssl dgst -sha256 -verify openssl.public -signature openssl.signature access.log", "openssl, ECDSA on P-521"),
    Measure("shrincs", "check 20,000 short signatures, of a key that counts them", "shrincs-speeds check short-shrincs.signed 20000", 20_000, "signatures", (signatures,), "", "shrincs-speeds check ed25519.signed 20000", "Ed25519"),
    Measure("shrincs", "check 5,000 signatures made without a count", "shrincs-speeds check shrincs.signed 5000", 5_000, "signatures", (signatures,), "", "shrincs-speeds check slh-dsa-128s.signed 5000", "SLH-DSA-SHA2-128s"),
    Measure("shrincs", "the same 5,000, beside a scheme on lattices", "shrincs-speeds check shrincs.signed 5000", 5_000, "signatures", (signatures,), "", "shrincs-speeds check ml-dsa-44.signed 5000", "ML-DSA-44"),
    Measure("shrincs", "make a key, and five signatures without a count", "shrincs-speeds sign shrincs 5", 5, "signatures", (), "", "shrincs-speeds sign slh-dsa-128s 5", "SLH-DSA-SHA2-128s"),
    Measure("shrincs", "the same key and signatures, beside a scheme on lattices", "shrincs-speeds sign shrincs 5", 5, "signatures", (), "", "shrincs-speeds sign ml-dsa-44 5", "ML-DSA-44"),
    Measure("p521-schnorr", "check 20,000 readings, each signed", "signed-readings check gauges/sensors gauges.log last-numbers", 20_000, "signatures", (readings,), "rm -f last-numbers"),
    Measure("small-devices", "read the log of a black box, 4 MB, from its chip of 1 MB, sealed", "flight-recorder read machine.key crash.bin again.log", 4.3, "MB", (a_black_box,), "rm -f again.log", f"openssl enc -d {A_KEY_OF_OPENSSL} -in flight.log.gz.aes | gzip -dc > again.log", "openssl and gzip, that see no change"),
)


def programs() -> Path:
    return Path(os.environ.get("CARGO_TARGET_DIR", BOOK / "target")) / "release"


def environment() -> dict[str, str]:
    # Without the last one, the `tar` of macOS spends most of its time on what only macOS keeps beside a file.
    return {**os.environ, "PATH": f"{programs()}{os.pathsep}{os.environ['PATH']}", "LC_ALL": "C", "COPYFILE_DISABLE": "1"}


def page_of(program: str) -> str | None:
    page = program.removesuffix(WITH_A_RIVAL)
    if page != program and (BOOK / page / "speeds").is_dir():
        return page
    source = next(BOOK.glob(f"*/{program}/main.rs"), None)
    return source.parent.parent.name if source else None


def missing_programs(command: str) -> list[tuple[str, str]]:
    """The programs of this book that a command calls, and that are not built yet, each with its page."""
    names = dict.fromkeys(re.findall(r"[\w-]+", command))
    pages = {name: page_of(name) for name in names}
    return [(page, name) for name, page in pages.items() if page and not shutil.which(name, path=str(programs()))]


def how_to_build(page: str, name: str) -> list[str]:
    if name.endswith(WITH_A_RIVAL):
        return ["--manifest-path", f"{page}/speeds/Cargo.toml", "--target-dir", str(programs().parent)]
    return ["-p", f"cookbook-{page}", "--bin", name]


def missing_tools(measure: Measure) -> list[str]:
    return [tool for tool in measure.usual_needs if not shutil.which(tool)]


def build(command: str) -> None:
    for page, name in missing_programs(command):
        print(f"building {name}…", file=sys.stderr)
        subprocess.run(["cargo", "build", "--release", "--quiet", *how_to_build(page, name)], cwd=BOOK, check=True)


def can_be_built(measure: Measure) -> bool:
    """A rival may need what this computer does not have, a compiler for C++ for example. Its line is left out, and the others go on."""
    try:
        build(f"{measure.command} {measure.server}")
    except subprocess.CalledProcessError:
        if WITH_A_RIVAL not in measure.command:
            raise
        print(f"not built here, so not measured: {measure.says}", file=sys.stderr)
        return False
    return True


def play(command: str) -> None:
    build(command)
    done = subprocess.run(["sh", "-c", command], cwd=FILES, env=environment(), check=False, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    if done.returncode:
        raise SystemExit(f"{command}: {done.stderr.decode(errors='replace').strip()}")


@contextmanager
def beside(server: str) -> Iterator[None]:
    if not server:
        yield
        return
    program = subprocess.Popen(server.split(), cwd=FILES, env=environment(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(TIME_TO_LISTEN)
        yield
    finally:
        program.terminate()
        program.wait()


def seconds(command: str, before: str, answers: tuple[int, ...] = (0,), server: str = "") -> float:
    """The middle of five runs. A program that answers something else did not do its work: there is nothing to measure."""
    build(f"{command} {server}")
    times = []
    for _ in range(ROUNDS):
        if before:
            play(before)
        with beside(server):
            began = time.perf_counter()
            done = subprocess.run(["sh", "-c", command], cwd=FILES, env=environment(), check=False, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            times.append(time.perf_counter() - began)
        if done.returncode not in answers:
            raise SystemExit(f"{command}: {done.stderr.decode(errors='replace').strip()}")
    return statistics.median(times)


def as_time(value: float) -> str:
    if value < 0.0995:
        return f"{value * 1000:.0f} ms"
    return f"{value:.2f} s" if value < 9.995 else f"{value:.0f} s"


def as_rate(amount: float, unit: str, value: float) -> str:
    """What passes in a second, with two or three digits that mean something."""
    if amount == 1:
        return ""
    rate = amount / value
    digits = max(0, len(str(int(rate))) - 3)
    return f"{round(rate, -digits):,.0f} {unit}/s"


def cell(measure: Measure, value: float | None) -> str:
    if value is None:
        return ""
    rate = as_rate(measure.amount, measure.unit, value)
    return f"{as_time(value)}, {rate}" if rate else as_time(value)


def table(results: list[tuple[Measure, float, float | None]]) -> str:
    if all(usual is None for _, _, usual in results):
        return "\n".join(["| | This book |", "| --- | ---: |"] + [f"| {measure.says} | {cell(measure, ours)} |" for measure, ours, _ in results])
    lines = ["| | This book | The usual tool |", "| --- | ---: | ---: |"]
    for measure, ours, usual in results:
        name = f" ({measure.usual_name})" if usual is not None else ""
        lines.append(f"| {measure.says} | {cell(measure, ours)} | {cell(measure, usual)}{name} |")
    return "\n".join(lines)


def main() -> None:
    parser = argparse.ArgumentParser(description="How fast the programs of this book are, on your computer.")
    parser.add_argument("pages", nargs="*", help="zstd, primitives…")
    parser.add_argument("--json", action="store_true")
    asked = parser.parse_args()
    chosen = [measure for measure in MEASURES if not asked.pages or measure.page in asked.pages]
    if not chosen:
        raise SystemExit(f"these pages are measured: {', '.join(sorted({measure.page for measure in MEASURES}))}")
    FILES.mkdir(exist_ok=True)
    print(f"{len(chosen)} measure{'s' if len(chosen) > 1 else ''}. The first time, it makes the files to work on: some minutes, and 10 GB at most, in {FILES}", file=sys.stderr)
    results = []
    for measure in chosen:
        print(f"{measure.page}: {measure.says}…", file=sys.stderr)
        if not can_be_built(measure):
            continue
        for make in measure.needs:
            make()
        if measure.usual and "access.log.gz" in measure.usual and once("access.log.gz"):
            play("gzip -k access.log")
        ours = seconds(measure.command, measure.before, (measure.answer,), measure.server)
        usual = None
        if missing := missing_tools(measure):
            print(f"not here, so not measured: {', '.join(missing)}", file=sys.stderr)
        elif measure.usual:
            before = "rm -f access.log.gz" if measure.usual == "gzip -k access.log" else measure.before
            usual = seconds(measure.usual, before, (0, 1), measure.server)  # `grep` answers 1 when it finds nothing
        results.append((measure, ours, usual))
    if asked.json:
        print(json.dumps([{"page": measure.page, "says": measure.says, "ours": ours, "usual": usual, "usual_name": measure.usual_name} for measure, ours, usual in results], indent=1))
        return
    for page in dict.fromkeys(measure.page for measure in chosen):
        print(f"\n{page}\n\n{table([result for result in results if result[0].page == page])}")


class Tests(unittest.TestCase):
    A = Measure("zstd", "a log", "", 60, "MB", usual="gzip", usual_name="gzip")

    def test_passing_a_line_has_both_times_and_both_rates(self):
        line = table([(self.A, 0.5, 2.0)]).splitlines()[-1]
        self.assertEqual(line, "| a log | 0.50 s, 120 MB/s | 2.00 s, 30 MB/s (gzip) |")

    def test_breaking_a_command_that_fails_stops_everything(self):
        FILES.mkdir(exist_ok=True)
        with self.assertRaises(SystemExit) as stopped:
            seconds("echo no such thing >&2; exit 1", "")
        self.assertIn("no such thing", str(stopped.exception))

    def test_breaking_a_program_that_nobody_has_is_named(self):
        FILES.mkdir(exist_ok=True)
        with self.assertRaises(SystemExit) as stopped:
            play("no-such-program 3")
        self.assertIn("no-such-program", str(stopped.exception))

    def test_passing_what_a_command_calls_is_built_first_and_nothing_else(self):
        with tempfile.TemporaryDirectory() as empty, unittest.mock.patch.dict(os.environ, {"CARGO_TARGET_DIR": empty}):
            called = missing_programs("chain-simulator 5 blocks.hex && rm -f sample && validate-node-files node regtest")
            self.assertEqual(called, [("block-template", "chain-simulator"), ("validation", "validate-node-files")])
            built = programs() / ("chain-simulator.exe" if os.name == "nt" else "chain-simulator")
            built.parent.mkdir()
            built.touch(mode=0o755)
            self.assertEqual(missing_programs("chain-simulator 5 blocks.hex"), [])

    def test_inverse_a_program_that_holds_a_rival_is_built_apart_from_the_book(self):
        with tempfile.TemporaryDirectory() as empty, unittest.mock.patch.dict(os.environ, {"CARGO_TARGET_DIR": empty}):
            self.assertEqual(missing_programs("ipc-speeds json text 32 1; no-such-speeds 3"), [("ipc", "ipc-speeds")])
            self.assertEqual(how_to_build("ipc", "ipc-speeds"), ["--manifest-path", "ipc/speeds/Cargo.toml", "--target-dir", empty])
            self.assertEqual(how_to_build("ipc", "ask-table"), ["-p", "cookbook-ipc", "--bin", "ask-table"])

    def test_derived_every_measure_calls_a_program_of_its_page(self):
        with tempfile.TemporaryDirectory() as empty, unittest.mock.patch.dict(os.environ, {"CARGO_TARGET_DIR": empty}):
            for measure in MEASURES:
                self.assertIn((measure.page, measure.command.split()[0]), missing_programs(measure.command))

    def test_neutral_the_server_is_not_in_the_time_and_does_not_stay(self):
        FILES.mkdir(exist_ok=True)
        self.assertLess(seconds("true", "", server="sleep 60"), TIME_TO_LISTEN / 2)
        with beside("sleep 60"):
            pass  # it would wait for a minute if the program were not stopped

    def test_breaking_a_usual_tool_that_is_not_there_is_named_and_not_measured(self):
        # In `tar | no-such-zstd | openssl`, the shell only tells of the last one: it would be a time for nothing.
        measure = self.A._replace(usual_needs=("sh", "no-such-zstd"))
        self.assertEqual(missing_tools(measure), ["no-such-zstd"])
        self.assertEqual(missing_tools(self.A), [])

    def test_breaking_a_rival_that_cannot_be_built_leaves_its_line_out(self):
        failed = subprocess.CalledProcessError(101, ["cargo", "build"])
        with unittest.mock.patch(f"{__name__}.build", side_effect=failed):
            self.assertFalse(can_be_built(self.A._replace(command="utxo-store-speeds load crate x 5")))
            with self.assertRaises(subprocess.CalledProcessError):
                can_be_built(self.A)  # a program of the book: something is wrong

    def test_neutral_without_a_usual_tool_the_place_is_empty(self):
        self.assertTrue(table([(self.A, 0.5, 1.0), (self.A, 0.5, None)]).endswith("| 0.50 s, 120 MB/s |  |"))

    def test_derived_a_page_without_any_usual_tool_has_no_column_for_it(self):
        self.assertEqual(table([(self.A, 0.5, None)]), "| | This book |\n| --- | ---: |\n| a log | 0.50 s, 120 MB/s |")

    def test_inverse_one_thing_has_a_time_and_no_rate(self):
        self.assertEqual(cell(self.A._replace(amount=1), 0.0042), "4 ms")

    def test_derived_a_number_does_not_say_more_than_was_measured(self):
        self.assertEqual(as_rate(1_000_000, "rows", 0.3), "3,330,000 rows/s")
        self.assertEqual((as_time(0.0994), as_time(0.0996), as_time(9.99), as_time(12.4)), ("99 ms", "0.10 s", "9.99 s", "12 s"))

    def test_derived_the_files_are_the_same_everywhere(self):
        first = hashlib.sha256(drawn("log").randbytes(1_000)).hexdigest()
        self.assertEqual(first, hashlib.sha256(random.Random(f"{SEED} log").randbytes(1_000)).hexdigest())


if __name__ == "__main__":
    if "--self-test" in sys.argv:
        unittest.main(argv=sys.argv[:1])
    main()
