//! Una sola ventana a la vez: si la app ya está abierta, la nueva le pasa sus PDF y se cierra.
//!
//! La abierta escucha en 127.0.0.1, en un puerto libre, y apunta el puerto y una clave al azar en `instancia`, en la
//! carpeta de la configuración, que solo puede leer el usuario. Sin esa clave, no se hace caso.
//!
//! Desde el menú contextual, Windows abre un proceso por cada archivo elegido, todos a la vez. La ventana la abre el
//! que consigue bloquear `instancia.bloqueo`; los demás esperan a que escuche. Windows suelta el bloqueo al terminar el
//! proceso, aunque falle.

use crate::ajustes;
use std::ffi::OsString;
use std::fs::{File, TryLockError};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Lo que se espera a que la ventana escuche.
const ESPERA: Duration = Duration::from_secs(15);
/// Los argumentos de los menús de las carpetas, que van igual de una ventana a otra.
pub const CON: &str = "--subcarpetas";
pub const SIN: &str = "--sin-subcarpetas";
const PLAZO: Duration = Duration::from_secs(3);
/// Lo que pueden ocupar las rutas.
const MAXIMO: usize = 4 << 20;
/// Las conexiones que se atienden a la vez: Windows abre un proceso por cada archivo elegido.
const MAXIMO_A_LA_VEZ: usize = 256;

/// El puerto en el que escucha esta ventana.
static PUERTO: OnceLock<u16> = OnceLock::new();
static CERRANDO: AtomicBool = AtomicBool::new(false);

/// Lo que se le pide a la ventana.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pedido {
    pub rutas: Vec<PathBuf>,
    /// Si se entra en las subcarpetas. Sin nada, lo que diga la configuración.
    pub subcarpetas: Option<bool>,
}

impl Pedido {
    /// Lo que se pide al abrir la app: `[--subcarpetas | --sin-subcarpetas] [<pdf | carpeta>...]`.
    pub fn de_argumentos(args: impl IntoIterator<Item = OsString>) -> Pedido {
        // `--menu` lo ponían los menús contextuales de la 2.0.2 y las anteriores: ya no cambia nada
        let mut args = args.into_iter().filter(|a| a != "--menu").peekable();
        let subcarpetas = args.next_if(|a| a == CON || a == SIN).map(|a| a == CON);
        // Enteras: la ventana que las reciba puede tener otra carpeta de trabajo
        let rutas = args.map(|a| std::path::absolute(&a).unwrap_or_else(|_| a.into())).collect();
        Pedido { rutas, subcarpetas }
    }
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
            Ok(()) => {
                // Si la anterior se cerró mal, quedó apuntado un puerto que puede tener ya otro programa: nadie debe llamar ahí
                if let Some(a) = archivo() {
                    let _ = std::fs::remove_file(a);
                }
                return Some(Some(Principal(bloqueo)));
            }
            Err(TryLockError::WouldBlock) if empezado.elapsed() < ESPERA => {}
            Err(_) => return Some(None),
        }
        if pasar(pedido).is_some() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Le da el pedido a la ventana abierta, si contesta: la clave, si se entra en las subcarpetas y las rutas, separados con ceros.
fn pasar(pedido: &Pedido) -> Option<()> {
    let apuntado = std::fs::read_to_string(archivo()?).ok()?;
    let (puerto, clave) = apuntado.trim().split_once(' ')?;
    let mut c = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, puerto.parse().ok()?).into(), PLAZO).ok()?;
    c.set_read_timeout(Some(PLAZO)).ok()?;
    c.set_write_timeout(Some(PLAZO)).ok()?;
    let mut mensaje = clave.as_bytes().to_vec();
    mensaje.push(0);
    mensaje.extend(match pedido.subcarpetas {
        Some(true) => CON.as_bytes(),
        Some(false) => SIN.as_bytes(),
        None => b"",
    });
    for r in &pedido.rutas {
        mensaje.push(0);
        // Si el nombre tiene algo que no es texto, llega cambiado: la ventana dirá que no encuentra el archivo
        mensaje.extend(r.to_string_lossy().as_bytes());
    }
    crate::sistema::dejar_ponerse_delante();
    c.write_all(&mensaje).ok()?;
    c.shutdown(Shutdown::Write).ok()?;
    let mut respuesta = [0; 2];
    c.read_exact(&mut respuesta).ok()?;
    (&respuesta == b"ok").then_some(())
}

/// Esta es la ventana abierta: avisa, desde otro hilo, de lo que le pasen. Sin rutas, solo se ha vuelto a abrir la app.
pub fn escuchar(al_recibir: impl Fn(Pedido) + Send + Sync + 'static) {
    let Ok(escucha) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else { return };
    let (Some(ruta), Ok(direccion)) = (archivo(), escucha.local_addr()) else { return };
    let clave = clave_nueva();
    if nucleo::escribir_seguro(&ruta, format!("{} {clave}\n", direccion.port()).as_bytes()).is_err() {
        return;
    }
    let _ = PUERTO.set(direccion.port());
    let atender = Arc::new(move |c| {
        if let Some(p) = leer(c, &clave) {
            al_recibir(p);
        }
    });
    std::thread::spawn(move || {
        // Cada una en su hilo: una que no termina de hablar no hace esperar a las demás
        let a_la_vez = Arc::new(());
        for c in escucha.incoming().flatten().filter(|_| !CERRANDO.load(Ordering::SeqCst)) {
            if Arc::strong_count(&a_la_vez) <= MAXIMO_A_LA_VEZ {
                let (atender, turno) = (atender.clone(), a_la_vez.clone());
                std::thread::spawn(move || {
                    atender(c);
                    drop(turno);
                });
            }
        }
    });
}

fn leer(mut c: TcpStream, clave: &str) -> Option<Pedido> {
    let empezado = Instant::now();
    // Lo que llegue, sin pasar del plazo entre todo
    let mut leer = |b: &mut [u8]| {
        c.set_read_timeout(Some(PLAZO.checked_sub(empezado.elapsed()).filter(|q| !q.is_zero())?)).ok()?;
        c.read(b).ok()
    };
    // Primero la clave. Se compara entera: lo que se tarda no dice cuánto se ha acertado
    let (mut suya, mut van) = (vec![0; clave.len()], 0);
    while van < suya.len() {
        van += leer(&mut suya[van..]).filter(|n| *n > 0)?;
    }
    if suya.iter().zip(clave.as_bytes()).fold(0, |d, (a, b)| d | (a ^ b)) != 0 {
        return None;
    }
    let (mut datos, mut trozo) = (Vec::new(), [0; 8192]);
    loop {
        match leer(&mut trozo)? {
            0 => break,
            n => datos.extend(&trozo[..n]),
        }
        if datos.len() > MAXIMO {
            return None;
        }
    }
    let mut partes = datos.strip_prefix(&[0])?.split(|b| *b == 0);
    // Lo que no se conoce, como si no se dijera: puede venir de otra versión de la app
    let subcarpetas = match partes.next()? {
        p if p == CON.as_bytes() => Some(true),
        p if p == SIN.as_bytes() => Some(false),
        _ => None,
    };
    let rutas = partes.map(|p| PathBuf::from(String::from_utf8_lossy(p).into_owned())).collect();
    // Al cerrarse no contesta: la otra lo vuelve a intentar hasta ser ella la principal
    if CERRANDO.load(Ordering::SeqCst) {
        return None;
    }
    c.write_all(b"ok").ok()?;
    Some(Pedido { rutas, subcarpetas })
}

/// Al salir, antes de soltar el bloqueo: deja de atender y borra lo apuntado, si sigue siendo lo suyo.
pub fn olvidar() {
    CERRANDO.store(true, Ordering::SeqCst);
    let (Some(a), Some(puerto)) = (archivo(), PUERTO.get()) else { return };
    if std::fs::read_to_string(&a).is_ok_and(|t| t.starts_with(&format!("{puerto} "))) {
        let _ = std::fs::remove_file(a);
    }
}
