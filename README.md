# rubedopdf

A fast, lightweight, keyboard-friendly PDF reader written in pure Rust, inspired by **SumatraPDF** and **qpdfview**.

Built with [`iced`](https://github.com/iced-rs/iced) (0.10), [`pdfium-render`](https://github.com/ajrcarey/pdfium-render), and SQLite (`rusqlite`).

## Features

- **SumatraPDF-style View Modes**: Single Page (`Ctrl+6`), Facing (`Ctrl+7`), and Book View (`Ctrl+8`), each with an independent Continuous scroll toggle (`C`).
- **Dark-First UI + Optional Light Theme**: Dark UI by default with an optional Light UI theme (`View -> Light UI Theme`, persisted in `config.toml`).
- **Crisp Vector UI Scaling**: Scale the entire interface (menus, tabs, toolbar, sidebar, dialogs) via `View -> UI Scale Larger / Smaller / Reset` (`Ctrl+Alt+=` / `-` / `0`) or Command Palette presets (`100%`–`200%`), persisted in `config.toml`.
- **qpdfview-style Invert Lightness (`Ctrl+I`)**: Inverts HSL lightness on rendered PDF pages so white paper becomes black and black text becomes white while preserving color hues.
- **Multi-Tab & Session Persistence**: Open multiple PDFs in tabs, restore open tabs and per-file reading positions (page, zoom, view mode, rotation) across restarts, and access Recent Documents from the File menu or Welcome screen.
- **Opaque Floating Menu Bar**: Classic `File / Edit / View / Tabs / Bookmarks / Help` menus with hover switching and shortcut hints.
- **Collapsible Document Outline & Bookmarks**: Sidebar with hierarchical Table of Contents and per-document bookmarks.
- **Fast Search & Command Palette**: `Ctrl+F` / `F3` / `Shift+F3` wrapping text search, plus a `:` / `/` Command Palette for quick page jumps, search, and commands.
- **Document Properties (`Ctrl+D`)**: Displays PDFium metadata, file size, page count, and page dimensions.
- **CLI & Drag-and-Drop Support**: Launch directly with `rubedopdf document.pdf` or `rubedopdf document.pdf#5` to jump to page 5, or drag-and-drop a `.pdf` file onto the window.
- **Reload & Auto-Reload (`R`)**: Press `R` (or `Ctrl+R`) to reload a modified PDF in place, or let `rubedopdf` automatically refresh when the active file changes on disk.
- **Password-Protected PDFs**: Prompts with a masked password dialog when opening encrypted PDFs.
- **Clickable Page Links**: Click internal PDF cross-references to jump to target pages, or click `http://` / `https://` links to open them in your browser.
- **Text Selection & Copy (`Ctrl+C`)**: Hold `Shift+Drag` (or toggle **Edit → Text Select Mode**) to select text on a page, `Ctrl+A` to select the current page, and `Ctrl+C` to copy to the clipboard.
- **Annotations & Highlights (`Ctrl+H` / `Ctrl+M`)**: Highlight selected regions (`Ctrl+H`) or attach sticky notes (`Ctrl+M`), persisted non-destructively in SQLite and listed in the sidebar.

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+O` | Open PDF file |
| `R` / `Ctrl+R` | Reload active document |
| `Ctrl+W` / `Ctrl+Q` | Close active tab / Exit |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / Previous tab |
| `Ctrl+Shift+T` | Reopen closed tab |
| `Ctrl+F` / `F3` / `Shift+F3` | Find / Find Next / Find Previous |
| `Ctrl+G` | Focus Go-to-Page input |
| `Ctrl+D` | Document Properties |
| `Ctrl+P` | Print document |
| `Ctrl+,` | Preferences |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Actual Size / Fit Page / Fit Width |
| `+` / `-` / `0` / `Ctrl+Wheel` | Zoom In / Zoom Out / Actual Size |
| `Click & Drag` | Pan zoomed page (hand tool) |
| `Shift+Drag` / `Ctrl+C` | Select text / copy to clipboard |
| `Ctrl+A` | Select all text on current page |
| `Ctrl+Alt+=` / `-` / `0` | UI Scale Larger / Smaller / Reset (`100%`) |
| `Ctrl+6` / `Ctrl+7` / `Ctrl+8` | Single Page / Facing / Book View |
| `C` | Toggle Continuous mode |
| `Ctrl+Shift+Left` / `Right` | Rotate Left / Right |
| `Ctrl+I` | Toggle Invert Lightness (dark pages) |
| `N` / `P`, `J` / `K`, `Space` | Next / Previous page |
| `Home` / `End` | First / Last page |
| `F5` / `F8` / `F11` / `F12` | Presentation / Toolbar / Fullscreen / Sidebar |
| `F10` | Open menu bar (Arrows / Enter to navigate) |
| `:` / `/` | Open Command Palette |
| `Escape` | Dismiss menus, dialogs, search, or errors |

## Installation

Pre-built packages are attached to [GitHub Releases](../../releases):

- **Linux (Debian / Ubuntu / Pop!_OS)**: Install `rubedopdf_<version>_amd64.deb` (`sudo apt install ./rubedopdf_*.deb`), or extract `rubedopdf-<version>-linux-amd64.tar.gz` and run `./install.sh` (no `sudo` required). Both add `rubedopdf` to your application menu and register it under **Open With** for `.pdf` files.
- **macOS**: Open `rubedopdf-<version>-macos-<arch>.dmg` and drag `RubedoPDF.app` into **Applications**.
- **Windows**: Run `rubedopdf-<version>-windows-x86_64-setup.exe` (Start Menu + **Open With** `.pdf` registration), or extract `rubedopdf-<version>-windows-x86_64.zip` and double-click `rubedopdf.exe`.

## Requirements & Quick Start

- **Platforms**: Linux (`x86_64`, `aarch64`), macOS (`x86_64`, `aarch64`), and Windows (`x86_64`, `aarch64`). On macOS, `Cmd` substitutes for `Ctrl` in keyboard shortcuts.
- **Toolchain**: Rust (`cargo`, `rustc`)
- **Build-time tools**: `curl` and `tar` (used by `build.rs` to automatically download the platform's PDFium shared library from `bblanchon/pdfium-binaries` if not already present)

```bash
# Run unit tests
cargo test

# Run in debug mode (optionally with a PDF and #page)
cargo run -- path/to/document.pdf#5

# Build optimized release binary
cargo build --release
```

## Contributing

Contributions and forks are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for architecture notes, development guidelines, and good next issues.

## Licensing & Attribution

- `rubedopdf` is licensed under the [MIT License](LICENSE).
- `libpdfium.so` is redistributed under the PDFium (BSD 3-Clause) and `bblanchon/pdfium-binaries` (MIT) licenses. See [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for full notices.
