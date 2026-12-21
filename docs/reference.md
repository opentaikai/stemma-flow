# Stemma Flow reference manual

This is the detailed reference documentation for the codebase and every
feature. For installation, screenshots and a feature overview, see the
[project README](../README.md).

Local-first genealogy application in Rust. Family data lives in a single
SQLite database with an event-centric, Gramps-style model built for snappy
queries on trees with 10,000+ individuals.

See the [roadmap](roadmap.md) for the planned feature roadmap.

## Build, test, run

```bash
cargo build   # compile
cargo test    # run the unit tests
cargo run     # open the desktop window (reopens the last tree, welcome dashboard otherwise)
```

Quality gates for changes:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

The crate is safe Rust end to end: the `[lints]` table in `Cargo.toml`
forbids `unsafe` and denies panicking primitives (`unwrap`, `expect`,
`panic!`, `todo!`, `unimplemented!`) in production code. Test modules are
exempt so a failing test still fails loudly.

## Storage layer

`src/db` is the local storage layer:

- `db::open_connection(path)` opens a connection with the required pragmas:
  `journal_mode = WAL` (switched only when the file is not already WAL),
  `foreign_keys = ON`, `synchronous = NORMAL` and a 5 s busy timeout.
- Write paths use `db::write_transaction`, which starts `BEGIN IMMEDIATE`.
  Taking the writer lock up front avoids `SQLITE_BUSY_SNAPSHOT`, an error the
  busy timeout cannot retry, when a read-then-write transaction overlaps a
  background commit.
- The application keeps one UI-thread connection for the active tree;
  background jobs (import, export, backup, restore, geocoding) open their
  own connections for the paths they work on. Profile saves are disabled
  while a job owns the tree.
- `db::init_db(&conn)` creates or upgrades the schema (36 tables, 50
  indexes) and records its version in `PRAGMA user_version` (currently 27):
  `people`, `alternate_names`, `tree_settings`, `notes`, `associations`, `families`, `family_children`, `repositories`, `sources`,
  `source_fields`, `source_repositories`, `source_templates`,
  `source_template_fields`, `places`, `geocode_cache`, `fact_types`, `fact_type_roles`,
  `events`, `event_participants`, `citations`, `citation_links`, `media`,
  `media_links`, `albums`, `album_media`, `tasks`, `task_links`, `groups`, `group_members`, `labels`,
  `person_labels`, `bookmarks`, `problem_dismissals`, `audit_logs` and
  `person_drafts`. A v1 database is migrated in place: citation titles
  become `sources`, event places become `places`, and the new links are
  backfilled. v2 databases gain the v3 source/citation metadata, v4 the
  source template catalogue, v5 the free-form citation outputs, v6 the
  reusable citation links, v7 fact scope/kind with the 61-type built-in
  catalogue, v8 per-fact-type roles plus unique GEDCOM tags, v9 shared
  event participants, v10 person/event privacy with living overrides,
  v11 primary name pieces plus alternate names, v12 per-tree display
  settings, v13 first-class notes migrated out of the person, place and
  citation columns, v14 directed person associations, v15 event
  associations, v16 parentage types, v17 problem dismissals, v18 group
  rules, v19 group colours and person labels, v20 persistent bookmarks,
  v21 the tree-local geocoding cache, v22 media albums, v23 primary
  person portraits, v24 audit logs and draft snapshots, v25 hierarchical
  place metadata, v26 repository type, email and website fields, and v27
  LDS ordinance temple, status and sealing-family fields.
  Databases from a newer build are rejected. The upgrade runs on every open (the `gui::window` loader
  validates and migrates before loading), so existing trees keep opening.
- `db::{Person, Family, Event, Citation}` are the serde-enabled entity
  structs; ids are UUID strings. `Event` references a `place_id` and
  `Citation` references a `source_id`.
- `db::load_marriage_details(&conn)` maps each family id to its first
  `MARRIAGE` event's date and place name, for the inspector's spouse rows.
- Sources and places are normalised: `sources` carry title, author,
  publication, abbreviation, notes, data date/text, free-form
  `footnote`/`short_footnote`/`bibliography` and an optional
  `template_id`; `source_repositories` links a source to one or more
  repositories with a call number and media type; `source_fields` stores
  template values, `source_templates` and `source_template_fields` hold the
  built-in Evidence Explained style catalogue. Places carry a type, an
  optional enclosed-by parent, an existence date, latitude and longitude,
  and are shared by every event that mentions them; `place_names` stores
  alternate names with their own type, date and language. `notes` stores
  ordered plain-text notes for people, families, events/facts, citations and
  places; each note has exactly one owner and cascades with it.
  `associations` stores directed person-to-person links with a free-text
  relationship label such as Friend, Neighbour or Godparent;
  `event_associations` stores the same labels on a fact/event.
  `fact_types` carries the 61 built-in person/family event and attribute
  definitions, including their GEDCOM tags and scope; `fact_type_roles`
  holds user-defined roles for each type. `event_participants` links
  additional people to an event with one of those roles. `people` and
  `events` carry private flags, and `people.living_override` stores the
  Auto/Living/Deceased override. `people.name_prefix`/`name_suffix` hold the
  primary GEDCOM name pieces; `alternate_names` stores additional typed
  names, including married names. Custom types use the same tables with
  `is_builtin = 0`. Citations keep page, an editable date, certainty, media
  type and data text; the date is the GEDCOM `DATA/DATE`, meaning the date
  the source recorded the event, and it is independent of the linked event
  date. `citation_links` attaches one canonical citation to any number of
  person or family events, so every reuse shares the same citation date.
  `load_vital_dates` and
  `load_marriage_details` join the place name for the existing inspector
  and watch-list views. `media` stores external file paths, format,
  caption and notes; typed `media_links` rows attach one media record to a
  person, family, event/fact, source, citation or place and cascade with
  either side. `tasks` stores research goals, logs, status, priority, folder
  and due/completion dates; `task_links` attaches a task to people, families,
  events, sources, citations, places or media. `groups` holds named people
  groups with an optional dynamic rule, while `group_members` stores manual
  membership. Media and task links are typed, cascading rows; tasks and
  groups are app-only.

Relationships are modelled through events and the `family_children` junction
table. Each child link carries a `pedigree` (birth, adopted, foster, step or
sealing); the inspector edits it per child row and GEDCOM import/export maps
it to `PEDI`. Foreign keys cascade deletes from people/families down to
events, citations and child links, while spouses are detached with
`ON DELETE SET NULL`.

`db::people` layers transactional person operations on top: `insert_person`,
`update_person`, `delete_person` (the FK cascade removes events, citations
and child links; emptied spouse slots detach), the one-step relational
creators `link_parent`, `link_spouse`, `link_child`, plus `load_vital_dates`
which groups `BIRTH`/`DEATH` event dates and places by person id.

Manual saves require at least a given name or surname; nameless drafts and
imported nameless individuals are still allowed to exist and display as
`(unnamed)` until named.

Vital dates are GEDCOM date values kept in canonical form. Writes accept
exact dates (`12 JAN 1850`, `JAN 1850`, `1850`), ISO convenience input
(`1850-01-12`, `1850-01`), qualifiers (`ABT`/`CAL`/`EST`/`BEF`/`AFT`),
ranges (`BET … AND …`), periods (`FROM … TO …`, `FROM …`, `TO …`) and
phrases (`(free text)`), normalise them through `model::date`, and reject
impossible calendar days (`31 FEB 1850`) with a field-named error. Ages are
derived from birth and event dates: full dates are exact, partial or
qualified dates show “about”, bounds show “at most”/“at least” and ranges
show a span; phrases, BC/dual years and unusable dates produce no age.

Non-Gregorian dates use the GEDCOM calendar escapes `@#DJULIAN@`,
`@#DHEBREW@` and `@#DFRENCH R@`; the Hebrew and French month tokens are the
ones used by the major genealogy applications (e.g. `TSH`, `ADR`, `VEND`,
`COMP`). They round-trip through import and export and are converted to
their Gregorian equivalent for ages, privacy checks and year-based search.
Persian and Islamic dates are available in the Date Calculator conversion
mode but are not stored as GEDCOM values; convert them to one of the four
stored calendars before entering them in a tree field.

## Graph layer

`src/model` holds the in-memory graph state the `egui` canvas renders:

- `model::GenealogyDb` wraps a `petgraph::stable_graph::StableGraph` plus a
  UUID -> `NodeIndex` map, so removing a person never invalidates the indices
  of everyone else.
- Edges carry `Relationship::ParentChild` (directional) or
  `Relationship::Spouse` (reciprocal); `add_parent_child` rejects self-links
  and cycles so the family graph stays acyclic.
- Traversals: `get_parents`, `get_children`, `get_spouses`, `get_ancestors`.

## Large-tree mode

Trees above 50,000 people open without loading the full family tree, People
rows or All graph. The landing overview shows record counts, the configured
root person, bookmarks and an indexed name-prefix search. Every search, page,
neighborhood and inspector load runs on a worker connection and can be
cancelled.

- **People** uses keyset pagination with 100-row pages, a server-side name
  filter and surname/gender/updated sorting. Relationship, notes, count and
  fact-text columns are disabled in this mode.
- **Records** provides paged lists for events, places, sources, repositories,
  tasks, groups, media, notes and citations with server-side filters.
- **Focused graphs** load only the selected ancestor, family or descendant
  neighborhood and reuse the normal canvas layout and connectors. The full
  All graph, the relationship-to-root column and tree-wide reports remain
  available only for smaller trees.
- **Inspector** loads parents, spouses and children on demand; editing in
  large-tree mode is not implemented yet.
- Import/export, backups, bookmarks and the overview are supported.

The 1.4M-person validation and budgets are in
[benchmarks.md](benchmarks.md).

## GEDCOM import and export

GEDCOM 5.5.1 remains the default and reference dialect. Import detects the
dialect from `HEAD.GEDC.VERS`: `7.x` uses 7.0 interpretations, while a
missing, `5.5`, or `5.5.1` header stays on the 5.5.1 path. The reader is a
tolerant superset, so 7.0 structures are accepted without a second parser,
and the detected version is shown in the **Import Report**. Export is
explicit: the export dialog offers 5.5.1 (the default) or 7.0.

`src/gedcom` streams GEDCOM files in and out of the database:

- `gedcom::import_gedcom(&mut conn, reader)` parses line-by-line from any
  `BufRead` (low memory even for 50MB+ files), translates `@I1@`/`@F1@`
  pointers to UUIDs and writes everything inside a single transaction — I/O
  or database errors roll back the whole import. Recoverable problems
  (dangling pointers, malformed lines, unmapped tags) come back as warnings
  in the returned `ImportReport`.
- Real-world exports are tolerated instead of failing: physical
  `CONC`/`CONT` lines are reassembled byte-wise before UTF-8 decoding
  (wrappers break at a fixed byte width and can split multi-byte
  characters), the `1 CHAR` header selects UTF-8, Windows-1251 or Latin-1,
  and a file that still fails UTF-8 decoding falls back to Windows-1251
  once for the rest of the stream.
- Vendor name tags map onto the person: `2 GIVN`/`2 SURN` refresh the
  given/surname split of `1 NAME`, `2 _MIDN` fills `people.middle_name`
  and `2 _PGVN`/`2 NICK` fill `people.nickname` (export writes those
  children back only when the columns are populated, so plain exports stay
  byte-identical). Every inline `NOTE` on an `INDI`, `FAM`, event/fact or
  citation — including its `CONT`/`CONC` continuations — becomes an ordered
  row in `notes`; multiple notes are kept. Place notes remain app-only.
  Person-level and event-level `ASSO` links keep their `RELA` label,
  including `CONT`/`CONC` continuations; missing labels default to
  `Associate`. Shared `0 @N@ NOTE` records are resolved into each owner's
  notes. Every other tag the importer recognises but does not model —
  `REFN`, unknown level-0 records — is logged as a
  non-fatal `Line N: Tag recognized/unsupported or ignored [TAG value]`
  warning (payload truncated to 100 characters) and the import continues.
- Event, place and citation dates keep GEDCOM calendar escapes and their
  calendar-specific month tokens through import and export; unparseable
  legacy text still exports as a single-line date phrase.
- Source records are first class: every `0 @S@ SOUR` keeps its own
  identity (same-titled records are not merged), `AUTH`/`PUBL`/`ABBR`/
  `NOTE`/`DATA` and `REPO`/`CALN` links are stored, and level-0
  `0 @R@ REPO` records become repositories with their name, type, address,
  email, website and notes. Citations keep `PAGE`,
  `QUAY`, `NOTE`, `MEDI` and `DATA` (`DATE`/`TEXT`), plus a link to its
  event; the citation date is editable as `DATA/DATE` and never overwrites
  the event date. Inline
  `2 SOUR text` sources are deduplicated only within one import, while
  repeated event citations stay separate records. Shared `0 @M@ OBJE`
  records and inline `OBJE` blocks on people, families, facts, sources,
  citations and places import their `FILE`, `FORM`, `TITL` and `NOTE`
  values; each `FILE` becomes its own media row, relative paths resolve
  against the GEDCOM directory, and file paths are stored relative to the
  tree folder when possible. Custom `0 @P@ _PLACE` records carry place
  coordinates, notes, media and task links even when no event uses the
  place.
- Warnings never block an import: the status bar appends the count
  (`…, N warnings`) to every finished import, and an import that logged
  any warnings also opens the **Import Report** window
  (`gui::import_report`) — a virtualized one-row-per-message list with the
  full text on hover, sized for the thousands of warnings a large
  WikiTree export produces. The report also shows the detected dialect.
- GEDCOM 7.0 input accepts `SNOTE` shared notes, `ASSO` `ROLE`/`PHRASE`,
  uppercase `PEDI` plus `PEDI OTHER`/`PHRASE`, `NAME.TYPE` enums,
  `BCE` epochs and `PHRASE` date notes, `SOUR.TEXT`/`_DATA_DATE`,
  `CALN.MEDI`/`_MEDI`, and media-type `FORM` values. `SEX X` maps to the
  database's `U` value. Unknown 7.0 metadata tags still become non-fatal
  warnings; `CHAN`, `UID`, and similar blocks are not modelled.
- `gedcom::export_to_gedcom(&conn)` serialises `people`, `families`,
  `family_children`, `events`, `sources`, `citations` and linked media back
  into a deterministic GEDCOM 5.5.1 document. Every citation is written for each
  event it supports, including family marriages; the document starts with a
  `LINEAGE-LINKED` `HEAD`, one
  `REPO` record per repository with `NAME`, `_TYPE`, `ADDR`, `EMAIL`, `WWW`
  and `NOTE`, one `SOUR` record per source with `AUTH`,
  `PUBL`, `ABBR`, `REPO`/`CALN`, `NOTE` and `DATA` (templated sources render
  those columns from their fields when saved), then `INDI` and `FAM`
  records and finally `TRLR`. Events read their `2 PLAC` from the linked
  place record; stored coordinates are written as `3 MAP` with `4 LATI` and
  `4 LONG`. Fact types and attributes such
  as `OCCU`, `CENS`, `BURI` and `DIV` round-trip, including custom types with
  their stored GEDCOM tags; attribute values are stored in
  `events.description`. Multiple `NAME` records round-trip with `NPFX`/
  `NSFX` and `TYPE`, while the first NAME is the primary name. Shared-event
  witnesses use custom `2 _WITN @I@` and
  `3 _ROLE <label>` lines; imported role labels are added to the fact type
  when missing. Privacy filtering happens before serialisation: hidden
  people and private facts are omitted, `RESN`/`_PRIV` markers are written
  when included, and family links are limited to visible people. Stored
  notes travel as inline `NOTE` lines with `CONT` continuations on
  people, families, facts and citations, so notes round-trip losslessly;
  Places also get `_PLACE` records with coordinates, notes, media and task
  links; place types, enclosed-by pointers, dates and alternate names travel
  as `_TYPE`, `_ENCLOSED_BY`, `_DATE` and `_ALT_NAME` extensions. Associations export as `1 ASSO` + `2 RELA` on people and events and
  are omitted when either person is filtered out. Visible media export as
  shared `0 @M@ OBJE` records with `FILE`/`FORM`/`TITL`/`NOTE`, linked from
  people, families, facts, sources, citations and places; media with no
  visible owner is omitted. Portable `FILE` paths are written relative to
  the tree folder when possible, while external absolute paths stay
  absolute. Tasks and groups use documented custom records:
  `_TASK` with `TITL`/`NOTE`/`_STATUS`/`_PRIO`/`_FOLDER`/`_DUE`/`_DONE`,
  `_TASK @T@` links on owners, and `_GROUP` records with `_MEMBER @I@`.
  Custom records re-import without warnings but are ignored by other apps. Dates are canonicalised on the way out
  (`12 jan 1850` → `12 JAN 1850`), and stored text that does not parse is
  written as a single-line `(date phrase)` instead, so a dirty date can
  never corrupt a record.
- The **7.0 export profile** is opt-in. It writes `GEDC.VERS 7.0` without
  `GEDC.FORM` or `CHAR`, uses `ROLE OTHER` + `PHRASE` for associations,
  uppercase `PRIVACY` and `PEDI`, `DNS_CAN`/`PRE_1970`, media-type `FORM`
  with `TITL` under `FILE`, `BCE` and `PHRASE` date forms, and
  `TEXT`/`_DATA_DATE` source data. Dual years use the later year for full
  dates and `BET … AND …` when only the year is known, with the original
  notation kept in `PHRASE`. 5.5.1 output stays byte-identical.
- Family links are recovered from `HUSB`/`WIFE`/`CHIL`, backfilled from
  `FAMC`, and `FAMS` fills empty spouse slots when `SEX` makes it unambiguous.
- `SOUR` records become `sources`; repeated `2 SOUR @S@` pointers share one
  source row, and every citation keeps its own `PAGE`, `QUAY`, `NOTE`,
  `MEDI` and `DATA`. Unreferenced sources are still exported. Re-import
  restores them losslessly, warnings cover dangling source and repository
  pointers and duplicate IDs.

## Backup and restore

**File > Backup Tree…** writes one timestamped ZIP named
`<tree>-backup-YYYYMMDD-HHMMSS.zip`. The archive contains a consistent
SQLite snapshot, `manifest.toml`, and the referenced media files under
`media/`. Media files shared by several records are stored once, and files
that are already missing are recorded in the manifest without aborting the
backup. The status line reports how many media files were included and how
many were missing.

**File > Restore Backup…** (also on the welcome dashboard) always creates a
new tree. Pick the archive and then a destination database; the default name
is `<archive>-restored-YYYYMMDD-HHMMSS.db`. The database is validated and
migrated when necessary, media are extracted next to it into
`<restored-db-stem>_media/`, and media paths in the restored database are
rewritten relative to that folder so the restored tree stays portable. The
currently open tree is left untouched.
Restoring refuses to overwrite an existing database or media folder and
rejects malformed archives, newer format/schema versions and unsafe media
paths. Missing media keep their original paths so they remain visible as
missing in the Media tab.

## Database maintenance

**Tools > Database Tools…** runs on-demand SQLite maintenance against the
active tree:

- **Integrity check** executes `PRAGMA integrity_check` and
  `PRAGMA foreign_key_check`, then lists any corrupt pages or broken
  references.
- **Rebuild indexes** runs `REINDEX` and `ANALYZE` to rebuild every index and
  refresh query-planner statistics.
- **Compress database** checkpoints the WAL and runs `VACUUM` to reclaim free
  pages. Compression needs temporary disk space roughly the size of the
  database and can take time on a large tree.
- **Semantic data check** scans for structural problems SQLite cannot see:
  dangling links and optional references, missing fact or role definitions,
  invalid child pedigree values, a dangling root person, place hierarchy
  cycles, invalid coordinates and self-parent child links.

Rebuild and compress ask for confirmation and default to creating a
timestamped backup first. While maintenance runs the editing UI is replaced
by a blocking progress panel, so no other writes can race with SQLite. The
dialog reports index counts, page/free-page details, before/after sizes and
elapsed time, and lists foreign-key or integrity problems when a check
fails.

Semantic repairs use a separate preview window. Only the unambiguous
categories listed above can be selected for automatic repair; the window
shows a sample of exactly what will be deleted, cleared, normalized or
created. The repair always creates a full tree backup first, applies every
selected category in one transaction and re-scans afterwards. Ambiguous
issues — event owner problems, orphan notes/citations/names/drafts,
duplicate events, same-person spouse families and unclassified foreign
keys — remain review-only. Missing or contradictory facts stay in
**Research > Problems**; name and place normalization stays in DataClean and
PlaceClean.

## DataClean

**Tools > DataClean…** previews batch normalization of person and place
names before anything changes:

- Names are trimmed, whitespace is collapsed, spacing around punctuation is
  repaired, and obviously all-uppercase or all-lowercase tokens are converted
  to conservative title case. Mixed-case forms such as `McDonald`, short
  acronyms/initials, and particles such as `van der` are preserved.
- Place names receive the same treatment plus normalized comma spacing.
  Places whose case-insensitive normalized names match are merged: events,
  notes, media links and task links move to the surviving place, coordinates
  are kept, and duplicate place rows are deleted.
- Every proposed primary-name, alternate-name, place-rename and place-merge
  row has a checkbox. The dialog shows before → after values, event counts,
  and the number of duplicates being merged.
- **Apply selected** asks for confirmation and applies the chosen rows in one
  transaction. The People, Places and inspector data reload afterwards.

No schema change is required; DataClean only changes name text and merges
existing place records.

## PlaceClean

**Tools > PlaceClean…** or **PlaceClean…** in the Places tab standardises
repeated comma-separated place components across the tree:

- Every distinct component is listed with its observed spellings, usage
  counts and an editable standard spelling.
- Components are grouped case-insensitively and whitespace-insensitively,
  so `PARIS` and `paris ` share one row.
- Checking a row applies the standard spelling to every place that uses that
  component; unselected components stay untouched.
- The live preview lists every place rename and detects places that will
  become duplicates.
- Conflicting duplicates merge into the busiest place, moving events, notes,
  media links and task links and retaining coordinates.
- **Apply selected** asks for confirmation and runs in one transaction.

No schema change is required.

## Geocoding places

**Tools > Geocode Places…** or **Geocode…** in the Places tab looks up
coordinates for places that are missing a latitude or longitude:

- Online lookups stay disabled until **Settings > Places > Allow online
  place lookups** is enabled. Place names are sent to
  [OpenStreetMap Nominatim](https://nominatim.openstreetmap.org/) only when
  a lookup is started.
- The dialog filters and selects places, shows progress and can cancel a
  running batch. Uncached requests are throttled to one per second.
- Results show the provider's matched name and decimal coordinates.
  Matches are previewed and only checked results are written.
- Positive and negative results are cached in the tree's `geocode_cache`
  table. **Clear cache** retries previously missing places.
- OpenStreetMap attribution: data © OpenStreetMap contributors, ODbL.

The v21 cache table is the only schema addition; place names and
coordinates keep their existing schema.

## Map

The **Map** tab plots every geocoded place on a Web Mercator map:

- Markers are sized by event count. Hovering shows the place name,
  coordinates and event count; clicking opens the place in the Places tab.
- Drag to pan, scroll or use **+**/**−** to zoom, and **Fit places** to frame
  the current selection.
- The coordinate grid and markers work fully offline.
- Choose **All places** or a named person group. A group filter includes
  places from its members' person events, witness events and spouse-family
  events, and uses the group colour for the markers.
- Missing coordinates are summarised in the sidebar with a shortcut to
  **Geocode Places**.

Enable **Settings > Places > Allow online map tiles** to show an
OpenStreetMap raster basemap. Tiles are requested only for the visible map,
cached under the operating system's cache directory
(`stemma-flow/tiles/{z}/{x}/{y}.png`), and attributed to
[OpenStreetMap contributors](https://www.openstreetmap.org/copyright).
Disabling the setting leaves the offline coordinate view intact.

## Gazetteer search

**Gazetteer…** in the Places tab, or **Tools > Gazetteer Search…**, looks
up a place in the OpenStreetMap gazetteer:

- It uses the same opt-in as online place lookups: **Settings > Places >
  Allow online place lookups**.
- Type a name and press **Search**. Results show the full display name,
  settlement/administrative type and decimal coordinates.
- Results are cached for the session; **Refresh** repeats the request.
- **Use in place editor** fills the selected place draft or starts a new
  place with the chosen name and coordinates. Saving remains an explicit
  review step.
- **Show on map** clears any group filter, centres the Map tab on the result
  and switches to it.
- Attribution: search by OpenStreetMap Nominatim, data © OpenStreetMap
  contributors, ODbL.

No schema change is required.

## Find Everywhere

**Tools > Find Everywhere…** or **Ctrl+Shift+F** opens a modeless global
search dialog. Enter a term and press Enter or click **Search**; matching is
case-insensitive and whitespace-tolerant, including non-ASCII text.

Results are grouped by record type and clicking one opens the record:

- **People** — names, alternate names, notes, vital data, facts, event
  participants, citations and association labels
- **Couples** — spouse names, marriage and family facts, notes and citations
- **Places** — names and notes
- **Sources** — source fields, notes and citation page text
- **Repositories** — names, addresses, notes and linked-source details
- **Tasks** — titles, descriptions and folders
- **Groups** — names and descriptions
- **Media** — captions, paths, formats and notes
- **Fact Types** — labels, keys, categories, GEDCOM tags and roles

Nested text is folded into its owning record, so a matching fact or note
returns the person, couple or source that owns it. Up to 25 hits are shown
per type, with a prompt to refine the search when a group is truncated.
Searching runs on demand and does not require a schema change or index.

## Search and replace

**Tools > Search and Replace…** performs literal replacement across selected
record text:

- primary and alternate person name fields
- place names
- all note bodies
- stored media file paths

**Match case** is enabled by default; clearing it enables case-insensitive
matching. Replacing with an empty string deletes the matched text.

**Preview changes** lists every affected field with its owner and
before → after values. Rows are individually selectable with select-all and
select-none actions. Nothing is written until **Apply selected…** is clicked
and the explicit confirmation is accepted.

Selected changes are applied in one transaction and use optimistic
before-value checks, so a record edited after the preview aborts the whole
replacement instead of being overwritten. Media path replacement updates the
stored database path and keeps a custom format, refreshing a derived format
when the extension changes; files on disk are not renamed. After applying,
the People, Places, Notes, Media and inspector views reload.

No schema change is required.

## Bookmarks and navigation

Navigation uses two rows. The system bar keeps the global menus
(**File**, **View**, **Tools**, **Reports**, **Bookmarks**). The workspace
toolbar below it starts with chevron **Back**/**Forward** buttons and a star
bookmark toggle, followed by a separator and the view tabs
(**Graph View**, **People**, **Couples**, **Associations**, and so on). The
same star is available in the person inspector and pinned editor.

- **History** keeps the last 50 selected people for the current session.
  Back/Forward selects and centres the person on the graph; tabs and graph
  modes stay where the user left them. New selections after going Back drop
  the forward entries, and deleted or merged people are pruned automatically.
  Shortcuts are **Alt+Left** and **Alt+Right**.
- **Bookmarks** are persistent per tree and are removed automatically when
  the person is deleted. The star toggles the current person, the Bookmarks
  menu lists saved people in insertion order and offers per-person removal.
  **Ctrl+Shift+D** toggles the selected person's bookmark.
- Both controls use the current surname-first display setting.

## Events view

The **Events** tab lists every event in the tree in a virtualized, filterable
table. Its category column comes from the fact type catalogue, so the same
view covers vital events, censuses, baptisms, family events, LDS ordinances
and custom facts.

- The category combo filters by the categories present in the tree; events
  without a category appear under **Other**.
- The text filter searches the category, event label and type, date, place,
  owner names, description, temple and ordinance status.
- Category, event, date, owner and place columns are sortable. Dates use the
  GEDCOM-aware timeline ordering, and undated events stay at the end.
- Person events link to the person. Family events show both spouses and link
  to each one. Place names open the Places tab with that place selected.
- Private events are marked and can be hidden with **Show private**.
- The view is read-only. Editing remains in the person/family editors and the
  place-usage event editor; this tab does not create or delete events.

## Notes view

The **Notes** tab lists every first-class note in the tree in a virtualized,
filterable table. Source, repository and media note fields remain in their
own editors and are not included.

- The text filter searches note bodies, owner labels, owner details and owner
  type. The type combo filters Person, Family, Event, Citation and Place
  notes.
- Type, owner, note and updated columns are sortable, and the table shows the
  visible and total note counts. Header labels are plain text; the active
  sort is shown in bold. Column widths adapt to the available space so larger
  fonts and zoom levels keep the right-hand columns visible.
- The table shows a one-line preview; clicking a row selects the note and
  opens its full wrapped text, owner details and timestamps in the detail pane
  below the table. Long notes scroll inside the pane.
- Notes attached to private owners are marked **private** and can be hidden
  with **Show private**.
- Clicking the owner opens that record: people focus in Graph View, families
  open Family view, events open the event editor, places open the Places
  editor and citations open the selected citation in the Citations tab.
- **Edit** in the row or detail pane opens the shared notes dialog with that
  note already selected for editing; adding and deleting notes stays in the
  same dialog. Saving or deleting a note refreshes the list.

## Citations view

The **Citations** tab lists every canonical citation in the tree in a
filterable, virtualized table. Each citation appears once even when it is
reused by multiple events, with the full set of uses shown in the detail pane.

- The text filter searches source titles, page/reference, citation date,
  data text, quality ratings, usage event labels, dates, places and owner
  names. The source combo filters to citations of one source.
- Source, owner, page, date and quality columns are sortable. Header labels
  stay plain text with the active sort in bold, and column widths adapt to
  the available space so larger fonts and zoom levels keep all columns
  visible. Citation dates use GEDCOM-aware ordering with undated entries last.
- Citations attached to private events or owners are marked **private** and
  can be hidden with **Show private**. Citations with no event links appear
  as unlinked.
- Clicking a row selects it and opens the detail pane below: the source link
  opens the Sources tab, every usage event opens the event editor, owner
  names open the person or family, and the full page, date, quality fields
  and any imported media type/data text are shown.
- The page, citation date and source/information/evidence/certainty fields can
  be edited in the detail pane and saved across every use. **Notes…** and
  **Tasks…** reuse the shared dialogs for the selected citation.
- Adding, attaching, reusing, detaching and deleting citations remain in the
  inspector Citations card.

## Date calculator and calendar

**Tools > Date Calculator…** opens a modeless date tool with two modes:

- **Difference** reports the total days and the whole-year/month/day
  difference between two full dates, including a note when the second date
  is earlier.
- **Add / subtract** applies a whole number of days, months or years to a
  base date and shows the resulting GEDCOM date and weekday.
- **Convert** translates a full date between the Gregorian, Julian, Hebrew,
  French Republican, Persian and Islamic calendars. The source date may
  include a GEDCOM calendar escape; otherwise the selected source calendar
  is used. Results use the target calendar’s month tokens.

Date fields for birth, death and task due dates have a **Cal** button that
opens an anchored calendar. It supports exact days, **This month**
(`JAN 1850`) and **This year** (`1850`), plus Today and Clear. A calendar
selector switches between Gregorian, Julian, Hebrew and French Republican;
the grid follows that calendar’s month lengths, leap years and weekday
offset, and selecting a day writes the corresponding GEDCOM escape. The
calendar uses the local system date for Today.

## Soundex calculator

**Tools > Soundex Calculator…** computes phonetic codes for a name using:

- **American Soundex** — the standard four-character NARA code
- **Daitch–Mokotoff Soundex** — six-digit codes with all possible variants
- **Cologne Phonetic** — the German Kölner Phonetik code

Enter a second name in **Compare with** to show each method's codes side by
side and mark whether they match. Matching is exact for Soundex and Cologne,
and any shared code for Daitch–Mokotoff.

Common accented Latin letters are folded to ASCII before encoding;
punctuation and non-Latin letters are ignored. The calculator is read-only
and does not currently change duplicate scoring.

## Event comparison

**Tools > Event Comparison…** opens a read-only side-by-side comparison of
two people's events. The first person is prefilled from the tree root when
available and the second from the current selection. Each person's own
events, family events where they are a spouse and events where they are a
participant are included, and events are grouped by fact type in
chronological order with undated events last.

An event is marked **shared** when the same event record is linked to both
people, and **same details** when a separate event records the same fact
type, date and place. Events with no date and no place are never treated as
matching details. Private events remain visible in this internal research
view with a **private** marker. The tool never writes to the tree.

## LDS ordinances

The five LDS ordinances are modelled as events:

- **LDS Baptism** — GEDCOM `BAPL`
- **LDS Confirmation** — `CONL`
- **LDS Endowment** — `ENDL`
- **LDS Sealing to Parents** — `SLGC`
- **LDS Sealing to Spouse** — `SLGS`

Each ordinance stores its date, place and event privacy flag plus the GEDCOM
`TEMP` temple code and `STAT` ordinance status. `SLGC` also stores the
family it seals the child to through `FAMC`; `SLGS` belongs to the spouse
family through the event's `family_id`. Temple codes and statuses are free
text with standard suggestions, so vendor-specific or legacy values survive
import and export unchanged.

The inspector shows the temple and status on LDS facts. **LDS ordinances…**
opens a person-centred editor listing the person's own ordinances and the
sealing-to-spouse ordinances for their families. Ordinances can be added,
edited and deleted there; the editor offers the type-specific status values
and the relevant parent or spouse family. Deleting an ordinance also removes
its citations, notes, media and task links through the normal cascade.

LDS ordinances follow the same report, timeline, event comparison and
privacy rules as other facts. They are omitted with living or private people
during export, and `SLGC` writes its `FAMC` pointer only when the sealing
family is visible.

## Native file dialogs & background jobs

- `gui::dialogs::{pick_gedcom_import_path, prompt_gedcom_export_path,
  prompt_new_tree_path, prompt_backup_path, pick_backup_restore_path,
  prompt_restore_target}` open the native open/save dialogs through `rfd`
  filtered to GEDCOM, SQLite or ZIP; cancelling the dialog yields `None`
  rather than an error.
- `app::StemmaApp` tracks the active tree as `Option<PathBuf>` and runs the
  dialogs, file I/O and SQLite work on a spawned worker thread, reporting
  through an `mpsc` channel that `poll()` drains each frame, so the render
  loop never blocks: `begin_import()` (into the active tree),
  `begin_import_new()` (fresh database), `begin_export()`,
  `begin_backup()`, `begin_restore()`, `begin_maintenance()`,
  `activate_tree()`, `close_tree()`, `status()`, `is_busy()`. Person edits
  go through the synchronous `add_person`, `delete_person`, `edit_person`,
  `add_parent`, `add_spouse` and `add_child`, each opening its own
  connection, writing through `db::people` and bumping
  `import_generation()` (also bumped by imports) so every view reloads; the
  canvas-facing `selected_person_id()` tracks the focused person.
- `app::{create_tree, perform_import, perform_export}` expose the
  dialog-free paths (used by the unit tests) for schema creation, streaming
  imports and UTF-8 exports; `backup::{backup_tree, restore_backup}` do the
  same for ZIP archives.

## Welcome dashboard & tree lifecycle

On launch the window reopens the last tree it used whenever that database
still loads; otherwise it shows a centered welcome dashboard
(`gui::welcome`) instead of an empty canvas. The view switches the moment
a tree becomes usable:

- **Create New Family Tree** — native save dialog (`*.db`/`*.sqlite`),
  schema initialisation (`app::create_tree`, milliseconds, runs inline) and
  the canvas appears within the same frame.
- **Open Tree** — native open dialog (`*.db`/`*.sqlite`) for an existing
  database; the file is validated first and switches the view on success
  (also available as `File > Open Tree…`).
- **Import GEDCOM File** — background worker picks the source `*.ged`, then
  a fresh target database, runs the streaming importer and activates the
  result through the `TreeReady` job event; progress shows in the status
  bar while the UI stays responsive.
- **Recent trees** — opened or imported databases are remembered (capped
  at 8, deduplicated) through `eframe`'s built-in persistence and listed on
  the dashboard and under `File > Recent`; clicking one re-opens it, and
  entries whose file no longer loads are dropped automatically. The most
  recent entry is what the app reopens on launch.
- The `File` menu lists **New Family Tree…**, **Open Tree…**,
  **Import GEDCOM…** (into a fresh database from the dashboard; into the
  open tree once one is active), **Export GEDCOM…** (enabled once a tree is
  open; opens a privacy options dialog before the file picker), **Recent**,
  **Close Tree** (unloads the active database and
  returns to the dashboard), **Settings…** (the appearance dialog) and
  **Quit**. The menu bar keeps a muted
  **Active Tree: &lt;file&gt;** label on its right edge whenever a database
  is loaded.

GEDCOM export excludes living people and private people/facts by default.
The export dialog can include either category and adjusts the automatic
living-age threshold (default 110 years); manual living overrides always
win. Included private or living people carry `1 RESN privacy`, and
included private events carry `2 _PRIV Y`. Family links to hidden people
are removed, and families with no visible member are not exported.

## Graph View, People, Couples, Associations, Places, Media, Research, Fact Types, Sources & inspector

With a tree open the `eframe` window (1200x800) shows a tab bar of the main
views, wrapping onto another row when the window or font size is too narrow
(the app always launches on Graph View):

- **Graph View** — the interactive canvas: opening (or reloading) a tree
  **fits the whole scene** inside the viewport, then **Pan** with the
  middle mouse button or by dragging the background with the left button
  (drags that start on a person do not pan), **Zoom** with the mouse
  wheel, cursor-anchored, 0.02x - 3.0x, and **Select** with a left click;
  the selected node gets a blue accent border. **Double-click** a node to
  select it and open the pinned full person editor. Clicking empty space
  clears the selection. The graph toolbar switches between **All**,
  **Pedigree**, **Family** and **Descendants** charts. Pedigree pins the
  selected person as root, offers 5 or 6 generations (the root counts as
  generation one), includes every parent family, and shows ancestors only.
  Pedigree uses a dedicated family-aware layered layout: the root is
  bottom-centred, parent couples sit above their ancestry child, and
  shared ancestors remain single nodes with secondary paths. Family view
  pins the selected person as family root, prefers their spouse
  family (falling back to the parents' family), and shows the couple plus
  direct children only; a selector switches between multiple spouse
  families. Descendants view pins a root, offers 2–7 generations (the root
  counts as generation one), includes descendant spouses and all descendant
  families, and stops at the selected depth. All specialised views use
  **Set selected as … root** to re-root without changing the pinned editor.
  Family and Descendants share the generic layout, which assigns coordinates rank by rank: marriage compounds
  keep their generation, children are ordered by their parents' positions,
  and siblings stay grouped without letting one wide descendant row push a
  whole branch sideways. Generation rows use a deliberately generous
  vertical gap so node boxes, union drops, family trunks and child drops
  remain visually separate. Multi-generation parent links are routed
  through clear side lanes so they cannot cut through unrelated nodes.
  Coloured groups and person labels add an edge accent and up to two small
  label chips to matching nodes; the full badge list appears in the People
  **Labels** column and the person editor.
- **People** — a virtualized `egui_extras::TableBuilder` grid. The
  **Columns…** dialog shows/hides, reorders and resizes columns; visibility,
  order and widths persist globally in `config.toml`. Available columns
  cover name pieces, nickname, gender, birth/death dates and places, age at
  death, notes preview, event/citation/media/task/group/association counts,
  coloured Labels, and last-updated time; Actions always stays last. Defaults preserve the
  former Watch List layout. Filtering matches all name pieces plus notes;
  header clicks sort any visible column. Clicking anywhere in a row selects
  it, double-clicking or **Edit** opens the pinned editor, and **Delete**
  confirms before cascading. **+ Add Independent Person** inserts an unnamed
  draft.
  **Advanced…** opens a modeless criteria dialog that filters the same grid.
  Name, alternate-name, gender, birth/death year range, place, fact type,
  fact text and full-note criteria are combined with AND semantics; an
  **Advanced search active** indicator and **Clear search** action show and
  remove the filter. The simple filter composes with the advanced criteria,
  and sorting and editing keep working. Named rules can be saved from the
  dialog and loaded later from its **Saved searches** chooser; saving under
  an existing name updates that rule. The rule list is stored globally in
  `config.toml`, so it is available across trees, while the active search
  itself stays in memory.
- **Couples** — a virtualized, filterable and sortable list of families with
  at least one recorded spouse. Columns show neutral Partner 1/Partner 2
  names, first-marriage date and place, child count and an **Open family**
  action. Partner names select on click and open the pinned editor on
  double-click. **Open family** switches to Graph View → Family mode with
  that exact family selected. Single-parent families remain visible with a
  blank partner cell.
- **Associations** — a sortable/filterable list of directed person
  associations with From, Associate and Relationship columns. Either name
  selects on click and opens the pinned editor on double-click. **Edit**
  reuses the association dialog; **Delete** asks for confirmation.
  Relationship labels, source and target are shown exactly as stored; no
  synthetic reverse rows are created.
- **Root person and relationships** — each tree stores its own root.
  **Set as root** / **Clear root** appear in the quick inspector, pinned
  editor and People row actions. The People view includes a visible
  **Relationship to Root** column, and inspector headers show the selected
  person's relationship. Labels cover ancestors/descendants, siblings,
  aunts/uncles, nieces/nephews, cousins and direct spouses; unrelated
  people and spouses of blood relatives get explicit fallback labels.
- **View > Surname-first names** — a per-tree toggle that renders composed
  names as `Surname, Prefix Given Middle Suffix` (for example
  `King, Dr. Ada Lynn Jr.`) in graph labels, the People view's composed name,
  the inspector, relation and witness pickers, place usage and alternate
  names. The separate Given Name and Surname columns keep their normal
  order, and GEDCOM output stays canonical. The preference lives in the
  tree database, so reopening the file restores it.
- **Notes** — the person inspector **Notes** card displays that person's
  note text directly, wrapping long notes inside the scrollable panel, and
  its **Edit notes…** button opens the reusable dialog for adding, editing
  and deleting notes. If the person has exactly one note, **Edit notes…**
  opens that note directly in edit mode; with multiple notes it opens the
  list so one can be selected. The dialog also opens from the
  **Families** card, vital and other fact rows, each citation and the
  place editor. The **Notes** tab aggregates every plain-text note in the
  tree; see **Notes view** below. Notes save independently of the person
  form.
- **Places** — a filterable, sortable grid of the tree's shared place
  records with type, parent, event counts, notes, latitude and longitude.
  The editor changes the canonical name, place type, enclosed-by parent,
  existence date, decimal-degree coordinates and alternate names; renaming
  a place updates every event that references it. The parent picker never
  offers the place itself or its descendants, and saving rejects cycles.
  Deleting a parent detaches its children; deleting a place asks for
  confirmation and clears the place from its events. The editor also lists
  every event that uses the place; clicking a person or either marriage
  spouse opens their inspector without leaving the Places tab, and
  **Edit event** changes the event date, description and privacy in place.
  Read-only
  place displays can show comma components in reverse order; the stored
  name and GEDCOM output keep the canonical order. Coordinates round-trip through
  `MAP`/`LATI`/`LONG`; place notes open in the shared notes dialog and
  remain local to the tree.
- **Media** — a filterable media list with background-decoded image
  thumbnails (128 px, decoded off the UI thread) and a bounded LRU texture
  cache, plus format/path fallbacks, a missing-file marker and link counts. The editor
  stores an external file path, format, caption and notes; **Browse…**
  fills path/format/caption from a chosen file. Media files under the tree
  folder are stored relative to the database and resolved when opened, so
  moving the tree and its media together keeps the links working; external
  files stay absolute. The editor shows the stored path and a hint when it
  is relative. New files can instead be **copied into the tree** under its
  `media/` folder; collisions get a numeric suffix (`photo-1.jpg`), the
  original stays in place, and files already inside the tree are not
  duplicated. The attachment dialog offers the same choice. Deleting a
  media record never deletes a copied file. **Media…** dialogs
  on person, family, fact, source and place records list attached media,
  attach existing records, add a file directly and detach links.
  Citation/place media now round-trip through GEDCOM; copying files into the
  tree remains deferred. Media attached to a person can be marked as that
  person's **portrait** in the editor and is used by the photo tree.
  The editor also shows an **EXIF metadata** section. It reads all tags
  read-only, flags GPS location data, and lets the user edit
  `ImageDescription`, `Artist`, `Copyright` and `DateTimeOriginal` for JPEG,
  PNG and WebP. Saving writes to the original file, keeps a one-time
  `<name>.stemma-original` backup, preserves every other EXIF tag, and
  atomically replaces the file through a same-directory temporary copy.
  **Remove GPS data** and **Remove all metadata** use the same backup and
  replacement workflow. Thumbnails apply the EXIF orientation before
  scaling, so rotated phone photos display upright. GIF/BMP files and
  missing paths remain read-only; symbolic links are refused. Because share
  bundles copy the referenced file, EXIF (including GPS) travels with it.
- **Media albums** — the Media sidebar lists general and per-person albums.
  Create or edit an album with a name, description and optional person, drag
  media onto album rows to add them, drag within an album to reorder, and
  use **Remove** to take an item out. Media may belong to multiple albums.
  The media editor lists memberships and offers an **Add to album** selector.
  Albums and ordering are metadata only; source files are never moved or
  copied. Deleting an album keeps its media, while deleting a person removes
  that person's albums.
- **Media repair** — **Repair missing…** in the Media tab, or **Tools >
  Repair Media…**, lists records whose files cannot be found. **Locate…**
  chooses a replacement file and keeps the record's caption, notes, links and
  album memberships. **Search folder…** scans a folder recursively, previews
  unique filename matches as old → new paths, and applies only checked rows;
  ambiguous and unmatched files remain listed. The media editor also offers a
  **Locate…** button when its current path is missing.
- **Photo Tree and Scrapbook** — **Reports > Photo Tree…** exports a
  printable ancestor chart as one HTML file with embedded portraits, names,
  dates and family connectors. Choose a root person and two to six
  generations. **Reports > Scrapbook…** exports selected general or per-person
  albums as printable album pages with photos, captions and descriptions.
  Both documents open in the browser and include a print toolbar; missing or
  unsupported images render as placeholders.
- **Pedigree Charts and Family Group Sheets** — **Reports > Pedigree Chart…**
  exports a numbered ancestor chart where each box carries its Ahnentafel
  number (root `1`, father `2n`, mother `2n + 1`), name, birth and death
  dates and places, with optional portraits. **Reports > Family Group Sheet…**
  exports one family as a printable page with spouses, their parents,
  marriage details, non-vital facts and a children table with birth and
  death dates and places; non-birth child relationships are labelled.
  Single-parent families and families without a recorded marriage are
  supported. Both reports are single-file HTML with a
  print toolbar, like the photo tree and scrapbook.
- **Genealogy Lists** — **Reports > Ahnentafel List…** exports numbered
  ancestors grouped by generation, with birth and death dates and places
  plus every spouse and marriage. **Reports > Descendant List…** exports an
  **Indented** full descendancy with one indentation level per generation,
  or a **Direct line** to a chosen descendant. Descendant numbering can be
  **d'Aboville** (`1.1`, `1.2`, `1.1.1`) or **Henry** (`11`, `12`, `111`).
  Indented lists cover two to seven generations; direct lists follow the
  full blood line. Both are single-file printable HTML with a print
  toolbar.
- **Fan Chart** — **Reports > Fan Chart…** exports a radial ancestor chart
  with a 90°, 180°, 270° or 360° span and any start angle with
  Top/Right/Bottom/Left presets. Sectors show names and birth/death years;
  unknown ancestors remain as blank sectors so research gaps stay visible.
- **Hourglass & Bow-tie** — **Reports > Hourglass & Bow-tie…** exports a
  combined ancestor/descendant chart around a chosen root. **Hourglass**
  places ancestors above and descendants below; **Bow-tie** transposes the
  same layout so ancestors sit left and descendants right. Ancestor and
  descendant generations are chosen independently (2–6), and cards show
  names with birth/death years.
- **Wall Charts** — **Reports > Wall Charts…** exports a large-format
  ancestor or descendant chart with names and birth/death years. Choose
  A3–A0 paper with landscape or portrait printing, and embed any image
  from the tree's media library behind the chart with adjustable opacity.
- **Vector chart export** — **Photo Tree**, **Pedigree Chart**, **Fan
  Chart**, **Hourglass & Bow-tie** and **Wall Charts** dialogs include an
  **SVG…** button that saves the inline chart as a standalone SVG with its
  styles and embedded images. The main **Export…** button keeps using the
  global report format from Print Settings.
- **Family History Books** — **Reports > Family History Book…** composes
  multiple books per tree from text chapters, individual summaries, family
  group sheets, person timelines, photo albums and group rosters. Chapters
  can be reordered and exported as one cover-and-contents document in the
  global report format, with duplicate report headers and page rules
  trimmed for a unified book layout.
- **Static Website** — **Reports > Static Website…** writes a folder of
  linked HTML pages with an index and search, surnames, people, families,
  places, sources, repositories, a media gallery and an optional SVG
  pedigree chart. Media files are copied into the site. Private people are
  omitted; living people keep their names but their dates, places, facts,
  notes and media are hidden. Publishing is left to the user.
- **Share Bundle** — **Tools > Share Bundle…** writes a portable folder
  containing a database snapshot, copied media with relative paths, a
  README and a manifest. Media that cannot be found stays visible in the
  bundled database as a relative `missing/…` placeholder, and the manifest
  records file names rather than source paths, so a bundle does not reveal
  the sender's folder layout. The status line reports total bundle size and
  database size separately. The folder can be copied to USB or another
  machine; the complete tree, including private and living people, is
  included, so share it only with trusted recipients.
- **Individual Reports** — **Reports > Individual Summary…** exports one
  person as printable HTML with a portrait, vital data, all facts, parents,
  spouses with marriage details, children and optional notes.
  **Reports > Individual List…** exports the current People list exactly as
  filtered, sorted and configured, using its visible columns in landscape
  layout. Both are single-file documents with a print toolbar.
- **Kinship and Relationship Reports** — **Reports > Kinship Report…**
  lists every other person with their relationship to a chosen subject,
  birth and death dates and places, sorted by relationship with unrelated
  people last. **Only relatives** hides unrelated people.
  **Tools > Relationship Calculator…** now includes **Print report…**,
  which exports the current pair as printable HTML with the relationship
  label, nearest common ancestor and shortest parent/child/spouse path.
- **Calendar Reports** — **Reports > Calendar Reports…** exports
  **Birthdays** or **Anniversaries** for the next twelve months, or a
  **Year calendar** with twelve month grids. Lists show the occurrence
  date, person or couple, the age or years reached and the place; the
  calendar marks births, marriages and deaths in each day cell. Only
  exact day/month dates are included, and leap-day events fall back to
  28 February in non-leap years.
- **Timeline Report** — **Reports > Timeline Report…** exports one person's
  birth, death, marriages and every recorded fact in chronological order,
  with the age reached, or the same timeline for all members of a research
  group. Shared marriages and events appear once; facts without a usable
  date are listed in a final **Undated** section.
- **Lists & Statistics** — **Reports > Lists & Statistics…** exports all
  stored places with event counts and coordinates, all sources with author,
  publication, citations and repositories, all repositories with address
  and source counts, or a statistics report with record totals, people
  completeness and event-type counts. Every list is single-file printable
  HTML with a print toolbar.
- **Cleanup Reports** — **Reports > Cleanup Reports…** exports possible
  duplicates with both people's vitals, score and match reasons, or all
  open missing-information and chronology problems while excluding
  dismissed alerts. Duplicate scanning blocks by surname Soundex so only
  likely pairs are compared.
- **Print Settings** — **Reports > Print Settings…** customises each report
  independently with print-only header and footer text (`{report}`,
  `{tree}` and `{date}` placeholders), an optional 8–40 mm page margin,
  a font family and a base body size from 6–24 pt. Settings persist in the
  application config and apply to every HTML and PDF export; empty fields
  keep the report's designed defaults. The other formats include the
  header/footer text but use standard page styling.
- **Report formats** — **Reports > Print Settings…** also chooses a global
  **HTML**, **PDF**, **OpenDocument**, **RTF**, **LaTeX** or **plain text**
  save format. Report buttons read **Export…** and the native save dialog
  uses the matching extension. PDF is rendered from the same decorated HTML
  through an installed Chromium, Chrome, Edge or wkhtmltopdf, so print
  profiles and charts are preserved; if no renderer is available, export
  HTML and use the browser's print-to-PDF dialog. OpenDocument (`.odt`)
  embeds report images and chart SVG; RTF embeds PNG/JPEG images; LaTeX
  writes images to a sibling `<name>-assets` folder. RTF, LaTeX and plain
  text represent charts as a text outline.
- **Research** — sub-tabs for **Tasks**, **Groups** and **Problems**.
  Problems surfaces focused missing data and contradictions: unnamed people,
  missing birth dates, impossible chronology, implausible parent ages,
  marriage dates outside a spouse's lifetime and multiple birth/death
  events. Clicking an alert selects the affected person; **Not a problem**
  dismisses that exact alert persistently and **Reset dismissals** restores
  them. Tasks form a research log with title/goal, description/results,
  open/done status, priority, folder, due date, completion time and
  linked-record counts; filters cover text, status and folder. **Print log…** exports the current
  filtered research log as print-ready HTML, grouped by folder with the
  research-log/results text and opened in the default browser for printing
  or PDF creation. Groups have an editor for name, description and either
  manual membership or a dynamic rule built from the same criteria as
  Advanced Search. Rule membership updates automatically as people change;
  switching back to manual restores the preserved stored members. Groups can
  optionally carry a colour for graph and table labels. The **Labels**
  sub-tab manages independent coloured person labels with their own manual
  membership; labels and group names appear as graph chips, in the People
  Labels column and in the person editor. **Print group…** exports a printable
  HTML roster with names, dates and places. **Tasks…** dialogs on people,
  families, facts, citations, sources,
  places and media attach existing tasks and detach links. Tasks and groups
  remain app-only.
- **Fact Types** — a filterable, sortable grid of the built-in and custom
  fact types with category, scope, kind, GEDCOM tag, role count and event
  usage, plus an editor. Custom types get an immutable generated key and a
  unique GEDCOM tag; built-in metadata is read-only. Roles are defined per
  fact type (for example Owner or Witness) and feed shared-event witnesses;
  deleting a custom type is blocked while events use it. Custom tags
  round-trip through GEDCOM.
- **Sources** — a searchable list of the tree's sources with citation
  counts, plus an editor beside it. A source is either free-form or uses one
  of five built-in Evidence Explained style templates (book, census,
  certificate, website, cemetery memorial). Free-form sources store their
  own footnote, short footnote and bibliography; the per-citation page is
  appended (or substituted for `{page}`) in the live preview. Templated
  sources show the same three forms from their fields and cache their mapped
  fields into the GEDCOM-compatible source columns on save; required fields
  disable saving until filled. Sources can be merged: the survivor keeps its
  template and non-empty values, while citations, repositories, fields and
  media/task links move from the absorbed source. Switching templates carries
  matching values, seeds title and author, and replaces free-form citation
  text with the template rendering; the live preview shows the result before
  saving. Citations are attached, reused and rated from the inspector's
  Citations card, with page, citation date and evidence quality; the
  **Citations** tab provides the global list, usage detail and field editing
  described above.
- **Repositories** — a filterable, sortable grid of repositories with a type
  column and linked source counts, plus an editor for name, type, multiline
  address, email, website and notes and the linked sources (call number and
  media type). Links are added through a source picker and removed from the
  editor; deleting a repository asks for confirmation and removes its source
  links. Repository metadata, contacts and links round-trip through GEDCOM
  `NAME`/`_TYPE`/`ADDR`/`EMAIL`/`WWW`/`NOTE`; plain `TYPE` is accepted on
  import.
- **Modeless Person Editor** — **Open full editor…** in the quick
  inspector opens a resizable floating window pinned to that person. It
  keeps the complete profile, names, vitals, families, associations, facts,
  relationships, citations, privacy, groups, notes, media and tasks in one
  scrolling screen. Browsing the graph or People view changes the quick
  inspector but never retargets the editor. Clicking a parent or spouse name
  switches the editor to that person and moves the main selection with it;
  a small **Focus** action still shows them on the graph. Children and
  siblings keep graph-focus behavior. Saving writes the pinned person, and
  closing or switching with unsaved profile/vital changes prompts
  Save/Discard/Cancel. Other cards continue saving immediately.
- **Person Inspector** — a right-side panel shown whenever a person is
  selected, with a pinned **×** button that closes it by clearing the
  selection. **Open full editor…** pins a modeless editor without replacing
  the quick inspector. It is laid out as full-width framed cards in a
  scrolling body with the accent **Save Changes** footer pinned below,
  enabled only once a first or last name is present. The top card combines
  the full-width header bar — full name, gender, lifespan summary,
  bookmark and root actions, and the close button — with the profile
  editors (prefix, given name, middle name, surname, suffix, nickname,
  gender). Profile, Vital Facts and alternate-name labels share a fixed
  label column and aligned input column; the **Names** card edits typed
  alternate names (including Married) and **Vital Facts** edits
  birth/death dates *and places* — the date fields accept GEDCOM or ISO
  input, and an invalid date shows an inline message and disables saving —
  followed by an **Other Facts**
  card listing imported non-vital facts with their labels, dates, places,
  values and derived age when the birth date is usable; facts the person
  witnessed also appear with their role and principal, and **Add/Edit
  witnesses** opens a participant editor with people search and the fact
  type's roles. Birth/death facts stay in Vital Facts unless they have
  witnesses; Vital Facts also shows the age at death. Spouse rows carry a
  **Witnesses** action for the marriage event and the selected person's age
  at that marriage. A **Privacy** card marks the person private, overrides
  auto living status (Auto/Living/Deceased) and lists every own or family
  event with a private checkbox. A **Citations** card
  that attaches a source to the birth, death or a family marriage event and
  records the page, the Evidence Explained source/information/evidence
  quality and the GEDCOM certainty (each optionally "Don't know"). It can
  reuse an existing citation of the source; shared citations show how many
  facts use them, detach from one fact or delete everywhere after a
  confirmation, and edits reach every use. A
  **Relationships** card lists parents, siblings, spouses and children in
  left-aligned rows. Add buttons sit inline at the right of each section
  heading; child rows keep the compact relationship dropdown on the same
  line as the name; spouse rows carry the marriage date/place,
  **Witnesses** and a **Notes…** action for family notes. Clicking a row
  selects that relative on the graph and re-centres the view. The
  role-specific **+ Add father…**, **+ Add mother…**, **+ Add spouse…**
  and **+ Add child…** pop-ups can **search and link an existing person**
  (filtered by role; duplicates, self links and cycles are rejected) or
  create a new one in one step. Parent slots preselect Father/Mother and
  the matching gender, and remain available after a relative exists.
  Remaining family-of-origin or single-parent families appear in a
  **Families** card only when they are not already represented by a
  spouse row. Card actions such as **+ Add Association**, **LDS
  ordinances…**, **Manage media…**, **Manage groups**, **Manage labels**
  and **Edit notes…** sit at the right edge of their card headings.
  **Associations** and **Other Facts** collapse their empty state to a
  single muted line, **Privacy** checkboxes use crisp bordered controls
  with a clear checked state, and when no sources exist the Citations
  card offers an **Open Sources** button. The **Notes** card previews
  notes in a bordered monospace box. Profile and vital fields still commit
  together on save; notes save independently.

`src/gui` builds it from straight SQLite data each time an import or person
mutation finishes; the three largest areas — `gui::layout`, `gui::window`
and `gui::inspector` — are split into focused submodules (scene, graph,
packing, compounds, placement / loading, lifecycle, panels, actions /
form, connections, panel, relation), with the public API and tests kept in
each module's `mod.rs`:

- `gui::canvas::ViewportState` owns pan/zoom with canvas<->screen
  transforms, cursor-anchored zooming (`fit_to` scales and centres a
  bounding box on open) and off-screen culling tests.
- `gui::layout::build_scene` ranks whole couples as one compound (Kahn
  ordering with cycle fallbacks), draws remarriage spouse chains with
  12px union gaps, interlocks sibling subtrees with depth-contour
  packing (24px node gaps), grid-packs disconnected family groups
  toward a 16:9 canvas target (each group box is *measured* from its
  placed nodes, not summed), and spaces ranks 120 apart; names are
  truncated to fit the nodes. A single large connected group still lays
  out as one wide, shallow chart, which the open-time fit then scales to
  the window.
- `gui::connectors::build_segments` routes spouse bars and three-segment
  orthogonal drops (union -> trunk row inside the rank gap -> children)
  as pure geometry. Overlapping family spans receive distinct trunk lanes
  inside the generation gap; unrelated vertical crossings break the
  horizontal trunk with a small underpass gap while true T-junctions stay
  connected. `ConnectorCache` builds that geometry once per scene; pan and
  zoom frames only cull precomputed segment bounds and repaint the visible
  lines.
- `gui::nodes` hit-tests clicks back-to-front and paints nodes, borders
  and zoom-scaled names, culling everything outside the viewport.
- `gui::welcome::show` renders the dashboard card (logo, title, tagline,
  actions, recent list) and returns a `WelcomeAction` for the shell to
  execute.
- `gui::tabs` renders the tab row, `gui::watchlist` owns the grid's
  filter/sort state and emits selection/add/delete events, and
  `gui::inspector` draws the side panel as full-width framed cards
  (merged header/profile, vitals, relationships, notes) around the
  profile editors shared with the relation pop-up, and the relationship
  lists with
  click-to-focus navigation (`InspectorAction::Focus` re-selects the
  person, switches to the graph tab and centres the viewport on the
  node).
- `gui::import_report` renders the **Import Report** window opened after
  a warning-bearing import (virtualized rows, close button, hover for the
  full message), and `gui::settings` renders the `File > Settings…` dialog
  with `gui::theme::apply_config_to_ctx` pushing the chosen theme preference and
  zoom factor into the `egui::Context`; both run live, no restart needed.
- `gui::window::TreeWindow` wires it into `eframe::App`: the `File`
  menu, tab switching, background-job polling, scene reloads (a quiet
  variant keeps pan/zoom through profile edits), watch-list events, the
  inspector panel and relation pop-up, recent-tree persistence, the
  startup settings apply and input handling.

## Relationship calculator

**Tools > Relationship Calculator…** opens a dialog with two searchable
person pickers. The first is prefilled from the tree root when available,
the second from the current selection. Swapping the people reverses the
direction of the relationship. The result shows the same localized label as
the People and inspector views, the nearest common ancestor when present,
and a shortest parent/child/spouse path. Unrelated and marriage-only pairs
use the standard “related by marriage” and “not directly related” falls
back labels. The calculator is read-only and does not change the tree.

## Duplicate suggestions

Before a new person is inserted, stemma-flow scores the name against the
current tree and lists the closest matches with a confidence score and the
reasons (exact or similar name, shared birth/death year, gender, birth
place). Matching ignores case, punctuation and spacing and folds common
diacritics, so `Müller` and `Mueller` compare equal; nicknames are checked
alongside primary given names. **Use this person** selects an existing
record instead of inserting another one, while the normal create button is
always available so a genuinely new person can still be added. The check
runs in the **New Person** dialog opened by the People view's **Add**
button and in the relation picker's **Create new** form, where a suggestion
links the existing person through the same role and cycle validation as
the search picker. **Create blank record** keeps the quick unnamed-draft
workflow.

## Merging duplicate people

**Tools > Merge People…**, or **Merge…** on a People row, opens a
side-by-side comparison. Pick the record to keep and the duplicate to merge
away. Each profile field defaults to the kept value when it is present and
fills blanks from the duplicate; differing values are highlighted and every
row can be switched to the other record. Privacy flags, birth/death dates
and places follow the same choice model, and discarded primary names are
kept as alternate names unless that option is turned off.

Merging is permanent and asks for a separate confirmation. Notes, media,
tasks, group memberships, associations, event participants, alternate names
and the tree root move to the kept person. Facts are moved and exact
duplicates are combined together with their citations, media, tasks and
notes. Spouse and parent families are reassigned, and duplicate families
with the same partner or parent pair are consolidated with their children
and family events. The merged record is then deleted. Records that are
directly linked as parent/child or as spouses are refused so the tree
structure must be corrected first. Unsaved changes in the pinned person
editor also block merging until they are saved or discarded.

## Change history and audit trail

Audit mode is optional per tree (**Settings → Audit trail → Require Change
Explanation on Save (Audit Mode)**). It is off by default, so casual edits
save immediately. The **Researcher name** beside it is stamped on audit
entries; leaving it blank uses `Local User`.

When enabled, the person editor and inspector replace the single Save button
with an explanation field, quick reason presets (adding sources, bio
improvement, changes from a new source, categorization, fixing typos,
formatting, minor corrections, research notes), **Save Draft** and **Full
Save: Commit Changes**. Full Save stays disabled until text or a preset is
provided and writes the profile change, its field-level JSON diff and the
explanation in one transaction. The diff covers names, gender and the
BIRTH/DEATH dates and places (including their `events` rows); notes,
citations, media links, tasks, groups, labels, associations, alternate names
and non-vital events are not audited yet.

**Save Draft** stores a snapshot in `person_drafts` without touching the live
person or writing an audit entry. The draft carries the live profile it was
based on; if that profile changed in the meantime (another save, merge or
place cleanup), the editor warns and Full Save is blocked until the draft is
saved again (rebasing it) or discarded. Deleting a person cascades their
draft.

**Reports → Change History / Audit Log…** lists committed saves with UTC
timestamp, author, affected record, action, changed fields and explanation.
Filter by date range, record text, explanation category or include drafts,
then export the filtered rows as HTML, PDF or CSV. CSV cells are quoted and
formula-prefixed. Historical rows are never deleted when audit mode is turned
off, and they are not included in GEDCOM or website exports.

Backups include audit logs and drafts because they snapshot the tree
database. **Share bundles** ask whether to include research history; the
default is off, in which case the bundled database has `audit_logs` and
`person_drafts` cleared and its manifest records the choice.

## Settings & appearance

`File > Settings…` opens a modal dialog with an **Appearance** section:

- **Language** — English (default), Deutsch, Español, Français, Italiano,
  Русский or 简体中文, applied live and persisted in `config.toml`. The five
  non-English/German catalogs are machine translated and await native-speaker
  review.
- **Theme** — Light, Dark or System; System follows the OS dark/light
  preference through egui's `ThemePreference`.
- **Font size** — a 10–24pt slider driving `ctx.set_zoom_factor` (18pt
  default; 14pt maps to 1.0), so every tab, panel and window rescales in real
  time. Helper, hint and metadata labels use the normal body text size;
  secondary hierarchy is shown with muted color rather than smaller type.
  The Settings window scrolls when its content exceeds the viewport.
- **Places** — **Reverse place-name order** shows comma-separated place
  components largest-first in read-only displays; editors and GEDCOM keep
  the stored order. **Allow online place lookups** opts in to OpenStreetMap
  Nominatim geocoding from the Geocode Places dialog; results are cached in
  the tree. **Allow online map tiles** opts in to the Map tab's
  OpenStreetMap raster basemap; tiles are cached in the OS cache directory.

## Unicode text and fonts

The interface starts with egui's bundled Latin fonts. eframe's
`system_fonts` fallback discovers the operating system's installed fonts for
characters the bundled fonts lack, so CJK, Arabic, Hebrew, Devanagari, emoji
and other scripts render when the OS provides a suitable font.

- No large CJK/Arabic/Hebrew font bundle is shipped with the app.
- The provider memory-maps system fonts and enumerates them on a background
  thread; the first request for a missing glyph may wait briefly for that
  enumeration to finish.
- Linux uses fontconfig through `fontconfig-dlopen`. If non-Latin text shows
  boxes, install `fontconfig` and the relevant Noto script fonts.
- Windows and macOS normally include the needed script fonts.

egui 0.38 provides glyph coverage and HarfRust shaping, but it does not yet
implement full bidirectional (RTL/BiDi) text layout or RTL cursor/selection
behaviour. Pure Arabic or Hebrew labels may display correctly, but
mixed-direction text and RTL editing are not guaranteed. Full BiDi support
depends on upstream egui work.

## Translations

Interface strings live in external `locales/*.toml` catalogs. `build.rs`
discovers every active catalog and embeds it in the binary, so adding a
language requires a new file with the same key set as `locales/en.toml`.
Machine-translation drafts can be kept in `locales/drafts/` and are not
embedded. Catalogs use nested tables flattened to namespaced keys, `{name}`
placeholders and locale-specific plural variants. The active catalog is
process-wide and read every frame, which makes the Settings language selector
update all windows without a restart. `tr` borrows the text from the embedded
catalogs, so UI lookups allocate nothing; `tr_args`, `trn` and runtime keys
return an owned string when substitution is involved. Missing keys and
unsupported config codes fall back to English.

Plural categories are selected per language: English, German and Spanish use
`one`/`other`; French treats `0` and `1` as `one`; Italian uses
`one`/`many`/`other`; Russian uses `one`/`few`/`many`/`other`; and Simplified
Chinese uses `other`. Tests validate keys, placeholders, language metadata
and required plural forms across every active catalog.

Translation workflow:

```bash
python3 scripts/i18n_mt_bing.py es
python3 scripts/i18n_status.py --drafts --strict
python3 scripts/i18n_promote.py es --reviewed-by "Reviewer Name"
python3 scripts/i18n_status.py --strict
```

The Spanish, French, Italian, Russian and Simplified Chinese catalogs were
produced with machine translation and are pending native-speaker review.
See `locales/README.md` for the glossary, preservation rules and visual
review checklist.

Core editors, status messages and chart/report dialogs use the catalogs.
Background report jobs snapshot the UI language and report documents declare
it with `<html lang="…">`; the static website and individual summary use the
catalogs. Other report writers still carry English labels and remain part of
the ongoing localization work.

The GUI audit reports hardcoded widget labels and runs as a blocking CI
check:

```bash
python3 scripts/i18n_audit.py          # report only
python3 scripts/i18n_audit.py --strict # CI guard
```

Add `// i18n-allow: reason` on a line only when the literal is technical,
such as a stored code or an unlocalised symbol.

Theme changes apply to the context immediately and persist to
`<config_dir>/stemma-flow/config.toml` resolved with `dirs::config_dir()`
(`~/.config/stemma-flow/config.toml` on Linux). The font-size slider stays
live in the dialog but only rescales the app once the mouse button is
released, and its number input commits only on Enter or when focus moves
away (Escape cancels) — so neither dragging nor typing makes the
interface jump (one disk write per commit instead of one per drag frame).
`src/config.rs` creates
the file on first launch, resets out-of-range font sizes to the 20pt default
(valid range 10–30pt),
and writes atomically through a temporary file plus rename. A corrupt or
invalid-UTF-8 file is renamed to `config.toml.corrupt-<timestamp>` before
defaults are written, and the status bar reports the backup path; if the
rename fails the original file is left untouched. Read/write failures fall
back to in-memory defaults — a read-only filesystem only surfaces a
status-bar message and never crashes the app. The stored config is loaded
when the window starts and applied before the first frame paints, so
preferences survive restarts without any manual step.
