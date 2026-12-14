#!/usr/bin/env python3
"""Validate locale catalogs and report translation coverage.

Active catalogs are read from ``locales/*.toml``. Machine-translation drafts
live in ``locales/drafts/*.toml`` and are validated with ``--drafts`` until a
reviewer promotes them.

Examples:
    python3 scripts/i18n_status.py
    python3 scripts/i18n_status.py --drafts --strict
    python3 scripts/i18n_status.py --export /tmp/translations.csv
"""

from __future__ import annotations

import argparse
import csv
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCALES = ROOT / "locales"
DRAFTS = LOCALES / "drafts"
PLACEHOLDER = re.compile(r"\{([^{}]+)\}")


def load_catalog(path: Path) -> dict[str, str]:
    with path.open("rb") as handle:
        value = tomllib.load(handle)
    flat: dict[str, str] = {}
    flatten("", value, flat)
    return flat


def flatten(prefix: str, value: object, out: dict[str, str]) -> None:
    if not isinstance(value, dict):
        return
    for key, child in value.items():
        path = f"{prefix}.{key}" if prefix else key
        if isinstance(child, dict):
            flatten(path, child, out)
        elif isinstance(child, str):
            out[path] = child
        else:
            out[path] = str(child)


def plural_base(key: str) -> str | None:
    for suffix in ("_one", "_few", "_many", "_other"):
        if key.endswith(suffix):
            return key[: -len(suffix)]
    return None


def required_categories(code: str) -> tuple[str, ...]:
    if code == "ru":
        return ("one", "few", "many", "other")
    if code == "it":
        return ("one", "many", "other")
    if code == "zh-Hans":
        return ("other",)
    return ("one", "other")


def placeholders(text: str) -> list[str]:
    return sorted(PLACEHOLDER.findall(text))


def check_catalog(
    code: str,
    source: dict[str, str],
    target: dict[str, str],
) -> list[str]:
    errors: list[str] = []
    categories = required_categories(code)
    for key, value in source.items():
        if key == "language.code" or key == "language.name":
            continue
        base = plural_base(key)
        if base is not None and key.rsplit("_", 1)[1] not in categories:
            continue
        translated = target.get(key)
        if translated is None:
            errors.append(f"missing key {key}")
            continue
        if not translated.strip():
            errors.append(f"empty translation for {key}")
        if placeholders(value) != placeholders(translated):
            errors.append(
                f"placeholder mismatch for {key}: {placeholders(value)} != "
                f"{placeholders(translated)}"
            )

    source_keys = set(source)
    for key in target:
        if key in source_keys or key in {"language.code", "language.name"}:
            continue
        base = plural_base(key)
        if base is None:
            errors.append(f"unexpected key {key}")
            continue
        if f"{base}_one" not in source and f"{base}_other" not in source:
            errors.append(f"unexpected plural key {key}")

    bases = {
        base
        for key in source
        if (base := plural_base(key)) is not None
    }
    for base in sorted(bases):
        for category in required_categories(code):
            if f"{base}_{category}" not in target:
                errors.append(f"missing plural form {base}_{category}")

    if target.get("language.code") != code:
        errors.append(
            f"language.code is {target.get('language.code')!r}, expected {code!r}"
        )
    if not target.get("language.name", "").strip():
        errors.append("language.name is missing or empty")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--drafts",
        action="store_true",
        help="validate locales/drafts instead of active catalogs",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="exit non-zero when validation finds errors",
    )
    parser.add_argument(
        "--export",
        type=Path,
        help="write a key/English/German translation table to this CSV",
    )
    args = parser.parse_args()

    english = load_catalog(LOCALES / "en.toml")
    german_path = LOCALES / "de.toml"
    german = load_catalog(german_path) if german_path.is_file() else {}

    directory = DRAFTS if args.drafts else LOCALES
    catalogs = sorted(
        path
        for path in directory.glob("*.toml")
        if path.stem != "en"
    )
    if args.drafts:
        catalogs = sorted(DRAFTS.glob("*.toml"))

    if args.export:
        args.export.parent.mkdir(parents=True, exist_ok=True)
        with args.export.open("w", encoding="utf-8", newline="") as handle:
            writer = csv.writer(handle)
            writer.writerow(["key", "section", "english", "german", "placeholders"])
            for key, value in english.items():
                if key in {"language.code", "language.name"}:
                    continue
                writer.writerow(
                    [
                        key,
                        key.split(".", 1)[0],
                        value,
                        german.get(key, ""),
                        " ".join(placeholders(value)),
                    ]
                )
        print(f"wrote {args.export}")

    total_errors = 0
    for path in catalogs:
        code = path.stem
        target = load_catalog(path)
        errors = check_catalog(code, english, target)
        if errors:
            total_errors += len(errors)
            print(f"{code}: {len(errors)} issue(s)")
            for error in errors[:40]:
                print(f"  {error}")
            if len(errors) > 40:
                print(f"  … and {len(errors) - 40} more")
        else:
            print(f"{code}: ok ({len(target)} keys)")

    if args.strict and total_errors:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
