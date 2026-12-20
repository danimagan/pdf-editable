//! Reconoce el texto de una página escaneada, con los modelos de PaddleOCR: uno detecta los renglones y otro los lee.

use image::imageops::{FilterType, crop_imm, resize};
use image::{Rgb, RgbImage};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tract_onnx::prelude::*;

type Listo = Arc<TypedRunnableModel>;

/// Un trozo de texto seguido, en la página ya enderezada.
#[derive(Debug, Clone)]
pub struct Renglon {
    pub texto: String,
    /// Izquierda, arriba, derecha y abajo, en píxeles.
    pub caja: [f64; 4],
    /// Dónde cae cada carácter, a lo ancho.
    pub centros: Vec<f64>,
    /// Lo seguro que está el modelo, de 0 a 1: la media de sus caracteres.
    pub seguridad: f32,
}

pub struct Reconocida {
    /// La página enderezada.
    pub imagen: RgbImage,
    /// Lo que se ha girado, en grados.
    pub grados: f64,
    pub renglones: Vec<Renglon>,
}

/// Los archivos que hacen falta para reconocer texto.
#[derive(Debug, Clone, Default)]
pub struct Modelos {
    /// El modelo que encuentra los renglones y el que los lee.
    pub detectar: Vec<u8>,
    pub leer: Vec<u8>,
    /// La configuración del segundo, con los caracteres que distingue.
    pub alfabeto: Vec<u8>,
}

impl Modelos {
    /// Los de una carpeta. `None` si falta alguno.
    pub fn de_carpeta(carpeta: &std::path::Path) -> Option<Modelos> {
        let leer = |n: &str| std::fs::read(carpeta.join(n)).ok();
        Some(Modelos { detectar: leer("detectar.onnx")?, leer: leer("leer.onnx")?, alfabeto: leer("leer.yml")? })
    }
}

pub struct Reconocedor {
    detectar: InferenceModel,
    leer: InferenceModel,
    /// El carácter de cada salida del modelo. El 0 es «nada».
    alfabeto: Vec<String>,
    /// Los modelos, preparados para cada tamaño de imagen.
    listos: Mutex<HashMap<(bool, usize, usize), Listo>>,
}

/// Lado largo de la imagen en la que se buscan los renglones.
const LADO: f64 = 1536.0;
/// Alto al que se leen los renglones: el del modelo.
const ALTO: u32 = 48;
/// Los anchos se redondean, para no preparar el modelo una vez por renglón.
const PASO: u32 = 160;
const MAS_ANCHO: u32 = 3200;

impl Reconocedor {
    /// `None` si los modelos no sirven.
    pub fn nuevo(m: &Modelos) -> Option<Reconocedor> {
        Reconocedor::abrir(&m.detectar, &m.leer, std::str::from_utf8(&m.alfabeto).ok()?).ok()
    }

    fn abrir(detectar: &[u8], leer: &[u8], alfabeto: &str) -> TractResult<Reconocedor> {
        let abrir = |mut b: &[u8]| tract_onnx::onnx().with_ignore_output_shapes(true).with_ignore_value_info(true).model_for_read(&mut b);
        let letras = alfabeto.lines().skip_while(|l| !l.contains("character_dict:")).skip(1).map_while(|l| l.trim_start().strip_prefix("- "));
        let letras = letras.map(|l| l.strip_prefix('\'').and_then(|l| l.strip_suffix('\'')).map_or(l.to_string(), |l| l.replace("''", "'")));
        let alfabeto = std::iter::once(String::new()).chain(letras).chain([" ".to_string()]).collect();
        Ok(Reconocedor { detectar: abrir(detectar)?, leer: abrir(leer)?, alfabeto, listos: Mutex::default() })
    }

    fn pasar(&self, lee: bool, imagen: Tensor) -> TractResult<TVec<TValue>> {
        let (alto, ancho) = (imagen.shape()[2], imagen.shape()[3]);
        let ya = self.listos.lock().unwrap_or_else(|e| e.into_inner()).get(&(lee, alto, ancho)).cloned();
        let listo = match ya {
            Some(l) => l,
            None => {
                let m = if lee { &self.leer } else { &self.detectar };
                let l = m.clone().with_input_fact(0, f32::fact([1, 3, alto, ancho]).into())?.into_optimized()?.into_runnable()?;
                self.listos.lock().unwrap_or_else(|e| e.into_inner()).insert((lee, alto, ancho), l.clone());
                l
            }
        };
        listo.run(tvec!(imagen.into()))
    }

    /// Endereza la página y lee todo su texto.
    pub fn reconocer(&self, pagina: &RgbImage) -> TractResult<Reconocida> {
        let (mut zonas, grados) = self.renglones(pagina)?;
        let girada = grados.abs() > 0.15;
        let imagen = if girada { girar(pagina, grados) } else { pagina.clone() };
        if girada {
            zonas = self.renglones(&imagen)?.0;
        }
        // Cada hilo lee un renglón de cada tantos
        let hilos = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
        type Parte = TractResult<Vec<(usize, Option<Renglon>)>>;
        let partes: Vec<Parte> = std::thread::scope(|s| {
            let (imagen, zonas) = (&imagen, &zonas);
            let v: Vec<_> = (0..hilos).map(|h| s.spawn(move || zonas.iter().enumerate().skip(h).step_by(hilos).map(|(i, z)| Ok((i, self.leer(imagen, *z)?))).collect())).collect();
            v.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(TractError::msg("hilo")))).collect()
        });
        let mut todos = Vec::new();
        for p in partes {
            todos.extend(p?);
        }
        todos.sort_by_key(|r| r.0);
        Ok(Reconocida { imagen, grados: if girada { grados } else { 0.0 }, renglones: todos.into_iter().filter_map(|r| r.1).collect() })
    }

    /// Dónde hay texto, y cuántos grados está torcido.
    fn renglones(&self, im: &RgbImage) -> TractResult<(Vec<[f64; 4]>, f64)> {
        let (w, h) = (im.width() as f64, im.height() as f64);
        let escala = LADO / w.max(h);
        let (a, b) = (((w * escala / 32.0).round() as u32).max(1) * 32, ((h * escala / 32.0).round() as u32).max(1) * 32);
        let chica = resize(im, a, b, FilterType::Triangle);
        // En orden azul, verde y rojo, pero con la media del rojo, verde y azul: así se entrenó
        let (media, desvio) = ([0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
        let x = tract_ndarray::Array4::from_shape_fn((1, 3, b as usize, a as usize), |(_, c, y, x)| (chica.get_pixel(x as u32, y as u32)[2 - c] as f32 / 255.0 - media[c]) / desvio[c]);
        let sal = self.pasar(false, x.into())?;
        let mapa = sal[0].to_plain_array_view::<f32>()?;
        let (a, b) = (a as usize, b as usize);
        let valor = |x: usize, y: usize| mapa[[0, 0, y, x]];
        let mut visto = vec![false; a * b];
        let (mut zonas, mut angulos) = (Vec::new(), Vec::new());
        for i in 0..a * b {
            if visto[i] || valor(i % a, i / a) <= 0.3 {
                continue;
            }
            let (mut pila, mut puntos, mut suma) = (vec![i], Vec::new(), 0.0);
            visto[i] = true;
            while let Some(k) = pila.pop() {
                let (x, y) = (k % a, k / a);
                puntos.push((x as f64, y as f64));
                suma += valor(x, y);
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                    let (u, v) = (x as i32 + dx, y as i32 + dy);
                    if u >= 0 && v >= 0 && (u as usize) < a && (v as usize) < b {
                        let j = v as usize * a + u as usize;
                        if !visto[j] && valor(u as usize, v as usize) > 0.3 {
                            visto[j] = true;
                            pila.push(j);
                        }
                    }
                }
            }
            let n = puntos.len() as f64;
            if n < 12.0 || suma / (n as f32) < 0.6 {
                continue;
            }
            let caja = puntos.iter().fold([f64::MAX, f64::MAX, 0.0, 0.0], |c: [f64; 4], p| [c[0].min(p.0), c[1].min(p.1), c[2].max(p.0 + 1.0), c[3].max(p.1 + 1.0)]);
            let (ancho, alto) = (caja[2] - caja[0], caja[3] - caja[1]);
            if ancho > 8.0 * alto.min(n / ancho) {
                // La pendiente de la recta que mejor pasa por la mancha, con más peso para las largas
                let (mx, my) = puntos.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
                let (xy, xx) = puntos.iter().fold((0.0, 0.0), |s, p| (s.0 + (p.0 - mx) * (p.1 - my), s.1 + (p.0 - mx).powi(2)));
                angulos.push((((xy / xx) * (h / b as f64) / (w / a as f64)).atan().to_degrees(), ancho));
            }
            // El modelo encoge las zonas: se devuelven a su tamaño
            let crece = n * 1.5 / (2.0 * (ancho + n / ancho));
            let (ex, ey) = (w / a as f64, h / b as f64);
            zonas.push([((caja[0] - crece) * ex).max(0.0), ((caja[1] - crece) * ey).max(0.0), ((caja[2] + crece) * ex).min(w), ((caja[3] + crece) * ey).min(h)]);
        }
        angulos.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mitad = angulos.iter().map(|a| a.1).sum::<f64>() / 2.0;
        let mut van = 0.0;
        let grados = angulos.iter().find(|a| { van += a.1; van >= mitad }).map_or(0.0, |a| a.0);
        Ok((zonas, grados))
    }

    fn leer(&self, im: &RgbImage, caja: [f64; 4]) -> TractResult<Option<Renglon>> {
        let (x, y) = (caja[0].floor() as u32, caja[1].floor() as u32);
        let (w, h) = ((caja[2].ceil() as u32).min(im.width()).saturating_sub(x), (caja[3].ceil() as u32).min(im.height()).saturating_sub(y));
        // Lo más alto que ancho es texto vertical o una raya
        if w < 4 || h < 4 || h > 2 * w {
            return Ok(None);
        }
        let ancho = ((w * ALTO) as f64 / h as f64).round().clamp(8.0, MAS_ANCHO as f64) as u32;
        let trozo = resize(&crop_imm(im, x, y, w, h).to_image(), ancho, ALTO, FilterType::CatmullRom);
        let hueco = ancho.div_ceil(PASO) * PASO;
        let t = tract_ndarray::Array4::from_shape_fn((1, 3, ALTO as usize, hueco as usize), |(_, c, j, i)| if (i as u32) < ancho { trozo.get_pixel(i as u32, j as u32)[2 - c] as f32 / 127.5 - 1.0 } else { 0.0 });
        let sal = self.pasar(true, t.into())?;
        let v = sal[0].to_plain_array_view::<f32>()?;
        let pasos = v.shape()[1];
        let (mut texto, mut centros, mut suma, mut antes) = (String::new(), Vec::new(), 0.0, 0);
        for p in 0..pasos {
            let (mejor, cuanto) = (0..v.shape()[2]).map(|k| (k, v[[0, p, k]])).fold((0, f32::MIN), |m, k| if k.1 > m.1 { k } else { m });
            if mejor != 0 && mejor != antes
                && let Some(l) = self.alfabeto.get(mejor)
            {
                let centro = caja[0] + (p as f64 + 0.5) / pasos as f64 * hueco as f64 * w as f64 / ancho as f64;
                centros.extend(l.chars().map(|_| centro));
                texto.push_str(l);
                suma += cuanto;
            }
            antes = mejor;
        }
        let seguridad = suma / centros.len().max(1) as f32;
        let (texto, centros) = separar(&trozo, &texto, &centros, |c| (c - caja[0]) * ancho as f64 / w as f64, |x| caja[0] + x * w as f64 / ancho as f64);
        // La ele geminada la lee con un guion, que ahí no existe en catalán ni en español
        let texto = texto.replace("l-l", "l·l").replace("L-L", "L·L");
        Ok((!texto.trim().is_empty() && seguridad > 0.5).then_some(Renglon { texto, caja, centros, seguridad }))
    }
}

/// Pone los espacios que el modelo se salta: donde el hueco sin tinta entre dos letras es como el de los espacios que sí ve.
/// `al_trozo` y `a_la_hoja` pasan una posición de la página al recorte del renglón, y al revés.
fn separar(trozo: &RgbImage, texto: &str, centros: &[f64], al_trozo: impl Fn(f64) -> f64, a_la_hoja: impl Fn(f64) -> f64) -> (String, Vec<f64>) {
    let luz = |x: u32, y: u32| trozo.get_pixel(x, y).0.iter().map(|v| *v as i32).sum::<i32>() / 3;
    // Solo el centro del renglón: arriba y abajo asoman los de al lado
    let filas = ALTO / 6..ALTO * 5 / 6;
    let mut todas: Vec<i32> = (0..trozo.width()).flat_map(|x| filas.clone().map(move |y| (x, y))).map(|(x, y)| luz(x, y)).collect();
    todas.sort_unstable();
    let (papel, tinta) = (todas[todas.len() * 3 / 4], todas[todas.len() / 50]);
    let limite = papel - (papel - tinta) * 3 / 10;
    let vacia: Vec<bool> = (0..trozo.width()).map(|x| filas.clone().all(|y| luz(x, y) > limite)).collect();
    // El hueco más ancho entre dos posiciones, y su centro
    let hueco = |a: f64, b: f64| {
        let (mut mejor, mut van) = ((0usize, 0.0), 0usize);
        for (x, &vacia) in vacia.iter().enumerate().take(b.max(0.0) as usize + 1).skip(a.max(0.0) as usize) {
            van = if vacia { van + 1 } else { 0 };
            if van > mejor.0 {
                mejor = (van, x as f64 - van as f64 / 2.0);
            }
        }
        mejor
    };
    let letras: Vec<(char, f64)> = texto.chars().zip(centros.iter().copied()).collect();
    let mut vistos: Vec<usize> = letras.windows(3).filter(|t| t[1].0 == ' ').map(|t| hueco(al_trozo(t[0].1), al_trozo(t[2].1)).0).collect();
    vistos.sort_unstable();
    let minimo = vistos.get(vistos.len() / 2).filter(|_| vistos.len() > 2).map_or(0.2 * ALTO as f64, |v| *v as f64 * 0.7).max(0.12 * ALTO as f64);
    let (mut sale, mut donde) = (String::new(), Vec::new());
    for (i, &(c, x)) in letras.iter().enumerate() {
        if let Some(&(antes, x0)) = i.checked_sub(1).and_then(|k| letras.get(k))
            && antes != ' ' && c != ' '
        {
            let (ancho, centro) = hueco(al_trozo(x0), al_trozo(x));
            // Los puntos, los unos y las íes dejan más hueco que las demás letras
            let estrechas = [antes, c].iter().filter(|c| "1.,:;·'’|!-*".contains(**c)).count() as f64;
            if ancho as f64 > minimo * (1.0 + 0.15 * estrechas) {
                sale.push(' ');
                donde.push(a_la_hoja(centro));
            }
        }
        sale.push(c);
        donde.push(x);
    }
    (sale, donde)
}

/// Gira la imagen alrededor de su centro para deshacer esa inclinación. Las esquinas que faltan se toman del borde.
pub(crate) fn girar(im: &RgbImage, grados: f64) -> RgbImage {
    let (sen, cos) = grados.to_radians().sin_cos();
    let (w, h) = im.dimensions();
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let punto = |x: i64, y: i64| im.get_pixel(x.clamp(0, w as i64 - 1) as u32, y.clamp(0, h as i64 - 1) as u32).0;
    RgbImage::from_fn(w, h, |x, y| {
        let (dx, dy) = (x as f64 - cx, y as f64 - cy);
        let (ox, oy) = (cx + dx * cos - dy * sen, cy + dx * sen + dy * cos);
        let (x0, y0) = (ox.floor(), oy.floor());
        let (fx, fy) = (ox - x0, oy - y0);
        let (a, b, c, d) = (punto(x0 as i64, y0 as i64), punto(x0 as i64 + 1, y0 as i64), punto(x0 as i64, y0 as i64 + 1), punto(x0 as i64 + 1, y0 as i64 + 1));
        Rgb(std::array::from_fn(|k| ((a[k] as f64 * (1.0 - fx) + b[k] as f64 * fx) * (1.0 - fy) + (c[k] as f64 * (1.0 - fx) + d[k] as f64 * fx) * fy).round() as u8))
    })
}
