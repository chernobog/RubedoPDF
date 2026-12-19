#!/usr/bin/env bash
set -euo pipefail

rm -rf "${HOME}/.local/lib/rubedopdf"
rm -f "${HOME}/.local/bin/rubedopdf"
rm -f "${HOME}/.local/share/applications/rubedopdf.desktop"
rm -f "${HOME}/.local/share/icons/hicolor/scalable/apps/rubedopdf.svg"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${HOME}/.local/share/applications" || true
fi

echo "Uninstalled rubedopdf."
