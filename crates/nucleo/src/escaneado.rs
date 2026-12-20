//! Convierte las páginas escaneadas: borra las letras del papel y pone encima un campo por renglón.

use crate::aspecto::JUSTIFICADO;
use crate::contenido::Matriz;
use crate::convertir::medidas;
use crate::escribir::{HUECO, Incrustadas, MARGEN, justificada, n, real, utf16};
use crate::limpiar::FIRMA;
use crate::lineas::{Linea, como_se_escribe, limitar};
use crate::ocr::{Reconocedor, Renglon};
use crate::parecido::{self, Cara, Trazo, cuerpos};
use crate::{Error, codigos};
use image::{Rgb, RgbImage};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use pdfium_render::prelude::*;
use std::collections::HashSet;

/// Puntos por pulgada a los que se lee y se guarda la página.
const PPP: f64 = 200.0;
/// Píxeles de la hoja, como mínimo y como máximo: un A3 cabe entero. Hay escáneres que guardan hojas de varios metros.
const PIXELES: [f64; 2] = [1.0e6, 8.5e6];
const LADO_MAXIMO: f64 = 10_000.0;

/// Lo que se sabe de la tinta de un renglón.
struct Tinta {
    /// Los píxeles que son letra, por filas, dentro de `zona`.
    letra: Vec<bool>,
    /// Cuánta tinta hay en cada píxel de `zona`.
    cuanta: Vec<u8>,
    /// Izquierda, arriba, ancho y alto, en píxeles.
    zona: [u32; 4],
    /// Lo que ocupa de verdad la tinta: izquierda, arriba, derecha y abajo.
    justa: [f64; 4],
    papel: Rgb<u8>,
    color: Rgb<u8>,
}

/// Una página ya leída.
pub struct Papel {
    /// La página sin letras, en JPEG.
    fondo: Foto,
    /// Puntos que mide cada píxel.
    punto: f64,
    ancho: f64,
    alto: f64,
    /// Pasadas de difuminado que la imitan.
    borroso: usize,
    renglones: Vec<Escrito>,
}

struct Escrito {
    texto: String,
    zona: [u32; 4],
    justa: [f64; 4],
    color: Rgb<u8>,
    /// El renglón tal como está en el papel.
    foto: Foto,
    trazo: Trazo,
    /// Cuánto se parece a cada cara.
    notas: Vec<f64>,
}

struct Foto {
    jpeg: Vec<u8>,
    ancho: u32,
    alto: u32,
}

/// Lee una página: qué dice, dónde, y cuánto se parece cada renglón a cada letra. `None` si no tiene texto impreso.
pub fn leer(pagina: &PdfPage, lector: &Reconocedor, caras: &[Cara]) -> Result<Option<Papel>, Error> {
    // Las notas y los campos que ya tenga siguen en su sitio: aquí, solo la hoja
    let (ancho, alto) = (pagina.width().value as f64, pagina.height().value as f64);
    if !(ancho >= 1.0 && alto >= 1.0) {
        return Ok(None);
    }
    let [minimo, maximo] = PIXELES.map(|p| (p / (ancho * alto)).sqrt());
    let escala = (PPP / 72.0).clamp(minimo, maximo).min(LADO_MAXIMO / ancho.max(alto));
    let conf = PdfRenderConfig::new().scale_page_by_factor(escala as f32).render_form_data(false).render_annotations(false);
    let im = pagina.render_with_config(&conf).ok().and_then(|b| b.as_image().ok()).ok_or(Error::PdfDanado)?.to_rgb8();
    let papel = leer_imagen(&im, (ancho, alto), lector, caras)?;
    Ok((!papel.renglones.is_empty()).then_some(papel))
}

/// Lo mismo, con la página ya dibujada. Se dan sus medidas en puntos.
pub fn leer_imagen(im: &RgbImage, (ancho, alto): (f64, f64), lector: &Reconocedor, caras: &[Cara]) -> Result<Papel, Error> {
    let leida = lector.reconocer(im).map_err(|_| Error::PdfDanado)?;
    let (papel, mut limpia) = (&leida.imagen, leida.imagen.clone());
    let mut leidos = Vec::new();
    for r in &leida.renglones {
        let Some(t) = tinta(papel, r) else { continue };
        let trazo = trazo(r, &t);
        if trazo.palabras.is_empty() {
            continue;
        }
        leidos.push((r, t, trazo));
    }
    let (notas, borroso) = parecido::notas(caras, &leidos.iter().map(|r| &r.2).collect::<Vec<_>>());
    let mut renglones = Vec::new();
    for ((r, t, trazo), notas) in leidos.into_iter().zip(notas) {
        // Un dibujo, una firma o algo a mano se queda en la página
        if notas.iter().all(|n| *n < parecido::NO_ES_TEXTO) {
            continue;
        }
        borrar(&mut limpia, &t);
        let [x, y, w, h] = t.zona;
        let foto = Foto::hacer(&image::imageops::crop_imm(papel, x, y, w, h).to_image());
        renglones.push(Escrito { texto: como_se_escribe(&r.texto), zona: t.zona, justa: t.justa, color: t.color, foto, trazo, notas });
    }
    Ok(Papel { fondo: Foto::hacer(&limpia), punto: ancho / limpia.width() as f64, ancho, alto, borroso, renglones })
}

/// La cara de cada renglón y su tamaño en puntos, por páginas. Se deciden mirando todo el documento.
pub fn letras(caras: &[Cara], papeles: &[Papel]) -> Vec<Vec<(usize, f64)>> {
    let todos: Vec<(&Escrito, &Papel)> = papeles.iter().flat_map(|p| p.renglones.iter().map(move |r| (r, p))).collect();
    let mut elegidas = parecido::elegir(caras, &todos.iter().map(|(r, _)| (r.notas.as_slice(), r.texto.chars().count())).collect::<Vec<_>>());
    let iguales = |elegidas: &[usize]| {
        let cuerpo = |((r, p), c): (&(&Escrito, &Papel), &usize)| {
            let (segun_ancho, segun_alto) = cuerpos(&caras[*c], &r.trazo);
            // El ancho es más exacto, salvo que las letras estén separadas a propósito. Si son más estrechas, con el alto no
            // cabrían en su sitio; y el alto también engaña si algo toca las letras, como un subrayado o un trazo a mano
            let v = if segun_ancho < segun_alto * 1.1 { segun_ancho } else { segun_alto };
            (v * p.punto, r.texto.chars().count())
        };
        parecido::igualar(&todos.iter().zip(elegidas).map(cuerpo).collect::<Vec<_>>())
    };
    let tamanos = iguales(&elegidas);
    for (((r, p), c), cuerpo) in todos.iter().zip(&mut elegidas).zip(tamanos) {
        if let Some(otra) = parecido::otro_peso(caras, *c) {
            let (normal, negrita) = if caras[*c].fuente.negrita { (otra, *c) } else { (*c, otra) };
            *c = if parecido::en_negrita(&caras[normal], &caras[negrita], &r.trazo, cuerpo / p.punto, p.borroso) { negrita } else { normal };
        }
    }
    let iguales = iguales(&elegidas);
    let mut v = elegidas.into_iter().zip(iguales);
    papeles.iter().map(|p| v.by_ref().take(p.renglones.len()).collect()).collect()
}

/// Deja la hoja sin girar y con la esquina en el origen, que es como se escribe, y lleva sus notas al mismo sitio. De lo
/// que tenía dibujado solo quedan los recuadros de firma que ha puesto [`crate::limpiar`].
pub fn enderezar(doc: &mut Document, id: ObjectId) -> lopdf::Result<()> {
    let ([x0, y0, x1, y1], giro) = medidas(doc, id);
    let (ancho, alto) = if giro % 180 == 0 { (x1 - x0, y1 - y0) } else { (y1 - y0, x1 - x0) };
    let (m, vuelta) = match giro {
        90 => ([0.0, -1.0, 1.0, 0.0, -y0, x1], [0.0, -1.0, 1.0, 0.0]),
        180 => ([-1.0, 0.0, 0.0, -1.0, x1, y1], [-1.0, 0.0, 0.0, -1.0]),
        270 => ([0.0, 1.0, -1.0, 0.0, y1, -x0], [0.0, 1.0, -1.0, 0.0]),
        _ => ([1.0, 0.0, 0.0, 1.0, -x0, -y0], [1.0, 0.0, 0.0, 1.0]),
    };
    let (m, vuelta) = (Matriz(m), Matriz([vuelta[0], vuelta[1], vuelta[2], vuelta[3], 0.0, 0.0]));

    let notas = doc.get_dictionary(id).ok().and_then(|d| codigos::lista(doc, d, b"Annots")).cloned().unwrap_or_default();
    let (mut quedan, mut girados) = (Vec::new(), HashSet::new());
    for o in notas {
        // Una nota puede estar escrita dentro de la propia lista
        let nota = match o.as_reference() {
            Ok(r) => r,
            Err(_) => doc.add_object(o),
        };
        quedan.push(nota.into());
        let Ok(d) = doc.get_dictionary(nota) else { continue };
        let puntos = |k: &[u8]| codigos::numeros(doc, d, k).map(|v| v.as_chunks::<2>().0.iter().map(|[x, y]| m.punto(*x, *y)).collect::<Vec<_>>());
        let caja = puntos(b"Rect").filter(|v| v.len() == 2).map(|v| {
            let (a, b) = (v[0], v[1]);
            [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)].map(real).to_vec()
        });
        let marcado = puntos(b"QuadPoints").map(|v| v.into_iter().flat_map(|p| [real(p.0), real(p.1)]).collect::<Vec<_>>());
        // Su dibujo gira con la hoja. Los que tienen varios, como las casillas, los guardan por nombre
        let mut dibujos: Vec<ObjectId> = Vec::new();
        for (_, o) in d.get(b"AP").ok().and_then(|o| codigos::diccionario(doc, o)).into_iter().flatten() {
            match o.as_reference().ok().filter(|r| doc.get_object(*r).is_ok_and(|o| o.as_stream().is_ok())) {
                Some(r) => dibujos.push(r),
                None => dibujos.extend(codigos::diccionario(doc, o).into_iter().flatten().filter_map(|(_, o)| o.as_reference().ok())),
            }
        }
        if let Ok(d) = doc.get_dictionary_mut(nota) {
            for (k, v) in [("Rect", caja), ("QuadPoints", marcado)] {
                if let Some(v) = v {
                    d.set(k, v);
                }
            }
        }
        for r in dibujos.into_iter().filter(|r| giro != 0 && girados.insert(*r)) {
            let Ok(s) = doc.get_object(r).and_then(Object::as_stream) else { continue };
            let suya = codigos::numeros(doc, &s.dict, b"Matrix").and_then(|v| v.try_into().ok()).map_or(Matriz::IGUAL, Matriz);
            let nueva = suya.por(vuelta).0.map(real).to_vec();
            if let Ok(s) = doc.get_object_mut(r).and_then(Object::as_stream_mut) {
                s.dict.set("Matrix", nueva);
            }
        }
    }

    let (mut ordenes, mut recuadros) = (format!("q {} cm", m.0.map(n).join(" ")), Dictionary::new());
    for c in doc.get_page_contents(id) {
        let Ok(s) = doc.get_object(c).and_then(Object::as_stream) else { continue };
        if let Some(firma) = std::str::from_utf8(&s.content).ok().and_then(|t| t.strip_prefix("\nQ q ")).filter(|t| t.contains(&format!(" cm /{FIRMA}"))) {
            ordenes += &format!(" q {firma}");
        }
    }
    {
        let (directo, refs) = doc.get_page_resources(id)?;
        let dibujos = directo.or_else(|| refs.iter().find_map(|&r| doc.get_dictionary(r).ok())).and_then(|d| codigos::diccionario(doc, d.get(b"XObject").ok()?));
        for (k, o) in dibujos.into_iter().flatten().filter(|(k, _)| k.starts_with(FIRMA.as_bytes())) {
            recuadros.set(k.clone(), o.clone());
        }
    }
    let contenido = doc.add_object(Stream::new(dictionary! {}, (ordenes + " Q").into_bytes()));
    let hoja = doc.get_dictionary_mut(id)?;
    hoja.set("Contents", contenido);
    hoja.set("Resources", dictionary! { "XObject" => recuadros });
    hoja.set("MediaBox", vec![0.into(), 0.into(), real(ancho), real(alto)]);
    hoja.set("CropBox", vec![0.into(), 0.into(), real(ancho), real(alto)]);
    hoja.set("Rotate", 0);
    hoja.set("Annots", Object::Array(quedan));
    for k in [&b"BleedBox"[..], b"TrimBox", b"ArtBox"] {
        hoja.remove(k);
    }
    Ok(())
}

/// Cambia cada página por su imagen sin letras, con un campo por renglón. Devuelve los campos.
pub fn escribir(doc: &mut Document, caras: &[Cara], papeles: &[Papel], letras: &[Vec<(usize, f64)>], ids: &[(usize, ObjectId)], fuentes: &mut Incrustadas) -> lopdf::Result<Vec<Object>> {
    let mut todos = Vec::new();
    for ((p, letras), (numero, id)) in papeles.iter().zip(letras).zip(ids) {
        let k = p.punto;
        let mut lineas: Vec<Linea> = p.renglones.iter().zip(letras).map(|(r, (cara, cuerpo))| {
            let (c, s) = (&caras[*cara], cuerpo / 1000.0);
            let (_, baja, sube) = c.medir(&r.texto);
            let [x0, y0, x1, y1] = r.justa.map(|v| v * k);
            let (delante, detras) = c.huecos(&r.texto);
            Linea {
                glifos: Vec::new(), texto: r.texto.clone(), giro: 0, inicio: x0 - delante * s, fin: x1 + detras * s,
                // Entre lo que sale de lo que más baja y de lo que más sube
                base: p.alto - (y1 + baja * s + y0 + sube * s) / 2.0, cuerpo: *cuerpo, limite: 0.0, a_la_derecha: false, subrayado: None,
            }
        }).collect();
        limitar(&mut lineas, [0.0, 0.0, p.ancho, p.alto]);
        let mut campos: Vec<Object> = Vec::new();
        for (j, ((r, l), (cara, cuerpo))) in p.renglones.iter().zip(&lineas).zip(letras).enumerate() {
            let cara = &caras[*cara];
            let f = &cara.fuente;
            let suma = espaciado(cara, r, cuerpo / k, k);
            let (recurso, fuente) = fuentes.para_texto(doc, f, suma, &r.texto);
            let fin = l.fin + suma.0 * cuerpo / 1000.0;
            let (izquierda, derecha) = if l.a_la_derecha { (l.limite, fin + MARGEN) } else { (l.inicio - MARGEN, l.limite.max(fin + MARGEN)) };
            let (abajo, arriba) = (l.base + f.descendente * cuerpo / 1000.0 - HUECO, l.base + f.ascendente * cuerpo / 1000.0 + HUECO);
            let color = r.color.0.map(|v| n((v as f64 / 255.0 * 100.0).round() / 100.0)).join(" ") + " rg";
            let [x, y, w, h] = r.zona.map(|v| v as f64 * k);
            let ordenes = format!("/Tx BMC\nq {} 0 0 {} {} {} cm /I0 Do Q\nEMC\n", n(w), n(h), n(x - izquierda), n(p.alto - y - h - abajo));
            let foto = r.foto.poner(doc);
            let caja = vec![0.into(), 0.into(), real(derecha - izquierda), real(arriba - abajo)];
            let dibujo = doc.add_object(Stream::new(
                dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => caja, "Resources" => dictionary! {
                    // La foto no la usa, pero Chrome busca aquí la fuente del campo al editarlo
                    "Font" => dictionary! { recurso.clone() => fuente }, "XObject" => dictionary! { "I0" => foto },
                } },
                ordenes.into_bytes(),
            ));
            let mut campo = dictionary! {
                "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "T" => Object::string_literal(format!("pe_{numero}_{}", j + 1)), "V" => utf16(&r.texto),
                "Rect" => [izquierda, abajo, derecha, arriba].map(real).to_vec(), "F" => 4, "P" => *id, "Ff" => 1 << 23,
                "DA" => Object::string_literal(format!("/{recurso} {} Tf {color}", n(*cuerpo))), "AP" => dictionary! { "N" => dibujo },
            };
            if l.a_la_derecha {
                campo.set("Q", 2);
            } else if justificada(&lineas, l, suma.1 - suma.0) {
                campo.set(JUSTIFICADO, real(fin - l.inicio));
            }
            campos.push(doc.add_object(campo).into());
        }
        let fondo = p.fondo.poner(doc);
        let contenido = doc.add_object(Stream::new(dictionary! {}, format!("q {} 0 0 {} 0 0 cm /I0 Do Q", n(p.ancho), n(p.alto)).into_bytes()));
        let hoja = doc.get_dictionary_mut(*id)?;
        let firmas = hoja.get(b"Contents").cloned()?;
        hoja.set("Contents", vec![contenido.into(), firmas]);
        hoja.get_mut(b"Resources").and_then(Object::as_dict_mut)?.get_mut(b"XObject").and_then(Object::as_dict_mut)?.set("I0", fondo);
        let mut notas = hoja.get(b"Annots").and_then(Object::as_array).cloned().unwrap_or_default();
        notas.extend(campos.iter().cloned());
        hoja.set("Annots", notas);
        todos.extend(campos);
    }
    Ok(todos)
}

/// Lo que hay que sumar a cada letra y a cada espacio, en milésimas, para que el texto ocupe lo mismo que en el papel. El
/// cuerpo va en píxeles, y `punto` es lo que mide uno.
fn espaciado(cara: &Cara, r: &Escrito, cuerpo: f64, punto: f64) -> (f64, f64) {
    let (mut tinta, mut natural, mut huecos) = (0.0, 0.0, 0usize);
    for (t, a, b) in &r.trazo.palabras {
        let (delante, detras) = cara.huecos(t);
        (tinta, natural) = (tinta + (b - a) / cuerpo * 1000.0, natural + cara.medir(t).0 - delante - detras);
        huecos += t.chars().count() - 1;
    }
    let visto = |v: f64, n: usize| (v * n as f64 * cuerpo * punto / 1000.0).abs() > 0.4;
    let letras = Some((tinta - natural) / huecos.max(1) as f64).filter(|v| visto(*v, huecos)).unwrap_or(0.0).clamp(-60.0, 1000.0);
    let espacios = r.texto.chars().filter(|c| *c == ' ').count();
    let (delante, detras) = cara.huecos(&r.texto);
    let todo = cara.medir(&r.texto).0 - delante - detras + letras * (r.texto.chars().count().saturating_sub(1 + espacios)) as f64;
    let espacio = Some(((r.justa[2] - r.justa[0]) / cuerpo * 1000.0 - todo) / espacios.max(1) as f64).filter(|v| espacios > 0 && visto(*v, espacios)).unwrap_or(0.0);
    (letras, espacio.clamp(-200.0, 4000.0))
}

impl Foto {
    fn hacer(im: &RgbImage) -> Foto {
        let mut jpeg = Vec::new();
        let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85).encode_image(im);
        Foto { jpeg, ancho: im.width(), alto: im.height() }
    }

    fn poner(&self, doc: &mut Document) -> ObjectId {
        doc.add_object(Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => self.ancho, "Height" => self.alto, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode" },
            self.jpeg.clone(),
        ))
    }
}

/// La tinta de un renglón y dónde empieza y acaba cada palabra.
fn trazo(r: &Renglon, t: &Tinta) -> Trazo {
    let [zx, zy, w, h] = t.zona.map(|v| v as usize);
    let letras: Vec<(char, f64)> = r.texto.chars().zip(r.centros.iter().map(|c| c - zx as f64)).collect();
    let (y0, y1) = (t.justa[1] as usize - zy, t.justa[3] as usize - zy);
    let vacia: Vec<bool> = (0..w).map(|x| (y0..y1.min(h)).all(|y| !t.letra[y * w + x])).collect();
    let (mut palabras, mut van, mut desde) = (Vec::new(), String::new(), t.justa[0] - zx as f64);
    for (i, &(c, _)) in letras.iter().enumerate() {
        let vecinas = i.checked_sub(1).and_then(|k| letras.get(k)).zip(letras.get(i + 1));
        // El hueco más ancho entre la letra de antes y la de después
        let hueco = vecinas.filter(|_| c == ' ').and_then(|(a, b)| {
            let (mut mejor, mut ini) = ((0usize, 0usize), None);
            for (k, &vacia) in vacia.iter().enumerate().take(b.1.max(0.0) as usize + 1).skip(a.1.max(0.0) as usize) {
                if vacia {
                    let i = *ini.get_or_insert(k);
                    if k + 1 - i > mejor.1 - mejor.0 {
                        mejor = (i, k + 1);
                    }
                } else {
                    ini = None;
                }
            }
            (mejor.1 - mejor.0 > 1).then_some(mejor)
        });
        match hueco {
            Some((a, b)) => {
                palabras.push((std::mem::take(&mut van), desde, a as f64));
                desde = b as f64;
            }
            None => van.push(c),
        }
    }
    palabras.push((van, desde, t.justa[2] - zx as f64));
    let palabras = palabras.into_iter().map(|(p, a, b)| (como_se_escribe(&p), a, b)).filter(|(p, a, b)| !p.trim().is_empty() && b > a).collect();
    Trazo { tinta: t.cuanta.clone(), ancho: w, alto: h, palabras, arriba: t.justa[1] - zy as f64, abajo: t.justa[3] - zy as f64 }
}

/// Separa las letras de un renglón del papel.
fn tinta(im: &RgbImage, r: &Renglon) -> Option<Tinta> {
    let (x0, y0) = (r.caja[0].floor() as u32, r.caja[1].floor() as u32);
    let (w, h) = ((r.caja[2].ceil() as u32).min(im.width()).checked_sub(x0)?, (r.caja[3].ceil() as u32).min(im.height()).checked_sub(y0)?);
    let mut canales: [Vec<u8>; 3] = Default::default();
    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
        (0..3).for_each(|c| canales[c].push(im.get_pixel(x0 + x, y0 + y)[c]));
    }
    let papel = Rgb(canales.map(|mut v| { v.sort_unstable(); v[v.len() / 2] }));
    let lejos = |x: u32, y: u32| { let p = im.get_pixel(x0 + x, y0 + y); (0..3).map(|c| p[c].abs_diff(papel[c]) as u32).max().unwrap_or(0) };
    let mut distancias: Vec<u32> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| lejos(x, y)).collect();
    distancias.sort_unstable();
    let fuerte = distancias[distancias.len() * 98 / 100].max(40);
    let mut letra = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            letra[(y * w + x) as usize] = lejos(x, y) * 100 > fuerte * 38;
        }
    }
    // Las rayas de una tabla no son letra: tiradas mucho más largas que el renglón es alto
    for y in 0..h {
        let mut ini = 0;
        for x in 0..=w {
            if x == w || !letra[(y * w + x) as usize] {
                if x - ini > 2 * h {
                    (ini..x).for_each(|i| letra[(y * w + i) as usize] = false);
                }
                ini = x + 1;
            }
        }
    }
    let (mut justa, mut colores): (_, [Vec<u8>; 3]) = ([f64::MAX, f64::MAX, 0.0, 0.0], Default::default());
    for y in 0..h {
        let fila: usize = (0..w).filter(|x| letra[(y * w + x) as usize]).count();
        for x in (0..w).filter(|x| letra[(y * w + x) as usize]) {
            if lejos(x, y) * 100 > fuerte * 85 {
                (0..3).for_each(|c| colores[c].push(im.get_pixel(x0 + x, y0 + y)[c]));
            }
            // Una mota suelta no cuenta para saber dónde acaba la letra
            if fila > 1 {
                let (x, y) = ((x0 + x) as f64, (y0 + y) as f64);
                justa = [justa[0].min(x), justa[1].min(y), f64::max(justa[2], x + 1.0), f64::max(justa[3], y + 1.0)];
            }
        }
    }
    if colores[0].is_empty() || justa[2] <= justa[0] {
        return None;
    }
    let color = Rgb(colores.map(|mut v| { v.sort_unstable(); v[v.len() / 2] }));
    // Lo que está lejos de cualquier letra es papel: motas, rayas y lo que asoma de los renglones de al lado
    let cerca = |x: u32, y: u32| (y.saturating_sub(1)..(y + 2).min(h)).any(|v| (x.saturating_sub(1)..(x + 2).min(w)).any(|u| letra[(v * w + u) as usize]));
    let cuanta = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| if cerca(x, y) { (lejos(x, y) * 255 / fuerte).min(255) as u8 } else { 0 }).collect();
    Some(Tinta { letra, cuanta, zona: [x0, y0, w, h], justa, papel, color })
}

/// Quita las letras: cada píxel de tinta, y los de alrededor, se cambian por papel de allí cerca, con su grano.
fn borrar(im: &mut RgbImage, t: &Tinta) {
    let [x0, y0, w, h] = t.zona;
    const BORDE: i64 = 3;
    let tocado = |x: u32, y: u32| {
        (-BORDE..=BORDE).any(|dy| (-BORDE..=BORDE).any(|dx| {
            let (u, v) = (x as i64 + dx, y as i64 + dy);
            u >= 0 && v >= 0 && u < w as i64 && v < h as i64 && t.letra[(v * w as i64 + u) as usize]
        }))
    };
    let mascara: Vec<bool> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| tocado(x, y)).collect();
    let limpios: Vec<(u32, u32)> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| !mascara[(y * w + x) as usize] && (0..3).all(|c| im.get_pixel(x0 + x, y0 + y)[c].abs_diff(t.papel[c]) < 24)).collect();
    let mut azar = 0x9E37_79B9_7F4A_7C15u64;
    for y in 0..h {
        for x in (0..w).filter(|x| mascara[(y * w + x) as usize]) {
            // El más cercano a lo ancho de unos cuantos al azar
            let mut mejor: Option<(u32, Rgb<u8>)> = None;
            for _ in 0..12 {
                azar ^= azar << 13;
                azar ^= azar >> 7;
                azar ^= azar << 17;
                if let Some(&(u, v)) = limpios.get((azar % limpios.len().max(1) as u64) as usize)
                    && mejor.is_none_or(|m| u.abs_diff(x) < m.0)
                {
                    mejor = Some((u.abs_diff(x), *im.get_pixel(x0 + u, y0 + v)));
                }
            }
            im.put_pixel(x0 + x, y0 + y, mejor.map_or(t.papel, |m| m.1));
        }
    }
}

/// Altura, cara y tamaño de cada renglón.
#[cfg(test)]
pub fn elegidas(caras: &[Cara], papel: &Papel) -> Vec<(f64, usize, f64)> {
    let l = letras(caras, std::slice::from_ref(papel)).remove(0);
    papel.renglones.iter().zip(l).map(|(r, (c, t))| (papel.alto - r.justa[3] * papel.punto, c, t)).collect()
}

/// La página como si se hubiera escaneado: tal cual, algo torcida y con grano, o de mala calidad.
#[cfg(test)]
pub fn estropear(pagina: &PdfPage, malo: usize) -> RgbImage {
    let ppp = [PPP, PPP, 130.0][malo];
    let im = pagina.render_with_config(&PdfRenderConfig::new().scale_page_by_factor((ppp / 72.0) as f32)).unwrap().as_image().unwrap().to_rgb8();
    if malo == 0 {
        return im;
    }
    let (w, h) = im.dimensions();
    let mut im = image::imageops::blur(&image::imageops::resize(&im, (w as f64 * PPP / ppp) as u32, (h as f64 * PPP / ppp) as u32, image::imageops::FilterType::CatmullRom), 0.7);
    im = crate::ocr::girar(&im, 0.5);
    let mut azar = 99u64;
    for p in im.pixels_mut() {
        azar ^= azar << 13;
        azar ^= azar >> 7;
        azar ^= azar << 17;
        let ruido = (azar >> 30) as i32 % 21 - 10;
        p.0 = p.0.map(|v| (v as i32 * 225 / 255 + 15 + ruido).clamp(0, 255) as u8);
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 60).encode_image(&im).unwrap();
    image::load_from_memory(&jpeg).unwrap().to_rgb8()
}
