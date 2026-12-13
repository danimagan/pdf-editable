//! Crea los campos de formulario encima de la página, con el aspecto original hasta que se editan.

use crate::codigos::{diccionario, lista};
use crate::contenido::{Caja, Estilo, Interpretado};
use crate::lineas::{Linea, desgirar, girar};
use crate::tipografia::{Catalogo, Completa};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use std::collections::HashMap;

/// Separación entre el borde del campo y la letra. Con 2 puntos, Adobe Acrobat no mueve el texto al editarlo.
const MARGEN: f64 = 2.0;

/// Las fuentes completas ya incrustadas, para no repetirlas en cada campo.
#[derive(Default)]
pub struct Incrustadas {
    /// Por nombre de la fuente del PDF: nombre del recurso y medidas. `None` si no hay ninguna que sirva.
    hechas: HashMap<String, Option<Incrustada>>,
    por_nombre: HashMap<String, Incrustada>,
    recursos: Dictionary,
}

#[derive(Clone)]
struct Incrustada {
    recurso: String,
    ascendente: f64,
    descendente: f64,
    misma: bool,
}

/// Un campo ya creado.
pub struct Campo {
    pub id: ObjectId,
    /// Lo que ocupa su texto original en la página.
    pub zona: Caja,
    /// Se escribe con la misma letra del PDF, no con una parecida.
    pub misma_letra: bool,
}

impl Incrustadas {
    fn buscar(&mut self, doc: &mut Document, catalogo: &Catalogo, f: &crate::codigos::Fuente) -> Option<Incrustada> {
        if let Some(i) = self.hechas.get(&f.nombre) {
            return i.clone();
        }
        let i = catalogo.buscar(f).map(|c| match self.por_nombre.get(&c.nombre) {
            Some(i) => i.clone(),
            None => {
                let i = Incrustada { recurso: format!("PE{}", self.por_nombre.len() + 1), ascendente: c.ascendente, descendente: c.descendente, misma: c.misma };
                self.por_nombre.insert(c.nombre.clone(), i.clone());
                self.recursos.set(i.recurso.clone(), incrustar(doc, c));
                i
            }
        });
        self.hechas.insert(f.nombre.clone(), i.clone());
        i
    }

    /// Añade los campos y sus fuentes al formulario del documento, que puede existir ya.
    pub fn cerrar(self, doc: &mut Document, campos: Vec<Object>) -> lopdf::Result<()> {
        if campos.is_empty() {
            return Ok(());
        }
        let anterior = doc.catalog()?.get(b"AcroForm").ok().and_then(|o| diccionario(doc, o)).cloned().unwrap_or_default();
        let mut todos = lista(doc, &anterior, b"Fields").cloned().unwrap_or_default();
        todos.extend(campos);
        let mut dr = anterior.get(b"DR").ok().and_then(|o| diccionario(doc, o)).cloned().unwrap_or_default();
        let mut fuentes = dr.get(b"Font").ok().and_then(|o| diccionario(doc, o)).cloned().unwrap_or_default();
        for (k, v) in self.recursos.iter() {
            fuentes.set(k.clone(), v.clone());
        }
        dr.set("Font", fuentes);
        let mut nuevo = anterior;
        nuevo.set("Fields", todos);
        nuevo.set("DR", dr);
        // Con NeedAppearances, los lectores vuelven a dibujar todos los campos al abrir y se pierde el aspecto original
        nuevo.remove(b"NeedAppearances");
        let id = doc.add_object(nuevo);
        doc.catalog_mut()?.set("AcroForm", id);
        Ok(())
    }
}

/// TrueType simple con WinAnsiEncoding y su nombre real: el formato que conserva la letra al editar en Adobe Acrobat.
fn incrustar(doc: &mut Document, c: Completa) -> ObjectId {
    let mut programa = Stream::new(dictionary! { "Length1" => c.ttf.len() as i64 }, c.ttf);
    let _ = programa.compress();
    let archivo = doc.add_object(programa);
    let nombre = Object::Name(c.nombre.into_bytes());
    let senales = 32 | c.fija as i64 | (c.serifa as i64) << 1 | (c.cursiva as i64) << 6;
    let descriptor = doc.add_object(dictionary! {
        "Type" => "FontDescriptor", "FontName" => nombre.clone(), "Flags" => senales,
        "FontBBox" => c.caja.iter().map(|v| real(*v)).collect::<Vec<_>>(),
        "ItalicAngle" => if c.cursiva { -12 } else { 0 }, "Ascent" => real(c.ascendente), "Descent" => real(c.descendente),
        "CapHeight" => 700, "StemV" => if c.negrita { 140 } else { 80 }, "FontFile2" => archivo,
    });
    doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => nombre, "Encoding" => "WinAnsiEncoding", "FirstChar" => 32, "LastChar" => 255,
        "Widths" => c.anchos.iter().map(|a| Object::Integer(a.round() as i64)).collect::<Vec<_>>(), "FontDescriptor" => descriptor,
    })
}

/// Un número con tres decimales: de sobra para una página, y no engorda el archivo.
fn real(v: f64) -> Object {
    Object::Real((v * 1000.0).round() / 1000.0)
}

fn n(v: f64) -> String {
    let t = format!("{v:.4}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" || t.is_empty() { "0".into() } else { t.into() }
}

fn utf16(t: &str) -> Object {
    let b = [0xFE, 0xFF].into_iter().chain(t.encode_utf16().flat_map(u16::to_be_bytes)).collect();
    Object::String(b, StringFormat::Hexadecimal)
}

/// Crea un campo por línea y devuelve los creados, con el índice de su línea. Las líneas sin una letra con la que
/// escribir se quedan sin campo.
#[allow(clippy::too_many_arguments)]
pub fn campos(
    doc: &mut Document,
    pagina: ObjectId,
    numero_pagina: usize,
    p: &Interpretado,
    lineas: &[Linea],
    color_leido: impl Fn((f64, f64)) -> Option<[f64; 3]>,
    catalogo: &Catalogo,
    fuentes: &mut Incrustadas,
) -> Vec<(usize, Campo)> {
    let mut v = Vec::new();
    for (i, l) in lineas.iter().enumerate() {
        let estilo = &p.glifos[l.glifos[0]].estilo;
        let Some(letra) = fuentes.buscar(doc, catalogo, &p.fuentes[estilo.fuente]) else { continue };
        let (abajo, arriba) = (l.base + letra.descendente * l.cuerpo / 1000.0 - 1.0, l.base + letra.ascendente * l.cuerpo / 1000.0 + 1.0);
        let (izquierda, derecha) = if l.a_la_derecha { (l.limite, l.fin + MARGEN) } else { (l.inicio - MARGEN, l.limite) };
        let (ancho, alto) = (derecha - izquierda, arriba - abajo);
        let (a, b) = (desgirar((izquierda, abajo), l.giro), desgirar((derecha, arriba), l.giro));
        let rect = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
        let (a, b) = (desgirar((l.inicio, abajo), l.giro), desgirar((l.fin, arriba), l.giro));
        let zona = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];

        let (ordenes, recursos) = aspecto(p, l, (izquierda, abajo));
        let (cos, sen) = [(1, 0), (0, 1), (-1, 0), (0, -1)][l.giro as usize];
        let mut dibujo = Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), real(ancho), real(alto)],
            "Matrix" => vec![cos.into(), sen.into(), (-sen).into(), cos.into(), 0.into(), 0.into()], "Resources" => recursos },
            ordenes,
        );
        let _ = dibujo.compress();
        let dibujo = doc.add_object(dibujo);
        let color = color_de_campo(estilo, || color_leido(p.glifos[l.glifos[0]].origen()));
        let mut campo = dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "T" => Object::string_literal(format!("pe_{numero_pagina}_{}", i + 1)),
            "V" => utf16(&l.texto), "DV" => utf16(&l.texto), "Rect" => rect.map(real).to_vec(), "F" => 4, "P" => pagina,
            // No desplazar el texto dentro del campo: lo que no cabe, no se puede escribir
            "Ff" => 1 << 23, "DA" => Object::string_literal(format!("/{} {} Tf {color}", letra.recurso, n((l.cuerpo * 100.0).round() / 100.0))),
            "AP" => dictionary! { "N" => dibujo },
        };
        if l.a_la_derecha {
            campo.set("Q", 2);
        }
        if l.giro != 0 {
            campo.set("MK", dictionary! { "R" => l.giro as i64 * 90 });
        }
        v.push((i, Campo { id: doc.add_object(campo), zona, misma_letra: letra.misma }));
    }
    v
}

/// El color para escribir: los campos solo admiten gris, RGB y CMYK. Los demás se toman de como lo dibuja PDFium.
fn color_de_campo(e: &Estilo, leido: impl Fn() -> Option<[f64; 3]>) -> String {
    let t = String::from_utf8_lossy(&e.relleno).trim().to_string();
    let simple = e.recursos.is_empty() && t.split_whitespace().last().is_some_and(|o| matches!(o, "g" | "rg" | "k"));
    if simple {
        return t;
    }
    match leido() {
        Some([r, g, b]) => format!("{} {} {} rg", n(r), n(g), n(b)),
        None => "0 g".into(),
    }
}

/// Las mismas letras, con su fuente y en su sitio, respecto a la esquina del campo.
fn aspecto(p: &Interpretado, l: &Linea, esquina: (f64, f64)) -> (Vec<u8>, Dictionary) {
    let mut sal: Vec<u8> = b"/Tx BMC\nq\nBT\n".to_vec();
    let mut recursos = Dictionary::new();
    let mut poner = |tipo: &str, nombre: &[u8], objeto: &Object| {
        let mut d = recursos.get(tipo.as_bytes()).and_then(Object::as_dict).cloned().unwrap_or_default();
        d.set(nombre.to_vec(), objeto.clone());
        recursos.set(tipo, d);
    };
    let e = &p.glifos[l.glifos[0]].estilo;
    for r in &e.recursos {
        poner(r.tipo, &r.nombre, &r.objeto);
    }
    poner("Font", b"F0", &p.fuentes[e.fuente].objeto);
    for o in [&e.estados, &e.relleno, &e.contorno] {
        sal.extend(o);
    }
    if e.modo != 0 {
        sal.extend(format!("{} Tr\n", e.modo).bytes());
    }
    let mut tamano = 0.0;
    let mut i = 0;
    while i < l.glifos.len() {
        let g = &p.glifos[l.glifos[i]];
        if g.estilo.tamano != tamano {
            tamano = g.estilo.tamano;
            sal.extend(format!("/F0 {} Tf\n", n(tamano)).bytes());
        }
        // La matriz sin el tamaño, girada para que la línea quede horizontal dentro del campo
        let m = g.m.0;
        let (x, y) = girar(g.origen(), l.giro);
        let (a, c) = (girar((m[0], m[1]), l.giro), girar((m[2], m[3]), l.giro));
        let t = [a.0 / tamano, a.1 / tamano, c.0 / tamano, c.1 / tamano, x - esquina.0, y - esquina.1];
        sal.extend(format!("{} {} {} {} {} {} Tm\n[", n6(t[0]), n6(t[1]), n6(t[2]), n6(t[3]), n(t[4]), n(t[5])).bytes());
        // Las siguientes de la misma orden, con el salto exacto entre una y otra
        loop {
            let g = &p.glifos[l.glifos[i]];
            sal.push(b'<');
            sal.extend(g.bytes.iter().flat_map(|b| format!("{b:02X}").into_bytes()));
            sal.push(b'>');
            i += 1;
            let Some(s) = l.glifos.get(i).map(|&k| &p.glifos[k]) else { break };
            if s.m.0[..4] != m[..4] || s.estilo.tamano != tamano {
                break;
            }
            let (dx, dy) = (s.m.0[4] - g.m.0[4], s.m.0[5] - g.m.0[5]);
            let det = g.m.determinante();
            let (em, sube) = ((dx * m[3] - dy * m[2]) / det, (dy * m[0] - dx * m[1]) / det);
            if sube.abs() > 0.0005 {
                break;
            }
            let salto = g.ancho - em * 1000.0;
            if salto.abs() > 0.01 {
                sal.extend(n(salto).bytes());
            }
        }
        sal.extend(b"] TJ\n");
    }
    sal.extend(b"ET\nQ\nEMC\n");
    (sal, recursos)
}

fn n6(v: f64) -> String {
    if (v - v.round()).abs() < 1e-7 { (v.round() as i64).to_string() } else { format!("{v:.7}") }
}
