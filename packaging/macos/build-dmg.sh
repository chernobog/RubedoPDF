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

if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1 && [[ -f packaging/assets/rubedopdf-512.png ]]; then
    ICONSET_DIR="${STAGE_DIR}/RubedoPDF.iconset"
    mkdir -p "${ICONSET_DIR}"
    sips -z 16 16     packaging/assets/rubedopdf-512.png --out "${ICONSET_DIR}/icon_16x16.png" >/dev/null
    sips -z 32 32     packaging/assets/rubedopdf-512.png --out "${ICONSET_DIR}/icon_16x16@2x.png" >/dev/null
    sips -z 32 32     packaging/assets/rubedopdf-512.png --out "${ICONSET_DIR}/icon_32x32.png" >/dev/null
    sips -z 64 64     packaging/assets/rubedopdf-512.png --out "${ICONSET_DIR}/icon_32x32@2x.png" >/dev/null
    sips -z 128 128   packaging/assets/rubedopdf-512.png --out "${ICONSET_DIR}/icon_128x128.png" >/dev/null
    sips -z 256 256   packaging/assets/rubedopdf-512.png --out "${ICONSET_DIR}/icon_128x128@2x.png" >/dev/null
    sips -z 256 256   packaging/assets/rubedopdf-512.png --out "${ICONSET_DIR}/icon_256x256.png" >/dev/null
    cp packaging/assets/rubedopdf-512.png "${ICONSET_DIR}/icon_256x256@2x.png"
    cp packaging/assets/rubedopdf-512.png "${ICONSET_DIR}/icon_512x512.png"
    iconutil -c icns "${ICONSET_DIR}" -o "${APP_DIR}/Contents/Resources/RubedoPDF.icns"
    rm -rf "${ICONSET_DIR}"
fi

ln -s /Applications "${STAGE_DIR}/Applications"

DMG_OUT="dist/rubedopdf-${VERSION}-macos-${ARCH}.dmg"
rm -f "${DMG_OUT}"
hdiutil create -volname "rubedopdf ${VERSION}" -srcfolder "${STAGE_DIR}" -ov -format UDZO "${DMG_OUT}"
echo "Built ${DMG_OUT}"
