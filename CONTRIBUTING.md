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

- `src/main.rs` — Entry point, CLI parsing, config directory setup, and `AppFlags` initialization.
- `src/cli.rs` — `clap` CLI argument definitions (`file.pdf#page` syntax).
- `src/ui.rs` — `RpdfApp` (`iced::Application`), state management, keyboard shortcuts, toolbar/sidebar/status bar, and theme-aware styles.
- `src/canvas.rs` — `DocumentCanvas` page layout, bounded texture cache, zoom/fit (`fit_width`, `fit_page`), rotation, and scroll offset mapping.
- `src/layout.rs` — `ViewMode` (`Single`, `Facing`, `Book`) row/page geometry model.
- `src/pdf_backend.rs` — `PdfDocumentBackend` (`pdfium-render` wrapper), metadata extraction, text search, and `invert_lightness_rgba`.
- `src/db.rs` — SQLite persistence (`tabs`, `bookmarks`, `per_file_settings`) with additive schema migrations.
- `src/settings.rs` — TOML configuration (`AppSettings`) with `#[serde(default)]` backwards compatibility.
- `src/menu_overlay.rs` & `src/menu_bar_widget.rs` — Custom opaque floating dropdown menu overlay.
- `src/modal.rs` — Generic centered modal overlay with dimmed backdrop.
- `build.rs` — Fetches `libpdfium.so` from `bblanchon/pdfium-binaries` if missing.

## Guidelines

- **Keep it clean-room**: `rubedopdf` is MIT-licensed pure Rust. Do not copy GPL-licensed C++ code from `qpdfview`.
- **Zero warnings**: Keep `cargo check` and `cargo test` free of compiler or manifest warnings.
- **Database changes**: Use non-destructive additive migrations (`ALTER TABLE ... ADD COLUMN ...`) and add a unit test in `src/db.rs`.
- **Geometry & state changes**: Add unit tests in `src/layout.rs`, `src/canvas.rs`, or `src/settings.rs` as appropriate.

## Good Next Contributions

- **Screen-reader & assistive technology support (Future)**: `iced 0.10` lacks AccessKit integration; upgrading to `iced 0.13+` and exposing extracted PDF page text (`PdfDocumentBackend::extract_text`) to AT-SPI2 / VoiceOver / UIA will enable full screen-reader support (Orca, VoiceOver, NVDA).
- **GitHub Actions CI**: Automated `cargo check`, `cargo test`, and cross-platform release archive packaging (Linux, macOS, Windows).
- **Linux `.desktop` & packaging**: `.desktop` launcher with `MimeType=application/pdf;` and AppImage / `.deb` packaging.
