#!/usr/bin/env bash
# Descarga de su fuente oficial lo que la app lleva dentro y comprueba la SHA-256 de cada archivo. Nada de esto
# entra en el repositorio (ver .gitignore): PDFium y los modelos de PaddleOCR, con los que se lee lo escaneado.
#
#   herramientas/recursos.sh [linux-x64|win-x64]   (por defecto: linux-x64)
set -euo pipefail

PLATAFORMA="${1:-linux-x64}"
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
DESTINO="$RAIZ/recursos/$PLATAFORMA"
CACHE="$RAIZ/recursos/.descargas"

PDFIUM_VERSION="chromium%2F8218"   # bblanchon/pdfium-binaries, sin V8 ni XFA; atestación verificada (21/12/2026)

declare -A SUMA=(
  [linux-x64]=56a043d7a70a28d990a6dad6a72c84f7587d41c5ed763c830da58e06e3fcbc3b
  [win-x64]=b2618ee0062c49b784d42457f8ec9a7fa600f2068f3a3da29abed81966eae6ec
)
# Modelos de PaddleOCR, de los repositorios oficiales de PaddlePaddle en Hugging Face, cada uno en un commit fijo
HF=https://huggingface.co/PaddlePaddle
DETECTAR="$HF/PP-OCRv5_mobile_det_onnx/resolve/e6f4fa85f00e168c862bc462aebca69eef9b3d3d"
LEER="$HF/latin_PP-OCRv5_mobile_rec_onnx/resolve/89d3a50e2c27e2e7cceeab0e944c25c807d5db4f"

case "$PLATAFORMA" in
  linux-x64) DENTRO=lib/libpdfium.so ;;
  win-x64)   DENTRO=bin/pdfium.dll ;;
  *) echo "Plataforma desconocida: $PLATAFORMA" >&2; exit 2 ;;
esac
mkdir -p "$DESTINO" "$CACHE"

# bajar <archivo> <suma> <dirección>: lo deja en la caché, si no estaba ya
bajar() {
  local f="$CACHE/$1"
  bien() { [ -f "$f" ] && echo "$2  $f" | sha256sum -c --status -; }
  bien "$@" && return
  curl -sfL --retry 3 -o "$f" "$3"
  bien "$@" || { echo "❌ La suma SHA-256 de $1 no coincide: se borra" >&2; rm -f "$f"; exit 1; }
}

f="$CACHE/pdfium-$PLATAFORMA.tgz"
bajar "pdfium-$PLATAFORMA.tgz" "${SUMA[$PLATAFORMA]}" "https://github.com/bblanchon/pdfium-binaries/releases/download/$PDFIUM_VERSION/pdfium-$PLATAFORMA.tgz"
tar xzf "$f" -C "$DESTINO" --strip-components=1 "$DENTRO"
tar xzf "$f" -C "$DESTINO" LICENSE licenses   # para herramientas/licencias.py

bajar detectar.onnx a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d "$DETECTAR/inference.onnx"
bajar leer.onnx 7888113072263cb471b93f66dd5e2ad70548dc526fa1ace760d0d973dd121498 "$LEER/inference.onnx"
bajar leer.yml 0bbe984570f597af3638e50bdf2e8276f3ab26a61966096538b3b0d1849f5c84 "$LEER/inference.yml"
bajar PaddleOCR-LICENSE 3840c5c0c61c294264d2dd77b8777be6ddd90121ef4e0e64abcd22edea581d6e https://raw.githubusercontent.com/PaddlePaddle/PaddleOCR/v3.3.2/LICENSE
mkdir -p "$DESTINO/ocr"
cp "$CACHE/detectar.onnx" "$CACHE/leer.onnx" "$CACHE/leer.yml" "$DESTINO/ocr/"
cp "$CACHE/PaddleOCR-LICENSE" "$DESTINO/PaddleOCR-LICENSE"   # para herramientas/licencias.py

echo "✅ recursos/$PLATAFORMA listo"
