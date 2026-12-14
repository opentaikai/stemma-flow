# Large-tree benchmarks

These are the Phase 8 validation results for the supported large-tree
workflows. They measure the current release build. The full in-memory path is
retained for smaller trees, but it is no longer the path used above the
large-tree threshold.

## Dataset

The validation uses the deterministic generator in
[`scripts/generate_large_tree.py`](../scripts/generate_large_tree.py):

```bash
python3 scripts/generate_large_tree.py --people 1400000 \
    --output test_data/large_tree_bench/tree.ged
```

The generated tree contains:

- 1,400,000 people
- 524,284 families
- 1,399,992 child links
- 2,460,606 events
- 311 MiB of GEDCOM

Output is stable for a given seed and people count, so repeated runs stay
comparable. Generated datasets are gitignored and must not be committed.

## Environment

| Component | Value |
|---|---|
| CPU | Intel Core i5-8350U, 4 cores / 8 threads |
| Memory | 62 GiB |
| OS | Linux 6.12 (x86-64) |
| Build | Cargo release profile |
| Dataset storage | tmpfs |

RSS values come from `/proc/self/status` on Linux. Peak RSS is the process
high-water mark, not an isolated measurement of one phase.

## Large-tree mode

| Measurement | Result |
|---|---|
| Import GEDCOM | 421.5 s, 1.34 GiB peak RSS, 2.16 GiB database |
| Open, migrate and count people | 0.07 s |
| Tree summary (people, families, events) | 0.12 s |
| Indexed name search (`Smith`) | 0.03 s |
| First paged People page (100 rows) | 0.11 s |
| Focused pedigree, 6 generations | 0.003 s |
| Focused descendants, 4 generations | 0.004 s |
| Focused family neighborhood | <0.01 s |
| On-demand person context | <0.01 s |
| Event record page (100 rows) | 1.1 s |
| Place record page | 0.15 s |
| Large-tree UI queries, peak RSS | 322 MiB |
| Streaming GEDCOM export | 26.6 s, 291 MiB output, 3.4 GiB peak RSS |

The large-tree UI measurements exclude the full in-memory tree, People rows and
All scene. Streaming export still materialises its row maps, so its peak is
higher than the browsing path.

## Full in-memory path

These numbers remain useful for smaller trees and for comparison:

| Measurement | Result |
|---|---|
| Full in-memory load (tree, vitals, extras, facts) | 17.6 s total, 2.94 GiB RSS |
| Build People rows (no relationship column) | 6.6 s, 4.05 GiB peak RSS |
| Paged People filter (`Smith`) | 3.0 s |
| Find Everywhere (full scan) | 32.9 s |
| Pedigree scene, 6 generations | 5.3 s |
| Extract descendant subtree, 6 generations | 6.8 s |
| In-memory string export | 26.4 s, 291 MiB |

The All-tree scene is skipped above 250,000 people by the harness. The
relationship-to-root column is also skipped above 100,000 people: a full row
build with it was stopped after 25 minutes because ancestor walks dominate on
this deep synthetic tree.

## Budgets

The measured 1.4M-person workflows meet these budgets on the test machine:

- open and show the large-tree overview in under 0.5 s
- indexed name search in under 0.2 s
- first paged People page in under 0.5 s
- focused graph neighborhood in under 0.5 s
- large-tree browsing peak RSS under 1 GiB

Import, export and full in-memory work are larger operations and are reported
separately. A 16 GiB machine is comfortable for the measured large-tree
workflows; the full All graph is not part of the supported 1.4M path.

## Caveats

- The generator builds a balanced forest, so the deepest people have
  exponentially many ancestors. Relationship and ancestor walks are therefore
  worst-case, not typical.
- The dataset lives on tmpfs, which favors import and export I/O.
- The numbers are from one machine and one release build.
- The full All-tree scene and the relationship-to-root column were not
  measured at 1.4M people.
- Export peak RSS is dominated by the existing row maps, not the output
  buffer; streaming removed the multi-gigabyte output string but not the row
  vectors.

## What this means

Large-tree mode supports import/export, indexed name search, paged People,
paged global record lists, focused pedigree/family/descendant graphs,
on-demand relative details and backups without loading the full tree. The full
All graph, the relationship-to-root column and unfiltered all-person reports
remain intended for smaller trees.

See the README for the supported workflows and hardware guidance.

## Reproduction

See [Large-tree benchmarks](CONTRIBUTING.md#large-tree-benchmarks) in the
contributing guide for the harness command and environment variables.
