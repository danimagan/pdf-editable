# 📋 Lista de cambios

Las novedades de cada versión de PDF Editable, con la más reciente arriba.

## 🎉 [2.1.0] - Sin publicar

Lo que mandas desde el Explorador pasa siempre por la lista, y el resumen se puede filtrar y copiar.

### 📥 Qué descargar

| Archivo | Para quién | Versiones nuevas |
|---|---|---|
| `pdf-editable-2.1.0-windows-x64-instalador.exe` | La mayoría. No pide permisos de administrador | Avisa y, si pulsas **Actualizar**, se actualiza sola |
| `pdf-editable-2.1.0-windows-x64-portable.zip` | Quien prefiera no instalar nada: se descomprime y se abre `pdf-editable-app.exe` | Avisa, pero hay que descargarlas a mano |

Si ya tienes instalada una versión anterior, se actualiza desde la propia aplicación. Hace falta Windows 10 (versión 1703 o posterior) o Windows 11, de 64 bits.

> ⚠️ **Aviso**
>
> Windows SmartScreen puede avisar al abrir la aplicación o su instalador, porque no llevan un certificado comercial de firma. Antes de seguir, puedes [comprobar que la descarga es la original](https://github.com/dmgtools/pdf-editable#-comprobar-la-descarga).

### ✨ Novedades

- **Tarjetas en el resumen:** si no todos los PDF han acabado igual, sale una por cada resultado, con cuántos hay. Al pulsarla se ven solo esos.
- **Copiar resumen:** copia la lista entera, con la ruta y el resultado de cada PDF.
- **Menú contextual en más sitios:** además de en los PDF y las carpetas, sale en el fondo de una carpeta abierta y en las unidades. En las carpetas y las unidades se elige **Solo esta carpeta** o **Con subcarpetas**, sin depender de la configuración.

### 🔄 Cambios

- **Desaparece el modo en segundo plano:** lo que llega del menú contextual va siempre a la lista, y no se convierte hasta que pulsas **Convertir**. Si lo tenías activado, no tienes que hacer nada.

### 🐛 Correcciones

- **Configuración:** con la ventana estrecha, una explicación larga podía quedar en parte debajo de su lista desplegable.

### 📚 Documentación

- **[Política de seguridad](https://github.com/dmgtools/pdf-editable/blob/main/SECURITY.md) nueva:** cómo protege la aplicación, sus límites conocidos y cómo avisar de una vulnerabilidad.

## 🎉 [2.0.2] - 2026-12-22

El proyecto cambia de dirección en GitHub. La aplicación funciona igual que la 2.0.1.

### 📥 Qué descargar

| Archivo | Para quién | Versiones nuevas |
|---|---|---|
| `pdf-editable-2.0.2-windows-x64-instalador.exe` | La mayoría. No pide permisos de administrador | Avisa y, si pulsas **Actualizar**, se actualiza sola |
| `pdf-editable-2.0.2-windows-x64-portable.zip` | Quien prefiera no instalar nada: se descomprime y se abre `pdf-editable-app.exe` | Avisa, pero hay que descargarlas a mano |

Si ya tienes instalada una versión anterior, se actualiza desde la propia aplicación. Hace falta Windows 10 (versión 1703 o posterior) o Windows 11, de 64 bits.

> ⚠️ **Aviso**
>
> Windows SmartScreen puede avisar al abrir la aplicación o su instalador, porque no llevan un certificado comercial de firma. Antes de seguir, puedes [comprobar que la descarga es la original](https://github.com/dmgtools/pdf-editable#-comprobar-la-descarga).

### 🔄 Cambios

- **Dirección nueva:** el proyecto está ahora en [`dmgtools/pdf-editable`](https://github.com/dmgtools/pdf-editable), y ahí busca la aplicación sus actualizaciones. Las versiones anteriores también encuentran esta, porque GitHub las manda a la dirección nueva.
- **Procedencia de las versiones anteriores:** la 2.0.1 y las anteriores se comprueban con `gh attestation verify <archivo> --owner danimagan`.

## 🎉 [2.0.1] - 2026-12-21

Actualización de seguridad: pone al día [PDFium](https://pdfium.googlesource.com/pdfium/), el componente que abre los PDF.

### 📥 Qué descargar

| Archivo | Para quién | Versiones nuevas |
|---|---|---|
| `pdf-editable-2.0.1-windows-x64-instalador.exe` | La mayoría. No pide permisos de administrador | Avisa y, si pulsas **Actualizar**, se actualiza sola |
| `pdf-editable-2.0.1-windows-x64-portable.zip` | Quien prefiera no instalar nada: se descomprime y se abre `pdf-editable-app.exe` | Avisa, pero hay que descargarlas a mano |

Si ya tienes instalada una versión anterior, se actualiza desde la propia aplicación. Hace falta Windows 10 (versión 1703 o posterior) o Windows 11, de 64 bits.

> ⚠️ **Aviso**
>
> Windows SmartScreen puede avisar al abrir la aplicación o su instalador, porque no llevan un certificado comercial de firma. Antes de seguir, puedes [comprobar que la descarga es la original](https://github.com/danimagan/pdf-editable#-comprobar-la-descarga).

### 🔒 Seguridad

- **[PDFium](https://pdfium.googlesource.com/pdfium/) pasa de la versión 8206 a la 8218.** Conviene llevarlo al día porque es lo que lee los PDF que llegan de fuera.
- **La conversión no cambia:** los documentos de prueba dan el mismo resultado que con la 2.0.0.

## 🎉 [2.0.0] - 2026-12-20

PDF Editable ya convierte también los PDF **escaneados**.

### 📥 Qué descargar

| Archivo | Para quién | Versiones nuevas |
|---|---|---|
| `pdf-editable-2.0.0-windows-x64-instalador.exe` | La mayoría. No pide permisos de administrador | Avisa y, si pulsas **Actualizar**, se actualiza sola |
| `pdf-editable-2.0.0-windows-x64-portable.zip` | Quien prefiera no instalar nada: se descomprime y se abre `pdf-editable-app.exe` | Avisa, pero hay que descargarlas a mano |

Si ya tienes instalada la 1.0.0, se actualiza desde la propia aplicación. Hace falta Windows 10 (versión 1703 o posterior) o Windows 11, de 64 bits.

> ⚠️ **Aviso**
>
> Windows SmartScreen puede avisar al abrir la aplicación o su instalador, porque no llevan un certificado comercial de firma. Antes de seguir, puedes [comprobar que la descarga es la original](https://github.com/danimagan/pdf-editable#-comprobar-la-descarga).

### 📄 Convertir

- **PDF escaneados:** se lee el texto de la imagen y cada renglón sale como un campo. Todo se hace en tu equipo, con los modelos de [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR). Tarda 2 o 3 segundos por página.
  - **Revisa el resultado:** puede haber errores de lectura. El resumen marca estos PDF en amarillo.
  - **La letra** es la del papel hasta que editas. Después, la más parecida de las instaladas en el equipo.
  - **También** páginas escaneadas y digitales en el mismo PDF, hojas giradas o torcidas, y escaneados con texto invisible, que se elimina.
- **El instalador ocupa más:** unos 32 MB en lugar de 13, por lo que hace falta para leer los escaneados.

### ✏️ Editar

- **Dónde editar:** lo recomendado es el editor de campos de PDF Editable, con el botón **Editar**. Es donde mejor resultado da, por encima de los lectores de PDF.

## 🎉 [1.0.0] - 2026-12-14

Primera versión de PDF Editable, una aplicación para Windows que crea una copia de tus PDF con el texto editable, para cambiarlo con un clic en [Google Chrome](https://www.google.com/chrome/).

### 📥 Qué descargar

| Archivo | Para quién | Versiones nuevas |
|---|---|---|
| `pdf-editable-1.0.0-windows-x64-instalador.exe` | La mayoría. No pide permisos de administrador | Avisa y, si pulsas **Actualizar**, se actualiza sola |
| `pdf-editable-1.0.0-windows-x64-portable.zip` | Quien prefiera no instalar nada: se descomprime y se abre `pdf-editable-app.exe` | Avisa, pero hay que descargarlas a mano |

Hace falta Windows 10 (versión 1703 o posterior) o Windows 11, de 64 bits.

> ⚠️ **Aviso**
>
> Windows SmartScreen puede avisar al abrir la aplicación o su instalador, porque no llevan un certificado comercial de firma. Antes de seguir, puedes [comprobar que la descarga es la original](https://github.com/danimagan/pdf-editable#-comprobar-la-descarga).

### 📄 Convertir

- **Uno, varios o carpetas enteras:** suéltalos en la ventana y pulsa **Convertir**. De `recibo.pdf` sale `recibo-editable.pdf`, en la misma carpeta, y el original no se modifica.
- **Cada línea de texto es un campo** que se puede cambiar, con la misma letra o una parecida.
- **PDF con contraseña:** se convierten si la escribes. Se usa solo en ese PDF, salvo que marques probarla también en los demás protegidos. No se guarda.

### ✏️ Editor de campos

- **Cambia** el texto, la letra, el tamaño, la alineación y los colores.
- **Mueve, estira, copia o borra** campos. Las copias se pueden pegar en otra página del mismo PDF.
- Solo abre PDF convertidos con PDF Editable.

### 🖱️ Menú contextual, segundo plano y terminal

- **«Hacer PDF editable» con el botón derecho**, en los PDF y en las carpetas. Se activa en **Configuración › Aplicación**. En Windows 11 está dentro de «Mostrar más opciones».
- **En segundo plano:** si lo eliges ahí mismo, lo que mandes desde ese menú se convierte sin abrir la ventana. Un icono junto al reloj dice por dónde va y Windows avisa al terminar.
- **Orden `pdf-editable`** para convertir desde la terminal. Para usarla en cualquier carpeta, marca su casilla al instalar. Con `--help` salen todas las opciones.

### 🔒 Seguridad y privacidad

- **Tus documentos no salen del equipo.** La aplicación solo se conecta a internet para buscar versiones nuevas en GitHub y descargarlas si lo pides. La búsqueda automática se puede desactivar.
- **Cada PDF se abre en un proceso aislado**, sin acceso a internet, a tus archivos ni a otros procesos como él. Tiene un [límite conocido](https://github.com/danimagan/pdf-editable#-seguridad): puede copiar lo que hay en la pantalla, aunque no enviarlo por internet.
- **La copia sale limpia:** sin JavaScript, adjuntos ni acciones peligrosas. Otro proceso aislado, que no ha visto el original, lo repasa antes de guardarla.
- **Sin copias ocultas del texto que se edita:** al cambiarlo en el editor de campos y guardar, el de antes desaparece del archivo. El título del documento, los marcadores y las descripciones de las imágenes se conservan.
- **Actualizaciones firmadas:** solo se instalan si coinciden su suma SHA-256 y su firma [minisign](https://github.com/jedisct1/minisign).

### 📏 Límites

- **Escaneados:** todavía no se convierten: la aplicación avisa y no crea ningún archivo. Si solo lo son algunas páginas, esas se quedan como están y se convierte el resto.
- **Tamaño:** 30 páginas por PDF, que se pueden ampliar o quitar en **Configuración**, y 200 MB, que no se pueden cambiar.
- **Lector recomendado:** [Google Chrome](https://www.google.com/chrome/). Las pruebas se hacen con su motor, [PDFium](https://pdfium.googlesource.com/pdfium/); en otros lectores, los campos pueden verse distintos.
- **El párrafo no se recoloca:** si alargas una línea, el texto no pasa a la siguiente.
- **Letras y símbolos sueltos:** alguno puede quedarse fijo, sin poder editarse.
- **Enlaces:** su texto se edita, pero dejan de abrirse. En **Configuración** puedes elegir conservarlos sin editar.
- **PDF firmados digitalmente:** la copia pierde la firma y no vale como documento firmado. El original la conserva.
