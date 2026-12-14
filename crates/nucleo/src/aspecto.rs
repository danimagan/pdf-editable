//! Cómo se ve el texto de un campo en el editor: tipografía, tamaño, espacio entre letras, alineación y colores.

use crate::codigos::{diccionario, flujo, lista, numeros};
use crate::contenido::Caja;
use crate::escribir::{ESPECIALES, MARGEN, con_espaciado, especial_libre, lleva_especiales, n, real, utf16};
use crate::completar::{Variante, variar};
use crate::tipografia::{Completa, codigo, dibujado, familia};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use serde::{Deserialize, Serialize};
use skrifa::instance::{LocationRef, Size};
use skrifa::string::StringId;
use skrifa::{FontRef, MetadataProvider};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Alineacion {
    Izquierda,
    Centro,
    Derecha,
    Justificada,
}

/// Lo que se puede cambiar del texto de un campo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Aspecto {
    pub texto: String,
    /// Clave de la tipografía, una de [`crate::Editor::letras`]. Vacía si el campo usa una que no se reconoce.
    pub letra: String,
    /// Tamaño, en puntos.
    pub cuerpo: f64,
    /// Lo que se suma tras cada letra, en milésimas del tamaño.
    pub separacion: f64,
    /// Lo que se suma además tras cada espacio, en milésimas. En los justificados se calcula al escribirlos.
    pub palabras: f64,
    pub alineacion: Alineacion,
    /// Ancho al que se justifica, en puntos. `None`: el del campo.
    pub justificado_a: Option<f64>,
    /// Rojo, verde y azul.
    pub color: Rgb,
    /// El de la caja. `None`: transparente.
    pub fondo: Option<Rgb>,
}

pub type Rgb = [u8; 3];

/// Una tipografía del documento.
#[derive(Debug, Clone)]
pub struct Letra {
    /// Su nombre PostScript: la identifica.
    pub clave: String,
    /// El que se enseña.
    pub nombre: String,
    /// La fuente del PDF, con los anchos sin espaciado.
    modelo: Dictionary,
    anchos: Vec<f64>,
    ttf: Rc<Vec<u8>>,
    /// Lleva una raya debajo de cada letra.
    pub subrayada: bool,
    pub negrita: bool,
    pub cursiva: bool,
    /// Está hecha a partir de otra, imitando la negrita o la cursiva o con la raya: no se ofrece en la lista.
    pub derivada: bool,
    pub(crate) ascendente: f64,
    pub(crate) descendente: f64,
}

/// En los campos justificados, el ancho al que lo están: 0, el del campo. Es una entrada propia: los lectores la ignoran.
pub const JUSTIFICADO: &str = "PEJustificado";
/// En las fuentes con la negrita o la cursiva imitadas, la fuente de la que salen, para poder volver a ella.
const ORIGEN: &str = "PEOrigen";
/// Espacio de más entre palabras hasta el que se justifica, en milésimas. Si hace falta más, la línea es demasiado corta
/// (la última de un párrafo) y se queda a la izquierda.
const HUECO_MAXIMO: f64 = 1000.0;
/// Lo que se puede quitar a un espacio sin que las palabras se junten.
const HUECO_MINIMO: f64 = -120.0;

impl Letra {
    /// La tipografía de una fuente creada por la app. `None` si es de otro tipo.
    pub fn leer(doc: &Document, f: &Dictionary) -> Option<Letra> {
        let clave = String::from_utf8_lossy(f.get(b"BaseFont").ok()?.as_name().ok()?).into_owned();
        let d = diccionario(doc, f.get(b"FontDescriptor").ok()?)?;
        let &[_, descendente, _, ascendente] = numeros(doc, d, b"FontBBox")?.as_slice() else { return None };
        let ttf = Rc::new(flujo(doc, d, b"FontFile2")?);
        let fuente = FontRef::new(&ttf).ok()?;
        if f.get(b"FirstChar").and_then(Object::as_i64).ok()? != 32 || lista(doc, f, b"Widths")?.len() != 224 {
            return None;
        }
        let m = fuente.glyph_metrics(Size::unscaled(), LocationRef::default());
        let k = 1000.0 / fuente.metrics(Size::unscaled(), LocationRef::default()).units_per_em as f64;
        let mapa = fuente.charmap();
        let anchos: Vec<f64> = (0x20u8..=0xFF).map(|c| mapa.map(dibujado(c)).and_then(|g| m.advance_width(g)).unwrap_or(0.0) as f64 * k).collect();
        let nombre = fuente.localized_strings(StringId::FULL_NAME).english_or_first().map_or_else(|| clave.clone(), |s| s.to_string());
        let mut modelo = f.clone();
        modelo.set("Widths", anchos.iter().map(|a| Object::Integer(a.round() as i64)).collect::<Vec<_>>());
        let (cara, imitada, subrayada) = partir(&clave);
        let (_, negrita, cursiva) = familia(cara);
        let derivada = cara != clave;
        Some(Letra {
            nombre: nombre.strip_suffix("-PE").unwrap_or(&nombre).to_string(),
            subrayada,
            negrita: negrita || imitada.0,
            cursiva: cursiva || imitada.1,
            derivada,
            clave,
            modelo,
            anchos,
            ttf: ttf.clone(),
            ascendente,
            descendente,
        })
    }

    /// Añade al documento una del equipo.
    pub fn incrustar(doc: &mut Document, c: Completa) -> Option<Letra> {
        let id = crate::escribir::incrustar(doc, c);
        let f = doc.get_dictionary(id).ok()?.clone();
        Letra::leer(doc, &f)
    }

    /// Para hacer otra a partir de ella.
    fn completa(&self) -> Completa {
        Completa {
            ttf: self.ttf.to_vec(),
            nombre: self.clave.clone(),
            anchos: self.anchos.clone(),
            altos: Vec::new(),
            escala: 1.0,
            ascendente: self.ascendente,
            descendente: self.descendente,
            ancho_caja: (0.0, 1000.0),
            unidades: 1000.0,
            fija: self.modelo_fijo(),
            serifa: false,
            cursiva: self.cursiva,
            negrita: self.negrita,
            misma: true,
            completada: false,
        }
    }

    /// Todas sus letras miden lo mismo.
    fn modelo_fijo(&self) -> bool {
        let v: Vec<f64> = (b'a'..=b'z').map(|c| self.anchos[c as usize - 0x20]).collect();
        v.iter().all(|a| *a > 0.0 && (a - v[0]).abs() < 1.0)
    }

    /// Añade al documento otra hecha con esta: con la negrita o la cursiva imitadas, o con una raya debajo.
    pub fn derivar(&self, doc: &mut Document, negrita: bool, cursiva: bool, subrayada: bool) -> Option<Letra> {
        let marcas: String = [(negrita, 'N'), (cursiva, 'C'), (subrayada, 'S')].iter().filter(|m| m.0).map(|m| m.1).collect();
        let nombre = format!("{}-PE{marcas}", self.clave);
        let c = variar(&nombre, &self.nombre, &self.completa(), Variante { sin_raya: false, negrita, cursiva, raya: subrayada.then_some((0.0, 0.0)) })?;
        let mut l = Letra::incrustar(doc, c)?;
        if negrita || cursiva {
            l.modelo.set(ORIGEN, doc.add_object(self.modelo.clone()));
        }
        Some(l)
    }

    /// La misma sin la raya, cuando la original ya no está.
    pub fn sin_raya(&self, doc: &mut Document) -> Option<Letra> {
        let nombre = self.clave.strip_suffix('S')?;
        let nombre = nombre.strip_suffix("-PE").unwrap_or(nombre);
        let mut l = Letra::incrustar(doc, variar(nombre, &self.nombre, &self.completa(), Variante { sin_raya: true, ..Variante::default() })?)?;
        if let Ok(o) = self.modelo.get(ORIGEN.as_bytes()) {
            l.modelo.set(ORIGEN, o.clone());
        }
        Some(l)
    }

    /// La fuente del PDF con ese espaciado, en milésimas tras cada letra y tras cada espacio.
    pub fn con_espaciado(&self, doc: &mut Document, letras: f64, espacio: f64) -> Option<Dictionary> {
        let mut f = con_espaciado(&self.modelo, &self.anchos, letras, espacio);
        if self.subrayada {
            // La raya tiene que llegar hasta la letra siguiente, esté donde esté
            let c = variar(&self.clave, &self.nombre, &self.completa(), Variante { sin_raya: true, raya: Some((letras, espacio)), ..Variante::default() })?;
            let nueva = crate::escribir::incrustar(doc, c);
            let nueva = doc.objects.remove(&nueva)?;
            f.set("FontDescriptor", nueva.as_dict().ok()?.get(b"FontDescriptor").ok()?.clone());
        }
        Some(f)
    }

    /// Los caracteres de un texto que no sabe dibujar.
    pub fn faltan(&self, texto: &str) -> Vec<char> {
        let mut v: Vec<char> = texto.chars().filter(|&c| self.ancho(c) <= 0.0).collect();
        v.dedup();
        v
    }

    fn ancho(&self, c: char) -> f64 {
        codigo(c).map_or(0.0, |k| self.anchos[k as usize - 0x20])
    }

    /// Alto de la línea a ese tamaño, en puntos, y lo que baja su base respecto al centro.
    pub fn alto(&self, cuerpo: f64) -> (f64, f64) {
        ((self.ascendente - self.descendente) * cuerpo / 1000.0, (self.ascendente + self.descendente) / 2.0 * cuerpo / 1000.0)
    }
}

/// El nombre de una fuente sin las marcas de las derivadas, y cuáles lleva: negrita y cursiva imitadas, y raya.
/// `Georgia-PE-PENS` → `Georgia-PE`, negrita y raya.
pub fn partir(clave: &str) -> (&str, (bool, bool), bool) {
    match clave.rsplit_once("-PE") {
        Some((cara, m)) if !m.is_empty() && ["N", "C", "S", "NC", "NS", "CS", "NCS"].contains(&m) => (cara, (m.contains('N'), m.contains('C')), m.contains('S')),
        _ => (clave, (false, false), false),
    }
}

impl Aspecto {
    /// El de un campo del PDF. Las tipografías que encuentra se añaden a `letras`.
    pub fn leer(doc: &Document, c: &Dictionary, del_formulario: &Dictionary, letras: &mut Vec<Letra>) -> Aspecto {
        let da = c.get(b"DA").and_then(Object::as_str).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
        let (recurso, cuerpo, color) = partes(&da).unwrap_or_default();
        let del_campo = dibujo(doc, c).and_then(|(_, s)| diccionario(doc, s.dict.get(b"Resources").ok()?)).and_then(|r| diccionario(doc, r.get(b"Font").ok()?));
        let fuente = del_campo.into_iter().chain([del_formulario]).find_map(|d| diccionario(doc, d.get(recurso.as_bytes()).ok()?));
        let nombre = |f: &Dictionary| f.get(b"BaseFont").and_then(Object::as_name).map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
        let letra = fuente.and_then(|f| {
            let clave = nombre(f);
            if let Some(i) = letras.iter().position(|l| l.clave == clave) {
                return Some(i);
            }
            letras.push(Letra::leer(doc, f)?);
            let i = letras.len() - 1;
            // Y la original, si esta la imita
            if let Some(o) = f.get(ORIGEN.as_bytes()).ok().and_then(|o| diccionario(doc, o)).filter(|o| !letras.iter().any(|l| l.clave == nombre(o))) {
                letras.extend(Letra::leer(doc, o));
            }
            Some(i)
        });
        let (mut separacion, mut palabras) = (0.0, 0.0);
        if let (Some(i), Some(v)) = (letra, fuente.and_then(|f| numeros(doc, f, b"Widths")))
            && v.len() == 224
        {
            let sobra = |c: u8| v[c as usize - 0x20] - letras[i].anchos[c as usize - 0x20];
            let v: Vec<f64> = (b'a'..=b'z').filter(|&c| letras[i].anchos[c as usize - 0x20] > 0.0).map(sobra).collect();
            let media = v.iter().sum::<f64>() / v.len().max(1) as f64;
            // Por debajo es el redondeo de los anchos
            separacion = if media.abs() < 0.3 { 0.0 } else { (media * 10.0).round() / 10.0 };
            palabras = Some(sobra(b' ') - separacion).filter(|p| p.abs() >= 1.0).unwrap_or(0.0);
        }
        let justificado = c.get(JUSTIFICADO.as_bytes()).and_then(Object::as_float).ok().map(f64::from);
        let alineacion = match (justificado, c.get(b"Q").and_then(Object::as_i64).unwrap_or(0)) {
            (Some(_), _) => Alineacion::Justificada,
            (_, 1) => Alineacion::Centro,
            (_, 2) => Alineacion::Derecha,
            _ => Alineacion::Izquierda,
        };
        Aspecto {
            texto: c.get(b"V").and_then(Object::as_str).map(crate::ajustar::texto).unwrap_or_default(),
            letra: letra.map(|i| letras[i].clave.clone()).unwrap_or_default(),
            cuerpo,
            separacion,
            palabras,
            alineacion,
            justificado_a: justificado.filter(|a| *a > 0.0),
            color: rgb(&color.split(' ').filter_map(|t| t.parse().ok()).collect::<Vec<_>>()).unwrap_or_default(),
            fondo: c.get(b"MK").ok().and_then(|o| rgb(&numeros(doc, diccionario(doc, o)?, b"BG")?)),
        }
    }

    /// Lo que ocupa el texto, en puntos, con ese espacio de más entre palabras.
    fn ocupa(&self, l: &Letra, palabras: f64) -> f64 {
        self.texto.chars().map(|c| l.ancho(c) + self.separacion + if c == ' ' { palabras } else { 0.0 }).sum::<f64>() * self.cuerpo / 1000.0
    }

    /// El espacio de más entre palabras, en milésimas, para un campo de ese ancho.
    fn hueco(&self, l: &Letra, ancho: f64) -> f64 {
        if self.alineacion != Alineacion::Justificada {
            return self.palabras;
        }
        // Los espacios del final no separan nada
        let espacios = self.texto.trim().matches(' ').count();
        if espacios == 0 {
            return 0.0;
        }
        let meta = self.justificado_a.unwrap_or(f64::MAX).min(ancho - 2.0 * MARGEN);
        let falta = (meta - self.ocupa(l, 0.0)) / self.cuerpo * 1000.0 / espacios as f64;
        if falta > HUECO_MAXIMO { 0.0 } else { falta.max(HUECO_MINIMO) }
    }

    /// El texto entero se ve en un campo de ese ancho.
    pub fn cabe(&self, l: &Letra, ancho: f64) -> bool {
        self.ocupa(l, self.hueco(l, ancho)) <= ancho - 2.0 * MARGEN + 0.5
    }
}

/// Recurso de la fuente, tamaño y color de una orden `/DA`.
fn partes(da: &str) -> Option<(String, f64, String)> {
    let v: Vec<&str> = da.split_ascii_whitespace().collect();
    let i = v.iter().position(|t| *t == "Tf").filter(|i| *i >= 2)?;
    let resto: Vec<&str> = v[..i - 2].iter().chain(&v[i + 1..]).copied().collect();
    // Solo un color: lo demás no se copia
    let color = match resto.as_slice() {
        [c @ .., "g"] if c.len() == 1 => true,
        [c @ .., "rg"] if c.len() == 3 => true,
        [c @ .., "k"] if c.len() == 4 => true,
        _ => false,
    } && resto[..resto.len() - 1].iter().all(|t| t.parse::<f64>().is_ok_and(f64::is_finite));
    let cuerpo = v[i - 1].parse::<f64>().ok().filter(|c| c.is_finite())?;
    Some((v[i - 2].trim_start_matches('/').to_string(), cuerpo, if color { resto.join(" ") } else { "0 g".into() }))
}

/// Un color del PDF (gris, RGB o CMYK) en RGB.
fn rgb(v: &[f64]) -> Option<Rgb> {
    let a = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    match *v {
        [g] => Some([a(g); 3]),
        [r, g, b] => Some([a(r), a(g), a(b)]),
        [c, m, y, k] => Some([c, m, y].map(|x| a((1.0 - x) * (1.0 - k)))),
        _ => None,
    }
}

fn en_pdf(c: Rgb) -> String {
    c.map(|x| n(x as f64 / 255.0)).join(" ")
}

/// El dibujo de un campo.
fn dibujo<'a>(doc: &'a Document, c: &'a Dictionary) -> Option<(ObjectId, &'a Stream)> {
    let id = diccionario(doc, c.get(b"AP").ok()?)?.get(b"N").ok()?.as_reference().ok()?;
    Some((id, doc.get_object(id).ok()?.as_stream().ok()?))
}

/// Las fuentes que hacen falta al escribir los campos cambiados, sin repetirlas.
pub struct Escritura {
    /// Las del formulario (`/DR`).
    recursos: Dictionary,
    /// Por tipografía, separación y espacio entre palabras, en décimas.
    hechas: HashMap<(String, i64, i64), (String, ObjectId)>,
}

impl Escritura {
    pub fn new(recursos: Dictionary) -> Escritura {
        Escritura { recursos, hechas: HashMap::new() }
    }

    pub fn recursos(self) -> Option<Dictionary> {
        (!self.hechas.is_empty()).then_some(self.recursos)
    }

    fn fuente(&mut self, doc: &mut Document, l: &Letra, separacion: f64, palabras: f64) -> (String, ObjectId) {
        let clave = (l.clave.clone(), (separacion * 10.0).round() as i64, (palabras * 10.0).round() as i64);
        if let Some(v) = self.hechas.get(&clave) {
            return v.clone();
        }
        let (letras, espacio) = (clave.1 as f64 / 10.0, (clave.1 + clave.2) as f64 / 10.0);
        let lisa = clave.1 == 0 && clave.2 == 0 && !l.subrayada;
        let f = if lisa { None } else { l.con_espaciado(doc, letras, espacio) }.unwrap_or_else(|| l.modelo.clone());
        let nombre = (1..).map(|i| format!("PEA{i}")).find(|n| !self.recursos.has(n.as_bytes())).unwrap_or_default();
        let v = (nombre, doc.add_object(f));
        self.recursos.set(v.0.clone(), v.1);
        self.hechas.insert(clave, v.clone());
        v
    }

    /// Escribe el campo con ese aspecto y en esa zona de la página del PDF.
    pub fn campo(&mut self, doc: &mut Document, id: ObjectId, zona: &Caja, giro: i64, a: &Aspecto, l: &Letra) -> Option<()> {
        let (mut ancho, mut alto) = (zona[2] - zona[0], zona[3] - zona[1]);
        if giro % 180 == 90 {
            std::mem::swap(&mut ancho, &mut alto);
        }
        let palabras = a.hueco(l, ancho);
        let (mut recurso, fuente) = self.fuente(doc, l, a.separacion, palabras);
        if lleva_especiales(&a.texto) {
            let de = |doc: &Document, o: &Object| diccionario(doc, o).and_then(|f| f.get(b"BaseFont").ok()?.as_name().ok().map(<[u8]>::to_vec));
            let nombre = especial_libre(|n| self.recursos.get(n.as_bytes()).ok().map(|o| de(doc, o).is_some_and(|b| b == l.clave.as_bytes())));
            if !self.recursos.has(nombre.as_bytes()) {
                self.recursos.set(nombre, fuente);
            }
            recurso = nombre.into();
        }
        let c = doc.get_dictionary(id).ok()?;
        let da = c.get(b"DA").and_then(Object::as_str).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
        // Si el color es el que había, se deja como estaba escrito: puede ser gris o CMYK
        let viejo = partes(&da).map_or("0 g".into(), |p| p.2);
        let igual = rgb(&viejo.split(' ').filter_map(|t| t.parse().ok()).collect::<Vec<_>>()) == Some(a.color);
        let color = if igual { viejo } else { format!("{} rg", en_pdf(a.color)) };
        let mut mk = c.get(b"MK").ok().and_then(|o| diccionario(doc, o)).cloned().unwrap_or_default();
        let viejo = dibujo(doc, c).map(|(i, s)| (i, s.dict.clone()));
        let transparencia = viejo.as_ref().and_then(|(_, d)| diccionario(doc, d.get(b"Resources").ok()?)?.get(b"ExtGState").ok().cloned()).filter(|e| diccionario(doc, e).is_some_and(|e| e.has(b"GS0")));

        // Donde lo pondrán los lectores al editarlo: centrado en vertical y pegado al lado por el que empieza
        let x = match a.alineacion {
            Alineacion::Izquierda | Alineacion::Justificada => MARGEN,
            Alineacion::Centro => (ancho - a.ocupa(l, palabras)) / 2.0,
            Alineacion::Derecha => ancho - MARGEN - a.ocupa(l, palabras),
        };
        let y = alto / 2.0 - l.alto(a.cuerpo).1;
        let cuerpo = n((a.cuerpo * 100.0).round() / 100.0);
        let letras: String = a.texto.chars().filter_map(codigo).map(|b| format!("{b:02X}")).collect();
        let efecto = if transparencia.is_some() { "/GS0 gs\n" } else { "" };
        // Los lectores dibujan el fondo con el color de /MK cada vez que se edita el campo
        let fondo = a.fondo.map_or(String::new(), |f| format!("q\n{} rg\n0 0 {} {} re\nf\nQ\n", en_pdf(f), n(ancho), n(alto)));
        match a.fondo {
            Some(f) => mk.set("BG", f.map(|x| real(x as f64 / 255.0)).to_vec()),
            None => {
                mk.remove(b"BG");
            }
        }
        let ordenes = format!("{fondo}/Tx BMC\nq\n{efecto}BT\n{color}\n/{recurso} {cuerpo} Tf\n{} {} Td\n<{letras}> Tj\nET\nQ\nEMC\n", n(x), n(y));
        let mut recursos = dictionary! { "Font" => dictionary! { recurso.clone() => fuente } };
        if let Some(e) = transparencia {
            recursos.set("ExtGState", e);
        }
        let (cos, sen) = [(1, 0), (0, 1), (-1, 0), (0, -1)][(giro / 90) as usize % 4];
        let mut s = Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), real(ancho), real(alto)],
            "Matrix" => vec![cos.into(), sen.into(), (-sen).into(), cos.into(), 0.into(), 0.into()], "Resources" => recursos },
            ordenes.into_bytes(),
        );
        let _ = s.compress();
        let s = match viejo {
            Some((i, _)) => {
                doc.objects.insert(i, Object::Stream(s));
                i
            }
            None => doc.add_object(s),
        };
        let c = doc.get_dictionary_mut(id).ok()?;
        c.set("AP", dictionary! { "N" => s });
        if mk.is_empty() {
            c.remove(b"MK");
        } else {
            c.set("MK", mk);
        }
        c.set("V", utf16(&a.texto));
        c.set("DA", Object::String(format!("/{recurso} {cuerpo} Tf {color}").into_bytes(), StringFormat::Literal));
        c.set("Rect", zona.map(real).to_vec());
        c.remove(b"Q");
        c.remove(JUSTIFICADO.as_bytes());
        match a.alineacion {
            Alineacion::Izquierda => {}
            Alineacion::Centro => c.set("Q", 1),
            Alineacion::Derecha => c.set("Q", 2),
            Alineacion::Justificada => c.set(JUSTIFICADO, real(a.justificado_a.unwrap_or(0.0))),
        }
        Some(())
    }
}

/// Quita las fuentes de la app que ya no usa ningún campo, y los objetos que se quedan sueltos.
pub fn barrer(doc: &mut Document) -> Option<()> {
    let usadas: HashSet<String> = doc.objects.values().filter_map(|o| recurso(o.as_dict().ok()?)).collect();
    let mut fuentes = fuentes(doc)?;
    let nombres: Vec<String> = fuentes.iter().map(|(k, _)| String::from_utf8_lossy(k).into_owned()).collect();
    for k in nombres.iter().filter(|k| (k.starts_with("PE") || ESPECIALES.contains(&k.as_str())) && !usadas.contains(*k)) {
        fuentes.remove(k.as_bytes());
    }
    poner_fuentes(doc, fuentes)?;

    let mut vistos = HashSet::new();
    let mut pendientes: Vec<ObjectId> = Vec::new();
    fn apuntar(o: &Object, v: &mut Vec<ObjectId>) {
        match o {
            Object::Reference(id) => v.push(*id),
            Object::Array(a) => a.iter().for_each(|o| apuntar(o, v)),
            Object::Dictionary(d) => d.iter().for_each(|(_, o)| apuntar(o, v)),
            Object::Stream(s) => s.dict.iter().for_each(|(_, o)| apuntar(o, v)),
            _ => {}
        }
    }
    doc.trailer.iter().for_each(|(_, o)| apuntar(o, &mut pendientes));
    while let Some(id) = pendientes.pop() {
        if vistos.insert(id)
            && let Some(o) = doc.objects.get(&id)
        {
            apuntar(o, &mut pendientes);
        }
    }
    doc.objects.retain(|id, _| vistos.contains(id));
    Some(())
}

/// Las fuentes del formulario: las de `/DR`.
pub fn fuentes(doc: &Document) -> Option<Dictionary> {
    let form = diccionario(doc, doc.catalog().ok()?.get(b"AcroForm").ok()?)?;
    diccionario(doc, diccionario(doc, form.get(b"DR").ok()?)?.get(b"Font").ok()?).cloned()
}

/// Cambia las fuentes del formulario.
pub fn poner_fuentes(doc: &mut Document, fuentes: Dictionary) -> Option<()> {
    let form = doc.catalog().ok()?.get(b"AcroForm").ok()?.clone();
    let mut dr = diccionario(doc, &form)?.get(b"DR").ok().and_then(|o| diccionario(doc, o)).cloned().unwrap_or_default();
    dr.set("Font", fuentes);
    formulario(doc)?.set("DR", dr);
    Some(())
}

/// El formulario del documento, que puede ser un objeto aparte o estar dentro del catálogo.
pub fn formulario(doc: &mut Document) -> Option<&mut Dictionary> {
    match doc.catalog().ok()?.get(b"AcroForm").ok()?.as_reference() {
        Ok(id) => doc.get_dictionary_mut(id).ok(),
        _ => doc.catalog_mut().ok()?.get_mut(b"AcroForm").ok()?.as_dict_mut().ok(),
    }
}

/// El recurso de fuente que usa un campo.
fn recurso(c: &Dictionary) -> Option<String> {
    Some(partes(&String::from_utf8_lossy(c.get(b"DA").ok()?.as_str().ok()?))?.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letra() -> Letra {
        // Todas las letras miden media eme; el espacio, un cuarto
        let anchos = (0x20..=0xFFu32).map(|c| if c == 0x20 { 250.0 } else { 500.0 }).collect();
        Letra { clave: "Inventada".into(), nombre: "Inventada".into(), modelo: Dictionary::new(), anchos, ttf: Rc::default(), subrayada: false, negrita: false, cursiva: false, derivada: false, ascendente: 900.0, descendente: -200.0 }
    }

    fn aspecto(texto: &str, alineacion: Alineacion) -> Aspecto {
        Aspecto { texto: texto.into(), letra: "Inventada".into(), cuerpo: 10.0, separacion: 0.0, palabras: 0.0, alineacion, justificado_a: None, color: [0; 3], fondo: None }
    }

    #[test]
    fn justificar_llena_el_campo() {
        let (l, a) = (letra(), aspecto("uno dos tres", Alineacion::Justificada));
        // 10 letras y 2 espacios: 55 puntos. Caben 60, y faltan 5 entre los dos espacios
        let h = a.hueco(&l, 62.0);
        assert!((h - 250.0).abs() < 1e-6 && (a.ocupa(&l, h) - 60.0).abs() < 1e-6, "{h}");
        // Con el ancho del párrafo original, el campo puede ser mayor
        let b = Aspecto { justificado_a: Some(60.0), ..a.clone() };
        assert!((b.hueco(&l, 400.0) - 250.0).abs() < 1e-6);
        // Una línea corta no se estira y una palabra sola tampoco
        assert_eq!((a.hueco(&l, 400.0), aspecto("uno", Alineacion::Justificada).hueco(&l, 62.0)), (0.0, 0.0));
        // Ni se juntan las palabras si el texto no cabe
        assert_eq!((a.hueco(&l, 40.0), a.cabe(&l, 40.0), a.cabe(&l, 62.0)), (HUECO_MINIMO, false, true));
    }

    #[test]
    fn la_separacion_cuenta_en_el_ancho() {
        let a = Aspecto { separacion: 100.0, ..aspecto("ab", Alineacion::Izquierda) };
        assert!((a.ocupa(&letra(), 0.0) - 12.0).abs() < 1e-9);
        assert_eq!(letra().faltan("a中"), ['中']);
    }

    #[test]
    fn nombres_de_las_derivadas() {
        assert_eq!(partir("Georgia-PE-PENS"), ("Georgia-PE", (true, false), true));
        assert_eq!((partir("Georgia-PE").0, partir("Arial-PECA").0, partir("Arial-PEC")), ("Georgia-PE", "Arial-PECA", ("Arial", (false, true), false)));
    }

    #[test]
    fn solo_se_copia_el_color() {
        assert_eq!(partes("/PE1_2 9.5 Tf 0 0 0.9 rg"), Some(("PE1_2".into(), 9.5, "0 0 0.9 rg".into())));
        assert_eq!(partes("0 g /PE1 9 Tf"), Some(("PE1".into(), 9.0, "0 g".into())));
        assert_eq!(partes("/PE1 9 Tf 1 0 0 1 5 5 cm").unwrap().2, "0 g");
        assert_eq!(partes("9 Tf"), None);
        assert_eq!((rgb(&[0.5]), rgb(&[0.0, 1.0, 1.0, 0.0]), rgb(&[])), (Some([128; 3]), Some([255, 0, 0]), None));
    }
}
