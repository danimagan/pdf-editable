# <img src="ui/icono/pdf-editable.svg" alt="" width="48" height="48" align="center"> PDF Editable

[![Versión](https://img.shields.io/github/v/release/dmgtools/pdf-editable?label=versi%C3%B3n)](https://github.com/dmgtools/pdf-editable/releases/latest)
[![Pruebas](https://img.shields.io/github/actions/workflow/status/dmgtools/pdf-editable/pruebas.yml?label=pruebas)](https://github.com/dmgtools/pdf-editable/actions/workflows/pruebas.yml)
[![Compilación](https://img.shields.io/github/actions/workflow/status/dmgtools/pdf-editable/compilar.yml?label=compilaci%C3%B3n)](https://github.com/dmgtools/pdf-editable/actions/workflows/compilar.yml)
[![Licencia MIT](https://img.shields.io/badge/licencia-MIT-green)](LICENSE)
![Windows 10 y 11](https://img.shields.io/badge/Windows-10%20%7C%2011%20(64%20bits)-0078D4)

> ⚠️ **Aviso: úsalo bajo tu propia responsabilidad**
>
> Este proyecto se ofrece «tal cual», sin garantías de ningún tipo. Si lo clonas, lo descargas o lo usas, la
> responsabilidad es solo tuya: en la medida en que lo permita la ley, el autor no responde de los daños, las pérdidas
> de datos ni otros problemas que pueda causar.

Aplicación para Windows que crea una copia de tus PDF, digitales o escaneados, con el texto editable, para **cambiarlo con un clic**. Lo mejor es hacerlo en su propio **editor de campos**. También se puede en [Google Chrome](https://www.google.com/chrome/); en otros lectores, como [Adobe Acrobat Reader](https://www.adobe.com/es/acrobat/pdf-reader.html), los campos pueden verse distintos.

![El editor de campos: un recibo inventado con cada línea en su campo, y el campo elegido listo para cambiar el texto y la letra](docs/capturas/editor.png)

## 📥 Descargar

Para Windows 10 (versión 1703 o posterior) y Windows 11, de 64 bits. Pulsa un botón y empieza la descarga:

| Descarga | Para quién | Versiones nuevas |
|---|---|---|
| [![Instalador 2.1.0 para Windows](https://img.shields.io/badge/Windows-Instalador%202.1.0-0078D4?style=for-the-badge)](https://github.com/dmgtools/pdf-editable/releases/download/v2.1.0/pdf-editable-2.1.0-windows-x64-instalador.exe) | La mayoría. Ábrelo y sigue los pasos: no pide permisos de administrador | Avisa y, si pulsas **Actualizar**, se actualiza sola |
| [![Portable 2.1.0 para Windows](https://img.shields.io/badge/Windows-Portable%202.1.0%20(.zip)-5C2D91?style=for-the-badge)](https://github.com/dmgtools/pdf-editable/releases/download/v2.1.0/pdf-editable-2.1.0-windows-x64-portable.zip) | Quien prefiera no instalar nada. Descomprime el `.zip` y abre `pdf-editable-app.exe` | Avisa, pero hay que descargarlas a mano |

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
2. **Revisa la lista:** dice [qué se puede convertir y qué no](#-qué-pasa-con-cada-pdf).
3. Pulsa **Convertir**. Puedes cancelar en cualquier momento.
4. **Mira el resumen.** Un recuadro verde dice cuántos PDF se han guardado y en qué carpeta, con **Abrir carpeta**. Cada fila dice el nombre del archivo creado y, si están en varias carpetas, también la suya, con un botón para abrirla.
5. **Abrir** muestra el PDF editable y **Editar** lo abre en el editor de campos, donde se cambian el texto, la letra y los colores, y se mueven, estiran, copian o borran los campos.

| La lista | El resumen |
|---|---|
| <img src="docs/capturas/lista.png" width="400" alt="Lista con once PDF: cada uno dice sus páginas y si está escaneado, firmado, protegido o es demasiado largo"> | <img src="docs/capturas/resumen.png" width="400" alt="Resumen: aviso verde con los PDF guardados, una tarjeta por resultado y la lista con los botones Editar y Abrir"> |

> 💡 **Consejo**
>
> Para cambiar un PDF convertido, usa el editor de campos de PDF Editable, con el botón **Editar**: es donde mejor resultado da, por encima de los lectores de PDF.

Para volver a los PDF convertidos, pulsa **Ya convertidos** en Inicio: salen todos desde que abriste la aplicación. La lista se vacía al cerrarla; los PDF siguen en su carpeta.

### 📋 Qué pasa con cada PDF

| En la lista | Qué pasa |
|---|---|
| 🔑 Protegido con contraseña | Se convierte si la escribes en **Contraseña…**. Se usa solo en ese PDF. Si hay más protegidos, puedes marcar **Probar también en los demás PDF protegidos**: si es buena, se prueba en el resto de la lista y en los que añadas después. No se guarda: se olvida al terminar |
| 📚 Más de 30 páginas | Se convierte si pulsas **Convertir igualmente** |
| ✍️ Firmado digitalmente | Se convierte, pero la copia pierde la firma |
| 📄 Ya tiene su editable | Se deja como está, salvo que elijas otra cosa en Configuración |
| 🖼️ Escaneado | Se lee el texto de la imagen y se convierte. Tarda 2 o 3 segundos por página. Puede haber errores de lectura: el resumen lo pone en **Para revisar** |
| 📃 Sin texto | No se convierte |

Al añadir una carpeta, los PDF que ya terminan en `-editable.pdf` no entran en la lista.

### 📊 El resumen

Si no todos han acabado igual, sale una tarjeta por cada resultado, con cuántos hay. **Pulsa una** para ver solo esos PDF, y otra vez para verlos todos.

| Tarjeta | Qué significa |
|---|---|
| 🟢 Convertidos | El editable está hecho |
| 🟠 Para revisar | Está hecho, pero compáralo con el original: tiene páginas escaneadas o no se ve exactamente igual |
| ⚪ Ya existían | Ya tenían su editable y no se ha tocado |
| 🟠 Con contraseña | No se han convertido porque falta la contraseña |
| 🟠 Demasiado largos | Superan el límite de páginas |
| 🟠 Sin texto | No tienen texto que se pueda editar |
| 🔴 Errores | No se han podido convertir. Cada fila dice el motivo |
| ⚪ Sin convertir | No se ha llegado a ellos porque has cancelado |

**Copiar resumen** copia la lista entera, con la ruta y el resultado de cada PDF, para pegarla en otro sitio.

### 📑 Copiar campos en el editor

Elige uno o varios y pulsa **Copiar** (`Ctrl+C`). Con **Pegar** (`Ctrl+V`), la copia sale en la página que estás viendo, la misma u otra del mismo PDF:

- **La copia es un campo nuevo e independiente**, con el mismo texto y aspecto. Queda elegida y algo apartada del original, para que la lleves a su sitio. Se deshace como lo demás.
- **Para mover un campo a otra página:** cópialo, bórralo y pégalo en ella.
- **En otro PDF** no se puede pegar.

### 🖱️ Con el botón derecho

En **Configuración › Aplicación** se puede activar **«Hacer PDF editable» en el menú contextual**, que viene desactivado. En Windows 11 está dentro de «Mostrar más opciones».

| Dónde pulsas | Qué hace |
|---|---|
| Uno o varios PDF | Los añade a la lista |
| Una carpeta, el fondo de una carpeta abierta o una unidad | Eliges **Solo esta carpeta** o **Con subcarpetas**, y añade sus PDF. Aquí no cuenta lo que diga Configuración |

Se abre la aplicación con ellos en la lista, y no se convierten hasta que pulses **Convertir**. Si ya se están convirtiendo otros, esperan: al terminar, pulsa **Seguir con los que esperan** en el resumen.

Si mueves la portable a otra carpeta, ábrela una vez y el menú volverá a funcionar.

## ⚙️ Configuración

Los cambios se guardan al momento.

<details>
<summary>Todas las opciones</summary>

| Opción | Valores (el primero es el de fábrica) |
|---|---|
| Límite de páginas | 30 · 50 · 100 · Otro · Sin límite |
| Texto de los enlaces | Se puede editar · Conservar el enlace |
| Mantener la contraseña del original | Sí · No |
| Si el PDF editable ya existe | Dejarlo como está · Sustituirlo · Crear otro con un número |
| Incluir las subcarpetas | Sí · No |
| Abrir la carpeta al terminar | No · Sí |
| Limpiar el PDF al guardar, en el editor | No · Sí |
| «Hacer PDF editable» en el menú contextual | No · Sí |
| Tema | El del sistema · Claro · Oscuro |
| Tamaño del texto | El del sistema · Personalizado (del 80 al 225 %) |
| Buscar actualizaciones al abrir | Sí · No |

</details>

## 💻 Desde la terminal

Si marcaste la casilla de la terminal al instalar, una carpeta entera se convierte así. En la portable, `pdf-editable.exe` está junto a la aplicación:

```bash
pdf-editable <carpeta>
```

Con `pdf-editable --help` salen todas las opciones, que se explican en las [notas técnicas](docs/NOTAS-TECNICAS.md#-convertir-desde-la-terminal).

## 📏 Límites que conviene saber

- **Tamaño y tiempo:** 200 MB y unos 20 minutos por PDF como máximo. A diferencia del límite de páginas, no se pueden cambiar.
- **El párrafo no se recoloca:** si alargas una línea, el texto no pasa a la siguiente.
- **Columnas alineadas a la derecha:** los importes y otros textos así crecen hacia la izquierda.
- **Símbolos:** los que no se podrían volver a escribir se quedan fijos; el resto de la línea sí se edita.
- **Enlaces (web, correo, teléfono):** se editan o se borran como cualquier otro texto, pero entonces ya no abren nada. El subrayado se conserva. Si prefieres que sigan abriéndose, elige **Conservar el enlace** en Configuración: su texto no se podrá editar.
- **Escaneados:** el texto se lee de la imagen y puede salir alguna letra o cifra equivocada. Compara con el original los importes, las fechas y los números.
  - **Antes de editar,** cada campo enseña las letras del papel. Al cambiarlo, se escribe con la letra más parecida de las instaladas en el equipo, que no siempre es la misma.
  - **La página sale derecha,** aunque se escaneara torcida.
  - **Lo que no parece texto impreso,** como firmas a mano y logotipos, se queda en la imagen, sin editar.
- **PDF firmados digitalmente:** la copia editable pierde la firma y no vale como documento firmado. El original la conserva.

## 🔒 Seguridad

- **Tus documentos no salen de tu equipo.** La aplicación solo se conecta a internet para buscar versiones nuevas y descargarlas si lo pides.
- **Cada PDF se abre en un proceso aparte y casi sin permisos,** sin internet ni acceso a tus archivos, por si viene manipulado.
- **El editable sale limpio al convertir:** sin JavaScript, adjuntos ni acciones peligrosas.
- **El texto que cambias en el editor desaparece del archivo al guardar,** también de sus copias ocultas. Si el título, un marcador o la descripción de una imagen lo repiten, ahí se conserva.

> ⚠️ **Aviso**
>
> Nada de esto garantiza que un PDF sospechoso, ni su editable, sea inofensivo al abrirlo con otro programa. No envíes a nadie el editable de un PDF sospechoso.

Los límites conocidos, qué deja la aplicación en tu equipo y cómo avisar de un problema de seguridad están en [SECURITY.md](SECURITY.md).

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

Cómo está hecha, cómo se compila, las bibliotecas que usa y los documentos de prueba: [notas técnicas](docs/NOTAS-TECNICAS.md). Los cambios de cada versión: [CHANGELOG.md](CHANGELOG.md).

## 📜 Licencia

[MIT](LICENSE) © 2026 dmgtools
