//! Una sola ventana: la segunda le pasa sus PDF a la primera y se cierra.

use pdf_editable_app::instancia::{self, Pedido};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

fn pedido(rutas: &[&str], subcarpetas: Option<bool>) -> Pedido {
    Pedido { rutas: rutas.iter().map(PathBuf::from).collect(), subcarpetas }
}

#[test]
fn la_segunda_se_los_pasa_a_la_primera() {
    let config = std::env::temp_dir().join(format!("pdf-editable-instancia-{}", std::process::id()));
    // SAFETY: es la única prueba de este ejecutable y aún no hay otros hilos que lean variables
    unsafe { std::env::set_var(if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" }, &config) };

    // Lo que dejó apuntado una que se cerró mal: ese puerto puede ser ya de otro programa
    let carpeta = config.join(if cfg!(windows) { "PDF Editable" } else { "pdf-editable" });
    std::fs::create_dir_all(&carpeta).unwrap();
    let ajeno = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ajeno.set_nonblocking(true).unwrap();
    std::fs::write(carpeta.join("instancia"), format!("{} {}\n", ajeno.local_addr().unwrap().port(), "0".repeat(32))).unwrap();

    let nada = Pedido::default();
    let primera = instancia::arrancar(&nada).expect("no hay otra").expect("se puede bloquear");
    // Otras dos llegan antes de que la primera escuche: esperan
    let antes: Vec<_> = ["a.pdf", "b.pdf"].map(|r| std::thread::spawn(move || instancia::arrancar(&pedido(&[r], None)).is_none())).into();
    std::thread::sleep(Duration::from_millis(200));
    let (mandar, llegan) = channel();
    instancia::escuchar(move |r| mandar.send(r).unwrap());
    let llega = || llegan.recv_timeout(Duration::from_secs(10)).unwrap();
    let mut dos = [llega().rutas, llega().rutas].concat();
    dos.sort();
    assert_eq!(dos, ["a.pdf", "b.pdf"].map(PathBuf::from));
    assert!(antes.into_iter().all(|h| h.join().unwrap()));
    assert!(ajeno.accept().is_err(), "le ha llegado a otro programa");

    // Varias a la vez, con tildes y espacios; y ninguna, que solo trae la ventana delante
    let varias = pedido(&["/años/nómina de març.pdf", "/otra carpeta"], Some(false));
    assert!(instancia::arrancar(&varias).is_none());
    assert_eq!(llega(), varias);
    assert!(instancia::arrancar(&nada).is_none());
    assert_eq!(llega(), nada);

    // Los argumentos: los de ahora, los de los menús contextuales anteriores y ninguno
    let leidos = |args: &[&str]| Pedido::de_argumentos(args.iter().map(Into::into));
    let aqui = std::path::absolute("x.pdf").unwrap();
    assert_eq!(leidos(&["--sin-subcarpetas", "x.pdf"]), Pedido { rutas: vec![aqui.clone()], subcarpetas: Some(false) });
    assert_eq!(leidos(&["--subcarpetas", "x.pdf"]).subcarpetas, Some(true));
    assert_eq!(leidos(&["--menu", "x.pdf"]), Pedido { rutas: vec![aqui], subcarpetas: None });
    assert_eq!(leidos(&[]), nada);

    // Sin la clave, no se hace caso
    let apuntado = std::fs::read_to_string(carpeta.join("instancia")).unwrap();
    let puerto: u16 = apuntado.split(' ').next().unwrap().parse().unwrap();
    let mut c = std::net::TcpStream::connect(("127.0.0.1", puerto)).unwrap();
    c.write_all(format!("{}\0\0/intruso.pdf", "0".repeat(32)).as_bytes()).unwrap();
    c.shutdown(std::net::Shutdown::Write).unwrap();
    let mut respuesta = Vec::new();
    let _ = c.read_to_end(&mut respuesta);
    assert!(respuesta.is_empty() && llegan.recv_timeout(Duration::from_millis(300)).is_err());

    // Una que no termina de hablar no hace esperar a las demás, y se corta a los tres segundos
    let mut lenta = std::net::TcpStream::connect(("127.0.0.1", puerto)).unwrap();
    let clave = apuntado.trim().split(' ').nth(1).unwrap().to_string();
    let hilo = std::thread::spawn(move || {
        let empezado = std::time::Instant::now();
        for b in clave.bytes().chain(std::iter::repeat(0)) {
            if lenta.write_all(&[b]).is_err() || empezado.elapsed() > Duration::from_secs(20) {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        empezado.elapsed()
    });
    std::thread::sleep(Duration::from_millis(300));
    let empezado = std::time::Instant::now();
    assert!(instancia::arrancar(&pedido(&["c.pdf"], Some(true))).is_none());
    assert_eq!(llega().rutas, [PathBuf::from("c.pdf")]);
    assert!(empezado.elapsed() < Duration::from_secs(2), "{:?}", empezado.elapsed());
    assert!(hilo.join().unwrap() < Duration::from_secs(6));

    // Un nombre que no es texto llega cambiado, pero llega: la ventana puede avisar
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let raro = PathBuf::from(std::ffi::OsStr::from_bytes(b"/n\xFFmina.pdf"));
        assert!(instancia::arrancar(&Pedido { rutas: vec![raro], subcarpetas: None }).is_none());
        assert_eq!(llega().rutas, [PathBuf::from("/n\u{FFFD}mina.pdf")]);
    }

    // Al cerrarse, la siguiente ya es la principal
    instancia::olvidar();
    drop(primera);
    assert!(!carpeta.join("instancia").exists());
    assert!(matches!(instancia::arrancar(&nada), Some(Some(_))));
    let _ = std::fs::remove_dir_all(config);
}
