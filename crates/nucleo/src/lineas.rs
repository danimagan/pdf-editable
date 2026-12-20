//! Agrupa las letras de una página en líneas: cada una será un campo, con una sola letra, tamaño y color.

use crate::contenido::{Caja, Glifo, Interpretado, dentro};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Debug, Clone)]
pub struct Linea {
    /// Letras en orden de lectura. Incluye las repetidas encima de otra (negrita falsa).
    pub glifos: Vec<usize>,
    pub texto: String,
    /// Cuartos de vuelta en sentido contrario a las agujas del reloj.
    pub giro: u8,
    /// Principio y final, a lo largo de la línea.
    pub inicio: f64,
    pub fin: f64,
    /// Altura de la línea de base, en perpendicular.
    pub base: f64,
    pub cuerpo: f64,
    /// Hasta dónde puede crecer sin tapar otro texto.
    pub limite: f64,
    /// Está alineada a la derecha: crece hacia la izquierda, hasta `limite`.
    pub a_la_derecha: bool,
    /// Subrayado de un enlace, que pasa a formar parte del campo: índice en `Interpretado::trazos`.
    pub subrayado: Option<usize>,
}

/// Pasa un punto de la página al sistema de una línea girada (a lo largo, en perpendicular).
pub fn girar((x, y): (f64, f64), giro: u8) -> (f64, f64) {
    match giro {
        0 => (x, y),
        1 => (y, -x),
        2 => (-x, -y),
        _ => (-y, x),
    }
}

/// Lo contrario de `girar`.
pub fn desgirar(p: (f64, f64), giro: u8) -> (f64, f64) {
    girar(p, (4 - giro) % 4)
}

/// Letras leídas por PDFium, para las que el PDF no dice qué carácter son. Por cuadros de un punto de lado.
#[derive(Default)]
pub struct Leidas(HashMap<(i64, i64), Vec<Leida>>);

/// Posición, carácter y alto del dibujo de la letra en la página, si está sin girar.
type Leida = (f64, f64, char, Option<f64>);

impl Leidas {
    pub fn poner(&mut self, x: f64, y: f64, c: char, alto: Option<f64>) {
        self.0.entry((x.floor() as i64, y.floor() as i64)).or_default().push((x, y, c, alto));
    }

    pub fn buscar(&self, p: (f64, f64)) -> Option<String> {
        // Una ligadura da varios caracteres en el mismo sitio
        let t: String = self.en(p).iter().map(|l| l.2).collect();
        (!t.is_empty()).then_some(t)
    }

    /// El alto del dibujo de la letra que empieza ahí.
    pub fn alto(&self, p: (f64, f64)) -> Option<f64> {
        match self.en(p).as_slice() {
            [l] => l.3,
            _ => None,
        }
    }

    fn en(&self, (x, y): (f64, f64)) -> Vec<&Leida> {
        let mut v: Vec<&Leida> = Vec::new();
        for i in -1..=1 {
            for j in -1..=1 {
                // Un PDF puede poner letras tan lejos que la suma no quepa
                v.extend(self.0.get(&((x.floor() as i64).saturating_add(i), (y.floor() as i64).saturating_add(j))).into_iter().flatten());
            }
        }
        v.retain(|p| (p.0 - x).abs() < 0.2 && (p.1 - y).abs() < 0.2);
        v
    }
}

/// Cuánto hueco hay que ver entre dos letras para separarlas en campos, en veces el tamaño de la letra.
const HUECO_SIN_ESPACIO: f64 = 1.0;
const HUECO_CON_ESPACIO: f64 = 1.8;
/// Hueco que cuenta como un espacio aunque el PDF no lo escriba.
pub const HUECO_PALABRA: f64 = 0.17;

struct Pieza {
    g: usize,
    x: f64,
    y: f64,
    fin: f64,
    cuerpo: f64,
    texto: Option<String>,
}

/// `intocables`: letras que se dejan como están; `enlaces`: zonas cuyo texto no se edita; `hoja`: la página.
pub fn agrupar(p: &Interpretado, leidas: &Leidas, enlaces: &[Caja], intocables: &HashSet<usize>, hoja: Caja) -> Vec<Linea> {
    let mut por_giro: [Vec<Pieza>; 4] = Default::default();
    for (i, g) in p.glifos.iter().enumerate() {
        let m = g.m.0;
        let grados = m[1].atan2(m[0]).to_degrees();
        let vuelta = (grados / 90.0).round();
        let recta = (grados - vuelta * 90.0).abs() < 0.3 && g.m.determinante() > 0.0;
        let giro = (vuelta as i32).rem_euclid(4) as u8;
        let (x, y) = girar(g.origen(), giro);
        let libre = recta && g.apto && !intocables.contains(&i) && !enlaces.iter().any(|z| dentro(z, g.centro()));
        let texto = libre.then(|| g.texto.clone().or_else(|| leidas.buscar(g.origen())).or_else(|| (g.bytes == [32]).then(|| " ".into()))).flatten();
        por_giro[giro as usize].push(Pieza { g: i, x, y, fin: x + g.avance, cuerpo: g.cuerpo(), texto });
    }
    let mut lineas = Vec::new();
    for (giro, mut piezas) in por_giro.into_iter().enumerate() {
        piezas.sort_by(|a, b| b.y.total_cmp(&a.y));
        let mut resto = piezas.as_mut_slice();
        while let Some(primera) = resto.first() {
            let (y, margen) = (primera.y, (primera.cuerpo * 0.04).max(0.25));
            let n = resto.iter().take_while(|p| y - p.y <= margen).count();
            let (fila, demas) = resto.split_at_mut(n);
            fila.sort_by(|a, b| a.x.total_cmp(&b.x));
            partir_fila(p, fila, giro as u8, &mut lineas);
            resto = demas;
        }
        limites(&mut lineas, &piezas, giro as u8, hoja, if giro == 0 { &p.bordes } else { &[] });
    }
    lineas
}

/// Parte una fila de letras en campos: cambia el estilo, hay un hueco grande o una letra que no se puede tocar.
fn partir_fila(p: &Interpretado, fila: &[Pieza], giro: u8, lineas: &mut Vec<Linea>) {
    // La línea y cuántos espacios lleva al final
    let mut actual: Option<(Linea, usize)> = None;
    let mut cerrar = |l: &mut Option<(Linea, usize)>| {
        if let Some((mut l, cola)) = l.take() {
            l.glifos.truncate(l.glifos.len() - cola);
            terminar(p, &mut l, giro);
            if l.texto.chars().any(|c| !c.is_whitespace()) {
                lineas.push(l);
            }
        }
    };
    for x in fila {
        let g = &p.glifos[x.g];
        let Some(texto) = &x.texto else {
            cerrar(&mut actual);
            continue;
        };
        let blanco = texto.chars().all(char::is_whitespace);
        if let Some((l, cola)) = &mut actual {
            let previo = &p.glifos[l.glifos[l.glifos.len() - 1]];
            let mismo = mismo_aspecto(previo, g);
            // Un espacio con otro estilo no corta la línea, pero se queda en la página: no se ve
            if blanco && !mismo {
                if x.x - l.fin < HUECO_CON_ESPACIO * l.cuerpo {
                    l.texto.push(' ');
                }
                continue;
            }
            let hueco = (x.x - l.fin) / l.cuerpo;
            let avance = x.x - girar(previo.origen(), giro).0;
            let repetida = mismo && l.texto.ends_with(texto.as_str()) && !blanco && avance < 0.12 * l.cuerpo;
            let maximo = if blanco || l.texto.ends_with(' ') { HUECO_CON_ESPACIO } else { HUECO_SIN_ESPACIO };
            // Algunas fuentes declaran más ancho del que ocupan: mientras se avance, es la misma línea
            if mismo && hueco < maximo && (avance > 0.1 * l.cuerpo || repetida) {
                if !repetida {
                    if hueco > HUECO_PALABRA && !blanco && !l.texto.ends_with(' ') {
                        l.texto.push(' ');
                    }
                    l.texto.push_str(texto);
                }
                l.glifos.push(x.g);
                *cola = if blanco { *cola + 1 } else { 0 };
                l.fin = if repetida { l.fin.max(x.fin) } else { x.fin };
                continue;
            }
        }
        cerrar(&mut actual);
        if !blanco {
            actual = Some((Linea { glifos: vec![x.g], texto: texto.clone(), giro, inicio: x.x, fin: x.fin, base: x.y, cuerpo: x.cuerpo, limite: 0.0, a_la_derecha: false, subrayado: None }, 0));
        }
    }
    cerrar(&mut actual);
}

fn mismo_aspecto(a: &Glifo, b: &Glifo) -> bool {
    (Rc::ptr_eq(&a.estilo, &b.estilo) || a.estilo.parecido(&b.estilo)) && (a.cuerpo() - b.cuerpo()).abs() < 0.02 * a.cuerpo()
}

/// Mide la línea, ya sin los espacios del final, y deja el texto como se vería escrito.
fn terminar(p: &Interpretado, l: &mut Linea, giro: u8) {
    l.fin = l.glifos.iter().map(|&i| girar(p.glifos[i].origen(), giro).0 + p.glifos[i].avance).fold(l.inicio, f64::max);
    l.texto = como_se_escribe(&l.texto).trim().to_string();
}

/// El texto con los caracteres que se pueden teclear: ligaduras separadas, espacios y guiones normales.
pub fn como_se_escribe(t: &str) -> String {
    t.chars()
        .filter(|c| !c.is_control() || matches!(c, '\u{2}' | '\u{80}'..='\u{9F}'))
        .map(|c| match c {
            // Algunos PDF guardan la viñeta, las comillas y el euro con su código de Windows, que en Unicode es de control
            '\u{80}'..='\u{9F}' => crate::tipografia::winansi(c as u8).map_or(String::new(), String::from),
            // Así marca PDFium el guion que corta una palabra
            '\u{2}' => "-".into(),
            '\u{FB00}' => "ff".into(),
            '\u{FB01}' => "fi".into(),
            '\u{FB02}' => "fl".into(),
            '\u{FB03}' => "ffi".into(),
            '\u{FB04}' => "ffl".into(),
            // Espacios especiales y el guion de final de línea
            c if c.is_whitespace() => " ".into(),
            '\u{AD}' | '\u{2010}' | '\u{2011}' => "-".into(),
            c => c.to_string(),
        })
        .collect()
}

/// Hacia dónde crecen y hasta dónde unas líneas que no salen de las letras del PDF, sin girar.
pub fn limitar(lineas: &mut [Linea], hoja: Caja) {
    let piezas: Vec<Pieza> = lineas.iter().map(|l| Pieza { g: 0, x: l.inicio, y: l.base, fin: l.fin, cuerpo: l.cuerpo, texto: None }).collect();
    limites(lineas, &piezas, 0, hoja, &[]);
}

/// Cifras con su signo, separadores y moneda: `1.234,56 €`, `-12,5 %`, `25 m³`.
fn es_importe(t: &str) -> bool {
    let cifras = t.chars().filter(char::is_ascii_digit).count();
    let unidad: String = t.chars().filter(|c| !c.is_ascii_digit() && !" .,-+−'()".contains(*c)).collect();
    cifras > 0 && matches!(unidad.as_str(), "" | "€" | "%" | "$" | "EUR" | "m³" | "m²" | "kWh" | "kW" | "h")
}

/// Decide hacia dónde crece cada línea y hasta dónde: el siguiente texto de su altura, el anterior si está alineada a
/// la derecha, el lado del recuadro o de la celda que la contiene, o el borde de la hoja.
fn limites(lineas: &mut [Linea], piezas: &[Pieza], giro: u8, hoja: Caja, bordes: &[(f64, f64, f64)]) {
    let (a, b) = (girar((hoja[0], hoja[1]), giro), girar((hoja[2], hoja[3]), giro));
    let (principio, borde) = (a.0.min(b.0) + 8.0, a.0.max(b.0) - 8.0);
    let extremos: Vec<(f64, f64, bool)> = lineas.iter().filter(|l| l.giro == giro).map(|l| (l.inicio, l.fin, es_importe(&l.texto))).collect();
    for l in lineas.iter_mut().filter(|l| l.giro == giro) {
        let (abajo, arriba) = (l.base - 0.2 * l.cuerpo, l.base + 0.7 * l.cuerpo);
        let (mut antes, mut despues) = (principio, borde);
        for p in piezas {
            let misma_altura = p.y - 0.2 * p.cuerpo < arriba && p.y + 0.7 * p.cuerpo > abajo;
            if !misma_altura || p.texto.as_deref().is_some_and(|t| t.trim().is_empty()) {
                continue;
            }
            if p.fin < l.inicio + 0.05 * l.cuerpo {
                antes = antes.max(p.fin);
            } else if p.x > l.fin - 0.05 * l.cuerpo {
                despues = despues.min(p.x);
            }
        }
        let medio = l.base + 0.3 * l.cuerpo;
        for &(x, ..) in bordes.iter().filter(|b| b.1 < medio && medio < b.2) {
            if x <= l.inicio + 0.05 * l.cuerpo {
                antes = antes.max(x);
            } else if x >= l.fin - 0.05 * l.cuerpo {
                despues = despues.min(x);
            }
        }
        // En columna a la derecha: otras acaban donde ella y empiezan en otro sitio, y ninguna empieza donde ella. Con un
        // importe solo cuentan otros importes: un párrafo puede acabar ahí por casualidad
        let importe = es_importe(&l.texto);
        let iguales = |c: &dyn Fn(&(f64, f64, bool)) -> bool| extremos.iter().filter(|e| c(e)).count();
        let acaban = iguales(&|e| (e.1 - l.fin).abs() < 0.6 && (e.0 - l.inicio).abs() > 1.0 && (e.2 || !importe));
        let empiezan = iguales(&|e| (e.0 - l.inicio).abs() < 0.6);
        let (izquierda, derecha) = ((l.inicio - antes) / l.cuerpo, (despues - l.fin) / l.cuerpo);
        l.a_la_derecha = if importe {
            // Gana el lado en el que coinciden más importes; si no lo dicen, el que tiene más sitio
            let empiezan = iguales(&|e| (e.0 - l.inicio).abs() < 0.6 && (e.1 - l.fin).abs() > 1.0 && e.2);
            izquierda > 0.5 && if acaban == empiezan { izquierda > derecha } else { acaban > empiezan }
        } else {
            izquierda > 1.5 && acaban > 0 && empiezan == 1
        };
        l.limite = if l.a_la_derecha { (antes + 2.0).min(l.inicio - 1.0) } else { (despues - 2.0).max(l.fin + 1.0) };
    }
    repartir_huecos(lineas, giro);
}

/// Entre un texto y otro alineado a la derecha, cada uno puede crecer hasta la mitad del hueco.
fn repartir_huecos(lineas: &mut [Linea], giro: u8) {
    let derechas: Vec<usize> = (0..lineas.len()).filter(|&i| lineas[i].giro == giro && lineas[i].a_la_derecha).collect();
    for d in derechas {
        let (inicio, limite, base, cuerpo) = (lineas[d].inicio, lineas[d].limite, lineas[d].base, lineas[d].cuerpo);
        let vecina = lineas.iter().position(|l| {
            l.giro == giro && !l.a_la_derecha && l.fin <= inicio && l.limite > limite && l.base - 0.2 * l.cuerpo < base + 0.7 * cuerpo && l.base + 0.7 * l.cuerpo > base - 0.2 * cuerpo
        });
        if let Some(i) = vecina {
            let medio = (lineas[i].fin + inicio) / 2.0;
            lineas[i].limite = (medio - 1.0).max(lineas[i].fin + 1.0);
            lineas[d].limite = (medio + 1.0).min(inicio - 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importes() {
        for t in ["1.234,56 €", "-12,5 %", "25 m³", "30,00"] {
            assert!(es_importe(t), "{t}");
        }
        for t in ["", "€", "15/01/2026", "Total 25", "00000000T"] {
            assert!(!es_importe(t), "{t}");
        }
    }

    #[test]
    fn girar_y_desgirar() {
        for g in 0..4 {
            assert_eq!(desgirar(girar((3.0, 5.0), g), g), (3.0, 5.0));
        }
        // Texto de abajo arriba: avanza en la Y de la página
        assert_eq!(girar((10.0, 20.0), 1), (20.0, -10.0));
    }

    /// Las líneas `(inicio, fin, base, texto)` con sus límites ya puestos, en una hoja de 600 puntos.
    fn con_limites(v: &[(f64, f64, f64, &str)], bordes: &[(f64, f64, f64)]) -> Vec<Linea> {
        let mut lineas: Vec<Linea> = v
            .iter()
            .map(|&(inicio, fin, base, t)| Linea { glifos: vec![], texto: t.into(), giro: 0, inicio, fin, base, cuerpo: 10.0, limite: 0.0, a_la_derecha: false, subrayado: None })
            .collect();
        let piezas: Vec<Pieza> = v.iter().map(|&(x, fin, y, t)| Pieza { g: 0, x, y, fin, cuerpo: 10.0, texto: Some(t.into()) }).collect();
        limites(&mut lineas, &piezas, 0, [0.0, 0.0, 600.0, 800.0], bordes);
        lineas
    }

    #[test]
    fn un_importe_suelto_crece_dentro_de_su_recuadro() {
        // A la derecha del todo en la hoja, pero al principio de su recuadro
        let caja = [(400.0, 90.0, 120.0), (580.0, 90.0, 120.0)];
        let l = &con_limites(&[(405.0, 440.0, 100.0, "1.190,98 €")], &caja)[0];
        assert!(!l.a_la_derecha && l.limite == 578.0, "{l:?}");
        let l = &con_limites(&[(540.0, 575.0, 100.0, "1.190,98 €")], &caja)[0];
        assert!(l.a_la_derecha && l.limite == 402.0, "{l:?}");
        // Un recuadro de otra altura no cuenta
        let l = &con_limites(&[(405.0, 440.0, 300.0, "1.190,98 €")], &caja)[0];
        assert!(l.a_la_derecha && l.limite == 10.0, "{l:?}");
    }

    #[test]
    fn una_columna_de_importes_se_alinea_por_donde_coinciden() {
        let derecha = con_limites(&[(370.0, 400.0, 100.0, "156,00"), (360.0, 400.0, 120.0, "1.156,00"), (370.0, 400.0, 140.0, "248,27")], &[]);
        assert!(derecha.iter().all(|l| l.a_la_derecha));
        let izquierda = con_limites(&[(370.0, 400.0, 100.0, "156,00"), (370.0, 410.0, 120.0, "1.156,00"), (370.0, 400.0, 140.0, "248,27")], &[]);
        assert!(izquierda.iter().all(|l| !l.a_la_derecha));
        // Un párrafo que acaba justo ahí no dice nada
        let suelto = con_limites(&[(50.0, 80.0, 100.0, "156,00"), (20.0, 80.0, 300.0, "un texto cualquiera")], &[]);
        assert!(!suelto[0].a_la_derecha);
    }
}
