# Winget Packaging (`Chernobog.RubedoPDF`)

Every `v*` tag release automatically opens a PR to `microsoft/winget-pkgs` via `.github/workflows/winget-publish.yml` using only `git` and `gh` (no third-party actions, no Windows machine, and no manual bootstrap PR required).

---

## One-Time Setup

1. **Fork `microsoft/winget-pkgs`** into `chernobog/winget-pkgs` on GitHub.
2. **Add `WINGET_TOKEN` to GitHub Secrets**:
   - Create a GitHub **Classic** Personal Access Token with the **`public_repo`** scope.
   - Save it under **Settings → Secrets and variables → Actions → New repository secret** as `WINGET_TOKEN`.

---

## Publishing & Manual Re-runs

- To submit `v0.2.3` right away: open **Actions → Publish Winget Package → Run workflow**, enter `v0.2.3`, and run it.
- Every future `v*` tag release runs automatically via `.github/workflows/release.yml`.
- To regenerate the local manifests in `packaging/winget/` for a release:
  ```bash
  bash packaging/winget/generate-manifests.sh 0.2.3
  ```
