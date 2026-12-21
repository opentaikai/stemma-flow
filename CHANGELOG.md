## [0.6.0] - 2026-12-21

### Bug Fixes

- *(gui)* Show full note text and fit Notes columns
- *(gui)* Use body font size for Notes timestamps
- *(gui)* Use body font size for notes dialog entries
- *(gui)* Align small text with body size
- *(gui)* Enlarge graph chip and map hover labels
- *(gui)* Prevent inspector panel width expansion
- *(gui)* Keep inspector content within panel width
- *(graph)* Wrap node names on two lines
- *(ui)* Raise default font size and slider limit
- *(app)* Remember imported trees in recent list

### Documentation

- Document the global Notes view
- Update Notes view guidance
- Document inspector note previews
- Document single-note edit behavior
- Document the Citations view
- Document readable text sizing
- Document inspector layout
- Document inspector relationship and card refinements
- Document workspace and graph refresh
- Refresh screenshots from the Bronte tree
- Remove unused connector routing images

### Features

- *(db)* List notes with owning record details
- *(i18n)* Add Notes view strings
- *(gui)* Add the Notes category view
- *(db)* Add paged notes record kind
- *(i18n)* Add Notes detail prompt
- *(gui)* Preview notes in the person inspector
- *(gui)* Open single person note for editing directly
- *(db)* List all citations with owners and uses
- *(i18n)* Add Citations view strings
- *(gui)* Add the Citations category view
- *(db)* Add paged citations record kind
- *(i18n)* Add inspector lifespan labels
- *(gui)* Improve inspector card layout
- *(gui)* Use star icon for inspector bookmark
- *(i18n)* Add Open Sources citation label
- *(gui)* Refine person inspector layout and actions
- *(graph)* Add focal neighborhood model
- *(ui)* Restructure workspace navigation and graph canvas
- *(graph)* Highlight the family tree root

### Styling

- *(scripts)* Format and lint Python helpers
## [0.5.0] - 2026-12-14

### Bug Fixes

- *(config)* Back up corrupt config before restoring defaults
- *(config)* Surface configuration warnings in the status bar
- *(i18n)* Repair missing date calculator labels
- *(gedcom)* Reject three-digit dual years
- *(gedcom)* Scope source continuations to their field
- *(gui)* Migrate to egui 0.38
- *(config)* Increase default font size to 18pt

### Documentation

- Describe corrupt-config recovery
- Describe multi-calendar support
- Describe image metadata editing
- Describe EXIF orientation and cleanup
- Describe tree-local media copies
- Describe citation dates
- Describe repository contact fields
- Describe event comparison
- Describe semantic database repair
- Describe LDS ordinances
- Describe the events category view
- Describe GEDCOM 7.0 support
- Describe report output formats
- Credit Material Symbols icons
- Document Unicode font fallback
- Document large-tree benchmark workflow
- *(roadmap)* Record 1.4M benchmark baseline
- Move large-tree benchmark results to dedicated page
- Document the large-tree safety guard
- Document the paged People list
- Document focused large-tree graphs
- Document large-tree background loading
- Document indexed search and record lists
- Document streaming transfer and large website warning
- Document database tuning
- *(benchmarks)* Record 1.4M large-tree validation
- Update the large-tree support claim
- Document supported locales and font guidance

### Features

- *(calendar)* Add multi-calendar conversion engine
- *(date)* Parse and preserve GEDCOM calendar escapes
- *(gui)* Add multi-calendar conversion and picker
- *(media)* View and edit image EXIF metadata
- *(media)* Apply EXIF orientation to thumbnails
- *(media)* Remove GPS and all EXIF metadata
- *(media)* Add tree-local media copy helper
- *(media)* Choose link or copy when saving media
- *(citations)* Add citation date field
- *(repositories)* Add contact fields
- *(gedcom)* Round-trip repository contacts
- *(events)* Load all events for one person
- *(events)* Compare two people's events
- *(db)* Add semantic database check and repair
- *(gui)* Add semantic check and repair workflow
- *(lds)* Model ordinance details
- *(gedcom)* Round-trip LDS ordinance details
- *(gui)* Add LDS ordinance editor
- *(events)* Load the global event list
- *(gui)* Add the events category view
- *(gedcom)* Import GEDCOM 7.0
- *(gedcom)* Export GEDCOM 7.0
- *(gui)* Choose the GEDCOM export version
- *(report)* Add document writers for report output
- *(report)* Dispatch report output by file format
- *(gui)* Choose the report output format
- *(gui)* Use Material Symbols for toolbar icons
- *(gui)* Enable system font fallback
- *(db)* Validate trees and measure scale without loading rows
- *(gui)* Open large trees in search-first mode
- *(db)* Add keyset-paginated People queries
- *(gui)* Add SQL-backed paged People tab
- *(db)* Load focused neighborhoods and relative context
- *(gui)* Add large-tree focused graph and inspector
- *(db)* Report progress and cancellation in Find Everywhere
- *(gui)* Run large-tree queries in the background
- *(db)* Index large-tree name search
- *(db)* Add paged global record lists
- *(gui)* Browse records and search names in large trees
- *(gedcom)* Stream exports and report transfer progress
- *(app)* Show import/export progress and allow cancellation
- *(gui)* Confirm large website exports
- *(db)* Add vital-event indexes and connection tuning
- *(i18n)* Support locale plural categories
- *(i18n)* Add Spanish locale
- *(i18n)* Add French locale
- *(i18n)* Add Italian locale
- *(i18n)* Add Russian locale
- *(i18n)* Add Simplified Chinese locale

### Miscellaneous Tasks

- *(i18n)* Add translation status tooling
- Release stemma-flow version 0.5.0

### Performance

- *(db)* Reuse participant buffers in fact loading
- *(db)* Refresh query plans after imports

### Refactor

- *(reports)* Share the HTML escaper
- *(backup)* Format timestamps with chrono
- *(app)* Mark scene changes in event writes
- *(db)* Normalize person details in place
- *(gedcom)* Bundle event export lookups
- *(gedcom)* Move event import helpers onto the session
- *(gui)* Extract modal dispatch from ui

### Testing

- *(scripts)* Add deterministic large-tree GEDCOM generator
- *(bench)* Add large-tree baseline harness
- *(bench)* Bound relationship row build at large scale
- *(bench)* Measure large-tree People pages
- *(bench)* Validate large-tree mode at 1.4M
- *(i18n)* Validate every locale catalog
## [0.4.0] - 2026-12-09

### Bug Fixes

- *(website)* Link navigation to generated index pages
- *(website)* Resolve entity page links relative to their folder

### Documentation

- Document hierarchical places

### Features

- *(errors)* Distinguish archive and manifest failures
- *(db)* Store and load child relationship types
- *(gedcom)* Import and export PEDI parentage
- *(inspector)* Edit child relationship types
- *(reports)* Label child relationships in family sheets
- *(db)* Add hierarchical place metadata
- *(places)* Edit hierarchy, types, dates and alternate names
- *(gedcom)* Round-trip hierarchical place metadata
- *(places)* Preserve hierarchy through cleanup and search

### Miscellaneous Tasks

- Release stemma-flow version 0.4.0

### Performance

- *(watchlist)* Build the kinship index once per rows rebuild
- *(watchlist)* Skip relationship labels when the column is hidden
- *(window)* Index people by id for canvas labels
- *(model)* Use a person map when building couple rows
- *(window)* Update edited people and rows through indexes
- *(window)* Refresh only changed derived state after edits
- *(layout)* Precompute pedigree lookup maps
- *(i18n)* Read the active catalog without a lock
- *(i18n)* Substitute tr_args placeholders in one pass

### Refactor

- *(report)* Add shared report naming helpers
- *(report)* Share standard report file names
- *(report)* Share group and audit file names
- *(report)* Share website media stem sanitizer
- *(report)* Add shared report writer
- *(report)* Centralize report decoration and writing
- *(report)* Share text truncation helper
- *(errors)* Add typed lock classification
- *(db)* Type event and participant errors
- *(app)* Return typed person and event errors
- *(errors)* Type merge path errors
- *(errors)* Type source path errors
- *(errors)* Type media and album path errors
- *(errors)* Type editor and research path errors
- *(errors)* Type the remaining database modules
- *(errors)* Type the remaining app actions
- *(errors)* Remove string error bridges and lock sniffing
- *(backup)* Type backup, restore and share errors
- *(reports)* Make ancestor chart layout explicit
- *(file-prompt)* Deduplicate prompt modes
- *(relationship)* Add reusable relationship index
- *(model)* Keep the first duplicate id when naming couples
- *(db)* Map people rows by column name
- *(db)* Centralize the person insert columns

### Testing

- *(website)* Verify every generated link resolves
- *(db)* Cover pedigree preservation across merges
## [0.3.0] - 2026-12-06

### Bug Fixes

- *(linux)* Check for xkbcommon before starting winit
- *(linux)* Choose and validate the winit backend
- *(gui)* Add path fallback for creating and opening trees
- *(report)* Repair pedigree connector spans and card text
- *(report)* Wrap long pedigree names onto two lines
- *(report)* Hide pedigree places that do not fit
- *(report)* Wrap pedigree names across three lines
- *(report)* Abbreviate fan chart labels when space is short
- *(report)* Wrap fan chart labels across lines
- *(report)* Stop auto-opening exported reports
- *(share)* Open output folders without blocking
- *(window)* Reset wall chart when switching trees
- *(report)* Render website place table and chart page
- *(connectors)* Add continuous routing for report charts
- *(report)* Use continuous routing for chart connectors
- *(report)* Wrap long chart card names
- *(report)* Route bow-tie connectors from card edges
- *(report)* Size photo tree cards from content
- *(report)* Print one calendar month per page
- *(report)* Limit calendar preview to two columns

### Documentation

- Rebuild the README around installation and features
- Add a contributing guide
- Document Linux runtime libraries and XKB troubleshooting
- Document Linux backend selection and Wayland libraries
- Document native file dialog requirements
- Document GEDCOM path fallback
- *(gedcom)* Document the import session phase pipeline
- *(report)* Document the website writer phases
- *(app)* Document the report payload boundary

### Features

- *(gui)* Add GEDCOM import and export path prompts
- *(report)* Add calendar page orientation

### Miscellaneous Tasks

- Add CHANGELOG
- Release stemma-flow version 0.3.0

### Refactor

- *(window)* Extract report actions into reports module
- *(window)* Reuse default report root selection
- *(window)* Group report dialog state into ReportCenter
- *(window)* Extract canvas state
- *(window)* Extract inspector actions into their own module
- *(window)* Group inspector state into InspectorState
- *(window)* Extract tree session
- *(app)* Split app.rs into concern modules
- *(app)* Extract job runner state
- *(app)* Extract tree context
- *(app)* Narrow internal API to pub(crate)
- *(app)* Extract non-report job steps
- *(app)* Introduce report payload for job exports
- *(app)* Collapse report completion events
- *(inspector)* Bundle read-only panel data in InspectorContext
- *(inspector)* Extract small panel sections
- *(inspector)* Extract remaining large panel sections
- *(inspector)* Split panel into submodules
- *(gedcom)* Introduce ImportSession for GEDCOM imports
- *(gedcom)* Extract record parsing from ImportSession
- *(gedcom)* Extract pointer resolution from ImportSession
- *(gedcom)* Extract participant writing from ImportSession
- *(gedcom)* Extract source writing from ImportSession
- *(gedcom)* Extract pending link writing from ImportSession
- *(gedcom)* Extract transaction finish from ImportSession
- *(gedcom)* Split record writers from parse_records
- *(report)* Introduce SiteWriter for website export
- *(report)* Extract website writer setup phases
- *(report)* Extract website index and surname pages
- *(report)* Extract website person pages
- *(report)* Extract website family pages
- *(report)* Extract website place pages
- *(report)* Extract website source and repository pages
- *(report)* Extract website gallery and chart pages
- *(report)* Extract website asset and search phases
- *(app)* Centralize background job submission
- *(app)* Route report exports through a payload helper

### Testing

- *(app)* Cover report payload metadata
- *(inspector)* Cover save gating and gender labels
- *(file_prompt)* Make default path test hermetic
- *(report)* Assert empty website has no chart output
- *(app)* Cover every report kind in the payload table
## [0.2.0] - 2026-11-29

### Bug Fixes

- *(gui)* Select people by clicking anywhere in the row
- *(gui)* Keep the audit save panel visible in the inspector
- *(db)* Configure busy timeout, NORMAL sync and WAL explicitly
- *(db)* Take write locks immediately to avoid WAL snapshot conflicts
- *(gui)* Block profile saves while a background job owns the tree
- *(gui)* Enable eframe links so help URLs open the browser

### Documentation

- Document the localization audit
- Document the compile-enforced safety gates
- Note that translation lookups do not allocate
- Note the allocation-free people grid in the roadmap
- Describe the background thumbnail cache
- Note the shared UI connection and per-person refresh
- Document audit mode, drafts and the change history report
- Adapt GitHub issue and PR templates to Stemma Flow

### Features

- *(i18n)* Render reports in the active language
- *(i18n)* Localize remaining utility dialogs
- *(db)* Add audit logs, person drafts and audit-mode settings
- *(audit)* Add the audit save panel and change-history report
- *(gui)* Add a help menu with about and report a bug

### Miscellaneous Tasks

- *(ci)* Add a localization audit
- Enforce the localization audit
- *(clippy)* Reject format! appended to Strings
- *(workflows)* Add Rust CI and release workflows and pin checkout SHA
- *(release)* Configure cargo-release, git-cliff, and rust toolchain
- Release stemma-flow version 0.2.0

### Other

- Tune the release profile
- Enforce no-unsafe and no-panic lints in production
- Declare repository and license metadata

### Performance

- *(gui)* Stop allocating in the people grid filter and sort
- *(search)* Borrow the person search document and fast-path ASCII matching
- *(gui)* Decode media thumbnails off the UI thread
- *(db)* Share one UI-thread connection for tree operations
- *(gui)* Reload rows without re-laying out the tree
- *(gui)* Refresh edited people without reloading the tree
- *(db)* Load only one person's vitals when reading profile details
- *(gedcom)* Write export lines directly into the output buffer
- *(report)* Write website fragments directly into the page buffer
- *(report)* Write chart and summary html directly into the buffer
- *(model)* Format names in one pass
- *(gui)* Truncate scene node names in place

### Refactor

- *(app)* Handle geocode progress without panicking
- *(gui)* Drop guarded expects when dragging media
- *(gui)* Pick the website chart root without expect
- *(calendar)* Make date_in_year total
- *(i18n)* Borrow translations from the embedded catalogs
- *(errors)* Add typed storage and application errors
- *(db)* Return typed errors from person and settings storage
## [0.1.0] - 2026-11-18

### Bug Fixes

- *(gui)* Centre scene bounds on the nodes rather than the origin
- *(gui)* Apply font size on slider release to stop zoom jumping
- *(gui)* Commit font size input on Enter or focus loss
- *(gedcom)* Reassemble CONC/CONT-wrapped lines before UTF-8 decode
- *(gui)* Keep and show middle name and nickname
- *(layout)* Rank couples as compounds and pack spouse chains
- *(gui)* Anchor connector trunks to the rank gap
- *(gui)* Migrate the schema when validating an existing database
- *(gui)* Fit the whole tree to the window on open
- *(inspector)* Use a font-supported close glyph
- *(gedcom)* Keep exported dates valid
- *(gui)* Fill the sources tab height
- *(db)* Keep shared citations when events are deleted
- *(db)* List marriage targets without a known spouse
- *(gui)* Seed conversions from the current template fields
- *(gui)* Ignore unknown source template keys
- *(gui)* Keep the repository layout usable when small
- *(gui)* Validate place coordinates before saving
- *(gui)* Refresh fact types after imports
- *(gui)* Reset export options before each export
- *(gui)* Refresh privacy after imports
- *(gui)* Close notes dialog when switching trees
- *(gui)* Keep media attachment errors visible
- *(layout)* Increase vertical spacing between generations
- *(layout)* Route overlapping family trunks unambiguously
- *(layout)* Limit pedigree unions to ancestry links
- *(gui)* Include connector bounds when fitting the graph
- *(layout)* Keep pedigree couples adjacent
- *(gui)* Keep the relationship calculator on screen
- *(gui)* Keep the merge dialog on screen
- *(gui)* Replace unsupported font glyphs
- *(gui)* Align calendar days with weekday headers
- *(db)* Apply place renames without collisions
- *(backup)* Keep source paths out of share bundles
- *(backup)* Report total share bundle size
- *(gui)* Localize share bundle dialog
- *(gui)* Report tree load failures
- *(app)* Recover from crashed background jobs
- *(backup)* Harden share bundle creation

### Documentation

- Document build, tests and storage layer
- Describe the graph layer
- Document gedcom import and export
- Document source citations and file dialogs
- Document the interactive tree canvas
- Document the welcome dashboard and tree lifecycle
- Document open tree and last-tree restore
- Document tabs, watch list and inspector
- Document settings, theme and font scaling
- Document tolerant GEDCOM import
- Note the split gui submodules in the structure section
- Document date validation and export formatting
- Mention linking existing relatives
- Document the name requirement
- Add roadmap
- Document schema v2 and update the roadmap
- Document source and citation fidelity
- Document source templates and update the roadmap
- Document free-form citations and update the roadmap
- Document citation quality and update the roadmap
- Document reusable citations and update the roadmap
- Document source merge and template conversion
- Document repository management
- Document place management
- Document place usage lists
- Document the fact catalogue
- Document custom fact types and roles
- Update the schema counts for fact roles
- Document shared events and witnesses
- Document age at event
- Document privacy and living handling
- Include privacy in the schema roadmap
- Document alternate names and name pieces
- Document surname-first names
- Document first-class notes
- Document person associations
- Document media records and links
- Document tasks and groups
- Document GEDCOM fidelity coverage
- Document interface translations
- Document the modeless person editor
- Document relative slots
- Document double-click editing
- Document in-editor family switching
- Document the pedigree view
- Document the family view
- Document the descendant view
- Document the People view
- Document the couple list
- Document the association list
- Document root relationships
- Document the relationship calculator
- Document duplicate suggestions
- Document merging duplicate people
- Document backup and restore
- Document database maintenance
- Document the layered graph layout
- Document generation spacing
- Document cached graph connectors
- Document connector routing fix
- Document the dedicated pedigree layout
- Document research-log printing
- Document problem alerts
- Document DataClean
- Document advanced person search
- Document saved search criteria
- Document Find Everywhere
- Document search and replace
- Document rule-based groups and reports
- Document colour codes and labels
- Document bookmarks and navigation history
- Document date calculator and calendar
- Document soundex calculator
- Document editing place events
- Document PlaceClean
- Document place geocoding
- Document the map view
- Document gazetteer search
- Document media albums
- Document portable media paths
- Document media repair
- Document photo trees and scrapbooks
- Document pedigree charts and family group sheets
- Document individual reports
- Document genealogy list reports
- Document kinship and relationship reports
- Document calendar reports
- Document timeline reports
- Document administrative lists
- Document cleanup reports
- Document fan charts
- Document hourglass and bow-tie charts
- Document wall charts
- Document print settings
- Document PDF report export
- Document chart SVG export
- Document family history books
- Document static website export
- Document share bundles
- Document material navigation icons
- Document the two-row navigation bar
- Document share bundle path handling
- Mention share bundle size reporting
- Document partial localization coverage

### Features

- *(db)* Add connection helper and entity models
- *(db)* Create event-centric schema with init_db
- Initialize database on startup
- *(model)* Add genealogy graph store with traversals
- *(gedcom)* Import gedcom 5.5.1 files into sqlite
- *(gedcom)* Export sqlite data as gedcom 5.5.1
- *(gedcom)* Gedcom 5.5.1 header and source citations
- *(gui)* Native gedcom file dialogs
- *(app)* Background import export job runner
- *(gui)* Canvas viewport transforms and navigation
- *(gui)* Layered tree layout from sqlite
- *(gui)* Person node painting and hit testing
- *(gui)* Orthogonal family connectors
- *(gui)* Egui tree window with import export toolbar
- *(gui)* Welcome dashboard with create import and recent actions
- *(app)* Dynamic active tree and create new-tree flow
- *(gui)* Viewport switching menu and recent-tree persistence
- *(gui)* Add export to the file menu
- *(gui)* Add open tree to the file menu and dashboard
- *(gui)* Reopen the last tree on launch
- *(db)* Person create, edit, delete and relational link helpers
- *(gui)* Graph and watch list tabs with the people data grid
- *(gui)* Relational person inspector panel
- *(config)* Load and save user preferences from the OS config directory
- *(gui)* Settings dialog with live theme and font scaling
- *(gedcom)* Honour 1 CHAR header with windows-1251 decode fallback
- *(db)* Persist middle name and nickname on people
- *(gedcom)* Map GIVN/_MIDN/_PGVN/NICK vendor tags
- *(gedcom)* Log unmapped tags as non-fatal warnings
- *(gui)* Import report window and status warning count
- *(layout)* Interlock sibling subtrees with contour profiles
- *(layout)* Grid-pack disconnected family components
- *(db)* Store birth/death places and person notes
- *(gedcom)* Import and export person notes
- *(inspector)* Navigate to relatives from the panel
- *(inspector)* Card layout, vital places and notes editor
- *(inspector)* Add a close control to the person panel
- *(model)* Parse and canonicalise GEDCOM dates
- *(db)* Validate and normalise vital dates
- *(inspector)* Inline date validation
- *(db)* Link existing people into a family
- *(app)* Expose existing-person relation links
- *(inspector)* Search existing people when adding a relative
- *(db)* Require a name when saving a person
- *(inspector)* Require a first or last name to save
- *(db)* Normalise sources and places in schema v2
- *(db)* Add schema v3 source and citation fields
- *(gedcom)* Preserve source and citation metadata on import
- *(gedcom)* Export source and citation metadata
- *(db)* Add the source template catalogue
- *(model)* Render Evidence Explained citations
- *(gui)* Add the sources editor
- *(db)* Save and load templated sources
- *(db)* Store free-form citation outputs
- *(model)* Render free-form citations
- *(db)* Save free-form citation outputs
- *(gui)* Edit and preview free-form citations
- *(model)* Add citation quality values
- *(db)* Load and save citation quality
- *(gui)* Edit citation quality in the inspector
- *(db)* Add citation links for reusable citations
- *(db)* Attach and detach reusable citations
- *(gui)* Reuse citations in the inspector
- *(db)* Merge sources and move their references
- *(gui)* Merge sources from the sources tab
- *(gui)* Carry source data across template changes
- *(db)* Add repository crud
- *(gui)* Add the repositories grid and editor
- *(gui)* Edit repository source links
- *(db)* Add place crud
- *(gui)* Add the places grid and editor
- *(gui)* Add reverse place-name display
- *(gedcom)* Round-trip place coordinates
- *(db)* List place usage
- *(gui)* Show place usage and select people
- *(db)* Add the built-in fact catalogue
- *(gedcom)* Import and export built-in facts
- *(gui)* Show read-only person facts
- *(db)* Add custom fact types and roles
- *(gedcom)* Use the stored fact catalogue
- *(gui)* Add the fact types tab
- *(db)* Expose fact key suggestions
- *(db)* Add shared event participants
- *(gedcom)* Round-trip event witnesses
- *(gui)* Edit event witnesses
- *(model)* Derive ages from event dates
- *(gui)* Show age at events
- *(db)* Add privacy and living flags
- *(gedcom)* Suppress private data on export
- *(gui)* Manage privacy and export options
- *(db)* Add name pieces and alternate names
- *(gedcom)* Round-trip alternate names and name pieces
- *(gui)* Edit name pieces and alternate names
- *(db)* Add per-tree display settings
- *(names)* Add surname-first display mode
- *(db)* Add first-class notes
- *(gui)* Edit notes from record cards
- *(gedcom)* Round-trip inline notes
- *(db)* Add person associations
- *(gui)* Edit associations in the inspector
- *(gedcom)* Round-trip person associations
- *(media)* Add media records and link persistence
- *(gui)* Add media tab and attachment dialog
- *(gedcom)* Round-trip media records and links
- *(tasks)* Add task persistence and record links
- *(groups)* Add static named groups
- *(gui)* Add research tab for tasks and groups
- *(db)* Add event associations
- *(gedcom)* Close standard and custom fidelity gaps
- *(i18n)* Add TOML locale catalogs and language config
- *(i18n)* Localize core interface and built-in labels
- *(groups)* List groups for a person
- *(gui)* Add modeless person editor
- *(gui)* Add role-specific relative slots
- *(gui)* Open the person editor on graph double-click
- *(gui)* Open the person editor from the watch list
- *(gui)* Switch the editor between parents and spouses
- *(model)* Filter ancestor trees for pedigree charts
- *(gui)* Add pedigree graph mode
- *(model)* Filter nuclear-family trees
- *(gui)* Add family graph mode
- *(model)* Filter descendant trees
- *(gui)* Add descendant graph mode
- *(people)* Add configurable column model
- *(db)* Load People view extras
- *(gui)* Add configurable People view
- *(model)* Derive sortable couple rows
- *(gui)* Add couple list view
- *(associations)* Load all directed association rows
- *(gui)* Add association list view
- *(db)* Persist a per-tree root person
- *(model)* Calculate relationship to root
- *(gui)* Show root relationships in People and inspectors
- *(model)* Calculate relationships and paths between any two people
- *(gui)* Add relationship calculator dialog
- *(model)* Score potential duplicate people
- *(gui)* Suggest duplicates while adding people
- *(db)* Merge duplicate people and their records
- *(gui)* Add side-by-side person merge dialog
- *(backup)* Archive and restore trees with media
- *(gui)* Add backup and restore actions
- *(db)* Add integrity, reindex and vacuum maintenance
- *(gui)* Add database tools dialog
- *(layout)* Assign family coordinates per generation rank
- *(layout)* Add dedicated pedigree layout
- *(db)* Add parentage type to child links
- *(tasks)* Export a print-ready research log
- *(problems)* Detect missing and contradictory data
- *(db)* Persist dismissed problem alerts
- *(gui)* Add the research problems view
- *(dataclean)* Normalize names and places
- *(db)* Apply batch name and place cleanup
- *(gui)* Add DataClean preview and apply
- *(db)* Expose full notes and alternate names
- *(search)* Add multi-criteria person matching
- *(gui)* Add advanced person search filter
- *(search)* Persist named search criteria
- *(gui)* Save and reuse person searches
- *(db)* Add global record search
- *(gui)* Add Find Everywhere dialog
- *(replace)* Plan literal search-and-replace changes
- *(db)* Apply selected replacement changes
- *(gui)* Add Search and Replace dialog
- *(report)* Add printable group rosters
- *(groups)* Add dynamic rule-based membership
- *(db)* Add labels and group colours
- *(gui)* Show coloured labels across graph and tables
- *(db)* Persist person bookmarks
- *(gui)* Add navigation history and bookmark controls
- *(date)* Add calendar arithmetic and local today
- *(gui)* Add pop-up calendar and date calculator
- *(gui)* Open Date Calculator from Tools
- *(phonetics)* Add soundex, Daitch-Mokotoff and Cologne codes
- *(gui)* Add Soundex Calculator
- *(db)* Add place event editing
- *(gui)* Edit events from the place list
- *(places)* Build place component cleanup plans
- *(gui)* Add PlaceClean batch dialog
- *(db)* Add geocode cache and coordinate updates
- *(geocode)* Add Nominatim batch lookup
- *(gui)* Add opt-in place geocoding dialog
- *(map)* Add projection and group place queries
- *(gui)* Add the place map tab
- *(geocode)* Add multi-result gazetteer search
- *(gui)* Add gazetteer search dialog
- *(db)* Add media albums and ordering
- *(gui)* Add media album organisation
- *(media)* Add portable media paths
- *(gedcom)* Preserve portable media paths
- *(backup)* Restore relative media paths
- *(media)* Relink missing media records
- *(gui)* Add missing media repair dialog
- *(media)* Add explicit person portraits
- *(report)* Add photo tree and scrapbook exports
- *(report)* Add printable pedigree charts
- *(report)* Add family group sheets
- *(report)* Add individual summary reports
- *(report)* Add individual list reports
- *(model)* Add descendant list numbering
- *(report)* Add ahnentafel lists
- *(report)* Add descendant lists
- *(report)* Add kinship reports
- *(report)* Add relationship reports
- *(model)* Add calendar event dates
- *(report)* Render calendar reports
- *(gui)* Export calendar reports
- *(model)* Sort timeline dates
- *(report)* Render timelines
- *(gui)* Export timelines
- *(db)* Add tree statistics and source overviews
- *(report)* Render administrative lists
- *(gui)* Export administrative lists
- *(model)* Find duplicate pairs
- *(report)* Render cleanup reports
- *(gui)* Export cleanup reports
- *(model)* Lay out fan chart sectors
- *(report)* Render fan charts
- *(gui)* Export fan charts
- *(model)* Combine ancestor and descendant trees
- *(report)* Render hourglass and bow-tie charts
- *(gui)* Export combined charts
- *(report)* Render wall charts
- *(gui)* Export wall charts
- *(model)* Add per-report print profiles
- *(report)* Apply print options to reports
- *(gui)* Edit print settings
- *(model)* Add report format preference
- *(report)* Add PDF report output
- *(gui)* Choose report format
- *(report)* Extract standalone chart SVGs
- *(gui)* Export chart SVGs
- *(model)* Add family history books
- *(report)* Render family history books
- *(gui)* Compose family history books
- *(privacy)* Load bulk privacy snapshots
- *(report)* Write static family websites
- *(gui)* Export static family websites
- *(backup)* Write portable share folders
- *(gui)* Create share bundles
- *(gui)* Add material icon font
- *(gui)* Restyle navigation as a system bar
- *(gui)* Add a Reports menu
- *(i18n)* Localize action and running statuses
- *(i18n)* Localize media tab
- *(i18n)* Localize sources tab
- *(i18n)* Localize person inspector
- *(i18n)* Localize fact types editor
- *(i18n)* Localize places tab
- *(i18n)* Localize citation editor
- *(i18n)* Localize repositories and tasks tabs
- *(i18n)* Localize groups, names and labels
- *(i18n)* Localize chart and report dialogs

### Miscellaneous Tasks

- Cargo init
- Ignore test_data directory

### Performance

- *(gui)* Cache connector geometry per scene
- *(gui)* Borrow inspector and bookmark data
- *(gui)* Cache inspector root relationship

### Refactor

- *(gui)* Fold the toolbar into the file menu
- *(layout)* Tighten chain spacing to 24px with 12px spouse gaps
- *(gui)* Split layout into submodules
- *(gui)* Split the inspector into submodules
- *(gui)* Split the window into submodules
- *(db)* Migrate legacy notes to first-class records
- *(gui)* Replace contour packing with rank-based layout and node-detouring connectors
- *(gui)* Share person search criteria fields
- *(search)* Share person criteria descriptions
- *(gui)* Move navigation into the workspace toolbar
- *(backup)* Split share bundle writer into steps
- *(backup)* Reuse snapshot and schema helpers
- *(backup)* Use bundle paths for share media
- *(app)* Type and localize job outcomes
- *(backup)* Rename schema version helper

### Styling

- *(gui)* Drop the arrow glyph from the import button

### Testing

- *(db)* Cover schema creation, foreign keys and cascades
- *(model)* Cover linking, cycle prevention, traversal and removal
- *(db)* Consolidate storage layer tests into db::tests
- *(db)* Cover transactional commit and rollback
- *(gedcom)* Cover import, export and round trip
- *(gedcom)* Cover privacy family filtering
- *(gedcom)* Simplify alternate-name assertion
- *(notes)* Cover cascades and dialog wiring
- *(gedcom)* Cover association privacy filtering
- *(db)* Cover migration version matrix
- *(db)* Cover event and family links during merges
- *(problems)* Cover old parents and posthumous marriages
