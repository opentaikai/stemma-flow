#!/usr/bin/env python3
"""Generate a deterministic GEDCOM tree for large-tree benchmarks.

The output is a balanced four-child-per-couple forest grown from eight
founders: every non-founder has exactly one ``FAMC`` link, so ``N`` people
produce about ``N / 2`` families and nearly ``N`` child links. Shared places,
sources, notes and events make the records realistic enough to exercise the
normal import path.

The generator only uses the Python standard library and streams records, so it
can write multi-gigabyte files without holding the tree in memory. Output is
byte-identical for a given seed and people count, which keeps benchmark runs
comparable.

Examples:
    python3 scripts/generate_large_tree.py --people 1400000 \
        --output test_data/large_tree_bench/tree.ged
    python3 scripts/generate_large_tree.py --people 500 --output /tmp/smoke.ged
"""

from __future__ import annotations

import argparse
import random
import sys
import time
from pathlib import Path
from typing import TextIO

MALE_NAMES = (
    "John",
    "William",
    "James",
    "George",
    "Thomas",
    "Henry",
    "Charles",
    "Robert",
    "Edward",
    "Samuel",
    "David",
    "Joseph",
    "Peter",
    "Michael",
    "Daniel",
    "Andrew",
)
FEMALE_NAMES = (
    "Mary",
    "Elizabeth",
    "Sarah",
    "Anne",
    "Jane",
    "Margaret",
    "Emily",
    "Charlotte",
    "Alice",
    "Ellen",
    "Hannah",
    "Lucy",
    "Martha",
    "Emma",
    "Clara",
    "Frances",
)
SURNAMES = (
    "Smith",
    "Jones",
    "Brown",
    "Taylor",
    "Wilson",
    "Davies",
    "Evans",
    "Thomas",
    "Johnson",
    "Roberts",
    "Walker",
    "Wright",
    "Robinson",
    "Thompson",
    "White",
    "Hughes",
    "Edwards",
    "Green",
    "Hall",
    "Wood",
)
MONTHS = (
    "JAN",
    "FEB",
    "MAR",
    "APR",
    "MAY",
    "JUN",
    "JUL",
    "AUG",
    "SEP",
    "OCT",
    "NOV",
    "DEC",
)
OCCUPATIONS = (
    "Farmer",
    "Teacher",
    "Carpenter",
    "Weaver",
    "Merchant",
    "Clerk",
    "Miner",
    "Sailor",
    "Baker",
    "Tailor",
)


def person_name(index: int, sex: str) -> tuple[str, str]:
    """Return a deterministic given name and surname for ``index``."""
    given = MALE_NAMES[index % len(MALE_NAMES)]
    if sex == "F":
        given = FEMALE_NAMES[index % len(FEMALE_NAMES)]
    return given, SURNAMES[(index // 5) % len(SURNAMES)]


def event_date(rng: random.Random, year: int) -> str:
    """Return a harmless day/month/year GEDCOM date."""
    return f"{rng.randint(1, 28)} {rng.choice(MONTHS)} {year}"


def write_header(out: TextIO, places: list[str], sources: list[str]) -> None:
    out.write("0 HEAD\n")
    out.write("1 SOUR stemma-flow-bench\n")
    out.write("2 VERS 1.0\n")
    out.write("2 NAME stemma-flow large-tree generator\n")
    out.write("1 DEST ANY\n")
    out.write("1 DATE 1 JAN 2024\n")
    out.write("1 SUBM @U1@\n")
    out.write("1 GEDC\n")
    out.write("2 VERS 5.5.1\n")
    out.write("2 FORM LINEAGE-LINKED\n")
    out.write("1 CHAR UTF-8\n")
    out.write("0 @U1@ SUBM\n")
    out.write("1 NAME Benchmark /Generator/\n")
    for index, source in enumerate(sources):
        out.write(f"0 @S{index}@ SOUR\n")
        out.write(f"1 TITL {source}\n")
    for index, place in enumerate(places):
        out.write(f"0 @L{index}@ _PLACE\n")
        out.write(f"1 NAME {place}\n")


def write_family(
    out: TextIO,
    family_id: int,
    husband_id: int,
    wife_id: int,
    children: list[int],
) -> None:
    out.write(f"0 @F{family_id}@ FAM\n")
    out.write(f"1 HUSB @P{husband_id}@\n")
    out.write(f"1 WIFE @P{wife_id}@\n")
    for child_id in children:
        out.write(f"1 CHIL @P{child_id}@\n")


def write_person(
    out: TextIO,
    rng: random.Random,
    person_id: int,
    sex: str,
    birth_year: int,
    famc: int | None,
    places: list[str],
    source_count: int,
) -> None:
    given, surname = person_name(person_id, sex)
    place = places[person_id % len(places)]
    burial_place = places[(person_id * 7 + 1) % len(places)]

    out.write(f"0 @P{person_id}@ INDI\n")
    out.write(f"1 NAME {given} /{surname}/\n")
    out.write(f"2 GIVN {given}\n")
    out.write(f"2 SURN {surname}\n")
    out.write(f"1 SEX {sex}\n")
    out.write("1 BIRT\n")
    out.write(f"2 DATE {event_date(rng, birth_year)}\n")
    out.write(f"2 PLAC {place}\n")
    if person_id % 5 == 0:
        source_id = person_id % source_count
        out.write(f"2 SOUR @S{source_id}@\n")
        out.write(f"3 PAGE p. {person_id % 500 + 1}\n")
    if birth_year <= 1950 and person_id % 3 != 0:
        out.write("1 DEAT\n")
        out.write(f"2 DATE {event_date(rng, birth_year + rng.randint(30, 90))}\n")
        out.write(f"2 PLAC {burial_place}\n")
    if person_id % 11 == 0:
        out.write(f"1 OCCU {OCCUPATIONS[person_id % len(OCCUPATIONS)]}\n")
    if person_id % 7 == 0:
        out.write(
            f"1 NOTE Benchmark note {person_id} for {given} {surname}: "
            "deterministic synthetic record.\n"
        )
    if person_id % 23 == 0:
        out.write(f"1 NAME {given} {given[0]} /{surname}/\n")
        out.write("2 TYPE aka\n")
    if famc is not None:
        out.write(f"1 FAMC @F{famc}@\n")


def generate(
    output: Path,
    people: int,
    seed: int,
    children_per_couple: int,
    place_count: int,
    source_count: int,
    progress_every: int,
) -> tuple[int, int, int]:
    """Write the dataset and return ``(people, families, child_links)``."""
    if people < 0:
        raise ValueError("people must not be negative")
    if children_per_couple < 0:
        raise ValueError("children per couple must not be negative")
    if place_count < 1 or source_count < 1:
        raise ValueError("place and source counts must be positive")

    output.parent.mkdir(parents=True, exist_ok=True)
    rng = random.Random(seed)
    places = [f"Benchmark Place {index}" for index in range(place_count)]
    sources = [f"Benchmark Source {index}" for index in range(source_count)]

    family_total = 0
    child_links = 0
    next_id = 1
    level: list[int] = []
    level_year = 1500
    started = time.monotonic()

    with output.open("w", encoding="utf-8", newline="\n") as out:
        write_header(out, places, sources)

        while next_id <= people and len(level) < 8:
            sex = "M" if next_id % 2 == 1 else "F"
            write_person(
                out,
                rng,
                next_id,
                sex,
                level_year,
                None,
                places,
                source_count,
            )
            level.append(next_id)
            next_id += 1

        while next_id <= people and len(level) >= 2:
            group_count = len(level) // 2
            groups: list[tuple[int, int, int, list[int]]] = []
            for pair in range(group_count):
                family_total += 1
                groups.append(
                    (
                        family_total,
                        level[2 * pair],
                        level[2 * pair + 1],
                        [],
                    )
                )

            for _ in range(children_per_couple):
                for group in groups:
                    if next_id > people:
                        break
                    group[3].append(next_id)
                    next_id += 1
                if next_id > people:
                    break

            for family_id, husband_id, wife_id, children in groups:
                write_family(out, family_id, husband_id, wife_id, children)
                child_links += len(children)

            child_year = level_year + 25
            next_level: list[int] = []
            max_children = max((len(group[3]) for group in groups), default=0)
            for round_index in range(max_children):
                for group in groups:
                    if round_index < len(group[3]):
                        next_level.append(group[3][round_index])

            for group_index, group in enumerate(groups):
                family_id = group[0]
                for round_index, child_id in enumerate(group[3]):
                    position = round_index * group_count + group_index
                    sex = "M" if position % 2 == 0 else "F"
                    write_person(
                        out,
                        rng,
                        child_id,
                        sex,
                        child_year,
                        family_id,
                        places,
                        source_count,
                    )

            level = next_level
            level_year = child_year

            if progress_every > 0:
                emitted = next_id - 1
                if emitted == people or emitted % progress_every < len(level):
                    elapsed = time.monotonic() - started
                    print(
                        f"generated {emitted}/{people} people in {elapsed:.1f}s",
                        file=sys.stderr,
                    )

        out.write("0 TRLR\n")

    return people, family_total, child_links


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--people",
        type=int,
        default=1_400_000,
        help="number of INDI records (default: 1400000)",
    )
    parser.add_argument(
        "--seed",
        type=int,
        default=20240101,
        help="random seed for dates and variation (default: 20240101)",
    )
    parser.add_argument(
        "--output",
        type=Path,
        required=True,
        help="path of the GEDCOM file to write",
    )
    parser.add_argument(
        "--children-per-couple",
        type=int,
        default=4,
        help="children generated per couple (default: 4)",
    )
    parser.add_argument(
        "--places",
        type=int,
        default=64,
        help="number of shared place names (default: 64)",
    )
    parser.add_argument(
        "--sources",
        type=int,
        default=128,
        help="number of shared source records (default: 128)",
    )
    parser.add_argument(
        "--progress-every",
        type=int,
        default=100_000,
        help="print progress every N people; 0 disables (default: 100000)",
    )
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    started = time.monotonic()
    people, families, child_links = generate(
        args.output,
        args.people,
        args.seed,
        args.children_per_couple,
        args.places,
        args.sources,
        args.progress_every,
    )
    elapsed = time.monotonic() - started
    size = args.output.stat().st_size
    print(
        f"wrote {args.output} with {people} people, {families} families and "
        f"{child_links} child links ({size / 1_048_576:.1f} MiB) in {elapsed:.1f}s"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
