//! Completa una fuente recortada: las letras que el PDF ya trae, con su propio dibujo, y las que faltan, de la fuente más
//! parecida. Así, al editar, lo que ya estaba escrito no cambia de aspecto.

use crate::tipografia::{Completa, Muestra, dibujado, winansi};
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape};
use pdfium_render::prelude::*;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use std::collections::{HashMap, HashSet};
use write_fonts::FontBuilder;
use write_fonts::tables::{cmap::Cmap, glyf, head, hhea::Hhea, hmtx, maxp::Maxp, name, post::Post};
use write_fonts::types::{FWord, Fixed, GlyphId, NameId, UfWord, Version16Dot16};

/// El dibujo de cada letra, en milésimas del tamaño de la fuente.
pub type Contornos = HashMap<char, BezPath>;

/// Unidades por cuadro de la fuente nueva.
const UNIDADES: f64 = 2000.0;
/// Letras propias que hacen falta para que merezca la pena completarla.
const MINIMAS: usize = 5;

/// El dibujo de las letras usadas en el documento, por nombre de su fuente (sin el prefijo de recorte).
pub fn contornos(pdfium: &Pdfium, datos: &[u8], clave: Option<&str>, quiero: &HashSet<String>) -> HashMap<String, Contornos> {
    let mut todos: HashMap<String, Contornos> = HashMap::new();
    if quiero.is_empty() {
        return todos;
    }
    let b = pdfium.bindings();
    // SAFETY: cada objeto de PDFium se usa solo mientras su documento y su página siguen abiertos, se comprueba que no sea
    // nulo y se cierra una sola vez, en orden inverso
    unsafe {
        let doc = b.FPDF_LoadMemDocument64(datos, clave);
        if doc.is_null() {
            return todos;
        }
        for i in 0..b.FPDF_GetPageCount(doc) {
            let pagina = b.FPDF_LoadPage(doc, i);
            if pagina.is_null() {
                continue;
            }
            let texto = b.FPDFText_LoadPage(pagina);
            if !texto.is_null() {
                let mut vistas: HashMap<FPDF_FONT, Option<String>> = HashMap::new();
                for k in 0..b.FPDFText_CountChars(texto) {
                    let Some(c) = char::from_u32(b.FPDFText_GetUnicode(texto, k)).filter(|c| !c.is_whitespace() && !c.is_control()) else { continue };
                    let objeto = b.FPDFText_GetTextObject(texto, k);
                    let fuente = if objeto.is_null() { continue } else { b.FPDFTextObj_GetFont(objeto) };
                    if fuente.is_null() {
                        continue;
                    }
                    let nombre = vistas.entry(fuente).or_insert_with(|| nombre_de(b, fuente).filter(|n| quiero.contains(n)));
                    let Some(nombre) = nombre else { continue };
                    let suyas = todos.entry(nombre.clone()).or_default();
                    if !suyas.contains_key(&c)
                        && let Some(p) = contorno(b, fuente, c as u32)
                        // Si no encuentra la letra, PDFium da el recuadro de «no existe»
                        && contorno(b, fuente, 0xE5FF).is_none_or(|n| n != p)
                    {
                        suyas.insert(c, p);
                    }
                }
                b.FPDFText_ClosePage(texto);
            }
            b.FPDF_ClosePage(pagina);
        }
        b.FPDF_CloseDocument(doc);
    }
    todos
}

unsafe fn nombre_de(b: &dyn PdfiumLibraryBindings, fuente: FPDF_FONT) -> Option<String> {
    let mut v = vec![0u8; 256];
    let n = unsafe { b.FPDFFont_GetBaseFontName(fuente, v.as_mut_ptr().cast(), v.len() as _) } as usize;
    v.truncate(n.checked_sub(1).filter(|n| *n < 256)?);
    Some(crate::codigos::sin_recorte(&String::from_utf8_lossy(&v)).to_string())
}

unsafe fn contorno(b: &dyn PdfiumLibraryBindings, fuente: FPDF_FONT, letra: u32) -> Option<BezPath> {
    let mut p = BezPath::new();
    unsafe {
        let g = b.FPDFFont_GetGlyphPath(fuente, letra, 1000.0);
        if g.is_null() {
            return None;
        }
        let mut curva: Vec<Point> = Vec::new();
        for i in 0..b.FPDFGlyphPath_CountGlyphSegments(g) {
            let s = b.FPDFGlyphPath_GetGlyphPathSegment(g, i);
            let (mut x, mut y) = (0.0f32, 0.0f32);
            if s.is_null() || b.FPDFPathSegment_GetPoint(s, &mut x, &mut y) == 0 {
                return None;
            }
            let punto = Point::new(x as f64, y as f64);
            match b.FPDFPathSegment_GetType(s) {
                // Línea, curva y salto
                0 => p.line_to(punto),
                1 => {
                    curva.push(punto);
                    if let [a, c, d] = curva[..] {
                        p.curve_to(a, c, d);
                        curva.clear();
                    }
                }
                2 => {
                    if !p.is_empty() && !matches!(p.elements().last(), Some(PathEl::ClosePath)) {
                        p.close_path();
                    }
                    p.move_to(punto);
                }
                _ => return None,
            }
            if b.FPDFPathSegment_GetClose(s) != 0 && curva.is_empty() {
                p.close_path();
            }
        }
    }
    if !matches!(p.elements().first(), Some(PathEl::MoveTo(_))) {
        return None;
    }
    if !matches!(p.elements().last(), Some(PathEl::ClosePath)) {
        p.close_path();
    }
    // Según el tipo de fuente, PDFium da el dibujo al tamaño pedido o a tamaño 1
    let caja = p.bounding_box();
    Some(if caja.width().max(caja.height()) < 10.0 { Affine::scale(1000.0) * p } else { p })
}

/// La fuente `nombre` del PDF con todas las letras de los campos. `None` si no se conocen bastantes de las suyas.
pub fn completar(nombre: &str, propias: &Contornos, muestra: &Muestra, parecida: &Completa) -> Option<Completa> {
    let suyas: Contornos = propias.iter().filter(|(c, p)| fiable(**c, p, muestra)).map(|(c, p)| (*c, p.clone())).collect();
    if suyas.len() < MINIMAS {
        return None;
    }
    let otras = dibujos(&parecida.ttf, parecida.escala)?;
    let mut letras: Vec<(char, BezPath, f64)> = Vec::new();
    for codigo in 0x20u8..=0xFF {
        let Some(c) = winansi(codigo) else { continue };
        let ancho = parecida.anchos[codigo as usize - 0x20] * parecida.escala;
        let propio = muestra.get(&c).map(|m| m.0);
        let (dibujo, ancho) = if c.is_whitespace() {
            (BezPath::new(), propio.or_else(|| muestra.get(&' ').map(|m| m.0)).unwrap_or(ancho))
        } else if let (Some(p), Some(a)) = (suyas.get(&c), propio) {
            (p.clone(), a)
        } else if let Some(v) = con_acento(c, &suyas, muestra, &otras) {
            v
        } else {
            let Some(p) = otras.get(&c) else { continue };
            (p.clone(), ancho)
        };
        letras.push((c, dibujo, ancho));
    }
    let nombre: String = nombre.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(50).chain("-PE".chars()).collect();
    let (ascendente, descendente) = (parecida.ascendente * parecida.escala, parecida.descendente * parecida.escala);
    let ttf = montar(&nombre, &nombre, &letras, ascendente, descendente)?;
    let anchos = (0x20u8..=0xFF).map(|k| letras.iter().find(|l| l.0 == dibujado(k)).map_or(0.0, |l| l.2)).collect();
    let caja = letras.iter().filter(|l| !l.1.is_empty()).map(|l| l.1.bounding_box()).reduce(|a, b| a.union(b))?;
    Some(Completa {
        ttf,
        nombre,
        anchos,
        altos: Vec::new(),
        escala: 1.0,
        ascendente,
        descendente,
        ancho_caja: (caja.x0, caja.x1),
        unidades: UNIDADES,
        fija: parecida.fija,
        serifa: parecida.serifa,
        cursiva: parecida.cursiva,
        negrita: parecida.negrita,
        misma: false,
        completada: true,
    })
}

/// El dibujo tiene la altura con la que se ve en la página: no es el de otra letra.
fn fiable(c: char, p: &BezPath, muestra: &Muestra) -> bool {
    match muestra.get(&c) {
        Some((_, Some(alto))) => (p.bounding_box().height() - alto).abs() < 30.0,
        Some((_, None)) => true,
        None => false,
    }
}

/// Las letras de una fuente, en milésimas por `escala`.
pub fn dibujos(ttf: &[u8], escala: f64) -> Option<Contornos> {
    struct Pluma(BezPath);
    impl OutlinePen for Pluma {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0.move_to((x as f64, y as f64));
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.0.line_to((x as f64, y as f64));
        }
        fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
            self.0.quad_to((a as f64, b as f64), (x as f64, y as f64));
        }
        fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
            self.0.curve_to((a as f64, b as f64), (c as f64, d as f64), (x as f64, y as f64));
        }
        fn close(&mut self) {
            self.0.close_path();
        }
    }
    let fuente = FontRef::new(ttf).ok()?;
    let (mapa, todas) = (fuente.charmap(), fuente.outline_glyphs());
    let k = 1000.0 / fuente.metrics(Size::unscaled(), LocationRef::default()).units_per_em as f64 * escala;
    let leer = |c: char| {
        let mut p = Pluma(BezPath::new());
        todas.get(mapa.map(c)?)?.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut p).ok()?;
        Some((c, Affine::scale(k) * p.0))
    };
    Some((0x20u8..=0xFF).filter_map(winansi).filter_map(leer).collect())
}

/// Una letra con acento hecha con la letra propia y el acento de la parecida, para que no desentone.
fn con_acento(c: char, suyas: &Contornos, muestra: &Muestra, otras: &Contornos) -> Option<(BezPath, f64)> {
    const CON: &str = "áàäâãéèëêíìïîóòöôõúùüûñýÁÀÄÂÉÈËÊÍÌÏÎÓÒÖÔÚÙÜÛÑ";
    const SIN: &str = "aaaaaeeeeiiiiooooouuuunyAAAAEEEEIIIIOOOOUUUUN";
    let base = SIN.chars().nth(CON.chars().position(|x| x == c)?)?;
    let (propia, ancho) = (suyas.get(&base)?, muestra.get(&base)?.0);
    let (otra, acentuada) = (otras.get(&base)?, otras.get(&c)?);
    // La i pierde el punto: es el trazo suelto de más arriba
    let cuerpo = |p: &BezPath| -> Option<BezPath> {
        if base != 'i' {
            return Some(p.clone());
        }
        let v = trazos(p);
        let punto = v.iter().map(|t| t.bounding_box().y0).fold(f64::MIN, f64::max);
        (v.len() == 2).then(|| v.into_iter().filter(|t| t.bounding_box().y0 < punto).flat_map(|t| t.into_iter()).collect())
    };
    let (propia, otra) = (cuerpo(propia)?, cuerpo(otra)?);
    let (a, b): (Rect, Rect) = (propia.bounding_box(), otra.bounding_box());
    let encima: BezPath = trazos(acentuada).into_iter().filter(|t| t.bounding_box().y0 > b.y1 - 0.12 * b.height()).flat_map(|t| t.into_iter()).collect();
    if encima.is_empty() {
        return None;
    }
    let mueve = Affine::translate((a.center().x - b.center().x, a.y1 - b.y1));
    Some((propia.into_iter().chain(mueve * encima).collect(), ancho))
}

/// Lo que se le hace a una fuente para tener otra.
#[derive(Debug, Clone, Copy, Default)]
pub struct Variante {
    /// La fuente de partida ya tiene una raya debajo de cada letra, y hay que quitársela.
    pub sin_raya: bool,
    pub negrita: bool,
    pub cursiva: bool,
    /// Con una raya debajo. Los números son lo que se suma a cada letra y a cada espacio, para que no queden huecos.
    pub raya: Option<(f64, f64)>,
}

/// Lo que se engorda cada trazo al imitar la negrita, en milésimas: la mitad por cada lado.
const ENGORDAR: f64 = 40.0;
/// La tangente de la inclinación al imitar la cursiva: 12 grados.
const INCLINAR: f64 = 0.2126;
/// Principio y final de la raya, por debajo de la línea.
const RAYA: (f64, f64) = (-150.0, -95.0);
/// Lo que la raya de una letra se mete en la siguiente. Los lectores redondean a píxeles la posición de cada letra: sin
/// esto, se verían cortes.
const SOLAPE: f64 = 30.0;

/// Una fuente nueva a partir de otra: su nombre PostScript y el que se enseña. Los anchos son los de los códigos 32 a 255. La raya va dentro de cada letra porque
/// los campos de un PDF no admiten subrayado: dibujada aparte, desaparecería al editarlos.
pub fn variar(nombre: &str, completo: &str, base: &Completa, v: Variante) -> Option<Completa> {
    let dibujos = dibujos(&base.ttf, 1.0)?;
    let mas = if v.negrita && !base.fija { ENGORDAR / 2.0 } else { 0.0 };
    let mut letras = Vec::new();
    for codigo in 0x20u8..=0xFF {
        let (Some(c), ancho) = (winansi(codigo), base.anchos[codigo as usize - 0x20]) else { continue };
        if ancho <= 0.0 {
            continue;
        }
        let mut p = dibujos.get(&c).cloned().unwrap_or_default();
        if v.sin_raya {
            p = trazos(&p).into_iter().skip(1).flat_map(|t| t.into_iter()).collect();
        }
        if v.negrita {
            p = Affine::translate((mas / 2.0, 0.0)) * engordar(&p);
        }
        if v.cursiva {
            p = Affine::skew(INCLINAR, 0.0) * p;
        }
        let ancho = ancho + mas;
        if let Some((letra, espacio)) = v.raya {
            let fin = ancho + if c.is_whitespace() { espacio } else { letra } + SOLAPE;
            let raya = Rect::new(-SOLAPE, RAYA.0, fin.max(0.0), RAYA.1).to_path(0.1);
            // La raya, la primera: así se sabe cuál es. Y girada como la letra, para que no se resten donde se cruzan
            let raya = if p.area() * raya.area() < 0.0 { raya.reverse_subpaths() } else { raya };
            p = raya.into_iter().chain(p).collect();
        }
        letras.push((c, p, ancho));
    }
    let caja = letras.iter().filter(|l| !l.1.is_empty()).map(|l| l.1.bounding_box()).reduce(|a, b| a.union(b))?;
    Some(Completa {
        ttf: montar(nombre, completo, &letras, base.ascendente, base.descendente)?,
        nombre: nombre.into(),
        anchos: (0x20u8..=0xFF).map(|k| letras.iter().find(|l| l.0 == dibujado(k)).map_or(0.0, |l| l.2)).collect(),
        altos: Vec::new(),
        ancho_caja: (caja.x0, caja.x1),
        unidades: UNIDADES,
        escala: 1.0,
        negrita: base.negrita || v.negrita,
        cursiva: base.cursiva || v.cursiva,
        ..*base
    })
}

/// El dibujo con el borde más grueso.
fn engordar(p: &BezPath) -> BezPath {
    let sentido = p.area();
    let mut sal = p.clone();
    for t in trazos(p) {
        let borde = kurbo::stroke(t, &kurbo::Stroke::new(ENGORDAR).with_join(kurbo::Join::Miter), &kurbo::StrokeOpts::default(), 0.5);
        // En el mismo sentido que la letra: si no, en vez de sumarse se restarían
        sal.extend(if borde.area() * sentido < 0.0 { borde.reverse_subpaths() } else { borde });
    }
    sal
}

/// Cada trazo cerrado por separado.
fn trazos(p: &BezPath) -> Vec<BezPath> {
    let mut v: Vec<BezPath> = Vec::new();
    for e in p.elements() {
        if matches!(e, PathEl::MoveTo(_)) || v.is_empty() {
            v.push(BezPath::new());
        }
        if let Some(u) = v.last_mut() {
            u.push(*e);
        }
    }
    v
}

/// Escribe un archivo TrueType con esas letras: carácter, dibujo y ancho, en milésimas.
fn montar(nombre: &str, completo: &str, letras: &[(char, BezPath, f64)], ascendente: f64, descendente: f64) -> Option<Vec<u8>> {
    let k = UNIDADES / 1000.0;
    let entero = |v: f64| (v * k).round().clamp(-32000.0, 32000.0) as i16;
    let (mut puntos, mut contornos) = (0, 0);
    let mut glifos = glyf::GlyfLocaBuilder::new();
    // La primera es la de «no existe»: vacía
    glifos.add_glyph(&glyf::Glyph::Empty).ok()?;
    let mut medidas = vec![hmtx::LongMetric::new(entero(500.0) as u16, 0)];
    let mut mapa = Vec::new();
    let (mut caja, mut ancho_maximo) = (Rect::new(f64::MAX, f64::MAX, f64::MIN, f64::MIN), 0);
    for (i, (c, dibujo, ancho)) in letras.iter().enumerate() {
        let dibujo = cuadratico(&(Affine::scale(k) * dibujo));
        let mut lado = 0;
        if dibujo.is_empty() {
            glifos.add_glyph(&glyf::Glyph::Empty).ok()?;
        } else {
            let g = glyf::SimpleGlyph::from_bezpath(&dibujo).ok()?;
            lado = g.bbox.x_min;
            puntos = puntos.max(g.contours.iter().map(|c| c.len()).sum::<usize>());
            contornos = contornos.max(g.contours.len());
            caja = caja.union(Rect::new(g.bbox.x_min as f64, g.bbox.y_min as f64, g.bbox.x_max as f64, g.bbox.y_max as f64));
            glifos.add_glyph(&g).ok()?;
        }
        let ancho = entero(*ancho).max(0) as u16;
        ancho_maximo = ancho_maximo.max(ancho);
        medidas.push(hmtx::LongMetric::new(ancho, lado));
        mapa.push((*c, GlyphId::new(i as u32 + 1)));
    }
    let cuantas = medidas.len() as u16;
    let (glyf, loca, formato) = glifos.build();
    let head = head::Head {
        font_revision: Fixed::from_f64(1.0),
        units_per_em: UNIDADES as u16,
        x_min: caja.x0 as i16,
        x_max: caja.x1 as i16,
        // Como en las demás: con la caja de la línea, el texto no sube ni baja al editarlo
        y_min: entero(descendente),
        y_max: entero(ascendente),
        lowest_rec_ppem: 6,
        index_to_loc_format: formato as i16,
        ..Default::default()
    };
    let hhea = Hhea {
        ascender: FWord::new(entero(ascendente)),
        descender: FWord::new(entero(descendente)),
        advance_width_max: UfWord::new(ancho_maximo),
        x_max_extent: FWord::new(caja.x1 as i16),
        caret_slope_rise: 1,
        number_of_h_metrics: cuantas,
        ..Default::default()
    };
    let maxp = Maxp {
        num_glyphs: cuantas,
        max_points: Some(puntos as u16),
        max_contours: Some(contornos as u16),
        max_composite_points: Some(0),
        max_composite_contours: Some(0),
        max_zones: Some(1),
        max_twilight_points: Some(0),
        max_storage: Some(0),
        max_function_defs: Some(0),
        max_instruction_defs: Some(0),
        max_stack_elements: Some(0),
        max_size_of_instructions: Some(0),
        max_component_elements: Some(0),
        max_component_depth: Some(0),
    };
    let textos = [(NameId::FAMILY_NAME, nombre), (NameId::SUBFAMILY_NAME, "Regular"), (NameId::FULL_NAME, completo), (NameId::POSTSCRIPT_NAME, nombre)];
    let nombres = name::Name::new(textos.into_iter().map(|(id, t)| name::NameRecord::new(3, 1, 0x409, id, t.to_string().into())).collect());
    let post = Post { version: Version16Dot16::VERSION_3_0, ..Default::default() };
    let mut f = FontBuilder::new();
    f.add_table(&head).ok()?.add_table(&hhea).ok()?.add_table(&maxp).ok()?.add_table(&hmtx::Hmtx::new(medidas, Vec::new())).ok()?;
    f.add_table(&Cmap::from_mappings(mapa).ok()?).ok()?.add_table(&glyf).ok()?.add_table(&loca).ok()?;
    f.add_table(&nombres).ok()?.add_table(&post).ok()?;
    Some(f.build())
}

/// Las curvas de TrueType son de segundo grado.
fn cuadratico(p: &BezPath) -> BezPath {
    let mut sal = BezPath::new();
    let mut aqui = Point::ZERO;
    for e in p.elements() {
        if let PathEl::CurveTo(a, b, c) = *e {
            for (_, _, q) in kurbo::CubicBez::new(aqui, a, b, c).to_quads(0.5) {
                sal.quad_to(q.p1, q.p2);
            }
        } else {
            sal.push(*e);
        }
        aqui = e.end_point().unwrap_or(aqui);
    }
    sal
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cuadro(x: f64, y: f64, lado: f64) -> BezPath {
        Rect::new(x, y, x + lado, y + lado).to_path(0.1)
    }

    #[test]
    fn la_fuente_montada_se_puede_leer() {
        let ttf = montar("Inventada-PE", "Inventada", &[(' ', BezPath::new(), 250.0), ('a', cuadro(50.0, 0.0, 400.0), 500.0)], 900.0, -200.0).unwrap();
        let f = FontRef::new(&ttf).unwrap();
        let g = f.charmap().map('a').unwrap();
        assert_eq!(f.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(g), Some(1000.0));
        assert!(f.charmap().map('b').is_none());
    }

    #[test]
    fn negrita_cursiva_y_raya() {
        // Una «o» cuadrada: el hueco va al revés que el borde
        let mut o = cuadro(50.0, 0.0, 400.0);
        o.extend(cuadro(150.0, 100.0, 200.0).reverse_subpaths());
        let gorda = engordar(&o);
        assert_eq!(gorda.bounding_box(), Rect::new(30.0, -20.0, 470.0, 420.0));
        // El trazo es más grueso por fuera y por dentro, y el hueco sigue siendo un hueco
        for (x, y, dentro) in [(35.0, 200.0, true), (100.0, 200.0, true), (165.0, 200.0, true), (250.0, 200.0, false), (20.0, 200.0, false)] {
            assert_eq!(gorda.winding(Point::new(x, y)) != 0, dentro, "{x}");
        }

        let letras = [(' ', BezPath::new(), 250.0), ('o', o, 500.0)];
        let anchos: Vec<f64> = (0x20..=0xFFu32).map(|c| if c == 0x20 { 250.0 } else if c == 0x6F { 500.0 } else { 0.0 }).collect();
        let base = Completa {
            ttf: montar("Inventada", "Inventada", &letras, 900.0, -200.0).unwrap(),
            nombre: "Inventada".into(),
            anchos,
            altos: vec![],
            escala: 1.0,
            ascendente: 900.0,
            descendente: -200.0,
            ancho_caja: (0.0, 500.0),
            unidades: UNIDADES,
            fija: false,
            serifa: false,
            cursiva: false,
            negrita: false,
            misma: true,
            completada: false,
        };
        let rayada = variar("Inventada-PES", "Inventada", &base, Variante { raya: Some((10.0, 100.0)), ..Variante::default() }).unwrap();
        let d = dibujos(&rayada.ttf, 1.0).unwrap();
        // La raya del espacio llega hasta la letra siguiente
        assert_eq!((d[&' '].bounding_box(), rayada.anchos[0]), (Rect::new(-30.0, -150.0, 380.0, -95.0), 250.0));
        assert_eq!((trazos(&d[&'o']).len(), d[&'o'].bounding_box().x1), (3, 540.0));
        // Y se puede quitar
        let lisa = variar("Inventada", "Inventada", &rayada, Variante { sin_raya: true, ..Variante::default() }).unwrap();
        assert_eq!(dibujos(&lisa.ttf, 1.0).unwrap()[&'o'].bounding_box(), Rect::new(50.0, 0.0, 450.0, 400.0));
        let otra = variar("Inventada-PENC", "Inventada", &base, Variante { negrita: true, cursiva: true, ..Variante::default() }).unwrap();
        assert!(otra.negrita && otra.cursiva && otra.anchos['o' as usize - 0x20] == 520.0);
    }

    #[test]
    fn el_acento_se_pone_sobre_la_letra_propia() {
        let suyas = Contornos::from([('a', cuadro(100.0, 0.0, 600.0))]);
        let muestra = Muestra::from([('a', (800.0, Some(600.0)))]);
        // En la parecida, la letra es más baja y está más a la izquierda
        let mut con = cuadro(0.0, 0.0, 500.0);
        con.extend(cuadro(200.0, 550.0, 100.0));
        let otras = Contornos::from([('a', cuadro(0.0, 0.0, 500.0)), ('á', con)]);
        let (p, ancho) = con_acento('á', &suyas, &muestra, &otras).unwrap();
        assert_eq!((trazos(&p)[1].bounding_box(), ancho), (Rect::new(350.0, 650.0, 450.0, 750.0), 800.0));
        assert!(con_acento('b', &suyas, &muestra, &otras).is_none());
    }
}
