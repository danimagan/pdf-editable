//! La letra con la que se escribe al editar: una fuente completa, la misma del PDF si está en el equipo.

use crate::codigos::Fuente;
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::TableProvider;
use skrifa::{FontRef, MetadataProvider};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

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

/// Las fuentes disponibles, por su nombre PostScript.
#[derive(Default)]
pub struct Catalogo(HashMap<String, PathBuf>);

/// Una fuente lista para incrustar en un campo.
pub struct Completa {
    pub ttf: Vec<u8>,
    /// Nombre PostScript real.
    pub nombre: String,
    /// Anchos de los códigos 32 a 255, en milésimas.
    pub anchos: Vec<f64>,
    pub ascendente: f64,
    pub descendente: f64,
    pub caja: [f64; 4],
    pub fija: bool,
    pub serifa: bool,
    pub cursiva: bool,
    pub negrita: bool,
    /// Es la misma letra del PDF (por su nombre), no una parecida.
    pub misma: bool,
}

impl Catalogo {
    /// Las carpetas de fuentes de Windows: la del sistema y la del usuario.
    pub fn carpetas_del_sistema() -> Vec<PathBuf> {
        let en = |variable: &str, dentro: &str| std::env::var_os(variable).map(|v| PathBuf::from(v).join(dentro));
        [en("WINDIR", "Fonts"), en("LOCALAPPDATA", "Microsoft/Windows/Fonts")].into_iter().flatten().collect()
    }

    /// Lee el nombre de cada fuente de esas carpetas, sin cargarlas enteras.
    pub fn leer(carpetas: &[PathBuf]) -> Catalogo {
        let mut c = Catalogo::default();
        let mut pendientes = carpetas.to_vec();
        while let Some(dir) = pendientes.pop() {
            let mut entradas: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
            entradas.sort_by_key(|e| e.file_name());
            for e in entradas {
                let p = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    pendientes.push(p);
                } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ttf"))
                    && let Some(n) = nombre_postscript(&p)
                {
                    c.0.entry(llave(&n)).or_insert(p);
                }
            }
        }
        c
    }

    pub fn cuantas(&self) -> usize {
        self.0.len()
    }

    /// La misma letra o, si no está, una de su clase (con serifa, sin serifa o de ancho fijo).
    pub fn buscar(&self, f: &Fuente) -> Option<Completa> {
        let l = llave(&f.nombre);
        let negrita = l.contains("bold") || l.contains("negr") || l.contains("heavy") || l.contains("black") || f.negrita;
        let cursiva = l.contains("italic") || f.cursiva;
        let estilo = match (negrita, cursiva) {
            (false, false) => "",
            (true, false) => "bold",
            (false, true) => "italic",
            (true, true) => "bolditalic",
        };
        let clase: &[&str] = if f.fija || l.starts_with("courier") {
            &["couriernew", "liberationmono", "cousine"]
        } else if f.serifa || l.starts_with("times") {
            &["timesnewroman", "liberationserif", "tinos"]
        } else {
            &["arial", "liberationsans", "arimo"]
        };
        let exacta = std::iter::once((l, true));
        let parecidas = clase.iter().flat_map(|c| [(format!("{c}{estilo}"), false), (c.to_string(), false)]);
        exacta.chain(parecidas).find_map(|(n, misma)| abrir(self.0.get(&n)?, misma))
    }
}

/// `TimesNewRomanPS-BoldMT`, `TimesNewRoman,Bold` y `Times New Roman Bold` son la misma.
fn llave(nombre: &str) -> String {
    let n: String = nombre.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    let n = n.replace("oblique", "italic").replace("psbold", "bold").replace("psitalic", "italic");
    let n = n.strip_suffix("mt").unwrap_or(&n);
    let n = n.strip_suffix("ps").unwrap_or(n);
    n.strip_suffix("regular").unwrap_or(n).to_string()
}

/// El nombre PostScript (nameID 6), leyendo solo la tabla `name` del archivo.
fn nombre_postscript(p: &Path) -> Option<String> {
    fn u16_en(b: &[u8], i: usize) -> Option<usize> {
        Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
    }
    let mut f = std::fs::File::open(p).ok()?;
    let mut cab = [0u8; 12];
    f.read_exact(&mut cab).ok()?;
    let mut tablas = vec![0u8; 16 * u16_en(&cab, 4)?.min(100)];
    f.read_exact(&mut tablas).ok()?;
    let t = tablas.chunks(16).find(|t| t.starts_with(b"name"))?;
    let en = |i: usize| u32::from_be_bytes([t[i], t[i + 1], t[i + 2], t[i + 3]]);
    let mut nombres = vec![0u8; (en(12) as usize).min(1 << 20)];
    f.seek(SeekFrom::Start(en(8) as u64)).ok()?;
    f.read_exact(&mut nombres).ok()?;
    let textos = u16_en(&nombres, 4)?;
    (0..u16_en(&nombres, 2)?).find_map(|i| {
        let r = nombres.get(6 + i * 12..18 + i * 12)?;
        if u16_en(r, 6)? != 6 {
            return None;
        }
        let ini = textos + u16_en(r, 10)?;
        let b = nombres.get(ini..ini + u16_en(r, 8)?)?;
        // En Windows, dos bytes por letra; en Macintosh, uno. El nombre PostScript solo lleva ASCII
        Some(b.iter().filter(|&&c| c != 0).map(|&c| c as char).collect())
    })
}

fn abrir(ruta: &Path, misma: bool) -> Option<Completa> {
    let ttf = std::fs::read(ruta).ok()?;
    let f = FontRef::new(&ttf).ok()?;
    // Permiso de incrustación: tiene que dejar editar (los bits 1 y 2 lo impiden). Solo sirven las de contornos TrueType
    let permiso = f.os2().map_or(0, |t| t.fs_type());
    if permiso & 0b0110 != 0 || f.glyf().is_err() {
        return None;
    }
    let m = f.metrics(Size::unscaled(), LocationRef::default());
    let k = 1000.0 / m.units_per_em as f64;
    let mapa = f.charmap();
    let medidas = f.glyph_metrics(Size::unscaled(), LocationRef::default());
    let ancho = |c: u8| winansi(c).and_then(|u| mapa.map(u)).and_then(|g| medidas.advance_width(g)).unwrap_or(0.0) as f64 * k;
    let caja = m.bounds?;
    let nombre = nombre_postscript(ruta)?;
    let l = llave(&nombre);
    Some(Completa {
        anchos: (0x20..=0xFF).map(ancho).collect(),
        ascendente: m.ascent as f64 * k,
        descendente: m.descent as f64 * k,
        caja: [caja.x_min, caja.y_min, caja.x_max, caja.y_max].map(|v| v as f64 * k),
        fija: m.is_monospace,
        serifa: f.os2().is_ok_and(|t| (1..=7).contains(&(t.s_family_class() >> 8))),
        cursiva: l.contains("italic"),
        negrita: l.contains("bold"),
        nombre,
        misma,
        ttf,
    })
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
    fn codificacion_de_los_campos() {
        assert_eq!((winansi(0x80), winansi(0xB7), winansi(0xE7)), (Some('€'), Some('·'), Some('ç')));
        assert_eq!(winansi(0x81), None);
    }
}
