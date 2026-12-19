#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 1 ]; then
    echo "Usage: $0 <version> [sha256]" >&2
    echo "Example: $0 0.2.2" >&2
    exit 1
fi

VER="${1#v}"
SHA="${2:-}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

if [ -z "$SHA" ]; then
    SUMS_URL="https://github.com/chernobog/RubedoPDF/releases/download/v${VER}/SHA256SUMS.txt"
    SHA="$(curl -fsSL "$SUMS_URL" | awk -v f="rubedopdf-${VER}-windows-x86_64-setup.exe" '$2 == f { print toupper($1) }')"
fi

if [ -z "$SHA" ]; then
    echo "Could not resolve SHA256 for rubedopdf-${VER}-windows-x86_64-setup.exe" >&2
    exit 1
fi

sed -i "s/^PackageVersion: .*/PackageVersion: ${VER}/" \
    "$SCRIPT_DIR/Chernobog.RubedoPDF.yaml" \
    "$SCRIPT_DIR/Chernobog.RubedoPDF.installer.yaml" \
    "$SCRIPT_DIR/Chernobog.RubedoPDF.locale.en-US.yaml"

sed -i "s|InstallerUrl: .*|InstallerUrl: https://github.com/chernobog/RubedoPDF/releases/download/v${VER}/rubedopdf-${VER}-windows-x86_64-setup.exe|" \
    "$SCRIPT_DIR/Chernobog.RubedoPDF.installer.yaml"
sed -i "s/InstallerSha256: .*/InstallerSha256: ${SHA}/" \
    "$SCRIPT_DIR/Chernobog.RubedoPDF.installer.yaml"

echo "Updated Winget manifests to v${VER} (SHA256=${SHA})"
