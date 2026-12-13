//! Lo que no debe llegar al PDF nuevo: JavaScript, adjuntos, acciones que abren programas, XFA y la firma digital.

use serde::{Deserialize, Serialize};
use crate::codigos::{diccionario, lista, nombre, numeros};
use crate::contenido::Matriz;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::HashSet;

/// Lo que se ha quitado, para contarlo en el resumen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quitado {
    /// Firmas digitales que tenía el documento: el PDF nuevo no las conserva.
    pub firmas: usize,
    /// Llevaba JavaScript, acciones peligrosas o un formulario XFA.
    pub activo: bool,
    pub adjuntos: bool,
}

/// Nombre de los recuadros de firma dibujados en la página: su texto no se edita.
pub const FIRMA: &str = "PEFirma";

const ACCIONES_PROHIBIDAS: [&str; 10] =
    ["JavaScript", "Launch", "SubmitForm", "ImportData", "GoToR", "GoToE", "Rendition", "Movie", "Sound", "RichMediaExecute"];
const NOTAS_PROHIBIDAS: [&str; 6] = ["FileAttachment", "RichMedia", "Screen", "Movie", "Sound", "3D"];

/// Cuántas firmas digitales puestas tiene el documento.
pub fn firmas(doc: &Document) -> usize {
    doc.objects.values().filter(|o| o.as_dict().is_ok_and(|d| d.has(b"ByteRange") && d.has(b"Contents"))).count()
}

pub fn limpiar(doc: &mut Document) -> lopdf::Result<Quitado> {
    let mut q = Quitado { firmas: firmas(doc), ..Quitado::default() };
    aplanar_firmas(doc)?;

    // Acciones: se vacían las prohibidas, estén donde estén
    for o in doc.objects.values_mut() {
        desactivar(o, &mut q);
    }
    let paginas: Vec<ObjectId> = doc.page_iter().collect();
    for p in paginas {
        let Some(notas) = doc.get_dictionary(p).ok().and_then(|d| lista(doc, d, b"Annots")).cloned() else { continue };
        let permitida = |o: &Object| diccionario(doc, o).is_some_and(|d| !NOTAS_PROHIBIDAS.contains(&nombre(doc, d, b"Subtype").as_str()));
        let quedan: Vec<Object> = notas.iter().filter(|o| permitida(o)).cloned().collect();
        if quedan.len() != notas.len() {
            q.adjuntos = true;
            doc.get_dictionary_mut(p)?.set("Annots", quedan);
        }
    }

    let mut catalogo = doc.catalog()?.clone();
    // La acción de apertura solo se conserva si lleva a una página
    if catalogo.get(b"OpenAction").ok().and_then(|o| diccionario(doc, o)).is_some_and(|d| nombre(doc, d, b"S") != "GoTo") {
        catalogo.remove(b"OpenAction");
    }
    if let Some(mut nombres) = catalogo.get(b"Names").ok().and_then(|o| diccionario(doc, o)).cloned() {
        q.activo |= nombres.remove(b"JavaScript").is_some();
        q.adjuntos |= nombres.remove(b"EmbeddedFiles").is_some();
        catalogo.set("Names", nombres);
    }
    if let Some(mut f) = catalogo.get(b"AcroForm").ok().and_then(|o| diccionario(doc, o)).cloned() {
        q.activo |= f.remove(b"XFA").is_some();
        f.remove(b"CO");
        f.remove(b"SigFlags");
        catalogo.set("AcroForm", f);
    }
    q.adjuntos |= catalogo.remove(b"AF").is_some() | catalogo.remove(b"Collection").is_some();
    // Permisos de firma: con ellos, Adobe da el archivo por alterado
    for k in [&b"Perms"[..], b"DSS", b"Legal", b"Extensions"] {
        catalogo.remove(k);
    }
    // Un PDF/A se abre en Adobe como solo lectura; el nuevo ya no lo es
    let pdfa = catalogo.get(b"Metadata").ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_stream().ok()).is_some_and(|s| {
        let x = crate::codigos::descomprimir(s);
        x.windows(6).any(|v| v == b"pdfaid")
    });
    if pdfa {
        catalogo.remove(b"Metadata");
    }
    *doc.catalog_mut()? = catalogo;
    Ok(q)
}

/// Quita las claves que lanzan algo solas y vacía las acciones prohibidas.
fn desactivar(o: &mut Object, q: &mut Quitado) {
    let d = match o {
        Object::Array(v) => return v.iter_mut().for_each(|x| desactivar(x, q)),
        Object::Dictionary(d) => d,
        Object::Stream(s) => &mut s.dict,
        _ => return,
    };
    q.activo |= d.remove(b"AA").is_some();
    let tipo = d.get(b"S").and_then(Object::as_name).map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
    if ACCIONES_PROHIBIDAS.contains(&tipo.as_str()) && d.get(b"Type").and_then(Object::as_name).ok() != Some(b"StructElem") {
        q.activo = true;
        // Una acción a ninguna parte: los lectores no hacen nada
        *d = lopdf::dictionary! { "S" => "Named", "N" => "Ninguna" };
        return;
    }
    for (_, x) in d.iter_mut() {
        desactivar(x, q);
    }
}

/// Las firmas puestas dejan de ser un campo: su recuadro pasa a formar parte de la página.
fn aplanar_firmas(doc: &mut Document) -> lopdf::Result<()> {
    let mut quitadas: HashSet<ObjectId> = HashSet::new();
    let paginas: Vec<ObjectId> = doc.page_iter().collect();
    for p in paginas {
        let Some(notas) = doc.get_dictionary(p).ok().and_then(|d| lista(doc, d, b"Annots")).cloned() else { continue };
        let mut quedan = Vec::new();
        for o in &notas {
            match (o.as_reference(), diccionario(doc, o)) {
                (Ok(id), Some(d)) if es_firma_puesta(doc, d) => {
                    quitadas.insert(id);
                    quitadas.extend(d.get(b"Parent").and_then(Object::as_reference).ok());
                    let d = d.clone();
                    estampar(doc, p, &d)?;
                }
                _ => quedan.push(o.clone()),
            }
        }
        if quedan.len() != notas.len() {
            doc.get_dictionary_mut(p)?.set("Annots", quedan);
        }
    }
    let Some(mut f) = doc.catalog()?.get(b"AcroForm").ok().and_then(|o| diccionario(doc, o)).cloned() else { return Ok(()) };
    let campos = lista(doc, &f, b"Fields").cloned().unwrap_or_default();
    let queda = |o: &Object| !o.as_reference().is_ok_and(|id| quitadas.contains(&id)) && !diccionario(doc, o).is_some_and(|d| es_firma_puesta(doc, d));
    let campos: Vec<Object> = campos.iter().filter(|o| queda(o)).cloned().collect();
    f.set("Fields", campos);
    doc.catalog_mut()?.set("AcroForm", f);
    Ok(())
}

/// Un campo de firma con valor, propio o heredado.
fn es_firma_puesta(doc: &Document, d: &Dictionary) -> bool {
    let padre = d.get(b"Parent").ok().and_then(|o| diccionario(doc, o));
    let tiene = |k: &[u8]| d.has(k) || padre.is_some_and(|p| p.has(k));
    (nombre(doc, d, b"FT") == "Sig" || padre.is_some_and(|p| nombre(doc, p, b"FT") == "Sig")) && tiene(b"V")
}

/// Dibuja el aspecto de una anotación en la propia página, en el mismo sitio.
fn estampar(doc: &mut Document, pagina: ObjectId, nota: &Dictionary) -> lopdf::Result<()> {
    let aspecto = nota.get(b"AP").ok().and_then(|o| diccionario(doc, o)).and_then(|d| d.get(b"N").ok()).and_then(|o| o.as_reference().ok());
    let (Some(id), Some(&[x0, y0, x1, y1])) = (aspecto, numeros(doc, nota, b"Rect").as_deref()) else { return Ok(()) };
    let Ok(s) = doc.get_object(id).and_then(Object::as_stream) else { return Ok(()) };
    let oculta = nota.get(b"F").and_then(Object::as_i64).unwrap_or(0) & 0b100010 != 0;
    let Some(&[a, b, c, d]) = numeros(doc, &s.dict, b"BBox").as_deref() else { return Ok(()) };
    let m = match numeros(doc, &s.dict, b"Matrix").as_deref() {
        Some(&[a, b, c, d, e, f]) => Matriz([a, b, c, d, e, f]),
        _ => Matriz::IGUAL,
    };
    let p = [m.punto(a, b), m.punto(c, b), m.punto(c, d), m.punto(a, d)];
    let (px, py) = (p.map(|p| p.0), p.map(|p| p.1));
    let (ix, iy) = (px.into_iter().fold(f64::MAX, f64::min), py.into_iter().fold(f64::MAX, f64::min));
    let (w, h) = (px.into_iter().fold(f64::MIN, f64::max) - ix, py.into_iter().fold(f64::MIN, f64::max) - iy);
    if oculta || w <= 0.0 || h <= 0.0 {
        return Ok(());
    }
    let (ex, ey) = ((x1 - x0).abs() / w, (y1 - y0).abs() / h);
    let (tx, ty) = (x0.min(x1) - ix * ex, y0.min(y1) - iy * ey);

    let s = doc.get_object_mut(id)?.as_stream_mut()?;
    s.dict.set("Type", "XObject");
    s.dict.set("Subtype", "Form");
    let mut recursos = {
        let (directo, refs) = doc.get_page_resources(pagina)?;
        directo.or_else(|| refs.iter().find_map(|&r| doc.get_dictionary(r).ok())).cloned().unwrap_or_default()
    };
    let mut dibujos = recursos.get(b"XObject").ok().and_then(|o| diccionario(doc, o)).cloned().unwrap_or_default();
    let nombre = (1..).map(|n| format!("{FIRMA}{n}")).find(|n| !dibujos.has(n.as_bytes())).unwrap_or_default();
    dibujos.set(nombre.clone(), id);
    recursos.set("XObject", dibujos);
    // Lo de antes se encierra entre q y Q para que no mueva el recuadro
    let antes = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let despues = doc.add_object(Stream::new(Dictionary::new(), format!("\nQ q {ex:.6} 0 0 {ey:.6} {tx:.4} {ty:.4} cm /{nombre} Do Q\n").into_bytes()));
    let mut contenido = vec![Object::from(antes)];
    contenido.extend(doc.get_page_contents(pagina).into_iter().map(Object::from));
    contenido.push(despues.into());
    let p = doc.get_dictionary_mut(pagina)?;
    p.set("Contents", contenido);
    p.set("Resources", recursos);
    Ok(())
}
