# 📋 Lista de cambios

Las novedades de cada versión de PDF Editable, con la más reciente arriba.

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
