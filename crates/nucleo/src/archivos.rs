//! Archivos y carpetas: qué se convierte, cómo se llama el resultado y cómo se escribe sin dejar nada a medias.

use crate::Error;
use std::path::{Path, PathBuf};

/// Lo que se añade al nombre: `recibo.pdf` → `recibo-editable.pdf`.
const SUFIJO: &str = "-editable";

/// Qué hacer si el PDF editable ya existe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SiExiste {
    #[default]
    Dejar,
    Sustituir,
    /// `recibo-editable (2).pdf`
    Numerar,
}

/// `recibo.pdf` → `recibo-editable.pdf`, en la misma carpeta.
pub fn ruta_editable(pdf: &Path) -> PathBuf {
    con_sufijo(pdf, "")
}

fn con_sufijo(pdf: &Path, numero: &str) -> PathBuf {
    let mut nombre = pdf.file_stem().unwrap_or_default().to_os_string();
    nombre.push(SUFIJO);
    nombre.push(numero);
    nombre.push(".pdf");
    pdf.with_file_name(nombre)
}

impl SiExiste {
    /// Dónde se guarda el resultado, o `None` si ya existe y hay que dejarlo como está.
    pub fn destino(self, pdf: &Path) -> Option<PathBuf> {
        let destino = ruta_editable(pdf);
        match self {
            _ if !destino.exists() => Some(destino),
            SiExiste::Dejar => None,
            SiExiste::Sustituir => Some(destino),
            SiExiste::Numerar => (2..).map(|n| con_sufijo(pdf, &format!(" ({n})"))).find(|d| !d.exists()),
        }
    }
}

/// Comprueba que el archivo empieza por la firma de un PDF (en los primeros 1024 bytes, como los lectores).
pub fn es_pdf(datos: &[u8]) -> bool {
    datos[..datos.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
}

/// Un PDF que ha creado esta app: `…-editable.pdf` o `…-editable (2).pdf`.
fn es_resultado(p: &Path) -> bool {
    let Some(n) = p.file_stem().map(|n| n.to_string_lossy()) else { return false };
    let n = match n.rsplit_once(" (") {
        Some((base, num)) if num.strip_suffix(')').is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())) => base,
        _ => &n,
    };
    n.ends_with(SUFIJO)
}

/// Lista los PDF de las rutas dadas (archivos sueltos y carpetas, con subcarpetas si se pide), sin repetir. En las
/// carpetas no entran los `-editable.pdf`: son resultados. Uno elegido a mano, sí.
pub fn expandir(rutas: &[PathBuf], subcarpetas: bool) -> Vec<PathBuf> {
    fn recorrer(dir: &Path, sub: bool, v: &mut Vec<PathBuf>) {
        let Ok(entradas) = std::fs::read_dir(dir) else { return };
        let mut entradas: Vec<_> = entradas.flatten().collect();
        entradas.sort_by_key(|e| e.file_name());
        for e in entradas {
            let p = e.path();
            if p.is_dir() {
                // Los enlaces a carpetas no se siguen: podrían formar un bucle
                if sub && !e.file_type().is_ok_and(|t| t.is_symlink()) {
                    recorrer(&p, sub, v);
                }
            } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) && !es_resultado(&p) {
                v.push(p);
            }
        }
    }
    let mut v = Vec::new();
    for r in rutas {
        if r.is_dir() {
            recorrer(r, subcarpetas, &mut v);
        } else {
            v.push(r.clone());
        }
    }
    let mut vistos = std::collections::HashSet::new();
    v.retain(|p| vistos.insert(p.canonicalize().unwrap_or_else(|_| p.clone())));
    v
}

/// Escribe en `<destino>.part` y lo renombra al terminar: si algo falla, no queda nada a medias.
pub fn escribir_seguro(destino: &Path, datos: &[u8]) -> Result<(), Error> {
    let mut parcial = destino.as_os_str().to_os_string();
    parcial.push(".part");
    let parcial = PathBuf::from(parcial);
    std::fs::write(&parcial, datos).and_then(|()| std::fs::rename(&parcial, destino)).map_err(|e| {
        let _ = std::fs::remove_file(&parcial);
        Error::Escritura(e.kind())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Carpeta vacía para una prueba, que se borra al acabar.
    struct Carpeta(PathBuf);
    impl Carpeta {
        fn nueva(nombre: &str) -> Carpeta {
            let d = std::env::temp_dir().join(format!("pdf-editable-{}-{nombre}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            Carpeta(d)
        }
        fn con(&self, nombre: &str) -> PathBuf {
            let p = self.0.join(nombre);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"%PDF-1.4").unwrap();
            p
        }
    }
    impl Drop for Carpeta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn nombre_del_resultado() {
        assert_eq!(ruta_editable(Path::new("/a/recibo.v2.PDF")), PathBuf::from("/a/recibo.v2-editable.pdf"));
    }

    #[test]
    fn firma_del_pdf_y_no_la_extension() {
        assert!(es_pdf(b"%PDF-1.7\n"));
        assert!(es_pdf(b"basura delante %PDF-1.7"));
        assert!(!es_pdf(b"MZ\x90\0"));
        assert!(!es_pdf(b""));
        let mut lejos = vec![b' '; 2000];
        lejos.extend(b"%PDF-1.7");
        assert!(!es_pdf(&lejos));
    }

    #[test]
    fn carpetas_sin_resultados_ni_otros_archivos() {
        let d = Carpeta::nueva("expandir");
        let (a, b) = (d.con("a.pdf"), d.con("sub/b.PDF"));
        let hecho = d.con("a-editable.pdf");
        d.con("a-editable (2).pdf");
        d.con("foto.jpg");
        assert_eq!(expandir(std::slice::from_ref(&d.0), true), vec![a.clone(), b]);
        assert_eq!(expandir(std::slice::from_ref(&d.0), false), vec![a.clone()]);
        // Elegido a mano entra, y no se repite lo que ya está en la carpeta
        assert_eq!(expandir(&[hecho.clone(), a.clone(), d.0.clone()], false), vec![hecho, a]);
    }

    #[test]
    fn si_ya_existe() {
        let d = Carpeta::nueva("existe");
        let pdf = d.con("a.pdf");
        assert_eq!(SiExiste::Dejar.destino(&pdf), Some(d.0.join("a-editable.pdf")));
        let hecho = d.con("a-editable.pdf");
        assert_eq!(SiExiste::Dejar.destino(&pdf), None);
        assert_eq!(SiExiste::Sustituir.destino(&pdf), Some(hecho));
        d.con("a-editable (2).pdf");
        assert_eq!(SiExiste::Numerar.destino(&pdf), Some(d.0.join("a-editable (3).pdf")));
    }

    #[test]
    fn no_deja_nada_a_medias() {
        let d = Carpeta::nueva("escribir");
        let destino = d.0.join("x-editable.pdf");
        escribir_seguro(&destino, b"hola").unwrap();
        assert_eq!(std::fs::read(&destino).unwrap(), b"hola");
        // El destino es una carpeta: falla y borra el parcial
        let carpeta = d.0.join("y-editable.pdf");
        std::fs::create_dir_all(carpeta.join("dentro")).unwrap();
        assert!(matches!(escribir_seguro(&carpeta, b"hola"), Err(Error::Escritura(_))));
        assert!(!d.0.join("y-editable.pdf.part").exists());
    }
}
