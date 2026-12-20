# Winget Packaging (`Chernobog.RubedoPDF`)

Every `v*` tag release automatically opens a PR to `microsoft/winget-pkgs` via `.github/workflows/winget-publish.yml` (using `vedantmgoyal9/winget-releaser` / `komac`) once the one-time bootstrap below is completed. No Windows machine is required.

---

## One-Time Setup

1. **Fork `microsoft/winget-pkgs`** into `chernobog/winget-pkgs` on GitHub.
2. **Bootstrap the initial `0.2.3` PR** (required once so the package exists in `microsoft/winget-pkgs`):
   - Copy the 3 YAML files from `packaging/winget/` (`Chernobog.RubedoPDF.yaml`, `Chernobog.RubedoPDF.installer.yaml`, `Chernobog.RubedoPDF.locale.en-US.yaml`) into `manifests/c/Chernobog/RubedoPDF/0.2.3/` in your `chernobog/winget-pkgs` fork.
   - Open a PR against `microsoft/winget-pkgs` (Microsoft's CI runs `winget validate` and sandbox tests automatically).
3. **Add `WINGET_TOKEN` to GitHub Secrets**:
   - Create a GitHub **Classic** Personal Access Token with the **`public_repo`** scope (fine-grained tokens are not supported by `winget-releaser` / `komac`).
   - Save it under **Settings → Secrets and variables → Actions → New repository secret** as `WINGET_TOKEN`.

---

## Manual Re-run / Manifest Regeneration

- To manually trigger a WinGet PR for an existing tag: **Actions → Publish Winget Package → Run workflow** (enter e.g. `v0.2.3`).
- To regenerate the local manifests in `packaging/winget/` for a release:
  ```bash
  bash packaging/winget/generate-manifests.sh 0.2.3
  ```
