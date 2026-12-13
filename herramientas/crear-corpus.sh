#!/usr/bin/env bash
# Crea los documentos inventados de tests/corpus a partir de herramientas/corpus/*.html. Solo hace falta si cambian.
# Necesita Google Chrome (para imprimir a PDF), openssl y la biblioteca PDFium (herramientas/recursos.sh linux-x64).
set -euo pipefail
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"; cd "$RAIZ"
DESTINO="$RAIZ/tests/corpus"; TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
for h in herramientas/corpus/*.html; do
  google-chrome --headless --disable-gpu --no-pdf-header-footer --user-data-dir="$TMP/perfil" \
    --print-to-pdf="$DESTINO/$(basename "${h%.html}").pdf" "file://$RAIZ/$h" 2> /dev/null
done
# Certificado de usar y tirar para la firma de prueba: la clave se borra con la carpeta temporal
openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj "/CN=Certificado Inventado de Pruebas" \
  -keyout "$TMP/clave" -out "$TMP/certificado" 2> /dev/null
PDF_EDITABLE_PDFIUM="$RAIZ/recursos/linux-x64" cargo run --quiet --release -p nucleo --example corpus -- "$DESTINO" "$TMP"
# La lista de PDF permitidos: el control de privacidad rechaza cualquier otro
(cd "$DESTINO" && sha256sum -- *.pdf > SHA256SUMS)
ls -l "$DESTINO"
