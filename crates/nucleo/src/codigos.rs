//! Fuentes del PDF: cómo se parten los textos en letras, cuánto avanza cada una y qué carácter es.

use lopdf::{Dictionary, Document, Object};
use std::collections::HashMap;

/// Por qué no se puede tocar el texto de una fuente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Traba {
    /// Letras guardadas como dibujos (Type 3).
    Tipo3,
    /// No dice cuánto mide cada letra.
    SinAnchos,
    /// Usa una codificación que no se sabe leer.
    Codificacion,
}

/// Una fuente del PDF, lo justo para saber dónde cae cada letra.
pub struct Fuente {
    /// El objeto original (casi siempre una referencia), para volver a usarla tal cual.
    pub objeto: Object,
    /// Nombre sin el prefijo de recorte: `ABCDEF+Arial` → `Arial`.
    pub nombre: String,
    pub traba: Option<Traba>,
    pub fija: bool,
    pub serifa: bool,
    pub cursiva: bool,
    pub negrita: bool,
    /// Solo lo dice una marca del PDF, que a menudo está puesta en letras normales.
    pub quiza_negrita: bool,
    /// Su licencia no deja editar con ella: sus letras no se copian a la fuente de los campos.
    pub restringida: bool,
    codigos: Codigos,
    anchos: HashMap<u32, f64>,
    ancho_resto: f64,
    unicode: HashMap<u32, String>,
    /// El carácter de cada código según la codificación que declara. Solo en las simples que declaran una.
    declarados: Vec<Option<char>>,
}

enum Codigos {
    /// Un byte por letra.
    Simple,
    /// Dos bytes, y el código es la propia letra.
    Identidad,
    Mapa(MapaCodigos),
}

/// Un CMap incrustado: de qué largo es cada código y a qué número de letra corresponde.
#[derive(Default)]
struct MapaCodigos {
    /// (largo en bytes, desde, hasta)
    espacios: Vec<(usize, u32, u32)>,
    /// (desde, hasta, primera letra)
    rangos: Vec<(u32, u32, u32)>,
}

/// Una letra dentro de un texto del PDF.
pub struct Codigo {
    pub bytes: Vec<u8>,
    /// Avance en milésimas del tamaño.
    pub ancho: f64,
    /// Es el byte 32: le afecta el espaciado entre palabras (`Tw`).
    pub espacio: bool,
    pub unicode: Option<String>,
}

impl Fuente {
    pub fn leer(doc: &Document, objeto: &Object) -> Fuente {
        let vacio = Dictionary::new();
        let d = diccionario(doc, objeto).unwrap_or(&vacio);
        let nombre = nombre(doc, d, b"BaseFont");
        let nombre = sin_recorte(&nombre).to_string();
        let unicode = flujo(doc, d, b"ToUnicode").map(|c| leer_unicode(&c)).unwrap_or_default();
        let mut f = Fuente {
            objeto: objeto.clone(),
            nombre,
            traba: None,
            fija: false,
            serifa: false,
            cursiva: false,
            negrita: false,
            quiza_negrita: false,
            restringida: false,
            codigos: Codigos::Simple,
            anchos: HashMap::new(),
            ancho_resto: 0.0,
            unicode,
            declarados: Vec::new(),
        };
        if d.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Type0") { f.compuesta(doc, d) } else { f.simple(doc, d) }
        f
    }

    fn simple(&mut self, doc: &Document, d: &Dictionary) {
        // En las Type 3 el ancho va en las unidades de su propia matriz
        let tipo3 = d.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Type3");
        let escala = if tipo3 {
            self.traba = Some(Traba::Tipo3);
            lista(doc, d, b"FontMatrix").and_then(|m| numero(doc, m.first()?)).unwrap_or(0.001) * 1000.0
        } else {
            if d.has(b"Encoding") {
                self.declarados = codificacion(doc, d);
            }
            1.0
        };
        let primero = d.get(b"FirstChar").ok().and_then(|o| numero(doc, o)).unwrap_or(0.0) as u32;
        if let Some(descriptor) = d.get(b"FontDescriptor").ok().and_then(|o| diccionario(doc, o)) {
            self.ancho_resto = descriptor.get(b"MissingWidth").ok().and_then(|o| numero(doc, o)).unwrap_or(0.0);
            self.describir(doc, descriptor);
        }
        match lista(doc, d, b"Widths") {
            Some(anchos) => {
                for (i, a) in anchos.iter().enumerate().take(256) {
                    self.anchos.insert(primero + i as u32, numero(doc, a).unwrap_or(0.0) * escala);
                }
            }
            // Las 14 fuentes estándar pueden ir sin anchos: de momento no se toca su texto
            // Solo las 14 fuentes estándar pueden ir sin anchos
            None => match crate::estandar::anchos(&self.nombre) {
                Some(ancho) => {
                    let letras = codificacion(doc, d);
                    self.anchos = (0..=255u8).filter_map(|c| Some((c as u32, ancho(letras[c as usize]?)?))).collect();
                }
                None => self.traba = Some(Traba::SinAnchos),
            },
        }
    }

    fn describir(&mut self, doc: &Document, d: &Dictionary) {
        let dato = |k: &[u8]| d.get(k).ok().and_then(|o| numero(doc, o)).unwrap_or(0.0);
        let senales = dato(b"Flags") as i64;
        (self.fija, self.serifa) = (senales & 1 != 0, senales & 2 != 0);
        // Hay PDF con ángulos imposibles, de miles de grados
        self.cursiva = senales & 64 != 0 || (1.0..45.0).contains(&dato(b"ItalicAngle").abs());
        self.negrita = dato(b"FontWeight") >= 600.0;
        self.quiza_negrita = senales & (1 << 18) != 0;
        self.restringida = flujo(doc, d, b"FontFile2").is_some_and(|f| crate::tipografia::no_deja_editar(&f));
    }

    fn compuesta(&mut self, doc: &Document, d: &Dictionary) {
        match d.get(b"Encoding").ok().and_then(|o| doc.dereference(o).ok()).map(|(_, o)| o) {
            Some(Object::Name(n)) if n == b"Identity-H" => self.codigos = Codigos::Identidad,
            Some(Object::Stream(s)) => {
                let mapa = leer_mapa(&descomprimir(s));
                // Los que se apoyan en otro CMap no se siguen
                if s.dict.has(b"UseCMap") || mapa.espacios.is_empty() || s.dict.get(b"WMode").and_then(Object::as_i64).unwrap_or(0) != 0 {
                    self.traba = Some(Traba::Codificacion);
                }
                self.codigos = Codigos::Mapa(mapa);
            }
            _ => {
                self.codigos = Codigos::Identidad;
                self.traba = Some(Traba::Codificacion);
            }
        }
        self.ancho_resto = 1000.0;
        let Some(hija) = lista(doc, d, b"DescendantFonts").and_then(|v| diccionario(doc, v.first()?)) else {
            self.traba = Some(Traba::Codificacion);
            return;
        };
        if let Some(descriptor) = hija.get(b"FontDescriptor").ok().and_then(|o| diccionario(doc, o)) {
            self.describir(doc, descriptor);
        }
        if let Some(dw) = hija.get(b"DW").ok().and_then(|o| numero(doc, o)) {
            self.ancho_resto = dw;
        }
        // W: «primera [a b c]» o «primera última ancho»
        let w = lista(doc, hija, b"W").cloned().unwrap_or_default();
        let mut i = 0;
        while i + 1 < w.len() {
            let Some(primera) = numero(doc, &w[i]).map(|n| n as u32) else { break };
            match doc.dereference(&w[i + 1]).map(|(_, o)| o) {
                Ok(Object::Array(v)) => {
                    for (k, a) in v.iter().enumerate() {
                        self.anchos.insert(primera.saturating_add(k as u32), numero(doc, a).unwrap_or(0.0));
                    }
                    i += 2;
                }
                _ => {
                    let (Some(ultima), Some(a)) = (numero(doc, &w[i + 1]), w.get(i + 2).and_then(|o| numero(doc, o))) else { break };
                    for c in primera..=(ultima as u32).min(0xFFFF) {
                        self.anchos.insert(c, a);
                    }
                    i += 3;
                }
            }
        }
    }

    /// Qué carácter es una letra según la codificación de la fuente. Solo para las que no dice nadie más.
    pub fn declarado(&self, bytes: &[u8]) -> Option<String> {
        let &[c] = bytes else { return None };
        self.declarados.get(c as usize).copied().flatten().map(String::from)
    }

    /// Parte un texto en letras.
    pub fn partir(&self, texto: &[u8]) -> Vec<Codigo> {
        let mut v = Vec::new();
        let mut i = 0;
        while i < texto.len() {
            let (largo, letra) = match &self.codigos {
                Codigos::Simple => (1, texto[i] as u32),
                Codigos::Identidad => (2, valor(&texto[i..(i + 2).min(texto.len())])),
                Codigos::Mapa(m) => m.siguiente(&texto[i..]),
            };
            let bytes = texto[i..(i + largo).min(texto.len())].to_vec();
            v.push(Codigo {
                ancho: self.anchos.get(&letra).copied().unwrap_or(self.ancho_resto),
                espacio: bytes == [32],
                unicode: self.unicode.get(&valor(&bytes)).cloned(),
                bytes,
            });
            i += largo;
        }
        v
    }
}

/// El nombre de una fuente sin el prefijo de las recortadas: `ABCDEF+Arial` → `Arial`.
pub fn sin_recorte(nombre: &str) -> &str {
    match nombre.split_once('+') {
        Some((p, resto)) if p.len() == 6 && p.bytes().all(|b| b.is_ascii_uppercase()) => resto,
        _ => nombre,
    }
}

/// El carácter de cada código de una fuente simple: su codificación, con los cambios de `/Differences`.
fn codificacion(doc: &Document, d: &Dictionary) -> Vec<Option<char>> {
    let o = d.get(b"Encoding").ok().and_then(|o| doc.dereference(o).ok()).map(|(_, o)| o);
    let base = match o {
        Some(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
        Some(Object::Dictionary(d)) => nombre(doc, d, b"BaseEncoding"),
        _ => String::new(),
    };
    let mut v: Vec<Option<char>> = (0..=255).map(|c| crate::estandar::caracter(&base, c)).collect();
    let mut c = 0;
    for x in o.and_then(|o| o.as_dict().ok()).and_then(|d| lista(doc, d, b"Differences")).into_iter().flatten() {
        match x {
            Object::Name(n) => {
                if let Some(hueco) = v.get_mut(c) {
                    *hueco = crate::estandar::por_nombre(&String::from_utf8_lossy(n));
                }
                c += 1;
            }
            otro => c = numero(doc, otro).unwrap_or(0.0) as usize,
        }
    }
    v
}

impl MapaCodigos {
    /// Largo del código que empieza aquí y su número de letra.
    fn siguiente(&self, t: &[u8]) -> (usize, u32) {
        for largo in 1..=4.min(t.len()) {
            let c = valor(&t[..largo]);
            if self.espacios.iter().any(|&(l, a, b)| l == largo && (a..=b).contains(&c)) {
                let letra = self.rangos.iter().find(|&&(a, b, _)| (a..=b).contains(&c)).map(|&(a, _, n)| n.saturating_add(c - a));
                return (largo, letra.unwrap_or(0));
            }
        }
        (self.espacios.iter().map(|e| e.0).min().unwrap_or(1), 0)
    }
}

fn valor(b: &[u8]) -> u32 {
    b.iter().take(4).fold(0, |n, &x| n << 8 | x as u32)
}

/// Las piezas de un CMap que interesan.
enum Pieza {
    Hex(Vec<u8>),
    Numero(u32),
    Abre,
    Cierra,
    Palabra(Vec<u8>),
}

fn piezas(c: &[u8]) -> Vec<Pieza> {
    let separa = |b: u8| b.is_ascii_whitespace() || b"<>[]()/%{}\0".contains(&b);
    let mut v = Vec::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            b'%' => i += c[i..].iter().position(|&b| b == b'\n' || b == b'\r').unwrap_or(c.len() - i),
            b'<' if c.get(i + 1) != Some(&b'<') => {
                let fin = c[i..].iter().position(|&b| b == b'>').map_or(c.len(), |p| i + p);
                let mut d: Vec<u8> = c[i + 1..fin].iter().filter_map(|&b| (b as char).to_digit(16).map(|n| n as u8)).collect();
                if d.len() % 2 == 1 {
                    d.push(0);
                }
                v.push(Pieza::Hex(d.chunks(2).map(|p| p[0] << 4 | p[1]).collect()));
                i = fin + 1;
            }
            b'[' => {
                v.push(Pieza::Abre);
                i += 1;
            }
            b']' => {
                v.push(Pieza::Cierra);
                i += 1;
            }
            b if separa(b) => i += 1,
            _ => {
                let fin = c[i..].iter().position(|&b| separa(b)).map_or(c.len(), |p| i + p);
                let p = &c[i..fin];
                v.push(match std::str::from_utf8(p).ok().and_then(|s| s.parse().ok()) {
                    Some(n) => Pieza::Numero(n),
                    None => Pieza::Palabra(p.to_vec()),
                });
                i = fin;
            }
        }
    }
    v
}

fn leer_mapa(c: &[u8]) -> MapaCodigos {
    let mut m = MapaCodigos::default();
    let mut pila: Vec<Pieza> = Vec::new();
    for p in piezas(c) {
        let Pieza::Palabra(palabra) = &p else {
            pila.push(p);
            continue;
        };
        match palabra.as_slice() {
            b"endcodespacerange" => {
                for par in pila.chunks(2) {
                    if let [Pieza::Hex(a), Pieza::Hex(b)] = par {
                        m.espacios.push((a.len(), valor(a), valor(b)));
                    }
                }
            }
            b"endcidrange" => {
                for t in pila.chunks(3) {
                    if let [Pieza::Hex(a), Pieza::Hex(b), Pieza::Numero(n)] = t {
                        m.rangos.push((valor(a), valor(b), *n));
                    }
                }
            }
            b"endcidchar" => {
                for t in pila.chunks(2) {
                    if let [Pieza::Hex(a), Pieza::Numero(n)] = t {
                        m.rangos.push((valor(a), valor(a), *n));
                    }
                }
            }
            _ => {}
        }
        pila.clear();
    }
    m
}

/// `ToUnicode`: qué carácter (o caracteres, en una ligadura) es cada código.
fn leer_unicode(c: &[u8]) -> HashMap<u32, String> {
    fn texto(b: &[u8], suma: u32) -> Option<String> {
        let mut u: Vec<u16> = b.chunks(2).map(|p| valor(p) as u16).collect();
        let ultimo = u.last_mut()?;
        *ultimo = ultimo.checked_add(suma as u16)?;
        let t = String::from_utf16(&u).ok()?;
        (!t.is_empty() && !t.contains(['\0', '\u{FFFD}'])).then_some(t)
    }
    let mut m = HashMap::new();
    let mut poner = |codigo: u32, t: Option<String>| {
        if let Some(t) = t {
            m.insert(codigo, t);
        }
    };
    let mut pila: Vec<Pieza> = Vec::new();
    for p in piezas(c) {
        let Pieza::Palabra(palabra) = &p else {
            pila.push(p);
            continue;
        };
        match palabra.as_slice() {
            b"endbfchar" => {
                for par in pila.chunks(2) {
                    if let [Pieza::Hex(a), Pieza::Hex(b)] = par {
                        poner(valor(a), texto(b, 0));
                    }
                }
            }
            b"endbfrange" => {
                let mut i = 0;
                while let (Some(Pieza::Hex(a)), Some(Pieza::Hex(b))) = (pila.get(i), pila.get(i + 1)) {
                    let (a, b) = (valor(a), valor(b));
                    match pila.get(i + 2) {
                        Some(Pieza::Hex(t)) => {
                            for k in 0..=b.saturating_sub(a).min(0xFFFF) {
                                poner(a + k, texto(t, k));
                            }
                            i += 3;
                        }
                        Some(Pieza::Abre) => {
                            i += 3;
                            let mut k = 0;
                            while let Some(Pieza::Hex(t)) = pila.get(i) {
                                poner(a.saturating_add(k), texto(t, 0));
                                k += 1;
                                i += 1;
                            }
                            i += 1; // el corchete de cierre
                        }
                        _ => break,
                    }
                }
            }
            _ => {}
        }
        pila.clear();
    }
    m
}

// --- Atajos para leer objetos del PDF siguiendo referencias ---

pub fn diccionario<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Dictionary> {
    match doc.dereference(o).ok()?.1 {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

pub fn lista<'a>(doc: &'a Document, d: &'a Dictionary, clave: &[u8]) -> Option<&'a Vec<Object>> {
    doc.dereference(d.get(clave).ok()?).ok()?.1.as_array().ok()
}

pub fn numero(doc: &Document, o: &Object) -> Option<f64> {
    match doc.dereference(o).ok()?.1 {
        Object::Integer(n) => Some(*n as f64),
        Object::Real(n) => Some(*n),
        _ => None,
    }
}

pub fn numeros(doc: &Document, d: &Dictionary, clave: &[u8]) -> Option<Vec<f64>> {
    lista(doc, d, clave)?.iter().map(|o| numero(doc, o)).collect()
}

pub fn nombre(doc: &Document, d: &Dictionary, clave: &[u8]) -> String {
    let o = d.get(clave).ok().and_then(|o| doc.dereference(o).ok());
    o.and_then(|(_, o)| o.as_name().ok()).map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default()
}

/// Como mucho, 64 MB por flujo: uno hecho a propósito puede ocupar mucho más al descomprimirlo.
pub const MAX_FLUJO: usize = 64 << 20;

pub fn descomprimir(s: &lopdf::Stream) -> Vec<u8> {
    if s.dict.has(b"Filter") { s.decompressed_content_with_limit(MAX_FLUJO).unwrap_or_default() } else { s.content.clone() }
}

pub fn flujo(doc: &Document, d: &Dictionary, clave: &[u8]) -> Option<Vec<u8>> {
    doc.dereference(d.get(clave).ok()?).ok()?.1.as_stream().ok().map(descomprimir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_con_rangos_listas_y_ligaduras() {
        let m = leer_unicode(
            b"1 begincodespacerange <0000> <FFFF> endcodespacerange 2 beginbfchar <0003> <0020> <0010> <00660069> endbfchar
              2 beginbfrange <0041> <0043> <0061> <0050> <0051> [<00F1> <00E7>] endbfrange",
        );
        let ver = |c: u32| m.get(&c).map(String::as_str);
        assert_eq!((ver(3), ver(0x10), ver(0x43), ver(0x51)), (Some(" "), Some("fi"), Some("c"), Some("ç")));
        assert_eq!(ver(0x44), None);
    }

    #[test]
    fn mapa_con_codigos_de_uno_y_dos_bytes() {
        let m = leer_mapa(b"2 begincodespacerange <00> <7F> <8000> <FFFF> endcodespacerange 1 begincidrange <8001> <80FF> 500 endcidrange 1 begincidchar <20> 7 endcidchar");
        assert_eq!(m.siguiente(&[0x20, 0x80]), (1, 7));
        assert_eq!(m.siguiente(&[0x80, 0x03]), (2, 502));
    }
}
