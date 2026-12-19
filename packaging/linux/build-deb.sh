#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "${ROOT_DIR}"

VERSION="${1:-$(grep -m1 '^version = ' Cargo.toml | sed -E 's/version = "(.*)"/\1/')}"
ARCH="$(dpkg --print-architecture)"
BIN_PATH="target/release/rubedopdf"
PDFIUM_PATH="libpdfium.so"

if [[ ! -f "${BIN_PATH}" || ! -f "${PDFIUM_PATH}" ]]; then
    echo "Error: ${BIN_PATH} and ${PDFIUM_PATH} must exist. Run 'cargo build --release' first." >&2
    exit 1
fi

mkdir -p dist

# 1. Build .deb package
DEB_ROOT="$(mktemp -d)"
chmod 755 "${DEB_ROOT}"
trap 'rm -rf "${DEB_ROOT}"' EXIT

install -d -m 755 "${DEB_ROOT}/DEBIAN"
install -d -m 755 "${DEB_ROOT}/usr/lib/rubedopdf"
install -d -m 755 "${DEB_ROOT}/usr/bin"
install -d -m 755 "${DEB_ROOT}/usr/share/applications"
install -d -m 755 "${DEB_ROOT}/usr/share/icons/hicolor/scalable/apps"
install -d -m 755 "${DEB_ROOT}/usr/share/icons/hicolor/48x48/apps"
install -d -m 755 "${DEB_ROOT}/usr/share/icons/hicolor/128x128/apps"
install -d -m 755 "${DEB_ROOT}/usr/share/icons/hicolor/256x256/apps"
install -d -m 755 "${DEB_ROOT}/usr/share/doc/rubedopdf"

install -m 755 "${BIN_PATH}" "${DEB_ROOT}/usr/lib/rubedopdf/rubedopdf"
install -m 644 "${PDFIUM_PATH}" "${DEB_ROOT}/usr/lib/rubedopdf/libpdfium.so"
ln -s /usr/lib/rubedopdf/rubedopdf "${DEB_ROOT}/usr/bin/rubedopdf"

install -m 644 packaging/linux/rubedopdf.desktop "${DEB_ROOT}/usr/share/applications/rubedopdf.desktop"
install -m 644 packaging/assets/rubedopdf.svg "${DEB_ROOT}/usr/share/icons/hicolor/scalable/apps/rubedopdf.svg"
install -m 644 packaging/assets/rubedopdf-48.png "${DEB_ROOT}/usr/share/icons/hicolor/48x48/apps/rubedopdf.png"
install -m 644 packaging/assets/rubedopdf-128.png "${DEB_ROOT}/usr/share/icons/hicolor/128x128/apps/rubedopdf.png"
install -m 644 packaging/assets/rubedopdf-256.png "${DEB_ROOT}/usr/share/icons/hicolor/256x256/apps/rubedopdf.png"
install -m 644 LICENSE "${DEB_ROOT}/usr/share/doc/rubedopdf/LICENSE"
install -m 644 THIRD_PARTY_LICENSES.md "${DEB_ROOT}/usr/share/doc/rubedopdf/THIRD_PARTY_LICENSES.md"

cat > "${DEB_ROOT}/DEBIAN/control" <<EOF
Package: rubedopdf
Version: ${VERSION}
Section: text
Priority: optional
Architecture: ${ARCH}
Maintainer: Chernobog
Description: Fast, lightweight PDF reader inspired by SumatraPDF and qpdfview
 Pure-Rust PDF viewer using PDFium with SumatraPDF view modes (Single, Facing,
 Book View), Invert Lightness dark reading mode, tabs, and SQLite session memory.
EOF

cat > "${DEB_ROOT}/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t /usr/share/icons/hicolor || true
fi
EOF
chmod 755 "${DEB_ROOT}/DEBIAN/postinst"

cat > "${DEB_ROOT}/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t /usr/share/icons/hicolor || true
fi
EOF
chmod 755 "${DEB_ROOT}/DEBIAN/postrm"

DEB_OUT="dist/rubedopdf_${VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "${DEB_ROOT}" "${DEB_OUT}"
echo "Built ${DEB_OUT}"

# 2. Build portable .tar.gz with user-local install.sh
TAR_STAGE="$(mktemp -d)"
PKG_DIR="${TAR_STAGE}/rubedopdf-${VERSION}-linux-${ARCH}"
mkdir -p "${PKG_DIR}"
install -m 755 "${BIN_PATH}" "${PKG_DIR}/rubedopdf"
install -m 644 "${PDFIUM_PATH}" "${PKG_DIR}/libpdfium.so"
install -m 755 packaging/linux/install.sh "${PKG_DIR}/install.sh"
install -m 755 packaging/linux/uninstall.sh "${PKG_DIR}/uninstall.sh"
install -m 644 packaging/linux/rubedopdf.desktop "${PKG_DIR}/rubedopdf.desktop"
install -m 644 packaging/assets/rubedopdf.svg "${PKG_DIR}/rubedopdf.svg"
install -m 644 packaging/assets/rubedopdf-256.png "${PKG_DIR}/rubedopdf-256.png"
install -m 644 LICENSE "${PKG_DIR}/LICENSE"
install -m 644 THIRD_PARTY_LICENSES.md "${PKG_DIR}/THIRD_PARTY_LICENSES.md"

TAR_OUT="dist/rubedopdf-${VERSION}-linux-${ARCH}.tar.gz"
tar -czf "${TAR_OUT}" -C "${TAR_STAGE}" "rubedopdf-${VERSION}-linux-${ARCH}"
rm -rf "${TAR_STAGE}"
echo "Built ${TAR_OUT}"
