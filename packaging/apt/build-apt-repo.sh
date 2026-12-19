#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 2 ]; then
    echo "Usage: $0 <deb-file> <output-dir>" >&2
    exit 1
fi

DEB_FILE="$1"
OUT_DIR="$2"

if [ ! -f "$DEB_FILE" ]; then
    echo "Missing .deb file: $DEB_FILE" >&2
    exit 1
fi

POOL_DIR="$OUT_DIR/pool/main/r/rubedopdf"
BIN_DIR="$OUT_DIR/dists/stable/main/binary-amd64"
mkdir -p "$POOL_DIR" "$BIN_DIR"

cp "$DEB_FILE" "$POOL_DIR/"

(
    cd "$OUT_DIR"
    dpkg-scanpackages --multiversion pool/ > dists/stable/main/binary-amd64/Packages
    gzip -k -f dists/stable/main/binary-amd64/Packages
    apt-ftparchive \
        -o APT::FTPArchive::Release::Origin="RubedoPDF" \
        -o APT::FTPArchive::Release::Label="RubedoPDF" \
        -o APT::FTPArchive::Release::Suite="stable" \
        -o APT::FTPArchive::Release::Codename="stable" \
        -o APT::FTPArchive::Release::Architectures="amd64" \
        -o APT::FTPArchive::Release::Components="main" \
        release dists/stable > dists/stable/Release
)

if [ -n "${APT_GPG_PRIVATE_KEY:-}" ]; then
    TMP_GPG="$(mktemp -d)"
    chmod 700 "$TMP_GPG"
    trap 'chmod -R u+rwX "$TMP_GPG"' EXIT
    export GNUPGHOME="$TMP_GPG"
    printf '%s\n' "$APT_GPG_PRIVATE_KEY" | gpg --batch --import
    KEY_ID="$(gpg --list-secret-keys --with-colons | awk -F: '/^sec:/ { print $5; exit }')"
    gpg --batch --yes --armor --detach-sign -u "$KEY_ID" -o "$OUT_DIR/dists/stable/Release.gpg" "$OUT_DIR/dists/stable/Release"
    gpg --batch --yes --clearsign -u "$KEY_ID" -o "$OUT_DIR/dists/stable/InRelease" "$OUT_DIR/dists/stable/Release"
    gpg --export "$KEY_ID" > "$OUT_DIR/rubedopdf-archive-keyring.gpg"
    echo "Signed APT repository with GPG key $KEY_ID"
else
    echo "APT_GPG_PRIVATE_KEY not set; generated unsigned APT repository in $OUT_DIR"
fi
