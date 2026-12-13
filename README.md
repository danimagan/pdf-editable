# 📄 PDF Editable

[![Pruebas](https://img.shields.io/github/actions/workflow/status/danimagan/pdf-editable/pruebas.yml?label=pruebas)](https://github.com/danimagan/pdf-editable/actions/workflows/pruebas.yml)
[![Licencia MIT](https://img.shields.io/badge/licencia-MIT-green)](LICENSE)
![Windows 10 y 11](https://img.shields.io/badge/Windows-10%20%7C%2011%20(64%20bits)-0078D4)

Aplicación para Windows que convertirá tus PDF en otros cuyo texto podrás **cambiar con un clic** desde [Adobe Acrobat Reader](https://www.adobe.com/es/acrobat/pdf-reader.html), el lector gratuito.

> ⚠️ **En desarrollo**
>
> Todavía **no convierte ningún PDF y no hay nada que descargar**. Hoy solo existe una orden de terminal que cuenta las páginas de un PDF y dice si son digitales o escaneadas.

## ✨ Qué hará

| | |
|---|---|
| **Entrada** | Uno o varios PDF, o una carpeta entera; digitales o escaneados |
| **Idiomas de los documentos** | Español y catalán |
| **Resultado** | `recibo.pdf` → `recibo-editable.pdf`, en la misma carpeta. El original no se modifica |
| **Edición** | Cada línea de texto será un campo de formulario, con la misma letra o la más parecida |

## 🚦 Estado

| Fase | Estado |
|---|---|
| Pruebas de riesgo | ✅ Hecha |
| Base: repositorio, pruebas y control de privacidad | ⏳ En curso |
| PDF digitales | ⚪ Pendiente |
| Tipografía | ⚪ Pendiente |
| PDF escaneados | ⚪ Pendiente |
| Aplicación con ventana | ⚪ Pendiente |
| Seguridad | ⚪ Pendiente |
| Publicación de la versión 1.0.0 | ⚪ Pendiente |

## 📏 Límites que conviene saber

- **El párrafo no se recoloca:** si alargas una línea, el texto no pasa a la siguiente.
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

Analizar un PDF o una carpeta:

```bash
cargo run -p pdf-editable -- --analizar --pdfium recursos/win-x64 tests/corpus
```

```text
contrato-es.pdf: 2 páginas (2 con texto, 0 escaneadas, 0 vacías)
contrato-escaneado-es.pdf: 2 páginas (0 con texto, 2 escaneadas, 0 vacías)
largo-31-paginas-es.pdf: el PDF supera el límite de páginas
```

El límite es de 30 páginas; se cambia con `--max-paginas <n>` (0 = sin límite). Con `--help` salen todas las opciones.

| Biblioteca | Para qué |
|---|---|
| [PDFium](https://pdfium.googlesource.com/pdfium/) | Leer los PDF. `recursos.sh` baja las compilaciones de [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) y comprueba su SHA-256 |
| [pdfium-render](https://github.com/ajrcarey/pdfium-render) | Usar [PDFium](https://pdfium.googlesource.com/pdfium/) desde [Rust](https://github.com/rust-lang/rust) |
| [lopdf](https://github.com/J-F-Liu/lopdf) e [image](https://github.com/image-rs/image) | De momento, solo crear los documentos de prueba |

## 🔒 Documentos de prueba y privacidad

Todos los PDF de [`tests/corpus`](tests/corpus) son **inventados**: ningún dato es de una persona o empresa real.

[`control_privacidad.py`](herramientas/control_privacidad.py) rechaza cualquier otro PDF, los archivos binarios y lo que parezca un dato personal (DNI, IBAN, teléfono, correo, rutas de usuario) o una clave. Se ejecuta en cada commit, en cada push y en GitHub.

> ℹ️ **Nota**
>
> El control de cada commit solo admite el correo anónimo del autor del proyecto. Si colaboras desde un fork, no actives los hooks y usa tu dirección `@users.noreply.github.com`: GitHub hará la revisión.

## 📜 Licencia

[MIT](LICENSE) © 2026 danimagan
