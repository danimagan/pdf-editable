# 📄 PDF Editable

[![Pruebas](https://img.shields.io/github/actions/workflow/status/danimagan/pdf-editable/pruebas.yml?label=pruebas)](https://github.com/danimagan/pdf-editable/actions/workflows/pruebas.yml)
[![Licencia MIT](https://img.shields.io/badge/licencia-MIT-green)](LICENSE)
![Windows 10 y 11](https://img.shields.io/badge/Windows-10%20%7C%2011%20(64%20bits)-0078D4)

Aplicación para Windows que convertirá tus PDF en otros cuyo texto podrás **cambiar con un clic** desde [Google Chrome](https://www.google.com/chrome/). También serán compatibles con [Adobe Acrobat Reader](https://www.adobe.com/es/acrobat/pdf-reader.html), el lector gratuito.

> ⚠️ **En desarrollo**
>
> Todavía **no hay nada que descargar ni una aplicación con ventana**. Desde la terminal ya se convierten los PDF digitales; los escaneados, aún no: salen igual que estaban, sin texto editable.

## ✨ Qué hará

| | |
|---|---|
| **Entrada** | Uno o varios PDF, o una carpeta entera; digitales o escaneados |
| **Idiomas de los documentos** | Español y catalán |
| **Resultado** | `recibo.pdf` → `recibo-editable.pdf`, en la misma carpeta. El original no se modifica |
| **Edición** | Cada línea de texto será un campo de formulario, que crece hasta el texto vecino o el borde de su recuadro. El texto justificado conserva su espaciado |
| **Letra al editar** | La misma, si la fuente está en el equipo. Si no, las letras que trae el PDF y, solo para las que falten, las de una parecida. Si trae muy pocas o la licencia de la fuente no permite editar, una parecida entera |

## 🚦 Estado

| Fase | Estado |
|---|---|
| Pruebas de riesgo | ✅ Hecha |
| Base: repositorio, pruebas y control de privacidad | ✅ Hecha |
| PDF digitales | ⏳ En curso |
| Tipografía | ⏳ En curso |
| PDF escaneados | ⚪ Pendiente |
| Aplicación con ventana | ⏳ En curso |
| Seguridad | ⚪ Pendiente |
| Publicación de la versión 1.0.0 | ⚪ Pendiente |

## 📏 Límites que conviene saber

- **El párrafo no se recoloca:** si alargas una línea, el texto no pasa a la siguiente.
- **Columnas alineadas a la derecha:** los importes y otros textos así crecen hacia la izquierda.
- **Símbolos:** los que no se podrían volver a escribir se quedan fijos; el resto de la línea sí se edita.
- **Enlaces (web, correo, teléfono):** se editan o se borran como cualquier otro texto, pero en el editable ya no abren nada. Al editarlos desaparece el subrayado.
- **Escaneados:** la letra será muy parecida a la original, no idéntica.
- **PDF firmados digitalmente:** la copia editable pierde la firma y no vale como documento firmado. El original la conserva.

## 🛠️ Desarrollo

En Windows, desde [Git Bash](https://github.com/git-for-windows/git), con [Rust](https://github.com/rust-lang/rust) 1.100.1 y [Python 3](https://github.com/python/cpython) (para el control de privacidad):

```bash
git clone https://github.com/danimagan/pdf-editable && cd pdf-editable
git config core.hooksPath herramientas/git-hooks   # control de privacidad en cada commit y push
herramientas/recursos.sh win-x64                   # descarga PDFium y comprueba su SHA-256
cargo test --workspace
```

## ▶️ Convertir desde la terminal

Una carpeta entera, con una copia de los documentos de prueba:

```bash
cp -r tests/corpus ../prueba
cargo run --release -p pdf-editable -- --pdfium recursos/win-x64 ../prueba
```

Parte de lo que responde:

```text
contrato-es.pdf: convertido, 2 páginas, 53 campos, fidelidad 100.0 %
contrato-escaneado-es.pdf: convertido, 2 páginas, 0 campos, fidelidad 100.0 %
largo-31-paginas-es.pdf: el PDF supera el límite de páginas
nomina-es.pdf: convertido, 1 página, 51 campos, fidelidad 99.9 %
nomina-protegida-es.pdf: el PDF está protegido con contraseña
```

| Opción | Para qué |
|---|---|
| `--si-existe <qué>` | Si el editable ya existe: `dejar` (por defecto), `sustituir` o `numerar` |
| `--clave` | Pide la contraseña de los PDF protegidos |
| `--quitar-clave` | El editable de esos PDF sale sin contraseña |
| `--max-paginas <n>` | Páginas como mucho: 30 por defecto; 0 = sin límite |
| `--conservar-enlaces` | Los enlaces siguen abriéndose, pero su texto no se edita |
| `--analizar` | No convierte: cuenta las páginas y dice si son digitales o escaneadas |

Con `--help` salen todas.

- **Fidelidad:** cada conversión se compara con el original, dibujando los dos con [PDFium](https://pdfium.googlesource.com/pdfium/). El porcentaje es el de la página que peor sale. Si un campo no se ve igual, ese texto se deja como estaba, sin editar. Si quedan letras sin poder editarse, la respuesta dice cuántas.
- **Contraseña:** si el PDF la pide para abrirse, el editable conserva la misma, salvo con `--quitar-clave`.
- **Seguridad:** el editable sale sin JavaScript, adjuntos ni acciones automáticas.

## 🧩 Bibliotecas

| Biblioteca | Para qué |
|---|---|
| [PDFium](https://pdfium.googlesource.com/pdfium/) | Leer el texto y dibujar las páginas. `recursos.sh` baja las compilaciones de [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) |
| [pdfium-render](https://github.com/ajrcarey/pdfium-render) | Usar [PDFium](https://pdfium.googlesource.com/pdfium/) desde [Rust](https://github.com/rust-lang/rust) |
| [lopdf](https://github.com/J-F-Liu/lopdf) | Escribir el PDF nuevo |
| [skrifa](https://github.com/googlefonts/fontations) | Leer las fuentes |
| [write-fonts](https://github.com/googlefonts/fontations) y [kurbo](https://github.com/linebender/kurbo) | Completar las fuentes que el PDF trae recortadas |
| [image](https://github.com/image-rs/image) | Comparar el dibujo del original y el del editable |
| [getrandom](https://github.com/rust-random/getrandom) | Generar las claves de cifrado |
| [Slint](https://github.com/slint-ui/slint) | La ventana, en desarrollo |
| [rfd](https://github.com/PolyMeilex/rfd) | Elegir el archivo que se abre, en la ventana |
| [Fluent System Icons](https://github.com/microsoft/fluentui-system-icons) | Los iconos de la ventana |

## 🔒 Documentos de prueba y privacidad

Todos los PDF de [`tests/corpus`](tests/corpus) son **inventados**: ningún dato es de una persona o empresa real.

[`control_privacidad.py`](herramientas/control_privacidad.py) rechaza cualquier otro PDF, los archivos binarios y lo que parezca un dato personal (DNI, IBAN, teléfono, correo, rutas de usuario) o una clave. Se ejecuta en cada commit, en cada push y en GitHub.

> ℹ️ **Nota**
>
> El control de cada commit solo admite el correo anónimo del autor del proyecto. Si colaboras desde un fork, no actives los hooks y usa tu dirección `@users.noreply.github.com`: GitHub hará la revisión.

## 📜 Licencia

[MIT](LICENSE) © 2026 danimagan
