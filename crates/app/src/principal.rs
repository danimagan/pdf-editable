//! La ventana principal y las del editor que se abren desde ella.

use crate::editor::{self, Control};
use crate::instancia::{self, Pedido};
use crate::sistema::Icono;
use crate::trabajo::Trabajo;
use crate::{Ajustes, Ventana, VentanaEditor, actualizaciones, ajustes, bandeja, integracion, sistema};
use aislado::Taller;
use nucleo::Error;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
use slint::{CloseRequestResponse, ComponentHandle, Timer, Window};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// Los archivos que se sueltan juntos, o que se eligen en el menú contextual, llegan de uno en uno, muy seguidos.
const ESPERA: Duration = Duration::from_millis(100);

#[derive(Clone)]
pub struct Principal {
    ventana: slint::Weak<Ventana>,
    trabajo: Rc<Trabajo>,
    taller: Result<Taller, Error>,
    editores: Rc<RefCell<Vec<(VentanaEditor, Control)>>>,
    /// Lo que está llegando, hasta que se junta.
    llegados: Rc<RefCell<Vec<PathBuf>>>,
    /// Si el menú contextual está puesto.
    con_menu: Rc<Cell<bool>>,
}

thread_local! {
    static PRINCIPAL: RefCell<Option<Principal>> = const { RefCell::new(None) };
}

/// Conecta la ventana. `taller` dice qué ejecutable se lanza para abrir los PDF: en las pruebas no es el propio.
pub fn preparar(v: &Ventana, taller: Result<Taller, Error>) -> Principal {
    v.set_version(nucleo::VERSION.into());
    v.set_ajustes(ajustes::cargar());
    v.set_tamano_sistema(sistema::tamano_texto());
    let p = Principal {
        ventana: v.as_weak(),
        trabajo: Trabajo::nuevo(v, taller.clone()),
        taller,
        editores: Rc::default(),
        llegados: Rc::default(),
        con_menu: Rc::new(Cell::new(v.get_ajustes().menu_contextual)),
    };
    macro_rules! conectar {
        ($nombre:ident, |$p:ident $(, $q:ident)*| $hacer:expr) => {
            let $p = p.clone();
            v.$nombre(move |$($q),*| $hacer);
        };
    }
    conectar!(on_elegir_pdf, |c| c.elegir(false));
    conectar!(on_elegir_carpeta, |c| c.elegir(true));
    conectar!(on_editar_otro, |c| c.elegir_para_editar());
    conectar!(on_vaciar, |c| c.trabajo.vaciar());
    conectar!(on_quitar, |c, i| c.trabajo.quitar(i));
    conectar!(on_pedir_clave, |c, i| c.trabajo.pedir_clave(i));
    conectar!(on_dar_clave, |c, t, todos| c.trabajo.dar_clave(&t, todos));
    conectar!(on_dejar_clave, |c| c.trabajo.dejar_clave());
    conectar!(on_forzar, |c, i| c.trabajo.forzar(i));
    conectar!(on_convertir, |c| c.trabajo.convertir());
    conectar!(on_cancelar, |c| c.trabajo.cancelar());
    conectar!(on_editar, |c, i| if let Some(r) = c.trabajo.resultado(i) {
        c.editar(r);
    });
    conectar!(on_abrir, |c, i| if let Some(r) = c.trabajo.resultado(i) {
        sistema::abrir(&r);
    });
    conectar!(on_abrir_carpeta, |c| c.trabajo.abrir_carpeta());
    conectar!(on_abrir_su_carpeta, |c, i| if let Some(r) = c.trabajo.resultado(i) {
        sistema::ensenar(&r);
    });
    conectar!(on_ver_guardados, |c| c.trabajo.ver_guardados());
    conectar!(on_ajustes_cambiados, |c| c.ajustes_cambiados());
    p.trabajo.al_avanzar_solo(bandeja::paso);
    v.on_abrir_enlace(|e| {
        if e.starts_with("https://") {
            sistema::abrir(e.as_str().as_ref());
        }
    });
    let al_cerrar = p.trabajo.clone();
    v.window().on_close_requested(move || {
        al_cerrar.terminar();
        CloseRequestResponse::HideWindow
    });
    p
}

impl Principal {
    fn ver(&self) -> Ventana {
        self.ventana.unwrap()
    }

    /// Añade PDF o carpetas a la lista.
    pub fn anadir(&self, rutas: Vec<PathBuf>) {
        self.trabajo.anadir(rutas);
    }

    /// Diálogo de Windows para elegir PDF o carpetas, sin parar la ventana.
    fn elegir(&self, carpetas: bool) {
        let dialogo = rfd::AsyncFileDialog::new().set_parent(&self.ver().window().window_handle());
        let t = self.trabajo.clone();
        let _ = slint::spawn_local(async move {
            let elegidos = if carpetas { dialogo.set_title("Elegir carpeta").pick_folders().await } else { dialogo.set_title("Elegir PDF").add_filter("PDF", &["pdf"]).pick_files().await };
            t.anadir(elegidos.unwrap_or_default().iter().map(|a| a.path().to_path_buf()).collect());
        });
    }

    fn elegir_para_editar(&self) {
        let dialogo = rfd::AsyncFileDialog::new().set_title("Abrir un PDF editable").add_filter("PDF", &["pdf"]).set_parent(&self.ver().window().window_handle()).pick_file();
        let p = self.clone();
        let _ = slint::spawn_local(async move {
            if let Some(a) = dialogo.await {
                p.editar(a.path().to_path_buf());
            }
        });
    }

    /// Abre el editor en su propia ventana. Si ese PDF ya está abierto, trae la suya delante.
    pub fn editar(&self, ruta: PathBuf) {
        let mut editores = self.editores.borrow_mut();
        editores.retain(|(v, _)| v.window().is_visible());
        if let Some((v, _)) = editores.iter().find(|(_, c)| c.ruta().as_ref() == Some(&ruta)) {
            return delante(v.window());
        }
        let Ok(v) = VentanaEditor::new() else { return };
        let c = editor::preparar_con(&v, self.taller.clone().ok());
        vestir(&v, &c, &self.ver().get_ajustes(), self.ver().get_tamano_sistema());
        if v.show().is_err() {
            return;
        }
        sistema::poner_icono(&v, Icono::Editor);
        delante(v.window());
        abrir_luego(&c, ruta);
        editores.push((v, c));
    }

    /// Busca versiones nuevas, si toca, y atiende a los botones.
    pub fn buscar_actualizaciones(&self) {
        let p = self.clone();
        actualizaciones::conectar(&self.ver(), actualizaciones::Medios::de_verdad(move || p.a_medias() || aislado::avisado(aislado::EN_USO)));
    }

    /// Se está convirtiendo o hay un editor abierto: si la app se cerrara, se perdería algo.
    #[doc(hidden)]
    pub fn a_medias(&self) -> bool {
        self.trabajo.convirtiendo() || self.editores.borrow().iter().any(|(v, _)| v.window().is_visible())
    }

    /// Los PDF que hay abiertos en el editor, para las pruebas.
    #[doc(hidden)]
    pub fn en_el_editor(&self) -> Vec<PathBuf> {
        self.editores.borrow().iter().filter_map(|(_, c)| c.ruta()).collect()
    }

    fn vestir_editores(&self) {
        let v = self.ver();
        for (e, c) in &*self.editores.borrow() {
            vestir(e, c, &v.get_ajustes(), v.get_tamano_sistema());
        }
    }

    fn ajustes_cambiados(&self) {
        let v = self.ver();
        self.vestir_editores();
        self.trabajo.ajustes_cambiados();
        let mut a = v.get_ajustes();
        if a.menu_contextual != self.con_menu.get() {
            match integracion::menu_contextual(a.menu_contextual) {
                Ok(()) => self.con_menu.set(a.menu_contextual),
                Err(_) => {
                    a.menu_contextual = self.con_menu.get();
                    v.set_ajustes(a);
                    v.set_mensaje("Windows no deja cambiar el menú contextual.".into());
                }
            }
        }
        if let Err(e) = ajustes::guardar(&v.get_ajustes()) {
            v.set_mensaje(format!("No se puede guardar la configuración: {e}").into());
        }
    }

    /// Espera a que lleguen todos y los añade juntos.
    fn juntar(&self, rutas: impl IntoIterator<Item = PathBuf>) {
        let primero = self.llegados.borrow().is_empty();
        self.llegados.borrow_mut().extend(rutas);
        if primero && !self.llegados.borrow().is_empty() {
            let p = self.clone();
            Timer::single_shot(ESPERA, move || {
                let rutas = p.llegados.take();
                if bandeja::puesta() { p.convertir_solo(rutas) } else { p.anadir(rutas) }
            });
        }
    }

    /// Convierte unos PDF sin esperar a que se pulse el botón.
    #[doc(hidden)]
    pub fn convertir_solo(&self, rutas: Vec<PathBuf>) {
        self.trabajo.convertir_solo(rutas);
    }

    /// Añade lo que se pide y se pone delante. Si viene del menú contextual, no hay ventana y así está en Configuración,
    /// lo convierte con solo el icono junto al reloj.
    pub fn atender(&self, pedido: Pedido) {
        let v = self.ver();
        let sin_ventana = pedido.desde_menu && v.get_ajustes().segundo_plano && !pedido.rutas.is_empty() && !v.window().is_visible();
        let (p, q, t) = (self.clone(), self.clone(), self.trabajo.clone());
        let visto = move || t.visto();
        if !sin_ventana || !bandeja::poner(move || p.ensenar(), move || q.trabajo.cancelar_solo(), visto) {
            self.ensenar();
        }
        self.juntar(pedido.rutas);
    }

    /// Enseña la ventana, delante. El icono junto al reloj ya no hace falta.
    fn ensenar(&self) {
        self.trabajo.visto();
        let _ = self.ver().show();
        sistema::poner_icono(&self.ver(), Icono::App);
        delante(self.ver().window());
        // Se puede haber pedido desde su propio menú: se quita cuando termine de atenderlo
        if bandeja::puesta() {
            let _ = slint::invoke_from_event_loop(bandeja::quitar);
        }
    }

    /// Atiende a las que se abran después. Además, vuelve a apuntar el
    /// menú contextual a este ejecutable, por si ha cambiado de sitio.
    pub fn escuchar_a_otras(&self) {
        PRINCIPAL.set(Some(self.clone()));
        instancia::escuchar(|pedido| {
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(p) = PRINCIPAL.with_borrow(Clone::clone) {
                    p.atender(pedido);
                }
            });
        });
        if self.con_menu.get() {
            let _ = integracion::menu_contextual(true);
        }
    }

    /// Lo que cuenta Windows y Slint no: los archivos que se sueltan en la ventana y, al volver a ella, si ha cambiado el
    /// tamaño del texto.
    pub fn escuchar_a_windows(&self) {
        let p = self.clone();
        self.ver().window().on_winit_window_event(move |_, evento| {
            let v = p.ver();
            match evento {
                WindowEvent::Focused(true) => {
                    v.set_tamano_sistema(sistema::tamano_texto());
                    p.vestir_editores();
                }
                WindowEvent::HoveredFile(_) => v.set_arrastrando(v.get_admite_soltar()),
                WindowEvent::HoveredFileCancelled => v.set_arrastrando(false),
                WindowEvent::DroppedFile(ruta) => {
                    v.set_arrastrando(false);
                    if v.get_admite_soltar() {
                        p.juntar([ruta.clone()]);
                    }
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }
}

/// Pone al editor la configuración que le toca.
pub fn vestir(v: &VentanaEditor, c: &Control, a: &Ajustes, tamano_sistema: i32) {
    c.limpiar_al_guardar(a.limpiar_al_guardar);
    v.set_tema(a.tema);
    v.set_escala_texto(if a.tamano_texto > 0 { a.tamano_texto } else { tamano_sistema } as f32 / 100.0);
}

/// Un editor solo, sin la ventana principal.
pub fn editor_suelto(ruta: Option<PathBuf>) -> Result<(), slint::PlatformError> {
    let v = VentanaEditor::new()?;
    let c = editor::preparar(&v);
    vestir(&v, &c, &ajustes::cargar(), sistema::tamano_texto());
    if let Some(r) = ruta {
        abrir_luego(&c, r);
    }
    v.show()?;
    sistema::poner_icono(&v, Icono::Editor);
    v.run()
}

/// Abre el PDF cuando la ventana ya tiene su tamaño, que es el que decide el zoom.
fn abrir_luego(c: &Control, ruta: PathBuf) {
    let c = c.clone();
    Timer::single_shot(Duration::from_millis(1), move || c.abrir(ruta));
}

fn delante(v: &Window) {
    v.with_winit_window(|w| {
        w.set_minimized(false);
        w.focus_window();
    });
}
