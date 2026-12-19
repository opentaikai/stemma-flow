#!/usr/bin/env python3
"""Promote a reviewed locale draft into the embedded catalog directory.

The review gate is explicit: the caller must provide the reviewer name and the
draft must pass the same structural validation as active catalogs.

Example:
    python3 scripts/i18n_promote.py es --reviewed-by "Ada Translator"
"""

from __future__ import annotations

import argparse
import sys

from i18n_status import DRAFTS, LOCALES, check_catalog, load_catalog


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("code", help="locale code, such as es or zh-Hans")
    parser.add_argument(
        "--reviewed-by",
        required=True,
        help="name of the native reviewer who approved this catalog",
    )
    args = parser.parse_args()

    draft = DRAFTS / f"{args.code}.toml"
    target = LOCALES / f"{args.code}.toml"
    if not draft.is_file():
        print(f"draft not found: {draft}", file=sys.stderr)
        return 1
    if target.exists():
        print(f"catalog already exists: {target}", file=sys.stderr)
        return 1

    english = load_catalog(LOCALES / "en.toml")
    catalog = load_catalog(draft)
    errors = check_catalog(args.code, english, catalog)
    if errors:
        print(
            f"{args.code}: {len(errors)} issue(s); fix before promotion",
            file=sys.stderr,
        )
        for error in errors:
            print(f"  {error}", file=sys.stderr)
        return 1

    draft.replace(target)
    print(
        f"promoted {args.code} to {target.relative_to(LOCALES.parent)} "
        f"(reviewed by {args.reviewed_by})"
    )
    print("Run cargo test and the i18n audit, then commit the catalog.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
