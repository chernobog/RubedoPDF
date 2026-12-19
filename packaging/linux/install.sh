#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LIB_DIR="${HOME}/.local/lib/rubedopdf"
BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"
ICON_DIR="${HOME}/.local/share/icons/hicolor/scalable/apps"

if [[ ! -f "${SCRIPT_DIR}/rubedopdf" || ! -f "${SCRIPT_DIR}/libpdfium.so" ]]; then
    echo "Error: rubedopdf and libpdfium.so must be in the same directory as install.sh" >&2
    exit 1
fi

mkdir -p "${LIB_DIR}" "${BIN_DIR}" "${APP_DIR}" "${ICON_DIR}"
install -m 755 "${SCRIPT_DIR}/rubedopdf" "${LIB_DIR}/rubedopdf"
install -m 644 "${SCRIPT_DIR}/libpdfium.so" "${LIB_DIR}/libpdfium.so"
ln -sf "${LIB_DIR}/rubedopdf" "${BIN_DIR}/rubedopdf"

install -m 644 "${SCRIPT_DIR}/rubedopdf.desktop" "${APP_DIR}/rubedopdf.desktop"
install -m 644 "${SCRIPT_DIR}/rubedopdf.svg" "${ICON_DIR}/rubedopdf.svg"
if [[ -f "${SCRIPT_DIR}/rubedopdf-256.png" ]]; then
    mkdir -p "${HOME}/.local/share/icons/hicolor/256x256/apps"
    install -m 644 "${SCRIPT_DIR}/rubedopdf-256.png" "${HOME}/.local/share/icons/hicolor/256x256/apps/rubedopdf.png"
fi

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APP_DIR}" || true
fi

echo "Installed rubedopdf to ${BIN_DIR}/rubedopdf"
if [[ ":${PATH}:" != *":${BIN_DIR}:"* ]]; then
    echo "Note: ${BIN_DIR} is not in your PATH. Add 'export PATH=\"\${HOME}/.local/bin:\${PATH}\"' to launch from terminal."
fi
