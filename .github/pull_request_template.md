## Why

<!-- The purpose of this PR and the problem it solves. Link the issue if applicable. -->
Closes #

## What changed

<!-- A short summary of the changes. -->

## Technical details

<!-- Brief notes on the approach, key files, and trade-offs. -->

## Type of change

- [ ] Bug fix (non-breaking change which fixes an issue)
- [ ] New feature (non-breaking change which adds functionality)
- [ ] Breaking change (fix or feature that changes existing behaviour)
- [ ] Documentation update
- [ ] Refactor / CI / dependency update

## Checklist

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --all-targets -- -D warnings`
- [ ] `cargo test`
- [ ] `python3 scripts/i18n_audit.py --strict` (when UI strings or `locales/**` change)

### Data and schema

- [ ] **Schema change:** `SCHEMA_VERSION` bumped, `migrate_vN_to_vN+1` added, fresh and upgrade chains updated, and the table/index counts in `src/db/tests.rs` adjusted
- [ ] **Person write:** audited saves go through `update_person_audited`, and draft/stale-base behaviour is covered by a test

### Exports, reports and privacy

- [ ] **GEDCOM:** export stays deterministic (the byte-identical round-trip test passes)
- [ ] **Reports:** HTML escapes user text; CSV cells stay quoted and formula-prefixed
- [ ] **Audit privacy:** GEDCOM and website exports still exclude audit data; share bundles still default to no audit history
- [ ] **Living/private:** filtering is respected by any new list, report or export

### UX and docs

- [ ] New UI strings added to both `locales/en.toml` and `locales/de.toml`
- [ ] `README.md` and/or `docs/roadmap.md` updated for user-visible changes
- [ ] Screenshot or short recording attached for visible UI changes
- [ ] No real family data in fixtures, screenshots or sample files
