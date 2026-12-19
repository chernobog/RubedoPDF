# Winget Packaging (`Chernobog.RubedoPDF`)

## Updating for a New Release

Once GitHub Actions finishes publishing `vX.Y.Z` (including `SHA256SUMS.txt`):

```bash
bash packaging/winget/generate-manifests.sh X.Y.Z
```

## Submitting to `microsoft/winget-pkgs`

On Windows:

```powershell
winget validate --manifest packaging\winget\
wingetcreate submit --token <YOUR_GITHUB_PAT> packaging\winget\
```
