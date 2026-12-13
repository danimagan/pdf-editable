//! La ventana principal y las del editor que se abren desde ella.

use crate::editor::{self, Control};
use crate::trabajo::Trabajo;
use crate::{Ajustes, Ventana, VentanaEditor, ajustes, sistema};
use aislado::Taller;
use nucleo::Error;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
use slint::{CloseRequestResponse, ComponentHandle, Timer, Window};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

/// Los archivos que se sueltan juntos llegan de uno en uno, muy seguidos.
const ESPERA: Duration = Duration::from_millis(100);

#[derive(Clone)]
pub struct Principal {
    ventana: slint::Weak<Ventana>,
    trabajo: Rc<Trabajo>,
    taller: Result<Taller, Error>,
    editores: Rc<RefCell<Vec<(VentanaEditor, Control)>>>,
}

/// Conecta la ventana. `taller` dice qué ejecutable se lanza para abrir los PDF: en las pruebas no es el propio.
pub fn preparar(v: &Ventana, taller: Result<Taller, Error>) -> Principal {
    v.set_version(nucleo::VERSION.into());
    v.set_ajustes(ajustes::cargar());
    v.set_tamano_sistema(sistema::tamano_texto());
    let p = Principal { ventana: v.as_weak(), trabajo: Trabajo::nuevo(v, taller.clone()), taller, editores: Rc::default() };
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
    conectar!(on_dar_clave, |c, t| c.trabajo.dar_clave(&t));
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
    conectar!(on_ajustes_cambiados, |c| c.ajustes_cambiados());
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
        delante(v.window());
        abrir_luego(&c, ruta);
        editores.push((v, c));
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
        if let Err(e) = ajustes::guardar(&v.get_ajustes()) {
            v.set_mensaje(format!("No se puede guardar la configuración: {e}").into());
        }
    }

    /// Lo que cuenta Windows y Slint no: los archivos que se sueltan en la ventana y, al volver a ella, si ha cambiado el
    /// tamaño del texto.
    pub fn escuchar_a_windows(&self) {
        let soltados: Rc<RefCell<Vec<PathBuf>>> = Rc::default();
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
                    let primero = soltados.borrow().is_empty();
                    soltados.borrow_mut().push(ruta.clone());
                    if primero {
                        let (p, soltados) = (p.clone(), soltados.clone());
                        Timer::single_shot(ESPERA, move || {
                            let rutas = soltados.take();
                            if p.ver().get_admite_soltar() {
                                p.anadir(rutas);
                            }
                        });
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
