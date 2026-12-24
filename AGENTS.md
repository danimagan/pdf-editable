# PDF Editable: instrucciones para agentes

App para Windows 10 y 11, en Rust y Slint, que convierte PDF en PDF con el texto editable.

**Antes de trabajar, lee entero [`CLAUDE.md`](CLAUDE.md), en esta misma carpeta.** Aunque su título diga «Claude Code», sus reglas, órdenes y mapa del código valen para cualquier agente. Las reglas nuevas se escriben allí, no aquí.

Lo que no puede fallar, aunque todavía no lo hayas leído:

- **Los PDF, siempre en el proceso aislado** (`crates/aislado`): la app y la terminal no llaman nunca a `nucleo::convertir`, `nucleo::Editor` ni `cargar_pdfium` directamente.
- **Privacidad:** trabaja solo con los PDF inventados de `tests/corpus`, sobre una copia en una carpeta temporal. No leas documentos personales. `privado/` no se sube nunca.
- **No cambies** la clave pública de minisign ni el `Id` de `instalador.iss`: las apps instaladas dejarían de actualizarse.
- **Solo Windows y solo en español.** Lo que el usuario va a ver en la interfaz lo aprueba él.
- **Antes de dar algo por terminado:** `cargo test --locked --workspace` y `cargo clippy --locked --workspace --all-targets -- -D warnings`. Necesitan `herramientas/recursos.sh linux-x64`.
- **Commits, etiquetas y push,** solo si el usuario los pide.
