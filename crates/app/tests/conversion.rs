//! La ventana principal, de soltar los PDF al resumen, sin pantalla. Con `CAPTURAS=<carpeta>`, guarda además las imágenes.

use pdf_editable_app::{Ajustes, Estado, Pantalla, Ventana, instancia::Pedido, principal};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Clipboard, EventLoopProxy, Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, EventLoopError, LogicalPosition, Model, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const ANCHO: u32 = 800;
const ALTO: u32 = 620;

type Encargo = Box<dyn FnOnce() + Send>;

/// Lo que mandan los otros hilos, para hacerlo en este.
struct Buzon(Sender<Encargo>);

impl EventLoopProxy for Buzon {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        Ok(())
    }
    fn invoke_from_event_loop(&self, e: Encargo) -> Result<(), EventLoopError> {
        self.0.send(e).map_err(|_| EventLoopError::EventLoopTerminated)
    }
}

/// Cada ventana que se abre, en orden.
type Ventanas = Rc<RefCell<Vec<Rc<MinimalSoftwareWindow>>>>;

/// Lo último que se ha copiado.
type Copiado = Rc<RefCell<String>>;

struct SinPantalla(Ventanas, Sender<Encargo>, Copiado);

impl Platform for SinPantalla {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        self.0.borrow_mut().push(w.clone());
        Ok(w)
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Buzon(self.1.clone())))
    }
    fn set_clipboard_text(&self, texto: &str, _: Clipboard) {
        self.2.replace(texto.into());
    }
}

struct Prueba {
    v: Ventana,
    ventanas: Ventanas,
    encargos: Receiver<Encargo>,
}

impl Prueba {
    fn captura(&self, cual: usize, nombre: &str) {
        let w = self.ventanas.borrow()[cual].clone();
        let (ancho, alto) = (w.size().width, w.size().height);
        let mut b = SharedPixelBuffer::<Rgb8Pixel>::new(ancho, alto);
        let mut dibujar = || {
            slint::platform::update_timers_and_animations();
            w.request_redraw();
            w.draw_if_needed(|r| {
                r.render(b.make_mut_slice(), ancho as usize);
            });
        };
        dibujar();
        if std::env::var_os("CAPTURAS").is_some() {
            // Los colores cambian poco a poco desde que se dibujan
            std::thread::sleep(Duration::from_millis(300));
            dibujar();
        }
        if let Some(d) = std::env::var_os("CAPTURAS") {
            image::save_buffer(PathBuf::from(d).join(format!("{nombre}.png")), b.as_bytes(), ancho, alto, image::ColorType::Rgb8).unwrap();
        }
    }

    /// Hace lo que mandan los hilos hasta que se cumple algo.
    fn esperar(&self, que: &str, hasta: impl Fn(&Ventana) -> bool) {
        let empezado = Instant::now();
        while !hasta(&self.v) {
            assert!(empezado.elapsed() < Duration::from_secs(90), "no llega: {que}");
            if let Ok(e) = self.encargos.recv_timeout(Duration::from_millis(50)) {
                e();
            }
            slint::platform::update_timers_and_animations();
        }
    }

    fn revisada(&self, filas: usize) {
        self.esperar("la revisión", |v| !v.get_buscando() && !v.get_revisando() && v.get_archivos().row_count() == filas);
    }

    fn clic(&self, x: f32, y: f32) {
        let (position, button) = (LogicalPosition::new(x, y), PointerEventButton::Left);
        // Las pantallas no se colocan hasta que se dibujan
        self.captura(0, "clic");
        for e in [WindowEvent::PointerMoved { position }, WindowEvent::PointerPressed { position, button }, WindowEvent::PointerReleased { position, button }] {
            self.v.window().dispatch_event(e);
        }
        slint::platform::update_timers_and_animations();
    }

    fn tecla(&self, t: impl Into<slint::SharedString>) {
        let text = t.into();
        self.v.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.v.window().dispatch_event(WindowEvent::KeyReleased { text });
        slint::platform::update_timers_and_animations();
    }

    fn fila(&self, nombre: &str) -> (i32, Estado, String) {
        let m = self.v.get_archivos();
        let i = (0..m.row_count()).find(|i| m.row_data(*i).unwrap().nombre == nombre).unwrap_or_else(|| panic!("falta {nombre}"));
        let a = m.row_data(i).unwrap();
        (i as i32, a.estado, a.detalle.into())
    }

    fn ajustar(&self, cambiar: impl FnOnce(&mut Ajustes)) {
        let mut a = self.v.get_ajustes();
        cambiar(&mut a);
        self.v.set_ajustes(a);
        self.v.invoke_ajustes_cambiados();
    }
}

#[test]
fn de_soltarlos_al_resumen() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // En las capturas se ve la ruta: ahí, una carpeta con un nombre normal
    let nombre = if std::env::var_os("CAPTURAS").is_some() { "Documentos".into() } else { format!("pdf-editable-conversion-{}", std::process::id()) };
    let carpeta = std::env::temp_dir().join(nombre);
    assert!(!carpeta.exists(), "ya existe {}", carpeta.display());
    let (pdfs, sub, config) = (carpeta.join("pdf"), carpeta.join("pdf").join("sub"), carpeta.join("config"));
    for d in [&sub, &config] {
        std::fs::create_dir_all(d).unwrap();
    }
    // SAFETY: es la única prueba de este ejecutable y aún no hay otros hilos que lean variables
    unsafe {
        std::env::set_var("PDF_EDITABLE_PDFIUM", raiz.join("recursos").join(if cfg!(windows) { "win-x64" } else { "linux-x64" }));
        std::env::set_var("PDF_EDITABLE_FUENTES", "/usr/share/fonts");
        std::env::set_var(if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" }, &config);
    };
    for e in std::fs::read_dir(raiz.join("tests/corpus")).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "pdf")) {
        std::fs::copy(e.path(), pdfs.join(e.file_name())).unwrap();
    }
    std::fs::write(pdfs.join("falso.pdf"), "MZ").unwrap();
    std::fs::rename(pdfs.join("rebut-ca.pdf"), sub.join("rebut-ca.pdf")).unwrap();
    // Otros dos con la misma contraseña: uno está en la lista y el otro se añade después
    std::fs::copy(pdfs.join("nomina-protegida-es.pdf"), sub.join("protegida-2-es.pdf")).unwrap();
    let tarde = carpeta.join("protegida-3-es.pdf");
    std::fs::copy(pdfs.join("nomina-protegida-es.pdf"), &tarde).unwrap();

    let ventanas = Ventanas::default();
    let (mandar, encargos) = channel();
    let copiado = Copiado::default();
    slint::platform::set_platform(Box::new(SinPantalla(ventanas.clone(), mandar, copiado.clone()))).unwrap();
    let v = Ventana::new().unwrap();
    let taller = aislado::Taller { programa: env!("CARGO_BIN_EXE_pdf-editable-app").into(), pdfium: nucleo::buscar_pdfium(None).unwrap() };
    let control = principal::preparar(&v, Ok(taller));
    ventanas.borrow()[0].set_size(PhysicalSize::new(ANCHO, ALTO));
    v.show().unwrap();
    v.window().dispatch_event(WindowEvent::WindowActiveChanged(true));
    let p = Prueba { v, ventanas, encargos };
    p.captura(0, "c1-inicio");

    // Una carpeta sin PDF
    control.anadir(vec![config.clone()]);
    p.esperar("el aviso", |v| !v.get_mensaje().is_empty());
    assert_eq!(p.v.get_pantalla(), Pantalla::Inicio);
    p.captura(0, "c2-ninguno");

    // Se añade la carpeta entera, y otra vez uno de los suyos: no se repite
    control.anadir(vec![pdfs.clone()]);
    p.revisada(11);
    control.anadir(vec![pdfs.join("nomina-es.pdf")]);
    p.revisada(11);
    assert_eq!((p.v.get_pantalla(), p.v.get_mensaje().as_str()), (Pantalla::Lista, ""));
    for (nombre, estado) in [
        ("nomina-es.pdf", Estado::Listo),
        ("contrato-es.pdf", Estado::Listo),
        ("rebut-ca.pdf", Estado::Listo),
        ("rebut-javascript-ca.pdf", Estado::Listo),
        ("nomina-firmada-es.pdf", Estado::Firmado),
        ("nomina-protegida-es.pdf", Estado::Protegido),
        ("protegida-2-es.pdf", Estado::Protegido),
        ("largo-31-paginas-es.pdf", Estado::Limite),
        ("contrato-escaneado-es.pdf", Estado::Listo),
        ("rebut-escanejat-ca.pdf", Estado::Listo),
        ("falso.pdf", Estado::Error),
    ] {
        assert_eq!(p.fila(nombre).1, estado, "{nombre}: {}", p.fila(nombre).2);
    }
    assert_eq!(p.v.get_convertibles(), 7);
    assert!(p.v.get_nota().contains("firmado"));
    p.captura(0, "c3-lista");

    // La contraseña: una mala, dejarlo, y la buena
    let protegida = p.fila("nomina-protegida-es.pdf").0;
    p.v.invoke_pedir_clave(protegida);
    assert!(!p.v.get_admite_soltar() && p.v.get_clave_para_mas());
    p.captura(0, "c4-clave");
    for c in "otra".chars() {
        p.tecla(c);
    }
    p.tecla(Key::Return);
    p.esperar("contraseña mala", Ventana::get_clave_mala);
    p.captura(0, "c5-clave-mala");
    p.tecla(Key::Escape);
    p.revisada(11);
    assert_eq!((p.v.get_clave_de().as_str(), p.fila("nomina-protegida-es.pdf").1, p.fila("protegida-2-es.pdf").1), ("", Estado::Protegido, Estado::Protegido));
    // Sin marcar la casilla, solo se usa en el suyo
    p.v.invoke_pedir_clave(protegida);
    p.v.invoke_dar_clave("inventada".into(), false);
    p.esperar("contraseña buena", |v| v.get_clave_de().is_empty());
    p.revisada(11);
    assert_eq!((p.fila("nomina-protegida-es.pdf").1, p.fila("protegida-2-es.pdf").1), (Estado::Listo, Estado::Protegido));
    // Marcada, vale para todos los que la comparten, también los que lleguen después
    let cuarta = sub.join("protegida-4-es.pdf");
    std::fs::copy(&tarde, &cuarta).unwrap();
    control.anadir(vec![cuarta.clone()]);
    p.revisada(12);
    p.v.invoke_pedir_clave(p.fila("protegida-4-es.pdf").0);
    "inventada".chars().for_each(|c| p.tecla(c));
    // Con el teclado: de la contraseña a la casilla, y de vuelta
    p.tecla(Key::Tab);
    p.tecla(' ');
    p.captura(0, "c5b-clave-para-todos");
    p.tecla(Key::Backtab);
    p.tecla(Key::Return);
    p.esperar("contraseña buena", |v| v.get_clave_de().is_empty());
    p.revisada(12);
    assert_eq!((p.fila("protegida-4-es.pdf").1, p.fila("protegida-2-es.pdf").1), (Estado::Listo, Estado::Listo));
    p.v.invoke_quitar(p.fila("protegida-4-es.pdf").0);
    std::fs::remove_file(cuarta).unwrap();
    control.anadir(vec![tarde.clone()]);
    p.revisada(12);
    assert_eq!(p.fila("protegida-3-es.pdf").1, Estado::Listo);
    p.v.invoke_quitar(p.fila("protegida-3-es.pdf").0);

    // El largo, porque se pide; uno que se quita; y uno que ya tiene su editable
    p.v.invoke_forzar(p.fila("largo-31-paginas-es.pdf").0);
    assert_eq!(p.fila("largo-31-paginas-es.pdf").1, Estado::Listo);
    p.v.invoke_quitar(p.fila("falso.pdf").0);
    assert_eq!((p.v.get_archivos().row_count(), p.v.get_convertibles()), (10, 10));
    std::fs::write(pdfs.join("nomina-es-editable.pdf"), "el de antes").unwrap();

    // La configuración, desde la lista y de vuelta: lo que cambia allí se ve aquí, y se guarda
    p.clic(ANCHO as f32 - 40.0, 42.0);
    assert_eq!(p.v.get_pantalla(), Pantalla::Configuracion);
    p.captura(0, "c6-configuracion");
    p.tecla(Key::PageDown);
    p.captura(0, "c7-configuracion-abajo");
    p.ajustar(|a| a.tema = 2);
    p.captura(0, "c8-configuracion-oscura");
    p.tecla(Key::Escape);
    assert_eq!((p.v.get_pantalla(), p.fila("nomina-es.pdf").1, p.v.get_convertibles()), (Pantalla::Lista, Estado::YaExiste, 9));
    assert!(pdf_editable_app::ajustes::cargar() == p.v.get_ajustes() && p.v.get_ajustes().tema == 2);
    p.captura(0, "c9-lista-oscura");
    p.ajustar(|a| (a.tema, a.tamano_texto) = (1, 150));
    p.captura(0, "c10-lista-grande");
    p.ajustar(|a| (a.si_existe, a.tamano_texto) = (2, 0));
    assert_eq!(p.v.get_convertibles(), 10);

    // Cancelar antes de que salga ninguno: la lista sigue igual
    p.v.invoke_convertir();
    p.v.invoke_cancelar();
    p.esperar("cancelar", |v| v.get_pantalla() != Pantalla::Convirtiendo);
    assert_eq!((p.v.get_pantalla(), p.v.get_archivos().row_count(), p.v.get_convertibles()), (Pantalla::Lista, 10, 10));

    // Convertir, con el botón
    p.clic(ANCHO as f32 - 90.0, ALTO as f32 - 32.0);
    assert_eq!((p.v.get_pantalla(), p.v.get_archivos().row_count()), (Pantalla::Convirtiendo, 10));
    p.esperar("el segundo", |v| v.get_hechos() == 1);
    // Lo que llega mientras tanto, desde el menú contextual, espera
    control.anadir(vec![tarde.clone()]);
    p.captura(0, "c11-convirtiendo");
    p.esperar("el resumen", |v| v.get_pantalla() == Pantalla::Resumen);
    assert!(p.v.get_esperan());
    p.captura(0, "c12-resumen");
    assert_eq!((p.v.get_convertidos(), p.v.get_archivos().row_count()), (10, 10));
    // Dónde están: en dos carpetas, así que la dice cada fila
    assert_eq!((p.v.get_aviso_guardados().as_str(), p.v.get_carpeta_guardados().as_str()), ("10 PDF guardados en 2 carpetas, cada uno junto a su original", ""));
    let guardado = |nombre: &str| p.v.get_archivos().row_data(p.fila(nombre).0 as usize).unwrap().guardado;
    assert_eq!(guardado("rebut-ca.pdf"), format!("Guardado como rebut-ca-editable.pdf\nen {}", sub.display()));
    let (_, estado, dicho) = p.fila("nomina-firmada-es.pdf");
    assert!(estado == Estado::Convertido && dicho.contains("sin la firma digital"), "{dicho}");
    assert!(p.fila("rebut-javascript-ca.pdf").2.contains("sin JavaScript"));
    for n in ["contrato-es-editable", "nomina-es-editable (2)", "largo-31-paginas-es-editable", "nomina-protegida-es-editable", "sub/protegida-2-es-editable", "sub/rebut-ca-editable"] {
        assert!(std::fs::read(pdfs.join(format!("{n}.pdf"))).unwrap().starts_with(b"%PDF-"), "{n}");
    }
    assert_eq!(std::fs::read(pdfs.join("nomina-es-editable.pdf")).unwrap(), b"el de antes");
    let (_, estado, dicho) = p.fila("contrato-escaneado-es.pdf");
    assert!(estado == Estado::Revisar && dicho.contains("revisa el texto: estaba escaneado") && pdfs.join("contrato-escaneado-es-editable.pdf").exists(), "{dicho}");

    // Las tarjetas: una enseña solo los suyos, y otra vez, todos. Copiar se lo lleva todo aunque se esté filtrando
    let tarjetas: Vec<_> = p.v.get_tarjetas().iter().map(|t| (t.estado, t.cuantos)).collect();
    assert_eq!(tarjetas, [(Estado::Convertido, 8), (Estado::Revisar, 2)]);
    p.v.invoke_filtrar(Estado::Revisar);
    assert_eq!((p.v.get_archivos().row_count(), p.v.get_total()), (2, 10));
    assert!(p.v.get_archivos().iter().all(|a| a.estado == Estado::Revisar));
    p.captura(0, "c22-resumen-filtrado");
    p.ajustar(|a| (a.tema, a.tamano_texto) = (2, 150));
    p.captura(0, "c23-resumen-filtrado-oscuro-y-grande");
    p.ajustar(|a| (a.tema, a.tamano_texto) = (0, 0));
    assert!(p.v.get_filtrando(), "Cambiar la configuración no quita el filtro");
    p.v.invoke_copiar_resumen();
    let texto = copiado.borrow().clone();
    assert!(texto.starts_with("10 de 10 PDF convertidos\n") && texto.lines().count() == 11, "{texto}");
    assert!(texto.contains(&format!("✅ {} · Convertido · 1 página · 51 campos · Guardado como nomina-es-editable (2).pdf", pdfs.join("nomina-es.pdf").display())), "{texto}");
    p.v.invoke_filtrar(Estado::Revisar);
    assert_eq!((p.v.get_archivos().row_count(), p.v.get_filtrando()), (10, false));

    // Editar abre el que ha salido, en su ventana, y no lo abre dos veces
    let hecho = pdfs.join("nomina-es-editable (2).pdf");
    for _ in 0..2 {
        p.v.invoke_editar(p.fila("nomina-es.pdf").0);
        p.ventanas.borrow()[1].set_size(PhysicalSize::new(1000, 760));
        p.esperar("el editor", |_| !control.en_el_editor().is_empty());
        assert_eq!(control.en_el_editor(), std::slice::from_ref(&hecho));
    }
    p.captura(1, "c13-editor");
    p.ajustar(|a| (a.tema, a.tamano_texto) = (2, 150));
    p.captura(1, "c14-editor-oscuro-y-grande");
    p.ajustar(|a| (a.tema, a.tamano_texto) = (0, 0));

    // Con una tarjeta puesta, Editar abre el de la fila que se ve
    p.v.invoke_filtrar(Estado::Revisar);
    let visto = p.v.get_archivos().row_data(0).unwrap().guardado;
    p.v.invoke_editar(0);
    p.ventanas.borrow()[2].set_size(PhysicalSize::new(1000, 760));
    p.esperar("el otro editor", |_| control.en_el_editor().len() == 2);
    let escaneado = control.en_el_editor()[1].clone();
    assert!(escaneado.to_string_lossy().contains("esca") && visto.contains(&*escaneado.file_name().unwrap().to_string_lossy()), "{visto}");

    // Lo que esperaba va a otra lista; y si se cancela a medias, se cuenta lo que ha salido
    p.v.invoke_vaciar();
    p.revisada(1);
    assert_eq!((p.v.get_pantalla(), p.v.get_esperan(), p.fila("protegida-3-es.pdf").1), (Pantalla::Lista, false, Estado::Protegido));
    p.v.invoke_vaciar();
    control.anadir(vec![sub.join("rebut-ca.pdf"), pdfs.join("largo-31-paginas-es.pdf"), pdfs.join("contrato-es.pdf")]);
    p.revisada(3);
    assert_eq!(p.v.get_cuantos_guardados(), 10);
    p.v.invoke_forzar(1);
    p.v.invoke_convertir();
    p.esperar("el primero", |v| v.get_hechos() == 1);
    p.v.invoke_cancelar();
    p.esperar("cancelar", |v| v.get_pantalla() == Pantalla::Resumen);
    p.captura(0, "c15-cancelado");
    assert!(p.v.get_cancelado() && p.v.get_convertidos() == 1);
    assert_eq!(p.fila("contrato-es.pdf").2, "No se ha llegado a convertir");
    assert!(!std::fs::read_dir(&pdfs).unwrap().flatten().any(|e| e.path().extension().is_some_and(|x| x == "part")));

    p.v.invoke_vaciar();
    assert_eq!((p.v.get_pantalla(), p.v.get_archivos().row_count()), (Pantalla::Inicio, 0));

    // Desde Inicio se vuelve a todo lo convertido: las dos tandas, lo último primero, y dice si alguno ya no está
    assert_eq!(p.v.get_cuantos_guardados(), 11);
    p.captura(0, "c18-inicio-con-convertidos");
    std::fs::remove_file(pdfs.join("contrato-es-editable.pdf")).unwrap();
    p.v.invoke_ver_guardados();
    p.captura(0, "c19-ya-convertidos");
    let g = p.v.get_guardados();
    let filas: Vec<_> = (0..g.row_count()).map(|i| g.row_data(i).unwrap()).collect();
    assert_eq!((p.v.get_pantalla(), filas.len(), filas[0].guardado.contains("rebut-ca-editable (2).pdf")), (Pantalla::Guardados, 11, true));
    let falta = filas.iter().find(|f| f.nombre == "contrato-es.pdf").unwrap();
    assert_eq!((falta.estado, falta.detalle.as_str()), (Estado::Error, "Ya no está donde se guardó"));
    // Editar abre el de esta lista, aunque la otra esté vacía
    let nomina = filas.iter().position(|f| f.guardado.contains("nomina-es-editable (2).pdf")).unwrap();
    p.v.invoke_editar(nomina as i32);
    assert_eq!(control.en_el_editor(), [hecho, escaneado]);
    p.ajustar(|a| (a.tema, a.tamano_texto) = (2, 150));
    p.captura(0, "c20-ya-convertidos-oscuro-y-grande");
    p.ajustar(|a| (a.tema, a.tamano_texto) = (0, 0));
    p.tecla(Key::Escape);
    assert_eq!(p.v.get_pantalla(), Pantalla::Inicio);

    // Todos en la misma carpeta: se dice arriba, con su botón
    control.anadir(vec![pdfs.join("contrato-es.pdf"), pdfs.join("nomina-es.pdf")]);
    p.revisada(2);
    p.v.invoke_convertir();
    p.esperar("el resumen", |v| v.get_pantalla() == Pantalla::Resumen);
    assert_eq!((p.v.get_aviso_guardados().as_str(), p.v.get_carpeta_guardados().as_str()), ("2 PDF guardados en esta carpeta:", pdfs.display().to_string().as_str()));
    p.captura(0, "c21-resumen-una-carpeta");
    // Desde el resumen, lo nuevo empieza otra lista, aunque se esté en Configuración
    p.clic(ANCHO as f32 - 40.0, 42.0);
    assert_eq!(p.v.get_pantalla(), Pantalla::Configuracion);
    control.anadir(vec![tarde.clone()]);
    p.revisada(1);
    assert_eq!((p.v.get_pantalla(), p.v.get_cuantos_guardados()), (Pantalla::Lista, 12));
    p.v.invoke_vaciar();
    p.v.invoke_vaciar();

    // Lo que llega del menú contextual va a la lista y no se convierte solo. «Solo esta carpeta» manda sobre la configuración
    control.atender(Pedido { rutas: vec![pdfs.clone()], subcarpetas: Some(false) });
    p.esperar("la lista", |v| v.get_pantalla() == Pantalla::Lista);
    p.esperar("la revisión", |v| !v.get_buscando() && !v.get_revisando());
    let nombres: Vec<_> = p.v.get_archivos().iter().map(|a| a.nombre).collect();
    assert!(p.v.get_ajustes().subcarpetas && nombres.iter().any(|n| n == "nomina-es.pdf") && !nombres.iter().any(|n| n == "rebut-ca.pdf"), "{nombres:?}");
    // Y una carpeta «Con subcarpetas», aunque estén quitadas en la configuración
    p.ajustar(|a| a.subcarpetas = false);
    control.atender(Pedido { rutas: vec![pdfs.clone()], subcarpetas: Some(true) });
    p.esperar("los de dentro", |v| v.get_archivos().iter().any(|a| a.nombre == "rebut-ca.pdf"));
    p.esperar("la revisión", |v| !v.get_buscando() && !v.get_revisando());
    let empezado = Instant::now();
    p.esperar("por si acaso", |_| empezado.elapsed() > Duration::from_millis(1500));
    assert_eq!(p.v.get_pantalla(), Pantalla::Lista);
    p.v.invoke_vaciar();
    p.v.set_arrastrando(true);
    p.captura(0, "c16-arrastrando");
    p.v.set_pantalla(Pantalla::Acerca);
    p.captura(0, "c17-acerca");
    let _ = std::fs::remove_dir_all(carpeta);
}
