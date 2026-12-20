//! Los PDF que se van a convertir: se revisan al añadirlos, se convierten en otro hilo y se cuenta qué ha salido.
//!
//! Los hilos no tocan la ventana: le mandan lo que ha pasado con [`en_la_ventana`].

use crate::{Ajustes, Archivo, Estado, Pantalla, Ventana, ajustes};
use aislado::{Freno, Proceso, Taller};
use nucleo::{Analisis, Catalogo, Convertido, Error, Limite, Limites, Opciones, Pagina};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Cuántos PDF se revisan a la vez.
const REVISORES: usize = 3;
/// Por debajo se pide que se revise el resultado.
const FIDELIDAD_MINIMA: f64 = 0.98;
/// Sin ventana, lo que se espera por si llegan más antes de empezar: Windows los manda de uno en uno.
const REPOSO: Duration = Duration::from_secs(1);

struct Entrada {
    id: u64,
    ruta: PathBuf,
    /// La ruta sin enlaces ni rodeos, para no repetir.
    real: PathBuf,
    /// La contraseña, ya comprobada. Se olvida al terminar.
    clave: Option<String>,
    /// Cuántas de `Cola::claves` se han probado ya en él.
    probadas: usize,
    /// Se convierte aunque pase del límite de páginas.
    forzar: bool,
    revisado: Option<Result<Analisis, Error>>,
    hecho: Option<Hecho>,
}

enum Hecho {
    EnEspera,
    Convirtiendo,
    /// Sin los bytes del PDF, que ya está escrito.
    Convertido(PathBuf, Convertido),
    YaExistia(PathBuf),
    Fallo(Error),
}

struct Revision {
    tanda: u64,
    id: u64,
    ruta: PathBuf,
    /// Las contraseñas que se prueban, por orden. Vacía, se abre sin ninguna.
    claves: Vec<String>,
    /// La ha escrito el usuario para este PDF, y la ventana espera la respuesta.
    pedida: bool,
}

/// Un PDF editable que ha salido desde que se abrió la app. Solo está en memoria.
struct Guardado {
    origen: PathBuf,
    destino: PathBuf,
    estado: Estado,
    detalle: String,
}

struct Encargo {
    id: u64,
    ruta: PathBuf,
    clave: Option<String>,
    forzar: bool,
}

/// Para parar la conversión desde la ventana.
#[derive(Default)]
struct Parada {
    parar: AtomicBool,
    ocupado: AtomicBool,
    freno: Mutex<Option<Freno>>,
}

impl Parada {
    fn parar(&self) {
        self.parar.store(true, Ordering::SeqCst);
        if let Some(f) = &*self.freno.lock().unwrap_or_else(|e| e.into_inner()) {
            f.parar();
        }
    }

    /// El proceso que hay que parar, si se pide. Falso si ya se ha pedido.
    fn vigilar(&self, p: &Proceso) -> bool {
        *self.freno.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.freno());
        !self.pedida()
    }

    fn pedida(&self) -> bool {
        self.parar.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
struct Cola {
    entradas: Vec<Entrada>,
    /// Los que se ven, en orden: mientras se convierte, solo esos.
    vistas: Vec<u64>,
    siguiente: u64,
    buscando: usize,
    /// De cuál se está pidiendo la contraseña.
    pidiendo: Option<u64>,
    /// Las contraseñas buenas que se ha pedido probar también en los demás protegidos. Se olvidan al terminar.
    claves: Vec<String>,
    /// La que se está comprobando es una de esas, si resulta buena.
    para_todos: bool,
    /// Lo que ha llegado mientras se convertía.
    esperan: Vec<PathBuf>,
    /// El primero de lo último que se convierte solo. Los de antes siguen en la lista porque nadie ha visto el resumen.
    desde: u64,
}

impl Cola {
    fn entrada(&mut self, id: u64) -> Option<&mut Entrada> {
        self.entradas.iter_mut().find(|e| e.id == id)
    }
}

/// Por dónde va lo que se convierte sin esperar a que se pulse el botón.
pub enum Paso {
    Va { hechos: i32, total: i32 },
    Fin { titulo: String, texto: String, bien: bool },
}

pub struct Trabajo {
    ventana: slint::Weak<Ventana>,
    cola: RefCell<Cola>,
    filas: Rc<VecModel<Archivo>>,
    /// Lo convertido desde que se abrió la app, lo último primero.
    guardados: RefCell<Vec<Guardado>>,
    filas_guardados: Rc<VecModel<Archivo>>,
    revisiones: Sender<Revision>,
    conversiones: Sender<(Vec<Encargo>, Ajustes)>,
    /// Cambia al vaciar la lista: lo que quede por revisar de la anterior ya no interesa.
    tanda: Arc<AtomicU64>,
    parada: Arc<Parada>,
    /// Se convierte según llega, sin esperar a que se pulse el botón.
    solo: Cell<bool>,
    /// Se ha convertido algo sin ventana y aún no se ha abierto el resumen.
    sin_ver: Cell<bool>,
    reposo: Timer,
    al_avanzar: Cell<Option<fn(Paso)>>,
}

thread_local! {
    static TRABAJO: RefCell<Option<Rc<Trabajo>>> = const { RefCell::new(None) };
}

/// Hace algo en el hilo de la ventana.
fn en_la_ventana(hacer: impl FnOnce(&Trabajo) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        let t = TRABAJO.with_borrow(Clone::clone);
        if let Some(t) = t {
            hacer(&t);
        }
    });
}

impl Trabajo {
    pub fn nuevo(v: &Ventana, taller: Result<Taller, Error>) -> Rc<Trabajo> {
        let (revisiones, pendientes) = channel::<Revision>();
        let (conversiones, encargos) = channel();
        let pendientes = Arc::new(Mutex::new(pendientes));
        let (tanda, parada) = (Arc::new(AtomicU64::new(0)), Arc::<Parada>::default());
        for _ in 0..REVISORES {
            let (pendientes, taller, tanda) = (pendientes.clone(), taller.clone(), tanda.clone());
            std::thread::spawn(move || revisar_todos(&pendientes, &taller, &tanda));
        }
        let suya = parada.clone();
        std::thread::spawn(move || convertir_todos(&encargos, &taller, &suya));
        let filas = Rc::new(VecModel::default());
        v.set_archivos(ModelRc::from(filas.clone()));
        let filas_guardados = Rc::new(VecModel::default());
        v.set_guardados(ModelRc::from(filas_guardados.clone()));
        let t = Rc::new(Trabajo { ventana: v.as_weak(), cola: RefCell::default(), filas, guardados: RefCell::default(), filas_guardados, revisiones, conversiones, tanda, parada, solo: Cell::default(), sin_ver: Cell::default(), reposo: Timer::default(), al_avanzar: Cell::default() });
        TRABAJO.set(Some(t.clone()));
        t
    }

    fn ver(&self) -> Ventana {
        self.ventana.unwrap()
    }

    /// Añade PDF sueltos o carpetas. Si ya se ha convertido la lista, empieza otra; si se está convirtiendo, esperan.
    pub fn anadir(&self, rutas: Vec<PathBuf>) {
        let v = self.ver();
        if rutas.is_empty() {
            return;
        }
        if v.get_pantalla() == Pantalla::Convirtiendo {
            self.cola.borrow_mut().esperan.extend(rutas);
            return v.set_esperan(true);
        }
        // Se mira la lista, y no la pantalla, porque desde el resumen se puede estar en Configuración
        let convertida = self.cola.borrow().entradas.iter().any(|e| e.hecho.is_some());
        if convertida && !self.solo.get() || v.get_pantalla() == Pantalla::Guardados {
            self.vaciar();
        }
        v.set_mensaje("".into());
        v.set_buscando(true);
        self.cola.borrow_mut().buscando += 1;
        let (subcarpetas, tanda) = (v.get_ajustes().subcarpetas, self.tanda.load(Ordering::SeqCst));
        // Una carpeta puede tener miles de archivos, o estar en la red
        std::thread::spawn(move || {
            let todos: Vec<_> = nucleo::expandir(&rutas, subcarpetas).into_iter().map(|r| (r.canonicalize().unwrap_or_else(|_| r.clone()), r)).collect();
            en_la_ventana(move |t| t.encontrados(tanda, todos));
        });
    }

    fn encontrados(&self, tanda: u64, todos: Vec<(PathBuf, PathBuf)>) {
        let v = self.ver();
        if tanda != self.tanda.load(Ordering::SeqCst) {
            return;
        }
        let ninguno = todos.is_empty();
        {
            let c = &mut *self.cola.borrow_mut();
            c.buscando -= 1;
            v.set_buscando(c.buscando > 0);
            for (real, ruta) in todos {
                if let Some(i) = c.entradas.iter().position(|e| e.real == real) {
                    if c.entradas[i].id >= c.desde {
                        continue;
                    }
                    // Se vuelve a convertir: lo de la otra vez ya no interesa
                    c.entradas.remove(i);
                }
                let id = c.siguiente;
                c.siguiente += 1;
                let _ = self.revisiones.send(Revision { tanda, id, ruta: ruta.clone(), claves: vec![], pedida: false });
                c.entradas.push(Entrada { id, ruta, real, clave: None, probadas: 0, forzar: false, revisado: None, hecho: None });
            }
            if ninguno && c.entradas.is_empty() {
                v.set_mensaje("No hay ningún PDF en lo que has elegido.".into());
                self.esperar_por_si_llegan();
                return;
            }
        }
        self.ensenar_todos();
        v.set_pantalla(Pantalla::Lista);
        if ninguno {
            v.set_nota("No hay ningún PDF en lo último que has añadido.".into());
        }
        self.esperar_por_si_llegan();
    }

    /// `clave` es la última que se ha probado.
    fn revisado(&self, tanda: u64, id: u64, clave: Option<String>, pedida: bool, hecho: Result<Analisis, Error>) {
        if tanda != self.tanda.load(Ordering::SeqCst) {
            return;
        }
        let v = self.ver();
        {
            let mut c = self.cola.borrow_mut();
            if pedida {
                if c.pidiendo != Some(id) {
                    return; // Se ha cancelado mientras se comprobaba
                }
                v.set_comprobando_clave(false);
                let mala = hecho == Err(Error::ClaveIncorrecta);
                v.set_clave_mala(mala);
                if !mala {
                    c.pidiendo = None;
                    v.set_clave_de("".into());
                }
                // Una mala puede ser la de otra cosa: ni se guarda ni se prueba en los demás
                if hecho.is_ok()
                    && c.para_todos
                    && let Some(t) = clave.as_ref().filter(|t| !c.claves.contains(t))
                {
                    c.claves.push(t.clone());
                }
                let todas = c.claves.len();
                if let Some(e) = c.entrada(id) {
                    e.probadas = todas;
                }
            }
            let Some(e) = c.entrada(id) else { return };
            (e.clave, e.revisado) = match hecho {
                Err(Error::ClaveIncorrecta) => (None, Some(Err(Error::Protegido))),
                hecho => (clave, Some(hecho)),
            };
        }
        self.ensenar(id);
        self.probar_claves(tanda);
        self.esperar_por_si_llegan();
    }

    /// Prueba en los PDF protegidos las contraseñas ya escritas que aún no se hayan probado en ellos.
    fn probar_claves(&self, tanda: u64) {
        let mut van = Vec::new();
        {
            let c = &mut *self.cola.borrow_mut();
            let pidiendo = c.pidiendo;
            for e in c.entradas.iter_mut().filter(|e| e.probadas < c.claves.len() && e.revisado == Some(Err(Error::Protegido)) && pidiendo != Some(e.id)) {
                let claves = c.claves[e.probadas..].to_vec();
                (e.probadas, e.revisado) = (c.claves.len(), None);
                let _ = self.revisiones.send(Revision { tanda, id: e.id, ruta: e.ruta.clone(), claves, pedida: false });
                van.push(e.id);
            }
        }
        van.into_iter().for_each(|id| self.ensenar(id));
    }

    /// Vuelve a empezar, solo con lo que haya llegado mientras se convertía.
    pub fn vaciar(&self) {
        self.tanda.fetch_add(1, Ordering::SeqCst);
        self.solo.set(false);
        self.sin_ver.set(false);
        self.reposo.stop();
        let esperan = std::mem::take(&mut *self.cola.borrow_mut()).esperan;
        self.ensenar_todos();
        let v = self.ver();
        v.set_buscando(false);
        v.set_mensaje("".into());
        v.set_clave_de("".into());
        v.set_esperan(false);
        v.set_pantalla(Pantalla::Inicio);
        self.anadir(esperan);
    }

    /// Qué PDF es la fila `i`.
    fn en_fila(&self, i: i32) -> Option<u64> {
        self.cola.borrow().vistas.get(usize::try_from(i).ok()?).copied()
    }

    fn con_la_fila(&self, i: i32, hacer: impl FnOnce(&mut Cola, u64)) {
        if let Some(id) = self.en_fila(i) {
            hacer(&mut self.cola.borrow_mut(), id);
        }
    }

    pub fn quitar(&self, i: i32) {
        self.con_la_fila(i, |c, id| c.entradas.retain(|e| e.id != id));
        if self.cola.borrow().entradas.is_empty() {
            return self.vaciar();
        }
        self.ensenar_todos();
    }

    pub fn forzar(&self, i: i32) {
        self.con_la_fila(i, |c, id| {
            if let Some(e) = c.entrada(id) {
                e.forzar = true;
            }
        });
        if let Some(id) = self.en_fila(i) {
            self.ensenar(id);
        }
    }

    pub fn pedir_clave(&self, i: i32) {
        let v = self.ver();
        self.con_la_fila(i, |c, id| {
            c.pidiendo = Some(id);
            v.set_clave_mala(false);
            v.set_comprobando_clave(false);
            let mas = c.entradas.iter().any(|e| e.id != id && e.revisado == Some(Err(Error::Protegido)));
            v.set_clave_para_mas(mas);
            v.set_clave_de(c.entrada(id).map(|e| nombre_de(&e.ruta)).unwrap_or_default().into());
        });
    }

    /// Con `para_todos`, si es buena se prueba también en los demás.
    pub fn dar_clave(&self, clave: &str, para_todos: bool) {
        let mut c = self.cola.borrow_mut();
        c.para_todos = para_todos;
        let Some(id) = c.pidiendo else { return };
        let Some(ruta) = c.entrada(id).map(|e| e.ruta.clone()) else { return };
        self.ver().set_comprobando_clave(true);
        let _ = self.revisiones.send(Revision { tanda: self.tanda.load(Ordering::SeqCst), id, ruta, claves: vec![clave.to_string()], pedida: true });
    }

    pub fn dejar_clave(&self) {
        self.cola.borrow_mut().pidiendo = None;
        self.ver().set_clave_de("".into());
        // Las que se hayan escrito para otro mientras tanto
        self.probar_claves(self.tanda.load(Ordering::SeqCst));
    }

    /// Convierte los que se pueden convertir, con la configuración de este momento.
    pub fn convertir(&self) {
        let v = self.ver();
        let a = v.get_ajustes();
        let encargos: Vec<Encargo> = {
            let c = &mut *self.cola.borrow_mut();
            let mut elegidos = Vec::new();
            // Al convertir solo, los de la tanda anterior siguen en la lista
            for e in c.entradas.iter_mut().filter(|e| e.hecho.is_none() && se_convierte(situacion(e, &a).0)) {
                e.hecho = Some(Hecho::EnEspera);
                elegidos.push(Encargo { id: e.id, ruta: e.ruta.clone(), clave: e.clave.clone(), forzar: e.forzar });
            }
            elegidos
        };
        if encargos.is_empty() {
            return self.ensenar_todos();
        }
        self.ensenar_solo(encargos.iter().map(|e| e.id).collect());
        v.set_hechos(0);
        v.set_cancelando(false);
        v.set_pantalla(Pantalla::Convirtiendo);
        self.parada.parar.store(false, Ordering::SeqCst);
        self.parada.ocupado.store(true, Ordering::SeqCst);
        let _ = self.conversiones.send((encargos, a));
    }

    /// Convierte unos PDF en cuanto estén revisados. Si llegan más, también.
    pub fn convertir_solo(&self, rutas: Vec<PathBuf>) {
        if !self.solo.get() && self.ver().get_pantalla() != Pantalla::Convirtiendo {
            if self.sin_ver.get() {
                let c = &mut *self.cola.borrow_mut();
                c.desde = c.siguiente;
            } else {
                self.vaciar();
            }
        }
        self.solo.set(true);
        self.anadir(rutas);
    }

    /// Ya se sabe qué ha salido: lo próximo empieza otra lista.
    pub fn visto(&self) {
        self.sin_ver.set(false);
    }

    pub fn al_avanzar_solo(&self, hacer: fn(Paso)) {
        self.al_avanzar.set(Some(hacer));
    }

    fn contar_paso(&self, p: Paso) {
        if let Some(hacer) = self.al_avanzar.get() {
            hacer(p);
        }
    }

    fn esperar_por_si_llegan(&self) {
        if self.solo.get() {
            self.reposo.start(TimerMode::SingleShot, REPOSO, || {
                if let Some(t) = TRABAJO.with_borrow(Clone::clone) {
                    t.empezar_solo();
                }
            });
        }
    }

    fn empezar_solo(&self) {
        let v = self.ver();
        // Si falta algo por revisar, se vuelve a intentar cuando esté
        if !self.solo.get() || v.get_pantalla() == Pantalla::Convirtiendo || self.cola.borrow().buscando > 0 || v.get_revisando() {
            return;
        }
        self.convertir();
        if v.get_pantalla() == Pantalla::Convirtiendo {
            self.contar_paso(Paso::Va { hechos: 0, total: self.filas.row_count() as i32 });
        } else if self.cola.borrow().entradas.iter().any(|e| e.hecho.is_some()) {
            // No había nada más que convertir, pero sí lo de antes
            self.acabado(false);
        } else {
            self.fin_solo(false);
        }
    }

    fn fin_solo(&self, cancelado: bool) {
        let v = self.ver();
        self.solo.set(false);
        self.sin_ver.set(!v.window().is_visible());
        let c = self.cola.borrow();
        let ultimas: Vec<&Entrada> = c.entradas.iter().filter(|e| e.id >= c.desde).collect();
        let p = parte(&ultimas, &v.get_ajustes(), cancelado);
        drop(c);
        self.contar_paso(p);
    }

    /// Lo deja, esté revisando o convirtiendo.
    pub fn cancelar_solo(&self) {
        if self.ver().get_pantalla() == Pantalla::Convirtiendo {
            return self.cancelar();
        }
        // Lo de antes, si nadie lo ha visto, se queda
        self.tanda.fetch_add(1, Ordering::SeqCst);
        self.reposo.stop();
        let queda = {
            let c = &mut *self.cola.borrow_mut();
            c.entradas.retain(|e| e.id < c.desde);
            (c.desde, c.buscando, c.esperan) = (c.siguiente, 0, Vec::new());
            let hechos = c.entradas.iter().any(|e| e.hecho.is_some());
            if c.entradas.is_empty() { Pantalla::Inicio } else if hechos { Pantalla::Resumen } else { Pantalla::Lista }
        };
        self.ensenar_todos();
        let v = self.ver();
        v.set_buscando(false);
        v.set_esperan(false);
        v.set_pantalla(queda);
        self.fin_solo(true);
    }

    pub fn cancelar(&self) {
        self.ver().set_cancelando(true);
        self.parada.parar();
    }

    pub fn convirtiendo(&self) -> bool {
        self.ver().get_pantalla() == Pantalla::Convirtiendo || self.parada.ocupado.load(Ordering::SeqCst)
    }

    /// Antes de salir: corta lo que haya a medias y espera a que no quede nada sin cerrar.
    pub fn terminar(&self) {
        self.parada.parar();
        let empezado = Instant::now();
        while self.parada.ocupado.load(Ordering::SeqCst) && empezado.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn avanza(&self, id: u64, hecho: Hecho) {
        let terminado = !matches!(hecho, Hecho::Convirtiendo | Hecho::EnEspera);
        if let Some(e) = self.cola.borrow_mut().entrada(id) {
            e.hecho = Some(hecho);
        }
        self.ensenar(id);
        if terminado {
            let v = self.ver();
            v.set_hechos(v.get_hechos() + 1);
            if self.solo.get() {
                self.contar_paso(Paso::Va { hechos: v.get_hechos(), total: self.filas.row_count() as i32 });
            }
        }
    }

    fn acabado(&self, cancelado: bool) {
        let v = self.ver();
        let convertidos = {
            let c = &mut *self.cola.borrow_mut();
            let empezados = c.entradas.iter().any(|e| matches!(e.hecho, Some(Hecho::Convertido(..) | Hecho::YaExistia(_) | Hecho::Fallo(_))));
            if cancelado && !empezados {
                // No se ha hecho nada: la lista sigue como estaba
                c.entradas.iter_mut().for_each(|e| e.hecho = None);
                None
            } else {
                c.claves.clear();
                for e in &mut c.entradas {
                    e.clave = None;
                    if matches!(e.hecho, Some(Hecho::EnEspera)) {
                        e.hecho = Some(Hecho::Fallo(Error::Cancelado));
                    }
                }
                Some(c.entradas.iter().filter(|e| matches!(e.hecho, Some(Hecho::Convertido(..)))).count())
            }
        };
        self.ensenar_todos();
        let Some(convertidos) = convertidos else {
            v.set_pantalla(Pantalla::Lista);
            v.set_esperan(false);
            let esperan = std::mem::take(&mut self.cola.borrow_mut().esperan);
            if self.solo.get() {
                return self.fin_solo(true);
            }
            return self.anadir(esperan);
        };
        v.set_convertidos(convertidos as i32);
        v.set_cancelado(cancelado);
        self.apuntar_guardados();
        let c = self.cola.borrow();
        self.decir_donde(c.entradas.iter().filter(|e| matches!(e.hecho, Some(Hecho::Convertido(..)))).filter_map(destino).collect());
        drop(c);
        v.set_pantalla(Pantalla::Resumen);
        if self.solo.get() {
            let esperan = std::mem::take(&mut self.cola.borrow_mut().esperan);
            v.set_esperan(false);
            if !cancelado && !esperan.is_empty() {
                return self.anadir(esperan);
            }
            self.fin_solo(cancelado);
        }
        if convertidos > 0 && !cancelado && v.get_ajustes().abrir_carpeta {
            self.abrir_carpeta();
        }
    }

    /// Suma lo que acaba de salir a lo convertido desde que se abrió la app.
    fn apuntar_guardados(&self) {
        let mut g = self.guardados.borrow_mut();
        let c = self.cola.borrow();
        for e in c.entradas.iter().rev().filter(|e| e.id >= c.desde) {
            let (destino, (estado, detalle)) = match &e.hecho {
                Some(Hecho::Convertido(d, c)) => (d, resultado(c)),
                // Si se convirtió antes, dice más lo de entonces
                Some(Hecho::YaExistia(d)) if g.iter().any(|g| g.destino == *d) => continue,
                Some(Hecho::YaExistia(d)) => (d, ya_existe()),
                _ => continue,
            };
            g.retain(|g| g.destino != *destino);
            g.insert(0, Guardado { origen: e.ruta.clone(), destino: destino.clone(), estado, detalle });
        }
        self.ver().set_cuantos_guardados(g.len() as i32);
    }

    /// Enseña todo lo convertido desde que se abrió la app.
    pub fn ver_guardados(&self) {
        let g = self.guardados.borrow();
        let varias = carpetas(g.iter().map(|g| &g.destino)) > 1;
        self.filas_guardados.set_vec(
            g.iter()
                .map(|g| {
                    let (estado, detalle) = if g.destino.exists() { (g.estado, g.detalle.clone()) } else { (Estado::Error, "Ya no está donde se guardó".into()) };
                    Archivo { guardado: guardado_como(&g.destino, varias).into(), ..sin_guardar(&g.origen, estado, detalle) }
                })
                .collect::<Vec<_>>(),
        );
        self.decir_donde(g.iter().map(|g| g.destino.clone()).collect());
        self.ver().set_pantalla(Pantalla::Guardados);
    }

    /// El aviso de arriba: cuántos PDF se han guardado y dónde.
    fn decir_donde(&self, destinos: Vec<PathBuf>) {
        let (texto, carpeta) = donde(&destinos);
        let v = self.ver();
        v.set_aviso_guardados(texto.into());
        v.set_carpeta_guardados(carpeta.into());
    }

    /// El PDF editable de una fila del resumen o de los ya convertidos.
    pub fn resultado(&self, i: i32) -> Option<PathBuf> {
        if self.ver().get_pantalla() == Pantalla::Guardados {
            return Some(self.guardados.borrow().get(usize::try_from(i).ok()?)?.destino.clone());
        }
        let id = self.en_fila(i)?;
        destino(self.cola.borrow_mut().entrada(id)?)
    }

    /// La carpeta de lo que se está viendo, con el primero seleccionado.
    pub fn abrir_carpeta(&self) {
        if self.ver().get_pantalla() == Pantalla::Guardados {
            let g = self.guardados.borrow();
            if let Some(g) = g.iter().find(|g| g.destino.exists()).or(g.first()) {
                crate::sistema::ensenar(&g.destino);
            }
            return;
        }
        let c = self.cola.borrow();
        if let Some(r) = c.entradas.iter().find_map(destino).or_else(|| c.entradas.first().map(|e| e.ruta.clone())) {
            crate::sistema::ensenar(&r);
        }
    }

    /// Los límites y lo que se hace si ya existe cambian lo que dice la lista. El resumen, no: ya ha pasado.
    pub fn ajustes_cambiados(&self) {
        if self.cola.borrow().entradas.iter().all(|e| e.hecho.is_none()) {
            self.ensenar_todos();
        }
    }

    fn ensenar_todos(&self) {
        let todas = self.cola.borrow().entradas.iter().map(|e| e.id).collect();
        self.ensenar_solo(todas);
    }

    fn ensenar_solo(&self, vistas: Vec<u64>) {
        let a = self.ver().get_ajustes();
        let mut c = self.cola.borrow_mut();
        let varias = carpetas(c.entradas.iter().filter_map(hecho_en)) > 1;
        self.filas.set_vec(vistas.iter().filter_map(|id| c.entradas.iter().find(|e| e.id == *id)).map(|e| fila(e, &a, varias)).collect::<Vec<_>>());
        c.vistas = vistas;
        drop(c);
        self.contar();
    }

    fn ensenar(&self, id: u64) {
        let a = self.ver().get_ajustes();
        let mut c = self.cola.borrow_mut();
        if let (Some(i), Some(e)) = (c.vistas.iter().position(|v| *v == id), c.entrada(id)) {
            self.filas.set_row_data(i, fila(e, &a, false));
        }
        drop(c);
        self.contar();
    }

    fn contar(&self) {
        let v = self.ver();
        let cuantos = |vale: fn(Estado) -> bool| self.filas.iter().filter(|f| vale(f.estado)).count();
        v.set_convertibles(cuantos(se_convierte) as i32);
        v.set_revisando(cuantos(|e| e == Estado::Revisando) > 0);
        v.set_nota(
            match cuantos(|e| e == Estado::Firmado) {
                0 => String::new(),
                1 => "1 PDF está firmado: su copia no conservará la firma.".into(),
                n => format!("{n} PDF están firmados: sus copias no conservarán la firma."),
            }
            .into(),
        );
    }
}

fn leer(ruta: &Path) -> Result<Vec<u8>, Error> {
    let no_se_lee = |e: std::io::Error| Error::Lectura(e.kind());
    // Antes de leerlo: uno enorme llenaría la memoria
    Limites::default().comprobar(std::fs::metadata(ruta).map_err(no_se_lee)?.len(), 0)?;
    std::fs::read(ruta).map_err(no_se_lee)
}

fn revisar_todos(pendientes: &Mutex<Receiver<Revision>>, taller: &Result<Taller, Error>, tanda: &AtomicU64) {
    let siguiente = || pendientes.lock().ok()?.recv().ok();
    while let Some(Revision { tanda: suya, id, ruta, claves, pedida }) = siguiente() {
        if suya != tanda.load(Ordering::SeqCst) {
            continue;
        }
        let mut clave = None;
        let revisar = || {
            let datos = leer(&ruta)?;
            let mut hecho = Err(Error::ClaveIncorrecta);
            let mut claves = claves.into_iter().map(Some).collect::<Vec<_>>();
            if claves.is_empty() {
                claves.push(None);
            }
            for c in claves {
                // Cada intento, en un proceso nuevo
                hecho = Proceso::nuevo(taller.as_ref().map_err(Clone::clone)?)?.analizar(&datos, c.as_deref());
                clave = c;
                if hecho != Err(Error::ClaveIncorrecta) {
                    break;
                }
            }
            hecho
        };
        let hecho = revisar();
        en_la_ventana(move |t| t.revisado(suya, id, clave, pedida, hecho));
    }
}

fn convertir_todos(encargos: &Receiver<(Vec<Encargo>, Ajustes)>, taller: &Result<Taller, Error>, parada: &Parada) {
    let mut catalogo = None;
    while let Ok((encargos, a)) = encargos.recv() {
        for e in encargos {
            if parada.pedida() {
                break;
            }
            let id = e.id;
            en_la_ventana(move |t| t.avanza(id, Hecho::Convirtiendo));
            let catalogo = catalogo.get_or_insert_with(|| Catalogo::leer(&crate::carpetas_de_fuentes()));
            let hecho = match convertir(&e, &a, taller, catalogo, parada) {
                Err(Error::Cancelado) => Hecho::EnEspera,
                otro => otro.unwrap_or_else(Hecho::Fallo),
            };
            en_la_ventana(move |t| t.avanza(id, hecho));
        }
        *parada.freno.lock().unwrap_or_else(|e| e.into_inner()) = None;
        parada.ocupado.store(false, Ordering::SeqCst);
        let cancelado = parada.pedida();
        en_la_ventana(move |t| t.acabado(cancelado));
    }
}

fn convertir(e: &Encargo, a: &Ajustes, taller: &Result<Taller, Error>, catalogo: &Catalogo, parada: &Parada) -> Result<Hecho, Error> {
    let Some(destino) = ajustes::si_existe(a).destino(&e.ruta) else {
        return Ok(Hecho::YaExistia(nucleo::ruta_editable(&e.ruta)));
    };
    let datos = leer(&e.ruta)?;
    let mut p = Proceso::nuevo(taller.as_ref().map_err(Clone::clone)?)?;
    if !parada.vigilar(&p) {
        return Err(Error::Cancelado);
    }
    let paginas = ajustes::max_paginas(a).filter(|_| !e.forzar);
    let op = Opciones { clave: e.clave.as_deref(), mantener_clave: a.mantener_clave, limites: Limites { paginas, ..Limites::default() }, enlaces_editables: a.enlaces_editables };
    let mut c = p.convertir(catalogo, &datos, &op)?;
    if parada.pedida() {
        return Err(Error::Cancelado);
    }
    nucleo::escribir_seguro(&destino, &std::mem::take(&mut c.pdf))?;
    Ok(Hecho::Convertido(destino, c))
}

// --- Lo que se lee en cada fila ---

fn se_convierte(e: Estado) -> bool {
    matches!(e, Estado::Listo | Estado::Firmado)
}

fn nombre_de(ruta: &Path) -> String {
    ruta.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Dónde está su PDF editable, si ya se ha convertido.
fn hecho_en(e: &Entrada) -> Option<&PathBuf> {
    match &e.hecho {
        Some(Hecho::Convertido(d, _) | Hecho::YaExistia(d)) => Some(d),
        _ => None,
    }
}

fn destino(e: &Entrada) -> Option<PathBuf> {
    hecho_en(e).cloned().or_else(|| Some(nucleo::ruta_editable(&e.ruta)).filter(|d| d.exists()))
}

fn carpeta_de(ruta: &Path) -> String {
    ruta.parent().map(|c| c.display().to_string()).unwrap_or_default()
}

/// En cuántas carpetas distintas están.
fn carpetas<'a>(rutas: impl Iterator<Item = &'a PathBuf>) -> usize {
    rutas.filter_map(|r| r.parent()).collect::<std::collections::HashSet<_>>().len()
}

/// Cuántos PDF se han guardado y, si es una sola, la carpeta.
fn donde(destinos: &[PathBuf]) -> (String, String) {
    let cuantos = cuenta(destinos.len(), "PDF guardado", "PDF guardados");
    match (destinos, carpetas(destinos.iter())) {
        ([], _) => Default::default(),
        ([primero, ..], 1) => (format!("{cuantos} en esta carpeta:"), carpeta_de(primero)),
        (_, n) => (format!("{cuantos} en {n} carpetas, cada uno junto a su original"), String::new()),
    }
}

/// La carpeta solo se dice si no están todos en la misma: entonces ya va en el aviso de arriba.
fn guardado_como(destino: &Path, con_carpeta: bool) -> String {
    let nombre = nombre_de(destino);
    if con_carpeta { format!("Guardado como {nombre}\nen {}", carpeta_de(destino)) } else { format!("Guardado como {nombre}") }
}

fn sin_guardar(ruta: &Path, estado: Estado, detalle: String) -> Archivo {
    Archivo { nombre: nombre_de(ruta).into(), carpeta: carpeta_de(ruta).into(), estado, detalle: detalle.into(), guardado: "".into() }
}

fn fila(e: &Entrada, a: &Ajustes, varias: bool) -> Archivo {
    let (estado, detalle) = match &e.hecho {
        None => situacion(e, a),
        Some(Hecho::EnEspera) => (Estado::EnEspera, "En espera".into()),
        Some(Hecho::Convirtiendo) => (Estado::Convirtiendo, "Convirtiendo…".into()),
        Some(Hecho::Convertido(_, c)) => resultado(c),
        Some(Hecho::YaExistia(_)) => ya_existe(),
        Some(Hecho::Fallo(f)) => fallo(f),
    };
    Archivo { guardado: hecho_en(e).map(|d| guardado_como(d, varias)).unwrap_or_default().into(), ..sin_guardar(&e.ruta, estado, detalle) }
}

fn cuenta(n: usize, uno: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { uno } else { varios })
}

fn paginas(n: usize) -> String {
    cuenta(n, "página", "páginas")
}

fn ya_existe() -> (Estado, String) {
    (Estado::YaExiste, "Ya tiene su PDF editable: se deja como está".into())
}

fn fallo(e: &Error) -> (Estado, String) {
    match e {
        Error::Cancelado => (Estado::EnEspera, "No se ha llegado a convertir".into()),
        Error::Protegido => (Estado::Protegido, "Protegido con contraseña".into()),
        Error::Escaneado => (Estado::Escaneado, "Escaneado: faltan los archivos que leen el texto".into()),
        Error::SinTexto => (Estado::Escaneado, "No tiene texto que se pueda convertir en campos".into()),
        Error::Limite(Limite::Tamano) => (Estado::Error, format!("Ocupa más de {} MB", Limites::default().bytes.unwrap_or(0) >> 20)),
        Error::SinPdfium => (Estado::Error, "Falta pdfium.dll junto al programa".into()),
        e => {
            let t = e.to_string();
            let mut letras = t.chars();
            (Estado::Error, letras.next().map(|c| c.to_uppercase().chain(letras).collect()).unwrap_or_default())
        }
    }
}

/// Qué se va a hacer con un PDF de la lista.
fn situacion(e: &Entrada, a: &Ajustes) -> (Estado, String) {
    let hecho = match &e.revisado {
        None => return (Estado::Revisando, "Revisando…".into()),
        Some(Err(e)) => return fallo(e),
        Some(Ok(hecho)) => hecho,
    };
    let (n, escaneadas) = (hecho.paginas.len(), hecho.cuantas(Pagina::Escaneada));
    if hecho.cuantas(Pagina::Digital) + escaneadas == 0 {
        return fallo(&Error::SinTexto);
    }
    if ajustes::si_existe(a).destino(&e.ruta).is_none() {
        return ya_existe();
    }
    if let Some(m) = ajustes::max_paginas(a).filter(|m| n > *m && !e.forzar) {
        return (Estado::Limite, format!("{}: supera el límite de {m}", paginas(n)));
    }
    let mut t = paginas(n);
    if escaneadas > 0 {
        let cuales = if escaneadas == n { "Escaneado".into() } else { cuenta(escaneadas, "escaneada", "escaneadas") };
        t += &format!(" · {cuales}: se leerá el texto y habrá que revisarlo");
    }
    if e.clave.is_some() {
        t += " · Con contraseña";
    }
    if hecho.firmas > 0 {
        return (Estado::Firmado, t + " · Firmado digitalmente");
    }
    (Estado::Listo, t)
}

/// Qué se dice al terminar, si no hay ventana.
fn parte(entradas: &[&Entrada], a: &Ajustes, cancelado: bool) -> Paso {
    let (mut convertidos, mut firmados, mut leidos, mut ya, mut con_clave, mut resto) = (0, 0, 0, 0, 0, 0);
    for e in entradas {
        match &e.hecho {
            Some(Hecho::Convertido(_, c)) => {
                convertidos += 1;
                firmados += usize::from(c.quitado.firmas > 0);
                leidos += usize::from(c.reconocidas > 0);
            }
            Some(Hecho::YaExistia(_)) => ya += 1,
            Some(_) => resto += 1,
            None => match situacion(e, a).0 {
                Estado::YaExiste => ya += 1,
                Estado::Protegido => con_clave += 1,
                _ => resto += 1,
            },
        }
    }
    let partes: Vec<String> = [
        (convertidos, "PDF convertido", "PDF convertidos"),
        (firmados, "ha perdido la firma digital", "han perdido la firma digital"),
        (leidos, "escaneado: revisa su texto", "escaneados: revisa su texto"),
        (ya, "ya tenía su PDF editable", "ya tenían su PDF editable"),
        (con_clave, "pide contraseña", "piden contraseña"),
        (resto, "sin convertir", "sin convertir"),
    ]
    .into_iter()
    .filter(|(n, ..)| *n > 0)
    .map(|(n, uno, varios)| cuenta(n, uno, varios))
    .collect();
    Paso::Fin {
        titulo: if cancelado { "Conversión cancelada" } else if convertidos > 0 { "Conversión terminada" } else { "No se ha convertido ningún PDF" }.into(),
        texto: if !partes.is_empty() { partes.join(" · ") } else if cancelado { "No se ha convertido nada".into() } else { "No hay ningún PDF en lo que has elegido".into() },
        bien: !cancelado && con_clave + resto == 0 && convertidos + ya > 0,
    }
}

/// Qué ha salido de una conversión.
fn resultado(c: &Convertido) -> (Estado, String) {
    let revisar = c.fidelidad < FIDELIDAD_MINIMA;
    let mut t = String::from("Convertido");
    if revisar {
        // Hacia abajo: 97,96 no puede leerse como 98
        t += &format!(", revisar: se ve igual al {} %", format!("{:.1}", (c.fidelidad * 1000.0).floor() / 10.0).replace('.', ","));
    }
    for (pasa, que) in [(c.quitado.firmas > 0, "la firma digital"), (c.quitado.activo, "JavaScript ni acciones automáticas"), (c.quitado.adjuntos, "adjuntos")] {
        if pasa {
            t += &format!(", sin {que}");
        }
    }
    // El texto leído de una imagen puede tener errores
    if c.reconocidas > 0 {
        let cual = if c.reconocidas == c.paginas { ": estaba escaneado".into() } else { format!(" de {}", cuenta(c.reconocidas, "página escaneada", "páginas escaneadas")) };
        t += &format!(", revisa el texto{cual}");
    }
    t += &format!(" · {} · {}", paginas(c.paginas), cuenta(c.campos, "campo", "campos"));
    if c.escaneadas > 0 {
        t += &format!(" · {} sin convertir", cuenta(c.escaneadas, "página escaneada", "páginas escaneadas"));
    }
    if c.letras_fijas > 0 {
        t += &format!(" · {} de {} letras no se pueden editar", c.letras_fijas, c.letras);
    }
    (if revisar || c.reconocidas + c.escaneadas > 0 { Estado::Revisar } else { Estado::Convertido }, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nucleo::Quitado;

    fn entrada(revisado: Option<Result<Analisis, Error>>) -> Entrada {
        Entrada { id: 0, ruta: "/no existe/a.pdf".into(), real: "/no existe/a.pdf".into(), clave: None, probadas: 0, forzar: false, revisado, hecho: None }
    }

    fn con(paginas: &[(Pagina, usize)], firmas: usize) -> Entrada {
        entrada(Some(Ok(Analisis { paginas: paginas.iter().flat_map(|(p, n)| vec![*p; *n]).collect(), firmas })))
    }

    #[test]
    fn lo_que_dice_la_lista() {
        use Pagina::*;
        let a = ajustes::de_fabrica();
        let dice = |e: &Entrada| situacion(e, &a);
        assert_eq!(dice(&entrada(None)).0, Estado::Revisando);
        assert_eq!(dice(&con(&[(Digital, 12)], 0)), (Estado::Listo, "12 páginas".into()));
        assert_eq!(dice(&con(&[(Digital, 1)], 2)), (Estado::Firmado, "1 página · Firmado digitalmente".into()));
        assert_eq!(dice(&con(&[(Digital, 1), (Escaneada, 1)], 0)), (Estado::Listo, "2 páginas · 1 escaneada: se leerá el texto y habrá que revisarlo".into()));
        assert_eq!(dice(&con(&[(Digital, 1), (Escaneada, 2)], 0)).1, "3 páginas · 2 escaneadas: se leerá el texto y habrá que revisarlo");
        assert_eq!(dice(&con(&[(Escaneada, 2)], 0)), (Estado::Listo, "2 páginas · Escaneado: se leerá el texto y habrá que revisarlo".into()));
        assert_eq!(dice(&con(&[(Vacia, 2)], 0)).1, "No tiene texto que se pueda convertir en campos");
        assert_eq!(dice(&entrada(Some(Err(Error::Protegido)))).0, Estado::Protegido);
        assert_eq!(dice(&entrada(Some(Err(Error::NoEsPdf)))), (Estado::Error, "No es un PDF".into()));

        let mut largo = con(&[(Digital, 84)], 0);
        assert_eq!(dice(&largo), (Estado::Limite, "84 páginas: supera el límite de 30".into()));
        assert_eq!(situacion(&largo, &Ajustes { max_paginas: 0, ..a.clone() }).0, Estado::Listo);
        assert_eq!(situacion(&largo, &Ajustes { max_paginas: 84, ..a.clone() }).0, Estado::Listo);
        largo.forzar = true;
        assert_eq!(dice(&largo), (Estado::Listo, "84 páginas".into()));
    }

    #[test]
    fn lo_que_avisa_sin_ventana() {
        let a = ajustes::de_fabrica();
        let dice = |e: &[Entrada], cancelado| match parte(&e.iter().collect::<Vec<_>>(), &a, cancelado) {
            Paso::Fin { titulo, texto, bien } => (titulo, texto, bien),
            Paso::Va { .. } => unreachable!(),
        };
        let hecho = |firmas| Entrada {
            hecho: Some(Hecho::Convertido("/a-editable.pdf".into(), Convertido { quitado: Quitado { firmas, ..Default::default() }, ..convertido() })),
            ..entrada(None)
        };
        assert_eq!(dice(&[], false), ("No se ha convertido ningún PDF".into(), "No hay ningún PDF en lo que has elegido".into(), false));
        assert_eq!(dice(&[hecho(0)], false), ("Conversión terminada".into(), "1 PDF convertido".into(), true));
        let protegido = || entrada(Some(Err(Error::Protegido)));
        assert_eq!(
            dice(&[hecho(0), hecho(1), protegido(), entrada(Some(Err(Error::SinTexto)))], false),
            ("Conversión terminada".into(), "2 PDF convertidos · 1 ha perdido la firma digital · 1 pide contraseña · 1 sin convertir".into(), false)
        );
        assert_eq!(dice(&[protegido()], false), ("No se ha convertido ningún PDF".into(), "1 pide contraseña".into(), false));
        assert_eq!(dice(&[], true), ("Conversión cancelada".into(), "No se ha convertido nada".into(), false));
    }

    #[test]
    fn donde_se_ha_guardado() {
        let dice = |r: &[&str]| donde(&r.iter().map(PathBuf::from).collect::<Vec<_>>());
        assert_eq!(dice(&[]), (String::new(), String::new()));
        assert_eq!(dice(&["/a/x.pdf"]), ("1 PDF guardado en esta carpeta:".into(), "/a".into()));
        assert_eq!(dice(&["/a/x.pdf", "/a/y.pdf"]), ("2 PDF guardados en esta carpeta:".into(), "/a".into()));
        assert_eq!(dice(&["/a/x.pdf", "/a/b/y.pdf"]), ("2 PDF guardados en 2 carpetas, cada uno junto a su original".into(), String::new()));
        assert_eq!(guardado_como(Path::new("/a/x.pdf"), false), "Guardado como x.pdf");
        assert_eq!(guardado_como(Path::new("/a/x.pdf"), true), "Guardado como x.pdf\nen /a");
    }

    fn convertido() -> Convertido {
        Convertido {
            pdf: vec![],
            paginas: 1,
            escaneadas: 0,
            reconocidas: 0,
            campos: 48,
            fidelidad: 0.999,
            campos_misma_letra: 48,
            campos_completados: 0,
            letras_fijas: 0,
            letras: 900,
            motivos: Default::default(),
            quitado: Quitado { firmas: 1, activo: false, adjuntos: false },
        }
    }

    #[test]
    fn lo_que_dice_el_resumen() {
        let c = convertido();
        assert_eq!(resultado(&c), (Estado::Convertido, "Convertido, sin la firma digital · 1 página · 48 campos".into()));
        let c = Convertido { fidelidad: 0.9796, quitado: Quitado::default(), letras_fijas: 3, ..c };
        assert_eq!(resultado(&c), (Estado::Revisar, "Convertido, revisar: se ve igual al 97,9 % · 1 página · 48 campos · 3 de 900 letras no se pueden editar".into()));
        let c = Convertido { fidelidad: 1.0, paginas: 3, escaneadas: 2, letras_fijas: 0, ..c };
        assert_eq!(resultado(&c), (Estado::Revisar, "Convertido · 3 páginas · 48 campos · 2 páginas escaneadas sin convertir".into()));
        let c = Convertido { escaneadas: 0, reconocidas: 1, ..c };
        assert_eq!(resultado(&c), (Estado::Revisar, "Convertido, revisa el texto de 1 página escaneada · 3 páginas · 48 campos".into()));
        let c = Convertido { reconocidas: 3, ..c };
        assert_eq!(resultado(&c), (Estado::Revisar, "Convertido, revisa el texto: estaba escaneado · 3 páginas · 48 campos".into()));
    }
}
