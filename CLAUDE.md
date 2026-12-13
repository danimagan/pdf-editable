# 🧭 PDF Editable: instrucciones para Claude Code

App para Windows 10 y 11 (64 bits), en [Rust](https://github.com/rust-lang/rust), que convertirá PDF en español o catalán, digitales o escaneados, en PDF con el texto editable: cada línea, un campo de formulario. En desarrollo: hoy solo existe `--analizar`. El estado por fases está en `README.md`.

| Ruta | Qué es |
|---|---|
| `crates/nucleo` | Biblioteca: archivos, límites y lectura con [PDFium](https://pdfium.googlesource.com/pdfium/). Sin interfaz ni red |
| `crates/cli` | Ejecutable de terminal `pdf-editable` |
| `tests/corpus` | PDF inventados y su `SHA256SUMS`, los únicos que admite el control de privacidad |
| `herramientas` | Recursos, corpus, control de privacidad y hooks de git |

## ⚙️ Órdenes

[WSL](https://github.com/microsoft/WSL) es solo el equipo de desarrollo: ahí las pruebas usan el [PDFium](https://pdfium.googlesource.com/pdfium/) de `herramientas/recursos.sh linux-x64`. En Windows ([Git Bash](https://github.com/git-for-windows/git)) y en la CI, el de `win-x64`.

```bash
herramientas/recursos.sh linux-x64        # PDFium, necesario para las pruebas
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo run -p pdf-editable -- --analizar --pdfium recursos/linux-x64 tests/corpus
python3 -I herramientas/control_privacidad.py indice   # también: historial, probar
herramientas/crear-corpus.sh              # solo si cambia el corpus
```

`--analizar tests/corpus` acaba con error a propósito: el PDF protegido y el de 31 páginas tienen que fallar.

## 📐 Reglas

- **Solo Windows:** ni versión, ni paquetes, ni CI para Linux.
- **Lector prioritario:** [Adobe Acrobat](https://www.adobe.com/es/acrobat/pdf-reader.html) gratuito; Chrome y Edge son secundarios. Las pruebas automáticas usan [PDFium](https://pdfium.googlesource.com/pdfium/), que no demuestra nada sobre Adobe: todo cambio de formato de los campos necesita una prueba manual del usuario.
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
