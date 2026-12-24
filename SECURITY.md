# 🔒 Política de seguridad

Para **PDF Editable**: la aplicación de Windows, la orden `pdf-editable` y los archivos de las [versiones publicadas](https://github.com/dmgtools/pdf-editable/releases).

## 📌 Versiones con soporte

| Versión | Soporte |
|---|---|
| La última publicada | ✅ Se corrige |
| Las anteriores | ❌ Actualiza antes de avisar |

## 📣 Cómo avisar de una vulnerabilidad

Usa el **[informe privado de GitHub](https://github.com/dmgtools/pdf-editable/security/advisories/new)** (*Security › Report a vulnerability*). Es el único canal. Cuenta qué pasa, con qué versión de la aplicación y de Windows, y cómo repetirlo. Si hace falta un PDF, explica cómo crearlo: no adjuntes documentos personales.

> 🛑 **Cuidado**
>
> No abras una incidencia pública ni publiques los detalles en otro sitio hasta que esté corregido.

## 🧱 Cómo protege la aplicación

Un PDF puede venir manipulado para atacar al programa que lo abre. Por eso, tanto al revisarlo y convertirlo como al editarlo, cada PDF se abre en un **proceso aparte y casi sin permisos**, que se cierra al terminar:

| Ese proceso | |
|---|---|
| ❌ No puede | Conectarse a internet, ver ni cambiar tus archivos, abrir otros programas, ni entrar en la aplicación o en otro proceso como él |
| ✅ Puede | Trabajar con el PDF, las fuentes y los modelos de lectura que le da la aplicación, y leer archivos comunes de Windows, como las fuentes del sistema. También, copiar lo que hay en la pantalla ([límite conocido](#-límite-conocido-copiar-la-pantalla)) |
| ⏱️ Tiene un tope | 2 GB de memoria y un tiempo máximo: unos 20 minutos para convertir, y 60 segundos para revisar un PDF o para cada orden del editor |

- **Siempre activo:** si Windows no deja crear ese proceso, el PDF no se abre.
- **Al convertir:** el editable sale sin JavaScript, adjuntos ni acciones peligrosas, como abrir programas. Antes de guardarlo, otro proceso aislado nuevo, que no ha visto el original, repite la limpieza. Añade entre 10 y 30 milésimas de segundo por PDF.
- **Al guardar desde el editor:** esa limpieza es opcional y viene apagada. Se activa en **Configuración › Editor › Limpiar el PDF al guardar**.
- **El original no se modifica.** El editable se escribe en un archivo `.part` y se renombra al terminar: si algo falla, no queda nada a medias.
- **Contraseñas:** solo están en la memoria mientras hacen falta. No se guardan y se olvidan al terminar de convertir. Un editable con contraseña se cifra con AES-256.
- **Conexión a internet:** la aplicación solo se conecta para buscar en GitHub si hay una versión nueva y descargarla si lo pides. Busca al abrirse, una vez al día como mucho, y no envía nada tuyo ni de tus documentos: solo dice qué versión de PDF Editable pregunta. La búsqueda al abrir se desactiva en **Configuración › Aplicación**, donde también está **Buscar ahora**.
- **Una sola ventana:** si abres otra vez la aplicación, la nueva le pasa sus PDF a la que ya estaba por una conexión dentro del propio equipo (`127.0.0.1`), protegida con una clave al azar. Sin esa clave, no hace caso.

### 🫥 Sin copias ocultas del texto que se edita

El editable no las lleva, ni en textos alternativos, ni en miniaturas, ni en los dibujos originales, ni en datos internos de otros programas, ni en el texto invisible que añaden algunos escáneres. Al cambiar un texto en el editor de campos y guardar, el de antes desaparece del archivo.

- **Lo que se conserva:** las descripciones de las imágenes, el título del documento y los marcadores. Si repiten un dato que has cambiado, ahí sigue el de antes.
- **Si lo cambias con otro programa,** también [Chrome](https://www.google.com/chrome/), depende de él: puede guardar a su manera lo anterior.

### 🔄 Actualizaciones

La aplicación solo instala una versión nueva si pulsas **Actualizar** y si todo coincide. Si algo falla, borra la descarga y no instala nada. La portable no se actualiza sola: abre la página de la versión.

| Comprobación | Qué evita |
|---|---|
| Solo descarga por HTTPS, y de las versiones publicadas de este proyecto en GitHub, en su dirección actual o en la anterior | Descargas de otro sitio |
| Hay un tamaño máximo para cada archivo | Llenar la memoria o el disco |
| La suma SHA-256 coincide con la de `SHA256SUMS.txt` | Descargas dañadas o cambiadas |
| La firma [minisign](https://github.com/jedisct1/minisign) es válida con la clave pública que lleva la aplicación | Una versión manipulada, aunque también se cambien las sumas |
| La firma nombra ese mismo archivo, con su versión | Hacer pasar por nuevo el instalador auténtico de otra versión |

## 🦠 PDF maliciosos

| Vía de ataque | Qué pasa |
|---|---|
| JavaScript y formularios XFA | 🟢 No se ejecutan: el [PDFium](https://pdfium.googlesource.com/pdfium/) de la aplicación está compilado sin ellos. Se quitan del editable |
| Archivos adjuntos | 🟢 La aplicación no los abre ni los extrae. Se quitan del editable, igual que los vídeos, los sonidos y los objetos 3D |
| Acciones que abren programas u otros archivos, o que envían datos | 🟢 La aplicación no las ejecuta. Se quitan del editable |
| Enlaces trampa a una web | 🟠 La aplicación no los abre. Desaparecen los que están sobre texto que pasa a ser editable, pero **los demás se conservan**, como los que están sobre una imagen. Con **Conservar el enlace** en Configuración, siguen todos |
| Un PDF enorme o hecho para no terminar nunca | 🟢 Se corta al llegar al tope de tamaño (200 MB), de tiempo o de memoria |
| Un PDF hecho a medida para un fallo de [PDFium](https://pdfium.googlesource.com/pdfium/) o de otra biblioteca que lo lee | 🟠 El fallo se queda en el proceso aislado, que no llega a internet ni a tus archivos. Queda el [límite de la pantalla](#-límite-conocido-copiar-la-pantalla) |

«Se quitan del editable» vale para lo que sale de **convertir**. Al guardar desde el editor, solo con **Limpiar el PDF al guardar**.

La mejor defensa es llevar [PDFium](https://pdfium.googlesource.com/pdfium/) al día: el proyecto comprueba cada semana si hay una versión nueva, y la aplicación nunca usa el que pueda haber en el sistema. Por eso conviene tener siempre la última versión de PDF Editable.

> ⚠️ **Aviso**
>
> Todo esto limita lo que un PDF malicioso podría hacer mientras la aplicación trabaja con él. No garantiza que un PDF sospechoso, ni su editable, sea inofensivo al abrirlo con otro programa.

## 📸 Límite conocido: copiar la pantalla

Desde el proceso aislado se puede copiar lo que hay en la pantalla, porque [PDFium](https://pdfium.googlesource.com/pdfium/) necesita las funciones gráficas de Windows. **No está resuelto.**

- **Cuándo pasaría:** solo lo aprovecharía un PDF hecho a propósito para explotar un fallo de una de las bibliotecas que lo leen, como [PDFium](https://pdfium.googlesource.com/pdfium/).
- **Hasta dónde llegaría:** lo copiado no podría salir por internet ni llegar a tus archivos. Solo a la carpeta reservada a ese proceso o al propio PDF editable.

> 🛑 **Cuidado**
>
> No envíes a nadie el editable de un PDF sospechoso.

## 🧹 Qué deja en tu equipo

| Qué | Dónde |
|---|---|
| La configuración, sin contraseñas ni nombres de documentos | `%APPDATA%\PDF Editable\config.toml` |
| La fecha de la última búsqueda de actualizaciones y la versión de la aplicación | `%APPDATA%\PDF Editable\actualizaciones.txt` |
| Lo necesario para abrir una sola ventana: `instancia`, que se borra al cerrar la aplicación, e `instancia.bloqueo`, vacío | `%APPDATA%\PDF Editable` |
| Las actualizaciones descargadas. Se vacía al abrir la aplicación | `%LOCALAPPDATA%\PDF Editable\actualizacion` |
| Una carpeta que Windows reserva al proceso aislado, la única donde puede escribir | `%LOCALAPPDATA%\Packages\dmgtools.pdf-editable.aislado` |
| Una copia de los archivos de la aplicación, solo si la usas desde una carpeta de red o algunas memorias USB | `%LOCALAPPDATA%\PDF Editable\aislado` |
| El menú contextual, solo si lo activas. Se quita al desactivarlo | `HKCU\Software\Classes`, en el registro de tu usuario |

**Al desinstalar la aplicación** se quita todo lo anterior, salvo la configuración, que se conserva si no pides borrarla. El menú contextual solo se quita si abre esa misma copia de la aplicación. Tus PDF no se tocan.

**Con la portable,** cierra la aplicación, ejecuta esto desde una terminal en su carpeta y después borra la carpeta. Con `--con-configuracion` detrás, borra también la configuración:

```powershell
.\pdf-editable-app.exe --desinstalar
```

## ✅ Comprobar una descarga

Cada versión publicada lleva `SHA256SUMS.txt`, un `.minisig` por archivo y una atestación de procedencia. Las órdenes, paso a paso, están en el [README](README.md#-comprobar-la-descarga).

| Método | Qué demuestra |
|---|---|
| Suma SHA-256 | Que el archivo ha llegado entero y sin cambios |
| Firma [minisign](https://github.com/jedisct1/minisign) | Que lo ha firmado la clave del proyecto |
| Atestación de procedencia, con [GitHub CLI](https://github.com/cli/cli) | Que lo ha creado este repositorio en GitHub |

La clave pública de [minisign](https://github.com/jedisct1/minisign) es `RWS0eN9lJ5zYmVt99eLfXi7mhGiDrt/zmlmi6oHVMvvUAg/K5J/GO++F`. La secreta no está en el repositorio.

> ℹ️ **Nota**
>
> Ni la aplicación ni su instalador llevan un certificado comercial de firma. Por eso puede avisar Windows SmartScreen al abrirlos.
