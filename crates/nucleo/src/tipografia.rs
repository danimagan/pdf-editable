//! La letra con la que se escribe al editar: una fuente completa, la misma del PDF si está en el equipo.

use crate::codigos::Fuente;
use serde::{Deserialize, Serialize};
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::TableProvider;
use skrifa::{FontRef, MetadataProvider};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Mutex;

/// WinAnsiEncoding (CP1252), la codificación de los campos: el carácter de cada código.
pub fn winansi(c: u8) -> Option<char> {
    const ALTOS: [u32; 32] = [
        0x20AC, 0, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039, 0x152, 0, 0x17D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D,
        0x2022, 0x2013, 0x2014, 0x2DC, 0x2122, 0x161, 0x203A, 0x153, 0, 0x17E, 0x178,
    ];
    let u = match c {
        0x20..=0x7E | 0xA0..=0xFF => c as u32,
        0x80..=0x9F => ALTOS[c as usize - 0x80],
        _ => 0,
    };
    (u != 0).then(|| char::from_u32(u)).flatten()
}

/// El carácter que dibujan los lectores con cada código. Los que WinAnsi no define son viñetas para PDFium, y a veces los
/// usa al escribir una: necesitan su mismo ancho.
pub fn dibujado(c: u8) -> char {
    winansi(c).unwrap_or('•')
}

/// Lo contrario: el código de un carácter.
pub fn codigo(c: char) -> Option<u8> {
    (0x20..=0xFF).find(|&k| winansi(k) == Some(c))
}

/// Las fuentes disponibles, por su nombre PostScript.
#[derive(Default)]
pub struct Catalogo {
    origen: Origen,
    /// Las que se pueden elegir en el editor.
    elegibles: Vec<EnEquipo>,
    /// Medidas ya leídas de las fuentes que se han comparado; `None` si no sirven.
    medidas: Mutex<HashMap<String, Option<Medidas>>>,
}

enum Origen {
    Archivos(HashMap<String, PathBuf>),
    /// Las tiene otro proceso: este no puede leer archivos.
    Prestadas(HashSet<String>, Box<dyn Prestamista>),
}

impl Default for Origen {
    fn default() -> Self {
        Origen::Archivos(HashMap::new())
    }
}

/// Quien da las fuentes a un proceso que no puede leerlas.
pub trait Prestamista: Send + Sync {
    fn archivo(&self, llave: &str) -> Option<Vec<u8>>;
    fn medidas(&self, llave: &str) -> Option<Medidas>;
}

/// Qué fuentes hay, para contárselo a otro proceso.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lista {
    llaves: Vec<String>,
    elegibles: Vec<EnEquipo>,
}

/// Una fuente instalada que se puede elegir en el editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnEquipo {
    /// Su nombre PostScript.
    pub clave: String,
    /// El que se enseña: «Arial Negrita».
    pub nombre: String,
}

/// Ancho y alto en la página de las letras que usa una fuente del PDF, en milésimas de su tamaño. El alto no siempre se
/// sabe.
pub type Muestra = HashMap<char, (f64, Option<f64>)>;

/// Anchos y altos de los códigos 32 a 255.
pub type Medidas = (Vec<f64>, Vec<f64>);

const FIJAS: &[&str] = &["couriernew", "liberationmono", "cousine", "consolas", "lucidaconsole", "dejavusansmono"];
const CON_SERIFA: &[&str] = &[
    "timesnewroman", "liberationserif", "tinos", "georgia", "garamond", "palatinolinotype", "bookantiqua", "constantia", "centuryschoolbook",
    "bookmanoldstyle", "dejavuserif",
];
const SIN_SERIFA: &[&str] = &[
    "arial", "liberationsans", "arimo", "arialnarrow", "liberationsansnarrow", "calibri", "carlito", "verdana", "tahoma", "segoeui", "trebuchetms",
    "roboto", "opensans", "lato", "dejavusans", "dejavusanscondensed", "corbel", "candara", "franklingothicbook", "franklingothicmediumcond",
    "gillsansmt", "centurygothic", "montserrat",
];

/// Una fuente lista para incrustar en un campo.
#[derive(Clone)]
pub struct Completa {
    pub ttf: Vec<u8>,
    /// Nombre PostScript real.
    pub nombre: String,
    /// Anchos de los códigos 32 a 255, en milésimas.
    pub anchos: Vec<f64>,
    /// Altos del dibujo de los mismos códigos.
    pub altos: Vec<f64>,
    /// Cuánto hay que agrandarla para que sus letras sean igual de altas que las del PDF.
    pub escala: f64,
    pub ascendente: f64,
    pub descendente: f64,
    /// Principio y final de la caja de la fuente, en horizontal.
    pub ancho_caja: (f64, f64),
    pub unidades: f64,
    pub fija: bool,
    pub serifa: bool,
    pub cursiva: bool,
    pub negrita: bool,
    /// Es la misma letra del PDF (por su nombre), no una parecida.
    pub misma: bool,
    /// Lleva las letras del PDF, completadas con las de una parecida.
    pub completada: bool,
}

impl Catalogo {
    /// Las carpetas de fuentes de Windows: la del sistema y la del usuario.
    pub fn carpetas_del_sistema() -> Vec<PathBuf> {
        let en = |variable: &str, dentro: &str| std::env::var_os(variable).map(|v| PathBuf::from(v).join(dentro));
        [en("WINDIR", "Fonts"), en("LOCALAPPDATA", "Microsoft/Windows/Fonts")].into_iter().flatten().collect()
    }

    /// Lee el nombre de cada fuente de esas carpetas, sin cargarlas enteras.
    pub fn leer(carpetas: &[PathBuf]) -> Catalogo {
        let (mut rutas, mut elegibles) = (HashMap::new(), Vec::new());
        let mut pendientes = carpetas.to_vec();
        while let Some(dir) = pendientes.pop() {
            let mut entradas: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
            entradas.sort_by_key(|e| e.file_name());
            for e in entradas {
                let p = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    pendientes.push(p);
                } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ttf"))
                    && let Some(f) = std::fs::File::open(&p).ok().and_then(ficha)
                    && let Entry::Vacant(v) = rutas.entry(llave(&f.postscript))
                {
                    v.insert(p);
                    if f.sirve {
                        elegibles.push(EnEquipo { clave: f.postscript, nombre: f.completo });
                    }
                }
            }
        }
        elegibles.sort_by_key(|e| e.nombre.to_lowercase());
        Catalogo { origen: Origen::Archivos(rutas), elegibles, medidas: Mutex::default() }
    }

    /// Las que tiene otro proceso.
    pub fn prestado(lista: Lista, quien: Box<dyn Prestamista>) -> Catalogo {
        Catalogo { origen: Origen::Prestadas(lista.llaves.into_iter().collect(), quien), elegibles: lista.elegibles, medidas: Mutex::default() }
    }

    pub fn lista(&self) -> Lista {
        let llaves = match &self.origen {
            Origen::Archivos(r) => r.keys().cloned().collect(),
            Origen::Prestadas(n, _) => n.iter().cloned().collect(),
        };
        Lista { llaves, elegibles: self.elegibles.clone() }
    }

    pub fn cuantas(&self) -> usize {
        match &self.origen {
            Origen::Archivos(r) => r.len(),
            Origen::Prestadas(n, _) => n.len(),
        }
    }

    /// Hay una fuente con esa llave.
    fn hay(&self, llave: &str) -> bool {
        match &self.origen {
            Origen::Archivos(r) => r.contains_key(llave),
            Origen::Prestadas(n, _) => n.contains(llave),
        }
    }

    /// El archivo de una de las fuentes del catálogo. De ninguna otra cosa: la llave puede venir de otro proceso.
    pub fn archivo(&self, llave: &str) -> Option<Vec<u8>> {
        match &self.origen {
            Origen::Archivos(r) => std::fs::read(r.get(llave)?).ok(),
            Origen::Prestadas(n, quien) => n.contains(llave).then(|| quien.archivo(llave))?,
        }
    }

    /// Lo que miden las letras de una de las fuentes. Solo se calcula una vez.
    pub fn medidas(&self, llave: &str) -> Option<Medidas> {
        if !self.hay(llave) {
            return None;
        }
        let mut leidas = self.medidas.lock().unwrap_or_else(|e| e.into_inner());
        leidas
            .entry(llave.to_string())
            .or_insert_with(|| match &self.origen {
                Origen::Archivos(_) => abrir(self.archivo(llave)?, false).map(|c| (c.anchos, c.altos)),
                Origen::Prestadas(_, quien) => quien.medidas(llave).filter(|(a, b)| a.len() == 224 && b.len() == 224),
            })
            .clone()
    }

    /// Las que se pueden elegir en el editor, por orden alfabético: las de letras latinas cuya licencia deja editar.
    pub fn elegibles(&self) -> &[EnEquipo] {
        &self.elegibles
    }

    /// Una de ellas, lista para incrustarla.
    pub fn elegida(&self, clave: &str) -> Option<Completa> {
        abrir(self.archivo(&llave(clave))?, true)
    }

    /// El nombre de la fuente de esa familia con esa negrita y esa cursiva, si se puede elegir.
    pub fn cara(&self, familia: &str, negrita: bool, cursiva: bool) -> Option<&str> {
        let l = format!("{familia}{}{}", if negrita { "bold" } else { "" }, if cursiva { "italic" } else { "" });
        self.elegibles.iter().find(|e| llave(&e.clave) == l).map(|e| e.clave.as_str())
    }

    /// La misma fuente está en el equipo.
    pub fn tiene(&self, nombre: &str) -> bool {
        self.hay(&llave(nombre))
    }

    /// La misma letra o, si no está, la que más se le parezca en el ancho de sus letras. Se prefieren las de su clase:
    /// con serifa, sin serifa o de ancho fijo.
    pub fn buscar(&self, f: &Fuente, muestra: &Muestra) -> Option<Completa> {
        let l = llave(&f.nombre);
        if let Some(c) = self.archivo(&l).and_then(|b| abrir(b, true)) {
            return Some(c);
        }
        let negrita = l.contains("bold") || l.contains("negr") || l.contains("heavy") || l.contains("black") || f.negrita;
        let cursiva = l.contains("italic") || f.cursiva;
        let estilos: &[(&str, f64)] = match (negrita, cursiva, f.quiza_negrita) {
            (false, false, false) => &[("", 0.0)],
            (false, false, true) => &[("", 0.0), ("bold", 0.0)],
            (true, false, _) => &[("bold", 0.0), ("", OTRO_ESTILO)],
            (false, true, _) => &[("italic", 0.0), ("", OTRO_ESTILO)],
            (true, true, _) => &[("bolditalic", 0.0), ("bold", OTRO_ESTILO), ("", 2.0 * OTRO_ESTILO)],
        };
        let suya = if f.fija || l.starts_with("courier") {
            FIJAS
        } else if f.serifa || l.starts_with("times") {
            CON_SERIFA
        } else {
            SIN_SERIFA
        };
        // Lo que dice el PDF sobre la clase puede estar mal: otra clase también vale, si encaja bastante mejor
        let mut mejor: Option<(f64, f64, String, f64)> = None;
        for clase in [suya, SIN_SERIFA, CON_SERIFA, FIJAS] {
            let pena = if std::ptr::eq(clase, suya) { 0.0 } else { OTRA_CLASE };
            for familia in clase {
                for (estilo, mas) in estilos {
                    let nombre = format!("{familia}{estilo}");
                    if let Some((d, escala)) = self.diferencia(&nombre, muestra)
                        && mejor.as_ref().is_none_or(|m| d + pena + mas < m.0 - 0.01)
                    {
                        mejor = Some((d + pena + mas, d, nombre, escala));
                    }
                }
            }
        }
        let (_, d, nombre, escala) = mejor?;
        // Con los mismos anchos en bastantes letras, es la misma fuente con otro nombre
        let misma = escala == 1.0 && d < MISMOS_ANCHOS && muestra.len() >= 20;
        abrir(self.archivo(&nombre)?, misma).map(|c| Completa { escala: if misma { 1.0 } else { escala }, ..c })
    }

    /// Cuánto cambia de media el ancho de las letras, en milésimas, una vez igualada su altura, y cuánto hay que
    /// agrandarlas para igualarla.
    fn diferencia(&self, nombre: &str, muestra: &Muestra) -> Option<(f64, f64)> {
        let (anchos, altos) = self.medidas(nombre)?;
        let media = |escala: f64| {
            let v: Vec<f64> = (0x20u8..=0xFF).filter_map(|c| Some((muestra.get(&winansi(c)?)?.0 - anchos[c as usize - 0x20] * escala).abs())).collect();
            v.iter().sum::<f64>() / v.len().max(1) as f64
        };
        // Si los anchos ya coinciden, es la misma fuente y no hay nada que igualar
        let tal_cual = media(1.0);
        let escala = if tal_cual < MISMOS_ANCHOS { 1.0 } else { escala(muestra, &altos) };
        Some((if escala == 1.0 { tal_cual } else { media(escala) }, escala))
    }
}

/// La proporción más repetida entre el alto de las letras del PDF y el de esta fuente. Solo letras y cifras: los signos
/// y los acentos cambian demasiado de una fuente a otra.
fn escala(muestra: &Muestra, altos: &[f64]) -> f64 {
    let mut v: Vec<f64> = (b'0'..=b'z')
        .filter(u8::is_ascii_alphanumeric)
        .filter_map(|c| Some(muestra.get(&(c as char))?.1? / altos[c as usize - 0x20]))
        .filter(|r| r.is_finite() && (0.5..2.0).contains(r))
        .collect();
    if v.len() < 5 {
        return 1.0;
    }
    v.sort_by(f64::total_cmp);
    let medio = v[v.len() / 2].clamp(0.8, 1.25);
    if (medio - 1.0).abs() < 0.01 { 1.0 } else { medio }
}

impl Completa {
    /// Los caracteres que sabe dibujar.
    pub fn tiene(&self) -> HashSet<char> {
        (0x20u8..=0xFF).filter(|c| self.anchos[*c as usize - 0x20] > 0.0).filter_map(winansi).collect()
    }
}

/// Milésimas que se suman a la diferencia de una letra de otra clase, o sin la negrita o la cursiva.
const OTRA_CLASE: f64 = 25.0;
const OTRO_ESTILO: f64 = 60.0;
/// Diferencia media, en milésimas, por debajo de la cual dos fuentes tienen los mismos anchos.
const MISMOS_ANCHOS: f64 = 1.5;

/// `TimesNewRomanPS-BoldMT`, `TimesNewRoman,Bold` y `Times New Roman Bold` son la misma.
fn llave(nombre: &str) -> String {
    let n: String = nombre.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    let n = n.replace("oblique", "italic").replace("psbold", "bold").replace("psitalic", "italic");
    let n = n.strip_suffix("mt").unwrap_or(&n);
    let n = n.strip_suffix("ps").unwrap_or(n);
    n.strip_suffix("regular").unwrap_or(n).to_string()
}

/// La familia de una fuente por su nombre, y si es negrita y cursiva. Los pesos intermedios son familias aparte.
pub fn familia(nombre: &str) -> (String, bool, bool) {
    let l = llave(nombre.strip_suffix("-PE").unwrap_or(nombre));
    let (l, cursiva) = l.strip_suffix("italic").map_or((l.as_str(), false), |r| (r, true));
    let intermedia = ["semi", "demi", "extra", "ultra"].iter().any(|p| l.ends_with(&format!("{p}bold")));
    let (l, negrita) = l.strip_suffix("bold").filter(|_| !intermedia).map_or((l, false), |r| (r, true));
    (l.to_string(), negrita, cursiva)
}

/// Lo que hace falta saber de una fuente sin cargarla entera.
struct Ficha {
    postscript: String,
    completo: String,
    /// Es de contornos TrueType, tiene letras latinas y su licencia deja editar.
    sirve: bool,
}

/// Lee solo las tablas `name` y `OS/2` del archivo.
fn ficha(mut f: impl Read + Seek) -> Option<Ficha> {
    fn u16_en(b: &[u8], i: usize) -> Option<usize> {
        Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
    }
    let mut cab = [0u8; 12];
    f.read_exact(&mut cab).ok()?;
    let mut tablas = vec![0u8; 16 * u16_en(&cab, 4)?.min(100)];
    f.read_exact(&mut tablas).ok()?;
    let mut tabla = |nombre: &[u8]| {
        let t = tablas.chunks(16).find(|t| t.starts_with(nombre))?;
        let en = |i: usize| u32::from_be_bytes([t[i], t[i + 1], t[i + 2], t[i + 3]]);
        let mut b = vec![0u8; (en(12) as usize).min(1 << 20)];
        f.seek(SeekFrom::Start(en(8) as u64)).ok()?;
        f.read_exact(&mut b).ok()?;
        Some(b)
    };
    let nombres = tabla(b"name")?;
    let textos = u16_en(&nombres, 4)?;
    // De cada nombre, el que está en español; si no, en inglés; si no, el primero
    let leer = |cual: usize| {
        (0..u16_en(&nombres, 2)?)
            .filter_map(|i| {
                let r = nombres.get(6 + i * 12..18 + i * 12)?;
                if u16_en(r, 6)? != cual {
                    return None;
                }
                let ini = textos + u16_en(r, 10)?;
                let b = nombres.get(ini..ini + u16_en(r, 8)?)?;
                // En Windows, dos bytes por letra; en Macintosh, uno
                let windows = u16_en(r, 0)? == 3;
                let t = if windows { char::decode_utf16(b.as_chunks::<2>().0.iter().map(|p| u16::from_be_bytes(*p))).map(|c| c.unwrap_or('?')).collect() } else { b.iter().map(|&c| c as char).collect::<String>() };
                let orden = match (windows, u16_en(r, 4)?) {
                    (true, 0x0C0A | 0x040A) => 0,
                    (true, 0x0409) => 1,
                    (true, _) => 2,
                    _ => 3,
                };
                Some((orden, i, t))
            })
            .min()
            .map(|(_, _, t)| t)
            .filter(|t| !t.is_empty())
    };
    let postscript = leer(6)?;
    let os2 = tabla(b"OS/2").unwrap_or_default();
    // Licencia y, entre los alfabetos que dice cubrir, el latino. Las de símbolos no lo marcan
    let sirve = u16_en(&os2, 8).is_some_and(|p| p & 0b0110 == 0) && os2.get(45).is_some_and(|b| b & 1 != 0) && tablas.chunks(16).any(|t| t.starts_with(b"glyf"));
    Some(Ficha { completo: leer(4).unwrap_or_else(|| postscript.clone()), postscript, sirve })
}

/// Permiso de incrustación de una fuente: tiene que dejar editar (los bits 1 y 2 lo impiden).
pub fn no_deja_editar(ttf: &[u8]) -> bool {
    FontRef::new(ttf).ok().and_then(|f| f.os2().ok().map(|t| t.fs_type())).is_some_and(|p| p & 0b0110 != 0)
}

fn abrir(ttf: Vec<u8>, misma: bool) -> Option<Completa> {
    let f = FontRef::new(&ttf).ok()?;
    // Solo sirven las de contornos TrueType
    if no_deja_editar(&ttf) || f.glyf().is_err() {
        return None;
    }
    let m = f.metrics(Size::unscaled(), LocationRef::default());
    let k = 1000.0 / m.units_per_em as f64;
    let mapa = f.charmap();
    let medidas = f.glyph_metrics(Size::unscaled(), LocationRef::default());
    let ancho = |c: u8| mapa.map(dibujado(c)).and_then(|g| medidas.advance_width(g)).unwrap_or(0.0) as f64 * k;
    let alto = |c: u8| winansi(c).and_then(|u| mapa.map(u)).and_then(|g| medidas.bounds(g)).map_or(0.0, |b| (b.y_max - b.y_min) as f64 * k);
    let caja = m.bounds?;
    let nombre = ficha(std::io::Cursor::new(&ttf))?.postscript;
    let l = llave(&nombre);
    Some(Completa {
        anchos: (0x20..=0xFF).map(ancho).collect(),
        altos: (0x20..=0xFF).map(alto).collect(),
        escala: 1.0,
        ascendente: m.ascent as f64 * k,
        descendente: m.descent as f64 * k,
        ancho_caja: (caja.x_min as f64 * k, caja.x_max as f64 * k),
        unidades: 1000.0 / k,
        fija: m.is_monospace,
        serifa: f.os2().is_ok_and(|t| (1..=7).contains(&(t.s_family_class() >> 8))),
        cursiva: l.contains("italic"),
        negrita: l.contains("bold"),
        nombre,
        misma,
        completada: false,
        ttf,
    })
}

/// Cambia el alto de la caja en la tabla `head` de una fuente TrueType, y rehace sus sumas de control.
pub fn ajustar_caja(mut ttf: Vec<u8>, unidades: f64, abajo: f64, arriba: f64) -> Vec<u8> {
    let u32_en = |b: &[u8], i: usize| b.get(i..i + 4).map(|v| u32::from_be_bytes([v[0], v[1], v[2], v[3]]));
    let suma = |b: &[u8]| b.chunks(4).fold(0u32, |s, p| s.wrapping_add(p.iter().enumerate().fold(0, |n, (i, &x)| n | (x as u32) << (24 - 8 * i))));
    let tablas = ttf.get(4..6).map_or(0, |v| u16::from_be_bytes([v[0], v[1]]) as usize);
    let Some(ficha) = (0..tablas).map(|i| 12 + 16 * i).find(|&i| ttf.get(i..i + 4) == Some(b"head")) else { return ttf };
    let (Some(ini), Some(largo)) = (u32_en(&ttf, ficha + 8), u32_en(&ttf, ficha + 12)) else { return ttf };
    let (ini, fin) = (ini as usize, ini as usize + largo as usize);
    if largo < 54 || fin > ttf.len() {
        return ttf;
    }
    let a_unidades = |v: f64| ((v * unidades / 1000.0).round() as i16).to_be_bytes();
    ttf[ini + 38..ini + 40].copy_from_slice(&a_unidades(abajo));
    ttf[ini + 42..ini + 44].copy_from_slice(&a_unidades(arriba));
    ttf[ini + 8..ini + 12].fill(0);
    let s = suma(&ttf[ini..fin]);
    ttf[ficha + 4..ficha + 8].copy_from_slice(&s.to_be_bytes());
    let total = 0xB1B0_AFBAu32.wrapping_sub(suma(&ttf));
    ttf[ini + 8..ini + 12].copy_from_slice(&total.to_be_bytes());
    ttf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres_de_la_misma_fuente() {
        for n in ["TimesNewRomanPS-BoldMT", "TimesNewRoman,Bold", "Times New Roman Bold"] {
            assert_eq!(llave(n), "timesnewromanbold", "{n}");
        }
        assert_eq!(llave("ArialMT"), llave("Arial"));
        assert_eq!(llave("TimesNewRomanPSMT"), "timesnewroman");
        assert_eq!(llave("Carlito-Regular"), llave("Carlito"));
    }

    #[test]
    fn familias() {
        let f = |n: &str| familia(n);
        assert_eq!(f("TimesNewRomanPS-BoldItalicMT"), ("timesnewroman".into(), true, true));
        assert_eq!((f("ArialMT"), f("Arial-BoldMT")), (("arial".into(), false, false), ("arial".into(), true, false)));
        assert_eq!((f("Georgia-Italic-PE"), f("SegoeUI-Semibold")), (("georgia".into(), false, true), ("segoeuisemibold".into(), false, false)));
    }

    #[test]
    fn codificacion_de_los_campos() {
        assert_eq!((winansi(0x80), winansi(0xB7), winansi(0xE7)), (Some('€'), Some('·'), Some('ç')));
        assert_eq!(winansi(0x81), None);
    }

    #[test]
    fn la_caja_cambia_y_las_sumas_cuadran() {
        // Una fuente mínima: solo la cabecera y una tabla `head`
        let mut ttf = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        ttf.extend(b"head\0\0\0\0\0\0\0\x1c\0\0\0\x36");
        ttf.extend([7u8; 56]);
        let f = ajustar_caja(ttf, 2048.0, -212.0, 905.0);
        let i16_en = |i: usize| i16::from_be_bytes([f[i], f[i + 1]]);
        assert_eq!((i16_en(28 + 38), i16_en(28 + 42)), (-434, 1853));
        let suma = f.chunks(4).fold(0u32, |s, p| s.wrapping_add(u32::from_be_bytes([p[0], p[1], p[2], p[3]])));
        assert_eq!(suma, 0xB1B0_AFBA);
        assert_eq!(ajustar_caja(vec![1, 2, 3], 1000.0, 0.0, 0.0), [1, 2, 3]);
    }

    #[test]
    fn la_letra_parecida_se_iguala_en_altura() {
        let altos = vec![500.0; 224];
        let con = |alto: f64, n: usize| escala(&"abcdefgh".chars().take(n).map(|c| (c, (500.0, Some(alto)))).collect(), &altos);
        assert!((con(550.0, 8) - 1.1).abs() < 1e-9);
        // Con pocas letras no hay de qué fiarse, y nunca cambia demasiado
        assert_eq!((con(550.0, 3), con(900.0, 8)), (1.0, 1.25));
    }
}
