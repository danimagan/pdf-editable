//! La ventana «Ajustar campos»: lo que pasa al pulsar cada cosa. Los cambios se guardan aparte y el PDF no se toca
//! hasta «Guardar».

use crate::{AspectoVista, Aviso, CampoVista, LetraVista, Tinte, VentanaEditor, Zona};
use aislado::{Editor, Letra, Taller};
use nucleo::{Alineacion, Aspecto, Cambio, Cambios, Catalogo, Error, LADO_MINIMO, Puesto, Rgb};
use slint::{CloseRequestResponse, ComponentHandle, Image, Model, ModelRc, Rgb8Pixel, SharedPixelBuffer, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Píxeles por punto: de 25 % a 400 % (al 100 %, un punto son 4/3 de píxel).
const ESCALAS: [f32; 9] = [1.0 / 3.0, 2.0 / 3.0, 1.0, 4.0 / 3.0, 5.0 / 3.0, 2.0, 8.0 / 3.0, 4.0, 16.0 / 3.0];
/// Por encima, la imagen de la página ocuparía demasiada memoria.
const PIXELES_MAXIMOS: f32 = 40_000_000.0;
/// Al escribir, la página se vuelve a dibujar cuando se para un momento.
const ESPERA: Duration = Duration::from_millis(150);
/// Lo escrito sin parar más que esto se deshace de una vez.
const PAUSA: Duration = Duration::from_secs(2);
/// Lo que se aparta cada copia de la anterior, en puntos, para que no se tapen.
const SALTO: f64 = 12.0;
/// En el mismo orden que los botones.
const ALINEACIONES: [Alineacion; 4] = [Alineacion::Izquierda, Alineacion::Centro, Alineacion::Derecha, Alineacion::Justificada];

/// Un PDF abierto y lo que se ha hecho con él.
struct Sesion {
    editor: Editor,
    ruta: PathBuf,
    cambios: Cambios,
    guardado: Cambios,
    deshacer: Vec<Cambios>,
    rehacer: Vec<Cambios>,
    pagina: usize,
    escala: f32,
    /// Número de cada campo que se ve, en el orden de la ventana.
    a_la_vista: Vec<u32>,
    elegidos: BTreeSet<u32>,
    /// El último elegido.
    principal: Option<u32>,
    /// Cuándo se ha escrito por última vez en el campo elegido.
    escribiendo: Option<Instant>,
    /// Los campos copiados, con los cambios que tenían entonces.
    copiados: Vec<(u32, Option<Cambio>)>,
    /// Cuántas veces se han pegado en cada página. En la suya empieza en 1: ahí ya están los originales.
    pegados: BTreeMap<usize, u32>,
}

/// El campo está en el PDF: no se ha borrado, o es una copia que no se ha deshecho.
fn esta(p: &Puesto, cambios: &Cambios) -> bool {
    cambios.get(&p.id).map_or(!p.nuevo, |c| !c.borrado)
}

impl Sesion {
    fn zona(&self, p: &Puesto) -> [f64; 4] {
        self.cambios.get(&p.id).and_then(|c| c.zona).unwrap_or(p.zona)
    }

    fn aspecto<'a>(&'a self, p: &'a Puesto) -> &'a Aspecto {
        self.editor.aspecto(p, self.cambios.get(&p.id))
    }

    /// Los campos elegidos.
    fn suyos(&self) -> impl Iterator<Item = &Puesto> {
        self.elegidos.iter().filter_map(|id| self.editor.campo(*id))
    }

    /// Guarda cómo estaba todo, para poder deshacer.
    fn apuntar(&mut self) {
        self.deshacer.push(self.cambios.clone());
        self.rehacer.clear();
    }
}

/// Lo que espera a que se conteste a «¿Guardar los cambios?».
enum Pendiente {
    Cerrar,
    Abrir(PathBuf),
}

#[derive(Default)]
struct Estado {
    /// Con qué se lanza el proceso que abre el PDF.
    taller: Option<Taller>,
    sesion: Option<Sesion>,
    /// Al guardar, quita lo que otro programa haya añadido y pueda ser peligroso.
    limpiar: bool,
    /// Espera la contraseña.
    protegido: Option<PathBuf>,
    pendiente: Option<Pendiente>,
    /// Las fuentes del equipo: se leen la primera vez que se abre la lista.
    catalogo: Option<Catalogo>,
}

#[derive(Clone)]
pub struct Control {
    ventana: slint::Weak<VentanaEditor>,
    estado: Rc<RefCell<Estado>>,
    reloj: Rc<Timer>,
}

/// Conecta la ventana. `Control` sirve para abrir un archivo desde fuera.
pub fn preparar(v: &VentanaEditor) -> Control {
    preparar_con(v, Taller::nuevo(None).ok())
}

/// Lo mismo, con otro ejecutable como proceso aislado. Sirve para las pruebas, que no son la app.
pub fn preparar_con(v: &VentanaEditor, taller: Option<Taller>) -> Control {
    let control = Control { ventana: v.as_weak(), estado: Rc::new(RefCell::new(Estado { taller, ..Estado::default() })), reloj: Rc::default() };
    macro_rules! conectar {
        ($nombre:ident, |$c:ident $(, $p:ident)*| $hacer:expr) => {
            let $c = control.clone();
            v.$nombre(move |$($p),*| $hacer);
        };
    }
    conectar!(on_abrir, |c| c.elegir_archivo());
    conectar!(on_guardar, |c| {
        c.guardar();
    });
    conectar!(on_guardar_como, |c| c.elegir_destino());
    conectar!(on_deshacer, |c| c.historial(true));
    conectar!(on_rehacer, |c| c.historial(false));
    conectar!(on_ir_a, |c, i| c.ir_a(i));
    conectar!(on_zoom, |c, paso| c.zoom(paso));
    conectar!(on_marcar, |c, i, sumar| c.marcar(i, sumar));
    conectar!(on_rodear, |c, z, sumar| c.rodear(z, sumar));
    conectar!(on_elegir_todos, |c| c.rodear(Zona { x: 0.0, y: 0.0, ancho: f32::MAX, alto: f32::MAX }, false));
    conectar!(on_cambiar, |c, d| c.mover(d));
    conectar!(on_copiar, |c| c.copiar());
    conectar!(on_pegar, |c| c.pegar());
    conectar!(on_borrar, |c| c.borrar());
    conectar!(on_escribir, |c, t| c.escribir(&t));
    conectar!(on_buscar_letra, |c, t| c.buscar_letra(&t));
    conectar!(on_poner_letra, |c, l| c.poner_letra(&l));
    conectar!(on_poner_cuerpo, |c, t| c.poner_cifra(&t, |a, v| Aspecto { cuerpo: v.clamp(1.0, 500.0), ..a }));
    conectar!(on_poner_separacion, |c, t| c.poner_cifra(&t, separar));
    conectar!(on_paso_cuerpo, |c, p| c.retocar(|a| Aspecto { cuerpo: (a.cuerpo + p as f64 * 0.5).clamp(1.0, 500.0), ..a }));
    conectar!(on_paso_separacion, |c, p| c.retocar(|a| {
        let v = (en_puntos(&a) * 10.0).round() / 10.0 + p as f64 * 0.1;
        separar(a, v)
    }));
    conectar!(on_alinear, |c, i| c.alinear(i));
    conectar!(on_adornar, |c, i| c.adornar(i));
    conectar!(on_poner_color, |c, t| c.poner_color(&t, |a, v| Aspecto { color: v.unwrap_or(a.color), ..a }));
    conectar!(on_poner_fondo, |c, t| c.poner_color(&t, |a, v| Aspecto { fondo: v, ..a }));
    conectar!(on_cambiar_caja, |c, i| c.retocar(|a| Aspecto { texto: en_caja(&a.texto, i), ..a }));
    conectar!(on_dar_clave, |c, t| c.dar_clave(&t));
    conectar!(on_seguir, |c, guardar| c.seguir(guardar));
    let al_cerrar = control.clone();
    v.window().on_close_requested(move || {
        al_cerrar.ver().invoke_confirmar();
        if al_cerrar.sin_guardar() {
            al_cerrar.preguntar(Pendiente::Cerrar);
            CloseRequestResponse::KeepWindowShown
        } else {
            al_cerrar.soltar();
            CloseRequestResponse::HideWindow
        }
    });
    control
}

/// El espacio entre letras, en puntos.
fn en_puntos(a: &Aspecto) -> f64 {
    a.separacion * a.cuerpo / 1000.0
}

fn separar(a: Aspecto, puntos: f64) -> Aspecto {
    Aspecto { separacion: puntos.clamp(-5.0, 50.0) * 1000.0 / a.cuerpo.max(1.0), ..a }
}

/// Un número con coma y sin ceros de más: `11,5`.
fn cifra(v: f64) -> String {
    let t = format!("{v:.2}");
    let t = t.trim_end_matches('0').trim_end_matches('.').replace('.', ",");
    if t == "-0" { "0".into() } else { t }
}

fn codigo(c: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// `#1F5FA8`, con almohadilla o sin ella, o la forma corta `#18A`.
fn leer_color(t: &str) -> Option<Rgb> {
    let t = t.trim().trim_start_matches('#');
    if !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let en = |i: usize, n: usize| u8::from_str_radix(&t[i * n..(i + 1) * n].repeat(3 - n), 16).ok();
    let n = match t.len() {
        3 => 1,
        6 => 2,
        _ => return None,
    };
    Some([en(0, n)?, en(1, n)?, en(2, n)?])
}

/// Mayúsculas (0), minúsculas (1), solo la primera letra en mayúscula (2) o la de cada palabra (3).
fn en_caja(t: &str, i: i32) -> String {
    if i == 0 {
        return t.to_uppercase();
    }
    let mut toca = i >= 2;
    let mut sal = String::new();
    for c in t.to_lowercase().chars() {
        if c.is_whitespace() && i == 3 {
            toca = true;
        }
        if toca && c.is_alphanumeric() {
            sal.extend(c.to_uppercase());
            toca = false;
        } else {
            sal.push(c);
        }
    }
    sal
}

fn nombre_de(ruta: &Path) -> String {
    ruta.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

impl Control {
    fn ver(&self) -> VentanaEditor {
        self.ventana.unwrap()
    }

    fn sin_guardar(&self) -> bool {
        self.estado.borrow().sesion.as_ref().is_some_and(|s| s.cambios != s.guardado)
    }

    fn preguntar(&self, p: Pendiente) {
        self.estado.borrow_mut().pendiente = Some(p);
        self.ver().set_aviso(Aviso::SinGuardar);
    }

    fn decir(&self, texto: &str, error: bool) {
        self.ver().set_mensaje(texto.into());
        self.ver().set_mensaje_de_error(error);
    }

    fn elegir_archivo(&self) {
        let c = self.clone();
        let dialogo = rfd::AsyncFileDialog::new().set_title("Abrir un PDF editable").add_filter("PDF", &["pdf"]).set_parent(&self.ver().window().window_handle()).pick_file();
        // Sin parar la ventana mientras el diálogo está abierto
        let _ = slint::spawn_local(async move {
            if let Some(a) = dialogo.await {
                c.abrir(a.path().to_path_buf());
            }
        });
    }

    pub fn abrir(&self, ruta: PathBuf) {
        if self.sin_guardar() {
            self.preguntar(Pendiente::Abrir(ruta));
        } else {
            self.abrir_con(ruta, None);
        }
    }

    fn dar_clave(&self, clave: &str) {
        let ruta = self.estado.borrow().protegido.clone();
        if let Some(r) = ruta {
            self.abrir_con(r, Some(clave));
        }
    }

    fn abrir_con(&self, ruta: PathBuf, clave: Option<&str>) {
        let Some(taller) = self.estado.borrow().taller.clone() else { return self.decir("Falta pdfium.dll junto al programa", true) };
        let abierto = std::fs::read(&ruta).map_err(|e| Error::Lectura(e.kind())).and_then(|b| Editor::abrir(&taller, &b, clave));
        let v = self.ver();
        match abierto {
            Err(e @ (Error::Protegido | Error::ClaveIncorrecta)) => {
                self.estado.borrow_mut().protegido = Some(ruta);
                v.set_clave_mala(e == Error::ClaveIncorrecta);
                v.set_aviso(Aviso::Clave);
            }
            Err(e) => {
                v.set_aviso(Aviso::Ninguno);
                self.decir(&format!("No se puede abrir: {e}"), true);
            }
            Ok(editor) if editor.campos.is_empty() => {
                v.set_aviso(Aviso::Ninguno);
                self.decir("Este PDF no tiene campos creados por «PDF Editable». Conviértelo primero.", true);
            }
            Ok(editor) => {
                v.set_nombre(nombre_de(&ruta).into());
                v.set_aviso(Aviso::Ninguno);
                v.set_paginas(editor.paginas().len() as i32);
                v.set_abierto(true);
                self.decir("", false);
                let vacio = Cambios::new;
                let s = Sesion { editor, ruta, cambios: vacio(), guardado: vacio(), deshacer: vec![], rehacer: vec![], pagina: 0, escala: 1.0, a_la_vista: vec![], elegidos: BTreeSet::new(), principal: None, escribiendo: None, copiados: vec![], pegados: BTreeMap::new() };
                self.estado.borrow_mut().sesion = Some(s);
                v.set_se_puede_pegar(false);
                self.elegir(BTreeSet::new(), None);
                self.ensenar_colores();
                self.zoom(0);
            }
        }
    }

    fn con_sesion(&self, hacer: impl FnOnce(&mut Sesion)) {
        if let Some(s) = &mut self.estado.borrow_mut().sesion {
            hacer(s);
        }
    }

    fn ir_a(&self, i: i32) {
        self.ver().invoke_confirmar();
        self.con_sesion(|s| s.pagina = (i.max(0) as usize).min(s.editor.paginas().len() - 1));
        self.elegir(BTreeSet::new(), None);
        self.pintar();
    }

    fn zoom(&self, paso: i32) {
        let ancho = self.ver().get_ancho_util();
        self.con_sesion(|s| {
            s.escala = match paso {
                1 => ESCALAS.into_iter().find(|e| *e > s.escala * 1.01).unwrap_or(s.escala),
                -1 => ESCALAS.into_iter().rev().find(|e| *e < s.escala * 0.99).unwrap_or(s.escala),
                _ => (ancho / s.editor.paginas()[s.pagina].0 as f32).clamp(ESCALAS[0], 2.0),
            }
        });
        self.pintar();
    }

    // --- Elegir campos ---

    fn marcar(&self, i: i32, sumar: bool) {
        self.ver().invoke_confirmar();
        let elegido = self.estado.borrow().sesion.as_ref().map(|s| {
            let id = usize::try_from(i).ok().and_then(|i| s.a_la_vista.get(i)).copied();
            let mut v = if sumar { s.elegidos.clone() } else { BTreeSet::new() };
            let quitado = sumar && id.is_some_and(|id| v.remove(&id));
            if !quitado {
                v.extend(id);
            }
            (v, id.filter(|_| !quitado))
        });
        if let Some((v, principal)) = elegido {
            self.elegir(v, principal);
        }
    }

    /// Elige los campos de la página que toca una zona.
    fn rodear(&self, z: Zona, sumar: bool) {
        self.ver().invoke_confirmar();
        let [x0, y0, x1, y1] = [z.x, z.y, z.x + z.ancho, z.y + z.alto].map(f64::from);
        let elegidos = self.estado.borrow().sesion.as_ref().map(|s| {
            let dentro = s.a_la_vista.iter().copied().filter(|id| {
                s.editor.campo(*id).is_some_and(|p| {
                    let z = s.zona(p);
                    z[0] < x1 && z[2] > x0 && z[1] < y1 && z[3] > y0
                })
            });
            dentro.chain(s.elegidos.iter().copied().filter(|_| sumar)).collect()
        });
        if let Some(v) = elegidos {
            self.elegir(v, None);
        }
    }

    fn elegir(&self, elegidos: BTreeSet<u32>, principal: Option<u32>) {
        self.con_sesion(|s| {
            s.principal = principal.or_else(|| elegidos.last().copied());
            s.elegidos = elegidos;
            s.escribiendo = None;
        });
        self.decir("", false);
        self.ensenar_elegidos();
        self.ensenar_aspecto(true);
    }

    /// Marca en la ventana los campos elegidos.
    fn ensenar_elegidos(&self) {
        let v = self.ver();
        let estado = self.estado.borrow();
        let Some(s) = &estado.sesion else { return };
        let vista = v.get_campos();
        for (i, id) in s.a_la_vista.iter().enumerate() {
            if let Some(c) = vista.row_data(i)
                && c.elegido != s.elegidos.contains(id)
            {
                vista.set_row_data(i, CampoVista { elegido: !c.elegido, ..c });
            }
        }
        v.set_cuantos(s.elegidos.len() as i32);
        v.invoke_situar(s.principal.and_then(|p| s.a_la_vista.iter().position(|id| *id == p)).map_or(-1, |i| i as i32));
    }

    /// Pone en la barra el aspecto de los campos elegidos; lo que no coincide queda vacío.
    fn ensenar_aspecto(&self, con_texto: bool) {
        let v = self.ver();
        let estado = self.estado.borrow();
        let Some(s) = &estado.sesion else { return };
        let todos: Vec<&Aspecto> = s.suyos().map(|p| s.aspecto(p)).collect();
        let comun = |f: &dyn Fn(&Aspecto) -> String| {
            let primero = todos.first().map(|a| f(a)).unwrap_or_default();
            if todos.iter().all(|a| f(a) == primero) { primero } else { String::new() }
        };
        let letra = |a: &Aspecto| s.editor.letras().iter().find(|l| l.clave == a.letra);
        let nombre = |a: &Aspecto| letra(a).map_or("Desconocida".into(), |l| l.nombre.clone());
        let todas = |f: &dyn Fn(&Letra) -> bool| !todos.is_empty() && todos.iter().all(|a| letra(a).is_some_and(f));
        let tinte = |f: &dyn Fn(&Aspecto) -> Option<Rgb>| {
            let primero = todos.first().and_then(|a| f(a)).filter(|c| todos.iter().all(|a| f(a) == Some(*c)));
            primero.map_or(slint::Color::default(), |c| slint::Color::from_rgb_u8(c[0], c[1], c[2]))
        };
        let alineacion = ALINEACIONES.iter().position(|x| !todos.is_empty() && todos.iter().all(|a| a.alineacion == *x));
        v.set_aspecto(AspectoVista {
            letra: comun(&nombre).into(),
            cuerpo: comun(&|a| cifra(a.cuerpo)).into(),
            separacion: comun(&|a| cifra(en_puntos(a))).into(),
            alineacion: alineacion.map_or(-1, |i| i as i32),
            negrita: todas(&|l| l.negrita),
            cursiva: todas(&|l| l.cursiva),
            subrayado: todas(&|l| l.subrayada),
            color: tinte(&|a| Some(a.color)),
            fondo: tinte(&|a| a.fondo),
        });
        if con_texto {
            v.set_texto(if let [a] = todos[..] { a.texto.as_str().into() } else { "".into() });
        }
    }

    // --- Cambiarlos ---

    /// Suma a la zona de los campos elegidos, sin que ninguno se salga de la página.
    fn mover(&self, d: Zona) {
        self.con_sesion(|s| {
            let (ancho, alto) = s.editor.paginas()[s.pagina];
            let zonas: Vec<(u32, [f64; 4])> = s.suyos().map(|p| (p.id, s.zona(p))).collect();
            let (mut dx, mut dy) = (d.x as f64, d.y as f64);
            let solo_mover = d.ancho == 0.0 && d.alto == 0.0;
            if solo_mover {
                // Todos lo mismo: lo que puede el que está más cerca del borde
                for (_, z) in &zonas {
                    dx = dx.max(-z[0]).min((ancho - z[2]).max(0.0));
                    dy = dy.max(-z[1]).min((alto - z[3]).max(0.0));
                }
            }
            let nuevos: Vec<(u32, Cambio)> = zonas
                .iter()
                .filter_map(|(id, z)| {
                    let (x, y) = (z[0] + dx, z[1] + dy);
                    let (w, h) = ((z[2] - z[0] + d.ancho as f64).max(LADO_MINIMO), (z[3] - z[1] + d.alto as f64).max(LADO_MINIMO));
                    let zona = if solo_mover { [x, y, x + w, y + h] } else { [x.max(0.0), y.max(0.0), (x + w).min(ancho), (y + h).min(alto)] };
                    Some((*id, s.editor.a_zona(*id, s.cambios.get(id), zona)?))
                })
                .collect();
            s.apuntar();
            s.cambios.extend(nuevos);
        });
        self.cambiado();
    }

    fn copiar(&self) {
        self.ver().invoke_confirmar();
        let mut n = 0;
        self.con_sesion(|s| {
            s.copiados = s.elegidos.iter().map(|id| (*id, s.cambios.get(id).cloned())).collect();
            s.pegados = BTreeMap::from([(s.pagina, 1)]);
            n = s.copiados.len();
        });
        if n > 0 {
            self.ver().set_se_puede_pegar(true);
            let t = if n == 1 { "Campo copiado. Pégalo con Ctrl+V en esta página o en otra.".into() } else { format!("{n} campos copiados. Pégalos con Ctrl+V en esta página o en otra.") };
            self.decir(&t, false);
        }
    }

    /// Pone en la página que se ve una copia de los campos copiados, y la deja elegida para llevarla a su sitio.
    fn pegar(&self) {
        self.ver().invoke_confirmar();
        let (mut nuevos, mut faltan) = (Cambios::new(), 0);
        self.con_sesion(|s| {
            for (id, c) in &s.copiados {
                match s.editor.copiar(*id, c.as_ref(), s.pagina) {
                    Some((id, c)) => {
                        nuevos.insert(id, c);
                    }
                    None => faltan += 1,
                }
            }
            if nuevos.is_empty() {
                return;
            }
            let veces = s.pegados.entry(s.pagina).or_default();
            let salto = f64::from(*veces) * SALTO;
            *veces += 1;
            let (ancho, alto) = s.editor.paginas()[s.pagina];
            let extremo = |i: usize, mayor: bool| nuevos.values().filter_map(|c| c.zona).map(|z| z[i]).reduce(|a, b| if mayor { a.max(b) } else { a.min(b) }).unwrap_or(0.0);
            // Hacia abajo y a la derecha; si no cabe, al otro lado. Y siempre dentro de la página, que puede ser más pequeña
            let sitio = |de: f64, a: f64, tope: f64| (if a + salto <= tope { salto } else { -salto }).min(tope - a).max(-de);
            let (dx, dy) = (sitio(extremo(0, false), extremo(2, true), ancho), sitio(extremo(1, false), extremo(3, true), alto));
            for z in nuevos.values_mut().filter_map(|c| c.zona.as_mut()) {
                *z = [z[0] + dx, z[1] + dy, z[2] + dx, z[3] + dy];
            }
            s.apuntar();
            s.cambios.extend(nuevos.clone());
        });
        let n = nuevos.len();
        if n > 0 {
            self.elegir(nuevos.into_keys().collect(), None);
            self.pintar();
            self.ver().invoke_traer_a_la_vista();
        }
        match (n, faltan) {
            (_, 1..) => self.decir("No se reconoce la tipografía de algún campo copiado: no se puede pegar en esta página.", true),
            (1, _) => self.decir("Campo pegado. Arrástralo a su sitio o muévelo con las flechas.", false),
            (2.., _) => self.decir(&format!("{n} campos pegados. Arrástralos a su sitio o muévelos con las flechas."), false),
            _ => {}
        }
    }

    fn borrar(&self) {
        self.con_sesion(|s| {
            s.apuntar();
            for id in &s.elegidos {
                // Sin su cambio, una copia deja de estar
                if s.editor.campo(*id).is_some_and(|p| p.nuevo) {
                    s.cambios.remove(id);
                } else {
                    s.cambios.insert(*id, Cambio::borrar());
                }
            }
        });
        self.elegir(BTreeSet::new(), None);
        self.pintar();
    }

    /// Cambia el aspecto de los campos elegidos.
    fn retocar(&self, como: impl Fn(Aspecto) -> Aspecto) {
        let mut conocida = true;
        self.con_sesion(|s| {
            let nuevos: Vec<(u32, Cambio)> = s
                .suyos()
                .filter_map(|p| {
                    let viejo = s.aspecto(p);
                    let nuevo = como(viejo.clone());
                    (nuevo != *viejo).then(|| Some((p.id, s.editor.a_aspecto(p.id, s.cambios.get(&p.id), nuevo)?)))
                })
                .filter_map(|c| {
                    conocida &= c.is_some();
                    c
                })
                .collect();
            if !nuevos.is_empty() {
                s.escribiendo = None;
                s.apuntar();
                s.cambios.extend(nuevos);
            }
        });
        self.cambiado();
        if !conocida {
            self.decir("No se reconoce la tipografía de algún campo. Elige antes otra para poder cambiarlo.", true);
        }
    }

    /// Después de cambiar campos: se vuelve a dibujar y se avisa si algún texto no cabe.
    fn cambiado(&self) {
        self.avisar_si_no_cabe();
        self.ensenar_aspecto(true);
        self.pintar();
    }

    fn avisar_si_no_cabe(&self) {
        let cabe = self.estado.borrow().sesion.as_ref().is_none_or(|s| s.suyos().all(|p| s.editor.cabe(p, s.cambios.get(&p.id))));
        self.decir(if cabe { "" } else { "El texto no cabe en el campo: hazlo más ancho o reduce la letra." }, !cabe);
    }

    /// Cada letra que se escribe en el cuadro del texto.
    fn escribir(&self, t: &str) {
        let mut faltan = Vec::new();
        self.con_sesion(|s| {
            let Some(p) = s.suyos().next() else { return };
            let (id, viejo) = (p.id, s.aspecto(p).clone());
            faltan = s.editor.faltan(&viejo.letra, t);
            let Some(c) = s.editor.a_aspecto(id, s.cambios.get(&id), Aspecto { texto: t.into(), ..viejo }) else { return };
            if s.escribiendo.is_none_or(|u| u.elapsed() > PAUSA) {
                s.apuntar();
            }
            s.escribiendo = Some(Instant::now());
            s.cambios.insert(id, c);
        });
        self.avisar_si_no_cabe();
        self.avisar_si_faltan(&faltan);
        let c = self.clone();
        self.reloj.start(TimerMode::SingleShot, ESPERA, move || c.pintar());
    }

    fn avisar_si_faltan(&self, faltan: &[char]) {
        if !faltan.is_empty() {
            let v: Vec<String> = faltan.iter().take(5).map(|c| format!("«{c}»")).collect();
            self.decir(&format!("Esta tipografía no tiene {}: no se verá en el PDF.", v.join(", ")), true);
        }
    }

    /// Pone o quita la negrita (0), la cursiva (1) o el subrayado (2): se quita solo si la tienen todos los elegidos.
    fn adornar(&self, cual: i32) {
        let mut otras = BTreeMap::new();
        let mut fallo = None;
        self.con_estado(|s, catalogo| {
            let usadas: BTreeSet<String> = s.suyos().map(|p| s.aspecto(p).letra.clone()).collect();
            let letras: Vec<Letra> = s.editor.letras().iter().filter(|l| usadas.contains(&l.clave)).cloned().collect();
            let lleva = |l: &Letra| [l.negrita, l.cursiva, l.subrayada];
            let Some(i) = usize::try_from(cual).ok().filter(|i| *i < 3) else { return };
            let poner = !letras.iter().all(|l| lleva(l)[i]);
            for l in letras {
                let mut v = lleva(&l);
                v[i] = poner;
                match s.editor.variante(catalogo, &l.clave, v[0], v[1], v[2]) {
                    Some(nueva) => {
                        otras.insert(l.clave, nueva);
                    }
                    None => fallo = Some(l.nombre),
                }
            }
        });
        self.retocar(|a| Aspecto { letra: otras.get(&a.letra).unwrap_or(&a.letra).clone(), ..a });
        if let Some(nombre) = fallo {
            self.decir(&format!("No está la versión normal de «{nombre}» ni en el documento ni en el equipo. Elige otra tipografía de la lista."), true);
        }
    }

    /// Un color por su código; vacío, ninguno.
    fn poner_color(&self, t: &str, como: impl Fn(Aspecto, Option<Rgb>) -> Aspecto) {
        let c = leer_color(t);
        if c.is_none() && !t.is_empty() {
            return self.decir("Escribe el color con su código, por ejemplo #1F5FA8", true);
        }
        self.retocar(|a| como(a, c));
        self.ensenar_colores();
    }

    /// Los colores que usa el documento, los más repetidos primero.
    fn ensenar_colores(&self) {
        let estado = self.estado.borrow();
        let Some(s) = &estado.sesion else { return };
        let mut veces: BTreeMap<Rgb, usize> = BTreeMap::new();
        for a in s.editor.campos.iter().filter(|p| esta(p, &s.cambios)).map(|p| s.aspecto(p)) {
            for c in [Some(a.color), a.fondo].into_iter().flatten() {
                *veces.entry(c).or_default() += 1;
            }
        }
        let mut v: Vec<(Rgb, usize)> = veces.into_iter().collect();
        v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let v: Vec<Tinte> = v.into_iter().take(10).map(|(c, _)| Tinte { valor: slint::Color::from_rgb_u8(c[0], c[1], c[2]), codigo: codigo(c).into() }).collect();
        self.ver().set_colores(ModelRc::from(Rc::new(VecModel::from(v))));
    }

    /// El documento abierto y las fuentes del equipo, que se leen la primera vez que hacen falta.
    fn con_estado(&self, hacer: impl FnOnce(&mut Sesion, &Catalogo)) {
        if let Estado { sesion: Some(s), catalogo, .. } = &mut *self.estado.borrow_mut() {
            hacer(s, catalogo.get_or_insert_with(|| Catalogo::leer(&crate::carpetas_de_fuentes())));
        }
    }

    /// Llena la lista de tipografías con las que contienen ese texto: primero las del documento.
    fn buscar_letra(&self, t: &str) {
        let t = t.to_lowercase();
        let mut filas: Vec<LetraVista> = Vec::new();
        self.con_estado(|s, catalogo| {
            let letra = |clave: &str, nombre: &str| LetraVista { clave: clave.into(), nombre: nombre.into() };
            let vale = |nombre: &str| nombre.to_lowercase().contains(&t);
            let suyas: Vec<&Letra> = s.editor.letras().iter().filter(|l| !l.derivada).collect();
            let grupos = [
                ("Del documento", suyas.iter().filter(|l| vale(&l.nombre)).map(|l| letra(&l.clave, &l.nombre)).collect::<Vec<_>>()),
                ("Del equipo", catalogo.elegibles().iter().filter(|l| vale(&l.nombre) && !suyas.iter().any(|s| s.clave == l.clave)).map(|l| letra(&l.clave, &l.nombre)).collect()),
            ];
            filas = grupos.into_iter().filter(|(_, v)| !v.is_empty()).flat_map(|(titulo, v)| std::iter::once(letra("", titulo)).chain(v)).collect();
        });
        self.ver().set_letras(ModelRc::from(Rc::new(VecModel::from(filas))));
    }

    /// Cambia la tipografía. Lo que estaba subrayado lo sigue estando.
    fn poner_letra(&self, clave: &str) {
        let (mut faltan, mut rayada, mut sirve) = (Vec::new(), None, false);
        let mut rayadas = BTreeSet::new();
        self.con_estado(|s, catalogo| {
            sirve = s.editor.traer(catalogo, clave);
            faltan.extend(s.suyos().flat_map(|p| s.editor.faltan(clave, &s.aspecto(p).texto)));
            rayadas = s.editor.letras().iter().filter(|l| l.subrayada).map(|l| l.clave.clone()).collect();
            let nueva = s.editor.letras().iter().find(|l| l.clave == clave).map(|l| (l.negrita, l.cursiva));
            if let Some((n, c)) = nueva
                && s.suyos().any(|p| rayadas.contains(&s.aspecto(p).letra))
            {
                rayada = s.editor.variante(catalogo, clave, n, c, true);
            }
        });
        if !sirve {
            return self.decir("No se puede usar esa tipografía.", true);
        }
        self.retocar(|a| {
            let letra = rayada.as_deref().filter(|_| rayadas.contains(&a.letra)).unwrap_or(clave).to_string();
            Aspecto { letra, ..a }
        });
        self.avisar_si_faltan(&faltan);
    }

    fn poner_cifra(&self, t: &str, como: impl Fn(Aspecto, f64) -> Aspecto) {
        match t.trim().replace(',', ".").parse::<f64>() {
            Ok(v) if v.is_finite() => self.retocar(|a| como(a, v)),
            _ => self.decir("Escribe un número, por ejemplo 11,5", true),
        }
    }

    fn alinear(&self, i: i32) {
        let Some(&alineacion) = usize::try_from(i).ok().and_then(|i| ALINEACIONES.get(i)) else { return };
        // Al justificar, al ancho de la caja; si ya lo estaba al del párrafo original, sigue igual
        self.retocar(|a| Aspecto { alineacion, palabras: 0.0, justificado_a: a.justificado_a.filter(|_| a.alineacion == alineacion && alineacion == Alineacion::Justificada), ..a });
    }

    fn historial(&self, atras: bool) {
        self.ver().invoke_confirmar();
        self.con_sesion(|s| {
            let (de, a) = if atras { (&mut s.deshacer, &mut s.rehacer) } else { (&mut s.rehacer, &mut s.deshacer) };
            if let Some(c) = de.pop() {
                a.push(std::mem::replace(&mut s.cambios, c));
            }
            s.escribiendo = None;
            let (editor, cambios) = (&s.editor, &s.cambios);
            s.elegidos.retain(|id| editor.campo(*id).is_some_and(|p| esta(p, cambios)));
            s.principal = s.principal.filter(|p| s.elegidos.contains(p)).or_else(|| s.elegidos.last().copied());
        });
        self.cambiado();
    }

    /// Pregunta dónde guardar con otro nombre. Windows avisa si ya hay un archivo que se llama así.
    fn elegir_destino(&self) {
        self.ver().invoke_confirmar();
        let Some(ruta) = self.ruta() else { return };
        let mut dialogo = rfd::AsyncFileDialog::new().set_title("Guardar como").add_filter("PDF", &["pdf"]).set_parent(&self.ver().window().window_handle());
        if let (Some(carpeta), Some(nombre)) = (ruta.parent(), ruta.file_name()) {
            dialogo = dialogo.set_directory(carpeta).set_file_name(nombre.to_string_lossy());
        }
        let dialogo = dialogo.save_file();
        let c = self.clone();
        let _ = slint::spawn_local(async move {
            if let Some(a) = dialogo.await {
                c.guardar_como(a.path().to_path_buf());
            }
        });
    }

    /// Guarda con otro nombre y sigue con ese archivo. El de antes se queda como estaba la última vez que se guardó.
    pub fn guardar_como(&self, mut ruta: PathBuf) -> bool {
        if !ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            ruta.as_mut_os_string().push(".pdf");
            // Con ese final ya no es el nombre por el que ha preguntado Windows
            if ruta.exists() {
                self.decir("Ya hay un PDF con ese nombre. Elige otro.", true);
                return false;
            }
        }
        self.guardar_en(Some(ruta))
    }

    fn guardar(&self) -> bool {
        self.guardar_en(None)
    }

    /// Escribe el PDF, sin dejarlo nunca a medias: encima del abierto o en otro sitio, que pasa a ser el abierto.
    fn guardar_en(&self, otra: Option<PathBuf>) -> bool {
        self.ver().invoke_confirmar();
        let limpiar = self.estado.borrow().limpiar;
        let hecho = match &mut self.estado.borrow_mut().sesion {
            Some(s) => {
                let ruta = otra.unwrap_or_else(|| s.ruta.clone());
                s.editor.guardar(&s.cambios, limpiar).and_then(|b| nucleo::escribir_seguro(&ruta, &b)).map(|()| {
                    s.guardado = s.cambios.clone();
                    s.ruta = ruta;
                    nombre_de(&s.ruta)
                })
            }
            None => return false,
        };
        match &hecho {
            Ok(nombre) => {
                self.ver().set_nombre(nombre.into());
                self.decir(&format!("Guardado en «{nombre}»"), false);
            }
            Err(Error::Escritura(_)) => self.decir("No se puede guardar. Si el PDF está abierto en Adobe Acrobat u otro programa, ciérralo y vuelve a probar.", true),
            Err(e) => self.decir(&format!("No se puede guardar: {e}"), true),
        }
        self.pintar();
        hecho.is_ok()
    }

    fn seguir(&self, guardar: bool) {
        self.ver().set_aviso(Aviso::Ninguno);
        if guardar && !self.guardar() {
            return;
        }
        let pendiente = self.estado.borrow_mut().pendiente.take();
        match pendiente {
            Some(Pendiente::Abrir(r)) => self.abrir_con(r, None),
            Some(Pendiente::Cerrar) => {
                self.soltar();
                let _ = self.ver().hide();
            }
            None => {}
        }
    }

    /// Vuelve a dibujar la página y pone los campos en su sitio.
    fn pintar(&self) {
        let v = self.ver();
        if v.get_arrastrando() {
            // A medio arrastrar no se tocan los campos: se deja para después
            let c = self.clone();
            return self.reloj.start(TimerMode::SingleShot, ESPERA, move || c.pintar());
        }
        self.reloj.stop();
        let mut estado = self.estado.borrow_mut();
        let Some(s) = &mut estado.sesion else { return };
        let (ancho, alto) = s.editor.paginas()[s.pagina];
        let pixeles = s.escala * v.window().scale_factor();
        let pixeles = pixeles.min((PIXELES_MAXIMOS / (ancho * alto) as f32).sqrt());
        match s.editor.dibujar(&s.cambios, s.pagina, pixeles) {
            Ok(im) => v.set_dibujo(Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(&im.pixeles, im.ancho, im.alto))),
            Err(e) => v.set_mensaje(format!("No se puede dibujar la página: {e}").into()),
        }
        let mut vista = Vec::new();
        s.a_la_vista.clear();
        for c in s.editor.campos.iter().filter(|c| c.pagina == s.pagina && esta(c, &s.cambios)) {
            let z = s.zona(c);
            s.a_la_vista.push(c.id);
            let zona = Zona { x: z[0] as f32, y: z[1] as f32, ancho: (z[2] - z[0]) as f32, alto: (z[3] - z[1]) as f32 };
            vista.push(CampoVista { zona, texto: s.aspecto(c).texto.as_str().into(), elegido: s.elegidos.contains(&c.id) });
        }
        v.set_ancho_pagina(ancho as f32);
        v.set_alto_pagina(alto as f32);
        v.set_escala(s.escala);
        v.set_pagina(s.pagina as i32);
        v.set_modificado(s.cambios != s.guardado);
        v.set_se_puede_deshacer(!s.deshacer.is_empty());
        v.set_se_puede_rehacer(!s.rehacer.is_empty());
        v.set_campos(ModelRc::from(Rc::new(VecModel::from(vista))));
        drop(estado);
        self.ensenar_elegidos();
    }

    /// Si se quita el JavaScript, los adjuntos, las acciones peligrosas y las firmas digitales al guardar. De fábrica, no:
    /// pueden ser del usuario.
    pub fn limpiar_al_guardar(&self, si: bool) {
        self.estado.borrow_mut().limpiar = si;
    }

    /// Al cerrar la ventana: se cierra también el proceso que tiene el PDF.
    fn soltar(&self) {
        self.estado.borrow_mut().sesion = None;
    }

    /// Qué archivo está abierto.
    pub fn ruta(&self) -> Option<PathBuf> {
        self.estado.borrow().sesion.as_ref().map(|s| Path::to_path_buf(&s.ruta))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mayusculas_y_minusculas() {
        let t = "l’ACCIÓ de «prova» 2n PIS";
        assert_eq!(en_caja(t, 0), "L’ACCIÓ DE «PROVA» 2N PIS");
        assert_eq!(en_caja(t, 1), "l’acció de «prova» 2n pis");
        assert_eq!(en_caja(t, 2), "L’acció de «prova» 2n pis");
        assert_eq!(en_caja(t, 3), "L’acció De «Prova» 2n Pis");
    }

    #[test]
    fn codigos_de_color() {
        assert_eq!((leer_color("#1f5fa8"), leer_color("18A")), (Some([0x1F, 0x5F, 0xA8]), Some([0x11, 0x88, 0xAA])));
        assert_eq!((leer_color("#12"), leer_color("rojo00"), leer_color("ñññ")), (None, None, None));
        assert_eq!(codigo([31, 95, 168]), "#1F5FA8");
    }
}
