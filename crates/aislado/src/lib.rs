//! Los PDF se abren en otro proceso, sin permisos: en Windows, un AppContainer sin red ni archivos, con la memoria
//! limitada y que no puede abrir programas. Si un PDF aprovecha un fallo, no sale de ahí.
//!
//! El programa y el proceso aislado son el mismo ejecutable, llamado de otra forma: su `main` empieza por
//! [`si_soy_el_aislado`]. El programa le pasa los bytes del PDF y recibe el resultado; las fuentes se las da cuando las
//! pide. De lo que llega de vuelta no se fía: lo comprueba antes de usarlo.

mod editor;
mod hijo;
mod mensajes;
mod proceso;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "desarrollo.rs")]
mod sistema;

pub use editor::{Editor, Imagen};
pub use mensajes::Letra;
pub use proceso::{Freno, Proceso};

use nucleo::Error;
use std::path::{Path, PathBuf};

/// Argumento con el que el ejecutable se llama a sí mismo.
const ARGUMENTO: &str = "--aislado";

/// Los dos archivos que necesita el proceso aislado.
#[derive(Debug, Clone)]
pub struct Taller {
    /// El ejecutable que se lanza.
    pub programa: PathBuf,
    /// La biblioteca PDFium.
    pub pdfium: PathBuf,
}

impl Taller {
    /// El propio ejecutable y PDFium, en la carpeta indicada o junto a él.
    pub fn nuevo(pdfium: Option<&Path>) -> Result<Taller, Error> {
        // El proceso aislado trabaja desde otra carpeta: una ruta relativa no le sirve
        let pdfium = std::path::absolute(nucleo::buscar_pdfium(pdfium)?).map_err(|_| Error::SinPdfium)?;
        Ok(Taller { programa: std::env::current_exe().map_err(|_| Error::SinAislar)?, pdfium })
    }
}

/// Lanza el proceso y da sus tuberías sin más, para las pruebas del aislamiento: por dónde se lee y por dónde se escribe.
/// Se cierra al soltar lo primero. Lo último es su número en Windows.
#[doc(hidden)]
pub fn lanzar_en_crudo(t: &Taller) -> Option<(Box<dyn std::any::Any>, std::fs::File, std::fs::File, u32)> {
    let (hijo, canal, _) = sistema::lanzar(t)?;
    let numero = hijo.numero;
    Some((Box::new(hijo), canal.entrada, canal.salida, numero))
}

/// Está abierta la ventana principal. El instalador y el desinstalador lo miran antes de tocar los archivos.
pub const APP_ABIERTA: &str = "pdf-editable-app";
/// Hay un editor suelto abierto o la terminal está convirtiendo: usan los mismos archivos que la app.
pub const EN_USO: &str = "pdf-editable-en-uso";

/// Lo avisa a los demás programas, hasta que este proceso termine.
pub fn avisar(que: &str) {
    sistema::avisar(que);
}

/// Algún proceso lo está avisando.
pub fn avisado(que: &str) -> bool {
    sistema::avisado(que)
}

/// Al desinstalar: quita de Windows la identidad del proceso aislado, con su carpeta.
pub fn quitar_identidad() {
    sistema::quitar_identidad();
}

/// Lo primero de cada `main`: si el ejecutable se ha lanzado como proceso aislado, hace su trabajo y no vuelve.
pub fn si_soy_el_aislado() {
    if std::env::args_os().nth(1).is_some_and(|a| a == ARGUMENTO) {
        hijo::atender();
        std::process::exit(0);
    }
}
