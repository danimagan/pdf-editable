//! «PDF Editable» en Windows.
//!
//! Uso: `pdf-editable-app [--subcarpetas | --sin-subcarpetas] [<pdf | carpeta>...]`, para añadirlos a la lista, o
//! `pdf-editable-app --editar [<pdf>]`, para abrir solo el editor. Si la app ya está abierta, los PDF van a su ventana. Las
//! opciones de las subcarpetas, que usa el menú contextual, mandan sobre la configuración. `--desinstalar [--con-configuracion]` quita de Windows lo que deja la app; lo usa el desinstalador.

// Sin ventana de consola detrás de la app (en la compilación de depuración se deja, para ver los avisos)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use pdf_editable_app::{Ventana, desinstalar, instancia, principal};

fn main() -> Result<(), slint::PlatformError> {
    aislado::si_soy_el_aislado();
    let mut args = std::env::args_os().skip(1).peekable();
    if args.next_if(|a| a == "--desinstalar").is_some() {
        desinstalar::quitar(args.next().is_some_and(|a| a == "--con-configuracion"));
        return Ok(());
    }
    if args.next_if(|a| a == "--editar").is_some() {
        aislado::avisar(aislado::EN_USO);
        return principal::editor_suelto(args.next().map(Into::into));
    }
    let pedido = instancia::Pedido::de_argumentos(args);
    let Some(bloqueo) = instancia::arrancar(&pedido) else { return Ok(()) };
    aislado::avisar(aislado::APP_ABIERTA);
    let v = Ventana::new()?;
    let p = principal::preparar(&v, aislado::Taller::nuevo(None));
    p.escuchar_a_windows();
    p.escuchar_a_otras();
    p.buscar_actualizaciones();
    p.atender(pedido);
    // Sigue mientras quede alguna ventana, aunque sea la de un editor
    let fin = slint::run_event_loop();
    instancia::olvidar();
    drop(bloqueo);
    fin
}
