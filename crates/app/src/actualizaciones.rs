//! Las actualizaciones en la ventana: el aviso de Inicio y las filas de Configuración. Lo de dentro está en
//! `actualizador.rs`.
//!
//! Al abrir, si está activado y han pasado 24 horas, se busca a los 3 segundos; sin conexión no se dice nada.
//! «Actualizar» descarga, comprueba la firma, espera a que no haya nada a medias, lanza el instalador y cierra la app.

use crate::actualizador::{self, Fallo, Origen, Publicacion, Recuerdo, Version};
use crate::{Actualizacion, Ventana, sistema};
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Lo que se tarda en buscar al abrir, para no retrasar la ventana.
const AL_ABRIR: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq)]
enum Fase {
    Nada,
    Buscando,
    AlDia,
    SinConexion,
    Disponible,
    /// De 0 a 1.
    Descargando(f32),
    /// Descargada y comprobada, hasta que se pueda cerrar la app.
    Esperando,
    Fallo(Fallo),
    /// La app se acaba de actualizar.
    Actualizada,
}

/// De qué depende: en las pruebas no es ni GitHub ni el instalador de verdad.
pub struct Medios {
    pub origen: Origen,
    /// Solo la que se pone con el instalador se actualiza sola. Las demás abren la página de la versión.
    pub se_instala: bool,
    /// Dónde se descarga.
    pub carpeta: Option<PathBuf>,
    /// Lanza el instalador ya comprobado.
    pub instalar: fn(&Path) -> std::io::Result<()>,
    /// Hay algo a medias que se perdería al cerrar la app.
    pub ocupada: Box<dyn Fn() -> bool>,
}

impl Medios {
    pub fn de_verdad(ocupada: impl Fn() -> bool + 'static) -> Medios {
        // El instalador deja junto al ejecutable un archivo que lo dice; la portable, otro
        let marca = std::env::current_exe().ok().and_then(|e| std::fs::read_to_string(e.with_file_name("instalacion")).ok());
        Medios {
            origen: Origen::github(),
            se_instala: cfg!(windows) && marca.is_some_and(|m| m.trim() == "instalador"),
            carpeta: std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("PDF Editable").join("actualizacion")),
            instalar: lanzar,
            ocupada: Box::new(ocupada),
        }
    }
}

/// El instalador, sin preguntas: espera a que la app se cierre y la vuelve a abrir.
fn lanzar(instalador: &Path) -> std::io::Result<()> {
    std::process::Command::new(instalador).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/REABRIR=1"]).spawn().map(drop)
}

struct Actualizaciones {
    ventana: slint::Weak<Ventana>,
    medios: Medios,
    fase: std::cell::Cell<Fase>,
    publicacion: RefCell<Option<Publicacion>>,
    descargado: RefCell<Option<PathBuf>>,
    cancelado: RefCell<Arc<AtomicBool>>,
    espera: Timer,
}

thread_local! {
    static ACTUALIZACIONES: RefCell<Option<Rc<Actualizaciones>>> = const { RefCell::new(None) };
}

/// Hace algo en el hilo de la ventana.
fn en_la_ventana(hacer: impl FnOnce(&Rc<Actualizaciones>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(a) = ACTUALIZACIONES.with_borrow(Clone::clone) {
            hacer(&a);
        }
    });
}

/// Conecta los botones y busca, si toca.
pub fn conectar(v: &Ventana, medios: Medios) {
    let a = Rc::new(Actualizaciones {
        ventana: v.as_weak(),
        medios,
        fase: Fase::Nada.into(),
        publicacion: RefCell::default(),
        descargado: RefCell::default(),
        cancelado: RefCell::default(),
        espera: Timer::default(),
    });
    ACTUALIZACIONES.set(Some(a.clone()));
    macro_rules! conectar {
        ($nombre:ident, |$a:ident| $hacer:expr) => {
            let $a = a.clone();
            v.$nombre(move || $hacer);
        };
    }
    conectar!(on_buscar_actualizaciones, |c| c.buscar(true));
    conectar!(on_actualizar, |c| c.actualizar());
    conectar!(on_novedades, |c| c.novedades());
    conectar!(on_cancelar_actualizacion, |c| c.cancelar());
    conectar!(on_dejar_actualizacion, |c| c.ensenar(c.fase.get(), false));
    a.al_abrir();
}

impl Actualizaciones {
    fn al_abrir(self: &Rc<Self>) {
        self.medios.carpeta.as_deref().map(actualizador::vaciar);
        let mut r = Recuerdo::leer();
        let nueva = r.version.is_some_and(|antes| antes < Version::actual());
        self.ensenar(if nueva { Fase::Actualizada } else { Fase::Nada }, nueva);
        if r.version != Some(Version::actual()) {
            r.version = Some(Version::actual());
            r.guardar();
        }
        if self.ventana.unwrap().get_ajustes().actualizaciones && r.toca_buscar(actualizador::ahora()) {
            let a = self.clone();
            Timer::single_shot(AL_ABRIR, move || a.buscar(false));
        }
    }

    /// Busca, descarga o espera: no se empieza otra cosa.
    fn en_marcha(&self) -> bool {
        matches!(self.fase.get(), Fase::Buscando | Fase::Descargando(_) | Fase::Esperando)
    }

    /// `a_mano`: la ha pedido el usuario, así que se le dice todo lo que pasa. Si no, solo si hay una versión nueva.
    fn buscar(&self, a_mano: bool) {
        if self.en_marcha() {
            return;
        }
        let antes = self.fase.get();
        if a_mano {
            self.ensenar(Fase::Buscando, false);
        }
        let origen = self.medios.origen.clone();
        std::thread::spawn(move || {
            let r = actualizador::buscar(&origen);
            en_la_ventana(move |a| a.encontrado(r, a_mano, antes));
        });
    }

    fn encontrado(&self, r: Result<Option<Publicacion>, Fallo>, a_mano: bool, antes: Fase) {
        // Mientras buscaba sola, se ha pulsado un botón
        if !a_mano && self.en_marcha() {
            return;
        }
        let Ok(publicada) = r else {
            if a_mano {
                self.ensenar(Fase::SinConexion, false);
            }
            return;
        };
        let mut recuerdo = Recuerdo::leer();
        recuerdo.ultima_busqueda = actualizador::ahora();
        recuerdo.guardar();
        match publicada.filter(|p| p.version > Version::actual()) {
            Some(p) => {
                if self.publicacion.borrow().as_ref() != Some(&p) {
                    self.descargado.take();
                }
                self.publicacion.replace(Some(p));
                self.ensenar(Fase::Disponible, true);
            }
            None if a_mano || antes == Fase::Nada => self.ensenar(Fase::AlDia, false),
            None => {}
        }
    }

    /// Se puede actualizar sola a lo que se ha encontrado.
    fn sola(&self) -> bool {
        self.medios.se_instala && self.medios.carpeta.is_some() && self.publicacion.borrow().as_ref().is_some_and(Publicacion::completa)
    }

    fn actualizar(self: &Rc<Self>) {
        if self.en_marcha() {
            return;
        }
        let (Some(p), Some(carpeta), true) = (self.publicacion.borrow().clone(), self.medios.carpeta.clone(), self.sola() && self.fase.get() != Fase::Fallo(Fallo::Instalar)) else {
            return self.novedades();
        };
        if self.descargado.borrow().as_ref().is_some_and(|d| d.is_file()) {
            return self.instalar_cuando_se_pueda();
        }
        self.ensenar(Fase::Descargando(0.0), true);
        let (origen, cancelado) = (self.medios.origen.clone(), Arc::<AtomicBool>::default());
        self.cancelado.replace(cancelado.clone());
        std::thread::spawn(move || {
            let mut dicho = 0.0;
            let r = actualizador::descargar(&origen, &p, &carpeta, &cancelado, &mut |va| {
                if va - dicho >= 0.01 {
                    dicho = va;
                    en_la_ventana(move |a| a.ensenar(Fase::Descargando(va), true));
                }
            });
            en_la_ventana(move |a| match r {
                Ok(d) => {
                    a.descargado.replace(Some(d));
                    a.instalar_cuando_se_pueda();
                }
                Err(Fallo::Cancelado) => a.ensenar(Fase::Disponible, true),
                Err(e) => a.ensenar(Fase::Fallo(e), true),
            });
        });
    }

    /// Ni a media conversión ni con un editor abierto, que puede tener cambios sin guardar.
    fn instalar_cuando_se_pueda(self: &Rc<Self>) {
        if !(self.medios.ocupada)() {
            return self.instalar();
        }
        self.ensenar(Fase::Esperando, true);
        let a = self.clone();
        self.espera.start(TimerMode::Repeated, Duration::from_millis(500), move || {
            if !(a.medios.ocupada)() {
                a.espera.stop();
                a.instalar();
            }
        });
    }

    fn instalar(&self) {
        let Some(instalador) = self.descargado.borrow().clone() else { return };
        match (self.medios.instalar)(&instalador) {
            Ok(()) => {
                let _ = slint::quit_event_loop();
            }
            Err(_) => self.ensenar(Fase::Fallo(Fallo::Instalar), true),
        }
    }

    /// Corta la descarga, o deja para luego la que espera.
    fn cancelar(&self) {
        self.cancelado.borrow().store(true, Ordering::SeqCst);
        if self.fase.get() == Fase::Esperando {
            self.espera.stop();
            self.ensenar(Fase::Disponible, true);
        }
    }

    fn novedades(&self) {
        let pagina = self.publicacion.borrow().as_ref().map_or_else(|| self.medios.origen.versiones(), |p| p.pagina.clone());
        sistema::abrir(pagina.as_ref());
    }

    /// `visible`: con el aviso de Inicio. En Configuración se ve siempre.
    fn ensenar(&self, fase: Fase, visible: bool) {
        self.fase.set(fase);
        let version = self.publicacion.borrow().as_ref().map_or(Version::actual(), |p| p.version);
        if let Some(v) = self.ventana.upgrade() {
            v.set_actualizacion(Actualizacion { visible, ..contar(fase, version, self.sola()) });
        }
    }
}

/// Lo que se dice en cada fase, y con qué botones.
fn contar(fase: Fase, version: Version, sola: bool) -> Actualizacion {
    let mut a = Actualizacion { avance: -1.0, ..Default::default() };
    a.texto = match fase {
        Fase::Nada => "Se buscan en GitHub, sin enviar nada tuyo".into(),
        Fase::Buscando => "Buscando…".into(),
        Fase::AlDia => "Tienes la última versión".into(),
        Fase::SinConexion => "No se ha podido buscar. Comprueba la conexión a internet".into(),
        Fase::Disponible => format!("Hay una versión nueva: {version}"),
        Fase::Descargando(va) => format!("Descargando la versión {version}: {:.0} %", va * 100.0),
        Fase::Esperando => format!("La versión {version} está lista. Se instalará cuando termine la conversión y cierres los editores"),
        Fase::Fallo(Fallo::Firma) => "La descarga no es auténtica: se ha borrado y no se ha instalado nada".into(),
        Fase::Fallo(Fallo::Escribir) => "No se ha podido guardar la descarga. Comprueba si queda espacio en el disco".into(),
        Fase::Fallo(Fallo::Instalar) => format!("No se ha podido abrir el instalador de la versión {version}. Puedes descargarlo a mano"),
        Fase::Fallo(_) => "No se ha podido descargar. Comprueba la conexión a internet".into(),
        Fase::Actualizada => format!("PDF Editable se ha actualizado a la versión {}", Version::actual()),
    }
    .into();
    a.boton = match fase {
        Fase::Disponible if sola => "Actualizar",
        Fase::Disponible | Fase::Fallo(Fallo::Instalar) => "Descargar",
        // Si no es auténtica, la misma descarga volvería a fallar
        Fase::Fallo(Fallo::Red | Fallo::Escribir) => "Reintentar",
        _ => "",
    }
    .into();
    a.novedades = matches!(fase, Fase::Disponible | Fase::Actualizada);
    a.en_marcha = matches!(fase, Fase::Buscando | Fase::Descargando(_) | Fase::Esperando);
    a.se_cancela = matches!(fase, Fase::Descargando(_) | Fase::Esperando);
    if let Fase::Descargando(va) = fase {
        a.avance = va;
    }
    (a.mal, a.bien) = (matches!(fase, Fase::Fallo(_)), fase == Fase::Actualizada);
    a
}
