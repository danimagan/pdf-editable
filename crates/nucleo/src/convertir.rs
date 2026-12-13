//! De un PDF a otro igual con el texto en campos editables, y comprobación de que se ve igual.

use crate::codigos::Traba;
use crate::contenido::{Caja, Glifo, Interpretado, dentro, interpretar};
use crate::escribir::{Campo, Incrustadas, campos};
use crate::limpiar::{Quitado, limpiar};
use crate::lineas::{Leidas, Linea, agrupar};
use crate::tipografia::Catalogo;
use crate::{Error, Limites, codigos};
use lopdf::{Document, LoadOptions, Object, ObjectId};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{EncryptionState, EncryptionVersion, Permissions};
use pdfium_render::prelude::*;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Copy)]
pub struct Opciones<'a> {
    /// La contraseña, si el PDF la pide para abrirse.
    pub clave: Option<&'a str>,
    /// Protege el PDF nuevo con esa misma contraseña.
    pub mantener_clave: bool,
    pub limites: Limites,
    /// Los importes en columna se escriben alineados a la derecha.
    pub importes_a_la_derecha: bool,
}

pub struct Convertido {
    pub pdf: Vec<u8>,
    pub paginas: usize,
    pub campos: usize,
    /// Parte de lo dibujado que se ve igual que en el original, de 0 a 1, en la peor página.
    pub fidelidad: f64,
    /// Campos en los que se escribe con la misma letra del PDF; en los demás, con una parecida.
    pub campos_misma_letra: usize,
    /// Letras que se han quedado como estaban, sin poder editarse.
    pub letras_fijas: usize,
    pub letras: usize,
    pub motivos: Motivos,
    pub quitado: Quitado,
}

/// Por qué hay letras que no se pueden editar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Motivos {
    pub enlace: usize,
    /// Letras guardadas como dibujos (Type 3).
    pub tipo3: usize,
    /// La fuente del PDF no dice cuánto mide cada letra.
    pub sin_anchos: usize,
    pub codificacion: usize,
    /// Invisible, fuera de la zona visible, o dibujado con un patrón o como recorte.
    pub oculto: usize,
    /// El campo no se veía igual que el original.
    pub aspecto: usize,
    /// No se sabe qué letra es, está girada en un ángulo raro o no hay una fuente con la que escribirla.
    pub otros: usize,
}

/// Puntos por píxel al comparar.
const ESCALA: f64 = 2.0;
/// Parte de la tinta de un campo que puede cambiar. Por encima, ese texto se deja como estaba.
const CAMBIO_MAXIMO: f64 = 0.04;

pub fn convertir(pdfium: &Pdfium, catalogo: &Catalogo, datos: &[u8], op: &Opciones) -> Result<Convertido, Error> {
    let empezado = Instant::now();
    let original = crate::lector::abrir(pdfium, datos, op.clave)?;
    op.limites.comprobar(datos.len() as u64, original.pages().len() as usize)?;
    let a_tiempo = || match op.limites.tiempo {
        Some(t) if empezado.elapsed() > t => Err(Error::Limite(crate::Limite::Tiempo)),
        _ => Ok(()),
    };
    let mut doc = match op.clave {
        Some(c) => Document::load_mem_with_options(datos, LoadOptions::with_password(c)),
        None => Document::load_mem(datos),
    }
    .map_err(|_| Error::PdfDanado)?;
    let ids: Vec<ObjectId> = doc.page_iter().collect();
    if ids.len() != original.pages().len() as usize {
        return Err(Error::PdfDanado);
    }
    let quitado = limpiar(&mut doc).map_err(|_| Error::PdfDanado)?;

    let mut paginas: Vec<Hoja> = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        a_tiempo()?;
        let pagina = original.pages().get(i as PdfPageIndex).map_err(|_| Error::PdfDanado)?;
        paginas.push(Hoja::leer(&doc, id, &pagina));
    }

    // Se escribe, se compara y, si algún campo no se ve igual, se repite dejando ese texto como estaba
    let mut intento = 0;
    loop {
        a_tiempo()?;
        let mut nuevo = doc.clone();
        let mut fuentes = Incrustadas::default();
        let mut todos = Vec::new();
        for (i, h) in paginas.iter_mut().enumerate() {
            let hechos = h.escribir(&mut nuevo, i + 1, catalogo, &mut fuentes, op.importes_a_la_derecha).map_err(|_| Error::PdfDanado)?;
            todos.extend(hechos);
        }
        let n = todos.len();
        fuentes.cerrar(&mut nuevo, todos).map_err(|_| Error::PdfDanado)?;
        nuevo.prune_objects();
        let mut pdf = Vec::new();
        nuevo.save_to(&mut pdf).map_err(|_| Error::PdfDanado)?;

        let (mut fidelidad, mut malos) = (1.0f64, 0);
        {
            let hecho = crate::lector::abrir(pdfium, &pdf, None)?;
            for (i, h) in paginas.iter_mut().enumerate() {
                a_tiempo()?;
                let (f, m) = h.comparar(&original, &hecho, i as PdfPageIndex)?;
                fidelidad = fidelidad.min(f);
                malos += m;
            }
        }
        intento += 1;
        if malos > 0 && intento < 4 {
            continue;
        }
        if let Some(c) = op.clave.filter(|c| op.mantener_clave && !c.is_empty()) {
            pdf = proteger(nuevo, c).ok_or(Error::PdfDanado)?;
        }
        let letras = paginas.iter().map(Hoja::letras).sum();
        let editables: usize = paginas.iter().map(|h| h.editables).sum();
        let campos_misma_letra = paginas.iter().flat_map(|h| &h.campos).filter(|(_, c)| c.misma_letra).count();
        let motivos = paginas.iter().fold(Motivos::default(), |m, h| h.motivos(m));
        return Ok(Convertido { pdf, paginas: ids.len(), campos: n, campos_misma_letra, fidelidad, letras_fijas: letras - editables.min(letras), letras, motivos, quitado });
    }
}

/// Cifra el PDF con AES-256, el método actual de la norma, que leen Adobe, Chrome y Edge.
fn proteger(mut doc: Document, clave: &str) -> Option<Vec<u8>> {
    let mut llave = [0u8; 32];
    let mut id = [0u8; 16];
    getrandom::fill(&mut llave).ok()?;
    getrandom::fill(&mut id).ok()?;
    let id = Object::String(id.to_vec(), lopdf::StringFormat::Hexadecimal);
    doc.trailer.set("ID", vec![id.clone(), id]);
    let filtro: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let version = EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filtro)]),
        file_encryption_key: &llave,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: clave,
        user_password: clave,
        permissions: Permissions::all(),
    };
    doc.encrypt(&EncryptionState::try_from(version).ok()?).ok()?;
    let mut pdf = Vec::new();
    doc.save_to(&mut pdf).ok()?;
    Some(pdf)
}

/// Una página durante la conversión.
struct Hoja {
    id: ObjectId,
    interpretado: Option<Interpretado>,
    leidas: Leidas,
    colores: Vec<(f64, f64, [f64; 3])>,
    enlaces: Vec<Caja>,
    caja: Caja,
    giro: i64,
    intocables: HashSet<usize>,
    lineas: Vec<Linea>,
    campos: Vec<(usize, Campo)>,
    editables: usize,
}

impl Hoja {
    fn leer(doc: &Document, id: ObjectId, pagina: &PdfPage) -> Hoja {
        let mut leidas = Leidas::default();
        let mut colores = Vec::new();
        if let Ok(t) = pagina.text() {
            for c in t.chars().iter() {
                if c.is_generated().unwrap_or(false) {
                    continue;
                }
                let (Ok((x, y)), Some(u)) = (c.origin(), c.unicode_char()) else { continue };
                let (x, y) = (x.value as f64, y.value as f64);
                leidas.poner(x, y, u);
                if let Ok(k) = c.fill_color() {
                    colores.push((x, y, [k.red(), k.green(), k.blue()].map(|v| v as f64 / 255.0)));
                }
            }
        }
        let interpretado = interpretar(doc, id).filter(|p| !p.glifos.is_empty());
        let (caja, giro) = medidas(doc, id);
        Hoja { id, interpretado, leidas, colores, enlaces: enlaces(doc, id), caja, giro, intocables: HashSet::new(), lineas: Vec::new(), campos: Vec::new(), editables: 0 }
    }

    /// Letras visibles de la página, sin contar espacios.
    fn letras(&self) -> usize {
        self.interpretado.iter().flat_map(|p| &p.glifos).filter(|g| visible(g)).count()
    }

    fn motivos(&self, mut m: Motivos) -> Motivos {
        let Some(p) = &self.interpretado else { return m };
        let hechas: HashSet<usize> = self.campos.iter().flat_map(|(l, _)| &self.lineas[*l].glifos).copied().collect();
        for (i, g) in p.glifos.iter().enumerate().filter(|(i, g)| !hechas.contains(i) && visible(g)) {
            let cual = if let Some(t) = p.fuentes[g.estilo.fuente].traba {
                match t {
                    Traba::Tipo3 => &mut m.tipo3,
                    Traba::SinAnchos => &mut m.sin_anchos,
                    Traba::Codificacion => &mut m.codificacion,
                }
            } else if !g.apto {
                &mut m.oculto
            } else if self.enlaces.iter().any(|z| dentro(z, g.centro())) {
                &mut m.enlace
            } else if self.intocables.contains(&i) {
                &mut m.aspecto
            } else {
                &mut m.otros
            };
            *cual += 1;
        }
        m
    }

    fn escribir(&mut self, doc: &mut Document, numero: usize, catalogo: &Catalogo, fuentes: &mut Incrustadas, importes: bool) -> lopdf::Result<Vec<Object>> {
        let Some(p) = &self.interpretado else { return Ok(Vec::new()) };
        self.lineas = agrupar(p, &self.leidas, &self.enlaces, &self.intocables, self.caja, importes);
        let color = |(x, y): (f64, f64)| self.colores.iter().find(|c| (c.0 - x).abs() < 0.3 && (c.1 - y).abs() < 0.3).map(|c| c.2);
        self.campos = campos(doc, self.id, numero, p, &self.lineas, color, catalogo, fuentes);
        let quitar: HashSet<usize> = self.campos.iter().flat_map(|(l, _)| &self.lineas[*l].glifos).copied().collect();
        self.editables = quitar.iter().filter(|&&g| visible(&p.glifos[g])).count();
        p.reescribir(doc, self.id, &quitar)?;
        let nuevos: Vec<Object> = self.campos.iter().map(|(_, c)| c.id.into()).collect();
        if !nuevos.is_empty() {
            let mut notas = doc.get_dictionary(self.id).ok().and_then(|d| codigos::lista(doc, d, b"Annots")).cloned().unwrap_or_default();
            notas.extend(nuevos.iter().cloned());
            doc.get_dictionary_mut(self.id)?.set("Annots", notas);
        }
        Ok(nuevos)
    }

    /// Dibuja la página en los dos PDF y los compara. Devuelve la fidelidad y cuántos campos no se ven igual: su
    /// texto pasa a ser intocable.
    fn comparar(&mut self, original: &PdfDocument, nuevo: &PdfDocument, i: PdfPageIndex) -> Result<(f64, usize), Error> {
        let dibujar = |d: &PdfDocument| -> Option<image::RgbImage> {
            let conf = PdfRenderConfig::new().scale_page_by_factor(ESCALA as f32).render_form_data(true);
            Some(d.pages().get(i).ok()?.render_with_config(&conf).ok()?.as_image().ok()?.to_rgb8())
        };
        let (a, b) = (dibujar(original).ok_or(Error::PdfDanado)?, dibujar(nuevo).ok_or(Error::PdfDanado)?);
        if a.dimensions() != b.dimensions() {
            return Ok((0.0, 0));
        }
        let fondo = color_de_fondo(&a);
        let distancia = |p: &image::Rgb<u8>, q: &image::Rgb<u8>| (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap_or(0);
        let lejos = |p: &image::Rgb<u8>, q: &image::Rgb<u8>| distancia(p, q) > 32;
        // PDFium coloca cada letra en un píxel entero y suaviza el borde según dónde caiga. Solo es un cambio si el
        // píxel se sale de lo que hay alrededor, en el otro dibujo: una letra que falta, que sobra o de otro color
        let cerca = |im: &image::RgbImage, x: u32, y: u32, p: &image::Rgb<u8>| {
            let (mut min, mut max) = ([255u8; 3], [0u8; 3]);
            for i in x.saturating_sub(1)..(x + 2).min(im.width()) {
                for j in y.saturating_sub(1)..(y + 2).min(im.height()) {
                    let q = im.get_pixel(i, j);
                    for c in 0..3 {
                        (min[c], max[c]) = (min[c].min(q[c]), max[c].max(q[c]));
                    }
                }
            }
            (0..3).all(|c| p[c] >= min[c].saturating_sub(32) && p[c] <= max[c].saturating_add(32))
        };
        // (tinta, píxeles que cambian) en una zona
        let medir = |x0: u32, y0: u32, x1: u32, y1: u32| {
            let (mut tinta, mut cambian) = (0usize, 0usize);
            for y in y0..y1.min(a.height()) {
                for x in x0..x1.min(a.width()) {
                    let (p, q) = (a.get_pixel(x, y), b.get_pixel(x, y));
                    tinta += (lejos(p, &fondo) || lejos(q, &fondo)) as usize;
                    cambian += (lejos(p, q) && (!cerca(&b, x, y, p) || !cerca(&a, x, y, q))) as usize;
                }
            }
            (tinta, cambian)
        };
        let mut malos = 0;
        for (l, c) in &self.campos {
            let z = self.a_pixeles(&c.zona);
            let (tinta, cambian) = medir(z[0], z[1], z[2], z[3]);
            if cambian > 2 && cambian as f64 > CAMBIO_MAXIMO * tinta as f64 {
                malos += 1;
                self.intocables.extend(&self.lineas[*l].glifos);
            }
        }
        let (tinta, cambian) = medir(0, 0, a.width(), a.height());
        Ok((1.0 - cambian as f64 / tinta.max(1) as f64, malos))
    }

    /// De puntos de la página a píxeles del dibujo, con el recorte y el giro de la hoja.
    fn a_pixeles(&self, z: &Caja) -> [u32; 4] {
        let [x0, y0, x1, y1] = self.caja;
        let v = match self.giro {
            90 => [z[1] - y0, z[0] - x0, z[3] - y0, z[2] - x0],
            180 => [x1 - z[2], z[1] - y0, x1 - z[0], z[3] - y0],
            270 => [y1 - z[3], x1 - z[2], y1 - z[1], x1 - z[0]],
            _ => [z[0] - x0, y1 - z[3], z[2] - x0, y1 - z[1]],
        };
        [(v[0] * ESCALA).floor(), (v[1] * ESCALA).floor(), (v[2] * ESCALA).ceil(), (v[3] * ESCALA).ceil()].map(|v| v.max(0.0) as u32)
    }
}

fn visible(g: &Glifo) -> bool {
    g.bytes != [32] && g.texto.as_deref().is_none_or(|t| !t.trim().is_empty())
}

/// El color más repetido, mirando uno de cada siete píxeles.
fn color_de_fondo(im: &image::RgbImage) -> image::Rgb<u8> {
    let mut v = std::collections::HashMap::new();
    for p in im.pixels().step_by(7) {
        *v.entry(*p).or_insert(0usize) += 1;
    }
    v.into_iter().max_by_key(|e| (e.1, e.0.0)).map_or(image::Rgb([255; 3]), |e| e.0)
}

/// Zona visible de la hoja y su giro (0, 90, 180 o 270), propios o heredados.
fn medidas(doc: &Document, pagina: ObjectId) -> (Caja, i64) {
    let heredado = |k: &[u8]| {
        let mut d = doc.get_dictionary(pagina).ok();
        for _ in 0..50 {
            let p = d?;
            if let Ok(o) = p.get(k) {
                return doc.dereference(o).ok().map(|(_, o)| o.clone());
            }
            d = p.get(b"Parent").ok().and_then(|o| codigos::diccionario(doc, o));
        }
        None
    };
    let caja = |k: &[u8]| -> Option<Caja> {
        let Object::Array(v) = heredado(k)? else { return None };
        let v: Vec<f64> = v.iter().filter_map(|o| codigos::numero(doc, o)).collect();
        let &[a, b, c, d] = v.as_slice() else { return None };
        Some([a.min(c), b.min(d), a.max(c), b.max(d)])
    };
    let hoja = caja(b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let r = caja(b"CropBox").unwrap_or(hoja);
    let visible = [r[0].max(hoja[0]), r[1].max(hoja[1]), r[2].min(hoja[2]), r[3].min(hoja[3])];
    let giro = heredado(b"Rotate").and_then(|o| codigos::numero(doc, &o)).unwrap_or(0.0) as i64;
    (visible, giro.rem_euclid(360))
}

/// Las zonas con un enlace: su texto no se edita.
fn enlaces(doc: &Document, pagina: ObjectId) -> Vec<Caja> {
    let Some(notas) = doc.get_dictionary(pagina).ok().and_then(|d| codigos::lista(doc, d, b"Annots")) else { return Vec::new() };
    notas
        .iter()
        .filter_map(|o| codigos::diccionario(doc, o))
        .filter(|d| codigos::nombre(doc, d, b"Subtype") == "Link")
        .filter_map(|d| match codigos::numeros(doc, d, b"Rect")?.as_slice() {
            &[a, b, c, d] => Some([a.min(c), b.min(d), a.max(c), b.max(d)]),
            _ => None,
        })
        .collect()
}
