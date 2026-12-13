//! Pruebas con los documentos inventados de tests/corpus. Necesitan PDFium (herramientas/recursos.sh).

use nucleo::{Error, Limite, Limites, Pagina, analizar, cargar_pdfium};
use std::path::{Path, PathBuf};

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// Una sola prueba: PDFium no admite varios hilos a la vez
#[test]
fn analisis_de_los_documentos_inventados() {
    let plataforma = if cfg!(windows) { "win-x64" } else { "linux-x64" };
    let pdfium = cargar_pdfium(Some(&raiz().join("recursos").join(plataforma))).expect("falta PDFium: herramientas/recursos.sh");
    let leer = |n: &str| std::fs::read(raiz().join("tests/corpus").join(n)).unwrap();
    let digital = |n: usize| vec![Pagina::Digital; n];

    for (nombre, paginas) in [
        ("nomina-es.pdf", digital(1)),
        ("nomina-firmada-es.pdf", digital(1)),
        ("contrato-es.pdf", digital(2)),
        ("rebut-ca.pdf", digital(1)),
        ("rebut-javascript-ca.pdf", digital(1)),
        ("contrato-escaneado-es.pdf", vec![Pagina::Escaneada; 2]),
        ("rebut-escanejat-ca.pdf", vec![Pagina::Escaneada]),
        ("largo-31-paginas-es.pdf", digital(31)),
    ] {
        assert_eq!(analizar(&pdfium, &leer(nombre), None).unwrap().paginas, paginas, "{nombre}");
    }

    // 31 páginas: una más que el límite de fábrica
    assert_eq!(Limites::default().comprobar(1, 31), Err(Error::Limite(Limite::Paginas)));

    // Contraseña: sin ella, con una mala y con la buena
    let protegido = leer("nomina-protegida-es.pdf");
    assert_eq!(analizar(&pdfium, &protegido, None), Err(Error::Protegido));
    assert_eq!(analizar(&pdfium, &protegido, Some("otra")), Err(Error::Protegido));
    assert_eq!(analizar(&pdfium, &protegido, Some("inventada")).unwrap().paginas, digital(1));

    // Un programa con nombre de PDF y un PDF cortado
    assert_eq!(analizar(&pdfium, b"MZ\x90\0esto no es un PDF", None), Err(Error::NoEsPdf));
    assert_eq!(analizar(&pdfium, b"%PDF-1.7\nbasura", None), Err(Error::PdfDanado));
}
