# 🧭 PDF Editable: instrucciones para Claude Code

App para Windows 10 y 11 (64 bits), en [Rust](https://github.com/rust-lang/rust), que convierte PDF digitales o escaneados, en español o catalán, en PDF con el texto editable: cada línea, un campo de formulario. Se usa con ventana o desde la terminal. Los escaneados, desde la 2.0.0, se leen con [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR). Cómo está hecha y cómo se compila, para quien la mire desde fuera, está en `docs/NOTAS-TECNICAS.md`.

| Ruta | Qué es |
|---|---|
| `crates/nucleo` | Biblioteca que hace la conversión. Sin interfaz ni red |
| `crates/aislado` | Abre cada PDF en otro proceso sin permisos: el mismo ejecutable, que se lanza a sí mismo con `--aislado` |
| `crates/cli` | Ejecutable de terminal `pdf-editable` |
| `crates/app` | La app con ventanas, `pdf-editable-app`, con [Slint](https://github.com/slint-ui/slint): la principal, que convierte, y la del editor de campos |
| `ui` | `app.slint` (ventana principal), `pantallas/` (las suyas), `editor.slint`, `tipos.slint` (lo que comparten las pantallas), `estilo.slint`, `iconos/` (los de los botones) e `icono/` (el de la app, `pdf-editable.svg`, y el de las ventanas del editor, `editor.svg`; para tamaños pequeños, `pdf-editable-pequeno.svg` y `editor-pequeno.svg`) |
| `tests/corpus` | PDF inventados y su `SHA256SUMS`, los únicos que admite el control de privacidad |
| `docs/capturas` | Capturas del README y su `SHA256SUMS`, las únicas imágenes que admite. Cómo rehacerlas: `docs/NOTAS-TECNICAS.md` |
| `herramientas` | Recursos, corpus, licencias de terceros, control de privacidad y hooks de git |
| `packaging/windows` | El instalador, con [Inno Setup](https://github.com/jrsoftware/issrc) (`instalador.iss`), el script que lo crea junto con el `.zip` portable, en `dist/` (`empaquetar.ps1`), y el que prueba los dos (`probar.ps1`) |

| Módulo de `crates/nucleo/src` | Qué hace |
|---|---|
| `lib.rs` | Lo público, los errores y los límites |
| `archivos.rs` | Qué archivos se convierten, nombre del resultado y escritura segura |
| `lector.rs` | Lectura y análisis con [PDFium](https://pdfium.googlesource.com/pdfium/) |
| `convertir.rs` | La conversión entera, la comparación con el original y el cifrado |
| `ocr.rs` | Lee el texto de una imagen con los modelos de [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) y [tract](https://github.com/sonos/tract). Endereza la página |
| `escaneado.rs` | Las páginas escaneadas: borra las letras del papel y pone un campo por renglón, que enseña su recorte hasta que se edita. Conserva notas y firmas, también en hojas giradas |
| `parecido.rs` | Qué letra, estilo y tamaño se parece más a cada renglón escaneado: lo dibuja con cada una y lo compara con la tinta. Decide mirando todo el documento |
| `limpiar.rs` | Quita JavaScript, adjuntos, acciones peligrosas, XFA y la firma digital. También las copias ocultas del texto que pasa a los campos (`olvidar`) |
| `contenido.rs` | Órdenes de dibujo: dónde cae cada letra y cómo quitarla sin mover lo demás |
| `codigos.rs` | Fuentes del PDF: letras, anchos y caracteres |
| `estandar.rs` | Las 14 fuentes estándar, codificaciones y nombres de letras |
| `lineas.rs` | Agrupa las letras en líneas: cada una, un campo. Decide hacia qué lado crece |
| `tipografia.rs` | Busca la fuente con la que se escribe al editar: la misma o la de ancho más parecido |
| `completar.rs` | Completa la fuente recortada del PDF: sus propias letras y, las que falten, de la más parecida. También imita negrita y cursiva, y mete el subrayado dentro de las letras |
| `escribir.rs` | Crea los campos de formulario |
| `ajustar.rs` | Motor del editor de campos: moverlos, estirarlos, copiarlos, borrarlos y cambiar su aspecto en un PDF ya convertido |
| `aspecto.rs` | Texto, tipografía, tamaño, espaciado, alineación y colores de un campo: cómo se leen y cómo se vuelven a escribir |

| Módulo de `crates/aislado/src` | Qué hace |
|---|---|
| `lib.rs` | `Taller` (ejecutable y [PDFium](https://pdfium.googlesource.com/pdfium/) que se usan) y `si_soy_el_aislado`, lo primero de cada `main` |
| `mensajes.rs` | Lo que se dicen los dos procesos |
| `hijo.rs` | Dentro: atiende las órdenes y pide las fuentes y, si hay páginas escaneadas, los modelos |
| `proceso.rs` | Fuera: lanza el proceso, le da órdenes y lo cierra si se pasa de tiempo. Al convertir, otro nuevo repasa el resultado (`repasar`) |
| `editor.rs` | El editor de campos, con la misma forma que el de `nucleo` |
| `windows.rs` | El aislamiento: AppContainer estricto (LPAC), sin red ni archivos, con 2 GB de memoria como mucho. Solo lo pueden abrir el sistema y el usuario |
| `desarrollo.rs` | En WSL: otro proceso, pero **sin aislar** |

| Módulo de `crates/app/src` | Qué hace |
|---|---|
| `main.rs` | Los argumentos: `[--subcarpetas \| --sin-subcarpetas] [<pdf \| carpeta>...]` añade a la lista (las opciones, que usa el menú contextual, mandan sobre la configuración); `--menu`, que ponía el menú contextual hasta la 2.0.2, se acepta y no hace nada; `--editar [<pdf>]` abre solo el editor; `--desinstalar [--con-configuracion]` quita lo que la app deja en Windows |
| `principal.rs` | La ventana principal, lo que se suelta en ella, lo que le pasan las otras y las ventanas del editor que abre |
| `instancia.rs` | Una sola ventana: las que se abren después le pasan sus PDF y se cierran |
| `trabajo.rs` | La lista: revisa los PDF, los convierte en otro hilo y escribe lo que dice cada fila. Nada se convierte hasta que se pulsa **Convertir**, venga de donde venga. También, las tarjetas del resumen, que filtran la lista, y el texto de **Copiar resumen**. Cada contraseña se usa solo en su PDF, salvo que se marque probarla en los demás |
| `ajustes.rs` | La configuración, en `%APPDATA%\PDF Editable\config.toml` |
| `sistema.rs` | Lo que se pide a Windows: abrir archivos y carpetas, el tamaño del texto y el icono de las ventanas |
| `integracion.rs` | El menú contextual «Hacer PDF editable», en el registro del usuario: directo en los PDF y, en carpetas, fondo de carpeta y unidades, con «Solo esta carpeta» y «Con subcarpetas». Se reescribe al abrir la app |
| `desinstalar.rs` | Lo que hace `--desinstalar`, que lanza el desinstalador: quita el menú contextual, la identidad del proceso aislado y los archivos de trabajo. La configuración, solo si se pide |
| `actualizador.rs` | El actualizador, sin ventana: busca la última versión en GitHub, la descarga y comprueba la suma SHA-256 y la firma [minisign](https://github.com/jedisct1/minisign) |
| `actualizaciones.rs` | El aviso de Inicio y las filas de Configuración. Instala cuando no se está convirtiendo ni hay editores abiertos, y solo si la app se puso con el instalador (archivo `instalacion` junto al ejecutable); si no, abre la página de la versión |
| `editor.rs` | La ventana del editor de campos |

## ⚙️ Órdenes

[WSL](https://github.com/microsoft/WSL) es solo el equipo de desarrollo: ahí las pruebas usan el [PDFium](https://pdfium.googlesource.com/pdfium/) de `herramientas/recursos.sh linux-x64`. En Windows ([Git Bash](https://github.com/git-for-windows/git)) y en la CI, el de `win-x64`.

```bash
herramientas/recursos.sh linux-x64        # PDFium y modelos de PaddleOCR, necesarios para las pruebas
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo run --release -p pdf-editable -- --pdfium recursos/linux-x64 --fuentes /usr/share/fonts <copia de tests/corpus>
PDF_EDITABLE_PDFIUM=recursos/linux-x64 FUENTES=/usr/share/fonts cargo run --release -p nucleo --example medir -- <pdf>...
CARGO_PROFILE_MEDIR_OVERFLOW_CHECKS=true CARGO_PROFILE_MEDIR_DEBUG_ASSERTIONS=true SEMILLA=2 DEFORMADOS=3000 cargo test --profile medir -p nucleo --test deformados   # tanda larga de PDF deformados
FUENTES=/mnt/c/Windows/Fonts PDF_EDITABLE_PDFIUM=$PWD/recursos/linux-x64 cargo test --release -p nucleo --lib -- --include-ignored --nocapture acierta_la   # cuánto acierta la letra de los escaneados
PDF_EDITABLE_PDFIUM=recursos/linux-x64 cargo run --release -p nucleo --example ocr   # cuántas palabras se leen bien
python3 -I herramientas/control_privacidad.py indice   # también: historial, probar
herramientas/crear-corpus.sh              # solo si cambia el corpus
```

- **Fuentes:** en WSL hay que indicarlas, porque solo se buscan en las carpetas de Windows; sin ellas no sale ningún campo y la conversión da el error de «no tiene texto».
- **`medir`:** solo imprime números (campos, fidelidad, letras fijas y su motivo, tiempo), nunca texto ni nombres. También cuántos campos ha reescrito en cada documento y cuántos se mueven más de 1 punto al hacerlo.
- **Reescribir los campos:** `crates/nucleo/tests/lector/mod.rs` hace con [PDFium](https://pdfium.googlesource.com/pdfium/) lo que quien edita en [Chrome](https://www.google.com/chrome/) (pulsa en cada campo, borra, vuelve a escribir lo mismo y sale) y mide cuánto se mueve el texto. Lo usan `medir` y `crates/nucleo/tests/corpus.rs`, que falla si se mueve más de lo permitido.
- **PDF deformados:** `crates/nucleo/tests/deformados.rs` estropea los PDF inventados de muchas formas, siempre las mismas porque salen de una semilla (`SEMILLA=<n>` las cambia y `DEFORMADOS=<n>`, cuántos se prueban: 120 de fábrica), y falla si alguno cierra el programa o tarda más de 20 segundos. Las tandas largas, con `--profile medir` y las dos variables `CARGO_PROFILE_MEDIR_…` de la orden de arriba: sin ellas no se ven las sumas que se desbordan.
- **Convertir:** siempre sobre una copia del corpus en una carpeta temporal, porque los `-editable.pdf` se crean junto al original.
- **Errores esperados:** con el corpus entero, tienen que fallar el PDF protegido y el de 31 páginas.
- **Modelos de [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR):** van en la carpeta `ocr`, junto a la biblioteca de [PDFium](https://pdfium.googlesource.com/pdfium/). `nucleo::convertir` no lee los escaneados; `nucleo::convertir_con`, sí, si se le da un `Reconocedor`. Sin los modelos, un PDF escaneado da error.
- **Optimización:** en las pruebas, `Cargo.toml` optimiza `nucleo` y lo que ejecuta los modelos, porque sin eso tardan cinco veces más. Las sumas que se desbordan se siguen viendo.
- **Terminal:** `crates/cli/tests/terminal.rs` prueba la orden entera sobre una copia del corpus, y que `repasar` quita lo peligroso.
- **Ventanas:** `crates/app/tests/conversion.rs` recorre la principal, sin pantalla, y `crates/app/tests/ventana.rs`, el editor. Con `CAPTURAS=<carpeta>` guardan imágenes.
- **Ventana única y menú contextual:** `crates/app/tests/instancia.rs` prueba que la segunda ventana le pasa sus PDF a la primera. La prueba del registro está en `crates/app/src/integracion.rs`: solo se ejecuta en Windows y usa otra rama, para no tocar el menú de verdad.
- **Actualizaciones:** `crates/app/tests/actualizar.rs` hace todo el recorrido contra un servidor local que imita a GitHub, incluidas descargas manipuladas. Con `CAPTURAS=<carpeta>` guarda imágenes.
- **Iconos de la app y del editor:** solo se guardan en SVG, porque el control de privacidad no admite binarios (salvo las capturas de `docs/capturas`). Al compilar para Windows, `crates/app/build.rs` los dibuja en todos los tamaños con [resvg](https://github.com/linebender/resvg), dependencia solo de compilación, y los mete en el ejecutable: el 1 es el de la app y el 2, el del editor. `sistema.rs` los pone en el título de sus ventanas.
- **Aislamiento:** `crates/aislado/tests/aislamiento.rs` intenta desde dentro leer, escribir, conectarse, abrir otro proceso aislado o la app… Solo comprueba algo en Windows; en WSL pasa sin hacer nada. Para probarlo desde WSL, se compila con [cargo-xwin](https://github.com/rust-cross/cargo-xwin) y se ejecuta el `.exe` en una carpeta de `C:`, con `PDF_EDITABLE_PDFIUM` apuntando a la carpeta de `pdfium.dll`:

```bash
AR_x86_64_pc_windows_msvc=llvm-ar-21 cargo xwin test --no-run --target x86_64-pc-windows-msvc -p aislado --test aislamiento
```

- **Empaquetar desde WSL:** necesita [Inno Setup](https://github.com/jrsoftware/issrc) 6 en Windows; si no está en su carpeta habitual, `empaquetar.ps1` admite `-Inno <ISCC.exe>`. `probar.ps1` instala y desinstala de verdad, así que falla si la app ya está instalada. Con `-Todo`, solo en la CI: cambia el menú contextual y el PATH del usuario.

```bash
herramientas/recursos.sh win-x64
python3 -I herramientas/licencias.py      # crea recursos/LICENCIAS-DE-TERCEROS.txt
AR_x86_64_pc_windows_msvc=llvm-ar-21 cargo xwin build --locked --release --target x86_64-pc-windows-msvc -p pdf-editable-app -p pdf-editable
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(wslpath -w packaging/windows/empaquetar.ps1)" -Bin 'target\x86_64-pc-windows-msvc\release'
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(wslpath -w packaging/windows/probar.ps1)"
```

- **Publicar:** lo hace `.github/workflows/compilar.yml` al subir una etiqueta `vX.Y.Z`. Usa los secrets `MINISIGN_SECRET_KEY` y `MINISIGN_PASSWORD`, que van en el Environment `firma` de GitHub: el trabajo `firmar` se para hasta que el usuario lo aprueba. Antes de la etiqueta, en un commit:
  1. **`CHANGELOG.md`:** la sección de la versión, arriba, con su fecha: `## 🎉 [X.Y.Z] - AAAA-MM-DD`. El workflow busca una línea que empiece por `## ` y contenga `[X.Y.Z]`, y su texto es el de la página de la Release.
  2. **`Cargo.toml` y `Cargo.lock`:** la versión, igual que la de la etiqueta. `cargo check` sin `--locked` la pone en `Cargo.lock`.
  3. **`README.md`:** la versión en los dos botones de «Descargar», en el texto y en la dirección.
- **Lo publicado no se cambia:** en GitHub, las etiquetas `v*` no se pueden mover ni borrar, y las versiones publicadas son inmutables. Un fallo se corrige con otra versión.
- **Trabajos de `compilar.yml`:** `empaquetar`, `probar`, `firmar` (el único que usa la clave) y `publicar` (el único que puede escribir en el repositorio). Lanzado a mano, hace todo menos publicar: deja los paquetes como artefacto y ensaya las firmas, sin guardarlas.
- **Lo que usa la CI, fijado:** `compilar.yml` no usa caché, para que lo publicado se compile entero (`pruebas.yml`, sí). En todos los workflows, las acciones de GitHub van por su SHA, con la versión en un comentario. [Inno Setup](https://github.com/jrsoftware/issrc) se descarga en la versión 6.7.3 y se comprueba su suma SHA-256. Para subir cualquiera de ellos hay que cambiar a mano el SHA, o la versión y la suma.

## 📐 Reglas

- **Solo Windows:** ni versión, ni paquetes, ni CI para Linux.
- **Dónde se edita mejor:** en el editor de campos de la propia app, según las pruebas del usuario, que es lo que se recomienda en la documentación.
- **Lector prioritario:** [Google Chrome](https://www.google.com/chrome/). Las pruebas automáticas usan su motor, [PDFium](https://pdfium.googlesource.com/pdfium/), así que valen para él. [Edge](https://www.microsoft.com/edge) es secundario. [Adobe Acrobat](https://www.adobe.com/es/acrobat/pdf-reader.html) gratuito también, y esas pruebas no demuestran nada sobre él: todo cambio de formato de los campos necesita ahí una prueba manual del usuario.
- **Diseño de la interfaz:** las decisiones que el usuario va a ver (aspecto, textos, disposición) las aprueba él: preséntale las opciones con pros y contras. Los detalles internos que no cambian lo que se ve, decídelos tú.
- **Idioma:** documentación e interfaz, solo en español.
- **Errores y registros:** nunca incluyen texto ni títulos de documentos.
- **Pruebas con PDFium:** en una sola función por ejecutable de pruebas, porque no admite varios hilos a la vez.
- **Instalador:** no cambies nunca `Id` en `instalador.iss`: con otro, Windows la trataría como otra app y no se actualizaría. `App` y `EnUso` tienen que coincidir con `APP_ABIERTA` y `EN_USO`, de `crates/aislado/src/lib.rs`: son los avisos con los que el instalador sabe si la app, un editor suelto o la terminal siguen abiertos. No pregunta la carpeta: siempre la del usuario, porque en otra podría escribir cualquiera que use el equipo. `/DIR` sigue valiendo desde la línea de órdenes, y lo usa `probar.ps1`.

## 🔒 Privacidad y seguridad

> 🛑 **Cuidado**
>
> No leas documentos personales ni menciones su contenido. Trabaja solo con los inventados de `tests/corpus`.

- **Los PDF, siempre en el proceso aislado:** la app y la terminal usan `aislado`, nunca `nucleo::Editor`, `nucleo::convertir` ni `cargar_pdfium` directamente. No hay modo sin aislamiento: si no se puede crear, el PDF no se abre.
- **Segunda limpieza:** lo que devuelve el proceso que convierte no es de fiar, porque ha leído el original. Antes de guardarlo, `Proceso::repasar` lo limpia en otro proceso nuevo, que solo ve ese resultado y no lo abre con [PDFium](https://pdfium.googlesource.com/pdfium/). No te la saltes.
- **Entre procesos aislados:** todos tienen la misma identidad, así que `lanzar` les pone permisos propios (`SOLO_EL_USUARIO`). Sin ellos, uno podría leer el PDF de otro.
- **Límite conocido:** desde dentro se puede copiar lo que hay en la pantalla, porque [PDFium](https://pdfium.googlesource.com/pdfium/) no carga sin las funciones gráficas de Windows. No puede salir por la red ni a los archivos del usuario: solo a la carpeta reservada al proceso o al PDF resultante. Un escritorio aparte no lo evita. No digas que está resuelto.
- **Sin rastro del texto de antes:** todo texto que pase a un campo tiene que desaparecer del resto del PDF: `limpiar::olvidar`, con lo que apunta `Copiados`. Tampoco se escribe el valor de fábrica (`DV`), y el editor lo quita al guardar. Lo comprueba `sin_rastro`, en `crates/nucleo/tests/corpus.rs`.
- **Identidad del AppContainer:** se registra solo cuando falta, porque registrarla mientras se lanzan otros procesos los hace fallar.
- **Tipos que pasan de un proceso a otro:** las variantes con `#[serde(skip)]` van al final del `enum`; si no, las de detrás cambian de número por el camino.
- **Fuente de los campos escaneados:** va también en los recursos de su dibujo (`AP`), aunque la foto no la use: [Chrome](https://www.google.com/chrome/) la busca ahí al editar.
- **PDF de prueba nuevos:** siempre con `herramientas/crear-corpus.sh`, que necesita [Chrome](https://www.google.com/chrome/) y [OpenSSL](https://github.com/openssl/openssl) y actualiza `SHA256SUMS`. Los que salen de una página web parten de `herramientas/corpus/*.html`; los demás, de `crates/nucleo/examples/corpus.rs`.
- **Datos inventados:** con ceros (`00000000T`, `ES00 0000 0000 0000 0000 0000`, `900 000 000`, `pruebas@example.com`) para no hacer saltar el control de privacidad.
- **Actualizaciones:** ninguna descarga se instala sin que coincidan la suma SHA-256 y la firma [minisign](https://github.com/jedisct1/minisign). La clave pública va en `CLAVE_PUBLICA`, en `crates/app/src/actualizador.rs`; la secreta y su contraseña, solo en los secrets de GitHub y en una copia del autor, nunca en el repositorio. No cambies nunca la clave: las apps instaladas dejarían de aceptar las versiones nuevas.
- **Sumas SHA-256 de `recursos.sh`:** se cambian solo tras verificar la atestación de cada archivo de [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries): `gh attestation verify <archivo> -R bblanchon/pdfium-binaries`. Los modelos de [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) se bajan de [su página oficial](https://huggingface.co/PaddlePaddle) en un commit fijo: para cambiarlos, comprueba allí la SHA-256 de cada uno.
