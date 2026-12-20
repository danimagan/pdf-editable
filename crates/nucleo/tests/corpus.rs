//! Pruebas con los documentos inventados de tests/corpus. Necesitan PDFium (herramientas/recursos.sh).

mod lector;

use lopdf::{Document, LoadOptions, Object};
use nucleo::{Alineacion, Aspecto, Cambio, Catalogo, Editor, Error, Letra, Limite, Limites, Modelos, Opciones, Pagina, Reconocedor, analizar, cargar_pdfium, convertir, convertir_con};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

    // Firmas: solo las puestas, y también con contraseña
    for (nombre, firmas) in [("nomina-firmada-es.pdf", 1), ("nomina-es.pdf", 0), ("rebut-javascript-ca.pdf", 0)] {
        assert_eq!(analizar(&pdfium, &leer(nombre), None).unwrap().firmas, firmas, "{nombre}");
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
    let op = Opciones { clave: None, mantener_clave: true, limites: Limites::default(), enlaces_editables: true };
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
        assert_eq!(c.letras_fijas, 0, "{nombre}: todo el texto se puede editar");
        let d = Document::load_mem(&c.pdf).unwrap();
        comprobar_aspectos(&d, nombre);
        let textos = textos_de_los_campos(&d);
        for t in dentro {
            assert!(textos.iter().any(|x| x == t), "{nombre}: falta «{t}»");
        }
        // Al volver a escribir lo mismo en Chrome, el texto se queda donde estaba. El final de la línea puede variar algo más:
        // un campo no junta unas letras con otras como el original
        let movidos = lector::reescribir(&pdfium, &c.pdf);
        assert_eq!(movidos.len(), c.campos, "{nombre}");
        for m in movidos {
            let quieto = [m.izquierda, m.arriba, m.abajo].iter().all(|v| v.abs() <= 0.75) && m.derecha.abs() <= 1.0 + (m.zona[2] - m.zona[0]) * 0.005;
            assert!(quieto, "{nombre}, página {}, {:.0?}: {:.2} {:.2} {:.2} {:.2}", m.pagina + 1, m.zona, m.izquierda, m.derecha, m.arriba, m.abajo);
        }
    }

    // Enlaces: su texto se edita y dejan de abrir nada, o siguen como estaban si se elige
    let enlaces = |pdf: &[u8]| {
        let d = Document::load_mem(pdf).unwrap();
        d.objects.values().filter(|o| o.as_dict().is_ok_and(|d| d.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Link"))).count()
    };
    let con_enlaces: Vec<&str> = ["nomina-es.pdf", "contrato-es.pdf", "rebut-ca.pdf"].into_iter().filter(|n| enlaces(&leer(n)) > 0).collect();
    assert!(!con_enlaces.is_empty());
    for n in con_enlaces {
        let c = pasar(n, &Opciones { enlaces_editables: false, ..op }).unwrap();
        assert_eq!((enlaces(&c.pdf), c.letras_fijas), (enlaces(&leer(n)), c.motivos.enlace), "{n}");
        assert!(c.motivos.enlace > 0 && c.fidelidad > 0.98, "{n}");
        let d = Document::load_mem(&pasar(n, &op).unwrap().pdf).unwrap();
        for (_, id) in d.get_pages() {
            let notas = d.get_dictionary(id).unwrap().get(b"Annots").unwrap().as_array().unwrap();
            assert!(!notas.iter().any(|o| d.get_dictionary(o.as_reference().unwrap()).unwrap().get(b"Subtype").unwrap().as_name().unwrap() == b"Link"), "{n}");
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

    // Sin nada que editar no hay PDF nuevo: escaneado y sin los modelos, o ya convertido
    assert_eq!(pasar("contrato-escaneado-es.pdf", &op).err(), Some(Error::Escaneado));
    assert_eq!(convertir(&pdfium, &catalogo, &pasar("nomina-es.pdf", &op).unwrap().pdf, &op).err(), Some(Error::SinTexto));
    // Con alguna página escaneada y sin los modelos, se convierte el resto
    let c = convertir(&pdfium, &catalogo, &con_otra_detras(&pdfium, &leer("nomina-es.pdf"), &leer("rebut-escanejat-ca.pdf")), &op).unwrap();
    assert!((c.paginas, c.escaneadas) == (2, 1) && c.campos > 40 && c.fidelidad > 0.98);

    let modelos = Modelos::de_carpeta(&raiz().join("recursos").join(plataforma).join("ocr")).expect("faltan los modelos: herramientas/recursos.sh");
    escaneados(&pdfium, &catalogo, &op, &Arc::new(Reconocedor::nuevo(&modelos).unwrap()), leer);

    let nomina = pasar("nomina-es.pdf", &op).unwrap();
    editor(&pdfium, &nomina);
    copiar(&pdfium, &nomina.pdf);
    letras_sueltas(&pdfium, &catalogo, &op);
    sin_rastro(&pdfium, &catalogo, &op);
    aspectos(&pdfium, &catalogo, &pasar("contrato-es.pdf", &op).unwrap().pdf);

    // Con contraseña, el editor la pide, la comprueba y la mantiene
    assert_eq!(Editor::abrir(&igual, None).err(), Some(Error::Protegido));
    assert_eq!(Editor::abrir(&igual, Some("otra")).err(), Some(Error::ClaveIncorrecta));
    let guardado = Editor::abrir(&igual, Some("inventada")).unwrap().guardar(&BTreeMap::new(), false).unwrap();
    assert_eq!((abre(&guardado, None), abre(&guardado, Some("inventada"))), (Err(Error::Protegido), Ok(1)));
    assert_eq!(Editor::abrir(b"MZ", None).err(), Some(Error::NoEsPdf));

    // Lo que otro programa haya añadido después de convertir se conserva al guardar, salvo que se pida limpiarlo
    let mut d = Document::load_mem(&pasar("nomina-es.pdf", &op).unwrap().pdf).unwrap();
    let adjunto = d.add_object(lopdf::Stream::new(lopdf::dictionary! { "Type" => "EmbeddedFile" }, b"adjunto inventado".to_vec()));
    let ficha = lopdf::dictionary! { "Type" => "Filespec", "F" => lopdf::Object::string_literal("a.txt"), "EF" => lopdf::dictionary! { "F" => adjunto } };
    let c = d.catalog_mut().unwrap();
    c.set("OpenAction", lopdf::dictionary! { "S" => "JavaScript", "JS" => lopdf::Object::string_literal("app.alert(1)") });
    c.set("Names", lopdf::dictionary! { "EmbeddedFiles" => lopdf::dictionary! { "Names" => vec![lopdf::Object::string_literal("a.txt"), ficha.into()] } });
    let mut sucio = Vec::new();
    d.save_to(&mut sucio).unwrap();
    let e = Editor::abrir(&sucio, None).unwrap();
    for limpio in [false, true] {
        let pdf = e.guardar(&BTreeMap::new(), limpio).unwrap();
        for resto in [&b"JavaScript"[..], b"OpenAction", b"EmbeddedFile", b"adjunto inventado"] {
            assert_eq!(pdf.windows(resto.len()).any(|v| v == resto), !limpio, "{}", String::from_utf8_lossy(resto));
        }
        assert_eq!(Editor::abrir(&pdf, None).unwrap().campos, e.campos);
    }
    assert!(Editor::abrir(&leer("nomina-es.pdf"), None).unwrap().campos.is_empty());
}

/// Los escaneados se leen y cada renglón sale como un campo, sin cambiar lo que se ve.
fn escaneados(pdfium: &nucleo::Pdfium, catalogo: &Catalogo, op: &Opciones, lector: &Arc<Reconocedor>, leer: impl Fn(&str) -> Vec<u8>) {
    use lopdf::{Stream, dictionary};
    let pasar = |pdf: &[u8]| convertir_con(pdfium, catalogo, pdf, op, &|| Some(lector.clone())).unwrap();
    for (nombre, paginas, minimo, dentro) in [
        ("contrato-escaneado-es.pdf", 2, 30, vec!["dentro de los siete primeros días de cada mes en la cuenta ES00 0000 0000 0000 0000 0000.", "Persona Arrendadora Inventada"]),
        ("rebut-escanejat-ca.pdf", 1, 40, vec!["Persona Inventada d’Exemple", "53,05 €", "Cànon de l’aigua", "Lectura anterior"]),
    ] {
        let original = leer(nombre);
        let c = pasar(&original);
        assert_eq!((c.paginas, c.reconocidas, c.escaneadas), (paginas, paginas, 0), "{nombre}");
        let textos = textos_de_los_campos(&Document::load_mem(&c.pdf).unwrap());
        assert!(c.campos >= minimo && textos.len() == c.campos, "{nombre}: {} campos", c.campos);
        for t in dentro {
            assert!(textos.iter().any(|x| x == t), "{nombre}: falta «{t}» en {textos:#?}");
        }
        assert!(cambio(pdfium, &original, &c.pdf) < 0.05, "{nombre}: cambia {}", cambio(pdfium, &original, &c.pdf));
        let movidos = lector::reescribir(pdfium, &c.pdf);
        let lejos = movidos.iter().filter(|m| m.izquierda.abs() > 1.5 || m.arriba.abs() > 2.5 || m.abajo.abs() > 2.5).count();
        assert!(movidos.len() >= minimo && lejos * 10 <= movidos.len(), "{nombre}: {lejos} de {} campos se mueven", movidos.len());
    }

    // El editor: moverlo se lleva las letras del papel; cambiar el texto o borrarlo las hace desaparecer del archivo
    let recibo = pasar(&leer("rebut-escanejat-ca.pdf"));
    let e = Editor::abrir(&recibo.pdf, None).unwrap();
    assert_eq!(e.campos.len(), recibo.campos);
    let p = e.campos.iter().find(|p| p.aspecto.texto == "Persona Inventada d’Exemple").unwrap();
    let fotos = |pdf: &[u8]| Document::load_mem(pdf).unwrap().objects.values().filter(|o| o.as_stream().is_ok_and(|s| s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Image"))).count();
    let total = fotos(&recibo.pdf);
    let z = p.zona;
    let sitio = [z[0], z[1] + 400.0, z[2], z[3] + 400.0];
    let aspecto = Aspecto { texto: "Una altra persona".into(), ..p.aspecto.clone() };
    for (cambio, fotos_que_quedan) in [(Cambio::mover(sitio), total), (e.a_aspecto(p.id, None, aspecto).unwrap(), total - 1), (Cambio::borrar(), total - 1)] {
        for limpio in [false, true] {
            let pdf = e.guardar(&BTreeMap::from([(p.id, cambio.clone())]), limpio).unwrap();
            assert_eq!(fotos(&pdf), fotos_que_quedan);
        }
    }
    let oscuro = |z: [f64; 4], c: Cambio| {
        let im = e.dibujar(pdfium, &BTreeMap::from([(p.id, c)]), 0, 2.0).unwrap();
        let z = z.map(|v| (v * 2.0) as u32);
        (z[1]..z[3]).flat_map(|y| (z[0]..z[2]).map(move |x| (x, y))).filter(|(x, y)| im.get_pixel(*x, *y)[1] < 128).count()
    };
    let aqui = oscuro(z, Cambio::mover(z));
    assert!(aqui > 300 && oscuro(z, Cambio::mover(sitio)) == 0 && oscuro(sitio, Cambio::mover(sitio)).abs_diff(aqui) * 10 < aqui);

    // Las digitales y las escaneadas, en el mismo documento
    let c = pasar(&con_otra_detras(pdfium, &leer("nomina-es.pdf"), &leer("rebut-escanejat-ca.pdf")));
    assert!((c.paginas, c.reconocidas, c.escaneadas) == (2, 1, 0) && c.campos > 85 && c.fidelidad > 0.98, "{} campos", c.campos);

    // Una hoja girada, con el texto invisible que ponen los escáneres, una nota y una firma digital
    let mut d = Document::load_mem(&leer("rebut-escanejat-ca.pdf")).unwrap();
    let hoja = d.page_iter().next().unwrap();
    let fuente = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let antes = d.add_object(Stream::new(dictionary! {}, b"q 0 1 -1 0 842 0 cm\n".to_vec()));
    let despues = d.add_object(Stream::new(dictionary! {}, format!("\nBT /Oculta 10 Tf 3 Tr 100 100 Td ({}) Tj ET Q", "texto secreto del escaner ".repeat(8)).into_bytes()));
    let mut recursos = {
        let (directo, refs) = d.get_page_resources(hoja).unwrap();
        directo.cloned().unwrap_or_else(|| d.get_dictionary(refs[0]).unwrap().clone())
    };
    recursos.set("Font", dictionary! { "Oculta" => fuente });
    let mut contenido = vec![Object::from(antes)];
    contenido.extend(d.get_page_contents(hoja).into_iter().map(Object::from));
    contenido.push(despues.into());
    // Las dos se ven arriba a la derecha de un hueco: un cuadro de 20 de ancho y 60 de alto en la hoja sin girar
    let mut cuadro = |color: &str| d.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 20.into(), 60.into()] }, format!("{color} rg 0 0 20 30 re f").into_bytes()));
    let (rojo, azul) = (cuadro("1 0 0"), cuadro("0 0 1"));
    let nota = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Stamp", "F" => 4, "Rect" => vec![700.into(), 400.into(), 720.into(), 460.into()], "AP" => dictionary! { "N" => rojo } });
    let firma = d.add_object(dictionary! { "Type" => "Sig", "Filter" => "Adobe.PPKLite", "ByteRange" => vec![0.into(), 0.into(), 0.into(), 0.into()], "Contents" => Object::string_literal("firma") });
    let recuadro = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig", "T" => Object::string_literal("firma"), "V" => firma, "F" => 4, "Rect" => vec![740.into(), 400.into(), 760.into(), 460.into()], "AP" => dictionary! { "N" => azul } });
    let h = d.get_dictionary_mut(hoja).unwrap();
    h.set("Contents", contenido);
    h.set("Resources", recursos);
    h.set("MediaBox", vec![0.into(), 0.into(), 842.into(), 595.into()]);
    h.set("Rotate", 90);
    h.set("Annots", vec![nota.into(), recuadro.into()]);
    let formulario = d.add_object(dictionary! { "Fields" => vec![recuadro.into()] });
    d.catalog_mut().unwrap().set("AcroForm", formulario);
    let mut girado = Vec::new();
    d.save_to(&mut girado).unwrap();
    assert_eq!(analizar(pdfium, &girado, None).unwrap().paginas, [Pagina::Escaneada]);
    let c = pasar(&girado);
    if let Ok(carpeta) = std::env::var("CAPTURAS") {
        std::fs::write(Path::new(&carpeta).join("girado.pdf"), &girado).unwrap();
        std::fs::write(Path::new(&carpeta).join("girado-editable.pdf"), &c.pdf).unwrap();
    }
    assert!(c.reconocidas == 1 && c.campos >= 40 && c.quitado.firmas == 1);
    assert!(cambio(pdfium, &girado, &c.pdf) < 0.05, "cambia {}", cambio(pdfium, &girado, &c.pdf));
    let d = Document::load_mem(&c.pdf).unwrap();
    assert!(d.get_dictionary(d.page_iter().next().unwrap()).unwrap().get(b"Annots").unwrap().as_array().unwrap().len() == c.campos + 1);
    for o in d.objects.values() {
        let dicho = match o {
            Object::Stream(s) => s.decompressed_content().unwrap_or_else(|_| s.content.clone()),
            o => format!("{o:?}").into_bytes(),
        };
        assert!(!dicho.windows(7).any(|v| v == b"secreto"), "queda el texto invisible");
    }
}

/// Cuánta tinta falta o sobra, en la peor página. No se comparan punto por punto porque lo torcido sale derecho.
fn cambio(pdfium: &nucleo::Pdfium, uno: &[u8], otro: &[u8]) -> f64 {
    use pdfium_render::prelude::PdfRenderConfig;
    let hojas = |pdf: &[u8]| -> Vec<image::RgbImage> {
        let d = pdfium.load_pdf_from_byte_slice(pdf, None).unwrap();
        d.pages().iter().map(|p| p.render_with_config(&PdfRenderConfig::new().scale_page_by_factor(1.5)).unwrap().as_image().unwrap().into_rgb8()).collect()
    };
    hojas(uno).iter().zip(&hojas(otro)).map(|(a, b)| {
        assert_eq!(a.dimensions(), b.dimensions());
        // Los cuadros de color, que son la nota y la firma, en su sitio exacto
        for canal in [0, 2] {
            let puro = |im: &image::RgbImage| im.enumerate_pixels().filter(|(_, _, p)| (0..3).all(|i| if i == canal { p.0[i] > 250 } else { p.0[i] < 5 })).map(|(x, y, _)| (x, y)).collect::<Vec<_>>();
            assert_eq!(puro(a), puro(b), "se mueve la nota o la firma");
        }
        let tinta = |im: &image::RgbImage| im.pixels().filter(|p| p.0[1] < 128).count() as f64;
        (tinta(a) - tinta(b)).abs() / tinta(a)
    }).fold(0.0, f64::max)
}

/// Las páginas de un PDF y, detrás, las de otro.
fn con_otra_detras(pdfium: &nucleo::Pdfium, uno: &[u8], otro: &[u8]) -> Vec<u8> {
    let mut d = pdfium.load_pdf_from_byte_slice(uno, None).unwrap();
    let o = pdfium.load_pdf_from_byte_slice(otro, None).unwrap();
    d.pages_mut().append(&o).unwrap();
    d.save_to_bytes().unwrap()
}

/// Letras que antes se quedaban fijas.
fn letras_sueltas(pdfium: &nucleo::Pdfium, catalogo: &Catalogo, op: &Opciones) {
    let hecho = |ordenes: String, enlaces: Vec<Object>| {
        let mut d = Document::with_version("1.5");
        let paginas = d.new_object_id();
        let fuente = d.add_object(lopdf::dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
        let contenido = d.add_object(lopdf::Stream::new(lopdf::dictionary! {}, ordenes.into_bytes()));
        let fuentes = lopdf::dictionary! { "F1" => fuente };
        let recursos = lopdf::dictionary! { "Font" => fuentes };
        let hoja = d.add_object(lopdf::dictionary! { "Type" => "Page", "Parent" => paginas, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => contenido, "Annots" => enlaces, "Resources" => recursos });
        d.objects.insert(paginas, lopdf::dictionary! { "Type" => "Pages", "Kids" => vec![hoja.into()], "Count" => 1 }.into());
        let raiz = d.add_object(lopdf::dictionary! { "Type" => "Catalog", "Pages" => paginas });
        d.trailer.set("Root", raiz);
        let mut pdf = Vec::new();
        d.save_to(&mut pdf).unwrap();
        convertir(pdfium, catalogo, &pdf, op).unwrap()
    };
    // Enlaces con el subrayado dibujado como una línea muy fina, a distintas alturas del píxel
    let alturas: Vec<f64> = (0..20).map(|i| 700.0 - i as f64 * 23.37).collect();
    let texto = |y: f64| format!("BT /F1 9 Tf 0 0 1 rg 60 {y:.3} Td (https://www.example.com/pagina) Tj ET\n0 0 1 RG 0.303 w 60 {0:.3} m 178 {0:.3} l S\n", y - 0.83);
    let enlace = |y: &f64| lopdf::dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => vec![59.into(), Object::Real(y - 2.0), 195.into(), Object::Real(y + 8.0)] }.into();
    let c = hecho(alturas.iter().map(|y| texto(*y)).collect(), alturas.iter().map(enlace).collect());
    assert_eq!((c.campos, c.letras_fijas), (20, 0), "{:?}", c.motivos);

    // Una línea que lleva aparte lo que hay que leer: PDFium no da sus letras
    let c = hecho("BT /F1 12 Tf 60 700 Td (Primera) Tj ET\n/Span <</ActualText (Otra cosa)>> BDC BT /F1 12 Tf 60 650 Td (Texto inventado) Tj ET EMC\n".into(), vec![]);
    let d = Document::load_mem(&c.pdf).unwrap();
    assert_eq!((c.letras_fijas, textos_de_los_campos(&d)), (0, vec!["Primera".to_string(), "Texto inventado".into()]), "{:?}", c.motivos);
}

/// Ni contenido activo escrito de forma rara, ni adjuntos, ni copias ocultas del texto que se edita.
fn sin_rastro(pdfium: &nucleo::Pdfium, catalogo: &Catalogo, op: &Opciones) {
    use lopdf::{Stream, decode_text_string, dictionary};
    let cadena = Object::string_literal;
    let mut d = Document::with_version("1.7");
    let paginas = d.new_object_id();
    let fuente = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let caja = || vec![0.into(), 0.into(), 400.into(), 40.into()];
    let forma = |d: &mut Document, t: &str| d.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => caja(), "PieceInfo" => cadena("secreto del programa"), "Resources" => dictionary! { "Font" => dictionary! { "F1" => fuente } } }, t.as_bytes().to_vec()));
    let editada = forma(&mut d, "BT /F1 12 Tf 5 5 Td (Secreto en un dibujo) Tj ET");
    let intacta = forma(&mut d, "0 0 1 rg 0 0 50 10 re f");
    let aparte = d.add_object(dictionary! { "ActualText" => cadena("secreto en las propiedades") });
    // Los recursos se heredan y la segunda página, que no usa el dibujo, también lo nombra
    let recursos = d.add_object(dictionary! { "Font" => dictionary! { "F1" => fuente, "EF" => fuente }, "XObject" => dictionary! { "X1" => editada, "X2" => intacta }, "Properties" => dictionary! { "P1" => aparte } });
    let uno = d.add_object(Stream::new(dictionary! {}, b"q 1 0 0 1 50 700 cm /X1 Do Q q 1 0 0 1 50 600 cm /X2 Do Q\n\
        /Span <</ActualText (secreto en la orden) /MCID 0>> BDC BT /F1 12 Tf 50 650 Td (Primera linea) Tj ET EMC\n\
        /Span /P1 BDC BT /EF 12 Tf 50 620 Td (Segunda linea) Tj ET EMC\n".to_vec()));
    let dos = d.add_object(Stream::new(dictionary! {}, b"BT /F1 12 Tf 50 700 Td (Otra hoja) Tj ET".to_vec()));

    let secreto = |d: &mut Document, t: &str| d.add_object(Stream::new(dictionary! { "Type" => "EmbeddedFile" }, t.as_bytes().to_vec()));
    let (a, b) = (secreto(&mut d, "secreto adjunto en una nota"), secreto(&mut d, "secreto adjunto en la hoja"));
    let ficha = |a: lopdf::ObjectId| dictionary! { "Type" => "Filespec", "F" => Object::string_literal("a.txt"), "EF" => dictionary! { "F" => a } };
    let nota = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "FileAttachment", "Rect" => caja(), "FS" => ficha(a) });
    let globo = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Popup", "Rect" => caja(), "Parent" => nota });
    // El nombre de la acción, en otro objeto; y una que se hace pasar por parte de la estructura
    let (js, lanzar) = (d.add_object(Object::Name(b"JavaScript".to_vec())), d.add_object(Object::Name(b"Launch".to_vec())));
    let boton = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => caja(), "A" => dictionary! { "S" => lanzar, "F" => cadena("programa-secreto.exe") } });
    let falsa = dictionary! { "Type" => "StructElem", "S" => "JavaScript", "JS" => cadena("secreto(1)") };
    let disfrazada = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => caja(), "A" => falsa });
    let hojas: Vec<Object> = [uno, dos].into_iter().map(|c| {
        let notas: Vec<Object> = if c == uno { vec![nota.into(), globo.into(), boton.into(), disfrazada.into()] } else { vec![] };
        d.add_object(dictionary! { "Type" => "Page", "Parent" => paginas, "Contents" => c, "Annots" => notas, "AF" => vec![ficha(b).into()], "Thumb" => cadena("miniatura secreta") }).into()
    }).collect();
    let pagina = hojas[0].clone();
    d.objects.insert(paginas, dictionary! { "Type" => "Pages", "Kids" => hojas, "Count" => 2, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Resources" => recursos }.into());
    let figura = d.add_object(dictionary! { "Type" => "StructElem", "S" => "Figure", "Alt" => cadena("Un dibujo azul") });
    let estructura = d.add_object(dictionary! { "Type" => "StructTreeRoot", "K" => vec![dictionary! { "Type" => "StructElem", "S" => "P", "Pg" => pagina.clone(), "ActualText" => cadena("secreto en la estructura"), "K" => 0 }.into(), figura.into()] });
    let apertura = dictionary! { "S" => "GoTo", "D" => vec![pagina, "Fit".into()], "Next" => vec![dictionary! { "S" => js, "JS" => cadena("secreto(2)") }.into(), dictionary! { "S" => "URI", "URI" => cadena("https://secreto.example.com") }.into()] };
    let raiz = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => paginas, "StructTreeRoot" => estructura, "OpenAction" => apertura });
    d.trailer.set("Root", raiz);
    let mut pdf = Vec::new();
    d.save_to(&mut pdf).unwrap();

    // Todo lo que hay en un PDF, descomprimido
    let rastros = |pdf: &[u8], que: &str| -> Vec<String> {
        let d = Document::load_mem(pdf).unwrap();
        fn mirar(o: &Object, que: &str, v: &mut Vec<String>) {
            let mut texto = |t: String| if t.to_lowercase().contains(que) { v.push(t) };
            match o {
                Object::String(s, _) => {
                    texto(String::from_utf8_lossy(s).into_owned());
                    texto(decode_text_string(o).unwrap_or_default());
                }
                Object::Name(n) => texto(String::from_utf8_lossy(n).into_owned()),
                Object::Array(a) => a.iter().for_each(|o| mirar(o, que, v)),
                Object::Dictionary(d) => d.iter().for_each(|(_, o)| mirar(o, que, v)),
                Object::Stream(s) => {
                    texto(String::from_utf8_lossy(&s.decompressed_content().unwrap_or_else(|_| s.content.clone())).into_owned());
                    s.dict.iter().for_each(|(_, o)| mirar(o, que, v));
                }
                _ => {}
            }
        }
        let mut v = Vec::new();
        d.objects.values().for_each(|o| mirar(o, que, &mut v));
        v
    };
    assert!(rastros(&pdf, "secret").len() > 12);
    let c = convertir(pdfium, catalogo, &pdf, op).unwrap();
    assert!(c.quitado.activo && c.quitado.adjuntos && c.letras_fijas == 0 && c.fidelidad > 0.98, "{:?} {}", c.quitado, c.fidelidad);
    let textos = textos_de_los_campos(&Document::load_mem(&c.pdf).unwrap());
    assert_eq!(textos.len(), 4, "{textos:?}");
    // Solo queda el texto del propio campo
    let quedan: Vec<String> = rastros(&c.pdf, "secret").into_iter().filter(|t| t != "Secreto en un dibujo").collect();
    assert!(quedan.is_empty(), "{quedan:#?}");
    assert!(rastros(&c.pdf, "javascript").is_empty() && rastros(&c.pdf, "launch").is_empty());
    assert_eq!(rastros(&c.pdf, "un dibujo azul").len(), 2, "la descripción de una imagen se conserva");

    // Al cambiar un campo en el editor, lo de antes desaparece, también de los convertidos por una versión anterior
    let mut d = Document::load_mem(&c.pdf).unwrap();
    for o in d.objects.values_mut() {
        if let Ok(o) = o.as_dict_mut() && o.has(b"FT") {
            o.set("DV", o.get(b"V").unwrap().clone());
        }
    }
    let mut viejo = Vec::new();
    d.save_to(&mut viejo).unwrap();
    let e = Editor::abrir(&viejo, None).unwrap();
    let p = e.campos.iter().find(|p| p.aspecto.texto == "Secreto en un dibujo").unwrap();
    let cambio = e.a_aspecto(p.id, None, Aspecto { texto: "Otro".into(), ..p.aspecto.clone() }).unwrap();
    for limpio in [false, true] {
        let pdf = e.guardar(&BTreeMap::from([(p.id, cambio.clone())]), limpio).unwrap();
        assert!(rastros(&pdf, "secret").is_empty(), "{:?}", rastros(&pdf, "secret"));
        assert!(textos_de_los_campos(&Document::load_mem(&pdf).unwrap()).contains(&"Otro".to_string()));
    }
}

/// Mover, cambiar de tamaño y borrar campos: se comprueba en el dibujo de la página.
fn editor(pdfium: &nucleo::Pdfium, c: &nucleo::Convertido) {
    const ESCALA: f32 = 2.0;
    let e = Editor::abrir(&c.pdf, None).unwrap();
    assert_eq!(e.campos.len(), c.campos);
    let dibujar = |cambios: &[(u32, Cambio)]| e.dibujar(pdfium, &cambios.iter().cloned().collect(), 0, ESCALA).unwrap();
    let antes = dibujar(&[]);
    assert_eq!((antes.width(), antes.height()), ((e.paginas()[0].0 * 2.0).round() as u32, (e.paginas()[0].1 * 2.0).round() as u32));
    // Tinta en una zona; se compara así porque las letras pueden caer en otra parte del píxel
    let tinta = |im: &image::RgbImage, z: [f64; 4]| {
        let z = z.map(|v| (v * ESCALA as f64) as u32);
        (z[1]..z[3]).flat_map(|y| (z[0]..z[2]).map(move |x| (x, y))).map(|(x, y)| 255 - im.get_pixel(x, y)[1] as usize).sum::<usize>()
    };
    let campo = |t: &str| e.campos.iter().find(|p| p.aspecto.texto == t).unwrap_or_else(|| panic!("falta «{t}»"));
    let [normal, derecha] = ["Persona Inventada Ejemplo", "1.234,50"].map(campo);
    let vertical = campo("Inscrita en un registro inventado, tomo 0, folio 0, hoja X-00000");
    assert!(derecha.aspecto.alineacion == Alineacion::Derecha && normal.aspecto.alineacion == Alineacion::Izquierda && vertical.zona[3] - vertical.zona[1] > vertical.zona[2] - vertical.zona[0]);

    for p in [normal, derecha, vertical] {
        let z = p.zona;
        let entera = tinta(&antes, z);
        assert!(entera > 1000);

        // Borrado: su sitio queda vacío
        let borrado = dibujar(&[(p.id, Cambio::borrar())]);
        assert!(tinta(&borrado, z) * 20 < entera, "{}", p.aspecto.texto);

        // Movido a una parte vacía de la hoja: deja su sitio y se ve igual en el nuevo
        let (dx, dy) = (60.0 - z[0], 560.0 - z[1]);
        let destino = [z[0] + dx, z[1] + dy, z[2] + dx, z[3] + dy];
        if destino[3] < 780.0 {
            let movido = dibujar(&[(p.id, Cambio::mover(destino))]);
            let d = tinta(&movido, destino);
            assert!(tinta(&movido, z) * 20 < entera && d.abs_diff(entera) * 20 < entera, "{}: {d} de {entera}", p.aspecto.texto);
        }

        // Más grande: el texto no se estira ni cambia de sitio
        let girado = std::ptr::eq(p, vertical);
        let grande = if girado { [z[0] - 4.0, z[1] - 20.0, z[2] + 4.0, z[3]] } else if p.aspecto.alineacion == Alineacion::Derecha { [z[0] - 20.0, z[1] - 3.0, z[2], z[3] + 3.0] } else { [z[0], z[1] - 3.0, z[2] + 20.0, z[3] + 3.0] };
        let im = dibujar(&[(p.id, Cambio::mover(grande))]);
        let cambian = antes.pixels().zip(im.pixels()).filter(|(a, b)| a[1].abs_diff(b[1]) > 96).count();
        assert!(cambian < 40, "{}: {cambian} píxeles", p.aspecto.texto);
    }

    // Guardado: un campo menos, el movido en su zona nueva y los demás igual
    let nueva = [60.0, 560.0, 260.0, 574.0];
    let pdf = e.guardar(&BTreeMap::from([(normal.id, Cambio::mover(nueva)), (derecha.id, Cambio::borrar())]), false).unwrap();
    let f = Editor::abrir(&pdf, None).unwrap();
    assert_eq!(f.campos.len(), e.campos.len() - 1);
    assert!(f.campos.iter().all(|p| p.id != derecha.id));
    let z = f.campos.iter().find(|p| p.id == normal.id).unwrap().zona;
    assert!(z.iter().zip(nueva).all(|(a, b)| (a - b).abs() < 0.01), "{z:?}");
    let d = Document::load_mem(&pdf).unwrap();
    let form = d.get_dictionary(d.catalog().unwrap().get(b"AcroForm").unwrap().as_reference().unwrap()).unwrap();
    assert_eq!(form.get(b"Fields").unwrap().as_array().unwrap().len(), f.campos.len());
}

/// Copiar campos en la misma página y en otra girada: se ven igual, y cada copia es un campo aparte.
fn copiar(pdfium: &nucleo::Pdfium, pdf: &[u8]) {
    // Detrás, una página vacía y girada
    let mut d = Document::load_mem(pdf).unwrap();
    let paginas = d.catalog().unwrap().get(b"Pages").unwrap().as_reference().unwrap();
    let hoja = d.add_object(lopdf::dictionary! { "Type" => "Page", "Parent" => paginas, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Rotate" => 90 });
    let p = d.get_dictionary_mut(paginas).unwrap();
    p.get_mut(b"Kids").unwrap().as_array_mut().unwrap().push(hoja.into());
    p.set("Count", 2);
    let mut dos = Vec::new();
    d.save_to(&mut dos).unwrap();

    let mut e = Editor::abrir(&dos, None).unwrap();
    let cuantos = e.campos.len();
    let buscar = |e: &Editor, t: &str| e.campos.iter().find(|p| p.aspecto.texto == t).unwrap_or_else(|| panic!("falta «{t}»")).clone();
    let tinta = |im: &image::RgbImage, z: [f64; 4]| {
        let z = z.map(|v| (v * 2.0) as u32);
        (z[1]..z[3]).flat_map(|y| (z[0]..z[2]).map(move |x| (x, y))).map(|(x, y)| 255 - im.get_pixel(x, y)[1] as usize).sum::<usize>()
    };
    let normal = buscar(&e, "Persona Inventada Ejemplo");
    let entera = tinta(&e.dibujar(pdfium, &BTreeMap::new(), 0, 2.0).unwrap(), normal.zona);

    // Sin su cambio, la copia no está
    let (copia, cambio) = e.copiar(normal.id, None, 0).unwrap();
    assert!(copia.nuevo && copia.id != normal.id && e.campos.len() == cuantos + 1);
    assert_eq!(Editor::abrir(&e.guardar(&BTreeMap::new(), false).unwrap(), None).unwrap().campos.len(), cuantos);

    // En la misma página, en otro sitio: se ven las dos, y el original no cambia aunque se borre la copia o al revés
    let (w, h) = (normal.zona[2] - normal.zona[0], normal.zona[3] - normal.zona[1]);
    let destino = [60.0, 560.0, 60.0 + w, 560.0 + h];
    let mut cambios = BTreeMap::from([(copia.id, Cambio { zona: Some(destino), ..cambio })]);
    let im = e.dibujar(pdfium, &cambios, 0, 2.0).unwrap();
    for z in [normal.zona, destino] {
        assert!(tinta(&im, z).abs_diff(entera) * 20 < entera, "{} de {entera}", tinta(&im, z));
    }
    cambios.insert(normal.id, Cambio::borrar());
    let im = e.dibujar(pdfium, &cambios, 0, 2.0).unwrap();
    assert!(tinta(&im, normal.zona) * 20 < entera && tinta(&im, destino).abs_diff(entera) * 20 < entera);
    cambios.remove(&normal.id);

    // Una copia de la copia, con otro texto, en la página girada: se ve derecha
    let otro = Aspecto { texto: "Copia inventada".into(), ..copia.aspecto.clone() };
    let con_texto = e.a_aspecto(copia.id, cambios.get(&copia.id), otro).unwrap();
    let (girada, cambio) = e.copiar(copia.id, Some(&con_texto), 1).unwrap();
    assert_eq!((girada.pagina, cambio.zona), (1, con_texto.zona));
    cambios.insert(girada.id, cambio);
    let im = e.dibujar(pdfium, &cambios, 1, 2.0).unwrap();
    assert!(im.width() > im.height() && tinta(&im, destino) > 1000 && tinta(&im, destino) == tinta(&im, [0.0, 0.0, 842.0, 595.0]));

    // Guardado y abierto otra vez: son campos como los demás, con su nombre
    let pdf = e.guardar(&cambios, false).unwrap();
    let f = Editor::abrir(&pdf, None).unwrap();
    assert_eq!(f.campos.len(), cuantos + 2);
    let (a, b) = (f.campo(copia.id).unwrap(), f.campo(girada.id).unwrap());
    assert!(!a.nuevo && (a.aspecto.texto.as_str(), a.pagina) == ("Persona Inventada Ejemplo", 0) && (b.aspecto.texto.as_str(), b.pagina) == ("Copia inventada", 1));
    assert!(a.zona.iter().chain(&b.zona).zip(destino.iter().chain(&destino)).all(|(a, b)| (a - b).abs() < 0.01), "{:?} {:?}", a.zona, b.zona);
    let d = Document::load_mem(&pdf).unwrap();
    let campos = d.get_dictionary(d.catalog().unwrap().get(b"AcroForm").unwrap().as_reference().unwrap()).unwrap().get(b"Fields").unwrap().as_array().unwrap().clone();
    let nombres: std::collections::BTreeSet<Vec<u8>> = campos.iter().map(|o| d.get_dictionary(o.as_reference().unwrap()).unwrap().get(b"T").unwrap().as_str().unwrap().to_vec()).collect();
    assert_eq!((campos.len(), nombres.len()), (cuantos + 2, cuantos + 2));
    assert!(e.copiar(normal.id, None, 2).is_none() && e.copiar(999_999, None, 0).is_none());
}

/// Tipografía, tamaño, separación, alineación y texto: se comprueba dónde cae la tinta de la línea cambiada.
fn aspectos(pdfium: &nucleo::Pdfium, catalogo: &Catalogo, pdf: &[u8]) {
    const ESCALA: f32 = 4.0;
    let mut e = Editor::abrir(pdf, None).unwrap();
    let p = e.campos.iter().filter(|p| p.aspecto.alineacion == Alineacion::Justificada).max_by_key(|p| p.aspecto.texto.len()).expect("el contrato está justificado").clone();
    assert!(p.aspecto.justificado_a.is_some() && !p.aspecto.letra.is_empty() && e.campos.iter().any(|p| p.aspecto.alineacion == Alineacion::Izquierda));
    let id = p.id;
    let base = e.aspecto(&p, None).clone();
    // Izquierda, derecha y base de la tinta de la primera letra en la zona del campo, en puntos
    let medir = |e: &Editor, c: Option<Cambio>| {
        let z = c.as_ref().and_then(|c| c.zona).unwrap_or(p.zona);
        // Sin los demás campos, para no contar la tinta de las líneas vecinas
        let solo = e.campos.iter().filter(|o| o.id != id).map(|o| (o.id, Cambio::borrar())).chain(c.map(|c| (id, c))).collect();
        let im = e.dibujar(pdfium, &solo, p.pagina, ESCALA).unwrap();
        let k = ESCALA as f64;
        let t: Vec<(u32, u32)> = ((z[1] * k) as u32..(z[3] * k) as u32).flat_map(|y| ((z[0] * k) as u32..(z[2] * k) as u32).map(move |x| (x, y))).filter(|(x, y)| im.get_pixel(*x, *y)[1] < 128).collect();
        let izquierda = t.iter().map(|t| t.0).min().unwrap();
        let abajo = t.iter().filter(|t| t.0 < izquierda + (4.0 * k) as u32).map(|t| t.1).max().unwrap();
        (izquierda as f64 / k, t.iter().map(|t| t.0).max().unwrap() as f64 / k, abajo as f64 / k)
    };
    let antes = medir(&e, None);
    let poner = |e: &Editor, a: Aspecto| e.a_aspecto(id, None, a).unwrap();

    // Escrito de nuevo tal cual, queda en su sitio
    let igual = medir(&e, Some(poner(&e, base.clone())));
    assert!((igual.0 - antes.0).abs() < 0.6 && (igual.1 - antes.1).abs() < 0.8 && (igual.2 - antes.2).abs() < 0.3, "{antes:?} → {igual:?}");
    // Con otro texto, se justifica de nuevo al mismo ancho
    let otro = poner(&e, Aspecto { texto: base.texto.replacen(' ', " y ", 1), ..base.clone() });
    let m = medir(&e, Some(otro));
    assert!((m.0 - antes.0).abs() < 0.6 && (m.1 - antes.1).abs() < 1.2, "{antes:?} → {m:?}");

    // La caja llega justo hasta donde acaba el texto, y en el PDF deja sitio para alargarlo en Chrome
    assert!((p.zona[2] - antes.1 - 1.0).abs() < 1.0, "{:?} {antes:?}", p.zona);
    let rect = |pdf: &[u8]| {
        let d = Document::load_mem(pdf).unwrap();
        let c = d.objects.iter().find(|(i, _)| i.0 == id).unwrap().1.as_dict().unwrap();
        c.get(b"Rect").unwrap().as_array().unwrap().iter().map(|o| o.as_float().unwrap() as f64).collect::<Vec<_>>()
    };
    let ancho = |r: Vec<f64>| r[2] - r[0];
    let original = ancho(rect(pdf));
    assert!(original > p.zona[2] - p.zona[0] + 20.0);
    let z = p.zona;
    let movido = e.a_zona(id, None, [z[0] + 5.0, z[1], z[2] + 5.0, z[3]]).unwrap();
    let y = Aspecto { texto: base.texto.replacen(' ', " y ", 1), ..base.clone() };
    for c in [movido, poner(&e, y)] {
        assert!((ancho(rect(&e.guardar(&BTreeMap::from([(id, c)]), false).unwrap())) - original).abs() < 0.01);
    }

    // Alineación, según la caja. Justificado, también al estrecharla
    let corto = Aspecto { texto: "Hola a todos".into(), palabras: 0.0, ..base.clone() };
    let z = p.zona;
    for (alineacion, hueco) in [(Alineacion::Izquierda, 0.0), (Alineacion::Centro, 0.5), (Alineacion::Derecha, 1.0)] {
        let m = medir(&e, Some(poner(&e, Aspecto { alineacion, ..corto.clone() })));
        let (a, b) = (m.0 - z[0], z[2] - m.1);
        assert!((a / (a + b) - hueco).abs() < 0.02, "{alineacion:?}: {a} y {b}");
    }
    let c = poner(&e, Aspecto { alineacion: Alineacion::Justificada, justificado_a: None, ..corto.clone() });
    let estrecho = e.a_zona(id, Some(&c), [z[0], z[1], z[0] + 80.0, z[3]]).unwrap();
    let m = medir(&e, Some(estrecho.clone()));
    assert!((m.1 - z[0] - 79.0).abs() < 1.0 && e.cabe(&p, Some(&estrecho)), "{m:?}");
    assert!(!e.cabe(&p, Some(&e.a_zona(id, None, [z[0], z[1], z[0] + 80.0, z[3]]).unwrap())));

    // Separación y tamaño: el texto crece, y la base no se mueve
    let suelto = Aspecto { alineacion: Alineacion::Izquierda, ..corto.clone() };
    let normal = medir(&e, Some(poner(&e, suelto.clone())));
    let separado = medir(&e, Some(poner(&e, Aspecto { separacion: suelto.separacion + 100.0, ..suelto.clone() })));
    assert!((separado.1 - normal.1 - 11.0 * 0.1 * suelto.cuerpo).abs() < 0.6, "{normal:?} → {separado:?}");
    let grande = medir(&e, Some(poner(&e, Aspecto { cuerpo: suelto.cuerpo * 2.0, ..suelto.clone() })));
    assert!(((grande.1 - grande.0) / (normal.1 - normal.0) - 2.0).abs() < 0.05 && (grande.2 - normal.2).abs() < 0.6, "{normal:?} → {grande:?}");

    // Negrita, cursiva y subrayado: la auténtica si está en el equipo; si no, imitada
    let (letra, sin) = (suelto.letra.clone(), Catalogo::default());
    assert!(e.variante(catalogo, &letra, true, true, false).is_some_and(|l| !l.contains("-PE")), "el equipo tiene la negrita cursiva");
    let tinta = |e: &Editor, letra: String| {
        let c = poner(e, Aspecto { letra, ..suelto.clone() });
        let solo = e.campos.iter().filter(|o| o.id != id).map(|o| (o.id, Cambio::borrar())).chain([(id, c)]).collect();
        let im = e.dibujar(pdfium, &solo, p.pagina, ESCALA).unwrap();
        let z = p.zona.map(|v| (v * ESCALA as f64) as u32);
        (z[1]..z[3]).map(|y| (z[0]..z[2]).map(|x| 255 - im.get_pixel(x, y)[1] as usize).sum::<usize>()).collect::<Vec<_>>()
    };
    let mut solo_pdf = Editor::abrir(pdf, None).unwrap();
    // De esta, el contrato solo trae la normal
    let familia = |c: &str| c.chars().take(12).collect::<String>();
    let sola = |l: &&Letra| !l.negrita && !solo_pdf.letras().iter().any(|o| o.negrita && familia(&o.clave) == familia(&l.clave));
    let letra = solo_pdf.letras().iter().find(sola).expect("una tipografía sin negrita").clave.clone();
    let lisa: usize = tinta(&solo_pdf, letra.clone()).iter().sum();
    let gorda = solo_pdf.variante(&sin, &letra, true, false, false).unwrap();
    let raya = solo_pdf.variante(&sin, &letra, false, false, true).unwrap();
    let todo = solo_pdf.variante(&sin, &raya, true, true, true).unwrap();
    assert!(raya.ends_with("-PES") && todo.ends_with("S"), "{gorda} {raya} {todo}");
    let t: usize = tinta(&solo_pdf, gorda).iter().sum();
    assert!(t > lisa * 110 / 100 && t < lisa * 2, "{lisa} → {t}");
    // La raya ocupa todo el texto, espacios incluidos, sin cortes
    let filas = tinta(&solo_pdf, raya.clone());
    let largo = ((normal.1 - normal.0) * ESCALA as f64) as usize;
    assert!(*filas.iter().max().unwrap() > largo * 240, "{filas:?} {largo}");
    // Y vuelve a la de partida
    assert_eq!(solo_pdf.variante(&sin, &todo, false, false, false).as_deref(), Some(letra.as_str()));

    // Guardado: se sigue sabiendo qué lleva y se puede quitar, aunque la original ya no la use nadie
    let adornado = Aspecto { letra: todo.clone(), separacion: 0.0, color: [200, 0, 30], fondo: Some([255, 240, 0]), ..suelto.clone() };
    let c = poner(&solo_pdf, adornado.clone());
    let todos = solo_pdf.campos.iter().filter(|o| o.id != id).map(|o| (o.id, Cambio::borrar())).chain([(id, c)]).collect();
    let mut f = Editor::abrir(&solo_pdf.guardar(&todos, false).unwrap(), None).unwrap();
    assert_eq!(f.campos[0].aspecto, Aspecto { justificado_a: None, ..adornado });
    let regular = Letra::clone(solo_pdf.letras().iter().find(|l| l.clave == letra).unwrap());
    let l = f.letras().iter().find(|l| l.clave == todo).unwrap();
    assert_eq!((l.nombre.as_str(), l.negrita, l.cursiva, l.subrayada), (regular.nombre.as_str(), true, true, true));
    assert_eq!(f.variante(&sin, &todo, false, false, false).as_deref(), Some(letra.as_str()));
    let im = f.dibujar(pdfium, &BTreeMap::new(), p.pagina, 1.0).unwrap();
    let z = f.campos[0].zona;
    assert_eq!(im.get_pixel(z[2] as u32 - 4, z[1] as u32 + 4).0, [255, 240, 0]);

    // Otra tipografía: del equipo, que se incrusta solo si se usa. Lo que no sabe dibujar se quita
    let nueva = catalogo.elegibles().iter().find(|f| !e.letras().iter().any(|l| l.clave == f.clave)).unwrap().clave.clone();
    assert!(e.traer(catalogo, &nueva) && !e.traer(catalogo, "NoExiste"));
    let c = poner(&e, Aspecto { letra: nueva.clone(), texto: "Hola “tú” • 中".into(), ..suelto });
    assert_eq!((e.faltan(&nueva, "a中"), c.aspecto.as_ref().unwrap().texto.as_str()), (vec!['中'], "Hola “tú” • "));
    medir(&e, Some(c.clone()));
    let (sin, con) = (e.guardar(&BTreeMap::new(), false).unwrap(), e.guardar(&BTreeMap::from([(id, c)]), false).unwrap());
    let f = Editor::abrir(&con, None).unwrap();
    let q = f.campos.iter().find(|q| q.aspecto.texto == "Hola “tú” • ").unwrap();
    assert_eq!((q.aspecto.letra.as_str(), q.aspecto.alineacion), (nueva.as_str(), Alineacion::Izquierda));
    let fuentes = |pdf: &[u8]| Document::load_mem(pdf).unwrap().objects.values().filter(|o| o.as_dict().is_ok_and(|d| d.has(b"FontFile2"))).count();
    assert_eq!((fuentes(&con), Editor::abrir(&sin, None).unwrap().letras().len()), (fuentes(&sin) + 1, Editor::abrir(pdf, None).unwrap().letras().len()));
    // Guardado y abierto, cada campo conserva su aspecto
    for (a, b) in e.campos.iter().zip(&f.campos).filter(|(a, _)| a.id != id) {
        assert_eq!(a.aspecto, b.aspecto);
    }
}

/// Los campos solo usan lo que Adobe dibuja: ni espacios de color ni estados gráficos del documento. Y su alto deja el
/// texto en su sitio al editarlo: el de la caja de la fuente, más dos puntos a cada lado.
fn comprobar_aspectos(d: &Document, nombre: &str) {
    for c in d.objects.values().filter_map(|o| o.as_dict().ok()).filter(|c| c.get(b"T").and_then(Object::as_str).is_ok_and(|t| t.starts_with(b"pe_"))) {
        let n = d.dereference(d.dereference(c.get(b"AP").unwrap()).unwrap().1.as_dict().unwrap().get(b"N").unwrap()).unwrap().1.as_stream().unwrap();
        let t = String::from_utf8_lossy(&n.decompressed_content().unwrap()).into_owned();
        assert!(!t.contains(" cs\n") && !t.contains(" CS\n") && (!t.contains(" gs\n") || t.contains("/GS0 gs\n")), "{nombre}");
        let da = String::from_utf8_lossy(c.get(b"DA").unwrap().as_str().unwrap()).into_owned();
        let mut partes = da[1..].split(' ');
        let (recurso, cuerpo) = (partes.next().unwrap(), partes.next().unwrap().parse::<f64>().unwrap());
        let form = d.get_dictionary(d.catalog().unwrap().get(b"AcroForm").unwrap().as_reference().unwrap()).unwrap();
        let fuentes = form.get(b"DR").unwrap().as_dict().unwrap().get(b"Font").unwrap().as_dict().unwrap();
        let fuente = d.get_dictionary(fuentes.get(recurso.as_bytes()).unwrap().as_reference().unwrap()).unwrap();
        let descriptor = d.get_dictionary(fuente.get(b"FontDescriptor").unwrap().as_reference().unwrap()).unwrap();
        let num = |o: &Object| o.as_float().unwrap() as f64;
        let caja: Vec<f64> = descriptor.get(b"FontBBox").unwrap().as_array().unwrap().iter().map(num).collect();
        let r: Vec<f64> = c.get(b"Rect").unwrap().as_array().unwrap().iter().map(num).collect();
        let alto = if c.has(b"MK") && c.get(b"MK").unwrap().as_dict().unwrap().get(b"R").unwrap().as_i64().unwrap() % 180 == 90 { r[2] - r[0] } else { r[3] - r[1] };
        assert!((alto - 4.0 - (caja[3] - caja[1]) * cuerpo / 1000.0).abs() < 0.02, "{nombre}: {alto} {caja:?} {cuerpo}");
    }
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
