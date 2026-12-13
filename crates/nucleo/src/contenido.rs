//! Las órdenes de dibujo de una página: dónde cae cada letra, con qué aspecto, y cómo quitar unas cuantas sin mover
//! nada de lo demás.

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

/// Un recurso con nombre (espacio de color, estado gráfico…) que hace falta para repetir el aspecto de una letra.
#[derive(Debug, Clone, PartialEq)]
pub struct Recurso {
    pub tipo: &'static str,
    pub nombre: Vec<u8>,
    pub objeto: Object,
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
    /// Órdenes de color de relleno, tal cual.
    pub relleno: Vec<u8>,
    /// Órdenes de contorno (color y grosor), solo si el modo lo usa.
    pub contorno: Vec<u8>,
    /// Órdenes `gs` que le afectan (transparencia…).
    pub estados: Vec<u8>,
    pub recursos: Vec<Recurso>,
}

impl Estilo {
    /// Se ve igual, aunque esté escrito de otra forma (el tamaño se compara aparte, ya en la página).
    pub fn parecido(&self, o: &Estilo) -> bool {
        self.fuente == o.fuente && self.modo == o.modo && self.relleno == o.relleno && self.contorno == o.contorno && self.estados == o.estados && self.recursos == o.recursos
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

enum Trozo {
    /// Un ajuste de posición de `TJ`, en milésimas.
    Salto(f64),
    Letra(usize),
}

struct Uso {
    orden: usize,
    /// El flujo del dibujo que se repite aquí.
    flujo: usize,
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

/// Un color: las órdenes que eligen su espacio y su valor, ya escritas, y los recursos que usan.
#[derive(Clone, Default)]
struct Color {
    espacio: Vec<u8>,
    valor: Vec<u8>,
    recursos: Vec<Recurso>,
}

impl Color {
    fn ordenes(&self) -> Vec<u8> {
        [&self.espacio[..], &self.valor].concat()
    }
}

/// Una orden como texto del PDF, con un salto de línea detrás.
fn escrita(o: &Operation) -> Vec<u8> {
    let mut b = Content { operations: vec![o.clone()] }.encode().unwrap_or_default();
    b.push(b'\n');
    b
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
    contorno: Color,
    grosor: Vec<u8>,
    estados: Vec<(Vec<u8>, Recurso)>,
    /// Relleno con un patrón: depende de dónde se dibuja, así que su texto no se toca.
    patron: bool,
}

/// Una página interpretada.
pub struct Interpretado {
    pub glifos: Vec<Glifo>,
    pub fuentes: Vec<Fuente>,
    flujos: Vec<Flujo>,
}

/// Lo que se deja interpretar por página, para que un PDF hecho a propósito no se coma la memoria.
const MAX_ORDENES: usize = 3_000_000;
const MAX_ANIDADOS: usize = 12;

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
        sal: Interpretado { glifos: Vec::new(), fuentes: Vec::new(), flujos: Vec::new() },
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
        relleno: Default::default(),
        contorno: Default::default(),
        grosor: Vec::new(),
        estados: Vec::new(),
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
    fn recurso(&self, r: &Dictionary, tipo: &'static str, nombre: &[u8]) -> Option<Recurso> {
        let d = diccionario(self.doc, r.get(tipo.as_bytes()).ok()?)?;
        Some(Recurso { tipo, nombre: nombre.to_vec(), objeto: d.get(nombre).ok()?.clone() })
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

        for (i, o) in ordenes.iter().enumerate() {
            let n: Vec<f64> = o.operands.iter().filter_map(|x| numero(self.doc, x)).collect();
            let nombre_op = o.operands.last().and_then(|x| x.as_name().ok());
            match (o.operator.as_str(), n.as_slice()) {
                ("q", _) if pila.len() < 1000 => pila.push(e.clone()),
                ("Q", _) => e = pila.pop().unwrap_or(e),
                ("cm", &[a, b, c, d, x, y]) => e.ctm = Matriz([a, b, c, d, x, y]).por(e.ctm),

                // Trazos: solo interesa la zona que ocupan cuando recortan
                ("m" | "l", &[x, y]) => trazo.push(e.ctm.punto(x, y)),
                ("c", &[a, b, c, d, x, y]) => trazo.extend([e.ctm.punto(a, b), e.ctm.punto(c, d), e.ctm.punto(x, y)]),
                ("v" | "y", &[a, b, x, y]) => trazo.extend([e.ctm.punto(a, b), e.ctm.punto(x, y)]),
                ("re", &[x, y, w, h]) => trazo.extend(esquinas(&[x, y, x + w, y + h], e.ctm)),
                ("W" | "W*", _) => recortar = true,
                ("n" | "f" | "F" | "f*" | "S" | "s" | "B" | "B*" | "b" | "b*", _) => {
                    if std::mem::take(&mut recortar) {
                        let c = caja_de(&trazo);
                        e.recorte = [e.recorte[0].max(c[0]), e.recorte[1].max(c[1]), e.recorte[2].min(c[2]), e.recorte[3].min(c[3])];
                    }
                    trazo.clear();
                }

                // Aspecto
                ("g" | "rg" | "k", _) => {
                    e.relleno = Color { valor: escrita(o), ..Color::default() };
                    e.patron = false;
                }
                ("G" | "RG" | "K", _) => e.contorno = Color { valor: escrita(o), ..Color::default() },
                ("cs", _) => {
                    let r = nombre_op.and_then(|n| self.recurso(&recursos, "ColorSpace", n));
                    e.patron = nombre_op == Some(b"Pattern");
                    e.relleno = Color { espacio: escrita(o), valor: Vec::new(), recursos: r.into_iter().collect() };
                }
                ("CS", _) => {
                    let r = nombre_op.and_then(|n| self.recurso(&recursos, "ColorSpace", n));
                    e.contorno = Color { espacio: escrita(o), valor: Vec::new(), recursos: r.into_iter().collect() };
                }
                ("sc" | "scn", _) => {
                    e.patron |= nombre_op.is_some();
                    e.relleno.valor = escrita(o);
                }
                ("SC" | "SCN", _) => e.contorno.valor = escrita(o),
                ("w", _) => e.grosor = escrita(o),
                ("gs", _) => {
                    if let Some(r) = nombre_op.and_then(|n| self.recurso(&recursos, "ExtGState", n)) {
                        if let Some(d) = diccionario(self.doc, &r.objeto)
                            && let Some([f, t]) = d.get(b"Font").ok().and_then(|x| x.as_array().ok()).map(Vec::as_slice)
                        {
                            (e.fuente, e.tamano) = (Some(self.fuente(f)), numero(self.doc, t).unwrap_or(0.0));
                        }
                        e.estados.retain(|(_, x)| *x != r);
                        e.estados.push((escrita(o), r));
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
                    (e.fuente, e.tamano) = (f.map(|r| self.fuente(&r.objeto)), t);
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
                    let Some(r) = nombre_op.and_then(|n| self.recurso(&recursos, "XObject", n)) else { continue };
                    let Ok(id) = r.objeto.as_reference() else { continue };
                    if r.nombre.starts_with(crate::limpiar::FIRMA.as_bytes()) || camino.len() >= MAX_ANIDADOS || camino.contains(&id) {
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
                        Some(flujo) => usos.push(Uso { orden: i, flujo, nombre: r.nombre }),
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
                            apto: legible && !*perdido && !e.patron && matches!(e.modo, 0..=2) && e.tamano != 0.0,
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
        let mut recursos = e.relleno.recursos.clone();
        let mut contorno = Vec::new();
        if matches!(e.modo, 1 | 2) {
            contorno = [e.contorno.ordenes(), e.grosor.clone()].concat();
            recursos.extend(e.contorno.recursos.iter().cloned());
        }
        recursos.extend(e.estados.iter().map(|(_, r)| r.clone()));
        let nuevo = Estilo {
            fuente,
            tamano: e.tamano,
            modo: e.modo,
            relleno: e.relleno.ordenes(),
            contorno,
            estados: e.estados.iter().flat_map(|(o, _)| o.clone()).collect(),
            recursos,
        };
        // Casi siempre es el mismo que el de la orden anterior
        match &self.estilo {
            Some(v) if **v == nuevo => v.clone(),
            _ => self.estilo.insert(Rc::new(nuevo)).clone(),
        }
    }
}

impl Interpretado {
    /// Escribe la página sin las letras `quitar`. Los dibujos reutilizables que las contienen se copian, para no
    /// cambiar los demás sitios donde se usan.
    pub fn reescribir(&self, doc: &mut Document, pagina: ObjectId, quitar: &HashSet<usize>) -> lopdf::Result<()> {
        let Some((contenido, recursos)) = self.flujo_sin(doc, 0, quitar)? else { return Ok(()) };
        let mut s = Stream::new(Dictionary::new(), contenido);
        let _ = s.compress();
        let s = doc.add_object(s);
        let p = doc.get_dictionary_mut(pagina)?;
        p.set("Contents", s);
        p.set("Resources", recursos);
        Ok(())
    }

    /// El flujo sin esas letras y sus recursos, o `None` si no contiene ninguna.
    fn flujo_sin(&self, doc: &mut Document, i: usize, quitar: &HashSet<usize>) -> lopdf::Result<Option<(Vec<u8>, Dictionary)>> {
        let f = &self.flujos[i];
        let mut recursos = f.recursos.clone();
        let mut nuevos: HashMap<usize, Vec<u8>> = HashMap::new();
        for u in &f.usos {
            let Some((contenido, propios)) = self.flujo_sin(doc, u.flujo, quitar)? else { continue };
            let mut dict = self.flujos[u.flujo].dict.clone().unwrap_or_default();
            for k in [&b"Filter"[..], b"DecodeParms", b"Length"] {
                dict.remove(k);
            }
            dict.set("Resources", propios);
            let mut s = Stream::new(dict, contenido);
            let _ = s.compress();
            let id = doc.add_object(s);
            let mut dibujos = recursos.get(b"XObject").ok().and_then(|o| diccionario(doc, o)).cloned().unwrap_or_default();
            let nombre = (0..).map(|n| format!("{}_{n}", String::from_utf8_lossy(&u.nombre)).into_bytes()).find(|n| !dibujos.has(n)).unwrap_or_default();
            dibujos.set(nombre.clone(), id);
            recursos.set("XObject", dibujos);
            nuevos.insert(u.orden, nombre);
        }
        let cambia = |t: &Trozo| matches!(t, Trozo::Letra(g) if quitar.contains(g));
        if nuevos.is_empty() && !f.textos.values().flatten().any(cambia) {
            return Ok(None);
        }
        let mut sal = Vec::with_capacity(f.ordenes.len());
        for (k, o) in f.ordenes.iter().enumerate() {
            if let Some(n) = nuevos.get(&k) {
                sal.push(Operation::new("Do", vec![Object::Name(n.clone())]));
                continue;
            }
            match f.textos.get(&k) {
                Some(t) if t.iter().any(cambia) => self.texto_sin(o, t, quitar, &mut sal),
                _ => sal.push(o.clone()),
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
