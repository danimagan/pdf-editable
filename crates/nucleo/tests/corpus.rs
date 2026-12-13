//! Pruebas con los documentos inventados de tests/corpus. Necesitan PDFium (herramientas/recursos.sh).

use lopdf::{Document, LoadOptions, Object};
use nucleo::{Catalogo, Error, Limite, Limites, Opciones, Pagina, analizar, cargar_pdfium, convertir};
use std::path::{Path, PathBuf};

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// Una sola prueba: PDFium no admite varios hilos a la vez
#[test]
fn documentos_inventados() {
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
    assert_eq!(analizar(&pdfium, &protegido, Some("otra")), Err(Error::ClaveIncorrecta));
    assert_eq!(analizar(&pdfium, &protegido, Some("inventada")).unwrap().paginas, digital(1));

    // Un programa con nombre de PDF y un PDF cortado
    assert_eq!(analizar(&pdfium, b"MZ\x90\0esto no es un PDF", None), Err(Error::NoEsPdf));
    assert_eq!(analizar(&pdfium, b"%PDF-1.7\nbasura", None), Err(Error::PdfDanado));

    // --- Conversión ---
    let mut carpetas = Catalogo::carpetas_del_sistema();
    carpetas.push("/usr/share/fonts".into());
    let catalogo = Catalogo::leer(&carpetas);
    let op = Opciones { clave: None, mantener_clave: true, limites: Limites::default(), importes_a_la_derecha: false };
    let pasar = |n: &str, op: &Opciones| convertir(&pdfium, &catalogo, &leer(n), op);

    for (nombre, minimo, dentro) in [
        ("nomina-es.pdf", 45, vec!["1.190,98 €", "Persona Inventada Ejemplo", "Antigüedad", "Inscrita en un registro inventado, tomo 0, folio 0, hoja X-00000"]),
        ("contrato-es.pdf", 50, vec!["Primera. Objeto.", "750,00 €", "en la calle Falsa, número 123, en adelante «la parte arrendadora»."]),
        ("rebut-ca.pdf", 40, vec!["Carrer de la Il·lusió, 12, 3r 2a", "Factura de l’aigua", "Càrrec al compte"]),
        ("largo-31-paginas-es.pdf", 31, vec!["Documento inventado de prueba, hoja 31 de 31"]),
    ] {
        let c = pasar(nombre, &Opciones { limites: Limites::NINGUNO, ..op }).unwrap();
        assert!(c.fidelidad > 0.98, "{nombre}: {}", c.fidelidad);
        assert!(c.campos >= minimo, "{nombre}: {} campos", c.campos);
        assert_eq!(c.letras_fijas, c.motivos.enlace, "{nombre}: solo se queda fijo el texto de los enlaces");
        let textos = textos_de_los_campos(&Document::load_mem(&c.pdf).unwrap());
        for t in dentro {
            assert!(textos.iter().any(|x| x == t), "{nombre}: falta «{t}»");
        }
    }

    // Firma digital: se avisa, su recuadro se conserva dibujado y el otro campo del formulario sigue ahí
    let c = pasar("nomina-firmada-es.pdf", &op).unwrap();
    assert_eq!(c.quitado.firmas, 1);
    assert!(c.fidelidad > 0.98);
    let d = Document::load_mem(&c.pdf).unwrap();
    assert!(!d.objects.values().any(|o| o.as_dict().is_ok_and(|d| d.has(b"ByteRange"))));
    let textos = textos_de_los_campos(&d);
    assert!(textos.iter().any(|t| t == "Observaciones de prueba") && !textos.iter().any(|t| t.contains("Firmado digitalmente")));

    // Ni JavaScript, ni acciones que abren programas, ni adjuntos
    let c = pasar("rebut-javascript-ca.pdf", &op).unwrap();
    assert!(c.quitado.activo && c.quitado.adjuntos);
    for resto in [&b"JavaScript"[..], b"Launch", b"EmbeddedFile", b"OpenAction", b"programa-que-no-existe", b"adjunto inventado"] {
        assert!(!c.pdf.windows(resto.len()).any(|v| v == resto), "queda {}", String::from_utf8_lossy(resto));
    }

    // Contraseña: con ella sale protegido igual, o sin ella si se elige; una mala no convierte nada
    let abre = |pdf: &[u8], clave: Option<&str>| analizar(&pdfium, pdf, clave).map(|a| a.paginas.len());
    let con = |clave, mantener_clave| pasar("nomina-protegida-es.pdf", &Opciones { clave, mantener_clave, ..op });
    let igual = con(Some("inventada"), true).unwrap().pdf;
    assert_eq!((abre(&igual, None), abre(&igual, Some("otra"))), (Err(Error::Protegido), Err(Error::ClaveIncorrecta)));
    assert_eq!(abre(&igual, Some("inventada")), Ok(1));
    assert!(Document::load_mem_with_options(&igual, LoadOptions::with_password("inventada")).is_ok());
    assert_eq!(abre(&con(Some("inventada"), false).unwrap().pdf, None), Ok(1));
    assert_eq!(con(None, true).err(), Some(Error::Protegido));
    assert_eq!(con(Some("otra"), true).err(), Some(Error::ClaveIncorrecta));

    assert_eq!(pasar("largo-31-paginas-es.pdf", &op).err(), Some(Error::Limite(Limite::Paginas)));
}

fn textos_de_los_campos(d: &Document) -> Vec<String> {
    let texto = |o: &Object| match o {
        Object::String(b, _) if b.starts_with(&[0xFE, 0xFF]) => {
            String::from_utf16_lossy(&b[2..].chunks(2).map(|p| u16::from_be_bytes([p[0], p[1]])).collect::<Vec<_>>())
        }
        Object::String(b, _) => String::from_utf8_lossy(b).into_owned(),
        _ => String::new(),
    };
    d.objects.values().filter_map(|o| o.as_dict().ok()).filter(|d| d.has(b"FT")).filter_map(|d| Some(texto(d.get(b"V").ok()?))).collect()
}
