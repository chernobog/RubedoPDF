# Phase J: PDFium → `hayro` Pure-Rust Migration Roadmap

## Goal

Replace the C++ `libpdfium.so` (`pdfium-render`) dependency with [`hayro`](https://github.com/LaurenzV/hayro) (`hayro`, `hayro-syntax`, `hayro-interpret`) once `hayro` reaches minimum baseline viable parity with PDFium.

This eliminates the only C++ FFI boundary and all 5 `unsafe` wrappers in `src/pdf_backend.rs`, enables true parallel page rendering (no global `PDFIUM_LOCK`), and simplifies packaging across Linux (`.deb`/APT), macOS (`.dmg`/Homebrew), and Windows (`.exe`/Winget) to a single pure-Rust binary.

---

## Minimum Baseline Viable Parity Gate

Because all PDFium calls are already isolated in `src/pdf_backend.rs` (12 backend methods), `hayro` must cover these 6 capabilities before switching:

- [ ] **Rendering Fidelity & Codecs**: RGBA page rendering at arbitrary zoom + 90°/180°/270° rotation on complex multi-column / illustrated PDFs (transparency groups, soft masks, shading patterns, embedded CFF/CID/Type 1 fonts, JPEG2000, JBIG2, CCITT).
- [ ] **Encryption / Passwords**: Opening password-protected PDFs and distinguishing `PasswordRequired` from corrupt/IO errors (`open_with_password`).
- [ ] **Geometry & Metadata**: `page_count`, `page_info` (width/height), and `document_metadata` (Info dictionary + PDF version).
- [ ] **Document Outline (TOC)**: Hierarchical outline items and target page indices (`document_outline`).
- [ ] **Interactive Links**: Hit-testing internal page destinations and external `http://` / `https://` URIs (`link_at_point`).
- [ ] **Text Layer & Glyph Bounds**: Full-page Unicode extraction + per-character/per-line bounding boxes for `search_page`, `select_text_between_points`, `select_word_at_point`, and `select_all_text_rects`.

*(Post-processing helpers — `invert_lightness_rgba`, `apply_sepia_tint_rgba`, `reflow_copied_text`, `is_safe_external_uri`, `clamp_render_dimensions`, and `format_pdf_date` — are already 100% pure Rust and require no changes.)*

---

## 4-Stage Migration Plan

### J1 — Engine Trait Prep *(can be done anytime)*
- Split `src/pdf_backend.rs` into `src/pdf/mod.rs` (`trait PdfEngine: Send + Sync` + shared pure-Rust helpers) and `src/pdf/pdfium.rs`.
- Replace `PdfPageRenderRotation` in public signatures with our own `PageRotation` enum so no `pdfium-render` types leak outside `src/pdf/pdfium.rs`.

### J2 — Opt-In `hayro` Backend
- Add `src/pdf/hayro_backend.rs` behind `--features backend-hayro` (keeping `backend-pdfium` as the default feature).
- Gate `build.rs`'s PDFium download on `CARGO_FEATURE_BACKEND_PDFIUM`.
- Under `backend-hayro`, omit `PDFIUM_LOCK` and all `unsafe` `Send`/`Sync`/lifetime wrappers.

### J3 — Parity & Performance Verification
- Validate `backend-hayro` against a real-world test corpus (multi-column RPG rulebooks, encrypted PDFs, rotated pages, deep outlines, clickable links, hyphenated text) comparing visual output, text selection/copy accuracy, memory usage, and render latency against PDFium.

### J4 — Flip Default & Simplify Packaging
- Make `backend-hayro` the default feature (keep `backend-pdfium` opt-in for one release as a fallback).
- Once proven, remove `libpdfium.so` bundling from `build.rs`, `.deb`, `.dmg`, and Windows Inno Setup.

---

## How to Keep Tabs on `hayro` Development

1. **GitHub Watch (Releases only)**: Visit https://github.com/LaurenzV/hayro and click **Watch → Custom → Releases** to get notified only when new versions ship.
2. **Releases Atom/RSS Feed**: Subscribe to `https://github.com/LaurenzV/hayro/releases.atom` in any RSS reader or Discord/Slack webhook.
3. **GitHub Tracking Issue**: Keep a pinned tracking issue in `chernobog/RubedoPDF` referencing this document and the 6-point parity checklist above.
4. **Automated Check (Optional)**: A lightweight monthly GitHub Action can query `https://crates.io/api/v1/crates/hayro` and post a comment on the tracking issue whenever a new `hayro` version is published.
