//! Núcleo de «PDF Editable»: PDF → PDF con el texto editable.
//!
//! No sabe nada de la interfaz ni de la red. Nunca escribe en un registro el texto, el título ni el nombre de un
//! documento: los errores solo dicen qué ha pasado.

mod ajustar;
pub mod archivos;
mod aspecto;
mod codigos;
mod completar;
mod contenido;
mod convertir;
mod escribir;
mod escaneado;
mod estandar;
pub mod lector;
mod limpiar;
mod lineas;
mod ocr;
mod parecido;
mod tipografia;

pub use ajustar::{Cambio, Cambios, Editor, LADO_MINIMO, Puesto};
pub use aspecto::{Alineacion, Aspecto, Letra, Rgb};
pub use archivos::{SiExiste, es_pdf, escribir_seguro, expandir, ruta_editable};
pub use convertir::{Convertido, DarReconocedor, Motivos, Opciones, convertir, convertir_con};
pub use ocr::{Modelos, Reconocedor};
pub use limpiar::Quitado;
pub use lector::{Analisis, Pagina, analizar, buscar_pdfium, cargar_pdfium, enlazar_pdfium};
pub use pdfium_render::prelude::Pdfium;
pub use tipografia::{Catalogo, EnEquipo, Lista, Medidas, Prestamista};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Versión del programa.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Error {
    /// No se encuentra la biblioteca PDFium.
    SinPdfium,
    /// El contenido no es un PDF, tenga el nombre que tenga.
    NoEsPdf,
    /// Pide contraseña para abrirse.
    Protegido,
    /// La contraseña dada no lo abre.
    ClaveIncorrecta,
    PdfDanado,
    Cancelado,
    /// El PDF supera uno de los límites de la configuración.
    Limite(Limite),
    /// Solo hay páginas escaneadas y faltan los modelos que reconocen su texto.
    Escaneado,
    /// No hay nada que convertir en campos.
    SinTexto,
    /// El proceso aislado se ha cerrado a medias.
    Detenido,
    /// No se ha podido crear el proceso aislado. Sin él no se abre ningún PDF.
    SinAislar,
    // Los archivos solo los toca la app: estos dos nunca pasan de un proceso a otro. Van los últimos porque, si no, los de
    // detrás cambiarían de número por el camino
    #[serde(skip)]
    Lectura(std::io::ErrorKind),
    #[serde(skip)]
    Escritura(std::io::ErrorKind),
}

/// Qué límite supera un PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Limite {
    Tamano,
    Paginas,
    Tiempo,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::SinPdfium => write!(f, "no se encuentra la biblioteca PDFium"),
            Error::NoEsPdf => write!(f, "no es un PDF"),
            Error::Protegido => write!(f, "el PDF está protegido con contraseña"),
            Error::ClaveIncorrecta => write!(f, "contraseña incorrecta"),
            Error::PdfDanado => write!(f, "el PDF está dañado y no se puede abrir"),
            Error::Lectura(e) => write!(f, "no se puede leer: {e}"),
            Error::Escritura(e) => write!(f, "no se puede escribir: {e}"),
            Error::Cancelado => write!(f, "cancelado"),
            Error::Limite(Limite::Tamano) => write!(f, "el PDF supera el límite de tamaño"),
            Error::Limite(Limite::Paginas) => write!(f, "el PDF supera el límite de páginas"),
            Error::Limite(Limite::Tiempo) => write!(f, "se supera el límite de tiempo"),
            Error::Escaneado => write!(f, "está escaneado, y faltan los archivos que reconocen el texto"),
            Error::SinTexto => write!(f, "no tiene texto que se pueda convertir en campos"),
            Error::Detenido => write!(f, "el PDF ha hecho fallar el proceso que lo lee"),
            Error::SinAislar => write!(f, "no se ha podido crear el proceso aislado y, sin él, no se abre ningún PDF"),
        }
    }
}

impl std::error::Error for Error {}

/// Límites de cada PDF, para que uno enorme o hecho a propósito no se quede con el ordenador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limites {
    pub bytes: Option<u64>,
    pub paginas: Option<usize>,
    pub tiempo: Option<Duration>,
}

impl Default for Limites {
    /// 30 páginas (se cambia o se quita en Configuración), 200 MB y 20 minutos.
    fn default() -> Self {
        Limites { bytes: Some(200 << 20), paginas: Some(30), tiempo: Some(Duration::from_secs(20 * 60)) }
    }
}

impl Limites {
    pub const NINGUNO: Limites = Limites { bytes: None, paginas: None, tiempo: None };

    pub fn comprobar(&self, bytes: u64, paginas: usize) -> Result<(), Error> {
        if self.bytes.is_some_and(|m| bytes > m) {
            return Err(Error::Limite(Limite::Tamano));
        }
        if self.paginas.is_some_and(|m| paginas > m) {
            return Err(Error::Limite(Limite::Paginas));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limite_de_30_paginas_por_defecto() {
        let l = Limites::default();
        assert_eq!(l.comprobar(1, 30), Ok(()));
        assert_eq!(l.comprobar(1, 31), Err(Error::Limite(Limite::Paginas)));
        assert_eq!(l.comprobar((200 << 20) + 1, 1), Err(Error::Limite(Limite::Tamano)));
        assert_eq!(Limites::NINGUNO.comprobar(u64::MAX, usize::MAX), Ok(()));
    }
}
