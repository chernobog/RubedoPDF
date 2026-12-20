# Contributing to `rubedopdf`

Thank you for your interest in contributing to `rubedopdf`!

## Getting Started

1. Fork the repository and clone your fork.
2. Create a feature branch:
   ```bash
   git checkout -b my-feature
   ```
3. Verify the build and test suite before making changes:
   ```bash
   cargo check
   cargo test
   ```
4. Make your changes, add unit tests where appropriate, and ensure `cargo check`, `cargo test`, and `cargo build --release` all succeed with **zero warnings**.
5. Open a Pull Request describing what you changed and why.

## Architecture Overview (`src/`)

- `src/main.rs` — Entry point, CLI parsing, single-instance IPC forwarding/server startup, config directory setup, embedded application icon + Linux Wayland `application_id`, and `iced::application` launch.
- `src/cli.rs` — `clap` CLI argument definitions (`file.pdf#page`, `--unique`, `--instance`).
- `src/ipc.rs` — Cross-platform single-instance IPC (Unix domain sockets with `0o600` permissions; authenticated `127.0.0.1` loopback on Windows).
- `src/ui.rs` — `RpdfApp` (`iced 0.14`), state management, keyboard/mouse shortcuts, navigation history, toolbar/sidebar/status bar, Preferences, and Markdown export.
- `src/canvas.rs` — `DocumentCanvas` page layout, bounded texture cache, sticky `ZoomMode` (`FitWidth`/`FitPage`/`Custom`), live GPU-scaled resize, rotation, panning, and character-stream text selection.
- `src/layout.rs` — `ViewMode` (`Single`, `Facing`, `Book`) row/page geometry model.
- `src/pdf_backend.rs` — `PdfDocumentBackend` (`pdfium-render` wrapper), metadata/outline extraction, text search, character/word selection, `reflow_copied_text`, `invert_lightness_rgba`, and `apply_sepia_tint_rgba`.
- `src/db.rs` — SQLite persistence (`tabs`, `bookmarks`, `annotations`, `per_file_settings`) with additive schema migrations.
- `src/settings.rs` — TOML configuration (`AppSettings`) with `#[serde(default)]` backwards compatibility.
- `src/icons.rs` — GPU vector toolbar icons.
- `src/print.rs` — Cross-platform printing (`lpstat`/`lp` on Unix, PowerShell `Start-Process -Verb Print` on Windows) and page-range validation.
- `src/menu_overlay.rs` & `src/menu_bar_widget.rs` — Custom opaque floating dropdown menu overlay and `ContextMenuHost` for right-click menus.
- `src/modal.rs` — Generic centered modal overlay with dimmed backdrop.
- `build.rs` — Fetches `libpdfium.so` from `bblanchon/pdfium-binaries` if missing (or skips/copies when `RUBEDOPDF_SYSTEM_PDFIUM=1` or `RUBEDOPDF_PDFIUM_PATH=/path/to/libpdfium.so` is set for offline/distro builds).

## Guidelines

- **Keep it clean-room**: `rubedopdf` is MIT-licensed pure Rust. Do not copy GPL-licensed C++ code from `qpdfview`.
- **Zero warnings**: Keep `cargo check` and `cargo test` free of compiler or manifest warnings.
- **Database changes**: Use non-destructive additive migrations (`ALTER TABLE ... ADD COLUMN ...`) and add a unit test in `src/db.rs`.
- **Geometry & state changes**: Add unit tests in `src/layout.rs`, `src/canvas.rs`, `src/pdf_backend.rs`, `src/ipc.rs`, or `src/settings.rs` as appropriate.

## Good Next Contributions

- **Screen-reader & assistive technology support**: Wire `iced 0.14` / AccessKit accessibility nodes to expose extracted PDF page text to AT-SPI2 / VoiceOver / NVDA.
- **Package manager distribution**: `microsoft/winget-pkgs` PR submission (`packaging/winget/`), official `Homebrew/homebrew-cask` (once ≥ 75 stars; `chernobog/homebrew-tap` is live), and official Debian/Ubuntu archive packaging (signed APT repo at `https://rubedo.akhensetukh.com` is live and auto-published via `release.yml`).
- **Direct PDF annotation export**: Write highlights and sticky notes back into PDF annotation objects in addition to Markdown export.
- **Pure-Rust PDF backend (`hayro`)**: Track [`hayro`](https://github.com/LaurenzV/hayro) parity and prepare the `PdfEngine` trait abstraction; see [docs/hayro-migration-roadmap.md](docs/hayro-migration-roadmap.md).
