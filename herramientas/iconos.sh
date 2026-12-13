#!/usr/bin/env bash
# Descarga los iconos de la interfaz desde su repositorio oficial: Fluent System Icons
# (microsoft/fluentui-system-icons, MIT) → ui/iconos/
#
# Uso: herramientas/iconos.sh
set -euo pipefail
destino="$(cd "$(dirname "$0")/.." && pwd)/ui/iconos"
mkdir -p "$destino"

# nombre en la app | nombre en Fluent
iconos=(
    "abrir|folder_open"
    "guardar|save"
    "guardar_como|save_edit"
    "deshacer|arrow_undo"
    "rehacer|arrow_redo"
    "borrar|delete"
    "acercar|zoom_in"
    "alejar|zoom_out"
    "anterior|chevron_left"
    "siguiente|chevron_right"
    "desplegar|chevron_down"
    "subir|chevron_up"
    "a_la_izquierda|text_align_left"
    "al_centro|text_align_center"
    "a_la_derecha|text_align_right"
    "justificar|text_align_justify"
    "cuerpo|text_font_size"
    "negrita|text_bold"
    "cursiva|text_italic"
    "subrayado|text_underline"
    "color|text_color"
    "fondo|color_fill"
    "mayusculas|text_change_case"
    "separacion|arrow_autofit_width"
)

titulo() { local s="" w; for w in ${1//_/ }; do s+="${s:+ }${w^}"; done; printf '%s' "$s"; }

for fila in "${iconos[@]}"; do
    IFS='|' read -r nombre f <<<"$fila"
    carpeta="$(titulo "$f")"
    curl -sSfL -o "$destino/$nombre.svg" \
        "https://raw.githubusercontent.com/microsoft/fluentui-system-icons/main/assets/${carpeta// /%20}/SVG/ic_fluent_${f}_24_regular.svg"
    echo "$nombre"
done
