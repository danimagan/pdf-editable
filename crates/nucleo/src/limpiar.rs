//! Lo que no debe llegar al PDF nuevo: JavaScript, adjuntos, acciones que abren programas, XFA y la firma digital.

use serde::{Deserialize, Serialize};
use crate::codigos::{diccionario, lista, nombre, numeros};
use crate::contenido::Matriz;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::{HashMap, HashSet};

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
    let indice = Indice::leer(doc);
    for o in doc.objects.values_mut() {
        desactivar(o, &indice, &mut q);
    }
    let paginas: Vec<ObjectId> = doc.page_iter().collect();
    for p in paginas {
        let Some(notas) = doc.get_dictionary(p).ok().and_then(|d| lista(doc, d, b"Annots")).cloned() else { continue };
        let permitida = |o: &Object| diccionario(doc, o).is_some_and(|d| !NOTAS_PROHIBIDAS.contains(&nombre(doc, d, b"Subtype").as_str()));
        // El globo de una nota quitada apunta a ella: sin él, tampoco queda dentro del archivo
        let quitadas: HashSet<ObjectId> = notas.iter().filter(|o| !permitida(o)).filter_map(|o| o.as_reference().ok()).collect();
        let suya = |o: &Object| diccionario(doc, o).and_then(|d| d.get(b"Parent").ok()?.as_reference().ok()).is_some_and(|p| quitadas.contains(&p));
        let quedan: Vec<Object> = notas.iter().filter(|o| permitida(o) && !suya(o)).cloned().collect();
        if quedan.len() != notas.len() {
            q.adjuntos = true;
            doc.get_dictionary_mut(p)?.set("Annots", quedan);
        }
    }

    let mut catalogo = doc.catalog()?.clone();
    // La acción de apertura solo se conserva si lleva a una página, y sin las que tenga encadenadas
    if let Some(mut a) = catalogo.get(b"OpenAction").ok().and_then(|o| diccionario(doc, o)).cloned() {
        if nombre(doc, &a, b"S") == "GoTo" {
            a.remove(b"Next");
            catalogo.set("OpenAction", a);
        } else {
            catalogo.remove(b"OpenAction");
        }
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

/// Lo que hace falta saber de los demás objetos para limpiar uno: cualquier valor puede estar en otro.
struct Indice {
    nombres: HashMap<ObjectId, String>,
    /// Los flujos, y los diccionarios con los archivos de un adjunto (`/EF`).
    flujos: HashSet<ObjectId>,
    adjuntos: HashSet<ObjectId>,
}

impl Indice {
    fn leer(doc: &Document) -> Indice {
        let mut i = Indice { nombres: HashMap::new(), flujos: HashSet::new(), adjuntos: HashSet::new() };
        // Un objeto puede ser, a su vez, una referencia a otro
        let reales = || doc.objects.iter().filter_map(|(id, o)| Some((*id, doc.dereference(o).ok()?.1)));
        for (id, o) in reales() {
            match o {
                Object::Name(n) => drop(i.nombres.insert(id, String::from_utf8_lossy(n).into_owned())),
                Object::Stream(_) => drop(i.flujos.insert(id)),
                _ => {}
            }
        }
        i.adjuntos = reales().filter(|(_, o)| i.son_archivos(o)).map(|(id, _)| id).collect();
        i
    }

    fn nombre(&self, d: &Dictionary, clave: &[u8]) -> String {
        match d.get(clave) {
            Ok(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
            Ok(Object::Reference(id)) => self.nombres.get(id).cloned().unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// Es el `/EF` de un adjunto, y no un recurso de la página que se llama igual.
    fn son_archivos(&self, o: &Object) -> bool {
        match o {
            Object::Reference(id) => self.adjuntos.contains(id),
            Object::Dictionary(d) => ["F", "UF", "DOS", "Mac", "Unix"].iter().any(|k| d.get(k.as_bytes()).and_then(Object::as_reference).is_ok_and(|id| self.flujos.contains(&id))),
            _ => false,
        }
    }
}

/// Quita las claves que lanzan algo solas y los archivos adjuntos, y vacía las acciones prohibidas.
fn desactivar(o: &mut Object, indice: &Indice, q: &mut Quitado) {
    let d = match o {
        Object::Array(v) => return v.iter_mut().for_each(|x| desactivar(x, indice, q)),
        Object::Dictionary(d) => d,
        Object::Stream(s) => &mut s.dict,
        _ => return,
    };
    q.activo |= d.remove(b"AA").is_some();
    // JavaScript va en `/JS`, sea cual sea la acción que diga ser
    if d.has(b"S") && d.remove(b"JS").is_some() {
        q.activo = true;
    }
    if d.get(b"EF").is_ok_and(|o| indice.son_archivos(o)) {
        q.adjuntos = true;
        d.remove(b"EF");
        d.remove(b"RF");
    }
    if ACCIONES_PROHIBIDAS.contains(&indice.nombre(d, b"S").as_str()) {
        if d.get(b"Type").and_then(Object::as_name).ok() == Some(b"StructElem") {
            // Una parte de la estructura puede llamarse igual, pero también puede ser una acción disfrazada
            d.set("S", "NonStruct");
        } else {
            q.activo = true;
            // Una acción a ninguna parte: los lectores no hacen nada
            *d = lopdf::dictionary! { "S" => "Named", "N" => "Ninguna" };
            return;
        }
    }
    for (_, x) in d.iter_mut() {
        desactivar(x, indice, q);
    }
}

/// Los dibujos reutilizables que se han copiado sin el texto que ahora va en los campos.
#[derive(Default)]
pub struct Copiados {
    pub originales: HashSet<ObjectId>,
    pub copias: Vec<ObjectId>,
    /// Los que alguna página sigue dibujando.
    pub en_uso: HashSet<ObjectId>,
    /// Las marcas que repetían ese texto y están en otro objeto.
    pub marcas: HashSet<ObjectId>,
}

/// Quita las copias ocultas del texto que ha pasado a los campos: si no, quien recibiera el PDF vería lo que decía antes
/// de cambiarlo.
pub fn olvidar(doc: &mut Document, copiados: &Copiados) {
    // Los dibujos de los que ya hay una copia sin ese texto
    let fuera: HashSet<ObjectId> = copiados.originales.difference(&copiados.en_uso).copied().collect();
    let con_recursos = |o: &Object| o.as_dict().is_ok_and(|d| matches!(d.get(b"Type").and_then(Object::as_name), Ok(b"Page" | b"Pages")));
    let sitios: Vec<ObjectId> = doc.objects.iter().filter(|(_, o)| con_recursos(o)).map(|(id, _)| *id).chain(copiados.copias.iter().copied()).collect();
    for id in sitios {
        let dueno = match doc.get_object(id) {
            Ok(Object::Dictionary(d)) => d,
            Ok(Object::Stream(s)) => &s.dict,
            _ => continue,
        };
        let Some(recursos) = dueno.get(b"Resources").ok().and_then(|o| diccionario(doc, o)) else { continue };
        let Some(dibujos) = recursos.get(b"XObject").ok().and_then(|o| diccionario(doc, o)) else { continue };
        let sobra = |o: &Object| o.as_reference().is_ok_and(|id| fuera.contains(&id));
        if !dibujos.iter().any(|(_, o)| sobra(o)) {
            continue;
        }
        let quedan: Dictionary = dibujos.iter().filter(|(_, o)| !sobra(o)).map(|(k, o)| (k.clone(), o.clone())).collect();
        let mut recursos = recursos.clone();
        recursos.set("XObject", quedan);
        match doc.get_object_mut(id) {
            Ok(Object::Dictionary(d)) => d.set("Resources", recursos),
            Ok(Object::Stream(s)) => s.dict.set("Resources", recursos),
            _ => {}
        }
    }
    for id in &copiados.marcas {
        if let Ok(d) = doc.get_dictionary_mut(*id)
            && let Some(limpio) = marca_sin_texto(d)
        {
            *d = limpio;
        }
    }
    doc.objects.values_mut().for_each(olvidar_en);
}

/// El texto de las partes de la estructura, las miniaturas y lo que se guardan otros programas para ellos.
fn olvidar_en(o: &mut Object) {
    let d = match o {
        Object::Array(v) => return v.iter_mut().for_each(olvidar_en),
        Object::Dictionary(d) => d,
        Object::Stream(s) => &mut s.dict,
        _ => return,
    };
    d.remove(b"PieceInfo");
    d.remove(b"ActualText");
    let es = |k: &[u8], n: &[u8]| d.get(k).and_then(Object::as_name).is_ok_and(|v| v == n);
    if es(b"Type", b"Page") {
        d.remove(b"Thumb");
    } else if es(b"Type", b"StructElem") || (d.has(b"S") && d.has(b"P") && (d.has(b"K") || d.has(b"Pg"))) {
        // La descripción de una imagen no es texto de la página
        if !es(b"S", b"Figure") && !es(b"S", b"Formula") {
            d.remove(b"Alt");
        }
        d.remove(b"E");
        d.remove(b"T");
    }
    d.iter_mut().for_each(|(_, x)| olvidar_en(x));
}

/// La marca de un trozo de la página, sin el texto que repita. `None` si no repite ninguno.
pub fn marca_sin_texto(d: &Dictionary) -> Option<Dictionary> {
    let sobra = |k: &[u8]| matches!(k, b"ActualText" | b"Alt" | b"E");
    d.iter().any(|(k, _)| sobra(k)).then(|| d.iter().filter(|(k, _)| !sobra(k)).map(|(k, o)| (k.clone(), o.clone())).collect())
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
