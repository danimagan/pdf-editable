//! Una sola ventana a la vez: si la app ya está abierta, la nueva le pasa sus PDF y se cierra.
//!
//! La abierta escucha en 127.0.0.1, en un puerto libre, y apunta el puerto y una clave al azar en `instancia`, en la
//! carpeta de la configuración, que solo puede leer el usuario. Sin esa clave, no se hace caso.
//!
//! Desde el menú contextual, Windows abre un proceso por cada archivo elegido, todos a la vez. La ventana la abre el
//! que consigue bloquear `instancia.bloqueo`; los demás esperan a que escuche. Windows suelta el bloqueo al terminar el
//! proceso, aunque falle.

use crate::ajustes;
use std::ffi::OsStr;
use std::fs::{File, TryLockError};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Lo que se espera a que la ventana escuche.
const ESPERA: Duration = Duration::from_secs(15);
const PLAZO: Duration = Duration::from_secs(3);
/// Lo que pueden ocupar las rutas.
const MAXIMO: u64 = 4 << 20;

/// El puerto en el que escucha esta ventana.
static PUERTO: OnceLock<u16> = OnceLock::new();
static CERRANDO: AtomicBool = AtomicBool::new(false);

/// Lo que se le pide a la ventana.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pedido {
    pub rutas: Vec<PathBuf>,
    /// Viene del menú contextual: según la configuración, se convierte sin ventana.
    pub desde_menu: bool,
}

/// Mientras vive, esta es la ventana de la app.
pub struct Principal(#[allow(dead_code)] File);

fn archivo() -> Option<PathBuf> {
    ajustes::carpeta().map(|c| c.join("instancia"))
}

/// 128 bits al azar: `RandomState` sale de los números aleatorios del sistema.
fn clave_nueva() -> String {
    (0..2).map(|i| { let mut h = RandomState::new().build_hasher(); h.write_u64(i); format!("{:016x}", h.finish()) }).collect()
}

/// `None` si ya hay otra ventana y se ha quedado con el pedido: esta tiene que cerrarse. Si no se puede saber, se abre.
pub fn arrancar(pedido: &Pedido) -> Option<Option<Principal>> {
    let Some(bloqueo) = ajustes::carpeta().and_then(|c| {
        std::fs::create_dir_all(&c).ok()?;
        File::options().read(true).write(true).create(true).truncate(false).open(c.join("instancia.bloqueo")).ok()
    }) else {
        return Some(None);
    };
    let empezado = Instant::now();
    loop {
        match bloqueo.try_lock() {
            Ok(()) => return Some(Some(Principal(bloqueo))),
            Err(TryLockError::WouldBlock) if empezado.elapsed() < ESPERA => {}
            Err(_) => return Some(None),
        }
        if pasar(pedido).is_some() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Le da el pedido a la ventana abierta, si contesta: la clave, si es del menú y las rutas, separados con ceros.
fn pasar(pedido: &Pedido) -> Option<()> {
    let apuntado = std::fs::read_to_string(archivo()?).ok()?;
    let (puerto, clave) = apuntado.trim().split_once(' ')?;
    let mut c = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, puerto.parse().ok()?).into(), PLAZO).ok()?;
    c.set_read_timeout(Some(PLAZO)).ok()?;
    c.set_write_timeout(Some(PLAZO)).ok()?;
    let mut mensaje = clave.as_bytes().to_vec();
    mensaje.extend(if pedido.desde_menu { b"\0menu" } else { b"\0    " });
    for r in &pedido.rutas {
        mensaje.push(0);
        mensaje.extend(r.as_os_str().as_encoded_bytes());
    }
    crate::sistema::dejar_ponerse_delante();
    c.write_all(&mensaje).ok()?;
    c.shutdown(Shutdown::Write).ok()?;
    let mut respuesta = [0; 2];
    c.read_exact(&mut respuesta).ok()?;
    (&respuesta == b"ok").then_some(())
}

/// Esta es la ventana abierta: avisa, desde otro hilo, de lo que le pasen. Sin rutas, solo se ha vuelto a abrir la app.
pub fn escuchar(al_recibir: impl Fn(Pedido) + Send + 'static) {
    let Ok(escucha) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else { return };
    let (Some(ruta), Ok(direccion)) = (archivo(), escucha.local_addr()) else { return };
    let clave = clave_nueva();
    if nucleo::escribir_seguro(&ruta, format!("{} {clave}\n", direccion.port()).as_bytes()).is_err() {
        return;
    }
    let _ = PUERTO.set(direccion.port());
    std::thread::spawn(move || {
        for c in escucha.incoming().flatten() {
            // Al cerrarse no contesta: la otra lo vuelve a intentar hasta ser ella la principal
            if CERRANDO.load(Ordering::SeqCst) {
                continue;
            }
            if let Some(p) = leer(c, &clave) {
                al_recibir(p);
            }
        }
    });
}

fn leer(mut c: TcpStream, clave: &str) -> Option<Pedido> {
    c.set_read_timeout(Some(PLAZO)).ok()?;
    let mut datos = Vec::new();
    (&mut c).take(MAXIMO).read_to_end(&mut datos).ok()?;
    let mut partes = datos.split(|b| *b == 0);
    let suya = partes.next()?;
    // Se comparan enteras: lo que se tarda no dice cuánto se ha acertado
    if suya.len() != clave.len() || suya.iter().zip(clave.as_bytes()).fold(0, |d, (a, b)| d | (a ^ b)) != 0 {
        return None;
    }
    let desde_menu = partes.next()? == b"menu";
    let rutas = partes.filter_map(|p| std::str::from_utf8(p).ok()).map(|p| PathBuf::from(OsStr::new(p))).collect();
    c.write_all(b"ok").ok()?;
    Some(Pedido { rutas, desde_menu })
}

/// Al salir, antes de soltar el bloqueo: deja de atender y borra lo apuntado, si sigue siendo lo suyo.
pub fn olvidar() {
    CERRANDO.store(true, Ordering::SeqCst);
    let (Some(a), Some(puerto)) = (archivo(), PUERTO.get()) else { return };
    if std::fs::read_to_string(&a).is_ok_and(|t| t.starts_with(&format!("{puerto} "))) {
        let _ = std::fs::remove_file(a);
    }
}
