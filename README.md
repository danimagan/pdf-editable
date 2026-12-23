# <img src="ui/icono/pdf-editable.svg" alt="" width="48" height="48" align="center"> PDF Editable

[![Versión](https://img.shields.io/github/v/release/dmgtools/pdf-editable?label=versi%C3%B3n)](https://github.com/dmgtools/pdf-editable/releases/latest)
[![Pruebas](https://img.shields.io/github/actions/workflow/status/dmgtools/pdf-editable/pruebas.yml?label=pruebas)](https://github.com/dmgtools/pdf-editable/actions/workflows/pruebas.yml)
[![Licencia MIT](https://img.shields.io/badge/licencia-MIT-green)](LICENSE)
![Windows 10 y 11](https://img.shields.io/badge/Windows-10%20%7C%2011%20(64%20bits)-0078D4)

Aplicación para Windows que crea una copia de tus PDF, digitales o escaneados, con el texto editable, para **cambiarlo con un clic**. Lo mejor es hacerlo en su propio **editor de campos**. También se puede en [Google Chrome](https://www.google.com/chrome/); en otros lectores, como [Adobe Acrobat Reader](https://www.adobe.com/es/acrobat/pdf-reader.html), los campos pueden verse distintos.

## 📥 Descargar

Para Windows 10 (versión 1703 o posterior) y Windows 11, de 64 bits. Pulsa un botón y empieza la descarga:

| Descarga | Para quién | Versiones nuevas |
|---|---|---|
| [![Instalador 2.0.2 para Windows](https://img.shields.io/badge/Windows-Instalador%202.0.2-0078D4?style=for-the-badge)](https://github.com/dmgtools/pdf-editable/releases/download/v2.0.2/pdf-editable-2.0.2-windows-x64-instalador.exe) | La mayoría. Ábrelo y sigue los pasos: no pide permisos de administrador | Avisa y, si pulsas **Actualizar**, se actualiza sola |
| [![Portable 2.0.2 para Windows](https://img.shields.io/badge/Windows-Portable%202.0.2%20(.zip)-5C2D91?style=for-the-badge)](https://github.com/dmgtools/pdf-editable/releases/download/v2.0.2/pdf-editable-2.0.2-windows-x64-portable.zip) | Quien prefiera no instalar nada. Descomprime el `.zip` y abre `pdf-editable-app.exe` | Avisa, pero hay que descargarlas a mano |

El instalador ofrece dos casillas opcionales: un icono en el escritorio y la orden `pdf-editable` en cualquier terminal. Las novedades y los demás archivos están en la [página de la última versión](https://github.com/dmgtools/pdf-editable/releases/latest).

> ⚠️ **Aviso**
>
> Windows SmartScreen puede avisar al abrir la aplicación o su instalador, porque no llevan un certificado comercial de firma. Antes de seguir, puedes [comprobar que la descarga es la original](#-comprobar-la-descarga).

## ✨ Qué hace

| | |
|---|---|
| **Entrada** | Uno o varios PDF, o una carpeta entera. Digitales o escaneados |
| **Idiomas de los documentos** | Español y catalán |
| **Resultado** | `recibo.pdf` → `recibo-editable.pdf`, en la misma carpeta. El original no se modifica |
| **Edición** | Cada línea de texto es un campo de formulario, que crece hasta el texto vecino o el borde de su recuadro. El texto justificado conserva su espaciado |
| **Letra al editar** | La misma, si la fuente está en el equipo. Si no, las letras que trae el PDF y, solo para las que falten, las de una parecida. Si trae muy pocas o la licencia de la fuente no permite editar, una parecida entera |

## 🖥️ Cómo se usa

1. **Suelta** en la ventana uno o varios PDF, o carpetas. También puedes elegirlos con los botones.
2. **Revisa la lista:** dice qué se puede convertir y qué no.
3. Pulsa **Convertir**. Puedes cancelar en cualquier momento.
4. En el resumen, un recuadro verde dice cuántos PDF se han guardado y en qué carpeta, con **Abrir carpeta**. Cada fila dice el nombre del archivo creado y, si están en varias carpetas, también la suya, con un botón para abrirla.
5. **Abrir** muestra el PDF editable y **Editar** lo abre en el editor de campos, donde se cambian el texto, la letra y los colores, y se mueven, estiran, copian o borran los campos.
6. Para volver a ellos, pulsa **Ya convertidos** en Inicio: salen todos los convertidos desde que abriste la aplicación. La lista se vacía al cerrarla; los PDF siguen en su carpeta.

> 💡 **Consejo**
>
> Para cambiar un PDF convertido, usa el editor de campos de PDF Editable, con el botón **Editar**: es donde mejor resultado da, por encima de los lectores de PDF.

Para **copiar campos** en el editor, elige uno o varios y pulsa **Copiar** (`Ctrl+C`). Con **Pegar** (`Ctrl+V`), la copia sale en la página que estás viendo, la misma u otra del mismo PDF:

- **La copia es un campo nuevo e independiente**, con el mismo texto y aspecto. Queda elegida y algo apartada del original, para que la lleves a su sitio. Se deshace como lo demás.
- **Para mover un campo a otra página:** cópialo, bórralo y pégalo en ella.
- **En otro PDF** no se puede pegar.

| En la lista | Qué pasa |
|---|---|
| 🔑 Protegido con contraseña | Se convierte si la escribes en **Contraseña…**. Se usa solo en ese PDF. Si hay más protegidos, puedes marcar **Probar también en los demás PDF protegidos**: si es buena, se prueba en el resto de la lista y en los que añadas después. No se guarda: se olvida al terminar |
| 📚 Más de 30 páginas | Se convierte si pulsas **Convertir igualmente** |
| ✍️ Firmado digitalmente | Se convierte, pero la copia pierde la firma |
| 📄 Ya tiene su editable | Se deja como está |
| 🖼️ Escaneado | Se lee el texto de la imagen y se convierte. Tarda 2 o 3 segundos por página. Puede haber errores de lectura: el resumen lo marca en amarillo para que lo revises |
| 📃 Sin texto | No se convierte |

En **Configuración** se cambian el límite de páginas, qué hacer con los enlaces, la contraseña y los editables que ya existen, si se incluyen las subcarpetas, el tema y el tamaño del texto, entre otras cosas.

En **Configuración › Aplicación** se puede activar **«Hacer PDF editable» en el menú contextual**, que viene desactivado: al pulsar con el botón derecho uno o varios PDF, o una carpeta, se abre la aplicación con ellos en la lista. En Windows 11 está dentro de «Mostrar más opciones».

Al activarlo aparece **Al usar el menú contextual**, donde puedes elegir **Convertir en segundo plano** en lugar de **Abrir la ventana**. Así los PDF se convierten sin abrirla:

- **Mientras convierte:** sale un icono junto al reloj, que dice por dónde va. Desde él puedes abrir la ventana o cancelar.
- **Al terminar:** Windows avisa de cuántos se han convertido, cuántos han perdido la firma digital, cuántos piden contraseña y cuántos no se han convertido. El icono se queda: púlsalo para ver el resumen, o elige **Cerrar PDF Editable** en su menú.
- **Si conviertes más antes de abrir el resumen:** se suman a él. El aviso de Windows cuenta solo los últimos.
- **Si la ventana ya está abierta:** los PDF van a su lista, como siempre.

## 🚦 Estado

| Fase | Estado |
|---|---|
| Pruebas de riesgo | ✅ Hecha |
| Base: repositorio, pruebas y control de privacidad | ✅ Hecha |
| Conversión de PDF digitales | ✅ Hecha |
| Tipografía: escribir con la misma letra o una parecida | ✅ Hecha |
| Aplicación con ventana, editor de campos, menú contextual y segundo plano | ✅ Hecha |
| Seguridad: proceso aislado, pruebas con PDF deformados y una revisión propia | ✅ Hecha |
| Actualizaciones firmadas | ✅ Hecha |
| Publicación, con instalador y portable | ✅ Hecha |
| PDF escaneados, desde la versión 2.0.0 | ✅ Hecha |

## 📏 Límites que conviene saber

- **Tamaño:** 200 MB por PDF como máximo. A diferencia del límite de páginas, no se puede cambiar.
- **El párrafo no se recoloca:** si alargas una línea, el texto no pasa a la siguiente.
- **Columnas alineadas a la derecha:** los importes y otros textos así crecen hacia la izquierda.
- **Símbolos:** los que no se podrían volver a escribir se quedan fijos; el resto de la línea sí se edita.
- **Enlaces (web, correo, teléfono):** se editan o se borran como cualquier otro texto, pero en el editable ya no abren nada. El subrayado se conserva.
- **Escaneados:** el texto se lee de la imagen y puede salir alguna letra o cifra equivocada. Compara con el original los importes, las fechas y los números.
  - **Antes de editar,** cada campo enseña las letras del papel. Al cambiarlo, se escribe con la letra más parecida de las instaladas en el equipo, que no siempre es la misma.
  - **La página sale derecha,** aunque se escaneara torcida.
  - **Lo que no parece texto impreso,** como firmas a mano y logotipos, se queda en la imagen, sin editar.
- **PDF firmados digitalmente:** la copia editable pierde la firma y no vale como documento firmado. El original la conserva.

## 🔒 Seguridad

Un PDF puede venir manipulado para atacar al programa que lo abre. Por eso, tanto al convertir como al editar, cada PDF se abre en un **proceso aparte y casi sin permisos**, que se cierra al terminar:

| Ese proceso | |
|---|---|
| ❌ No puede | Conectarse a internet, ver ni cambiar tus archivos, abrir otros programas, ni entrar en la aplicación o en otro proceso como él |
| ✅ Puede | Trabajar con el PDF, las fuentes y los modelos de lectura que le da la aplicación, y leer archivos comunes de Windows, como las fuentes del sistema. También, copiar lo que hay en la pantalla (ver el aviso de abajo) |
| ⏱️ Tiene un tope | 2 GB de memoria y un tiempo máximo |

- **Siempre activo:** si Windows no deja crear ese proceso, el PDF no se abre.
- **Al convertir:** el editable sale sin JavaScript, adjuntos ni acciones peligrosas, como abrir programas. Antes de guardarlo, otro proceso aislado nuevo, que no ha visto el original, repite la limpieza. Añade entre 10 y 30 milésimas de segundo por PDF.
- **Al guardar desde el editor:** esa misma limpieza es opcional y viene apagada. Se activa en **Configuración**.
- **Sin copias ocultas del texto que se edita:** el editable no las lleva, ni en textos alternativos, ni en miniaturas, ni en los dibujos originales, ni en datos internos de otros programas, ni en el texto invisible que añaden algunos escáneres. Al cambiar un texto en el editor de campos y guardar, el de antes desaparece del archivo.
  - **Lo que se conserva:** las descripciones de las imágenes, el título del documento y los marcadores. Si repiten un dato que has cambiado, ahí sigue el de antes.
  - **Si lo cambias con otro programa,** también [Chrome](https://www.google.com/chrome/), depende de él: puede guardar a su manera lo anterior.
- **Conexión a internet:** la aplicación solo se conecta para buscar en GitHub si hay una versión nueva y descargarla si lo pides. Busca al abrirse, una vez al día como mucho, y no envía nada tuyo ni de tus documentos. La búsqueda al abrir se desactiva en **Configuración › Aplicación**, donde también está **Buscar ahora**.
- **Lo que deja en tu equipo:** la configuración (`%APPDATA%\PDF Editable\config.toml`), sin contraseñas ni nombres de documentos, y una carpeta que Windows reserva a ese proceso, la única donde puede escribir (`%LOCALAPPDATA%\Packages\dmgtools.pdf-editable.aislado`). Si usas la aplicación desde una carpeta de red o algunas memorias USB, también una copia de sus archivos en `%LOCALAPPDATA%\PDF Editable\aislado`.
  - **Para abrir una sola ventana:** dos archivos pequeños en `%APPDATA%\PDF Editable`: `instancia`, que se borra al cerrar la aplicación, e `instancia.bloqueo`, vacío. Si la abres otra vez, la nueva le pasa sus PDF a la que ya estaba por una conexión dentro del propio equipo (`127.0.0.1`), protegida con una clave al azar.
  - **Si activas el menú contextual:** sus entradas en el registro de tu usuario (`HKCU\Software\Classes`), sin permisos de administrador. Al desactivarlo, se quitan.
  - **Para las actualizaciones:** `%APPDATA%\PDF Editable\actualizaciones.txt`, con la fecha de la última búsqueda y la versión de la aplicación. Lo que se descarga va a `%LOCALAPPDATA%\PDF Editable\actualizacion`, que se vacía al abrirla.
  - **Al desinstalar la aplicación:** se quita todo lo anterior, salvo la configuración, que se conserva si no pides borrarla. Con la portable, cierra la aplicación, ejecuta `.\pdf-editable-app.exe --desinstalar` desde una terminal en su carpeta (con `--con-configuracion` detrás, borra también la configuración) y borra la carpeta.

> ⚠️ **Aviso**
>
> Esto limita lo que un PDF malicioso podría hacer mientras la aplicación trabaja con él. No garantiza que un PDF sospechoso, ni su editable, sea inofensivo al abrirlo con otro programa.
>
> **Límite conocido:** desde el proceso aislado se puede copiar lo que hay en la pantalla, porque [PDFium](https://pdfium.googlesource.com/pdfium/) necesita las funciones gráficas de Windows. Solo lo aprovecharía un PDF hecho a propósito para explotar un fallo de [PDFium](https://pdfium.googlesource.com/pdfium/). Lo copiado no podría salir por internet ni llegar a tus archivos: solo a la carpeta reservada a ese proceso o al propio PDF editable. Por eso, no envíes a nadie el editable de un PDF sospechoso.

### ✅ Comprobar la descarga

Hay tres formas de comprobar que un archivo es el original, desde una terminal en la carpeta donde lo hayas descargado. `SHA256SUMS.txt` y los `.minisig` están en la [página de la última versión](https://github.com/dmgtools/pdf-editable/releases/latest).

**Suma SHA-256**, en [PowerShell](https://github.com/PowerShell/PowerShell), con `SHA256SUMS.txt` en la misma carpeta. Si coincide, sale la línea con el nombre del archivo; si no sale nada, no lo abras:

```powershell
Select-String (Get-FileHash <archivo>).Hash SHA256SUMS.txt
```

**Firma**, con [minisign](https://github.com/jedisct1/minisign) y el `.minisig` del archivo en la misma carpeta:

```bash
minisign -Vm <archivo> -P RWS0eN9lJ5zYmVt99eLfXi7mhGiDrt/zmlmi6oHVMvvUAg/K5J/GO++F
```

**Procedencia**, con [GitHub CLI](https://github.com/cli/cli): confirma que lo creó este repositorio en GitHub.

```bash
gh attestation verify <archivo> -R dmgtools/pdf-editable   # versiones posteriores a la 2.0.1
gh attestation verify <archivo> --owner danimagan          # hasta la 2.0.1, publicadas en la cuenta anterior
```

## 🛠️ Desarrollo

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

## 🪟 Abrir la ventana

Desde el código:

```bash
export PDF_EDITABLE_PDFIUM=recursos/win-x64
cargo run --release -p pdf-editable-app
```

| Orden | Qué hace |
|---|---|
| `pdf-editable-app [<pdf \| carpeta>...]` | Abre la ventana, con esos PDF o carpetas ya en la lista. Si ya hay una abierta, van a ella |
| `pdf-editable-app --menu <pdf \| carpeta>...` | La que usa el menú contextual. Igual que la anterior, pero convierte en segundo plano si así está en **Configuración** |
| `pdf-editable-app --editar [<pdf>]` | Abre solo el editor de campos |

Los PDF que llegan así, o desde el menú contextual, mientras se convierten otros, esperan: al terminar, pulsa **Seguir con los que esperan** en el resumen. En segundo plano no hace falta: se convierten a continuación.

## ▶️ Convertir desde la terminal

Si marcaste la casilla de la terminal al instalar, una carpeta entera se convierte así:

```bash
pdf-editable <carpeta>
```

Desde el código, con una copia de los documentos de prueba:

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
| `--clave` | Pide una contraseña y la prueba en todos los PDF de esa orden que estén protegidos |
| `--quitar-clave` | El editable de esos PDF sale sin contraseña |
| `--max-paginas <n>` | Páginas como mucho: 30 por defecto; 0 = sin límite |
| `--conservar-enlaces` | Los enlaces siguen abriéndose, pero su texto no se edita |
| `--analizar` | No convierte: cuenta las páginas con texto, escaneadas y vacías, y dice si el PDF está firmado digitalmente |

Con `--help` salen todas.

- **Fidelidad:** cada conversión se compara con el original, dibujando los dos con [PDFium](https://pdfium.googlesource.com/pdfium/). El porcentaje es el de la página que peor sale. Si un campo no se ve igual, ese texto se deja como estaba, sin editar. Si quedan letras sin poder editarse, la respuesta dice cuántas. Las páginas escaneadas no se comparan, porque salen enderezadas.
- **Escaneados:** la respuesta dice en cuántas páginas se ha leído el texto de la imagen, para que lo revises, y cuántas quedan sin convertir porque no se ha encontrado ninguno.
- **PDF sin texto:** dan error y no crean ningún archivo.
- **Contraseña:** si el PDF la pide para abrirse, el editable conserva la misma, salvo con `--quitar-clave`.

## 🧩 Bibliotecas

| Biblioteca | Para qué |
|---|---|
| [PDFium](https://pdfium.googlesource.com/pdfium/) | Leer el texto y dibujar las páginas. `recursos.sh` baja las compilaciones de [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) |
| [pdfium-render](https://github.com/ajrcarey/pdfium-render) | Usar [PDFium](https://pdfium.googlesource.com/pdfium/) desde [Rust](https://github.com/rust-lang/rust) |
| [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) | Leer el texto de los escaneados, con sus modelos PP-OCRv5. `recursos.sh` los baja de [su página oficial](https://huggingface.co/PaddlePaddle) |
| [tract](https://github.com/sonos/tract) | Ejecutar esos modelos dentro de la aplicación, sin internet |
| [lopdf](https://github.com/J-F-Liu/lopdf) | Escribir el PDF nuevo |
| [skrifa](https://github.com/googlefonts/fontations) | Leer las fuentes |
| [write-fonts](https://github.com/googlefonts/fontations) y [kurbo](https://github.com/linebender/kurbo) | Completar las fuentes que el PDF trae recortadas |
| [image](https://github.com/image-rs/image) | Comparar el dibujo del original y el del editable, y guardar las imágenes de los escaneados |
| [getrandom](https://github.com/rust-random/getrandom) | Generar las claves de cifrado |
| [windows-sys](https://github.com/microsoft/windows-rs) | Crear en Windows el proceso aislado, abrir archivos con su programa, leer el tamaño del texto, poner el menú contextual y avisar al terminar |
| [serde](https://github.com/serde-rs/serde) y [postcard](https://github.com/jamesmunns/postcard) | Pasar datos entre la aplicación y ese proceso |
| [Slint](https://github.com/slint-ui/slint) | La ventana |
| [rfd](https://github.com/PolyMeilex/rfd) | Elegir archivos y carpetas en la ventana |
| [ureq](https://github.com/algesten/ureq) y [rustls](https://github.com/rustls/rustls) | Conectarse con GitHub de forma segura para buscar y descargar versiones nuevas |
| [serde_json](https://github.com/serde-rs/json) | Leer la respuesta de GitHub |
| [sha2](https://github.com/RustCrypto/hashes) y [minisign-verify](https://github.com/jedisct1/rust-minisign-verify) | Comprobar la suma y la firma de lo descargado |
| [minisign](https://github.com/jedisct1/rust-minisign) | Solo en las pruebas: firmar versiones inventadas |
| [Fluent System Icons](https://github.com/microsoft/fluentui-system-icons) | Los iconos de la ventana |
| [resvg](https://github.com/linebender/resvg) | Dibujar los iconos de la aplicación y del editor al compilarla |

## 🔒 Documentos de prueba y privacidad

Todos los PDF de [`tests/corpus`](tests/corpus) son **inventados**: ningún dato es de una persona o empresa real.

[`control_privacidad.py`](herramientas/control_privacidad.py) rechaza cualquier otro PDF, los archivos binarios y lo que parezca un dato personal (DNI, IBAN, teléfono, correo, rutas de usuario) o una clave. Se ejecuta en cada commit, en cada push y en GitHub.

> ℹ️ **Nota**
>
> El control de cada commit solo admite el correo anónimo del autor del proyecto. Si colaboras desde un fork, no actives los hooks y usa tu dirección `@users.noreply.github.com`: GitHub hará la revisión.

## 📜 Licencia

[MIT](LICENSE) © 2026 dmgtools
