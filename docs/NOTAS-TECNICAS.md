# 🧩 Notas técnicas

Cómo está hecho **PDF Editable** por dentro, y cómo se compila y se prueba. Para usar la aplicación basta el [README](../README.md); lo que hace con los PDF peligrosos está en [SECURITY.md](../SECURITY.md).

## 🧭 Arquitectura

Está escrito en [Rust](https://github.com/rust-lang/rust), en cuatro partes:

| Parte | Qué es |
|---|---|
| `crates/nucleo` | La conversión y el motor del editor de campos. Sin interfaz ni red |
| `crates/aislado` | Abre cada PDF en otro proceso sin permisos: el mismo ejecutable, que se lanza a sí mismo con `--aislado` |
| `crates/cli` | La orden de terminal `pdf-editable` |
| `crates/app` | La aplicación con ventanas, `pdf-editable-app`, con [Slint](https://github.com/slint-ui/slint). Las pantallas están en `ui` |

Lo demás: `packaging/windows`, el instalador y la portable; `herramientas`, los recursos, los documentos de prueba, las licencias y el control de privacidad; `tests/corpus`, los PDF de prueba.

### 🔄 Cómo se convierte un PDF

1. **Se abre en el proceso aislado,** que recibe el PDF por una tubería. Las fuentes y los modelos de lectura se los pide a la aplicación, porque no puede leer archivos.
2. **Se comprueban los límites** y se mira qué es cada página: con texto, escaneada o vacía.
3. **Se limpia:** fuera JavaScript, adjuntos, acciones peligrosas, XFA y firmas digitales.
4. **Se lee el texto.** En las páginas escaneadas, con los modelos de [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR). Si se escanearon torcidas, salen derechas.
5. **Se agrupa en líneas** y cada una pasa a ser un campo de formulario, con la misma letra o la más parecida. Las copias ocultas de ese texto se quitan del resto del PDF.
6. **Se compara con el original.** Si un campo no se ve igual, se repite dejando ese texto como estaba.
7. **Se repasa:** otro proceso aislado nuevo, que solo ve el resultado, lo vuelve a limpiar. Después se guarda.

### 🔒 El proceso aislado

En Windows es un AppContainer estricto (LPAC), sin red ni archivos y con 2 GB de memoria como mucho. Se usa uno nuevo con cada PDF. Lo que devuelve no se da por bueno, porque ha leído el original.

> ⚠️ **Aviso**
>
> Fuera de Windows no hay aislamiento: es otro proceso, pero con todos los permisos. Solo sirve para desarrollar con los documentos de prueba.

## 🛠️ Compilar

En Windows, desde [Git Bash](https://github.com/git-for-windows/git), con [Rust](https://github.com/rust-lang/rust) 1.100.1 y [Python 3](https://github.com/python/cpython) (para el control de privacidad y las licencias):

```bash
git clone https://github.com/dmgtools/pdf-editable && cd pdf-editable
git config core.hooksPath herramientas/git-hooks   # control de privacidad en cada commit y push
herramientas/recursos.sh win-x64                   # descarga PDFium y los modelos de PaddleOCR, y comprueba su SHA-256
cargo test --workspace
```

Para crear el instalador y el `.zip` portable en `dist/` hace falta también [Inno Setup](https://github.com/jrsoftware/issrc) 6:

```bash
cargo build --locked --release -p pdf-editable-app -p pdf-editable
python -I herramientas/licencias.py                # reúne las licencias de terceros, que van en los dos
powershell -ExecutionPolicy Bypass -File packaging/windows/empaquetar.ps1
```

| Flujo de GitHub | Qué hace |
|---|---|
| [`pruebas.yml`](../.github/workflows/pruebas.yml) | En cada push y pull request: control de privacidad, [Clippy](https://github.com/rust-lang/rust-clippy) y pruebas en Windows |
| [`compilar.yml`](../.github/workflows/compilar.yml) | Con una etiqueta `vX.Y.Z`: compila, prueba el instalador y la portable en dos versiones de Windows, firma y publica |
| [`pdfium.yml`](../.github/workflows/pdfium.yml) | Cada lunes: abre una incidencia si hay un [PDFium](https://pdfium.googlesource.com/pdfium/) más nuevo en [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) |

## 🪟 Abrir la ventana

Desde el código:

```bash
export PDF_EDITABLE_PDFIUM=recursos/win-x64
cargo run --release -p pdf-editable-app
```

| Orden | Qué hace |
|---|---|
| `pdf-editable-app [<pdf \| carpeta>...]` | Abre la ventana, con esos PDF o carpetas ya en la lista. Si ya hay una abierta, van a ella |
| `pdf-editable-app --subcarpetas <carpeta>...` | Igual, y entra en las subcarpetas, diga lo que diga la configuración |
| `pdf-editable-app --sin-subcarpetas <carpeta>...` | Igual, sin entrar en ellas |
| `pdf-editable-app --editar [<pdf>]` | Abre solo el editor de campos |
| `pdf-editable-app --desinstalar [--con-configuracion]` | Quita [lo que la aplicación deja en Windows](../SECURITY.md#-qué-deja-en-tu-equipo). Lo usa el desinstalador |

- **Las opciones van delante** de los PDF y las carpetas.
- **`--menu`** se acepta, pero no hace nada: la ponía el menú contextual hasta la versión 2.0.2.
- **Nada se convierte hasta pulsar Convertir,** venga de donde venga. Lo que llega mientras se convierten otros espera: al terminar, el resumen enseña **Seguir con los que esperan**.

### 🖱️ El menú contextual

«Hacer PDF editable» se escribe en el registro del usuario (`HKCU\Software\Classes`), sin permisos de administrador, y solo si está activado en Configuración:

| Dónde | Qué ejecuta |
|---|---|
| En los PDF | `pdf-editable-app <pdf>` |
| En las carpetas, el fondo de una carpeta abierta y las unidades | Un submenú: **Solo esta carpeta** (`--sin-subcarpetas`) y **Con subcarpetas** (`--subcarpetas`) |

Se vuelve a escribir cada vez que se abre la aplicación, por si ha cambiado de sitio.

## 💻 Convertir desde la terminal

Con una copia de los documentos de prueba, porque los `-editable.pdf` se crean junto al original:

```bash
cp -r tests/corpus ../prueba
cargo run --release -p pdf-editable -- --pdfium recursos/win-x64 ../prueba
```

Parte de lo que responde:

```text
contrato-es.pdf: convertido, 2 páginas, 53 campos, fidelidad 100.0 %
contrato-escaneado-es.pdf: convertido, 2 páginas, 37 campos, 2 páginas escaneadas con texto leído: revísalo
largo-31-paginas-es.pdf: el PDF supera el límite de páginas
nomina-es.pdf: convertido, 1 página, 51 campos, fidelidad 99.9 %
nomina-firmada-es.pdf: convertido, 1 página, 51 campos, fidelidad 99.9 %, sin la firma digital
nomina-protegida-es.pdf: el PDF está protegido con contraseña
```

| Opción | Para qué |
|---|---|
| `--si-existe <qué>` | Si el editable ya existe: `dejar` (por defecto), `sustituir` o `numerar` |
| `--sin-subcarpetas` | En las carpetas, no entra en las subcarpetas |
| `--max-paginas <n>` | Páginas como mucho: 30 por defecto; 0 = sin límite |
| `--clave` | Pide una contraseña y la prueba en todos los PDF de esa orden que estén protegidos |
| `--quitar-clave` | El editable de esos PDF sale sin contraseña |
| `--conservar-enlaces` | Los enlaces siguen abriéndose, pero su texto no se edita |
| `--analizar` | No convierte: cuenta las páginas con texto, escaneadas y vacías, y dice si el PDF está firmado digitalmente |
| `--pdfium <carpeta>` | Dónde está la biblioteca [PDFium](https://pdfium.googlesource.com/pdfium/). Por defecto, junto al ejecutable |
| `--fuentes <carpeta>` | Otra carpeta donde buscar fuentes, además de las de Windows |
| `-h`, `--help` · `-V`, `--version` | Ayuda y versión |

- **Fidelidad:** cada conversión se compara con el original, dibujando los dos con [PDFium](https://pdfium.googlesource.com/pdfium/). El porcentaje es el de la página que peor sale. Si un campo no se ve igual, ese texto se deja como estaba, sin editar. Si quedan letras sin poder editarse, la respuesta dice cuántas. Las páginas escaneadas no se comparan, porque salen enderezadas.
- **Escaneados:** la respuesta dice en cuántas páginas se ha leído el texto de la imagen, para que lo revises, y cuántas quedan sin convertir porque no se ha encontrado ninguno.
- **PDF sin texto:** dan error y no crean ningún archivo.
- **Contraseña:** si el PDF la pide para abrirse, el editable conserva la misma, salvo con `--quitar-clave`.
- **Código de salida:** 0 si todo va bien, 1 si falla algún PDF y 2 si la orden no es válida.

## 📚 Bibliotecas

| Biblioteca | Para qué |
|---|---|
| [PDFium](https://pdfium.googlesource.com/pdfium/) | Leer el texto y dibujar las páginas. `recursos.sh` baja las compilaciones de [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries), sin JavaScript ni XFA |
| [pdfium-render](https://github.com/ajrcarey/pdfium-render) | Usar [PDFium](https://pdfium.googlesource.com/pdfium/) desde [Rust](https://github.com/rust-lang/rust) |
| [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) | Leer el texto de los escaneados, con sus modelos PP-OCRv5. `recursos.sh` los baja de [su página oficial](https://huggingface.co/PaddlePaddle) |
| [tract](https://github.com/sonos/tract) | Ejecutar esos modelos dentro de la aplicación, sin internet |
| [lopdf](https://github.com/J-F-Liu/lopdf) | Escribir el PDF nuevo |
| [skrifa](https://github.com/googlefonts/fontations) | Leer las fuentes |
| [write-fonts](https://github.com/googlefonts/fontations) y [kurbo](https://github.com/linebender/kurbo) | Completar las fuentes que el PDF trae recortadas |
| [image](https://github.com/image-rs/image) | Comparar el dibujo del original y el del editable, y guardar las imágenes de los escaneados |
| [getrandom](https://github.com/rust-random/getrandom) | Generar las claves de cifrado |
| [windows-sys](https://github.com/microsoft/windows-rs) | Crear en Windows el proceso aislado, abrir archivos con su programa, leer el tamaño del texto y poner el menú contextual |
| [serde](https://github.com/serde-rs/serde) y [postcard](https://github.com/jamesmunns/postcard) | Pasar datos entre la aplicación y ese proceso |
| [Slint](https://github.com/slint-ui/slint) | La ventana |
| [rfd](https://github.com/PolyMeilex/rfd) | Elegir archivos y carpetas en la ventana |
| [ureq](https://github.com/algesten/ureq) y [rustls](https://github.com/rustls/rustls) | Conectarse con GitHub de forma segura para buscar y descargar versiones nuevas |
| [serde_json](https://github.com/serde-rs/json) | Leer la respuesta de GitHub |
| [sha2](https://github.com/RustCrypto/hashes) y [minisign-verify](https://github.com/jedisct1/rust-minisign-verify) | Comprobar la suma y la firma de lo descargado |
| [minisign](https://github.com/jedisct1/rust-minisign) | Solo en las pruebas: firmar versiones inventadas |
| [Fluent System Icons](https://github.com/microsoft/fluentui-system-icons) | Los iconos de la ventana |
| [resvg](https://github.com/linebender/resvg) | Dibujar los iconos de la aplicación y del editor al compilarla |

Las licencias de lo que va dentro de la aplicación están en `LICENCIAS-DE-TERCEROS.txt`, junto al ejecutable.

## 🧪 Documentos de prueba y privacidad

Todos los PDF de [`tests/corpus`](../tests/corpus) son **inventados**: ningún dato es de una persona o empresa real.

[`control_privacidad.py`](../herramientas/control_privacidad.py) rechaza cualquier otro PDF, los archivos binarios (salvo las capturas de `docs/capturas`, ver abajo) y lo que parezca un dato personal (DNI, IBAN, teléfono, correo, rutas de usuario) o una clave. Se ejecuta en cada commit, en cada push y en GitHub.

Las **capturas** del README salen de las pruebas, con esos mismos PDF inventados. Solo se admiten las que están en `docs/capturas/SHA256SUMS`. Para rehacerlas, desde la raíz del repositorio y mirando cada una antes de guardarla:

```bash
CAPTURAS=<carpeta> cargo test --locked -p pdf-editable-app --test conversion --test ventana
cp <carpeta>/1b-elegido.png docs/capturas/editor.png
cp <carpeta>/c3-lista.png docs/capturas/lista.png
cp <carpeta>/c12-resumen.png docs/capturas/resumen.png
(cd docs/capturas && sha256sum *.png > SHA256SUMS)
```

> ℹ️ **Nota**
>
> El control de cada commit solo admite el correo anónimo del autor del proyecto. Si colaboras desde un fork, no actives los hooks y usa tu dirección `@users.noreply.github.com`: GitHub hará la revisión.
