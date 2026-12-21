# Stemma Flow Roadmap

This roadmap describes the path from the current local-first genealogy
application. It is a planning document: items are ordered by dependency and user
value, not by release date. Nothing here is a commitment to a specific schedule.

## Guiding principles

- Local-first: the tree lives in one SQLite file on the user's machine.
- Offline by default: every core feature works without a network.
- GEDCOM-first: import and export stay lossless and deterministic.
- No subscription: features are not gated behind an account.
- Network services (Ancestry, FamilySearch, MyHeritage, Findmypast, DNA,
  AI) are opt-in and deferred.
- Data safety first: transactions, backups and migrations are part of the
  feature, not an afterthought.

## Notation

Status:

- `done` - implemented and covered by tests.
- `partial` - data model or GEDCOM support exists, but the UI or scope is
  incomplete.
- `planned` - not implemented yet.
- `deferred` - intentionally scheduled later or optional.

Priority:

- `P0` - required for a usable research application.
- `P1` - important for parity and daily workflows.
- `P2` - refinement, scale, or optional integrations.

## Current baseline

| Capability | Status | Priority | Notes |
|---|---|---|---|
| Single-file SQLite tree with WAL and in-place column migrations | done | P0 | `db::init_db`, `ensure_column` |
| Create, open, close and recent trees | done | P0 | Welcome dashboard, File menu |
| GEDCOM 5.5.1 import | done | P0 | Tolerant parser, encodings, CONC/CONT, warnings |
| Deterministic GEDCOM 5.5.1 export | done | P0 | Stable row order, byte-identical repeat exports |
| Import report with recoverable warnings | done | P1 | Status bar count plus report window |
| Optional save auditing and change history | done | P2 | Per-tree audit mode, draft snapshots with conflict checks, JSON diffs, filtered HTML/CSV/PDF report; share bundles opt in |
| Graph view with fit, pan, zoom and selection | done | P0 | Per-rank layered layout, long-edge routing, focal neighborhood default, card LOD, branch disclosure and floating HUD |
| Watch list with filter and sort | done | P0 | Virtualized table |
| Person inspector: profile, dates, places, notes | done | P0 | Full-width cards, merged header/profile with lifespan, fixed label grid, compact relationships, header actions, crisp privacy checkboxes, sticky save |
| Add or link existing parent, spouse or child | done | P0 | Search picker, duplicate/self/cycle checks |
| Date validation and canonical GEDCOM dates | done | P0 | GEDCOM, ISO and calendar-escape input |
| First-or-last-name requirement on manual saves | done | P0 | Drafts may exist until named |
| Theme and font scaling settings | done | P2 | Persisted config |
| Localized interface | partial | P2 | English/German shipped; Spanish/French/Italian/Russian/Simplified Chinese shipped as machine translations pending native review; report jobs use the UI language; generated report labels still pending |
| Background import and export jobs | done | P1 | UI stays responsive |
| Sources and citations | partial | P0 | Source and citation editors, reusable citations, global Citations view and source merge |
| Facts and events | partial | P0 | Read-only facts with witness editing; generic editor pending |
| Places | partial | P0 | Place records in schema v2; no place page yet |
| Names | done | P0 | Primary pieces, alternates and married names |
| Notes | done | P1 | Plain text notes on people, families, facts, citations and places; person inspector previews notes and a global category view lists them all; rich text deferred |
| Search | partial | P1 | Watch-list name filter and relation picker only |
| Media, maps, tasks, groups, merge, reports, backups | partial | P1 | Media and research UI complete; albums, maps, merge and backups pending |
| Online integrations, DNA, AI | deferred | P2 | Opt-in, later phases |

## Milestone map

| --- | Milestone |
|---|---|
| People and editing | M1, M2 |
| Places and maps | M1, M4 |
| Sources and evidence | M1 |
| Media | M1, M4 |
| Research workflow | M3 |
| Publishing | M5 |
| Interoperability and integrations | M6 |
| Platform and polish | M7 |

## M1 - Research-grade data model (P0)

Goal: model genealogy the way research actually works, with sources,
places, facts, alternate names and notes as first-class records.

| Feature | Status | Priority | Notes |
|---|---|---|---|
| Schema v2-v27: sources, repositories, places, media, albums, portraits, fact catalogue, tasks, groups, labels, bookmarks, geocode cache | done | P0 | v3 metadata, v4 templates, v5 outputs, v6 links, v8 roles, v9 participants, v10 privacy, v11 names, v12 display settings, v13 notes, v14 associations, v15 event associations, v16 parentage, v17 dismissals, v18 group rules, v19 group colours and labels, v20 bookmarks, v21 geocode cache, v22 media albums, v23 portraits, v24 audit logs and drafts, v25 place hierarchy, v26 repository contacts, v27 LDS ordinance details |
| Adoptive, foster and step parentage | done | P1 | Child rows carry a pedigree, editable in the inspector and round-tripped through GEDCOM PEDI |
| Citations linked to sources instead of embedded source titles | done | P0 | Full import/export fidelity; inspector editor |
| Source templates (Evidence Explained style, start with a small set) | done | P0 | Five built-in templates, DB-backed catalogue, live preview |
| Free-form sources with footnote, short footnote and bibliography | done | P0 | Editor, page appending and live preview |
| Citation quality fields (source, information, evidence) | done | P1 | Inspector editor with source/information/evidence and editable QUAY |
| Citation date field (GEDCOM `DATA/DATE`) | done | P1 | Editable in the inspector and add form; shared by every use and independent of the event date |
| Reusable citations across people, facts and families | done | P1 | Reference model; person and family-event reuse in the inspector |
| Source list with edit, merge and template conversion | done | P1 | Inline target-wins merge; template conversion carries values |
| Repositories and repository list | done | P1 | Grid with type column, editor with type/email/website, source links and deletion |
| Place authority: list, reverse ordering, notes, latitude and longitude | done | P0 | Grid, editor, event counts and coordinate round-trip |
| Place usage lists and editing people from a place | done | P1 | Per-event usage and inspector selection |
| Fact catalogue: 60+ predefined fact types | done | P0 | 61 built-ins, GEDCOM round-trip and read-only facts |
| Custom fact types and user-defined roles | done | P1 | Fact-type roles ready for shared events |
| Shared events and witnesses | done | P2 | Participant roles and _WITN/_ROLE GEDCOM round-trip |
| Age at event | done | P1 | Exact, approximate, bounded and ranged ages from dates |
| Private facts and privacy suppression on export | done | P1 | Private people/facts, living detection and opt-in export |
| Alternate names and name pieces (prefix, suffix) | done | P1 | Primary pieces, typed alternates and married names |
| Surname-first display option | done | P2 | Per-tree View toggle across composed names |
| Notes on person, family, fact, citation and place | done | P0 | First-class notes table; person inspector previews notes; legacy person, citation and place notes migrate |
| Associations (friends, associates, neighbours) | done | P2 | Directed links, relationship labels and person ASSO/RELA GEDCOM |
| LDS ordinances | done | P1 | Five event types with temple, status and sealing-family fields; GEDCOM round-trip and person-centred editor |
| Media records and links to people, families, facts, sources and places | done | P1 | Media tab, external paths, thumbnails, attachment dialog and OBJE round-trip |
| Task and group tables | done | P1 | Tables, link tables and Research UI |
| Migrations and GEDCOM mapping for every new entity | done | P0 | Migration matrix, kitchen-sink fidelity harness and custom research tags |

## M2 - Editing and navigation (P0)

| Feature | Status | Priority | Notes |
|---|---|---|---|
| Modeless Edit Person screen with all information in one place | done | P0 | Pinned floating editor with dirty prompts |
| Add relatives from empty parent, spouse and child slots | done | P0 | Role-specific slots reuse the link-existing picker |
| Double-click a person to edit | done | P1 | Opens the pinned editor from graph nodes and watch-list cells |
| Switch between family members inside the edit screen | done | P2 | Parent/spouse rows switch the pinned editor |
| Pedigree view (5 or 6 generations) | done | P0 | Dedicated bottom-centred layered DAG; root, couples and shared ancestors grouped |
| Family view | done | P0 | Pinned root, spouse/parent family selector, direct children |
| Descendant view (2 to 7 generations) | done | P1 | Pinned root, descendant spouses and all child families |
| Focal neighborhood view | done | P0 | Default three-generation neighborhood around the focal/root person, expandable frontier branches, lifespan cards, zoom LOD and floating HUD; All remains available explicitly |
| Workspace navigation and command palette | done | P2 | Graph/People/Map/Media pills, grouped More drawer for reference views, `Ctrl/Cmd+K` view palette, status-bar tree caption and 900px single-row toolbar |
| People list view with configurable columns | done | P1 | Visibility, order, widths and extra columns |
| Couple list view | done | P2 | Sortable/filterable pairs with Family graph navigation |
| Association view | done | P2 | Directed sortable/filterable list with edit/delete |
| Global Events category view | done | P1 | Filterable, sortable all-events table with category filter, owner and place navigation |
| Global Notes category view | done | P2 | Filterable, sortable all-notes table with full-text detail pane, responsive columns, owner-type filter, privacy toggle, owner navigation and shared edit dialog |
| Global Citations category view | done | P2 | Filterable, sortable all-citations table with source filter, privacy toggle, usage detail pane, inline citation editing, navigation, shared Notes/Tasks dialogs and paged large-tree support |
| Root person and relationship-to-root display | done | P1 | Per-tree root; People column and inspector label |
| Relationship calculator between any two people | done | P1 | Tools dialog with label, path and common ancestor |
| Duplicate check while adding a person | done | P1 | Scored suggestions in the New Person and relation dialogs |
| Merge duplicates with side-by-side comparison | done | P0 | Field choices, family consolidation, permanent merge confirmation |
| Backup and restore with timestamped file names | done | P0 | ZIP snapshot with media, restore as a new tree |
| Database tools: integrity check, semantic repair, rebuild indexes, compress | done | P1 | Blocking, backup-first maintenance dialog and previewed structural repairs |
| Living and privacy flags | done | P1 | Auto living plus override; export suppression |

## M3 - Research workflow (P1)

Goal: keep research organised beside the people it concerns.

| Feature | Status | Priority | Notes |
|---|---|---|---|
| Tasks and research logs | done | P1 | Goals, results, status, priority and folders |
| Link tasks to people, families, events, sources, citations and places | done | P1 | Attach from record cards; detach from task editor |
| Task folders and research-log table view | done | P1 | Folder-filtered log and print-ready HTML export |
| Problem alerts (missing or contradictory data) | done | P1 | Research tab with persistent reversible dismissals |
| DataClean for names and places | done | P1 | Previewed name normalisation and place merging |
| Advanced person search (facts, dates, places, notes) | done | P1 | AND-combined criteria filtering the People grid |
| Saved search criteria | done | P1 | Named rules stored in global config and reloaded from the People search dialog |
| Find Everywhere across all record types | done | P2 | Grouped modeless search with nested text folded into owning records |
| Search and replace for names, places, notes and filenames | done | P2 | Previewed literal replacement with explicit confirmation |
| Named groups (static and rule-based) | done | P1 | Manual membership plus dynamic person-search rules and printable HTML rosters |
| Colour-code sets and labels | done | P2 | Coloured groups, independent person labels and graph/table badges |
| Bookmarks, history and back/forward navigation | done | P2 | Workspace toolbar navigation with 50-person session history and persistent per-tree bookmarks |
| Date calculator and pop-up calendar | done | P2 | Difference/arithmetic/conversion calculator and reusable multi-calendar picker for vital and task dates |
| Soundex calculator | done | P2 | American Soundex, Daitch–Mokotoff and Cologne with optional name comparison |
| Event comparison tool | done | P2 | Side-by-side two-person event comparison with shared and matching-detail markers |

## M4 - Places and media (P1)

Goal: connect people to locations and sources of evidence beyond text.

| Feature | Status | Priority | Notes |
|---|---|---|---|
| Place list with reverse order and usage counts | done | P1 | Uses the M1 place authority |
| Hierarchical places: types, enclosed_by, alternate names and date ranges | done | P1 | Parent tree with cycle checks, typed/dated alternate names, PlaceClean merge support and GEDCOM extensions |
| Edit people and events directly from the place list | done | P1 | Person selection and direct event editing |
| PlaceClean and place-name standardisation | done | P2 | Component rules, rename/merge preview and batch apply |
| Geocoding of places (latitude and longitude) | done | P2 | Opt-in Nominatim lookups, tree-local cache and review before apply |
| Map view of places and groups | done | P2 | Offline coordinate map with named group filters and optional cached OSM tiles |
| Gazetteer search | done | P2 | Multi-result Nominatim lookup, session cache, editor fill and map focus |
| Media attachments with thumbnails and list modes | done | P1 | Media tab list plus record attachment dialogs |
| Media albums and drag-and-drop organisation | done | P2 | General and per-person albums with drag/drop add and reorder |
| Image EXIF metadata viewer and editor | done | P2 | Read-only tag view, description/artist/copyright/date editing, orientation-aware thumbnails and GPS/metadata removal for JPEG, PNG and WebP with originals backed up |
| Relative media links so trees move between computers | done | P2 | Portable tree-relative paths, import/export and backup restore |
| Copy media into the tree or keep external links | done | P2 | Collision-safe `media/` copies from the editor and attachment dialog; originals are kept |
| Broken media link repair | done | P2 | Locate files or preview folder matches by filename |
| Photo tree and scrapbook | done | P2 | Printable photo chart and album scrapbook HTML |

## M5 - Publishing (P1/P2)

Goal: turn research into shareable output.

| Feature | Status | Priority | Notes |
|---|---|---|---|
| Pedigree charts and family group sheets | done | P1 | Ahnentafel chart and printable family group sheet HTML |
| Individual summary and individual list reports | done | P1 | Printable summary with facts and relatives; list matches People filters and columns |
| Ahnentafel and descendant lists (indented and direct) | done | P1 | Ahnentafel and indented/direct descendant HTML with d'Aboville and Henry numbering |
| Kinship and relationship reports | done | P2 | Printable kinship list and calculator relationship report |
| Birthday, anniversary and calendar reports | done | P2 | Upcoming birthday/anniversary lists and a year calendar from shared event dates |
| Timeline reports | done | P2 | Chronological person and group timelines with ages and undated facts |
| Place, source, repository and statistics lists | done | P2 | Printable place, source, repository and statistics reports |
| Duplicate and missing-information reports | done | P2 | Scored duplicate pairs and open problem reports |
| Fan charts | done | P1 | Radial ancestor chart with configurable span and start angle |
| Hourglass and bow-tie charts | done | P2 | Vertical and horizontal combined ancestor/descendant charts |
| Ancestor and descendant wall charts | done | P2 | A3–A0 wall charts with media backgrounds and dimming |
| Print customisation: headers, footers, margins, fonts | done | P2 | Per-report profiles for all printable HTML reports |
| Save reports as HTML, PDF, OpenDocument, RTF, LaTeX and plain text | done | P1 | Native writers plus the external PDF renderer |
| DOCX, XLSX, EPUB and Markdown report export | deferred | P2 | Outside the current report format set |
| Save charts as PDF or SVG | done | P2 | Standalone SVG export for all chart reports; PDF via the global format |
| Family history books | done | P2 | Per-tree books with text and report chapters, cover and contents |
| Static family website export | done | P2 | Folder site with search, pages, media and privacy; publishing left to the user |
| USB or folder share bundle | done | P2 | Portable folder with tree snapshot, relative media and missing-media placeholders, README and a path-free manifest |
| AI prompt builder | deferred | P2 | Optional, local prompt generation |

## M6 - Interoperability and integrations (P2, deferred)

Goal: move data between applications and online trees. All network
features are opt-in and can be disabled.

| Feature | Status | Priority | Notes |
|---|---|---|---|
| GEDCOM 7.0 import and export | done | P2 | Auto-detected import and opt-in export; 5.5.1 remains the default |
| GEDCOM 7.0 full fidelity | deferred | P2 | GEDZIP, every extension, and complete 7.0 metadata |
| Direct importers: Family Tree Maker, Legacy, PAF, TMG, Family Origins | deferred | P2 | Format-specific parsers |
| FamilySearch Family Tree sync | deferred | P2 | OAuth, review before write |
| Ancestry TreeShare (upload and download) | deferred | P2 | Credentials and conflict review |
| Ancestry WebHints | deferred | P2 | Record hints, user accepts |
| MyHeritage and Findmypast hints | deferred | P2 | Provider-specific |
| DNA matches with Leeds Method clustering | deferred | P2 | Manual match entry first |
| Health conditions and family health history | deferred | P2 | Sensitive data handling |
| File compare and ShareMerge between databases | deferred | P2 | Side-by-side copy |
| Drag and drop people between databases | deferred | P2 | Auto-link option |

## M7 - Platform and polish (P2)

Goal: scale to large trees and make the application comfortable for
long research sessions.

| Feature | Status | Priority | Notes |
|---|---|---|---|
| Multiple tree windows | deferred | P2 | Up to four, multi-monitor |
| Large-tree mode and paged UI | done | P1 | Search-first overview, indexed name search, paged People and global record lists, focused graphs and background loading above 50,000 people; editing in large-tree mode remains pending |
| 1.4M import/export validation | done | P1 | Validated import/export, indexed search, paged browsing and focused graphs at 1.4M people; browsing peaked around 322 MiB and streaming export around 3.4 GiB |
| Large-tree benchmark harness | done | P1 | Deterministic 1.4M-person GEDCOM generator and ignored validation harness for import, full load, large-tree mode, People pages, search, scenes and export |
| Large-tree safety guard (50,000+ people) | done | P1 | Cheap open validation, scale detection and a search-first landing view; the full People list, All graph and tree-wide tools stay disabled in large-tree mode |
| SQL-backed paged People list | done | P1 | Keyset pagination, name filter, surname/gender/updated sorting, 100-row pages with previous/next controls; notes, counts and fact text stay disabled in large mode |
| Focused large-tree graphs | done | P1 | On-demand ancestor, family and descendant subsets reuse the existing layout and connectors; the inspector loads parents, spouses and children on demand, and bookmarks load names without the full tree |
| Large-tree background loading | done | P1 | Search, People pages, focused neighborhoods and inspector context use worker connections with phase progress, cancellation and superseding requests; import/export already run as background jobs |
| Indexed large-tree name search | done | P1 | Prefix search over indexed surname and given-name columns; FTS5 across notes, places and facts remains future work |
| Paged global record lists | done | P1 | Events, places, sources, repositories, tasks, groups, media, notes and citations page by rowid with server-side filters instead of loading whole tables |
| Streaming GEDCOM transfer | done | P1 | Export streams directly to the destination file; import/export report progress and can be cancelled; website export asks for confirmation above 50,000 people |
| Database tuning and indexes | done | P1 | Partial BIRTH/DEATH and typed family-event indexes, 64 MiB page cache, 256 MiB mmap, PRAGMA optimize after migrations/imports, and REINDEX/ANALYZE maintenance |
| Full All-tree graph at 1.4M | deferred | P2 | Not practical or useful at that scale; focused pedigree, family and descendant views are the supported path |
| Virtualized lists and charts | planned | P1 | Avoid rendering off-screen rows and nodes |
| Internationalisation | partial | P2 | External TOML catalogs; 7 locales shipped, 5 pending native review, remaining editor strings pending |
| Accessibility and keyboard navigation | deferred | P2 | Focus order, labels, KeyTips |
| High-contrast themes and text scaling | partial | P2 | Font scaling exists, helper text uses body size, themes extend |
| Unicode system-font fallback | done | P1 | CJK, Arabic, Hebrew, emoji and other scripts when the OS provides fonts |
| Full BiDi and RTL text layout/editing | deferred | P2 | Upstream egui limitation; glyph coverage is in place |
| WebTag and URL links on records | deferred | P2 | External references |
| Rich-text notes and live spell check | deferred | P2 | After notes are first-class |

### Large-tree baseline

The Phase 8 1.4M-person validation is recorded in
[benchmarks.md](benchmarks.md). It confirms the supported large-tree
workflows: import/export, indexed search, paged browsing and focused graphs.
The full in-memory path remains for smaller trees, and the full All graph is
not supported at 1.4M.

## Cross-cutting work

- Schema versioning with forward-only migrations and migration tests.
- GEDCOM fidelity harness: import -> export -> import comparisons for
  every new entity, with custom `_TASK`/`_GROUP`/`_PLACE` extensions for
  research data.
- Privacy by default: living people and private facts are excluded from
  exports unless the user opts in; report privacy remains future work.
- No network access unless a feature is explicitly enabled.
- Performance budgets for 10,000+ person trees in layout, search and
  rendering.
- Large-tree budgets: overview in under 0.5 s, indexed search under 0.2 s,
  first People page under 0.5 s, focused graph under 0.5 s and browsing peak
  RSS under 1 GiB at 1.4M people; measured values live in
  [benchmarks.md](benchmarks.md).
- Reproducible large-tree baselines through
  `scripts/generate_large_tree.py` and the ignored
  `tests/large_tree_benchmark.rs` harness.
- Data safety: transactions, backups and recoverable failures throughout.
- Compile-enforced safety invariants: `unsafe` is forbidden, and production
  code denies panicking primitives (`unwrap`, `expect`, `panic!`); test code
  is exempt.

## Non-goals

- Mobile applications.
- Cloud accounts, subscriptions or mandatory sign-in.
- Hosted web publishing as a service; static HTML export is planned.
- Unattended or automatic record matching without user review.
- Storing secrets or provider credentials in the tree file.

## Recommended sequence

1. M1 research-grade data model.
2. M2 editing and navigation.
3. M3 research workflow.
4. M4 places and media.
5. M5 publishing.
6. M6 integrations, only when the local application is complete.
7. M7 platform polish throughout, with performance work starting in M1.
