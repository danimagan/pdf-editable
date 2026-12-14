//! Las órdenes de dibujo de una página: dónde cae cada letra, con qué aspecto, y cómo quitar unas cuantas sin mover
//! nada de lo demás.

use crate::limpiar::{Copiados, marca_sin_texto};
use crate::codigos::{Codigo, Fuente, descomprimir, diccionario, numero, numeros};
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Matriz de PDF: `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matriz(pub [f64; 6]);

impl Matriz {
    pub const IGUAL: Matriz = Matriz([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// Primero `self` y después `m`.
    pub fn por(self, m: Matriz) -> Matriz {
        let (a, b) = (self.0, m.0);
        Matriz([
            a[0] * b[0] + a[1] * b[2],
            a[0] * b[1] + a[1] * b[3],
            a[2] * b[0] + a[3] * b[2],
            a[2] * b[1] + a[3] * b[3],
            a[4] * b[0] + a[5] * b[2] + b[4],
            a[4] * b[1] + a[5] * b[3] + b[5],
        ])
    }

    pub fn punto(self, x: f64, y: f64) -> (f64, f64) {
        let m = self.0;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }

    pub fn determinante(self) -> f64 {
        self.0[0] * self.0[3] - self.0[1] * self.0[2]
    }
}

/// Rectángulo en puntos: `[izquierda, abajo, derecha, arriba]`.
pub type Caja = [f64; 4];

pub fn dentro(c: &Caja, (x, y): (f64, f64)) -> bool {
    c[0] <= x && x <= c[2] && c[1] <= y && y <= c[3]
}

fn caja_de(puntos: &[(f64, f64)]) -> Caja {
    puntos.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |c, p| [c[0].min(p.0), c[1].min(p.1), c[2].max(p.0), c[3].max(p.1)])
}

fn esquinas(c: &Caja, m: Matriz) -> [(f64, f64); 4] {
    [m.punto(c[0], c[1]), m.punto(c[2], c[1]), m.punto(c[2], c[3]), m.punto(c[0], c[3])]
}

/// Un lado vertical, si lo es y tiene altura.
fn lado(a: (f64, f64), b: (f64, f64)) -> Option<(f64, f64, f64)> {
    ((a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() >= ALTO_DE_BORDE).then(|| (a.0, a.1.min(b.1), a.1.max(b.1)))
}

/// Un relleno blanco no se ve sobre el papel.
fn blanco(c: &Color) -> bool {
    matches!(c, Color::Simple(v) if if v.len() == 4 { v.iter().all(|x| *x < 0.01) } else { v.iter().all(|x| *x > 0.99) })
}

/// Un color, reducido a lo que admite un campo. Adobe no dibuja los campos cuyo aspecto usa espacios de color del
/// documento, así que los suyos se traducen a gris, RGB o CMYK.
#[derive(Debug, Clone, PartialEq)]
pub enum Color {
    /// Uno, tres o cuatro números: gris, RGB o CMYK.
    Simple(Vec<f64>),
    /// De un espacio que no se sabe traducir (tintas, paletas…): se distingue por cómo está escrito.
    Otro(Vec<u8>),
}

impl Color {
    const NEGRO: &[f64] = &[0.0];
}

/// Todo lo que decide el aspecto de una letra, aparte de su posición.
#[derive(Debug, Clone, PartialEq)]
pub struct Estilo {
    /// Índice en `Interpretado::fuentes`.
    pub fuente: usize,
    /// Tamaño escrito en la orden `Tf`.
    pub tamano: f64,
    /// Modo de dibujo (`Tr`): 0 relleno, 1 contorno, 2 los dos, 3 invisible, 4–7 recorte.
    pub modo: i64,
    pub relleno: Color,
    /// Color y grosor del contorno, solo si el modo lo usa.
    pub contorno: Option<(Color, f64)>,
    pub efecto: Efecto,
}

/// Transparencia y mezcla con el fondo.
#[derive(Debug, Clone, PartialEq)]
pub struct Efecto {
    pub alfa: f64,
    pub alfa_contorno: f64,
    /// Nombre del modo de mezcla; vacío si es el normal.
    pub mezcla: String,
}

impl Estilo {
    /// Se ve igual, aunque esté escrito de otra forma (el tamaño se compara aparte, ya en la página).
    pub fn parecido(&self, o: &Estilo) -> bool {
        self.fuente == o.fuente && self.modo == o.modo && self.relleno == o.relleno && self.contorno == o.contorno && self.efecto == o.efecto
    }
}

#[derive(Debug, Clone)]
pub struct Glifo {
    pub bytes: Vec<u8>,
    pub texto: Option<String>,
    /// De la unidad de la letra (1 = tamaño de la fuente) a la página.
    pub m: Matriz,
    /// Avance de la letra sola, en milésimas.
    pub ancho: f64,
    /// Avance total en la página, con el espaciado incluido.
    pub avance: f64,
    pub estilo: Rc<Estilo>,
    /// Se puede mover a un campo: se sabe leer, es visible y no forma parte de un recorte.
    pub apto: bool,
}

impl Glifo {
    pub fn origen(&self) -> (f64, f64) {
        (self.m.0[4], self.m.0[5])
    }
    /// Tamaño real en la página, en puntos.
    pub fn cuerpo(&self) -> f64 {
        self.m.0[2].hypot(self.m.0[3])
    }
    /// El centro aproximado de la letra en la página.
    pub fn centro(&self) -> (f64, f64) {
        self.m.punto(self.ancho / 2000.0, 0.3)
    }
}

/// Un rectángulo o una línea recta que la página dibuja suelto. Interesan los subrayados.
pub struct Trazo {
    pub caja: Caja,
    pub color: Color,
    /// Es una línea y no un rectángulo relleno: PDFium redondea su grosor de otra forma.
    pub linea: bool,
    flujo: usize,
    /// Las órdenes que lo dibujan, de la primera a la última.
    ordenes: (usize, usize),
}

enum Trozo {
    /// Un ajuste de posición de `TJ`, en milésimas.
    Salto(f64),
    Letra(usize),
}

struct Uso {
    orden: usize,
    /// El flujo del dibujo que se repite aquí.
    flujo: usize,
    id: ObjectId,
    nombre: Vec<u8>,
}

/// Las órdenes de la página o de uno de sus dibujos reutilizables (Form XObject), una vez por cada uso.
struct Flujo {
    ordenes: Vec<Operation>,
    recursos: Dictionary,
    /// Diccionario del XObject; la página no tiene.
    dict: Option<Dictionary>,
    textos: HashMap<usize, Vec<Trozo>>,
    usos: Vec<Uso>,
}

/// Un espacio de color elegido con `cs`.
#[derive(Clone)]
enum Espacio {
    /// Con uno, tres o cuatro componentes, equivalentes a gris, RGB o CMYK.
    Conocido(usize),
    Otro(Vec<u8>),
}

impl Espacio {
    fn color(&self, o: &Operation, n: &[f64]) -> Color {
        match self {
            Espacio::Conocido(c) if n.len() == *c => Color::Simple(n.to_vec()),
            Espacio::Conocido(_) => Color::Simple(Color::NEGRO.to_vec()),
            Espacio::Otro(nombre) => Color::Otro([nombre, &b" "[..], &Content { operations: vec![o.clone()] }.encode().unwrap_or_default()].concat()),
        }
    }

    /// El color con el que empieza.
    fn inicial(&self) -> Color {
        match self {
            Espacio::Conocido(4) => Color::Simple(vec![0.0, 0.0, 0.0, 1.0]),
            Espacio::Conocido(c) => Color::Simple(vec![0.0; *c]),
            Espacio::Otro(nombre) => Color::Otro(nombre.clone()),
        }
    }
}

#[derive(Clone)]
struct Estado {
    ctm: Matriz,
    recorte: Caja,
    fuente: Option<usize>,
    tamano: f64,
    entre_letras: f64,
    entre_palabras: f64,
    escala: f64,
    interlinea: f64,
    elevacion: f64,
    modo: i64,
    relleno: Color,
    espacio: Espacio,
    contorno: Color,
    espacio_contorno: Espacio,
    grosor: f64,
    efecto: Efecto,
    /// Se dibuja a través de una máscara: su texto no se toca.
    mascara: bool,
    /// Relleno con un patrón: depende de dónde se dibuja, así que su texto no se toca.
    patron: bool,
}

/// Una página interpretada.
pub struct Interpretado {
    pub glifos: Vec<Glifo>,
    pub fuentes: Vec<Fuente>,
    pub trazos: Vec<Trazo>,
    /// Lados verticales de los recuadros y rayas que se ven: `(x, abajo, arriba)`.
    pub bordes: Vec<(f64, f64, f64)>,
    flujos: Vec<Flujo>,
}

/// Lo que se deja interpretar por página, para que un PDF hecho a propósito no se coma la memoria.
const MAX_ORDENES: usize = 3_000_000;
const MAX_ANIDADOS: usize = 12;
const MAX_BORDES: usize = 20_000;
/// Alto mínimo de un lado para que cuente como pared, en puntos: descarta los trocitos de un dibujo.
const ALTO_DE_BORDE: f64 = 5.0;

struct Lector<'a> {
    doc: &'a Document,
    sal: Interpretado,
    fuentes: HashMap<String, usize>,
    estilo: Option<Rc<Estilo>>,
    ordenes: usize,
}

pub fn interpretar(doc: &Document, pagina: ObjectId) -> Option<Interpretado> {
    let contenido = doc.get_page_content_with_limit(pagina, crate::codigos::MAX_FLUJO).ok()?;
    let mut l = Lector {
        doc,
        sal: Interpretado { glifos: Vec::new(), fuentes: Vec::new(), trazos: Vec::new(), bordes: Vec::new(), flujos: Vec::new() },
        fuentes: HashMap::new(),
        estilo: None,
        ordenes: 0,
    };
    let e = Estado {
        ctm: Matriz::IGUAL,
        recorte: [f64::MIN, f64::MIN, f64::MAX, f64::MAX],
        fuente: None,
        tamano: 0.0,
        entre_letras: 0.0,
        entre_palabras: 0.0,
        escala: 1.0,
        interlinea: 0.0,
        elevacion: 0.0,
        modo: 0,
        relleno: Color::Simple(Color::NEGRO.to_vec()),
        espacio: Espacio::Conocido(1),
        contorno: Color::Simple(Color::NEGRO.to_vec()),
        espacio_contorno: Espacio::Conocido(1),
        grosor: 1.0,
        efecto: Efecto { alfa: 1.0, alfa_contorno: 1.0, mezcla: String::new() },
        mascara: false,
        patron: false,
    };
    l.flujo(&contenido, recursos_de(doc, pagina), None, e, &mut Vec::new())?;
    Some(l.sal)
}

/// Los recursos de la página: los suyos o los del primer antecesor que los tenga.
fn recursos_de(doc: &Document, pagina: ObjectId) -> Dictionary {
    let mut d = doc.get_dictionary(pagina).ok();
    for _ in 0..50 {
        let Some(p) = d else { break };
        if let Some(r) = p.get(b"Resources").ok().and_then(|o| diccionario(doc, o)) {
            return r.clone();
        }
        d = p.get(b"Parent").ok().and_then(|o| diccionario(doc, o));
    }
    Dictionary::new()
}

impl Lector<'_> {
    fn recurso(&self, r: &Dictionary, tipo: &str, nombre: &[u8]) -> Option<Object> {
        diccionario(self.doc, r.get(tipo.as_bytes()).ok()?)?.get(nombre).ok().cloned()
    }

    /// El espacio de color con ese nombre, sea de los de siempre o de los recursos de la página.
    fn espacio(&self, recursos: &Dictionary, nombre: &[u8]) -> Espacio {
        let otro = Espacio::Otro(nombre.to_vec());
        match nombre {
            b"DeviceGray" | b"G" => return Espacio::Conocido(1),
            b"DeviceRGB" | b"RGB" => return Espacio::Conocido(3),
            b"DeviceCMYK" | b"CMYK" => return Espacio::Conocido(4),
            _ => {}
        }
        let Some(o) = self.recurso(recursos, "ColorSpace", nombre) else { return otro };
        match self.doc.dereference(&o).map(|(_, o)| o) {
            Ok(Object::Name(n)) if n != nombre && n != b"Pattern" => self.espacio(&Dictionary::new(), n),
            Ok(Object::Array(v)) => match v.first().and_then(|x| x.as_name().ok()) {
                Some(b"CalGray") => Espacio::Conocido(1),
                Some(b"CalRGB") => Espacio::Conocido(3),
                Some(b"ICCBased") => match v.get(1).and_then(|x| diccionario(self.doc, x)).and_then(|d| numero(self.doc, d.get(b"N").ok()?)) {
                    Some(n @ (1.0 | 3.0 | 4.0)) => Espacio::Conocido(n as usize),
                    _ => otro,
                },
                _ => otro,
            },
            _ => otro,
        }
    }

    /// Lo que cambia una orden `gs`.
    fn estado_grafico(&mut self, d: &Dictionary, e: &mut Estado) {
        if let Some([f, t]) = d.get(b"Font").ok().and_then(|x| x.as_array().ok()).map(Vec::as_slice) {
            (e.fuente, e.tamano) = (Some(self.fuente(f)), numero(self.doc, t).unwrap_or(0.0));
        }
        let dato = |k: &[u8]| d.get(k).ok().and_then(|o| numero(self.doc, o));
        e.efecto.alfa = dato(b"ca").unwrap_or(e.efecto.alfa);
        e.efecto.alfa_contorno = dato(b"CA").unwrap_or(e.efecto.alfa_contorno);
        e.grosor = dato(b"LW").unwrap_or(e.grosor);
        if let Ok(m) = d.get(b"SMask") {
            e.mascara = m.as_name().ok() != Some(b"None");
        }
        if let Ok(m) = d.get(b"BM") {
            let primero = m.as_array().ok().and_then(|v| v.first()).unwrap_or(m);
            let m = primero.as_name().map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
            e.efecto.mezcla = if matches!(m.as_str(), "Normal" | "Compatible") { String::new() } else { m };
        }
    }

    fn fuente(&mut self, objeto: &Object) -> usize {
        let clave = format!("{objeto:?}");
        if let Some(&i) = self.fuentes.get(&clave) {
            return i;
        }
        self.sal.fuentes.push(Fuente::leer(self.doc, objeto));
        self.fuentes.insert(clave, self.sal.fuentes.len() - 1);
        self.sal.fuentes.len() - 1
    }

    /// Interpreta un flujo de órdenes y devuelve su índice. `None` si no se entiende o supera los límites.
    fn flujo(&mut self, contenido: &[u8], recursos: Dictionary, dict: Option<Dictionary>, inicial: Estado, camino: &mut Vec<ObjectId>) -> Option<usize> {
        let ordenes = Content::decode(contenido).ok()?.operations;
        self.ordenes += ordenes.len();
        if self.ordenes > MAX_ORDENES {
            return None;
        }
        let aqui = self.sal.flujos.len();
        self.sal.flujos.push(Flujo { ordenes: Vec::new(), recursos: Dictionary::new(), dict, textos: HashMap::new(), usos: Vec::new() });
        let (mut textos, mut usos) = (HashMap::new(), Vec::new());

        let mut e = inicial;
        let mut pila: Vec<Estado> = Vec::new();
        let (mut tm, mut tlm) = (Matriz::IGUAL, Matriz::IGUAL);
        // Tras un texto que no se sabe medir, la posición se pierde hasta la siguiente orden que la fija
        let mut perdido = false;
        let mut trazo: Vec<(f64, f64)> = Vec::new();
        let mut recortar = false;
        // Lados verticales del trazo que se está haciendo, y dónde va el lápiz
        let (mut lados, mut lapiz): (Vec<(f64, f64, f64)>, _) = (Vec::new(), (0.0, 0.0));
        // Dónde empieza el trazo y si es un solo rectángulo o una sola línea
        let (mut desde, mut piezas) = (None, (0, 0));

        for (i, o) in ordenes.iter().enumerate() {
            let n: Vec<f64> = o.operands.iter().filter_map(|x| numero(self.doc, x)).collect();
            let nombre_op = o.operands.last().and_then(|x| x.as_name().ok());
            match o.operator.as_str() {
                "re" => piezas.0 += 1,
                "m" | "l" | "c" | "v" | "y" | "h" => piezas.1 += 1,
                _ => {}
            }
            if matches!(o.operator.as_str(), "re" | "m") && desde.is_none() {
                desde = Some(i);
            }
            match (o.operator.as_str(), n.as_slice()) {
                ("q", _) if pila.len() < 1000 => pila.push(e.clone()),
                ("Q", _) => e = pila.pop().unwrap_or(e),
                ("cm", &[a, b, c, d, x, y]) => e.ctm = Matriz([a, b, c, d, x, y]).por(e.ctm),

                // Trazos: solo interesa la zona que ocupan cuando recortan
                ("m" | "l", &[x, y]) => {
                    let p = e.ctm.punto(x, y);
                    if o.operator == "l" {
                        lados.extend(lado(lapiz, p));
                    }
                    lapiz = p;
                    trazo.push(p);
                }
                ("c", &[a, b, c, d, x, y]) => trazo.extend([e.ctm.punto(a, b), e.ctm.punto(c, d), e.ctm.punto(x, y)]),
                ("v" | "y", &[a, b, x, y]) => trazo.extend([e.ctm.punto(a, b), e.ctm.punto(x, y)]),
                ("re", &[x, y, w, h]) => {
                    let v = esquinas(&[x, y, x + w, y + h], e.ctm);
                    lados.extend((0..4).filter_map(|i| lado(v[i], v[(i + 1) % 4])));
                    trazo.extend(v);
                }
                ("W" | "W*", _) => recortar = true,
                ("n" | "f" | "F" | "f*" | "S" | "s" | "B" | "B*" | "b" | "b*", _) => {
                    let forma = std::mem::take(&mut piezas);
                    let paredes = std::mem::take(&mut lados);
                    let relleno = matches!(o.operator.as_str(), "f" | "F" | "f*") && blanco(&e.relleno);
                    if o.operator != "n" && !relleno && self.sal.bordes.len() < MAX_BORDES {
                        let r = e.recorte;
                        self.sal.bordes.extend(paredes.into_iter().filter(|b| r[0] - 1.0 <= b.0 && b.0 <= r[2] + 1.0 && b.1 < r[3] && b.2 > r[1]));
                    }
                    if let Some(desde) = desde.take()
                        && !recortar
                        && trazo.len() <= 4
                        && ((forma == (1, 0) && matches!(o.operator.as_str(), "f" | "F" | "f*")) || (forma == (0, 2) && o.operator == "S"))
                    {
                        let mut caja = caja_de(&trazo);
                        let color = if o.operator == "S" {
                            let medio = e.grosor * e.ctm.determinante().abs().sqrt() / 2.0;
                            (caja[1], caja[3]) = (caja[1] - medio, caja[3] + medio);
                            e.contorno.clone()
                        } else {
                            e.relleno.clone()
                        };
                        self.sal.trazos.push(Trazo { caja, color, linea: o.operator == "S", flujo: aqui, ordenes: (desde, i) });
                    }
                    if std::mem::take(&mut recortar) {
                        let c = caja_de(&trazo);
                        e.recorte = [e.recorte[0].max(c[0]), e.recorte[1].max(c[1]), e.recorte[2].min(c[2]), e.recorte[3].min(c[3])];
                    }
                    trazo.clear();
                }

                // Aspecto
                ("g" | "rg" | "k", v) => {
                    (e.espacio, e.relleno) = (Espacio::Conocido(v.len()), Color::Simple(v.to_vec()));
                    e.patron = false;
                }
                ("G" | "RG" | "K", v) => (e.espacio_contorno, e.contorno) = (Espacio::Conocido(v.len()), Color::Simple(v.to_vec())),
                ("cs", _) => {
                    e.patron = nombre_op == Some(b"Pattern");
                    e.espacio = self.espacio(&recursos, nombre_op.unwrap_or_default());
                    e.relleno = e.espacio.inicial();
                }
                ("CS", _) => {
                    e.espacio_contorno = self.espacio(&recursos, nombre_op.unwrap_or_default());
                    e.contorno = e.espacio_contorno.inicial();
                }
                ("sc" | "scn", v) => {
                    e.patron |= nombre_op.is_some();
                    e.relleno = e.espacio.color(o, v);
                }
                ("SC" | "SCN", v) => e.contorno = e.espacio_contorno.color(o, v),
                ("w", &[v]) => e.grosor = v,
                ("gs", _) => {
                    let g = nombre_op.and_then(|n| self.recurso(&recursos, "ExtGState", n));
                    if let Some(d) = g.as_ref().and_then(|g| diccionario(self.doc, g)).cloned() {
                        self.estado_grafico(&d, &mut e);
                    }
                }

                // Estado del texto
                ("Tc", &[v]) => e.entre_letras = v,
                ("Tw", &[v]) => e.entre_palabras = v,
                ("Tz", &[v]) => e.escala = v / 100.0,
                ("TL", &[v]) => e.interlinea = v,
                ("Ts", &[v]) => e.elevacion = v,
                ("Tr", &[v]) => e.modo = v as i64,
                ("Tf", &[t]) => {
                    let f = o.operands.first().and_then(|x| x.as_name().ok()).and_then(|n| self.recurso(&recursos, "Font", n));
                    (e.fuente, e.tamano) = (f.map(|f| self.fuente(&f)), t);
                }

                // Posición del texto
                ("BT", _) => {
                    (tm, tlm) = (Matriz::IGUAL, Matriz::IGUAL);
                    perdido = false;
                }
                ("Tm", &[a, b, c, d, x, y]) => {
                    tlm = Matriz([a, b, c, d, x, y]);
                    (tm, perdido) = (tlm, false);
                }
                ("Td" | "TD", &[x, y]) => {
                    if o.operator == "TD" {
                        e.interlinea = -y;
                    }
                    tlm = Matriz([1.0, 0.0, 0.0, 1.0, x, y]).por(tlm);
                    (tm, perdido) = (tlm, false);
                }
                ("T*", _) => {
                    tlm = Matriz([1.0, 0.0, 0.0, 1.0, 0.0, -e.interlinea]).por(tlm);
                    (tm, perdido) = (tlm, false);
                }

                ("Tj" | "TJ" | "'" | "\"", _) => {
                    if o.operator == "\"" && n.len() == 2 {
                        (e.entre_palabras, e.entre_letras) = (n[0], n[1]);
                    }
                    if o.operator == "'" || o.operator == "\"" {
                        tlm = Matriz([1.0, 0.0, 0.0, 1.0, 0.0, -e.interlinea]).por(tlm);
                        (tm, perdido) = (tlm, false);
                    }
                    let trozos = self.texto(o, &e, &mut tm, &mut perdido);
                    textos.insert(i, trozos);
                }

                ("Do", _) => {
                    let Some(nombre) = nombre_op else { continue };
                    let Some(id) = self.recurso(&recursos, "XObject", nombre).and_then(|o| o.as_reference().ok()) else { continue };
                    if nombre.starts_with(crate::limpiar::FIRMA.as_bytes()) || camino.len() >= MAX_ANIDADOS || camino.contains(&id) {
                        continue;
                    }
                    let Ok(s) = self.doc.get_object(id).and_then(Object::as_stream) else { continue };
                    if s.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Form") {
                        continue;
                    }
                    let mut dentro = e.clone();
                    if let Some(&[a, b, c, d, x, y]) = numeros(self.doc, &s.dict, b"Matrix").as_deref() {
                        dentro.ctm = Matriz([a, b, c, d, x, y]).por(dentro.ctm);
                    }
                    if let Some(&[a, b, c, d]) = numeros(self.doc, &s.dict, b"BBox").as_deref() {
                        let z = caja_de(&esquinas(&[a, b, c, d], dentro.ctm));
                        let r = dentro.recorte;
                        dentro.recorte = [r[0].max(z[0]), r[1].max(z[1]), r[2].min(z[2]), r[3].min(z[3])];
                    }
                    let propios = s.dict.get(b"Resources").ok().and_then(|o| diccionario(self.doc, o)).unwrap_or(&recursos).clone();
                    camino.push(id);
                    let hecho = self.flujo(&descomprimir(s), propios, Some(s.dict.clone()), dentro, camino);
                    camino.pop();
                    // Si un dibujo no se entiende se deja como está, salvo que se haya llegado al límite
                    match hecho {
                        Some(flujo) => usos.push(Uso { orden: i, flujo, id, nombre: nombre.to_vec() }),
                        None if self.ordenes > MAX_ORDENES => return None,
                        None => {}
                    }
                }
                _ => {}
            }
        }
        let f = &mut self.sal.flujos[aqui];
        (f.ordenes, f.recursos, f.textos, f.usos) = (ordenes, recursos, textos, usos);
        Some(aqui)
    }

    fn texto(&mut self, o: &Operation, e: &Estado, tm: &mut Matriz, perdido: &mut bool) -> Vec<Trozo> {
        let mut trozos = Vec::new();
        let Some(f) = e.fuente else {
            *perdido = true;
            return trozos;
        };
        let partes: Vec<&Object> = match o.operands.last() {
            Some(Object::Array(v)) => v.iter().collect(),
            Some(t) => vec![t],
            None => return trozos,
        };
        let estilo = self.estilo(f, e);
        let legible = self.sal.fuentes[f].traba.is_none();
        for p in partes {
            match p {
                Object::String(t, _) => {
                    let codigos: Vec<Codigo> = self.sal.fuentes[f].partir(t);
                    for c in codigos {
                        let espaciado = e.entre_letras + if c.espacio { e.entre_palabras } else { 0.0 };
                        let tx = (c.ancho / 1000.0 * e.tamano + espaciado) * e.escala;
                        let m = Matriz([e.tamano * e.escala, 0.0, 0.0, e.tamano, 0.0, e.elevacion]).por(*tm).por(e.ctm);
                        let lineal = Matriz([tx, 0.0, 0.0, 1.0, 0.0, 0.0]).por(*tm).por(e.ctm);
                        let g = Glifo {
                            bytes: c.bytes,
                            texto: c.unicode,
                            m,
                            ancho: c.ancho,
                            avance: lineal.0[0].hypot(lineal.0[1]) * tx.signum(),
                            estilo: estilo.clone(),
                            apto: legible && !*perdido && !e.patron && !e.mascara && matches!(e.modo, 0..=2) && e.tamano != 0.0,
                        };
                        let g = Glifo { apto: g.apto && dentro(&e.recorte, g.centro()), ..g };
                        trozos.push(Trozo::Letra(self.sal.glifos.len()));
                        self.sal.glifos.push(g);
                        *tm = Matriz([1.0, 0.0, 0.0, 1.0, tx, 0.0]).por(*tm);
                    }
                    *perdido |= !legible;
                }
                otro => {
                    if let Some(s) = numero(self.doc, otro) {
                        trozos.push(Trozo::Salto(s));
                        *tm = Matriz([1.0, 0.0, 0.0, 1.0, -s / 1000.0 * e.tamano * e.escala, 0.0]).por(*tm);
                    }
                }
            }
        }
        trozos
    }

    fn estilo(&mut self, fuente: usize, e: &Estado) -> Rc<Estilo> {
        // El grosor va en la escala de la página, no en la de la letra
        let escala = e.ctm.determinante().abs().sqrt();
        let contorno = matches!(e.modo, 1 | 2).then(|| (e.contorno.clone(), e.grosor * escala));
        let nuevo = Estilo { fuente, tamano: e.tamano, modo: e.modo, relleno: e.relleno.clone(), contorno, efecto: e.efecto.clone() };
        // Casi siempre es el mismo que el de la orden anterior
        match &self.estilo {
            Some(v) if **v == nuevo => v.clone(),
            _ => self.estilo.insert(Rc::new(nuevo)).clone(),
        }
    }
}

/// La orden que abre un trozo marcado, sin el texto que repita. Puede estar en ella o en los recursos.
fn sin_marca(doc: &Document, o: &Operation, recursos: &mut Dictionary, copiados: &mut Copiados) -> Operation {
    let mut o = o.clone();
    match o.operands.get_mut(1) {
        Some(Object::Dictionary(d)) => {
            if let Some(limpio) = marca_sin_texto(d) {
                *d = limpio;
            }
        }
        Some(Object::Name(n)) => {
            let marcas = recursos.get(b"Properties").ok().and_then(|o| diccionario(doc, o));
            copiados.marcas.extend(marcas.and_then(|m| m.get(n).ok()?.as_reference().ok()));
            if let Some(limpio) = marcas.and_then(|m| marca_sin_texto(diccionario(doc, m.get(n).ok()?)?)) {
                let mut marcas = marcas.cloned().unwrap_or_default();
                marcas.set(n.clone(), limpio);
                recursos.set("Properties", marcas);
            }
        }
        _ => {}
    }
    o
}

impl Interpretado {
    /// Escribe la página sin las letras `quitar` ni los trazos `sin_trazos`. Los dibujos reutilizables que las contienen se copian, para no
    /// cambiar los demás sitios donde se usan.
    pub fn reescribir(&self, doc: &mut Document, pagina: ObjectId, quitar: &HashSet<usize>, sin_trazos: &HashSet<usize>, copiados: &mut Copiados) -> lopdf::Result<()> {
        let Some((contenido, recursos)) = self.flujo_sin(doc, 0, quitar, sin_trazos, copiados)? else { return Ok(()) };
        let mut s = Stream::new(Dictionary::new(), contenido);
        let _ = s.compress();
        let s = doc.add_object(s);
        let p = doc.get_dictionary_mut(pagina)?;
        p.set("Contents", s);
        p.set("Resources", recursos);
        Ok(())
    }

    /// El flujo sin esas letras y sus recursos, o `None` si no contiene ninguna.
    fn flujo_sin(&self, doc: &mut Document, i: usize, quitar: &HashSet<usize>, sin_trazos: &HashSet<usize>, copiados: &mut Copiados) -> lopdf::Result<Option<(Vec<u8>, Dictionary)>> {
        let f = &self.flujos[i];
        let mut recursos = f.recursos.clone();
        let mut nuevos: HashMap<usize, Vec<u8>> = HashMap::new();
        for u in &f.usos {
            let Some((contenido, propios)) = self.flujo_sin(doc, u.flujo, quitar, sin_trazos, copiados)? else { continue };
            let mut dict = self.flujos[u.flujo].dict.clone().unwrap_or_default();
            for k in [&b"Filter"[..], b"DecodeParms", b"Length"] {
                dict.remove(k);
            }
            dict.set("Resources", propios);
            let mut s = Stream::new(dict, contenido);
            let _ = s.compress();
            let id = doc.add_object(s);
            copiados.originales.insert(u.id);
            copiados.copias.push(id);
            let mut dibujos = recursos.get(b"XObject").ok().and_then(|o| diccionario(doc, o)).cloned().unwrap_or_default();
            let nombre = (0..).map(|n| format!("{}_{n}", String::from_utf8_lossy(&u.nombre)).into_bytes()).find(|n| !dibujos.has(n)).unwrap_or_default();
            dibujos.set(nombre.clone(), id);
            recursos.set("XObject", dibujos);
            nuevos.insert(u.orden, nombre);
        }
        let cambia = |t: &Trozo| matches!(t, Trozo::Letra(g) if quitar.contains(g));
        let fuera: Vec<(usize, usize)> = sin_trazos.iter().map(|&t| &self.trazos[t]).filter(|t| t.flujo == i).map(|t| t.ordenes).collect();
        for (_, o) in f.ordenes.iter().enumerate().filter(|(k, o)| o.operator == "Do" && !nuevos.contains_key(k)) {
            let dibujos = f.recursos.get(b"XObject").ok().and_then(|o| diccionario(doc, o));
            copiados.en_uso.extend(o.operands.first().and_then(|n| dibujos?.get(n.as_name().ok()?).ok()?.as_reference().ok()));
        }
        if nuevos.is_empty() && fuera.is_empty() && !f.textos.values().flatten().any(cambia) {
            return Ok(None);
        }
        // Los trozos marcados de los que se quita texto: la marca puede repetirlo
        let (mut abiertos, mut marcas) = (Vec::new(), HashSet::new());
        for (k, o) in f.ordenes.iter().enumerate() {
            match o.operator.as_str() {
                "BMC" | "BDC" => abiertos.push(k),
                "EMC" => drop(abiertos.pop()),
                _ if nuevos.contains_key(&k) || f.textos.get(&k).is_some_and(|t| t.iter().any(cambia)) => marcas.extend(abiertos.iter().copied()),
                _ => {}
            }
        }
        let mut sal = Vec::with_capacity(f.ordenes.len());
        for (k, o) in f.ordenes.iter().enumerate() {
            if fuera.iter().any(|&(a, b)| (a..=b).contains(&k)) {
                continue;
            }
            if let Some(n) = nuevos.get(&k) {
                sal.push(Operation::new("Do", vec![Object::Name(n.clone())]));
                continue;
            }
            match f.textos.get(&k) {
                Some(t) if t.iter().any(cambia) => self.texto_sin(o, t, quitar, &mut sal),
                _ => sal.push(if marcas.contains(&k) { sin_marca(doc, o, &mut recursos, copiados) } else { o.clone() }),
            }
        }
        Ok(Some((Content { operations: sal }.encode()?, recursos)))
    }

    /// Una orden de texto sin algunas letras: en su lugar va un salto que ocupa lo mismo.
    fn texto_sin(&self, o: &Operation, trozos: &[Trozo], quitar: &HashSet<usize>, sal: &mut Vec<Operation>) {
        // ' y " son «cambia de línea y escribe»: se separan en sus partes
        if o.operator == "\""
            && let [palabras, letras, _] = o.operands.as_slice()
        {
            sal.push(Operation::new("Tw", vec![palabras.clone()]));
            sal.push(Operation::new("Tc", vec![letras.clone()]));
        }
        if o.operator == "'" || o.operator == "\"" {
            sal.push(Operation::new("T*", vec![]));
        }
        let mut partes: Vec<Object> = Vec::new();
        let (mut letras, mut salto) = (Vec::new(), 0.0f64);
        for t in trozos {
            match t {
                Trozo::Letra(g) if !quitar.contains(g) => {
                    if salto != 0.0 {
                        partes.push(Object::Real(std::mem::take(&mut salto)));
                    }
                    letras.extend(&self.glifos[*g].bytes);
                }
                _ => {
                    if !letras.is_empty() {
                        partes.push(Object::String(std::mem::take(&mut letras), StringFormat::Hexadecimal));
                    }
                    salto += match t {
                        Trozo::Salto(s) => *s,
                        Trozo::Letra(g) => -self.avance_en_milesimas(*g),
                    };
                }
            }
        }
        if !letras.is_empty() {
            partes.push(Object::String(letras, StringFormat::Hexadecimal));
        }
        if salto != 0.0 {
            partes.push(Object::Real(salto));
        }
        sal.push(Operation::new("TJ", vec![Object::Array(partes)]));
    }

    /// Lo que avanza la letra, espaciado incluido, en la unidad de los saltos de `TJ`.
    fn avance_en_milesimas(&self, g: usize) -> f64 {
        let g = &self.glifos[g];
        let em = g.m.0[0].hypot(g.m.0[1]);
        if em == 0.0 { g.ancho } else { g.avance / em * 1000.0 * g.estilo.tamano.signum() }
    }
}
