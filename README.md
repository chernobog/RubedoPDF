<p align="center">
  <img src="packaging/assets/rubedopdf-128.png" alt="RubedoPDF Icon" width="96" />
</p>

# RubedoPDF (`rubedopdf`)

A fast, lightweight, keyboard-friendly PDF reader written in pure Rust, inspired by **[SumatraPDF](https://github.com/sumatrapdfreader/sumatrapdf)** and **[qpdfview](https://github.com/bendikro/qpdfview)**.

Built with [`iced`](https://github.com/iced-rs/iced) (`0.14`), [`pdfium-render`](https://github.com/ajrcarey/pdfium-render), and SQLite (`rusqlite`).

| Dark UI & Document Outline | Invert Lightness (Dark Pages) |
|---|---|
| ![Dark UI & Document Outline](docs/screenshots/outline.png) | ![Invert Lightness](docs/screenshots/dark-pages.png) |
| **Sepia Mode & Text Highlighting** | **Distraction-Free Reader View** |
| ![Sepia Mode & Highlighting](docs/screenshots/sepia-highlight.png) | ![Reader View](docs/screenshots/reader.png) |

## Features

- **View Modes**: Single Page (`Ctrl+6`), Facing (`Ctrl+7`), and Book View (`Ctrl+8`), each with an independent Continuous scroll toggle (`C`).
- **Sticky Auto-Fit & Smooth Live Resize**: `Fit Width` (`Ctrl+3`, default for new documents) and `Fit Page` (`Ctrl+2`) automatically rescale when resizing the window or toggling sidebars, using GPU-scaled live preview with debounced crisp re-rasterization.
- **Dark-First UI, Light & High-Contrast Themes & Reading Tints**: Dark UI by default with optional **Light** and **High Contrast** themes, **Invert Lightness (`Ctrl+I`)** for dark-mode pages, and **Sepia Warm-Paper Tint** (`#F4ECD8` paper / `#2A221A` ink) — configurable in **Preferences (`Ctrl+,`)**.
- **Crisp Vector UI Scaling**: Scale the entire interface (`80%`–`250%`) via `Ctrl+Alt+=` / `-` / `0`, Preferences, or the Command Palette, persisted in `config.toml`.
- **Multi-Tab, Session Persistence & Single-Instance IPC**: Open multiple PDFs in tabs, middle-click a tab to close, reopen closed tabs (`Ctrl+Shift+T`), restore open tabs and per-file reading positions, remember the last opened directory, and forward new files to an existing window with `--unique` or `--instance <name>`.
- **Opaque Floating Menu Bar & Right-Click Context Menu**: Classic `File / Edit / View / Tabs / Bookmarks / Help` menus (`F10` keyboard navigation) plus a context-aware right-click menu on the PDF viewport.
- **Back / Forward Navigation History**: Jump to outline chapters, bookmarks, or internal links and press `Alt+Left` / `Alt+Right` to navigate back and forward.
- **True Character-Stream Text Selection & Smart Copy**: Middle-click on the page to toggle **Pan ↔ Text Select** (or hold `Shift+Drag` anytime, double-click to select a word, `Ctrl+A` for the page). Right-drag and middle-drag pan anytime. Copied text (`Ctrl+C`) automatically unwraps column line breaks and de-hyphenates split words (toggleable in Preferences).
- **Highlights, Sticky Notes, Markdown & Direct PDF Export**: Highlight selected text (`Ctrl+H`) or attach sticky notes (`Ctrl+M`), persisted non-destructively in SQLite, and export via **File → Export Annotations (Markdown)...** or **File → Export Annotated PDF...** (writes standard PDF `Highlight` and `Text` annotation objects).
- **Offline Neural Read Aloud & Accessibility**: Embedded **Kokoro-82M + ONNX Runtime** continuous multi-page Read Aloud (`Ctrl+Shift+R`, `Esc` to stop) with US/UK voices, speed control, screen-reader announcements, and **Copy Page Text (`Ctrl+Shift+C`)**.
- **Printing, Presentation Mode & More**: Native printing (`Ctrl+P`), Presentation Mode (`F5`), password-protected PDF support, clickable internal/external links, drag-and-drop opening, and manual/auto-reload (`R`).

## Keyboard & Mouse Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+O` | Open PDF file (remembers last directory) |
| `R` / `Ctrl+R` | Reload active document |
| `Ctrl+W` / `Middle-click tab` | Close active tab |
| `Ctrl+Q` | Exit |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / Previous tab |
| `Ctrl+Shift+T` | Reopen closed tab |
| `Alt+Left` / `Alt+Right` | Navigate Back / Forward in jump history |
| `Ctrl+F` / `F3` / `Shift+F3` | Find / Find Next / Find Previous |
| `Ctrl+G` | Focus Go-to-Page input |
| `Ctrl+D` | Document Properties |
| `Ctrl+P` | Print document |
| `Ctrl+,` | Preferences |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Actual Size / Fit Page / Fit Width |
| `+` / `-` / `0` / `Ctrl+Wheel` | Zoom In / Zoom Out / Actual Size |
| `Left-drag` (Pan mode) / `Right` or `Middle-drag` | Pan document |
| `Middle-click` (on page) | Toggle Pan ↔ Text Select mode |
| `Shift+Drag` / `Double-click` / `Ctrl+A` | Select text / select word / select page |
| `Ctrl+C` / `Ctrl+H` / `Ctrl+M` | Copy (with reflow) / Highlight / Add Note |
| `Ctrl+Shift+C` | Copy full page text |
| `Ctrl+Shift+R` | Read aloud continuously (`Esc` to stop) |
| `Right-click` (on page) | Open context menu |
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
| `Escape` | Dismiss menus, dialogs, search, or selection |

## Installation

### Linux (Debian / Ubuntu / Pop!_OS — APT Repository)

```bash
# Install
curl -fsSL https://rubedo.akhensetukh.com/rubedopdf-archive-keyring.gpg | sudo tee /usr/share/keyrings/rubedopdf.gpg > /dev/null
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/rubedopdf.gpg] https://rubedo.akhensetukh.com stable main" | sudo tee /etc/apt/sources.list.d/rubedopdf.list
sudo apt update
sudo apt install rubedopdf
```

```bash
# Uninstall
sudo apt remove rubedopdf
sudo rm -f /etc/apt/sources.list.d/rubedopdf.list /usr/share/keyrings/rubedopdf.gpg
sudo apt update
```

### Pre-built Packages

Pre-built packages are attached to [GitHub Releases](../../releases):

- **Linux (Debian / Ubuntu / Pop!_OS)**: Install `rubedopdf_<version>_amd64.deb` (`sudo apt install ./rubedopdf_*.deb`), or extract `rubedopdf-<version>-linux-amd64.tar.gz` and run `./install.sh` (no `sudo` required). Both add `rubedopdf` to your application menu and register it under **Open With** for `.pdf` files.
- **macOS**: Install via Homebrew (`brew tap chernobog/tap && brew install --cask rubedopdf`), or open `rubedopdf-<version>-macos-<arch>.dmg` and drag `RubedoPDF.app` into **Applications**.
- **Windows**: Run `rubedopdf-<version>-windows-x86_64-setup.exe` (Start Menu + **Open With** `.pdf` registration), or extract `rubedopdf-<version>-windows-x86_64.zip` and double-click `rubedopdf.exe`.

## Requirements & Quick Start

- **Platforms**: Linux (`x86_64`, `aarch64`), macOS (`x86_64`, `aarch64`), and Windows (`x86_64`, `aarch64`). On macOS, `Cmd` substitutes for `Ctrl` in keyboard shortcuts.
- **Toolchain**: Rust (`cargo`, `rustc`)
- **Build-time tools**: `curl` and `tar` (used by `build.rs` to automatically download the platform's PDFium shared library from `bblanchon/pdfium-binaries` if not already present; set `RUBEDOPDF_SYSTEM_PDFIUM=1` or `RUBEDOPDF_PDFIUM_PATH=/path/to/libpdfium.so` for offline/distro builds)

```bash
# Run unit tests
cargo test

# Run in debug mode (optionally with a PDF and #page)
cargo run -- path/to/document.pdf#5

# Build optimized release binary
cargo build --release
```

## Licensing & Attribution

- `rubedopdf` is licensed under the [MIT License](LICENSE).
- `libpdfium.so` is redistributed under the PDFium (BSD 3-Clause) and `bblanchon/pdfium-binaries` (MIT) licenses.
- Embedded neural TTS uses **Kokoro-82M** (Apache-2.0), **`misaki-rs`** (Apache-2.0), and **`ort` / ONNX Runtime** (MIT). See [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for full notices.
