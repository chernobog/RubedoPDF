# RubedoPDF APT Repository Setup & Usage

This directory contains the scripts to build and publish a signed Debian/Ubuntu APT repository for RubedoPDF on GitHub Pages via `.github/workflows/apt-repo.yml`.

---

## One-Time Maintainer Setup (GitHub)

### Step 1: Generate an isolated, passphrase-free GPG signing key

CI signs `Release` / `InRelease` non-interactively, so the key **must** be passphrase-free (`%no-protection`). Using a temporary `GNUPGHOME` keeps your personal `~/.gnupg` keyring clean.

```bash
export TMP_GNUPG="$(mktemp -d)"
chmod 700 "$TMP_GNUPG"

cat > "$TMP_GNUPG/keygen.batch" <<'EOF'
%echo Generating RubedoPDF APT signing key...
Key-Type: RSA
Key-Length: 4096
Name-Real: RubedoPDF APT Archive
Name-Email: 1727745+chernobog@users.noreply.github.com
Expire-Date: 0
%no-protection
%commit
EOF

GNUPGHOME="$TMP_GNUPG" gpg --batch --gen-key "$TMP_GNUPG/keygen.batch"
GNUPGHOME="$TMP_GNUPG" gpg --armor --export-secret-keys
```

Copy the entire output from `-----BEGIN PGP PRIVATE KEY BLOCK-----` through `-----END PGP PRIVATE KEY BLOCK-----`.

### Step 2: Add `APT_GPG_PRIVATE_KEY` to GitHub Secrets

1. Open your repository on GitHub: **Settings → Secrets and variables → Actions**.
2. Click **New repository secret**.
3. Name: `APT_GPG_PRIVATE_KEY`
4. Value: Paste the full armored private key block from Step 1, then click **Add secret**.
5. Remove the temporary GPG directory from your machine:
   ```bash
   rm -r "$TMP_GNUPG"
   ```

### Step 3: Enable GitHub Pages & Custom Domain

1. Open **Settings → Pages** in your GitHub repository.
2. Under **Build and deployment → Source**, select **GitHub Actions**.
3. Under **Custom domain**, enter `rubedo.akhensetukh.com` and click **Save** (Cloudflare DNS already has `rubedo` → `chernobog.github.io` with proxy off).
4. Once the DNS check passes, check **Enforce HTTPS**.

### Step 4: Publish the APT repository

Every `v*` tag release now automatically publishes the APT repository via `.github/workflows/release.yml`. To manually re-publish an existing release (for example `v0.2.4`):

1. Open **Actions → Publish APT Repository** in GitHub.
2. Click **Run workflow**.
3. Enter the release tag (e.g. `v0.2.4`) and click **Run workflow**.

Once the workflow succeeds, the repository and public keyring will be live at `https://rubedo.akhensetukh.com/`.

---

## User Installation (Debian / Ubuntu / Pop!_OS)

```bash
curl -fsSL https://rubedo.akhensetukh.com/rubedopdf-archive-keyring.gpg | sudo tee /usr/share/keyrings/rubedopdf.gpg > /dev/null
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/rubedopdf.gpg] https://rubedo.akhensetukh.com stable main" | sudo tee /etc/apt/sources.list.d/rubedopdf.list
sudo apt update
sudo apt install rubedopdf
```

## Uninstall

```bash
sudo apt remove rubedopdf
sudo rm -f /etc/apt/sources.list.d/rubedopdf.list /usr/share/keyrings/rubedopdf.gpg
sudo apt update
```
