# Contributing to Stemma Flow

Thanks for helping improve Stemma Flow. This guide covers the development
setup, quality gates and the project conventions that pull requests follow.

## Development setup

You need a stable Rust toolchain (the project uses Rust 2024, so Rust 1.85 or
later) with `rustfmt` and `clippy`. `rust-toolchain.toml` pins the stable
channel and the components used by CI.

On Debian/Ubuntu, install the native packages used by the release build:

```bash
sudo apt update
sudo apt install -y build-essential pkg-config libegl1-mesa-dev libpipewire-0.3-dev libgbm-dev
```

Then build and run:

```bash
git clone https://github.com/opentaikai/stemma-flow.git
cd stemma-flow
cargo run --release
```

The app stores settings in the OS config directory and reopens the last tree
from the desktop shell's app storage. See the "Where your data lives" section
of the [README](../README.md) for paths.

## Quality gates

Run these before opening a pull request:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
python3 scripts/i18n_audit.py --strict
python3 scripts/i18n_status.py --strict
```

CI runs the same checks through `.github/workflows/ci.yml`. The i18n audit
also runs as a separate blocking workflow.

## Large-tree benchmarks

Published results live in [benchmarks.md](benchmarks.md).

`scripts/generate_large_tree.py` writes a deterministic GEDCOM forest and
`tests/large_tree_benchmark.rs` contains the harness. The normal `cargo test`
run only executes a small generator/import smoke test; the full benchmark is
ignored so it never runs in CI.

Generate the default 1.4 million-person dataset and run every baseline
measurement:

```bash
cargo test --release --test large_tree_benchmark -- --ignored --nocapture
```

The first run generates `test_data/large_tree_bench/tree_*.ged`, imports it
through the real importer and keeps the database for later runs. The generator
uses only the Python standard library; install `python3` or set
`STEMMA_PYTHON` to a compatible interpreter.

Useful environment variables:

| Variable | Purpose |
|---|---|
| `STEMMA_BENCH_DIR` | Dataset directory (default `test_data/large_tree_bench`) |
| `STEMMA_BENCH_PEOPLE` | Generated people (default `1400000`) |
| `STEMMA_BENCH_SEED` | Generator seed (default `20240101`) |
| `STEMMA_BENCH_REUSE` | Reuse the existing database without re-importing |
| `STEMMA_BENCH_REGENERATE` | Regenerate the GEDCOM before importing |
| `STEMMA_BENCH_SCENE_LIMIT` | Skip the full All scene above this size (default `250000`) |
| `STEMMA_BENCH_FULL_SCENE` | Force the full All scene at any size |
| `STEMMA_BENCH_RELATIONSHIP_LIMIT` | Build the relationship-to-root column only up to this size (default `100000`) |
| `STEMMA_BENCH_RELATIONSHIPS` | Force the relationship column on (`1`) or off (`0`) |

The harness reports wall time and peak resident memory for import, open and
validation, the full in-memory data load, People rows and filter/sort, Find
Everywhere, the All scene, focused pedigree/descendant scenes, and export. It
skips the relationship-to-root column above
`STEMMA_BENCH_RELATIONSHIP_LIMIT`, because walking every person's ancestors is
the most expensive part of a full row build on deep synthetic trees. It is a
baseline, not a performance gate: record new results in
[benchmarks.md](benchmarks.md) before changing a public claim.

## Branches and commits

- Branch from an up-to-date `main`; never commit directly to `main`.
- Use a conventional lowercase kebab-case prefix: `feat/`, `fix/`, `docs/`,
  `refactor/`, `perf/`, `test/`, `chore/`.
- Follow [Conventional Commits](https://www.conventionalcommits.org):
  `type(scope): imperative summary`.
- Keep commits atomic and scoped to one logical change. Explain *why* in the
  body for non-obvious changes; short subjects are fine for obvious ones.

## Pull requests

Use the pull request template and fill in the checklist items that apply.
Visible UI changes should include a screenshot or short recording. Do not
attach real family databases, unredacted living-person data, or private
GEDCOM files in issues, pull requests or fixtures.

## Code rules

- No `unsafe` code.
- Production code must not use `unwrap`, `expect`, `panic!`, `todo!` or
  `unimplemented!`. Tests are exempt so a failing test aborts its case
  instead of returning a `Result`.
- Prefer clear ownership and borrowing over cloning hot-path data.
- Keep module layering intact: the storage/domain layer (`src/db`), model
  helpers (`src/model`), GEDCOM engine (`src/gedcom`), reports (`src/report`)
  and UI (`src/gui`).

## Schema changes

When a migration is needed:

1. Bump `SCHEMA_VERSION` in `src/db/schema.rs`.
2. Add `migrate_vN_to_vN+1` in `src/db/migrations.rs` using an immediate
   transaction with deferred foreign keys.
3. Add it to both the fresh-database chain and the upgrade chain in
   `init_db`.
4. Update the expected table/index counts and version assertions in
   `src/db/tests.rs`.
5. Keep old databases opening in place; never rewrite user data silently
   beyond the documented migration.

## Person saves and auditing

Person profile writes go through `db::people::update_person_audited` so the
profile row, BIRTH/DEATH events and the audit entry commit together. When you
add an audited field, extend the diff in `src/model/audit.rs` and cover the
new field in a test. Drafts store the live base payload; saves with
`expected_base` must reject a changed base with a conflict. Audit mode is
per-tree and off by default.

## Exports, reports and privacy

- GEDCOM export must stay deterministic and byte-identical for repeated
  exports; the round-trip tests are the guard.
- Report HTML must escape user text; CSV cells stay quoted and prefix
  formula-like values (`=`, `+`, `-`, `@`) with a single quote.
- GEDCOM and website exports must not include audit data. Share bundles strip
  `audit_logs` and `person_drafts` unless the user opts in.
- Respect living/private filtering in every new list, report and export.

## Localization

Active interface catalogs live in `locales/*.toml`. Unfinished or unreviewed
machine-translation drafts can live in `locales/drafts/`, which is not
embedded by `build.rs`.

- Add every new key to every active catalog with matching placeholders.
- Keep plural categories correct: English/German/Spanish use `one`/`other`,
  French treats `0` and `1` as `one`, Italian uses `one`/`many`/`other`,
  Russian uses `one`/`few`/`many`/`other`, and Simplified Chinese uses `other`.
- Use `tr`, `tr_args` and the plural helpers instead of hardcoded UI text.
- Run `python3 scripts/i18n_audit.py --strict` and
  `python3 scripts/i18n_status.py --strict`.
- Use `// i18n-allow: reason` only for technical literals such as stored codes
  or symbols that must not be translated.
- Generate a draft with `scripts/i18n_mt_bing.py`; validate it with
  `scripts/i18n_status.py --drafts --strict`; promote it with
  `scripts/i18n_promote.py <code> --reviewed-by "Name"` after native review.
- The Spanish, French, Italian, Russian and Simplified Chinese catalogs were
  machine translated and are pending native-speaker review.
- See `locales/README.md` for the glossary, modification rules and visual
  review checklist.

## Tests

Add tests for behavior changes, including:

- storage and migration tests in `src/db/tests.rs`;
- report output and escaping tests next to the report writer;
- headless egui tests for dialogs and new panels;
- audit/draft conflict tests for save-path changes.

The full suite must pass with `cargo test`. GUI tests run without opening a
visible window.

## Reporting issues

Use the GitHub templates:

- **Bug report** for reproducible defects. Include the version from
  **Help → About**, your OS, and the exact status-bar error text.
- **User story / feature request** for new capabilities. Describe the use
  case, where it belongs in the UI, and any schema, export or privacy impact.

Please remove personal data before attaching screenshots or sample files.

## License

By contributing, you agree that your contributions are licensed under the
[Apache License 2.0](../LICENSE).
