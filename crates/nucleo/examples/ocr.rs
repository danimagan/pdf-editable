//! Mide el reconocimiento con los dos escaneados del corpus: cuántas palabras salen exactamente iguales que en el PDF
//! del que se hicieron, tal cual y con la imagen empeorada.
//!
//!   PDF_EDITABLE_PDFIUM=recursos/linux-x64 cargo run --release -p nucleo --example ocr

use nucleo::{Modelos, Reconocedor};
use pdfium_render::prelude::*;
use std::collections::HashMap;
use std::time::Instant;

fn palabras(t: &str) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    // Los modelos casi nunca distinguen el apóstrofo curvo del recto
    for p in t.replace('’', "'").replace('–', "-").split_whitespace() {
        *m.entry(p.to_string()).or_default() += 1;
    }
    m
}

fn main() {
    let pdfium = nucleo::cargar_pdfium(None).expect("PDFium");
    let lector = Reconocedor::nuevo(&Modelos::de_carpeta("recursos/linux-x64/ocr".as_ref()).expect("recursos")).unwrap();
    for (bueno, escaneado) in [("contrato-es", "contrato-escaneado-es"), ("rebut-ca", "rebut-escanejat-ca")] {
        let abrir = |n: &str| pdfium.load_pdf_from_byte_vec(std::fs::read(format!("tests/corpus/{n}.pdf")).unwrap(), None).unwrap();
        let texto: String = abrir(bueno).pages().iter().map(|p| p.text().unwrap().all() + " ").collect();
        let debe = palabras(&texto);
        let total: usize = debe.values().sum();
        for malo in [false, true] {
            let (mut leido, mut tiempos) = (String::new(), Vec::new());
            for p in abrir(escaneado).pages().iter() {
                let mut im = p.render_with_config(&PdfRenderConfig::new().scale_page_by_factor(200.0 / 72.0)).unwrap().as_image().unwrap().to_rgb8();
                if malo {
                    // Como a 120 puntos por pulgada, y borroso
                    let (w, h) = im.dimensions();
                    im = image::imageops::resize(&im, w * 6 / 10, h * 6 / 10, image::imageops::FilterType::Triangle);
                    im = image::imageops::resize(&image::imageops::blur(&im, 0.6), w, h, image::imageops::FilterType::CatmullRom);
                }
                let t = Instant::now();
                let pagina = lector.reconocer(&im).unwrap();
                tiempos.push(format!("{} ms, {:.2}°, {} renglones", t.elapsed().as_millis(), pagina.grados, pagina.renglones.len()));
                leido += &pagina.renglones.iter().map(|r| r.texto.clone() + " ").collect::<String>();
            }
            let hay = palabras(&leido);
            let bien: usize = debe.iter().map(|(p, n)| *n.min(hay.get(p).unwrap_or(&0))).sum();
            println!("{escaneado} malo={malo}: {:.1} % de {total} palabras · {tiempos:?}", bien as f64 / total as f64 * 100.0);
            let dif = |a: &HashMap<String, usize>, b: &HashMap<String, usize>| a.iter().filter(|(p, n)| b.get(*p).unwrap_or(&0) < n).map(|(p, _)| p.clone()).collect::<Vec<_>>();
            println!("   faltan {:?}\n   sobran {:?}", dif(&debe, &hay), dif(&hay, &debe));
        }
    }
}
