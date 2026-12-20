# stemma-flow

[![CI](https://github.com/opentaikai/stemma-flow/actions/workflows/ci.yml/badge.svg)](https://github.com/opentaikai/stemma-flow/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/opentaikai/stemma-flow)](https://github.com/opentaikai/stemma-flow/releases)
[![License: Apache 2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](LICENSE)

**A local-first desktop genealogy application for large family trees.**

Stemma Flow keeps each tree in a single SQLite file, using an event-centric,
Gramps-style model tuned for 10,000+ individuals, with a large-tree mode
validated at 1.4 million people for import/export, indexed search, paged
browsing and focused graphs. Import GEDCOM and export GEDCOM 5.5.1 or 7.0,
edit on an interactive graph, and produce charts, reports and a static
website — all offline.

Runs on Linux (X11 and Wayland), macOS, and Windows.

<p align="center">
  <img src="docs/assets/overview.png" alt="Stemma Flow graph view with the person inspector open" width="800">
</p>

## Tauri + Svelte experiment

This branch also contains an experimental Tauri 2 desktop shell with a
Vite + Svelte + TypeScript frontend under `frontend/` and `src-tauri/`.
The existing egui application remains the default binary and the
experimental shell only covers a vertical slice: welcome/recent trees,
open/create/close, graph and people views, basic person editing, an
application menu bar matching the egui menus, settings, language switching,
bookmarks, an About dialog, and GEDCOM import progress.

The frontend can be checked and built independently:

```bash
cd frontend
npm install
npm run check
npm run test
npm run build
```

Running the Tauri shell requires the Tauri 2 Linux system dependencies
(for example `libwebkit2gtk-4.1-dev`, `libsoup-3.0-dev`, `libgtk-3-dev`
and `libjavascriptcoregtk-4.1-dev`). Then from the repository root:

```bash
./frontend/node_modules/.bin/tauri dev
```

The shared Rust backend is exposed through `stemma_flow::bridge` and the
Tauri commands in `src-tauri/src/lib.rs`. The Tauri shell depends on the
library with `default-features = false`, excluding the egui/eframe UI stack
(the default `egui-ui` feature remains enabled for the existing egui binary
and tests). Native Tauri packaging is not enabled for the experiment yet.

## Features

- **Single-file trees:** one SQLite database per tree, with transactional
  saves, backups and share bundles. No account, no cloud.
- **GEDCOM 5.5.1 and 7.0:** tolerant import with automatic version detection,
  recoverable warnings and encoding fallbacks; deterministic 5.5.1 export
  remains the default, with an opt-in 7.0 export profile. Imports and exports
  report progress and can be cancelled, and export streams directly to disk.
- **Multiple parentage:** birth, adoptive, foster, step and sealing child
  links, editable in the inspector and round-tripped through GEDCOM `PEDI`.
- **Graph-first editing:** pan and zoom the canvas, switch between All,
  Pedigree, Family and Descendants views, and double-click a person to edit.
- **Evidence and research:** sources, reusable citations and a global
  Citations view with inline editing; facts and events with witnesses;
  inspector note previews and a global Notes view, tasks, groups, labels and
  bookmarks.
- **Places and maps:** hierarchical place records with types, enclosed-by
  links, alternate names and date ranges; optional OpenStreetMap geocoding
  and raster tiles, and gazetteer search.
- **Search and cleanup:** Find Everywhere, search and replace, duplicate
  detection and merge, DataClean and PlaceClean.
- **Reports and publishing:** family group sheets, individual summaries and
  lists, ahnentafel, descendant lists, kinship, timelines, calendars,
  administrative lists, family history books and a static website. Reports
  export as HTML, PDF, OpenDocument, RTF, LaTeX or plain text.
- **Change history:** optional per-tree save explanations, draft snapshots
  with conflict detection, and a filterable audit log exported as HTML, PDF
  or CSV.
- **Privacy controls:** living and private people can be filtered from
  reports and exports; audit history stays out of GEDCOM and website exports
  and is opt-in for share bundles.
- **Seven interface languages:** English, Deutsch, Español, Français, Italiano,
  Русский and 简体中文; switch languages at runtime in Settings. The Spanish,
  French, Italian, Russian and Simplified Chinese catalogs are machine
  translated and await native-speaker review.
- **Unicode text:** CJK, Arabic, Hebrew and emoji display through the
  operating system's installed fonts.

## Installation

### Download a prebuilt binary

The easiest way to install Stemma Flow is to download a binary from
[GitHub Releases](https://github.com/opentaikai/stemma-flow/releases).

| Platform | Architecture | Download |
|---|---|---|
| Linux | x86_64 | [stemma-flow_linux-x86_64](https://github.com/opentaikai/stemma-flow/releases/latest/download/stemma-flow_linux-x86_64) |
| macOS | Apple Silicon (ARM64) | [stemma-flow_macos-arm64](https://github.com/opentaikai/stemma-flow/releases/latest/download/stemma-flow_macos-arm64) |
| macOS | Intel (x86_64) | [stemma-flow_macos-x86_64](https://github.com/opentaikai/stemma-flow/releases/latest/download/stemma-flow_macos-x86_64) |
| Windows | x86_64 | [stemma-flow_win-x86_64.exe](https://github.com/opentaikai/stemma-flow/releases/latest/download/stemma-flow_win-x86_64.exe) |

#### Linux

**Requirements:** x86_64 Linux with glibc 2.39 or later (Ubuntu 24.04 or
newer) and an X11 or Wayland session with OpenGL. The prebuilt binary is
dynamically linked against glibc and is not compatible with musl-based
distributions such as Alpine Linux.

The desktop stack (XKB, X11/Wayland and OpenGL) is loaded at runtime, so it
does not appear in `ldd`. On Debian/Ubuntu, install the runtime libraries:

```bash
sudo apt install libxkbcommon0 libxkbcommon-x11-0 \
    libwayland-client0 libwayland-egl1 \
    libegl1 libgl1 libx11-6 libx11-xcb1 libxcb1 \
    libxcursor1 libxrender1 libxi6 libdbus-1-3
```

Use the equivalent packages on other distributions.

Native file dialogs use the XDG desktop portal and fall back to Zenity. On minimal X11 installations, install one of them:

```bash
sudo apt install zenity
# or
sudo apt install xdg-desktop-portal xdg-desktop-portal-gtk
```

Download `stemma-flow_linux-x86_64`, make it executable, and run it:

```bash
chmod +x stemma-flow_linux-x86_64
./stemma-flow_linux-x86_64
```

#### macOS

Download the binary matching your processor and make it executable:

```bash
chmod +x stemma-flow_macos-arm64
./stemma-flow_macos-arm64
```

For Intel Macs, use `stemma-flow_macos-x86_64` instead.

If macOS blocks the application, allow it under **System Settings → Privacy &
Security**.

#### Windows

Download `stemma-flow_win-x86_64.exe` and run it directly or from PowerShell:

```powershell
.\stemma-flow_win-x86_64.exe
```

If SmartScreen appears, choose **More info → Run anyway**.

### Verify checksums

Each release includes a `SHA256SUMS` file for every published binary, plus a
`SHA256SUMS.sigstore.json` Sigstore bundle for the manifest.

Download `SHA256SUMS` and the binary you want to verify into the same
directory.

**Linux:**

```bash
sha256sum -c --ignore-missing SHA256SUMS
```

**macOS:**

```bash
shasum -a 256 -c --ignore-missing SHA256SUMS
```

**Windows (PowerShell):**

```powershell
Get-FileHash .\stemma-flow_win-x86_64.exe -Algorithm SHA256
```

Compare the resulting hash with the matching entry in `SHA256SUMS`.

### Build from source

Building from source requires a working [Rust toolchain](https://www.rust-lang.org/tools/install),
including Cargo. The project uses Rust 2024, so Rust 1.85 or later is needed.

On Debian/Ubuntu, install the packages used by the release build:

```bash
sudo apt update
sudo apt install -y build-essential pkg-config libegl1-mesa-dev libpipewire-0.3-dev libgbm-dev
```

Clone the repository and build:

```bash
git clone https://github.com/opentaikai/stemma-flow.git
cd stemma-flow
cargo build --release
```

The compiled executable is available at `target/release/stemma-flow`.

## Running Stemma Flow

Stemma Flow has no command-line flags. Start the binary (or use
`cargo run --release`) and the desktop window opens:

- On first launch you get the welcome dashboard: create a new tree, open an
  existing `.db` file, or import a GEDCOM file.
- After that, the most recently opened tree is reopened automatically.
- Trees above 50,000 people open in large-tree mode with indexed name
  search, a paged People list, paged global record lists, focused
  pedigree/family/descendant graphs and on-demand relative details. Loads run
  in the background and can be cancelled. This path was validated at 1.4
  million people: browsing peaked around 322 MiB, import around 1.3 GiB and
  streaming export around 3.4 GiB, so 16 GiB of RAM is comfortable. The full
  All graph, relationship-to-root column and unfiltered all-person reports
  remain intended for smaller trees. Editing in large-tree mode is in
  development.
- Family data stays on your machine. Online place lookups and map tiles are
  off until you enable them in **Settings**.

## Troubleshooting

### `XKBNotFound` or "libxkbcommon could not be loaded" on startup

Stemma Flow needs the XKB runtime libraries:

- `libxkbcommon.so.0` on every Linux session;
- `libxkbcommon-x11.so.0` when using X11.

On Debian/Ubuntu:

```bash
sudo apt install libxkbcommon0 libxkbcommon-x11-0
```

Use the equivalent packages on other distributions. On NixOS, prebuilt
binaries cannot find store libraries through `dlopen`; enable
`programs.nix-ld.enable = true` or build from source.

### `libwayland-egl.so` or `libwayland-client.so` could not be loaded

The Wayland backend needs the Wayland client libraries. On Debian/Ubuntu:

```bash
sudo apt install libwayland-client0 libwayland-egl1
```

Use the equivalent packages on other distributions.

### X11 sessions and `WAYLAND_DISPLAY`

Stemma Flow selects the backend from `XDG_SESSION_TYPE`: an X11 session uses
X11 even when `WAYLAND_DISPLAY` is still set in the environment. To override
the detected backend, use `STEMMA_FLOW_BACKEND`:

```bash
STEMMA_FLOW_BACKEND=x11 ./stemma-flow_linux-x86_64
STEMMA_FLOW_BACKEND=wayland ./stemma-flow_linux-x86_64
```

Older releases that do not read this variable can be forced with
`env -u WAYLAND_DISPLAY ./stemma-flow_linux-x86_64`.

### Non-Latin text shows boxes

The interface uses egui's bundled Latin font plus the operating system's
installed fonts for other scripts. If CJK, Arabic, Hebrew or emoji characters
appear as boxes, install the matching system fonts. On Debian/Ubuntu:

```bash
sudo apt install fontconfig fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji
```

Use the equivalent `noto-*` packages on Fedora, Arch and other distributions.
Windows and macOS normally include the needed fonts. The app does not ship a
large CJK font bundle.

egui 0.38 supports Unicode glyph coverage but does not yet implement full
bidirectional (RTL/BiDi) text layout and editing. Pure Arabic or Hebrew labels
may display correctly, but mixed-direction text and RTL cursor behaviour are
not guaranteed.

### File dialogs do not open

Stemma Flow uses the XDG desktop portal for native dialogs, with a Zenity
fallback. If **New Family Tree**, **Open Tree** or the import/export pickers
do nothing, install one of the backends:

```bash
sudo apt install zenity
# or
sudo apt install xdg-desktop-portal xdg-desktop-portal-gtk
```

**New Family Tree**, **Open Tree**, **Import GEDCOM** and **Export GEDCOM**
also offer in-app path fields, so those actions work without any native
dialog backend. Backup, restore and media pickers still need Zenity or the
portal.

## Keyboard and mouse

| Shortcut | Action |
|---|---|
| `Ctrl/Cmd + Shift + F` | Find Everywhere |
| `Ctrl/Cmd + Shift + D` | Bookmark or unbookmark the selected person |
| `Alt/Option + Left` | Navigate back |
| `Alt/Option + Right` | Navigate forward |

On the graph:

| Interaction | Action |
|---|---|
| Mouse wheel | Zoom around the cursor |
| Drag the background or middle-drag | Pan |
| Click a person | Select |
| Double-click a person | Open the full editor |
| Click empty space | Clear the selection |

## Where your data lives

- **Trees:** each tree is a `.db` SQLite file that you choose. SQLite keeps
  `-wal` and `-shm` sidecar files next to it while the tree is open. Use
  **File → Backup Tree…** for a consistent archive.
- **Media:** files stay where they are on disk. Paths inside the tree folder
  are stored relative to it, so keep the folder together when moving a tree.
- **Settings:** `<config_dir>/stemma-flow/config.toml` — for example
  `~/.config/stemma-flow/config.toml` on Linux,
  `~/Library/Application Support/stemma-flow/config.toml` on macOS, or
  `%APPDATA%\stemma-flow\config.toml` on Windows.
- **Recent trees:** stored by the desktop shell in its app storage (for
  example `~/.local/share/stemmaflow/app.ron` on Linux).
- **Map tiles:** `<cache_dir>/stemma-flow/tiles` when online map tiles are
  enabled.
- **Share bundles:** a folder containing a database snapshot, copied media and
  a manifest. Audit history and drafts are excluded unless you opt in.

## Built with

- Rust 2024 and [egui/eframe](https://github.com/emilk/egui) 0.38 for the
  native desktop interface.
- SQLite through [rusqlite](https://github.com/rusqlite/rusqlite), with the
  database bundled into the binary.
- A custom GEDCOM 5.5.1/7.0 parser and serializer.
- Optional online features use OpenStreetMap Nominatim for geocoding and
  OpenStreetMap raster tiles for the map.
- Toolbar icons are from [Google Material Symbols](https://fonts.google.com/icons),
  licensed under the Apache License 2.0; see
  [assets/icons/README.md](assets/icons/README.md) for sources and regeneration notes.

## Documentation

- [Reference manual](docs/reference.md) — storage and graph internals, every
  tab, reports, GEDCOM behavior and localization.
- [Roadmap](docs/roadmap.md) — current baseline and planned milestones.
- [Benchmarks](docs/benchmarks.md) — large-tree baseline results and
  reproduction.
- [Changelog](CHANGELOG.md) — release notes.
- [Contributing](docs/CONTRIBUTING.md) — development setup, quality gates and
  commit conventions.

## Contributing

Contributions are welcome. Bug reports and feature requests use the GitHub
issue templates, and pull requests should follow the checklist in the PR
template.

Before opening a PR, run:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
python3 scripts/i18n_audit.py --strict
python3 scripts/i18n_status.py --strict
```

See [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) for the full workflow,
including the reproducible large-tree benchmark harness.

## License

This project is licensed under the terms of the [Apache License 2.0](LICENSE).
