//! «PDF Editable» en Windows.
//!
//! Uso: `pdf-editable-app [<pdf | carpeta>...]`, para añadirlos a la lista, o `pdf-editable-app --editar [<pdf>]`, para
//! abrir solo el editor. Si la app ya está abierta, los PDF van a su ventana.

// Sin ventana de consola detrás de la app (en la compilación de depuración se deja, para ver los avisos)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use pdf_editable_app::{Ventana, instancia, principal};
use slint::ComponentHandle;

fn main() -> Result<(), slint::PlatformError> {
    aislado::si_soy_el_aislado();
    let mut args = std::env::args_os().skip(1).peekable();
    if args.next_if(|a| a == "--editar").is_some() {
        return principal::editor_suelto(args.next().map(Into::into));
    }
    // Enteras: la ventana que las reciba puede tener otra carpeta de trabajo
    let rutas: Vec<_> = args.map(|a| std::path::absolute(&a).unwrap_or_else(|_| a.into())).collect();
    let Some(bloqueo) = instancia::arrancar(&rutas) else { return Ok(()) };
    let v = Ventana::new()?;
    let p = principal::preparar(&v, aislado::Taller::nuevo(None));
    p.escuchar_a_windows();
    p.escuchar_a_otras();
    p.anadir(rutas);
    // Sigue mientras quede alguna ventana, aunque sea la de un editor
    let fin = v.run();
    instancia::olvidar();
    drop(bloqueo);
    fin
}
