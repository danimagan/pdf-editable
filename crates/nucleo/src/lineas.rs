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
    /// Es un importe de una columna alineada a la derecha: crece hacia la izquierda, hasta `limite`.
    pub a_la_derecha: bool,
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

type Leida = (f64, f64, char);

impl Leidas {
    pub fn poner(&mut self, x: f64, y: f64, c: char) {
        self.0.entry((x.floor() as i64, y.floor() as i64)).or_default().push((x, y, c));
    }

    fn buscar(&self, (x, y): (f64, f64)) -> Option<String> {
        let mut v: Vec<&Leida> = Vec::new();
        for i in -1..=1 {
            for j in -1..=1 {
                v.extend(self.0.get(&(x.floor() as i64 + i, y.floor() as i64 + j)).into_iter().flatten());
            }
        }
        // Una ligadura da varios caracteres en el mismo sitio
        let t: String = v.iter().filter(|p| (p.0 - x).abs() < 0.2 && (p.1 - y).abs() < 0.2).map(|p| p.2).collect();
        (!t.is_empty()).then_some(t)
    }
}

/// Cuánto hueco hay que ver entre dos letras para separarlas en campos, en veces el tamaño de la letra.
const HUECO_SIN_ESPACIO: f64 = 1.0;
const HUECO_CON_ESPACIO: f64 = 1.8;
/// Hueco que cuenta como un espacio aunque el PDF no lo escriba.
const HUECO_PALABRA: f64 = 0.17;

struct Pieza {
    g: usize,
    x: f64,
    y: f64,
    fin: f64,
    cuerpo: f64,
    texto: Option<String>,
}

/// `intocables`: letras que se dejan como están; `enlaces`: zonas cuyo texto no se edita; `hoja`: la página.
pub fn agrupar(p: &Interpretado, leidas: &Leidas, enlaces: &[Caja], intocables: &HashSet<usize>, hoja: Caja, importes_a_la_derecha: bool) -> Vec<Linea> {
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
        if importes_a_la_derecha {
            alinear_importes(&mut lineas, giro as u8);
        }
        limites(&mut lineas, &piezas, giro as u8, hoja);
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
            let repetida = mismo && l.texto.ends_with(texto.as_str()) && !blanco && x.x - girar(previo.origen(), giro).0 < 0.12 * l.cuerpo;
            let maximo = if blanco || l.texto.ends_with(' ') { HUECO_CON_ESPACIO } else { HUECO_SIN_ESPACIO };
            if mismo && hueco < maximo && (hueco > -0.6 || repetida) {
                if !repetida {
                    if hueco > HUECO_PALABRA && !blanco && !l.texto.ends_with(' ') {
                        l.texto.push(' ');
                    }
                    l.texto.push_str(texto);
                }
                l.glifos.push(x.g);
                *cola = if blanco { *cola + 1 } else { 0 };
                l.fin = l.fin.max(x.fin);
                continue;
            }
        }
        cerrar(&mut actual);
        if !blanco {
            actual = Some((Linea { glifos: vec![x.g], texto: texto.clone(), giro, inicio: x.x, fin: x.fin, base: x.y, cuerpo: x.cuerpo, limite: 0.0, a_la_derecha: false }, 0));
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
    let limpio: String = l
        .texto
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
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
        .collect();
    l.texto = limpio.trim().to_string();
}

/// Cifras con su signo, separadores y moneda: `1.234,56 €`, `-12,5 %`, `25 m³`.
fn es_importe(t: &str) -> bool {
    let cifras = t.chars().filter(char::is_ascii_digit).count();
    let unidad: String = t.chars().filter(|c| !c.is_ascii_digit() && !" .,-+−'()".contains(*c)).collect();
    cifras > 0 && matches!(unidad.as_str(), "" | "€" | "%" | "$" | "EUR" | "m³" | "m²" | "kWh" | "kW" | "h")
}

/// Un importe va a la derecha si otro de la página acaba en el mismo sitio y empieza en otro.
fn alinear_importes(lineas: &mut [Linea], giro: u8) {
    let importes: Vec<(usize, f64, f64)> =
        lineas.iter().enumerate().filter(|(_, l)| l.giro == giro && es_importe(&l.texto)).map(|(i, l)| (i, l.inicio, l.fin)).collect();
    for &(i, inicio, fin) in &importes {
        lineas[i].a_la_derecha = importes.iter().any(|&(j, a, b)| j != i && (b - fin).abs() < 0.6 && (a - inicio).abs() > 1.0);
    }
}

/// Alarga cada línea hasta el siguiente texto de su altura, o hasta el borde de la hoja. Los importes alineados a la
/// derecha, hasta el anterior.
fn limites(lineas: &mut [Linea], piezas: &[Pieza], giro: u8, hoja: Caja) {
    let (a, b) = (girar((hoja[0], hoja[1]), giro), girar((hoja[2], hoja[3]), giro));
    let (principio, borde) = (a.0.min(b.0) + 8.0, a.0.max(b.0) - 8.0);
    for l in lineas.iter_mut().filter(|l| l.giro == giro) {
        let (abajo, arriba) = (l.base - 0.2 * l.cuerpo, l.base + 0.7 * l.cuerpo);
        let vecinas = piezas
            .iter()
            .filter(|p| p.y - 0.2 * p.cuerpo < arriba && p.y + 0.7 * p.cuerpo > abajo)
            .filter(|p| p.texto.as_deref().is_none_or(|t| !t.trim().is_empty()));
        if l.a_la_derecha {
            let anterior = vecinas.filter(|p| p.fin < l.inicio + 0.05 * l.cuerpo).map(|p| p.fin + 2.0).fold(principio, f64::max);
            l.limite = anterior.min(l.inicio - 1.0);
            continue;
        }
        let siguiente = vecinas.filter(|p| p.x > l.fin - 0.05 * l.cuerpo).map(|p| p.x - 2.0).fold(borde, f64::min);
        l.limite = siguiente.max(l.fin + 1.0);
    }
    repartir_huecos(lineas, giro);
}

/// Entre un texto y un importe alineado a la derecha, cada uno puede crecer hasta la mitad del hueco.
fn repartir_huecos(lineas: &mut [Linea], giro: u8) {
    let importes: Vec<usize> = (0..lineas.len()).filter(|&i| lineas[i].giro == giro && lineas[i].a_la_derecha).collect();
    for d in importes {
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
}
