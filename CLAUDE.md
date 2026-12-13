# 🧭 PDF Editable: instrucciones para Claude Code

App para Windows 10 y 11 (64 bits), en [Rust](https://github.com/rust-lang/rust), que convertirá PDF en español o catalán, digitales o escaneados, en PDF con el texto editable: cada línea, un campo de formulario. En desarrollo: la orden de terminal ya convierte los digitales; los escaneados, todavía no. El estado por fases está en `README.md`.

| Ruta | Qué es |
|---|---|
| `crates/nucleo` | Biblioteca que hace la conversión. Sin interfaz ni red |
| `crates/cli` | Ejecutable de terminal `pdf-editable` |
| `crates/app` | Ventana del editor de campos, con [Slint](https://github.com/slint-ui/slint). En desarrollo: aún no convierte |
| `ui` | Pantallas `.slint` de esa ventana, su estilo y sus iconos |
| `tests/corpus` | PDF inventados y su `SHA256SUMS`, los únicos que admite el control de privacidad |
| `herramientas` | Recursos, corpus, control de privacidad y hooks de git |

| Módulo de `crates/nucleo/src` | Qué hace |
|---|---|
| `lib.rs` | Lo público, los errores y los límites |
| `archivos.rs` | Qué archivos se convierten, nombre del resultado y escritura segura |
| `lector.rs` | Lectura y análisis con [PDFium](https://pdfium.googlesource.com/pdfium/) |
| `convertir.rs` | La conversión entera, la comparación con el original y el cifrado |
| `limpiar.rs` | Quita JavaScript, adjuntos, acciones peligrosas, XFA y la firma digital |
| `contenido.rs` | Órdenes de dibujo: dónde cae cada letra y cómo quitarla sin mover lo demás |
| `codigos.rs` | Fuentes del PDF: letras, anchos y caracteres |
| `estandar.rs` | Las 14 fuentes estándar, codificaciones y nombres de letras |
| `lineas.rs` | Agrupa las letras en líneas: cada una, un campo. Decide hacia qué lado crece |
| `tipografia.rs` | Busca la fuente con la que se escribe al editar: la misma o la de ancho más parecido |
| `completar.rs` | Completa la fuente recortada del PDF: sus propias letras y, las que falten, de la más parecida. También imita negrita y cursiva, y mete el subrayado dentro de las letras |
| `escribir.rs` | Crea los campos de formulario |
| `ajustar.rs` | Motor del editor de campos: moverlos, estirarlos, borrarlos y cambiar su aspecto en un PDF ya convertido |
| `aspecto.rs` | Texto, tipografía, tamaño, espaciado, alineación y colores de un campo: cómo se leen y cómo se vuelven a escribir |

## ⚙️ Órdenes

[WSL](https://github.com/microsoft/WSL) es solo el equipo de desarrollo: ahí las pruebas usan el [PDFium](https://pdfium.googlesource.com/pdfium/) de `herramientas/recursos.sh linux-x64`. En Windows ([Git Bash](https://github.com/git-for-windows/git)) y en la CI, el de `win-x64`.

```bash
herramientas/recursos.sh linux-x64        # PDFium, necesario para las pruebas
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo run --release -p pdf-editable -- --pdfium recursos/linux-x64 --fuentes /usr/share/fonts <copia de tests/corpus>
PDF_EDITABLE_PDFIUM=recursos/linux-x64 FUENTES=/usr/share/fonts cargo run --release -p nucleo --example medir -- <pdf>...
python3 -I herramientas/control_privacidad.py indice   # también: historial, probar
herramientas/crear-corpus.sh              # solo si cambia el corpus
```

- **Fuentes:** en WSL hay que indicarlas, porque solo se buscan en las carpetas de Windows; sin ellas salen 0 campos.
- **`medir`:** solo imprime números (campos, fidelidad, letras fijas y su motivo, tiempo), nunca texto ni nombres.
- **Convertir:** siempre sobre una copia del corpus en una carpeta temporal, porque los `-editable.pdf` se crean junto al original.
- **Errores esperados:** con el corpus entero, el PDF protegido y el de 31 páginas tienen que fallar.

## 📐 Reglas

- **Solo Windows:** ni versión, ni paquetes, ni CI para Linux.
- **Lector prioritario:** [Google Chrome](https://www.google.com/chrome/). Las pruebas automáticas usan su motor, [PDFium](https://pdfium.googlesource.com/pdfium/), así que valen para él. [Edge](https://www.microsoft.com/edge) es secundario. [Adobe Acrobat](https://www.adobe.com/es/acrobat/pdf-reader.html) gratuito también, y esas pruebas no demuestran nada sobre él: todo cambio de formato de los campos necesita ahí una prueba manual del usuario.
- **Diseño:** toda elección la aprueba el usuario. Preséntale las opciones con pros y contras.
- **Idioma:** documentación e interfaz, solo en español.
- **Errores y registros:** nunca incluyen texto ni títulos de documentos.
- **Pruebas con PDFium:** en una sola función por ejecutable de pruebas, porque no admite varios hilos a la vez.

## 🔒 Privacidad y seguridad

> 🛑 **Cuidado**
>
> No leas documentos personales ni menciones su contenido. Trabaja solo con los inventados de `tests/corpus`.

- **PDF de prueba nuevos:** siempre con `herramientas/crear-corpus.sh`, que necesita [Chrome](https://www.google.com/chrome/) y [OpenSSL](https://github.com/openssl/openssl) y actualiza `SHA256SUMS`. Los que salen de una página web parten de `herramientas/corpus/*.html`; los demás, de `crates/nucleo/examples/corpus.rs`.
- **Datos inventados:** con ceros (`00000000T`, `ES00 0000 0000 0000 0000 0000`, `900 000 000`, `pruebas@example.com`) para no hacer saltar el control de privacidad.
- **Sumas SHA-256 de `recursos.sh`:** se cambian solo tras verificar la atestación de cada archivo de [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries): `gh attestation verify <archivo> -R bblanchon/pdfium-binaries`.
