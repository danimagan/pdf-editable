//! Una sola ventana: la segunda le pasa sus PDF a la primera y se cierra.

use pdf_editable_app::instancia::{self, Pedido};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

fn pedido(rutas: &[&str], desde_menu: bool) -> Pedido {
    Pedido { rutas: rutas.iter().map(PathBuf::from).collect(), desde_menu }
}

#[test]
fn la_segunda_se_los_pasa_a_la_primera() {
    let config = std::env::temp_dir().join(format!("pdf-editable-instancia-{}", std::process::id()));
    // SAFETY: es la única prueba de este ejecutable y aún no hay otros hilos que lean variables
    unsafe { std::env::set_var(if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" }, &config) };

    let nada = Pedido::default();
    let primera = instancia::arrancar(&nada).expect("no hay otra").expect("se puede bloquear");
    // Otras dos llegan antes de que la primera escuche: esperan
    let antes: Vec<_> = ["a.pdf", "b.pdf"].map(|r| std::thread::spawn(move || instancia::arrancar(&pedido(&[r], false)).is_none())).into();
    std::thread::sleep(Duration::from_millis(200));
    let (mandar, llegan) = channel();
    instancia::escuchar(move |r| mandar.send(r).unwrap());
    let llega = || llegan.recv_timeout(Duration::from_secs(10)).unwrap();
    let mut dos = [llega().rutas, llega().rutas].concat();
    dos.sort();
    assert_eq!(dos, ["a.pdf", "b.pdf"].map(PathBuf::from));
    assert!(antes.into_iter().all(|h| h.join().unwrap()));

    // Varias a la vez, con tildes y espacios; y ninguna, que solo trae la ventana delante
    let varias = pedido(&["/años/nómina de març.pdf", "/otra carpeta"], true);
    assert!(instancia::arrancar(&varias).is_none());
    assert_eq!(llega(), varias);
    assert!(instancia::arrancar(&nada).is_none());
    assert_eq!(llega(), nada);

    // Sin la clave, no se hace caso
    let carpeta = config.join(if cfg!(windows) { "PDF Editable" } else { "pdf-editable" });
    let apuntado = std::fs::read_to_string(carpeta.join("instancia")).unwrap();
    let puerto: u16 = apuntado.split(' ').next().unwrap().parse().unwrap();
    let mut c = std::net::TcpStream::connect(("127.0.0.1", puerto)).unwrap();
    c.write_all(format!("{}\0menu\0/intruso.pdf", "0".repeat(32)).as_bytes()).unwrap();
    c.shutdown(std::net::Shutdown::Write).unwrap();
    let mut respuesta = Vec::new();
    let _ = c.read_to_end(&mut respuesta);
    assert!(respuesta.is_empty() && llegan.recv_timeout(Duration::from_millis(300)).is_err());

    // Al cerrarse, la siguiente ya es la principal
    instancia::olvidar();
    drop(primera);
    assert!(!carpeta.join("instancia").exists());
    assert!(matches!(instancia::arrancar(&nada), Some(Some(_))));
    let _ = std::fs::remove_dir_all(config);
}
