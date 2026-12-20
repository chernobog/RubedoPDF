# Flatpak / Flathub Packaging (`io.github.chernobog.RubedoPDF`)

This directory contains the Flathub-ready Flatpak manifest, desktop entry, and AppStream MetaInfo for RubedoPDF.

---

## Before Submitting to Flathub

1. **Add a screenshot to `io.github.chernobog.RubedoPDF.metainfo.xml`**:
   Flathub review requires at least one `<screenshots>` block with a public HTTPS image URL (e.g. a raw GitHub URL of a screenshot).
2. **Generate `cargo-sources.json`** (required for Flathub's offline Cargo build):
   ```bash
   pipx run --spec git+https://github.com/flatpak/flatpak-builder-tools.git#subdirectory=cargo \
     flatpak-cargo-generator Cargo.lock -o packaging/flatpak/cargo-sources.json
   ```
3. **Build & test locally**:
   ```bash
   flatpak install -y flathub org.freedesktop.Platform//24.08 org.freedesktop.Sdk//24.08 org.freedesktop.Sdk.Extension.rust-stable//24.08 org.flatpak.Builder
   flatpak-builder --force-clean --user --install build-dir packaging/flatpak/io.github.chernobog.RubedoPDF.yml
   flatpak run io.github.chernobog.RubedoPDF
   ```
4. **Lint for Flathub**:
   ```bash
   flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest packaging/flatpak/io.github.chernobog.RubedoPDF.yml
   ```
5. **Submit to Flathub**:
   - Fork `flathub/flathub`, create a `new-pr` branch, copy `io.github.chernobog.RubedoPDF.yml` and `cargo-sources.json` into the repo root, and open a PR against `flathub/flathub:new-pr`.
   - Once accepted, verify `io.github.chernobog.RubedoPDF` on Flathub by signing in with your `chernobog` GitHub account.
