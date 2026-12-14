# Large-tree benchmarks

These results are the Phase 0 baseline for the current full-in-memory load
path. They measure today's behavior; they are not performance targets and do
not establish a public support claim.

## Dataset

The baseline uses the deterministic generator in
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

## Baseline results

| Measurement | Result |
|---|---|
| Import GEDCOM | 437 s, 1.27 GiB peak RSS, 1.63 GiB database |
| Open, migrate and count people | 0.08 s |
| Full in-memory load (tree, vitals, extras, facts) | 44 s total, 2.19 GiB RSS |
| Build People rows (no relationship column) | 12.0 s, 3.70 GiB peak RSS |
| Filter People rows | 0.46 s |
| Sort People rows | 1.1-1.8 s |
| Paged People, first 100 by surname | 0.11 s |
| Paged People, next 100 | 0.10 s |
| Paged People, filter `Smith` | 3.6 s |
| Find Everywhere (full scan) | 86.4 s |
| Pedigree scene, 6 generations | 5.8 s |
| Extract descendant subtree, 6 generations | 7.2 s |
| Export GEDCOM | 28.4 s, 291 MiB |

The All-tree scene is skipped above 250,000 people by the harness. The
relationship-to-root column is also skipped above 100,000 people: a full row
build with it was stopped after 25 minutes because ancestor walks dominate on
this deep synthetic tree.

## Caveats

- The generator builds a balanced forest, so the deepest people have
  exponentially many ancestors. Relationship and ancestor walks are therefore
  worst-case, not typical.
- The dataset lives on tmpfs, which favors import and export I/O.
- The numbers are from one machine and one release build.
- The full All-tree scene and the relationship-to-root column were not
  measured at 1.4M people.

## What this means

The current path loads every person, vital, fact, row and scene into memory on
the UI thread. At 1.4M people that already costs several gigabytes before the
canvas is built, while search takes over a minute. Large-tree support needs
paged People rows, indexed search and focused graph neighborhoods instead of a
full in-memory tree. Phase 1 adds a search-first landing view above 50,000
people so the full path is not entered by accident. Phase 2 adds a
keyset-paginated People list that loads 100 rows at a time; unfiltered pages
take about 0.1 s at 1.4M people, while a name filter scans the name columns and
took 3.6 s. Phase 3 adds focused ancestor, family and descendant neighborhoods
with an on-demand relative inspector, so large trees no longer need the All
graph. Phase 4 moves large-tree search, page loads and focused neighborhoods
onto worker connections with cancellable progress. Phase 5 replaces the
full-scan person search with indexed name-prefix search and adds paged global
record lists. Phase 6 streams GEDCOM export to disk and adds import/export
progress and cancellation; large website exports require confirmation. Phase 7
adds targeted vital/family-event indexes, larger connection caches and
post-migration/post-import query-plan optimisation. The public "10,000+" claim
stays unchanged until the remaining work lands.

## Reproduction

See [Large-tree benchmarks](CONTRIBUTING.md#large-tree-benchmarks) in the
contributing guide for the harness command and environment variables.
