#!/usr/bin/env bash
# Descarga de su fuente oficial lo que la app lleva dentro y comprueba la SHA-256 de cada archivo. Nada de esto
# entra en el repositorio (ver .gitignore). De momento, solo PDFium.
#
#   herramientas/recursos.sh [linux-x64|win-x64]   (por defecto: linux-x64)
set -euo pipefail

PLATAFORMA="${1:-linux-x64}"
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
DESTINO="$RAIZ/recursos/$PLATAFORMA"
CACHE="$RAIZ/recursos/.descargas"

PDFIUM_VERSION="chromium%2F8206"   # bblanchon/pdfium-binaries, sin V8 ni XFA; atestación verificada (10/12/2026)

declare -A SUMA=(
  [linux-x64]=d9a0530e58ba813240eb699ad47c1c699e4dd6f967941b4a76ca1e9e61f38d89
  [win-x64]=6b24b1d1247e2471ef90042546ec8500bffc3d6948b03c367bc148e87dd45489
)
case "$PLATAFORMA" in
  linux-x64) DENTRO=lib/libpdfium.so ;;
  win-x64)   DENTRO=bin/pdfium.dll ;;
  *) echo "Plataforma desconocida: $PLATAFORMA" >&2; exit 2 ;;
esac
mkdir -p "$DESTINO" "$CACHE"
f="$CACHE/pdfium-$PLATAFORMA.tgz"
bien() { [ -f "$f" ] && echo "${SUMA[$PLATAFORMA]}  $f" | sha256sum -c --status -; }
if ! bien; then
  curl -sfL --retry 3 -o "$f" "https://github.com/bblanchon/pdfium-binaries/releases/download/$PDFIUM_VERSION/pdfium-$PLATAFORMA.tgz"
  bien || { echo "❌ La suma SHA-256 de PDFium no coincide: se borra" >&2; rm -f "$f"; exit 1; }
fi
tar xzf "$f" -C "$DESTINO" --strip-components=1 "$DENTRO"
tar xzf "$f" -C "$DESTINO" LICENSE licenses   # para herramientas/licencias.py
echo "✅ recursos/$PLATAFORMA listo"
