//! El actualizador, de buscar a lanzar el instalador, con un servidor de este equipo que imita a GitHub. Con
//! `CAPTURAS=<carpeta>`, guarda además las imágenes.

use minisign::{KeyAlgorithm, KeyPair};
use pdf_editable_app::actualizaciones::{Medios, conectar};
use pdf_editable_app::actualizador::{Origen, Version};
use pdf_editable_app::{Pantalla, Ventana, principal};
use sha2::{Digest, Sha256};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, WindowAdapter};
use slint::{ComponentHandle, EventLoopError, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Encargo = Box<dyn FnOnce() + Send>;

struct Buzon(Sender<Encargo>);
impl EventLoopProxy for Buzon {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        CERRADA.store(true, Ordering::SeqCst);
        Ok(())
    }
    fn invoke_from_event_loop(&self, e: Encargo) -> Result<(), EventLoopError> {
        self.0.send(e).map_err(|_| EventLoopError::EventLoopTerminated)
    }
}

struct SinPantalla(Rc<MinimalSoftwareWindow>, Sender<Encargo>);
impl Platform for SinPantalla {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Buzon(self.1.clone())))
    }
}

/// La app se ha cerrado para instalar.
static CERRADA: AtomicBool = AtomicBool::new(false);
static OCUPADA: AtomicBool = AtomicBool::new(false);
static INSTALADO: Mutex<Option<PathBuf>> = Mutex::new(None);

type Archivos = Arc<Mutex<HashMap<String, Vec<u8>>>>;

/// Sirve `archivos` por su ruta. Cuenta las peticiones.
fn servidor(archivos: Archivos, peticiones: Arc<AtomicUsize>) -> String {
    let escucha = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", escucha.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut c in escucha.incoming().flatten() {
            let (archivos, peticiones) = (archivos.clone(), peticiones.clone());
            std::thread::spawn(move || {
                let mut lineas = BufReader::new(c.try_clone().unwrap()).lines().map_while(Result::ok);
                let ruta = lineas.next().unwrap_or_default().split(' ').nth(1).unwrap_or_default().to_string();
                lineas.take_while(|l| !l.is_empty()).for_each(drop);
                peticiones.fetch_add(1, Ordering::SeqCst);
                let (estado, datos) = match archivos.lock().unwrap().get(&ruta) {
                    Some(d) => ("200 OK", d.clone()),
                    None => ("404 Not Found", vec![]),
                };
                let _ = write!(c, "HTTP/1.1 {estado}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", datos.len());
                let _ = c.write_all(&datos);
            });
        }
    });
    base
}

fn firmar(clave: &KeyPair, datos: &[u8], nombre: &str) -> String {
    minisign::sign(Some(&clave.pk), &clave.sk, datos, Some(&format!("timestamp:1\tfile:{nombre}\thashed")), None).unwrap().to_string()
}

/// Publica una versión con su firma y sus sumas. `estropear` cambia algo antes.
fn publicar(archivos: &Archivos, base: &str, clave: &KeyPair, v: Version, estropear: impl FnOnce(&mut Vec<u8>, &mut String, &mut String)) {
    let (nombre, mut datos) = (v.instalador(), vec![7u8; 3 << 20]);
    let mut sumas = format!("{}  {nombre}\n", Sha256::digest(&datos).iter().map(|b| format!("{b:02x}")).collect::<String>());
    let mut firma = firmar(clave, &datos, &nombre);
    estropear(&mut datos, &mut sumas, &mut firma);
    let recurso = |n: &str| format!(r#"{{"name": "{n}", "size": 1, "browser_download_url": "{base}/repo/releases/download/v{v}/{n}"}}"#);
    let lista = [recurso(&nombre), recurso(&format!("{nombre}.minisig")), recurso("SHA256SUMS.txt")].join(",");
    let mut a = archivos.lock().unwrap();
    a.insert("/latest".into(), format!(r#"{{"tag_name": "v{v}", "html_url": "{base}/repo/releases/tag/v{v}", "assets": [{lista}]}}"#).into());
    for (n, d) in [(nombre.clone(), datos), (format!("{nombre}.minisig"), firma.into()), ("SHA256SUMS.txt".into(), sumas.into())] {
        a.insert(format!("/repo/releases/download/v{v}/{n}"), d);
    }
}

struct Prueba {
    v: Ventana,
    w: Rc<MinimalSoftwareWindow>,
    encargos: Receiver<Encargo>,
}

impl Prueba {
    fn esperar(&self, que: &str) {
        let empezado = Instant::now();
        while !self.v.get_actualizacion().texto.contains(que) {
            assert!(empezado.elapsed() < Duration::from_secs(20), "no llega «{que}»: {}", self.v.get_actualizacion().texto);
            self.un_paso();
        }
    }

    fn un_paso(&self) {
        if let Ok(e) = self.encargos.recv_timeout(Duration::from_millis(20)) {
            e();
        }
        slint::platform::update_timers_and_animations();
    }

    fn captura(&self, nombre: &str) {
        let Some(d) = std::env::var_os("CAPTURAS").filter(|d| !d.is_empty()) else { return };
        let (ancho, alto) = (self.w.size().width, self.w.size().height);
        let mut b = SharedPixelBuffer::<Rgb8Pixel>::new(ancho, alto);
        for _ in 0..2 {
            slint::platform::update_timers_and_animations();
            self.w.request_redraw();
            self.w.draw_if_needed(|r| {
                r.render(b.make_mut_slice(), ancho as usize);
            });
            std::thread::sleep(Duration::from_millis(300));
        }
        image::save_buffer(Path::new(&d).join(format!("{nombre}.png")), b.as_bytes(), ancho, alto, image::ColorType::Rgb8).unwrap();
    }

    fn medios(&self, origen: &Origen, carpeta: &Path, se_instala: bool) -> Medios {
        Medios {
            origen: origen.clone(),
            se_instala,
            carpeta: Some(carpeta.into()),
            instalar: |p| {
                *INSTALADO.lock().unwrap() = Some(p.into());
                Ok(())
            },
            ocupada: Box::new(|| OCUPADA.load(Ordering::SeqCst)),
        }
    }
}

#[test]
fn de_buscar_a_instalar() {
    let carpeta = std::env::temp_dir().join(format!("pdf-editable-actualizar-{}", std::process::id()));
    let (config, descargas) = (carpeta.join("config"), carpeta.join("descargas"));
    std::fs::create_dir_all(&config).unwrap();
    // SAFETY: es la única prueba de este ejecutable y aún no hay otros hilos que lean variables
    unsafe { std::env::set_var(if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" }, &config) };
    let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let (mandar, encargos) = channel();
    slint::platform::set_platform(Box::new(SinPantalla(w.clone(), mandar))).unwrap();
    let v = Ventana::new().unwrap();
    principal::preparar(&v, Err(nucleo::Error::SinAislar));
    w.set_size(PhysicalSize::new(800, 620));
    v.show().unwrap();
    let p = Prueba { v, w, encargos };

    let (archivos, peticiones) = (Archivos::default(), Arc::<AtomicUsize>::default());
    let base = servidor(archivos.clone(), peticiones.clone());
    let (clave, otra) = (KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap(), KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap());
    let origen = Origen::de_pruebas(&base, &clave.pk.to_base64());
    let actual = Version::actual();
    let nueva = Version(actual.0, actual.1 + 1, 0);
    let quedan = || std::fs::read_dir(&descargas).map_or(0, |d| d.count());

    // Desactivado, no se conecta al abrir
    let mut a = p.v.get_ajustes();
    assert!(a.actualizaciones, "de fábrica, activado");
    a.actualizaciones = false;
    p.v.set_ajustes(a.clone());
    conectar(&p.v, p.medios(&origen, &descargas, true));
    let empezado = Instant::now();
    while empezado.elapsed() < Duration::from_secs(4) {
        p.un_paso();
    }
    assert_eq!(peticiones.load(Ordering::SeqCst), 0);

    // Sin ninguna publicada, con la misma y con una más antigua no hay nada que hacer
    p.v.invoke_buscar_actualizaciones();
    p.esperar("última versión");
    for v in [actual, Version(0, 0, 1)] {
        publicar(&archivos, &base, &clave, v, |_, _, _| {});
        p.v.invoke_buscar_actualizaciones();
        assert!(p.v.get_actualizacion().en_marcha);
        p.esperar("última versión");
        assert!(!p.v.get_actualizacion().visible);
    }

    // Activado, busca al abrir, una vez al día, y solo avisa si hay una nueva
    publicar(&archivos, &base, &clave, nueva, |_, _, _| {});
    a.actualizaciones = true;
    p.v.set_ajustes(a);
    let antes = peticiones.load(Ordering::SeqCst);
    conectar(&p.v, p.medios(&origen, &descargas, true));
    let empezado = Instant::now();
    while empezado.elapsed() < Duration::from_secs(4) {
        p.un_paso();
    }
    assert_eq!(peticiones.load(Ordering::SeqCst), antes, "ya se ha buscado hoy");
    std::fs::write(pdf_editable_recuerdo(&config), format!("ultima_busqueda = 1\nversion = {actual}\n")).unwrap();
    conectar(&p.v, p.medios(&origen, &descargas, true));
    p.esperar("versión nueva");
    let a = p.v.get_actualizacion();
    assert!(a.visible && a.novedades && a.boton == "Actualizar");
    p.captura("a1-disponible");
    p.v.invoke_dejar_actualizacion();
    assert!(!p.v.get_actualizacion().visible);

    // Nada que no sea auténtico: otro contenido, aunque cuadre la suma; otra suma; otra clave; la firma de otro archivo
    type Estropear = fn(&mut Vec<u8>, &mut String, &mut String, &KeyPair, &KeyPair);
    let cambios: [(&str, Estropear); 5] = [
        ("contenido", |d, s, _, _, _| {
            d[1000] ^= 1;
            let suma: String = Sha256::digest(&*d).iter().map(|b| format!("{b:02x}")).collect();
            s.replace_range(..64, &suma);
        }),
        ("suma", |_, s, _, _, _| s.replace_range(..64, &"0".repeat(64))),
        ("clave", |d, _, f, _, otra| *f = firmar(otra, d, &Version(Version::actual().0, Version::actual().1 + 1, 0).instalador())),
        ("comentario", |_, _, f, _, _| *f = f.replace("-windows-", "-otro-")),
        // Firmado de verdad, pero es el de una versión anterior con el nombre cambiado
        ("nombre", |d, _, f, clave, _| *f = firmar(clave, d, &Version::actual().instalador())),
    ];
    for (que, estropear) in cambios {
        publicar(&archivos, &base, &clave, nueva, |d, s, f| estropear(d, s, f, &clave, &otra));
        p.v.invoke_buscar_actualizaciones();
        p.esperar("versión nueva");
        p.v.invoke_actualizar();
        p.esperar("no es auténtica");
        let a = p.v.get_actualizacion();
        assert!(a.mal && a.boton.is_empty() && quedan() == 0 && INSTALADO.lock().unwrap().is_none(), "{que}");
    }
    p.captura("a2-no-es-autentica");

    // Sin clave pública en la app, tampoco
    publicar(&archivos, &base, &clave, nueva, |_, _, _| {});
    conectar(&p.v, p.medios(&Origen::de_pruebas(&base, ""), &descargas, true));
    p.v.invoke_buscar_actualizaciones();
    p.esperar("versión nueva");
    p.v.invoke_actualizar();
    p.esperar("no es auténtica");

    // La portable no se instala sola
    conectar(&p.v, p.medios(&origen, &descargas, false));
    p.v.invoke_buscar_actualizaciones();
    p.esperar("versión nueva");
    assert_eq!(p.v.get_actualizacion().boton, "Descargar");

    // Otra clase de clave, la que hace minisign desde la versión 2: la firma es mucho más larga
    let cuantica = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::SlhDsa).unwrap();
    publicar(&archivos, &base, &cuantica, nueva, |_, _, f| assert!(f.len() > 10_000, "{}", f.len()));
    conectar(&p.v, p.medios(&Origen::de_pruebas(&base, &cuantica.pk.to_base64()), &descargas, true));
    OCUPADA.store(true, Ordering::SeqCst);
    p.v.invoke_buscar_actualizaciones();
    p.esperar("versión nueva");
    p.v.invoke_actualizar();
    p.esperar("está lista");
    p.v.invoke_cancelar_actualizacion();
    publicar(&archivos, &base, &clave, nueva, |_, _, _| {});

    // La buena: con algo a medias espera, se puede dejar para luego, y al terminar se instala y la app se cierra
    conectar(&p.v, p.medios(&origen, &descargas, true));
    p.v.invoke_buscar_actualizaciones();
    p.esperar("versión nueva");
    p.v.invoke_actualizar();
    p.captura("a3-descargando");
    p.esperar("está lista");
    p.captura("a4-esperando");
    p.v.invoke_cancelar_actualizacion();
    assert_eq!((p.v.get_actualizacion().boton.as_str(), quedan()), ("Actualizar", 1));
    let antes = peticiones.load(Ordering::SeqCst);
    p.v.invoke_actualizar();
    p.esperar("está lista");
    assert_eq!(peticiones.load(Ordering::SeqCst), antes, "ya estaba descargada");
    p.v.set_pantalla(Pantalla::Configuracion);
    p.captura("a5-configuracion");
    for _ in 0..3 {
        p.v.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: slint::platform::Key::PageDown.into() });
    }
    p.captura("a5-configuracion");
    assert!(INSTALADO.lock().unwrap().is_none() && !CERRADA.load(Ordering::SeqCst));
    OCUPADA.store(false, Ordering::SeqCst);
    let empezado = Instant::now();
    while !CERRADA.load(Ordering::SeqCst) {
        assert!(empezado.elapsed() < Duration::from_secs(10), "no se instala");
        p.un_paso();
    }
    let instalador = INSTALADO.lock().unwrap().take().unwrap();
    assert_eq!(instalador, descargas.join(nueva.instalador()));
    assert_eq!(std::fs::read(instalador).unwrap(), vec![7u8; 3 << 20]);

    // La primera vez que se abre la nueva, lo dice
    std::fs::write(pdf_editable_recuerdo(&config), format!("ultima_busqueda = {}\nversion = 0.0.1\n", u32::MAX)).unwrap();
    p.v.set_pantalla(Pantalla::Inicio);
    conectar(&p.v, p.medios(&origen, &descargas, true));
    let a = p.v.get_actualizacion();
    assert!(a.visible && a.bien && a.texto.contains(&format!("actualizado a la versión {actual}")) && quedan() == 0);
    p.captura("a6-actualizada");
    std::fs::remove_dir_all(&carpeta).unwrap();
}

fn pdf_editable_recuerdo(config: &Path) -> PathBuf {
    config.join(if cfg!(windows) { "PDF Editable" } else { "pdf-editable" }).join("actualizaciones.txt")
}
