#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "${ROOT_DIR}"

VERSION="${1:-$(grep -m1 '^version = ' Cargo.toml | sed -E 's/version = "(.*)"/\1/')}"
ARCH="$(uname -m)"
BIN_PATH="target/release/rubedopdf"
PDFIUM_PATH="libpdfium.dylib"

if [[ ! -f "${BIN_PATH}" || ! -f "${PDFIUM_PATH}" ]]; then
    echo "Error: ${BIN_PATH} and ${PDFIUM_PATH} must exist. Run 'cargo build --release' first." >&2
    exit 1
fi

mkdir -p dist
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "${STAGE_DIR}"' EXIT

APP_DIR="${STAGE_DIR}/RubedoPDF.app"
mkdir -p "${APP_DIR}/Contents/MacOS" "${APP_DIR}/Contents/Resources"

install -m 755 "${BIN_PATH}" "${APP_DIR}/Contents/MacOS/rubedopdf"
install -m 644 "${PDFIUM_PATH}" "${APP_DIR}/Contents/MacOS/libpdfium.dylib"
sed "s/@VERSION@/${VERSION}/g" packaging/macos/Info.plist > "${APP_DIR}/Contents/Info.plist"
install -m 644 LICENSE "${APP_DIR}/Contents/Resources/LICENSE"
install -m 644 THIRD_PARTY_LICENSES.md "${APP_DIR}/Contents/Resources/THIRD_PARTY_LICENSES.md"

ln -s /Applications "${STAGE_DIR}/Applications"

DMG_OUT="dist/rubedopdf-${VERSION}-macos-${ARCH}.dmg"
rm -f "${DMG_OUT}"
hdiutil create -volname "rubedopdf ${VERSION}" -srcfolder "${STAGE_DIR}" -ov -format UDZO "${DMG_OUT}"
echo "Built ${DMG_OUT}"
