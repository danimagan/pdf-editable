//! Qué letra se parece más a la de cada renglón escaneado: se escribe el mismo texto con cada fuente y se compara el
//! dibujo con la tinta del papel.

use crate::completar::{Contornos, dibujos};
use crate::tipografia::{Catalogo, Completa, codigo};
use kurbo::{Affine, BezPath, PathEl, Point, Shape};

/// Las familias que se prueban, las más corrientes primero. Las que se dibujan casi igual van juntas: solo se usa la
/// primera que haya.
const FAMILIAS: &[&[&str]] = &[
    &["arial", "liberationsans", "arimo"], &["timesnewroman", "liberationserif", "tinos"], &["calibri", "carlito"], &["couriernew", "liberationmono", "cousine"],
    &["verdana", "dejavusans"], &["tahoma"], &["georgia"], &["cambria", "caladea"], &["garamond"], &["arialnarrow", "liberationsansnarrow"], &["trebuchetms"],
    &["segoeui"], &["centurygothic"], &["palatinolinotype", "bookantiqua"], &["centuryschoolbook"], &["bookmanoldstyle"], &["constantia"], &["candara"],
    &["corbel"], &["franklingothicbook"], &["gillsans"], &["consolas"], &["lucidaconsole"], &["comicsansms"], &["aptos"], &["opensans", "notosans"],
    &["roboto"], &["lato"], &["montserrat"],
];

/// Una fuente con la que se prueba.
pub struct Cara {
    pub fuente: Completa,
    familia: usize,
    letras: Contornos,
    /// Izquierda, abajo, derecha y arriba del dibujo de cada código, de 32 a 255, en milésimas.
    cajas: Vec<Option<[f64; 4]>>,
}

impl Cara {
    fn abrir(catalogo: &Catalogo, familia: usize, clave: &str) -> Option<Cara> {
        let fuente = catalogo.elegida(clave)?;
        let letras = dibujos(&fuente.ttf, 1.0)?;
        let caja = |c: u8| {
            let b = letras.get(&crate::tipografia::winansi(c)?)?.bounding_box();
            (b.area() > 0.0).then_some([b.x0, b.y0, b.x1, b.y1])
        };
        let cajas = (0x20..=0xFF).map(caja).collect();
        Some(Cara { fuente, familia, letras, cajas })
    }

    /// Ancho, parte que baja y parte que sube de ese texto, en milésimas.
    pub fn medir(&self, t: &str) -> (f64, f64, f64) {
        codigos(t).fold((0.0, 0.0, 0.0), |(a, b, s), i| {
            let [_, y0, _, y1] = self.cajas[i].unwrap_or_default();
            (a + self.fuente.anchos[i], f64::min(b, y0), f64::max(s, y1))
        })
    }

    /// El hueco que dejan la primera letra delante y la última detrás, en milésimas.
    pub fn huecos(&self, t: &str) -> (f64, f64) {
        let delante = codigos(t).next().and_then(|i| self.cajas[i]).map_or(0.0, |c| c[0]);
        let detras = codigos(t).last().and_then(|i| Some(self.fuente.anchos[i] - self.cajas[i]?[2])).unwrap_or(0.0);
        (delante, detras)
    }

    /// Dibuja una palabra. `escala`, a lo ancho y a lo alto, en píxeles por milésima.
    fn escribir(&self, lienzo: &mut Lienzo, palabra: &str, mut x: f64, base: f64, escala: (f64, f64)) {
        for l in palabra.chars() {
            let Some(i) = codigo(l).map(|k| k as usize - 0x20) else { continue };
            if let Some(d) = self.letras.get(&l) {
                lienzo.poner(d, Affine::new([escala.0, 0.0, 0.0, -escala.1, x, base]));
            }
            x += self.fuente.anchos[i] * escala.0;
        }
    }
}

fn codigos(t: &str) -> impl Iterator<Item = usize> {
    t.chars().filter_map(codigo).map(|c| c as usize - 0x20)
}

/// La tinta de un renglón, lista para comparar.
pub struct Trazo {
    /// Cuánta tinta hay en cada píxel.
    pub tinta: Vec<u8>,
    pub ancho: usize,
    pub alto: usize,
    /// Cada palabra y dónde empieza y acaba su tinta.
    pub palabras: Vec<(String, f64, f64)>,
    /// Dónde empieza y acaba la tinta en vertical.
    pub arriba: f64,
    pub abajo: f64,
}

impl Trazo {
    fn decimal(&self) -> Vec<f32> {
        self.tinta.iter().map(|v| *v as f32 / 255.0).collect()
    }
}

/// Todas las fuentes del equipo con las que se prueba.
pub fn caras(catalogo: &Catalogo) -> Vec<Cara> {
    let claves: Vec<(usize, &str)> = FAMILIAS
        .iter()
        .enumerate()
        .filter_map(|(i, v)| Some((i, *v.iter().find(|f| catalogo.cara(f, false, false).is_some())?)))
        .flat_map(|(i, f)| [(false, false), (true, false), (false, true), (true, true)].into_iter().filter_map(move |(n, c)| Some((i, catalogo.cara(f, n, c)?))))
        .collect();
    repartir(&claves, |(i, c)| Cara::abrir(catalogo, *i, c)).into_iter().flatten().collect()
}

/// Lo mismo con cada elemento, entre varios hilos y en el mismo orden.
fn repartir<T: Sync, R: Send>(v: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let hilos = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let mut todos: Vec<(usize, R)> = std::thread::scope(|s| {
        let f = &f;
        let h: Vec<_> = (0..hilos).map(|h| s.spawn(move || v.iter().enumerate().skip(h).step_by(hilos).map(|(i, e)| (i, f(e))).collect::<Vec<_>>())).collect();
        h.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    todos.sort_by_key(|r| r.0);
    todos.into_iter().map(|r| r.1).collect()
}

/// Pasadas de difuminado con las que se prueba.
const BORROSO: [usize; 4] = [1, 2, 4, 7];

/// Cuánto se parece cada trazo de una página a cada cara. Un escaneado borroso engorda las letras, y las normales parecen
/// negritas: se compara con lo borrosa que esté esa página.
///
/// Devuelve también esas pasadas de difuminado.
pub fn notas(caras: &[Cara], trazos: &[&Trazo]) -> (Vec<Vec<f64>>, usize) {
    let todas = repartir(trazos, |t| {
        let tinta = t.decimal();
        caras.iter().map(|c| parecido(c, t, &tinta)).collect::<Vec<_>>()
    });
    let total = |b: usize| todas.iter().zip(trazos).map(|(v, t)| v.iter().map(|n| n[b]).fold(0.0, f64::max) * t.palabras.iter().map(|p| p.0.len()).sum::<usize>() as f64).sum::<f64>();
    let b = (0..BORROSO.len()).max_by(|a, b| total(*a).total_cmp(&total(*b))).unwrap_or(0);
    (todas.into_iter().map(|v| v.into_iter().map(|n| n[b]).collect()).collect(), BORROSO[b])
}

/// Por debajo de este parecido con cualquier letra, no es texto impreso: es un dibujo, una firma o algo escrito a mano.
pub const NO_ES_TEXTO: f64 = 0.48;
/// Lo que tiene que mejorar una familia más, en letras por parecido, para usarla en un documento.
const OTRA_FAMILIA: f64 = 1.5;
/// Lo mismo, para que un renglón no use la familia principal del documento.
const OTRA_LETRA: f64 = 0.3;
/// Y para que sea negrita o cursiva.
const OTRO_ESTILO: f64 = 0.25;

/// La cara de cada renglón, del que se dan sus notas y cuántas letras tiene. Un documento usa pocas familias: otra más
/// solo entra si se nota.
pub fn elegir(caras: &[Cara], renglones: &[(&[f64], usize)]) -> Vec<usize> {
    // Los que no se parecen mucho a ninguna, como los que mezclan negrita y normal, dicen poco
    let pesos: Vec<f64> = renglones.iter().map(|(n, largo)| (*largo).min(40) as f64 * ((n.iter().copied().fold(0.0, f64::max) - 0.7) / 0.2).clamp(0.1, 1.0)).collect();
    // Lo mejor de cada familia en cada renglón, y con qué cara
    let mejor = |l: usize, fam: usize| {
        let suyas = caras.iter().enumerate().filter(|(_, c)| c.familia == fam);
        suyas.map(|(i, c)| (i, pesos[l] * renglones[l].0[i] - if c.fuente.negrita || c.fuente.cursiva { OTRO_ESTILO } else { 0.0 })).max_by(|a, b| a.1.total_cmp(&b.1))
    };
    let mut usadas: Vec<(usize, f64)> = vec![(0, -1e3); renglones.len()];
    let mut principal = None;
    loop {
        let pena = if principal.is_some() { OTRA_LETRA } else { 0.0 };
        let gana = |fam: usize| (0..renglones.len()).filter_map(|l| Some((mejor(l, fam)?.1 - pena - usadas[l].1).max(0.0))).sum::<f64>();
        let Some((fam, cuanto)) = (0..FAMILIAS.len()).map(|f| (f, gana(f))).max_by(|a, b| a.1.total_cmp(&b.1)) else { break };
        if cuanto < OTRA_FAMILIA {
            break;
        }
        for (l, u) in usadas.iter_mut().enumerate() {
            if let Some((c, v)) = mejor(l, fam).filter(|m| m.1 - pena > u.1) {
                *u = (c, v - pena);
            }
        }
        principal = principal.or(Some(fam));
    }
    usadas.into_iter().map(|u| u.0).collect()
}

/// Los renglones con casi el mismo tamaño de letra tienen el mismo: el más corriente de ellos. De cada uno se dan su
/// tamaño y cuántas letras tiene.
pub fn igualar(medidos: &[(f64, usize)]) -> Vec<f64> {
    const CERCA: f64 = 0.045;
    let mut v: Vec<f64> = medidos.iter().map(|m| m.0).collect();
    let mut quedan: Vec<usize> = (0..medidos.len()).collect();
    let cerca = |a: f64, b: f64| (a / b - 1.0).abs() < CERCA;
    while !quedan.is_empty() {
        // El tamaño con más letras alrededor
        let peso = |i: usize| quedan.iter().filter(|&&j| cerca(medidos[j].0, medidos[i].0)).map(|&j| medidos[j].1).sum::<usize>();
        let Some(centro) = quedan.iter().copied().max_by_key(|&i| peso(i)).map(|i| medidos[i].0) else { break };
        let mut grupo: Vec<usize> = quedan.iter().copied().filter(|&i| cerca(medidos[i].0, centro)).collect();
        quedan.retain(|i| !grupo.contains(i));
        if grupo.is_empty() {
            break;
        }
        grupo.sort_by(|a, b| medidos[*a].0.total_cmp(&medidos[*b].0));
        let mitad = grupo.iter().map(|&i| medidos[i].1).sum::<usize>() / 2;
        let mut van = 0;
        let medio = grupo.iter().find(|&&i| { van += medidos[i].1; van > mitad }).map_or(centro, |&i| medidos[i].0);
        // Los tamaños suelen ir de medio en medio punto
        let redondo = (medio * 2.0).round() / 2.0;
        let queda = if (redondo / medio - 1.0).abs() < 0.015 { redondo } else { (medio * 10.0).round() / 10.0 };
        grupo.iter().for_each(|&i| v[i] = queda);
    }
    v
}

/// El tamaño de letra con el que ese texto ocupa lo mismo a lo ancho, y el que sale del alto, en píxeles.
pub fn cuerpos(c: &Cara, t: &Trazo) -> (f64, f64) {
    let (mut tinta, mut natural) = (0.0, 0.0);
    for (p, a, b) in &t.palabras {
        let (delante, detras) = c.huecos(p);
        (tinta, natural) = (tinta + b - a, natural + c.medir(p).0 - delante - detras);
    }
    let todo: String = t.palabras.iter().map(|p| p.0.as_str()).collect();
    let (_, baja, sube) = c.medir(&todo);
    (tinta * 1000.0 / natural.max(1.0), (t.abajo - t.arriba) * 1000.0 / (sube - baja).max(1.0))
}

/// De 0 a 1, cuánto se parece la tinta a ese texto escrito con esa cara, según lo borroso que esté.
fn parecido(c: &Cara, t: &Trazo, tinta: &[f32]) -> [f64; BORROSO.len()] {
    let (segun_ancho, segun_alto) = cuerpos(c, t);
    if !(0.6..1.7).contains(&(segun_ancho / segun_alto)) {
        return [0.0; BORROSO.len()];
    }
    let s = segun_ancho / 1000.0;
    let base = base(c, t, s);
    let mut lienzo = Lienzo::new(t.ancho, t.alto);
    for (p, a, _) in &t.palabras {
        c.escribir(&mut lienzo, p, a - c.huecos(p).0 * s, base, (s, s));
    }
    let (mut dibujo, mut van) = (lienzo.cerrar(), 0);
    BORROSO.map(|pasadas| {
        while van < pasadas {
            dibujo = difuminar(&dibujo, t.ancho, t.alto);
            van += 1;
        }
        (-2..=2).map(|d| correlacion(tinta, &dibujo, t.ancho, 0..t.ancho, d)).fold(0.0, f64::max)
    })
}

/// La misma letra en el otro peso: la negrita de una normal y al revés.
pub fn otro_peso(caras: &[Cara], c: usize) -> Option<usize> {
    let (f, yo) = (caras[c].familia, &caras[c].fuente);
    caras.iter().position(|o| o.familia == f && o.fuente.cursiva == yo.cursiva && o.fuente.negrita != yo.negrita)
}

/// La mayoría de las letras del renglón van en negrita. Se mira palabra por palabra, con el tamaño que ya se sabe (en
/// píxeles), porque muchos renglones mezclan las dos.
pub fn en_negrita(normal: &Cara, negrita: &Cara, t: &Trazo, cuerpo: f64, pasadas: usize) -> bool {
    let tinta = t.decimal();
    let dibujos = [normal, negrita].map(|c| {
        let (s, mut lienzo) = (cuerpo / 1000.0, Lienzo::new(t.ancho, t.alto));
        let base = base(c, t, s);
        for (p, a, b) in &t.palabras {
            // Cada palabra, estirada a lo que ocupa: solo se compara el grueso de los trazos
            let (delante, detras) = c.huecos(p);
            let sx = (b - a) / (c.medir(p).0 - delante - detras).max(1.0);
            c.escribir(&mut lienzo, p, a - delante * sx, base, (sx, s));
        }
        (0..pasadas).fold(lienzo.cerrar(), |d, _| difuminar(&d, t.ancho, t.alto))
    });
    let votos = t.palabras.iter().map(|(p, a, b)| {
        let columnas = a.max(0.0) as usize..(b.ceil() as usize).min(t.ancho);
        let [n, g] = dibujos.each_ref().map(|d| (-2..=2).map(|f| correlacion(&tinta, d, t.ancho, columnas.clone(), f)).fold(0.0, f64::max));
        (g - n - 0.012) * p.chars().count() as f64
    });
    // El largo de las palabras con cada peso; lo que apenas se distingue cuenta poco
    votos.map(|v| v.clamp(-0.3, 0.3)).sum::<f64>() > 0.0
}

/// La altura de la línea de escritura: entre lo que sale de lo que más baja y de lo que más sube.
fn base(c: &Cara, t: &Trazo, s: f64) -> f64 {
    let todo: String = t.palabras.iter().map(|p| p.0.as_str()).collect();
    let (_, baja, sube) = c.medir(&todo);
    (t.abajo + baja * s + t.arriba + sube * s) / 2.0
}

/// Lo que coinciden dos dibujos en esas columnas, con el segundo movido `d` filas.
fn correlacion(a: &[f32], b: &[f32], w: usize, columnas: std::ops::Range<usize>, d: i64) -> f64 {
    let (h, mut ab, mut aa, mut bb) = (a.len() / w.max(1), 0.0f64, 0.0f64, 0.0f64);
    for y in 0..h {
        let Some(v) = usize::try_from(y as i64 + d).ok().filter(|v| *v < h) else { continue };
        let (fa, fb) = (&a[y * w..][columnas.clone()], &b[v * w..][columnas.clone()]);
        let f = fa.iter().zip(fb).fold([0.0f32; 3], |s, (p, q)| [s[0] + p * q, s[1] + p * p, s[2] + q * q]);
        (ab, aa, bb) = (ab + f[0] as f64, aa + f[1] as f64, bb + f[2] as f64);
    }
    ab / (aa * bb).sqrt().max(1e-9)
}

/// Como el borde blando de un escaneo: cada píxel, con un poco de los de alrededor.
fn difuminar(im: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut filas = im.to_vec();
    for (f, o) in filas.chunks_mut(w).zip(im.chunks(w)) {
        for x in 1..w.saturating_sub(1) {
            f[x] = (o[x - 1] + 2.0 * o[x] + o[x + 1]) / 4.0;
        }
    }
    let mut v = filas.clone();
    for y in 1..h.saturating_sub(1) {
        for x in 0..w {
            v[y * w + x] = (filas[(y - 1) * w + x] + 2.0 * filas[y * w + x] + filas[(y + 1) * w + x]) / 4.0;
        }
    }
    v
}

/// Rellena contornos: cada raya apunta, en los píxeles por los que pasa, cuánto tapa, y al final se suma por filas.
struct Lienzo {
    suma: Vec<f32>,
    w: usize,
    h: usize,
}

impl Lienzo {
    fn new(w: usize, h: usize) -> Lienzo {
        Lienzo { suma: vec![0.0; (w + 2) * h], w, h }
    }

    fn poner(&mut self, p: &BezPath, a: Affine) {
        let (mut ini, mut van) = (Point::ZERO, Point::ZERO);
        let mut rayas = Vec::new();
        kurbo::flatten((a * p).iter(), 0.04, |e| match e {
            PathEl::MoveTo(q) => (ini, van) = (q, q),
            PathEl::LineTo(q) => {
                rayas.push((van, q));
                van = q;
            }
            PathEl::ClosePath => {
                rayas.push((van, ini));
                van = ini;
            }
            _ => {}
        });
        rayas.into_iter().for_each(|(a, b)| self.raya(a, b));
    }

    fn raya(&mut self, a: Point, b: Point) {
        if a.y == b.y || !(a.x + a.y + b.x + b.y).is_finite() {
            return;
        }
        let (signo, a, b) = if a.y < b.y { (1.0, a, b) } else { (-1.0, b, a) };
        let pendiente = (b.x - a.x) / (b.y - a.y);
        for y in a.y.max(0.0) as usize..(b.y.max(0.0).ceil() as usize).min(self.h) {
            let (y0, y1) = (a.y.max(y as f64), b.y.min(y as f64 + 1.0));
            if y1 <= y0 {
                continue;
            }
            let en = |y: f64| (a.x + (y - a.y) * pendiente).clamp(0.0, self.w as f64);
            let (x0, x1) = (en(y0).min(en(y1)), en(y0).max(en(y1)));
            let alto = (y1 - y0) * signo;
            // Cuánto de esa altura queda ya tapado en cada columna
            let tapado = |x: f64| if x1 - x0 < 1e-9 { (x - x0).clamp(0.0, 1.0) } else { let m = |v: f64| { let d = (v - x0).clamp(0.0, x1 - x0); d * d / (2.0 * (x1 - x0)) + (v - x1).max(0.0) }; m(x) - m(x - 1.0) };
            let fila = y * (self.w + 2);
            let mut antes = 0.0;
            for x in x0 as usize..=(x1 as usize + 1).min(self.w + 1) {
                let t = tapado(x as f64 + 1.0);
                self.suma[fila + x] += ((t - antes) * alto) as f32;
                antes = t;
            }
        }
    }

    fn cerrar(self) -> Vec<f32> {
        let mut v = Vec::with_capacity(self.w * self.h);
        for f in self.suma.chunks(self.w + 2) {
            let mut van = 0.0f32;
            v.extend(f[..self.w].iter().map(|s| { van += s; van.abs().min(1.0) }));
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cuántas veces acierta la letra, con páginas inventadas. Para ajustarlo, no para la CI:
    /// `FUENTES=... PDF_EDITABLE_PDFIUM=... cargo test --release -p nucleo --lib acierta_la_letra -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn acierta_la_letra() {
        use lopdf::{Document, Object, Stream, dictionary};
        let pdfium = crate::cargar_pdfium(None).unwrap();
        let carpetas: Vec<_> = std::env::var("FUENTES").unwrap().split(':').map(Into::into).collect();
        let catalogo = Catalogo::leer(&carpetas);
        let lector = crate::Reconocedor::nuevo(&crate::Modelos::de_carpeta("../../recursos/linux-x64/ocr".as_ref()).unwrap()).unwrap();
        let t = std::time::Instant::now();
        let caras = caras(&catalogo);
        println!("{} caras en {} ms", caras.len(), t.elapsed().as_millis());
        let frases = ["El presente contrato se firma por las partes", "Importe total de la factura", "Fecha", "Nombre y apellidos del trabajador: persona inventada", "Condiciones generales", "La empresa entregará la documentación en el plazo de quince días hábiles", "Total a pagar", "Dirección", "En caso de desacuerdo, se aplicará lo dicho en la cláusula anterior", "Observaciones", "Resolució de la sol·licitud presentada", "Código postal 00000"];
        let mut azar = 7u64;
        let mut dado = |n: usize| { azar ^= azar << 13; azar ^= azar >> 7; azar ^= azar << 17; (azar >> 20) as usize % n };
        let (mut bien, mut familia, mut estilo, mut todos) = ([0usize; 3], [0usize; 3], [0usize; 3], [0usize; 3]);
        let mut fallos = std::collections::BTreeMap::new();
        let familias: std::collections::BTreeSet<usize> = caras.iter().map(|c| c.familia).collect();
        let familias: Vec<usize> = familias.into_iter().collect();
        for hoja in 0..familias.len() {
            // Un documento corriente: una familia para el texto y otra para los títulos
            let (texto, titulos) = (familias[hoja % familias.len()], familias[dado(familias.len())]);
            let mut debe = Vec::new();
            let mut doc = Document::new();
            let (mut fuentes, mut ordenes) = (lopdf::Dictionary::new(), String::new());
            for i in 0..26 {
                let (fam, est) = match dado(10) { 0..=5 => (texto, 0), 6 => (texto, 1), 7 => (texto, 2), _ => (titulos, 1) };
                let suyas: Vec<usize> = (0..caras.len()).filter(|c| caras[*c].familia == fam).collect();
                let cara = suyas.iter().copied().find(|c| (caras[*c].fuente.negrita, caras[*c].fuente.cursiva) == (est == 1, est == 2)).unwrap_or(suyas[0]);
                let cuerpo = if fam == texto { 11.0 } else { 14.0 };
                let t = frases[if est == 0 { dado(frases.len()) } else { i % frases.len() }];
                let nombre = format!("F{cara}");
                if !fuentes.has(nombre.as_bytes()) {
                    let id = crate::escribir::incrustar(&mut doc, caras[cara].fuente.clone());
                    fuentes.set(nombre.clone(), id);
                }
                let hex: String = t.chars().filter_map(codigo).map(|c| format!("{c:02X}")).collect();
                ordenes += &format!("BT /{nombre} {cuerpo} Tf {} {} Td <{hex}> Tj ET\n", 60.0 + dado(100) as f64 / 10.0, 790.0 - i as f64 * 28.3);
                debe.push((790.0 - i as f64 * 28.3, cara, cuerpo));
            }
            let contenido = doc.add_object(Stream::new(dictionary! {}, ordenes.into_bytes()));
            let paginas = doc.new_object_id();
            let p = doc.add_object(dictionary! { "Type" => "Page", "Parent" => paginas, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => contenido, "Resources" => dictionary! { "Font" => fuentes } });
            doc.objects.insert(paginas, dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![Object::from(p)] }.into());
            let raiz = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => paginas });
            doc.trailer.set("Root", raiz);
            let mut pdf = Vec::new();
            doc.save_to(&mut pdf).unwrap();
            let abierto = pdfium.load_pdf_from_byte_vec(pdf, None).unwrap();
            for malo in 0..3 {
                let im = crate::escaneado::estropear(&abierto.pages().get(0).unwrap(), malo);
                let papel = crate::escaneado::leer_imagen(&im, (595.0, 842.0), &lector, &caras).unwrap();
                for (y, cara, cuerpo) in crate::escaneado::elegidas(&caras, &papel) {
                    let Some(d) = debe.iter().find(|d| (d.0 - y).abs() < 7.0) else { continue };
                    let (a, b) = (&caras[d.1], &caras[cara]);
                    todos[malo] += 1;
                    let (f, e) = (a.familia == b.familia, (a.fuente.negrita, a.fuente.cursiva) == (b.fuente.negrita, b.fuente.cursiva));
                    familia[malo] += f as usize;
                    estilo[malo] += e as usize;
                    bien[malo] += (f && e && (cuerpo / d.2 - 1.0f64).abs() < 0.03) as usize;
                    if !(f && e) {
                        *fallos.entry(format!("{malo}: {} -> {}", a.fuente.nombre, b.fuente.nombre)).or_insert(0usize) += 1;
                    }
                }
            }
        }
        let parte = |v: [usize; 3]| [0, 1, 2].map(|i| (v[i] as f64 / todos[i] as f64 * 1000.0).round() / 10.0);
        println!("renglones {todos:?}; familia {:?} %; estilo {:?} %; todo, con su tamaño {:?} %; en {} s", parte(familia), parte(estilo), parte(bien), t.elapsed().as_secs());
        let mut f: Vec<_> = fallos.into_iter().collect();
        f.sort_by_key(|f| std::cmp::Reverse(f.1));
        f.iter().take(40).for_each(|f| println!("{:4} {}", f.1, f.0));
    }

    #[test]
    fn rellena_un_cuadrado() {
        let mut l = Lienzo::new(5, 4);
        l.poner(&kurbo::Rect::new(1.5, 1.0, 3.25, 2.5).to_path(0.1), Affine::IDENTITY);
        let v = l.cerrar();
        assert_eq!(&v[5..10], &[0.0, 0.5, 1.0, 0.25, 0.0]);
        assert_eq!(&v[10..15], &[0.0, 0.25, 0.5, 0.125, 0.0]);
        assert!((v.iter().sum::<f32>() - 1.75 * 1.5).abs() < 1e-5);
        let mut l = Lienzo::new(8, 8);
        l.poner(&kurbo::Circle::new((4.0, 4.0), 3.0).to_path(0.01), Affine::IDENTITY);
        assert!((l.cerrar().iter().sum::<f32>() - 28.27).abs() < 1.0);
    }
}
