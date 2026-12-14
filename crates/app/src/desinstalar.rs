//! Al desinstalar: quita lo que la app deja en Windows fuera de su carpeta.

use crate::{ajustes, integracion};
use std::path::PathBuf;

/// El menú contextual, la identidad del proceso aislado y los archivos de trabajo. La configuración, solo si se pide.
pub fn quitar(con_configuracion: bool) {
    integracion::quitar_el_mio();
    aislado::quitar_identidad();
    if let Some(c) = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("PDF Editable")) {
        for d in ["aislado", "actualizacion"] {
            let _ = std::fs::remove_dir_all(c.join(d));
        }
        let _ = std::fs::remove_dir(c);
    }
    let Some(c) = ajustes::carpeta() else { return };
    for a in ["instancia", "instancia.bloqueo", "actualizaciones.txt"] {
        let _ = std::fs::remove_file(c.join(a));
    }
    if con_configuracion {
        let _ = std::fs::remove_file(c.join("config.toml"));
    }
    // Solo si se ha quedado vacía: lo que no es de la app no se toca
    let _ = std::fs::remove_dir(c);
}
