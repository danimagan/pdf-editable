//! El proceso aislado visto desde el programa.

use crate::Taller;
use crate::mensajes::{Canal, Orden, Respuesta};
use crate::sistema::{self, Hijo};
use nucleo::{Analisis, Catalogo, Convertido, Error, Limite, Opciones};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Lo que se espera a lo que tendría que ser rápido.
pub(crate) const ESPERA: Duration = Duration::from_secs(60);
/// Lo que se deja de más a una conversión para que se pare ella sola y cuente por qué.
const MARGEN: Duration = Duration::from_secs(30);

/// Un proceso aislado. Se usa uno nuevo con cada PDF: así uno malicioso no llega a los demás. Al soltarlo, se cierra.
pub struct Proceso {
    canal: Canal,
    vigia: Arc<Vigia>,
    con_fuentes: bool,
}

/// Para un proceso desde otro hilo.
pub struct Freno(Arc<Vigia>);

impl Freno {
    /// Lo que esté haciendo se corta en el momento y da [`Error::Cancelado`].
    pub fn parar(&self) {
        self.0.estado().cancelado = true;
        self.0.hijo.matar();
    }
}

/// Cierra el proceso si tarda demasiado.
struct Vigia {
    hijo: Hijo,
    estado: Mutex<Plazo>,
    aviso: Condvar,
}

#[derive(Default)]
struct Plazo {
    hasta: Option<Instant>,
    vencido: bool,
    cancelado: bool,
    terminar: bool,
}

impl Vigia {
    fn estado(&self) -> MutexGuard<'_, Plazo> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn poner(&self, cambiar: impl FnOnce(&mut Plazo)) {
        cambiar(&mut self.estado());
        self.aviso.notify_one();
    }

    fn vigilar(&self) {
        let mut p = self.estado();
        while !p.terminar {
            let queda = p.hasta.map(|h| h.saturating_duration_since(Instant::now()));
            p = match queda {
                Some(Duration::ZERO) => {
                    (p.vencido, p.hasta) = (true, None);
                    self.hijo.matar();
                    p
                }
                Some(q) => self.aviso.wait_timeout(p, q).unwrap_or_else(|e| e.into_inner()).0,
                None => self.aviso.wait(p).unwrap_or_else(|e| e.into_inner()),
            };
        }
    }
}

impl Drop for Proceso {
    fn drop(&mut self) {
        self.vigia.poner(|p| p.terminar = true);
        self.vigia.hijo.matar();
    }
}

impl Proceso {
    pub fn nuevo(t: &Taller) -> Result<Proceso, Error> {
        Proceso::nuevo_con(t, ESPERA)
    }

    /// Lo mismo, con otro plazo para arrancar. Para las pruebas.
    #[doc(hidden)]
    pub fn nuevo_con(t: &Taller, plazo: Duration) -> Result<Proceso, Error> {
        let (hijo, canal, pdfium) = sistema::lanzar(t).ok_or(Error::SinAislar)?;
        let vigia = Arc::new(Vigia { hijo, estado: Mutex::default(), aviso: Condvar::new() });
        let suyo = vigia.clone();
        std::thread::spawn(move || suyo.vigilar());
        let mut p = Proceso { canal, vigia, con_fuentes: false };
        match p.pedir(&Orden::Empezar { pdfium }, &[], None, Some(plazo)) {
            Ok(_) => Ok(p),
            Err(Error::Detenido | Error::Limite(_)) => Err(Error::SinAislar),
            Err(e) => Err(e),
        }
    }

    pub fn freno(&self) -> Freno {
        Freno(self.vigia.clone())
    }

    pub fn analizar(&mut self, datos: &[u8], clave: Option<&str>) -> Result<Analisis, Error> {
        match self.pedir(&Orden::Analizar { clave: clave.map(str::to_string) }, datos, None, Some(ESPERA))? {
            (Respuesta::Analisis(a), _) => Ok(a),
            _ => Err(Error::Detenido),
        }
    }

    pub fn convertir(&mut self, catalogo: &Catalogo, datos: &[u8], op: &Opciones) -> Result<Convertido, Error> {
        let &Opciones { clave, mantener_clave, limites, enlaces_editables } = op;
        limites.comprobar(datos.len() as u64, 0)?;
        let orden = Orden::Convertir { clave: clave.map(str::to_string), mantener_clave, limites, enlaces_editables };
        match self.pedir(&orden, datos, Some(catalogo), limites.tiempo.map(|t| t + MARGEN))? {
            (Respuesta::Convertido(c), pdf) if nucleo::es_pdf(&pdf) => Ok(Convertido { pdf, ..c }),
            _ => Err(Error::Detenido),
        }
    }

    /// Da una orden y espera la respuesta. Mientras, presta las fuentes que pida, si se le deja un catálogo.
    pub(crate) fn pedir(&mut self, orden: &Orden, datos: &[u8], catalogo: Option<&Catalogo>, plazo: Option<Duration>) -> Result<(Respuesta, Vec<u8>), Error> {
        self.vigia.poner(|p| p.hasta = plazo.map(|t| Instant::now() + t));
        let hecho = self.hablar(orden, datos, catalogo);
        self.vigia.poner(|p| p.hasta = None);
        match hecho {
            Ok((Respuesta::Error(e), _)) => Err(e),
            Ok(r) => Ok(r),
            Err(_) => Err(match &*self.vigia.estado() {
                Plazo { cancelado: true, .. } => Error::Cancelado,
                Plazo { vencido: true, .. } => Error::Limite(Limite::Tiempo),
                _ => Error::Detenido,
            }),
        }
    }

    fn hablar(&mut self, orden: &Orden, datos: &[u8], catalogo: Option<&Catalogo>) -> std::io::Result<(Respuesta, Vec<u8>)> {
        if let Some(c) = catalogo
            && !self.con_fuentes
        {
            self.canal.enviar(&Orden::Fuentes(c.lista()), &[])?;
            self.canal.recibir::<Respuesta>()?;
            self.con_fuentes = true;
        }
        self.canal.enviar(orden, datos)?;
        loop {
            // Las peticiones pueden venir de un PDF malicioso: el catálogo solo da fuentes suyas
            match self.canal.recibir()? {
                (Respuesta::PideFuente(llave), _) => {
                    let b = catalogo.and_then(|c| c.archivo(&llave));
                    self.canal.enviar(&Orden::Fuente(b.is_some()), &b.unwrap_or_default())?;
                }
                (Respuesta::PideMedidas(llave), _) => self.canal.enviar(&Orden::Medidas(catalogo.and_then(|c| c.medidas(&llave))), &[])?,
                r => return Ok(r),
            }
        }
    }
}
