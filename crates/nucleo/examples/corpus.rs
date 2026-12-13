//! Crea los documentos inventados que no se pueden imprimir desde una página web (lo llama
//! herramientas/crear-corpus.sh): dos escaneos, uno con firma digital de prueba, uno con
//! contraseña, uno con JavaScript y un adjunto, y uno de 31 páginas.
//!
//!   corpus <carpeta tests/corpus> <carpeta con el certificado y la clave de usar y tirar>

use image::{Rgb, RgbImage};
use lopdf::{Document, EncryptionState, EncryptionVersion, Object, Permissions, Stream, StringFormat, dictionary};
use pdfium_render::prelude::*;
use std::path::Path;
use std::process::Command;

/// Contraseña del PDF protegido de prueba (pública: está en las pruebas).
const CLAVE: &str = "inventada";

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, tmp) = (Path::new(&a[1]), Path::new(&a[2]));
    let pdfium = nucleo::cargar_pdfium(None).expect("PDFium");
    escanear(&pdfium, &dir.join("contrato-es.pdf"), &dir.join("contrato-escaneado-es.pdf"), 0.6);
    escanear(&pdfium, &dir.join("rebut-ca.pdf"), &dir.join("rebut-escanejat-ca.pdf"), -0.8);
    firmar(&dir.join("nomina-es.pdf"), &dir.join("nomina-firmada-es.pdf"), tmp);
    proteger(&dir.join("nomina-es.pdf"), &dir.join("nomina-protegida-es.pdf"));
    activo(&dir.join("rebut-ca.pdf"), &dir.join("rebut-javascript-ca.pdf"));
    largo(&dir.join("largo-31-paginas-es.pdf"));
}

/// Ruido repetible: el mismo corpus da siempre los mismos escaneos.
struct Azar(u64);
impl Azar {
    fn sig(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % 2001) as f32 / 1000.0 - 1.0
    }
}

/// Imprime, gira un poco, oscurece un lado, mete ruido y guarda cada página como tiras JPEG (así escanean muchas
/// impresoras), sin nada de texto.
fn escanear(pdfium: &Pdfium, origen: &Path, destino: &Path, grados: f32) {
    let pdf = pdfium.load_pdf_from_file(origen, None).unwrap();
    let mut doc = Document::with_version("1.7");
    let padre = doc.new_object_id();
    let mut azar = Azar(0x9E37_79B9_7F4A_7C15);
    let mut hijos = Vec::new();
    for p in pdf.pages().iter() {
        let limpia = p.render_with_config(&PdfRenderConfig::new().scale_page_by_factor(200.0 / 72.0)).unwrap().as_image().unwrap().to_rgb8();
        let (w, h) = limpia.dimensions();
        let (sen, cos) = grados.to_radians().sin_cos();
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let sucia = RgbImage::from_fn(w, h, |x, y| {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            let (ox, oy) = (cx + dx * cos + dy * sen, cy - dx * sen + dy * cos);
            let sombra = 250.0 - 22.0 * (x as f32 / w as f32).powi(3);
            let ruido = azar.sig() * 5.0;
            let mut c = [0u8; 3];
            for (k, v) in c.iter_mut().enumerate() {
                *v = (bilineal(&limpia, ox, oy, k) / 255.0 * (sombra - [0.0, 2.0, 8.0][k]) + 12.0 + ruido).clamp(0.0, 255.0) as u8;
            }
            Rgb(c)
        });
        let (pw, ph) = (p.width().value, p.height().value);
        let pto = ph / h as f32;
        let mut xobjetos = lopdf::Dictionary::new();
        let mut ordenes = String::new();
        for (n, y) in (0..h).step_by(500).enumerate() {
            let alto = 500.min(h - y);
            let tira = image::imageops::crop_imm(&sucia, 0, y, w, alto).to_image();
            let mut jpg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 60).encode_image(&tira).unwrap();
            let im = doc.add_object(Stream::new(
                dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w, "Height" => alto,
                "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode" },
                jpg,
            ));
            xobjetos.set(format!("I{n}"), im);
            ordenes += &format!("q {pw} 0 0 {} 0 {} cm /I{n} Do Q\n", alto as f32 * pto, ph - (y + alto) as f32 * pto);
        }
        let contenido = doc.add_object(Stream::new(dictionary! {}, ordenes.into_bytes()));
        hijos.push(Object::from(doc.add_object(dictionary! { "Type" => "Page", "Parent" => padre, "Contents" => contenido,
            "MediaBox" => vec![0.into(), 0.into(), pw.into(), ph.into()], "Resources" => dictionary! { "XObject" => xobjetos } })));
    }
    let n = hijos.len() as i64;
    doc.objects.insert(padre, dictionary! { "Type" => "Pages", "Kids" => hijos, "Count" => n }.into());
    let raiz = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => padre });
    doc.trailer.set("Root", raiz);
    doc.save(destino).unwrap();
}

fn bilineal(im: &RgbImage, x: f32, y: f32, canal: usize) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    // Fuera de la hoja, blanco
    let v = |x: f32, y: f32| {
        if x < 0.0 || y < 0.0 || x >= im.width() as f32 || y >= im.height() as f32 { 255.0 } else { im.get_pixel(x as u32, y as u32)[canal] as f32 }
    };
    (v(x0, y0) * (1.0 - fx) + v(x0 + 1.0, y0) * fx) * (1.0 - fy) + (v(x0, y0 + 1.0) * (1.0 - fx) + v(x0 + 1.0, y0 + 1.0) * fx) * fy
}

/// Añade un campo normal con contenido y una firma digital de verdad (PKCS#7 separada) con su recuadro visible.
fn firmar(origen: &Path, destino: &Path, tmp: &Path) {
    const HUECO: usize = 8192;
    let mut doc = Document::load(origen).unwrap();
    let pagina = doc.get_pages()[&1];
    let letra = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let recursos = dictionary! { "Font" => dictionary! { "Helv" => letra } };
    let mut aspecto = |w: f32, h: f32, ordenes: &str| {
        doc.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), w.into(), h.into()],
            "Resources" => recursos.clone() }, ordenes.as_bytes().to_vec()))
    };
    let ap_campo = aspecto(200.0, 18.0, "/Tx BMC BT /Helv 10 Tf 0 g 2 5 Td (Observaciones de prueba) Tj ET EMC");
    let ap_firma = aspecto(200.0, 40.0, "0.2 0.4 0.7 RG 0.5 0.5 199 39 re S BT /Helv 8 Tf 0 g 6 25 Td (Firmado digitalmente por) Tj 0 -12 Td (Certificado Inventado de Pruebas) Tj ET");
    let campo = doc.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "T" => Object::string_literal("observaciones"),
        "V" => Object::string_literal("Observaciones de prueba"), "DA" => Object::string_literal("/Helv 10 Tf 0 g"), "F" => 4, "P" => pagina,
        "Rect" => vec![46.into(), 150.into(), 246.into(), 168.into()], "AP" => dictionary! { "N" => ap_campo } });
    // ByteRange con el ancho reservado: se corrige después de guardar
    let firma = doc.add_object(dictionary! { "Type" => "Sig", "Filter" => "Adobe.PPKLite", "SubFilter" => "adbe.pkcs7.detached",
        "ByteRange" => vec![0.into(), 1_111_111_111i64.into(), 1_222_222_222i64.into(), 1_333_333_333i64.into()],
        "Contents" => Object::String(vec![0; HUECO], StringFormat::Hexadecimal),
        "M" => Object::string_literal("D:20260131120000+01'00'"), "Reason" => Object::string_literal("Documento de prueba") });
    let recuadro = doc.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig", "T" => Object::string_literal("firma"),
        "V" => firma, "F" => 132, "P" => pagina, "Rect" => vec![346.into(), 140.into(), 546.into(), 180.into()], "AP" => dictionary! { "N" => ap_firma } });
    let p = doc.get_object_mut(pagina).unwrap().as_dict_mut().unwrap();
    let mut notas = p.get(b"Annots").and_then(Object::as_array).cloned().unwrap_or_default();
    notas.extend([campo.into(), recuadro.into()]);
    p.set("Annots", notas);
    let formulario = doc.add_object(dictionary! { "Fields" => vec![campo.into(), recuadro.into()], "SigFlags" => 3,
        "DR" => recursos, "DA" => Object::string_literal("/Helv 0 Tf 0 g") });
    doc.catalog_mut().unwrap().set("AcroForm", formulario);

    let mut b = Vec::new();
    doc.save_to(&mut b).unwrap();
    let hueco = format!("<{}>", "0".repeat(HUECO * 2));
    let ini = buscar(&b, hueco.as_bytes());
    let fin = ini + hueco.len();
    for (marca, valor) in [("1111111111", ini), ("1222222222", fin), ("1333333333", b.len() - fin)] {
        let k = buscar(&b, marca.as_bytes());
        b[k..k + 10].copy_from_slice(format!("{valor:<10}").as_bytes());
    }
    let (datos, sal) = (tmp.join("datos"), tmp.join("firma"));
    std::fs::write(&datos, [&b[..ini], &b[fin..]].concat()).unwrap();
    let r = Command::new("openssl").args(["cms", "-sign", "-binary", "-md", "sha256", "-outform", "DER", "-signer"]).arg(tmp.join("certificado"))
        .arg("-inkey").arg(tmp.join("clave")).arg("-in").arg(&datos).arg("-out").arg(&sal).status().unwrap();
    assert!(r.success());
    for (k, byte) in std::fs::read(&sal).unwrap().iter().enumerate() {
        b[ini + 1 + 2 * k..ini + 3 + 2 * k].copy_from_slice(format!("{byte:02x}").as_bytes());
    }
    std::fs::write(destino, b).unwrap();
}

/// Posición de `que`, que tiene que aparecer una sola vez.
fn buscar(b: &[u8], que: &[u8]) -> usize {
    let mut v = b.windows(que.len()).enumerate().filter(|(_, w)| *w == que).map(|(i, _)| i);
    let i = v.next().expect("no está");
    assert!(v.next().is_none(), "está repetido");
    i
}

fn proteger(origen: &Path, destino: &Path) {
    let mut doc = Document::load(origen).unwrap();
    let id = Object::String(b"pdf-editable-001".to_vec(), StringFormat::Hexadecimal);
    doc.trailer.set("ID", vec![id.clone(), id]);
    let version = EncryptionVersion::V2 { document: &doc, owner_password: CLAVE, user_password: CLAVE, key_length: 128, permissions: Permissions::all() };
    let estado = EncryptionState::try_from(version).unwrap();
    doc.encrypt(&estado).unwrap();
    doc.save(destino).unwrap();
}

/// JavaScript al abrir, una acción que intenta abrir un programa y un adjunto: nada de eso debe llegar al resultado.
/// Es inofensivo: el programa no existe y el JavaScript solo muestra un mensaje.
fn activo(origen: &Path, destino: &Path) {
    let mut doc = Document::load(origen).unwrap();
    let js = doc.add_object(dictionary! { "S" => "JavaScript", "JS" => Object::string_literal("app.alert('prueba');") });
    let abrir = doc.add_object(dictionary! { "S" => "Launch", "F" => Object::string_literal("programa-que-no-existe") });
    let archivo = doc.add_object(Stream::new(dictionary! { "Type" => "EmbeddedFile" }, b"adjunto inventado".to_vec()));
    let adjunto = doc.add_object(dictionary! { "Type" => "Filespec", "F" => Object::string_literal("adjunto.txt"), "EF" => dictionary! { "F" => archivo } });
    let raiz = doc.catalog_mut().unwrap();
    raiz.set("OpenAction", js);
    raiz.set("AA", dictionary! { "WC" => abrir });
    raiz.set("Names", dictionary! {
        "JavaScript" => dictionary! { "Names" => vec![Object::string_literal("inicio"), js.into()] },
        "EmbeddedFiles" => dictionary! { "Names" => vec![Object::string_literal("adjunto.txt"), adjunto.into()] },
    });
    doc.save(destino).unwrap();
}

/// Una página más que el límite de fábrica.
fn largo(destino: &Path) {
    let mut doc = Document::with_version("1.7");
    let padre = doc.new_object_id();
    let letra = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let mut hijos = Vec::new();
    for n in 1..=31 {
        let orden = format!("BT /F1 14 Tf 72 760 Td (Documento inventado de prueba, hoja {n} de 31) Tj ET");
        let contenido = doc.add_object(Stream::new(dictionary! {}, orden.into_bytes()));
        hijos.push(Object::from(doc.add_object(dictionary! { "Type" => "Page", "Parent" => padre, "Contents" => contenido,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Resources" => dictionary! { "Font" => dictionary! { "F1" => letra } } })));
    }
    doc.objects.insert(padre, dictionary! { "Type" => "Pages", "Kids" => hijos, "Count" => 31 }.into());
    let raiz = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => padre });
    doc.trailer.set("Root", raiz);
    doc.save(destino).unwrap();
}
