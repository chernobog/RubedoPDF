# Flatpak / Flathub Packaging (`io.github.chernobog.RubedoPDF`)

This directory contains the Flathub-ready Flatpak manifest, desktop entry, and AppStream MetaInfo for RubedoPDF.

---

## Before Submitting to Flathub

1. **Add a screenshot to `io.github.chernobog.RubedoPDF.metainfo.xml`**:
   Flathub review requires at least one `<screenshots>` block with a public HTTPS image URL (e.g. a raw GitHub URL of a screenshot).
2. **Generate `cargo-sources.json`** (already generated for `v0.2.4`; to regenerate after `Cargo.lock` changes):
   ```bash
   curl -fsSL https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/master/cargo/flatpak-cargo-generator.py -o /tmp/flatpak-cargo-generator.py
   uv run --with aiohttp --with tomlkit /tmp/flatpak-cargo-generator.py Cargo.lock -o packaging/flatpak/cargo-sources.json
   rm /tmp/flatpak-cargo-generator.py
   ```
3. **Build & test locally**:
   ```bash
   flatpak install -y flathub org.freedesktop.Platform//26.08 org.freedesktop.Sdk//26.08 org.freedesktop.Sdk.Extension.rust-stable//26.08 org.flatpak.Builder
   flatpak run org.flatpak.Builder --force-clean --user --install build-dir packaging/flatpak/io.github.chernobog.RubedoPDF.yml
   flatpak run io.github.chernobog.RubedoPDF
   ```
4. **Lint for Flathub**:
   ```bash
   flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest packaging/flatpak/io.github.chernobog.RubedoPDF.yml
   ```
5. **Submit to Flathub**:
   - Fork `flathub/flathub`, create a `new-pr` branch, copy `io.github.chernobog.RubedoPDF.yml` and `cargo-sources.json` into the repo root, and open a PR against `flathub/flathub:new-pr`.
   - Once accepted, verify `io.github.chernobog.RubedoPDF` on Flathub by signing in with your `chernobog` GitHub account.
