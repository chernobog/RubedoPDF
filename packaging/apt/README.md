# RubedoPDF APT Repository

## One-Time Setup on GitHub

1. In **Settings → Pages**, set **Source** to **GitHub Actions**.
2. Generate a dedicated signing key (`gpg --full-generate-key`), export the armored private key (`gpg --armor --export-secret-keys <KEY_ID>`), and add it as repository secret `APT_GPG_PRIVATE_KEY`.
3. Run the **Publish APT Repository** workflow (or publish a new release) to deploy to GitHub Pages.

## User Installation

```bash
curl -fsSL https://chernobog.github.io/RubedoPDF/rubedopdf-archive-keyring.gpg | sudo tee /usr/share/keyrings/rubedopdf.gpg >/dev/null
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/rubedopdf.gpg] https://chernobog.github.io/RubedoPDF stable main" | sudo tee /etc/apt/sources.list.d/rubedopdf.list
sudo apt update && sudo apt install rubedopdf
```
