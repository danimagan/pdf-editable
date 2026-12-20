//! Crea los campos de formulario encima de la página, con el aspecto original hasta que se editan.

use crate::aspecto::{JUSTIFICADO, Letra};
use crate::codigos::{Fuente, diccionario, lista};
use crate::contenido::{Caja, Color, Estilo, Interpretado};
use crate::lineas::{Leidas, Linea, desgirar, girar};
use crate::completar::{Contornos, completar};
use crate::tipografia::{Catalogo, Completa, Muestra};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use std::collections::{HashMap, HashSet};

/// Separación entre el borde del campo y la letra. Con 1 punto y sin declarar borde, ni Chrome ni Adobe Acrobat mueven el
/// texto a los lados al editarlo. Medido en Chrome y comprobado a mano en Acrobat el 13/12/2026.
pub const MARGEN: f64 = 1.0;
/// Hueco encima y debajo de la letra, para que ningún lector corte las que bajan (`ç`, `g`). Tiene que ser el mismo a
/// los dos lados: el texto se centra en el campo.
pub const HUECO: f64 = 2.0;

const DE_SIMBOLOS: [&str; 6] = ["wingdings", "webdings", "symbol", "dingbats", "marlett", "fontawesome"];

/// Las fuentes completas ya incrustadas, para no repetirlas en cada campo.
pub struct Incrustadas<'a> {
    letras: &'a Letras,
    /// Por nombre de la fuente del PDF: nombre del recurso y medidas. `None` si no hay ninguna que sirva.
    hechas: HashMap<String, Option<Incrustada>>,
    por_nombre: HashMap<String, Incrustada>,
    /// Las mismas con otro espaciado: por recurso y lo que se suma a las letras y al espacio, en décimas de milésima.
    espaciadas: HashMap<(String, i64, i64), (String, ObjectId)>,
    /// Las mismas con una raya debajo, para los enlaces: por recurso y espaciado.
    rayadas: HashMap<(String, i64, i64), Option<(String, ObjectId)>>,
    /// Las fuentes que ya tienen un nombre especial, por su recurso.
    especiales: Vec<String>,
    recursos: Dictionary,
}

/// Lo que se sabe de las letras de todo el documento, por nombre de su fuente.
#[derive(Default)]
pub struct Letras {
    pub muestras: HashMap<String, Muestra>,
    pub contornos: HashMap<String, Contornos>,
}

impl Letras {
    /// Apunta el ancho y el alto de las letras de una página.
    pub fn apuntar(&mut self, p: &Interpretado, leidas: &Leidas) {
        for g in &p.glifos {
            let Some(t) = g.texto.clone().or_else(|| leidas.buscar(g.origen())) else { continue };
            let mut t = t.chars();
            let (Some(c), None) = (t.next(), t.next()) else { continue };
            let nombre = &p.fuentes[g.estilo.fuente].nombre;
            if !self.muestras.contains_key(nombre) {
                self.muestras.insert(nombre.clone(), Muestra::new());
            }
            let (m, cuerpo) = (g.m.0, g.cuerpo().max(1e-6));
            if let Some(v) = self.muestras.get_mut(nombre) {
                v.entry(c).or_insert_with(|| (g.ancho * m[0].hypot(m[1]) / cuerpo, leidas.alto(g.origen()).map(|a| a * 1000.0 / cuerpo)));
            }
        }
    }
}

/// Chrome busca otra fuente para estos signos (comillas, rayas, puntos suspensivos y viñeta), y los dibuja mal, salvo que
/// el recurso se llame así. La fuente sigue siendo la del campo: solo cambia el nombre con el que la llama.
pub const ESPECIALES: [&str; 4] = ["Wingdings", "Wingdings2", "Wingdings3", "Webdings"];

/// El primer nombre especial que sirve para una fuente. `suyo` dice si ese nombre ya es de ella, o `None` si está libre.
/// Si no queda ninguno, el primero.
pub fn especial_libre(suyo: impl Fn(&str) -> Option<bool>) -> &'static str {
    ESPECIALES.into_iter().find(|n| suyo(n) == Some(true)).or_else(|| ESPECIALES.into_iter().find(|n| suyo(n).is_none())).unwrap_or(ESPECIALES[0])
}

pub fn lleva_especiales(t: &str) -> bool {
    t.chars().any(|c| ('\u{2000}'..='\u{206F}').contains(&c))
}

#[derive(Clone)]
struct Incrustada {
    recurso: String,
    fuente: ObjectId,
    anchos: std::rc::Rc<Vec<f64>>,
    ascendente: f64,
    descendente: f64,
    misma: bool,
    completada: bool,
    /// Cuánto hay que agrandarla para que sus letras sean igual de altas que las del PDF.
    escala: f64,
    /// Los caracteres que sabe dibujar.
    tiene: std::rc::Rc<HashSet<char>>,
}

/// Un campo ya creado.
pub struct Campo {
    pub id: ObjectId,
    /// Lo que ocupa su texto original en la página.
    pub zona: Caja,
    /// Se escribe con la misma letra del PDF, no con una parecida.
    pub misma_letra: bool,
    /// Con las letras que trae el PDF, completadas con las de una parecida.
    pub completada: bool,
}

impl<'a> Incrustadas<'a> {
    pub fn new(letras: &'a Letras) -> Incrustadas<'a> {
        Incrustadas { letras, hechas: HashMap::new(), por_nombre: HashMap::new(), espaciadas: HashMap::new(), rayadas: HashMap::new(), especiales: Vec::new(), recursos: Dictionary::new() }
    }

    fn buscar(&mut self, doc: &mut Document, catalogo: &Catalogo, f: &Fuente) -> Option<Incrustada> {
        if let Some(i) = self.hechas.get(&f.nombre) {
            return i.clone();
        }
        let vacia = Muestra::new();
        let muestra = self.letras.muestras.get(&f.nombre).unwrap_or(&vacia);
        let elegida = catalogo.buscar(f, muestra).map(|c| {
            let propias = self.letras.contornos.get(&f.nombre).filter(|_| !c.misma && !f.restringida);
            propias.and_then(|p| completar(&f.nombre, p, muestra, &c)).unwrap_or(c)
        });
        let i = elegida.map(|c| self.poner(doc, &c));
        self.hechas.insert(f.nombre.clone(), i.clone());
        i
    }

    /// Incrusta la fuente, o la reutiliza si ya está.
    fn poner(&mut self, doc: &mut Document, c: &Completa) -> Incrustada {
        if let Some(i) = self.por_nombre.get(&c.nombre) {
            return Incrustada { misma: c.misma, escala: c.escala, ..i.clone() };
        }
        let i = Incrustada {
            recurso: format!("PE{}", self.por_nombre.len() + 1), fuente: incrustar(doc, c.clone()), anchos: c.anchos.clone().into(), ascendente: c.ascendente,
            descendente: c.descendente, misma: c.misma, completada: c.completada, escala: c.escala, tiene: c.tiene().into(),
        };
        self.recursos.set(i.recurso.clone(), i.fuente);
        self.por_nombre.insert(c.nombre.clone(), i.clone());
        i
    }

    /// El recurso con el que se escribe ese texto con esa fuente y ese espaciado, en milésimas.
    pub fn para_texto(&mut self, doc: &mut Document, c: &Completa, suma: (f64, f64), texto: &str) -> (String, ObjectId) {
        let letra = self.poner(doc, c);
        let (recurso, fuente) = self.espaciada(doc, &letra, suma);
        (if lleva_especiales(texto) { self.especial(&letra, fuente).into() } else { recurso }, fuente)
    }

    /// La fuente con algo más (o menos) de sitio tras cada letra y tras cada espacio, en milésimas: es la forma de
    /// conservar al editar el espaciado de un texto justificado. Los lectores hacen caso de los anchos que declara la
    /// fuente, pero no de las órdenes de espaciado del campo.
    fn espaciada(&mut self, doc: &mut Document, letra: &Incrustada, (letras, espacio): (f64, f64)) -> (String, ObjectId) {
        let clave = (letra.recurso.clone(), (letras * 10.0).round() as i64, (espacio * 2.0).round() as i64);
        if clave.1 == 0 && clave.2 == 0 {
            return (letra.recurso.clone(), letra.fuente);
        }
        if let Some(v) = self.espaciadas.get(&clave) {
            return v.clone();
        }
        let (letras, espacio) = (clave.1 as f64 / 10.0, clave.2 as f64 / 2.0);
        let f = con_espaciado(&doc.get_dictionary(letra.fuente).cloned().unwrap_or_default(), &letra.anchos, letras, espacio);
        let v = (format!("{}_{}", letra.recurso, self.espaciadas.len() + 1), doc.add_object(f));
        self.recursos.set(v.0.clone(), v.1);
        self.espaciadas.insert(clave, v.clone());
        v
    }

    /// La fuente con una raya debajo de cada letra y ese espaciado: así, los enlaces siguen subrayados al editarlos.
    fn rayada(&mut self, doc: &mut Document, letra: &Incrustada, (letras, espacio): (f64, f64)) -> Option<(String, ObjectId)> {
        let clave = (letra.recurso.clone(), (letras * 10.0).round() as i64, (espacio * 2.0).round() as i64);
        if let Some(v) = self.rayadas.get(&clave) {
            return v.clone();
        }
        // La de partida no hace falta en el documento: solo la que ya tiene el espaciado
        let rayada = Letra::leer(doc, doc.get_dictionary(letra.fuente).ok()?).and_then(|l| l.derivar(&mut Document::new(), false, false, true));
        let f = rayada.and_then(|l| l.con_espaciado(doc, clave.1 as f64 / 10.0, clave.2 as f64 / 2.0));
        let v = f.map(|f| (format!("{}_S{}", letra.recurso, self.rayadas.len() + 1), doc.add_object(f)));
        if let Some((nombre, id)) = &v {
            self.recursos.set(nombre.clone(), *id);
        }
        self.rayadas.insert(clave, v.clone());
        v
    }

    /// Un nombre especial para esa fuente, el mismo con cualquier espaciado. Chrome usa la que el propio campo lleva con
    /// ese nombre; Acrobat, la del formulario, que puede tener otro espaciado. Si ya no quedan, repite el primero.
    fn especial(&mut self, letra: &Incrustada, fuente: ObjectId) -> &'static str {
        if let Some(i) = self.especiales.iter().position(|r| *r == letra.recurso) {
            return ESPECIALES[i];
        }
        let Some(nombre) = ESPECIALES.get(self.especiales.len()) else { return ESPECIALES[0] };
        self.especiales.push(letra.recurso.clone());
        self.recursos.set(*nombre, fuente);
        nombre
    }

    /// Las letras de esas líneas que no se podrían volver a escribir: símbolos que la fuente del campo no tiene. Si se
    /// editaran, desaparecerían.
    pub fn sin_dibujo(&mut self, doc: &mut Document, catalogo: &Catalogo, p: &Interpretado, leidas: &Leidas, lineas: &[Linea]) -> Vec<usize> {
        let mut v = Vec::new();
        for l in lineas {
            let fuente = p.glifos[l.glifos[0]].estilo.fuente;
            // En las fuentes de símbolos, una «l» es una viñeta: con otra fuente se vería una ele
            if DE_SIMBOLOS.iter().any(|n| p.fuentes[fuente].nombre.to_lowercase().contains(n)) {
                v.extend(&l.glifos);
                continue;
            }
            let Some(letra) = self.buscar(doc, catalogo, &p.fuentes[fuente]) else { continue };
            v.extend(l.glifos.iter().filter(|&&g| {
                let t = p.glifos[g].texto.clone().or_else(|| leidas.buscar(p.glifos[g].origen())).unwrap_or_default();
                let escrito = crate::lineas::como_se_escribe(&t);
                // Lo que se queda en nada al escribirlo, se perdería
                (escrito.is_empty() && !t.is_empty()) || escrito.chars().any(|c| !letra.tiene.contains(&c))
            }));
        }
        v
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

/// La fuente con `letras` milésimas más tras cada letra y `espacio` tras cada espacio.
pub fn con_espaciado(fuente: &Dictionary, anchos: &[f64], letras: f64, espacio: f64) -> Dictionary {
    let ancho = |(i, a): (usize, &f64)| match i + 0x20 {
        _ if *a <= 0.0 => 0.into(),
        0x20 | 0xA0 => real((a + espacio).max(1.0)),
        _ => real((a + letras).max(1.0)),
    };
    let mut f = fuente.clone();
    f.set("Widths", anchos.iter().enumerate().map(ancho).collect::<Vec<Object>>());
    f
}

/// Esa línea está justificada: tiene los espacios cambiados y acaba en el mismo margen que otra de la página. No tienen que
/// empezar a la vez: la primera de un párrafo puede ir detrás de un título en negrita.
pub fn justificada(lineas: &[Linea], l: &Linea, palabras: f64) -> bool {
    palabras.abs() > 10.0
        && l.texto.trim().contains(' ')
        && lineas.iter().any(|o| !std::ptr::eq(o, l) && o.giro == l.giro && (o.fin - l.fin).abs() < 0.4 && (o.base - l.base).abs() > 0.5 * l.cuerpo)
}

/// Lo que hay que sumar a cada letra y a cada espacio, en milésimas, para que el texto ocupe al editarlo lo mismo que
/// antes. Y dónde acaba, contando ese espaciado también tras la última letra.
fn espaciado(p: &Interpretado, leidas: &Leidas, l: &Linea, letra: &Incrustada, cuerpo: f64) -> ((f64, f64), f64) {
    let ancho = |t: &str| -> f64 {
        crate::lineas::como_se_escribe(t).chars().map(|c| crate::tipografia::codigo(c).map_or(0.0, |k| letra.anchos[k as usize - 0x20])).sum::<f64>() * cuerpo / 1000.0
    };
    // Principio y texto de cada letra, sin las repetidas encima de otra
    let mut v: Vec<(f64, String)> = Vec::new();
    for &i in &l.glifos {
        let g = &p.glifos[i];
        let x = girar(g.origen(), l.giro).0;
        let t = g.texto.clone().or_else(|| leidas.buscar(g.origen())).unwrap_or_else(|| " ".into());
        if v.last().is_none_or(|u| u.1 != t || x - u.0 > 0.12 * l.cuerpo) {
            v.push((x, t));
        }
    }
    let blanco = |t: &str| t.chars().all(char::is_whitespace);
    let (mut letras, mut espacios) = ((0.0, 0usize), (0.0, 0usize));
    for par in v.windows(2) {
        let sobra = par[1].0 - par[0].0 - ancho(&par[0].1);
        let hueco = par[1].0 - par[0].0 - ancho(&par[0].1) > crate::lineas::HUECO_PALABRA * l.cuerpo;
        if blanco(&par[0].1) {
            espacios = (espacios.0 + sobra, espacios.1 + 1);
        } else if hueco && !blanco(&par[1].1) {
            // Entre esas dos hay un espacio que el PDF no escribe
            espacios = (espacios.0 + sobra - ancho(" "), espacios.1 + 1);
        } else {
            letras = (letras.0 + sobra, letras.1 + par[0].1.chars().count().max(1));
        }
    }
    let media = |(suma, n): (f64, usize), min: f64, max: f64| if n == 0 { 0.0 } else { (suma / n as f64 / cuerpo * 1000.0).clamp(min, max) };
    let (a, b) = (media(letras, -200.0, 1000.0), media(espacios, -150.0, 4000.0));
    // Una diferencia que no se ve no merece otra fuente
    let nota = |(_, n): (f64, usize), v: f64| (v * n as f64 * cuerpo / 1000.0).abs() > 0.4;
    let suma = if nota(letras, a) || nota(espacios, b) { (a, b) } else { (0.0, 0.0) };
    let fin = v.last().map_or(l.fin, |u| u.0 + ancho(&u.1) + suma.0 * cuerpo / 1000.0);
    (suma, fin)
}

/// TrueType simple con WinAnsiEncoding y su nombre real: el formato que conserva la letra al editar en Adobe Acrobat.
pub fn incrustar(doc: &mut Document, c: Completa) -> ObjectId {
    // Adobe centra la línea en el campo según la altura de la caja de la fuente y el descendente. Con una caja que va
    // del descendente al ascendente, el texto no se mueve de su sitio al editarlo
    let ttf = crate::tipografia::ajustar_caja(c.ttf, c.unidades, c.descendente, c.ascendente);
    let mut programa = Stream::new(dictionary! { "Length1" => ttf.len() as i64 }, ttf);
    let _ = programa.compress();
    let archivo = doc.add_object(programa);
    let nombre = Object::Name(c.nombre.into_bytes());
    let senales = 32 | c.fija as i64 | (c.serifa as i64) << 1 | (c.cursiva as i64) << 6;
    let descriptor = doc.add_object(dictionary! {
        "Type" => "FontDescriptor", "FontName" => nombre.clone(), "Flags" => senales,
        "FontBBox" => vec![real(c.ancho_caja.0), real(c.descendente), real(c.ancho_caja.1), real(c.ascendente)],
        "ItalicAngle" => if c.cursiva { -12 } else { 0 }, "Ascent" => real(c.ascendente), "Descent" => real(c.descendente),
        "CapHeight" => 700, "StemV" => if c.negrita { 140 } else { 80 }, "FontFile2" => archivo,
    });
    doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => nombre, "Encoding" => "WinAnsiEncoding", "FirstChar" => 32, "LastChar" => 255,
        "Widths" => c.anchos.iter().map(|a| Object::Integer(a.round() as i64)).collect::<Vec<_>>(), "FontDescriptor" => descriptor,
    })
}

/// Un número con tres decimales: de sobra para una página, y no engorda el archivo.
pub(crate) fn real(v: f64) -> Object {
    Object::Real((v * 1000.0).round() / 1000.0)
}

pub fn n(v: f64) -> String {
    let t = format!("{v:.4}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" || t.is_empty() { "0".into() } else { t.into() }
}

pub fn utf16(t: &str) -> Object {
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
    leidas: &Leidas,
    lineas: &[Linea],
    color_leido: impl Fn((f64, f64)) -> Option<[f64; 3]>,
    catalogo: &Catalogo,
    fuentes: &mut Incrustadas,
) -> Vec<(usize, Campo)> {
    let mut v = Vec::new();
    for (i, l) in lineas.iter().enumerate() {
        let estilo = &p.glifos[l.glifos[0]].estilo;
        let Some(letra) = fuentes.buscar(doc, catalogo, &p.fuentes[estilo.fuente]) else { continue };
        let cuerpo = l.cuerpo * letra.escala;
        let (abajo, arriba) = (l.base + letra.descendente * cuerpo / 1000.0 - HUECO, l.base + letra.ascendente * cuerpo / 1000.0 + HUECO);
        let (suma, fin) = espaciado(p, leidas, l, &letra, cuerpo);
        let rayada = l.subrayado.and_then(|_| fuentes.rayada(doc, &letra, suma));
        let (mut recurso, fuente) = rayada.unwrap_or_else(|| fuentes.espaciada(doc, &letra, suma));
        let (izquierda, derecha) = if l.a_la_derecha { (l.limite, fin + MARGEN) } else { (l.inicio - MARGEN, l.limite.max(fin + MARGEN)) };
        let (ancho, alto) = (derecha - izquierda, arriba - abajo);
        let (a, b) = (desgirar((izquierda, abajo), l.giro), desgirar((derecha, arriba), l.giro));
        let rect = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
        let (a, b) = (desgirar((l.inicio, abajo), l.giro), desgirar((l.fin, arriba), l.giro));
        let zona = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];

        let leido = || color_leido(p.glifos[l.glifos[0]].origen());
        let color = orden_de_color(&estilo.relleno, false, leido);
        let contorno = estilo.contorno.as_ref().map(|(c, grosor)| format!("{} {} w", orden_de_color(c, true, leido), n(*grosor)));
        let (ordenes, recursos) = aspecto(p, l, (izquierda, abajo), &color, contorno);
        let (mut ordenes, mut recursos) = (ordenes, recursos);
        if lleva_especiales(&l.texto) {
            recurso = fuentes.especial(&letra, fuente).into();
            if let Ok(f) = recursos.get_mut(b"Font").and_then(Object::as_dict_mut) {
                f.set(recurso.clone(), fuente);
            }
        }
        if let Some(t) = l.subrayado.map(|t| &p.trazos[t]) {
            let [x0, y0, x1, y1] = t.caja;
            let fin = ordenes.len() - b"EMC\n".len();
            let (x0, y0, x1, y1) = (x0 - izquierda, y0 - abajo, x1 - izquierda, y1 - abajo);
            let color = orden_de_color(&t.color, t.linea, || None);
            let raya = if t.linea {
                let y = n((y0 + y1) / 2.0);
                format!("q {color} {} w {} {y} m {} {y} l S Q\n", n(y1 - y0), n(x0), n(x1))
            } else {
                format!("q {color} {} {} {} {} re f Q\n", n(x0), n(y0), n(x1 - x0), n(y1 - y0))
            };
            ordenes.splice(fin..fin, raya.into_bytes());
        }
        let (cos, sen) = [(1, 0), (0, 1), (-1, 0), (0, -1)][l.giro as usize];
        let mut dibujo = Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), real(ancho), real(alto)],
            "Matrix" => vec![cos.into(), sen.into(), (-sen).into(), cos.into(), 0.into(), 0.into()], "Resources" => recursos },
            ordenes,
        );
        let _ = dibujo.compress();
        let dibujo = doc.add_object(dibujo);
        let mut campo = dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "T" => Object::string_literal(format!("pe_{numero_pagina}_{}", i + 1)),
            "V" => utf16(&l.texto), "Rect" => rect.map(real).to_vec(), "F" => 4, "P" => pagina,
            // No desplazar el texto dentro del campo: lo que no cabe, no se puede escribir
            "Ff" => 1 << 23, "DA" => Object::string_literal(format!("/{} {} Tf {color}", recurso, n((cuerpo * 100.0).round() / 100.0))),
            "AP" => dictionary! { "N" => dibujo },
        };
        if l.a_la_derecha {
            campo.set("Q", 2);
        } else if justificada(lineas, l, suma.1 - suma.0) {
            // Para que el editor pueda volver a justificarla al mismo ancho
            campo.set(JUSTIFICADO, real(fin - l.inicio));
        }
        if l.giro != 0 {
            campo.set("MK", dictionary! { "R" => l.giro as i64 * 90 });
        }
        v.push((i, Campo { id: doc.add_object(campo), zona, misma_letra: letra.misma, completada: letra.completada }));
    }
    v
}

/// La orden que pone un color. Los que no se saben traducir se toman de como los dibuja PDFium.
fn orden_de_color(c: &Color, contorno: bool, leido: impl Fn() -> Option<[f64; 3]>) -> String {
    let v = match c {
        Color::Simple(v) => v.clone(),
        Color::Otro(_) => leido().map_or(vec![0.0], |v| v.to_vec()),
    };
    let orden = match (v.len(), contorno) {
        (1, false) => "g",
        (3, false) => "rg",
        (_, false) => "k",
        (1, true) => "G",
        (3, true) => "RG",
        (_, true) => "K",
    };
    v.iter().map(|x| n(*x) + " ").collect::<String>() + orden
}

/// Las mismas letras, con su fuente y en su sitio, respecto a la esquina del campo.
fn aspecto(p: &Interpretado, l: &Linea, esquina: (f64, f64), color: &str, contorno: Option<String>) -> (Vec<u8>, Dictionary) {
    let mut sal: Vec<u8> = b"/Tx BMC\nq\n".to_vec();
    let e: &Estilo = &p.glifos[l.glifos[0]].estilo;
    let mut recursos = dictionary! { "Font" => dictionary! { "F0" => p.fuentes[e.fuente].objeto.clone() } };
    // Solo lo imprescindible: con los estados gráficos del documento, Adobe no dibuja el campo
    let f = &e.efecto;
    if f.alfa < 1.0 || (contorno.is_some() && f.alfa_contorno < 1.0) || !f.mezcla.is_empty() {
        let mezcla = if f.mezcla.is_empty() { "Normal" } else { &f.mezcla };
        let estado = dictionary! { "ca" => real(f.alfa), "CA" => real(f.alfa_contorno), "BM" => Object::Name(mezcla.into()) };
        recursos.set("ExtGState", dictionary! { "GS0" => estado });
        sal.extend(b"/GS0 gs\n");
    }
    sal.extend(format!("BT\n{color}\n").bytes());
    if let Some(c) = contorno {
        sal.extend(format!("{c}\n").bytes());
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
