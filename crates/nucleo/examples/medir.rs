//! Convierte los PDF que recibe y solo imprime números: «doc-01 clave=valor…». Los resultados quedan en la carpeta de
//! la variable SALIDA_PRIVADA, como doc-01.pdf, para mirarlos a mano.

#[path = "../tests/lector/mod.rs"]
mod lector;

use nucleo::{Catalogo, Limites, Modelos, Opciones, Reconocedor, buscar_pdfium, cargar_pdfium, convertir_con};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let pdfium = cargar_pdfium(None).expect("PDFium");
    let modelos = buscar_pdfium(None).ok().and_then(|p| Modelos::de_carpeta(&p.with_file_name("ocr")));
    let lector = modelos.and_then(|m| Reconocedor::nuevo(&m)).map(Arc::new);
    let carpetas: Vec<PathBuf> = std::env::var("FUENTES").unwrap_or_default().split(':').map(PathBuf::from).collect();
    let catalogo = Catalogo::leer(&carpetas);
    let salida = std::env::var_os("SALIDA_PRIVADA").map(PathBuf::from);
    // El mensaje de un fallo puede llevar texto del documento: solo se dice dónde ha sido
    std::panic::set_hook(Box::new(|p| {
        if let Some(l) = p.location() {
            let archivo: String = std::path::Path::new(l.file()).file_stem().unwrap_or_default().to_string_lossy().to_lowercase().replace('_', "-");
            println!("total archivo={} linea={}", archivo.chars().take(20).collect::<String>(), l.line());
        }
    }));
    println!("total fuentes={}", catalogo.cuantas());
    for (i, ruta) in std::env::args_os().skip(1).enumerate() {
        let n = i + 1;
        let datos = std::fs::read(&ruta).unwrap_or_default();
        let t = Instant::now();
        let op = Opciones { clave: None, mantener_clave: true, limites: Limites::NINGUNO, enlaces_editables: true };
        // Un fallo del programa en un documento no para los demás
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| convertir_con(&pdfium, &catalogo, &datos, &op, &|| lector.clone())));
        let ms = t.elapsed().as_millis();
        match r {
            Err(_) => println!("doc-{n:02} estado=cierre-inesperado ms={ms}"),
            Ok(Err(e)) => println!("doc-{n:02} estado={} ms={ms}", format!("{e:?}").to_lowercase().replace(['(', ')'], "-")),
            Ok(Ok(c)) => {
                let m = c.motivos;
                println!(
                    "doc-{n:02} estado=ok pag={} leidas={} escaneadas={} campos={} misma={} completados={} fidelidad={:.2} letras={} fijas={} enlace={} tipotres={} sinanchos={} codificacion={} oculto={} aspecto={} simbolos={} otros={} firmas={} activo={} adjuntos={} ms={ms} kbantes={} kbdespues={}",
                    c.paginas, c.reconocidas, c.escaneadas, c.campos, c.campos_misma_letra, c.campos_completados, c.fidelidad * 100.0, c.letras, c.letras_fijas, m.enlace, m.tipo3, m.sin_anchos, m.codificacion, m.oculto, m.aspecto, m.simbolos, m.otros,
                    c.quitado.firmas, c.quitado.activo as u8, c.quitado.adjuntos as u8, datos.len() / 1024, c.pdf.len() / 1024
                );
                // Cuánto se mueve el texto al reescribirlo en Chrome
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lector::reescribir(&pdfium, &c.pdf)));
                for m in r.iter().flatten().filter(|m| [m.izquierda, m.derecha, m.arriba, m.abajo].iter().any(|v| v.abs() > 1.0)) {
                    let z = m.zona;
                    println!("total movido=si doc={n} pag={} ancho={:.0} alto={:.0} izq={:.2} der={:.2} arriba={:.2} abajo={:.2}", m.pagina + 1, z[2] - z[0], z[3] - z[1], m.izquierda, m.derecha, m.arriba, m.abajo);
                }
                match r {
                    Err(_) => println!("total reescribir=no doc={n}"),
                    Ok(v) => {
                        let mas = |f: fn(&lector::Movido) -> f64, x: f64| v.iter().filter(|m| f(m).abs() > x).count();
                        println!(
                            "total reescritos={} doc={n} izq={} der={} dermucho={} vertical={}",
                            v.len(), mas(|m| m.izquierda, 1.0), mas(|m| m.derecha, 1.0), mas(|m| m.derecha, 5.0), mas(|m| m.arriba.abs().max(m.abajo.abs()), 1.0)
                        );
                    }
                }
                if let Some(s) = &salida {
                    let _ = std::fs::write(s.join(format!("doc-{n:02}.pdf")), c.pdf);
                }
            }
        }
    }
}
