//! PDF deformados: se estropean los de tests/corpus de muchas formas y ninguno puede cerrar el programa ni dejarlo colgado.
//! Las formas salen de una semilla, así que siempre son las mismas. Para una tanda larga:
//! `CARGO_PROFILE_MEDIR_OVERFLOW_CHECKS=true CARGO_PROFILE_MEDIR_DEBUG_ASSERTIONS=true SEMILLA=2 DEFORMADOS=3000 cargo test --profile medir -p nucleo --test deformados`.
//! `SEMILLA=<n>` cambia las formas. Sin las dos primeras variables no se ven las sumas que se desbordan.

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use nucleo::{Catalogo, Editor, Limites, Modelos, Opciones, Reconocedor, analizar, cargar_pdfium, convertir, convertir_con};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Más que esto con un documento de una o dos páginas es un cuelgue.
const TOPE: Duration = Duration::from_secs(20);

// Una sola prueba: PDFium no admite varios hilos a la vez
#[test]
fn pdf_deformados() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let recursos = raiz.join("recursos").join(if cfg!(windows) { "win-x64" } else { "linux-x64" });
    let pdfium = cargar_pdfium(Some(&recursos)).expect("falta PDFium: herramientas/recursos.sh");
    let lector = Arc::new(Reconocedor::nuevo(&Modelos::de_carpeta(&recursos.join("ocr")).expect("faltan los modelos: herramientas/recursos.sh")).unwrap());
    let mut carpetas = Catalogo::carpetas_del_sistema();
    carpetas.push("/usr/share/fonts".into());
    let catalogo = Catalogo::leer(&carpetas);
    let op = Opciones { clave: None, mantener_clave: true, limites: Limites::default(), enlaces_editables: true };
    let numero = |n: &str, si_no: u64| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(si_no);

    let mut buenos: Vec<Vec<u8>> = ["nomina-es.pdf", "nomina-firmada-es.pdf", "contrato-es.pdf", "rebut-ca.pdf", "rebut-javascript-ca.pdf", "rebut-escanejat-ca.pdf"]
        .iter()
        .map(|n| std::fs::read(raiz.join("tests/corpus").join(n)).unwrap())
        .collect();
    // Y uno ya convertido, para el editor
    buenos.push(convertir(&pdfium, &catalogo, &buenos[0], &op).unwrap().pdf);
    // Los del corpus llevan casi todos la misma clase de fuente: este lleva las demás, y sale un tercio de las veces
    let c = convertir(&pdfium, &catalogo, &variado(&buenos[0]), &op).unwrap();
    assert!(c.campos >= 8 && c.motivos.tipo3 > 0, "{} campos, {:?}", c.campos, c.motivos);
    buenos.extend(vec![variado(&buenos[0]); 3]);

    let (cuantos, semilla) = (numero("DEFORMADOS", 120), numero("SEMILLA", 1));
    let (mut hechos, mut fallos, mut lento) = (0, Vec::new(), Duration::ZERO);
    for caso in 0..cuantos {
        let mut azar = Azar((semilla << 32 | caso).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let bueno = &buenos[azar.hasta(buenos.len())];
        let Some(malo) = (if azar.hasta(4) == 0 { Some(bytes(bueno, &mut azar)) } else { objetos(bueno, &mut azar) }) else { continue };
        let t = Instant::now();
        let r = catch_unwind(AssertUnwindSafe(|| {
            let _ = analizar(&pdfium, &malo, None);
            let sale = convertir_con(&pdfium, &catalogo, &malo, &op, &|| Some(lector.clone())).is_ok();
            if let Ok(e) = Editor::abrir(&malo, None) {
                let _ = e.guardar(&Default::default(), true);
            }
            sale
        }));
        lento = lento.max(t.elapsed());
        match r {
            Err(_) => fallos.push(format!("caso {caso}: cierre inesperado")),
            Ok(_) if t.elapsed() > TOPE => fallos.push(format!("caso {caso}: {:?}", t.elapsed())),
            Ok(sale) => hechos += sale as u32,
        }
    }
    println!("{cuantos} deformados, {hechos} convertidos de todas formas, {} fallos, el más lento {lento:.1?}", fallos.len());
    assert!(fallos.is_empty(), "semilla {semilla}: {fallos:#?}");
    // Si todos dieran error al abrirse, la prueba no llegaría a ningún sitio
    assert!(hechos as u64 > cuantos / 4, "solo se convierten {hechos} de {cuantos}");
}

/// Un PDF con lo que no hay en el corpus: fuentes simples y Type 3, codificaciones propias, CMap incrustado, `ActualText`,
/// texto girado, formularios dentro de la página, imágenes sueltas, enlaces y un campo.
fn variado(con_fuente: &[u8]) -> Vec<u8> {
    let ttf = Document::load_mem(con_fuente).unwrap();
    let ttf = ttf.objects.values().filter_map(|o| o.as_dict().ok()?.get(b"FontFile2").ok()?.as_reference().ok()).next().map(|id| ttf.get_object(id).unwrap().as_stream().unwrap().decompressed_content().unwrap()).unwrap();
    let mut d = Document::with_version("1.5");
    let paginas = d.new_object_id();
    let anchos = |n: usize| vec![Object::from(556); n];

    let largo = ttf.len() as i64;
    let archivo = d.add_object(Stream::new(dictionary! { "Length1" => largo }, ttf));
    let descriptor = d.add_object(dictionary! { "Type" => "FontDescriptor", "FontName" => "ABCDEF+Inventada", "Flags" => 32, "ItalicAngle" => 0, "Ascent" => 905, "Descent" => -212, "CapHeight" => 716, "StemV" => 80, "MissingWidth" => 500, "FontBBox" => vec![0.into(), (-200).into(), 1000.into(), 900.into()], "FontFile2" => archivo });
    let diferencias = dictionary! { "Type" => "Encoding", "BaseEncoding" => "MacRomanEncoding", "Differences" => vec![65.into(), "ntilde".into(), "Euro".into(), 97.into(), "uni00E7".into()] };
    let unicode = d.add_object(Stream::new(dictionary! {}, b"1 begincodespacerange <00> <FF> endcodespacerange 2 beginbfrange <20> <5A> <0020> <61> <63> [<0061> <0062> <00660069>] endbfrange 1 beginbfchar <7A> <007A> endbfchar".to_vec()));
    let mapa = d.add_object(Stream::new(dictionary! { "Type" => "CMap", "CMapName" => "Propio" }, b"2 begincodespacerange <00> <7F> <8000> <FFFF> endcodespacerange 1 begincidrange <20> <7E> 3 endcidrange 1 begincidchar <8001> 40 endcidchar".to_vec()));
    let hija = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "ABCDEF+Inventada", "FontDescriptor" => descriptor, "DW" => 600, "W" => vec![3.into(), Object::Array(anchos(20)), 40.into(), 60.into(), 500.into()], "CIDSystemInfo" => dictionary! { "Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 } });
    let dibujo = d.add_object(Stream::new(dictionary! {}, b"600 0 0 0 500 700 d1 0 0 500 700 re f".to_vec()));
    let fuentes = [
        dictionary! { "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "ABCDEF+Inventada", "FontDescriptor" => descriptor, "FirstChar" => 32, "LastChar" => 122, "Widths" => anchos(91), "Encoding" => "WinAnsiEncoding" },
        dictionary! { "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "ABCDEF+Inventada", "FontDescriptor" => descriptor, "FirstChar" => 32, "LastChar" => 122, "Widths" => anchos(91), "Encoding" => diferencias, "ToUnicode" => unicode },
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Times-BoldItalic" },
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" },
        dictionary! { "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "ABCDEF+Inventada", "Encoding" => mapa, "DescendantFonts" => vec![hija.into()], "ToUnicode" => unicode },
        dictionary! { "Type" => "Font", "Subtype" => "Type3", "FontBBox" => vec![0.into(), 0.into(), 600.into(), 700.into()], "FontMatrix" => vec![Object::Real(0.001), 0.into(), 0.into(), Object::Real(0.001), 0.into(), 0.into()], "FirstChar" => 65, "LastChar" => 65, "Widths" => vec![600.into()], "CharProcs" => dictionary! { "a" => dibujo }, "Encoding" => dictionary! { "Differences" => vec![65.into(), "a".into()] } },
    ];
    let mut f = Dictionary::new();
    for (i, fuente) in fuentes.into_iter().enumerate() {
        f.set(format!("F{}", i + 1), d.add_object(fuente));
    }
    let f = d.add_object(f);
    let forma = d.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 400.into(), 40.into()], "Matrix" => vec![1.into(), 0.into(), 0.into(), 1.into(), 10.into(), 5.into()], "Resources" => dictionary! { "Font" => f } }, b"q BT /F4 10 Tf 5 5 Td (Texto dentro de una forma) Tj ET Q".to_vec()));
    let contenido = d.add_object(Stream::new(
        dictionary! {},
        b"q 0.9 g 50 690 400 30 re f Q BT /F1 12 Tf 60 700 Td 14 TL (Linea con fuente simple) Tj T* [(Otra) -250 (con) 120 (huecos)] TJ ET\n\
BT /F2 11 Tf 1 0 0 rg 0.5 Tc 2 Tw 110 Tz 60 650 Td (AB abc 123) Tj 0 Tc 0 Tw 100 Tz ET\n\
BT /F3 14 Tf 0 0 1 RG 1 Tr 60 620 Td (Estandar sin anchos) Tj 0 Tr 3 Ts (alta) ' 0 Ts ET\n\
BT /F4 9 Tf 0 0 1 rg 60 580 Td (https://www.example.com) Tj ET 0 0 1 RG 0.3 w 60 579 m 170 579 l S\n\
BT /F5 12 Tf 60 550 Td <20212223248001> Tj ET BT /F6 12 Tf 60 530 Td (AAA) Tj ET\n\
/Span <</ActualText (Otra cosa)>> BDC BT /F4 12 Tf 60 500 Td (Texto inventado) Tj ET EMC\n\
BT /F4 10 Tf 0 1 -1 0 500 300 Tm (Texto girado) Tj ET q 0.5 0 0 0.5 20 20 cm BT /F4 20 Tf 3 Tr 60 800 Td (Oculto) Tj ET Q\n\
q 1 0 0 1 50 400 cm /X1 Do Q q 20 0 0 20 300 400 cm BI /W 2 /H 2 /CS /G /BPC 8 ID \x01\x7f\x40\x20 EI Q\n"
            .to_vec(),
    ));
    let enlace = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => vec![59.into(), 577.into(), 175.into(), 590.into()], "A" => dictionary! { "S" => "URI", "URI" => Object::string_literal("https://www.example.com") } });
    let campo = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "T" => Object::string_literal("uno"), "V" => Object::string_literal("Escrito antes"), "DA" => Object::string_literal("/F4 10 Tf 0 g"), "Rect" => vec![60.into(), 440.into(), 200.into(), 456.into()] });
    let pagina = d.add_object(dictionary! { "Type" => "Page", "Parent" => paginas, "Rotate" => 0, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => contenido, "Annots" => vec![enlace.into(), campo.into()], "Resources" => dictionary! { "Font" => f, "XObject" => dictionary! { "X1" => forma } } });
    d.objects.insert(paginas, dictionary! { "Type" => "Pages", "Kids" => vec![pagina.into()], "Count" => 1 }.into());
    let formulario = d.add_object(dictionary! { "Fields" => vec![campo.into()], "DR" => dictionary! { "Font" => f } });
    let raiz = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => paginas, "AcroForm" => formulario });
    d.trailer.set("Root", raiz);
    let mut v = Vec::new();
    d.save_to(&mut v).unwrap();
    v
}

struct Azar(u64);

impl Azar {
    fn hasta(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }

    fn uno<T: Clone>(&mut self, v: &[T]) -> Option<T> {
        (!v.is_empty()).then(|| v[self.hasta(v.len())].clone())
    }
}

/// Cambia, quita o repite trozos del archivo.
fn bytes(pdf: &[u8], azar: &mut Azar) -> Vec<u8> {
    let mut v = pdf.to_vec();
    for _ in 0..1 + azar.hasta(8) {
        if v.is_empty() {
            break;
        }
        let i = azar.hasta(v.len());
        let largo = azar.hasta(64).min(v.len() - i);
        match azar.hasta(5) {
            0 => v[i] = azar.hasta(256) as u8,
            1 => v[i] ^= 1 << azar.hasta(8),
            2 => drop(v.drain(i..i + largo)),
            3 => {
                let trozo = v[i..i + largo].to_vec();
                v.splice(i..i, trozo);
            }
            _ => v.truncate(i.max(v.len() / 2)),
        }
    }
    v
}

/// Cambia valores dentro del documento, que sigue siendo un PDF bien escrito: llega mucho más adentro que cambiar bytes.
fn objetos(pdf: &[u8], azar: &mut Azar) -> Option<Vec<u8>> {
    let mut d = Document::load_mem(pdf).ok()?;
    // Las etiquetas de accesibilidad son casi todo lo que hay, y la app no las lee
    let etiqueta = |o: &Object| o.as_dict().is_ok_and(|d| d.get(b"Type").and_then(Object::as_name).is_ok_and(|n| n == b"StructElem"));
    let ids: Vec<ObjectId> = d.objects.iter().filter(|(_, o)| !etiqueta(o)).map(|(id, _)| *id).collect();
    for _ in 0..1 + azar.hasta(6) {
        let id = azar.uno(&ids)?;
        let otro = azar.uno(&ids)?;
        match d.objects.get_mut(&id)? {
            Object::Stream(s) => {
                if azar.hasta(4) == 0 {
                    en_diccionario(&mut s.dict, otro, azar);
                } else if let Ok(c) = s.decompressed_content() {
                    let c = if c.starts_with(&[0, 1, 0, 0]) || azar.hasta(3) == 0 { bytes(&c, azar) } else { ordenes(&c, azar) };
                    s.dict.remove(b"Filter");
                    s.dict.remove(b"DecodeParms");
                    s.set_content(c);
                }
            }
            o => en_objeto(o, otro, azar),
        }
    }
    let mut v = Vec::new();
    d.save_to(&mut v).ok()?;
    Some(v)
}

fn en_diccionario(d: &mut Dictionary, otro: ObjectId, azar: &mut Azar) {
    let claves: Vec<Vec<u8>> = d.iter().map(|(k, _)| k.clone()).collect();
    let Some(clave) = azar.uno(&claves) else { return };
    if azar.hasta(5) == 0 {
        d.remove(&clave);
    } else if let Ok(o) = d.get_mut(&clave) {
        en_objeto(o, otro, azar);
    }
}

fn en_objeto(o: &mut Object, otro: ObjectId, azar: &mut Azar) {
    match o {
        Object::Dictionary(d) if azar.hasta(8) > 0 => en_diccionario(d, otro, azar),
        Object::Array(v) if !v.is_empty() && azar.hasta(8) > 0 => {
            let i = azar.hasta(v.len());
            match azar.hasta(6) {
                0 => drop(v.remove(i)),
                1 => v.insert(i, v[i].clone()),
                _ => en_objeto(&mut v[i], otro, azar),
            }
        }
        _ => *o = raro(otro, azar),
    }
}

fn raro(otro: ObjectId, azar: &mut Azar) -> Object {
    match azar.hasta(16) {
        0 => Object::Null,
        1 => Object::Boolean(true),
        2 => 0.into(),
        3 => (-1).into(),
        4 => i64::MAX.into(),
        5 => i64::MIN.into(),
        6 => Object::Real(1e30),
        7 => Object::Real(-0.000001),
        8 => Object::Name(b"Identity-H".to_vec()),
        9 => Object::Name(vec![0xFF, 0, b'/']),
        10 => Object::string_literal(vec![0xFE, 0xFF, 0xD8]),
        11 => Object::string_literal(""),
        12 => Object::Array(vec![]),
        13 => Object::Array(vec![Object::Reference(otro); 3]),
        14 => Object::Dictionary(Dictionary::new()),
        _ => Object::Reference(otro),
    }
}

/// Cambia, quita o repite palabras: en las órdenes de dibujo, los números y las propias órdenes.
fn ordenes(c: &[u8], azar: &mut Azar) -> Vec<u8> {
    let mut v: Vec<Vec<u8>> = c.split(|b| *b == b' ' || *b == b'\n').map(<[u8]>::to_vec).collect();
    for _ in 0..1 + azar.hasta(6) {
        let i = azar.hasta(v.len());
        match azar.hasta(4) {
            0 if v.len() > 1 => drop(v.remove(i)),
            1 => v.insert(i, v[i].clone()),
            2 => {
                let k = azar.hasta(v.len());
                v.swap(i, k);
            }
            _ => v[i] = azar.uno(&["0", "-1", "99999999999999999999", "-1e30", ".", "q", "Q", "BT", "ET", "BDC", "EMC", "Do", "Tj", "TJ", "()", "<F", "[", "]", "<<", "cm", "Tf", "W"]).unwrap_or("0").into(),
        }
    }
    v.join(&b' ')
}
