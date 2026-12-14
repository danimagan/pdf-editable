//! «PDF Editable»: la app con interfaz.

slint::include_modules!();

pub mod actualizaciones;
pub mod actualizador;
pub mod ajustes;
mod bandeja;
pub mod desinstalar;
pub mod editor;
pub mod instancia;
mod integracion;
pub mod principal;
mod sistema;
mod trabajo;

/// Las carpetas de fuentes de Windows. En desarrollo se puede añadir otra con `PDF_EDITABLE_FUENTES`.
fn carpetas_de_fuentes() -> Vec<std::path::PathBuf> {
    nucleo::Catalogo::carpetas_del_sistema().into_iter().chain(std::env::var_os("PDF_EDITABLE_FUENTES").map(Into::into)).collect()
}
