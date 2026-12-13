//! Lectura del PDF con PDFium.

use crate::Error;
use pdfium_render::prelude::*;
use std::path::{Path, PathBuf};

/// De qué está hecha una página.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pagina {
    /// Tiene texto de verdad.
    Digital,
    /// Solo imágenes: necesita OCR.
    Escaneada,
    Vacia,
}

/// Lo que se sabe de un PDF sin convertirlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analisis {
    pub paginas: Vec<Pagina>,
}

impl Analisis {
    pub fn cuantas(&self, que: Pagina) -> usize {
        self.paginas.iter().filter(|p| **p == que).count()
    }
}

/// Con menos letras que estas, una página cubierta de imágenes es un escaneo (aunque lleve un sello o un número).
const LETRAS_MINIMAS: usize = 20;
/// Parte de la página que tienen que cubrir las imágenes para tomarla por un escaneo.
const CUBIERTA: f32 = 0.5;

/// Carga PDFium buscando la biblioteca en este orden: la carpeta indicada, la variable `PDF_EDITABLE_PDFIUM` y la
/// carpeta del ejecutable. Nunca se usa la del sistema: podría ser antigua, sin arreglos de seguridad.
pub fn cargar_pdfium(carpeta: Option<&Path>) -> Result<Pdfium, Error> {
    let indicadas = carpeta.map(Path::to_path_buf).into_iter().chain(std::env::var_os("PDF_EDITABLE_PDFIUM").map(PathBuf::from));
    let propia = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    for c in indicadas.chain(propia) {
        let ruta = Pdfium::pdfium_platform_library_name_at_path(&c);
        if ruta.is_file() {
            match Pdfium::bind_to_library(&ruta) {
                Ok(b) => return Ok(Pdfium::new(b)),
                // Solo se puede enlazar una vez por proceso: se reutiliza
                Err(PdfiumError::PdfiumLibraryBindingsAlreadyInitialized) => return Ok(Pdfium::default()),
                Err(_) => {}
            }
        }
    }
    Err(Error::SinPdfium)
}

pub(crate) fn abrir<'a>(pdfium: &'a Pdfium, datos: &'a [u8], clave: Option<&'a str>) -> Result<PdfDocument<'a>, Error> {
    if !crate::es_pdf(datos) {
        return Err(Error::NoEsPdf);
    }
    pdfium.load_pdf_from_byte_slice(datos, clave).map_err(|e| match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) if clave.is_some() => Error::ClaveIncorrecta,
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => Error::Protegido,
        _ => Error::PdfDanado,
    })
}

/// Cuenta las páginas y mira de qué está hecha cada una.
pub fn analizar(pdfium: &Pdfium, datos: &[u8], clave: Option<&str>) -> Result<Analisis, Error> {
    let doc = abrir(pdfium, datos, clave)?;
    let paginas = doc.pages().iter().map(|p| tipo_de_pagina(&p)).collect();
    Ok(Analisis { paginas })
}

fn tipo_de_pagina(p: &PdfPage) -> Pagina {
    let letras = p.text().map(|t| t.all().chars().filter(|c| c.is_alphanumeric()).count()).unwrap_or(0);
    let area = p.width().value * p.height().value;
    // Un escaneo puede venir cortado en tiras: se suman todas
    let imagenes: f32 = p
        .objects()
        .iter()
        .filter(|o| o.object_type() == PdfPageObjectType::Image)
        .filter_map(|o| o.bounds().ok())
        .map(|b| b.width().value * b.height().value)
        .sum();
    if letras < LETRAS_MINIMAS && imagenes > area * CUBIERTA {
        Pagina::Escaneada
    } else if letras > 0 {
        Pagina::Digital
    } else {
        Pagina::Vacia
    }
}
