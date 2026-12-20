//! Lectura del PDF con PDFium.

use crate::Error;
use lopdf::{Document, LoadOptions};
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// De qué está hecha una página.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pagina {
    /// Tiene texto de verdad.
    Digital,
    /// Solo imágenes: necesita OCR.
    Escaneada,
    Vacia,
}

/// Lo que se sabe de un PDF sin convertirlo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Analisis {
    pub paginas: Vec<Pagina>,
    /// Firmas digitales puestas: el PDF editable no las conserva.
    pub firmas: usize,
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

/// Las bibliotecas PDFium que hay, en este orden: la de la carpeta indicada, la de la variable `PDF_EDITABLE_PDFIUM` y la
/// de la carpeta del ejecutable. Nunca se usa la del sistema: podría ser antigua, sin arreglos de seguridad.
fn bibliotecas(carpeta: Option<&Path>) -> impl Iterator<Item = PathBuf> {
    let indicadas = carpeta.map(Path::to_path_buf).into_iter().chain(std::env::var_os("PDF_EDITABLE_PDFIUM").map(PathBuf::from));
    let propia = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    indicadas.chain(propia).map(|c| Pdfium::pdfium_platform_library_name_at_path(&c)).filter(|r| r.is_file())
}

/// Dónde está PDFium, sin cargarlo.
pub fn buscar_pdfium(carpeta: Option<&Path>) -> Result<PathBuf, Error> {
    bibliotecas(carpeta).next().ok_or(Error::SinPdfium)
}

pub fn cargar_pdfium(carpeta: Option<&Path>) -> Result<Pdfium, Error> {
    bibliotecas(carpeta).find_map(|r| enlazar_pdfium(&r).ok()).ok_or(Error::SinPdfium)
}

/// Carga una biblioteca PDFium por su ruta.
pub fn enlazar_pdfium(biblioteca: &Path) -> Result<Pdfium, Error> {
    match Pdfium::bind_to_library(biblioteca) {
        Ok(b) => Ok(Pdfium::new(b)),
        // Solo se puede enlazar una vez por proceso: se reutiliza
        Err(PdfiumError::PdfiumLibraryBindingsAlreadyInitialized) => Ok(Pdfium::default()),
        Err(_) => Err(Error::SinPdfium),
    }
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
    Ok(Analisis { paginas, firmas: firmas(datos, clave) })
}

/// Una firma siempre va a la vista en el archivo, aunque el PDF esté comprimido o cifrado: sin esa marca, no hace falta
/// leerlo entero otra vez.
fn firmas(datos: &[u8], clave: Option<&str>) -> usize {
    const MARCA: &[u8] = b"/ByteRange";
    if !datos.windows(MARCA.len()).any(|v| v == MARCA) {
        return 0;
    }
    let doc = match clave {
        Some(c) => Document::load_mem_with_options(datos, LoadOptions::with_password(c)),
        None => Document::load_mem(datos),
    };
    doc.map_or(0, |d| crate::limpiar::firmas(&d))
}

pub(crate) fn tipo_de_pagina(p: &PdfPage) -> Pagina {
    let texto = p.text();
    let letras = texto.as_ref().map(|t| t.all().chars().filter(|c| c.is_alphanumeric()).count()).unwrap_or(0);
    let area = p.width().value * p.height().value;
    // Un escaneo puede venir cortado en tiras: se suman todas
    let imagenes: f32 = p
        .objects()
        .iter()
        .filter(|o| o.object_type() == PdfPageObjectType::Image)
        .filter_map(|o| o.bounds().ok())
        .map(|b| b.width().value * b.height().value)
        .sum();
    // Muchos escáneres ponen, invisible, el texto que han reconocido: la página sigue siendo una imagen
    let a_la_vista = || {
        let se_ve = |c: &PdfPageTextChar| !matches!(c.render_mode(), Ok(PdfPageTextRenderMode::Invisible | PdfPageTextRenderMode::InvisibleClipping));
        texto.as_ref().map(|t| t.chars().iter().filter(|c| c.unicode_char().is_some_and(char::is_alphanumeric) && se_ve(c)).take(LETRAS_MINIMAS).count()).unwrap_or(0)
    };
    if imagenes > area * CUBIERTA && (letras < LETRAS_MINIMAS || a_la_vista() < LETRAS_MINIMAS) {
        Pagina::Escaneada
    } else if letras > 0 {
        Pagina::Digital
    } else {
        Pagina::Vacia
    }
}
