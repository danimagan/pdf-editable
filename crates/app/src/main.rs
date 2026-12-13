//! «PDF Editable» en Windows. De momento, solo el editor de campos.
//!
//! Uso: `pdf-editable-app [archivo-editable.pdf]`

// Sin ventana de consola detrás de la app (en la compilación de depuración se deja, para ver los avisos)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> Result<(), slint::PlatformError> {
    use slint::ComponentHandle;
    aislado::si_soy_el_aislado();
    let ventana = pdf_editable_app::VentanaEditor::new()?;
    let editor = pdf_editable_app::editor::preparar(&ventana);
    if let Some(ruta) = std::env::args_os().nth(1) {
        editor.abrir(ruta.into());
    }
    ventana.run()
}
