#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
APP_ID="find-text-in-files-rust"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
EXEC_PATH="${1:-$SCRIPT_DIR/target/release/FindTextInFilesRust}"

if [[ ! -x "$EXEC_PATH" ]]; then
    echo "Erro: executável não encontrado ou sem permissão de execução: $EXEC_PATH" >&2
    exit 1
fi

PNG_DEST="$DATA_HOME/icons/hicolor/256x256/apps/$APP_ID.png"
SVG_DEST="$DATA_HOME/icons/hicolor/scalable/apps/$APP_ID.svg"
DESKTOP_DEST="$DATA_HOME/applications/$APP_ID.desktop"

mkdir -p "$(dirname "$PNG_DEST")" "$(dirname "$SVG_DEST")" "$(dirname "$DESKTOP_DEST")"

install -m 644 "$SCRIPT_DIR/assets/icon.png" "$PNG_DEST"
install -m 644 "$SCRIPT_DIR/assets/icon.svg" "$SVG_DEST"

ESCAPED_EXEC="${EXEC_PATH//\\/\\\\}"
ESCAPED_EXEC="${ESCAPED_EXEC//\"/\\\"}"
ESCAPED_EXEC="${ESCAPED_EXEC//\$/\\\$}"
ESCAPED_EXEC="${ESCAPED_EXEC//\`/\\\`}"
ESCAPED_EXEC="${ESCAPED_EXEC//%/%%}"

cat > "$DESKTOP_DEST" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=Find Text In Files
Comment=Find Text In Files - Rust Edition
Exec="$ESCAPED_EXEC"
Icon=$PNG_DEST
Terminal=false
Categories=Utility;Development;
StartupNotify=true
StartupWMClass=$APP_ID
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$DATA_HOME/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$DATA_HOME/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 >/dev/null 2>&1 || true
fi

echo "Ícone e lançador instalados:"
echo "  PNG:     $PNG_DEST"
echo "  SVG:     $SVG_DEST"
echo "  Desktop: $DESKTOP_DEST"
