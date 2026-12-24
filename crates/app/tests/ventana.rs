//! El editor, con ratón y teclado simulados y sin pantalla. Con `CAPTURAS=<carpeta>`, guarda además las imágenes.

use nucleo::{Catalogo, Limites, Opciones, cargar_pdfium, convertir};
use pdf_editable_app::{VentanaEditor, editor};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, PhysicalSize, PlatformError, Rgb8Pixel, SharedPixelBuffer};
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct SinPantalla(Rc<MinimalSoftwareWindow>);

impl Platform for SinPantalla {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

const ANCHO: u32 = 1000;
const ALTO: u32 = 760;
/// Dónde están los botones que abren un menú.
const MENUS: [(f32, &str); 3] = [(699.0, "14-cajas"), (752.0, "15-color"), (792.0, "16-fondo")];

struct Prueba {
    ventana: Rc<MinimalSoftwareWindow>,
    v: VentanaEditor,
}

impl Prueba {
    fn captura(&self, nombre: &str) {
        let mut b = SharedPixelBuffer::<Rgb8Pixel>::new(ANCHO, ALTO);
        self.ventana.request_redraw();
        self.ventana.draw_if_needed(|r| {
            r.render(b.make_mut_slice(), ANCHO as usize);
        });
        if let Some(d) = std::env::var_os("CAPTURAS") {
            image::save_buffer(PathBuf::from(d).join(format!("{nombre}.png")), b.as_bytes(), ANCHO, ALTO, image::ColorType::Rgb8).unwrap();
        }
    }

    fn raton(&self, de: (f32, f32), a: (f32, f32), soltar: bool) {
        let p = |(x, y)| LogicalPosition::new(x, y);
        let w = self.v.window();
        w.dispatch_event(WindowEvent::PointerMoved { position: p(de) });
        w.dispatch_event(WindowEvent::PointerPressed { position: p(de), button: PointerEventButton::Left });
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            w.dispatch_event(WindowEvent::PointerMoved { position: p((de.0 + (a.0 - de.0) * t, de.1 + (a.1 - de.1) * t)) });
        }
        if soltar {
            self.soltar(a);
        }
    }

    fn soltar(&self, a: (f32, f32)) {
        self.v.window().dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(a.0, a.1), button: PointerEventButton::Left });
    }

    fn tecla(&self, t: impl Into<slint::SharedString>) {
        let text = t.into();
        self.v.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.v.window().dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn con_control(&self, t: &str) {
        let text: slint::SharedString = slint::platform::Key::Control.into();
        self.v.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.tecla(t);
        self.v.window().dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn campo(&self, texto: &str) -> (i32, pdf_editable_app::Zona) {
        let m = self.v.get_campos();
        let i = (0..m.row_count()).find(|&i| m.row_data(i).unwrap().texto == texto).unwrap_or_else(|| panic!("falta «{texto}»"));
        (i as i32, m.row_data(i).unwrap().zona)
    }

    /// El sitio de la ventana donde cae un punto de la página.
    fn en_ventana(&self, x: f32, y: f32) -> (f32, f32) {
        let e = self.v.get_escala();
        let (ox, oy) = (self.v.get_hoja_x(), self.v.get_hoja_y());
        (ox + x * e, oy + y * e)
    }
}

#[test]
fn mover_estirar_y_borrar() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let recursos = raiz.join("recursos").join(if cfg!(windows) { "win-x64" } else { "linux-x64" });
    // SAFETY: es la única prueba de este ejecutable y aún no hay otros hilos que lean variables
    unsafe {
        std::env::set_var("PDF_EDITABLE_PDFIUM", &recursos);
        std::env::set_var("PDF_EDITABLE_FUENTES", "/usr/share/fonts");
    };
    let carpeta = std::env::temp_dir().join(format!("pdf-editable-prueba-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let ruta = carpeta.join("nomina-editable.pdf");
    {
        let mut fuentes = Catalogo::carpetas_del_sistema();
        fuentes.push("/usr/share/fonts".into());
        let pdfium = cargar_pdfium(None).expect("falta PDFium: herramientas/recursos.sh");
        let op = Opciones { clave: None, mantener_clave: true, limites: Limites::default(), enlaces_editables: true };
        let datos = std::fs::read(raiz.join("tests/corpus/nomina-es.pdf")).unwrap();
        std::fs::write(&ruta, convertir(&pdfium, &Catalogo::leer(&fuentes), &datos, &op).unwrap().pdf).unwrap();
    }

    let ventana = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(SinPantalla(ventana.clone()))).unwrap();
    let v = VentanaEditor::new().unwrap();
    let taller = aislado::Taller { programa: env!("CARGO_BIN_EXE_pdf-editable-app").into(), pdfium: nucleo::buscar_pdfium(None).unwrap() };
    let control = editor::preparar_con(&v, Some(taller));
    ventana.set_size(PhysicalSize::new(ANCHO, ALTO));
    v.show().unwrap();
    v.window().dispatch_event(WindowEvent::WindowActiveChanged(true));
    let p = Prueba { ventana, v };
    p.captura("0-vacia");

    control.abrir(ruta.clone());
    p.captura("1-abierta");
    assert!(p.v.get_abierto() && !p.v.get_modificado());
    let cuantos = p.v.get_campos().row_count();
    assert!(cuantos > 40);

    // Un clic lo elige, y su texto pasa a la barra
    let z = p.campo("Empresa Inventada, S. A.").1;
    let a = p.en_ventana(z.x + 6.0, z.y + z.alto / 2.0);
    p.raton(a, a, true);
    assert_eq!((p.v.get_texto().as_str(), p.v.get_modificado()), ("Empresa Inventada, S. A.", false));
    p.captura("1b-elegido");

    // Arrastrar: se mueve lo mismo que el ratón
    let nombre = "Persona Inventada Ejemplo";
    let (i, z) = p.campo(nombre);
    let cogido = p.en_ventana(z.x + 20.0, z.y + z.alto / 2.0);
    let destino = (cogido.0 - 80.0, cogido.1 + 60.0);
    p.raton(cogido, destino, false);
    p.captura("2-arrastrando");
    p.soltar(destino);
    let m = p.campo(nombre).1;
    let e = p.v.get_escala();
    assert!((m.x - z.x + 80.0 / e).abs() < 0.1 && (m.y - z.y - 60.0 / e).abs() < 0.1, "{z:?} → {m:?}");
    assert!((m.ancho - z.ancho).abs() < 0.01 && p.v.get_modificado() && p.v.get_elegido() == i);
    p.captura("3-movida");

    // Estirar desde el lado derecho: solo cambia el ancho
    let lado = p.en_ventana(m.x + m.ancho, m.y + m.alto / 2.0);
    let lado = (lado.0 + 5.0, lado.1);
    p.raton(lado, (lado.0 - 100.0, lado.1 + 7.0), true);
    let g = p.campo(nombre).1;
    assert!((g.ancho - m.ancho + 100.0 / e).abs() < 0.1 && (g.alto - m.alto).abs() < 0.01 && (g.x - m.x).abs() < 0.01, "{m:?} → {g:?}");
    // Y desde la esquina de arriba a la izquierda: el lado contrario no se mueve
    let esquina = p.en_ventana(g.x, g.y);
    let esquina = (esquina.0 - 5.0, esquina.1 - 5.0);
    p.raton(esquina, (esquina.0 - 30.0, esquina.1 - 12.0), true);
    let h = p.campo(nombre).1;
    assert!((h.x - g.x + 30.0 / e).abs() < 0.1 && (h.y - g.y + 12.0 / e).abs() < 0.1, "{g:?} → {h:?}");
    assert!((h.x + h.ancho - g.x - g.ancho).abs() < 0.01 && (h.y + h.alto - g.y - g.alto).abs() < 0.01);
    p.captura("4-estirada");

    // Teclado: flechas, Supr, deshacer y rehacer
    p.tecla(slint::platform::Key::RightArrow);
    assert!((p.campo(nombre).1.x - h.x - 1.0).abs() < 0.01);
    p.tecla(slint::platform::Key::Delete);
    assert_eq!((p.v.get_campos().row_count(), p.v.get_elegido()), (cuantos - 1, -1));
    p.captura("5-borrada");
    for _ in 0..5 {
        p.con_control("z");
    }
    assert_eq!(p.campo(nombre).1, z);
    assert!(!p.v.get_modificado() && !p.v.get_se_puede_deshacer());
    for _ in 0..5 {
        p.con_control("y");
    }
    assert_eq!(p.v.get_campos().row_count(), cuantos - 1);

    // Guardar y volver a abrir
    p.con_control("s");
    assert!(!p.v.get_modificado());
    control.abrir(ruta.clone());
    assert_eq!(p.v.get_campos().row_count(), cuantos - 1);

    // Con cambios sin guardar, pregunta antes de abrir otro
    p.tecla(slint::platform::Key::Tab);
    p.tecla(slint::platform::Key::Delete);
    control.abrir(ruta);
    p.captura("6-pregunta");
    assert_eq!(p.v.get_aviso(), pdf_editable_app::Aviso::SinGuardar);
    p.v.invoke_seguir(false);
    assert_eq!(p.v.get_campos().row_count(), cuantos - 1);
    aspecto(&p, &control);
    copiar_y_pegar(&p, &control);
    guardar_como(&p, &control);
    let _ = std::fs::remove_dir_all(carpeta);
}

/// Con otro nombre: el de antes no cambia y se sigue con el nuevo.
fn guardar_como(p: &Prueba, control: &editor::Control) {
    use slint::platform::Key;
    let original = control.ruta().unwrap();
    control.abrir(original.clone());
    if p.v.get_aviso() == pdf_editable_app::Aviso::SinGuardar {
        p.v.invoke_seguir(false);
    }
    let antes = std::fs::read(&original).unwrap();
    let cuantos = p.v.get_campos().row_count();
    p.tecla(Key::Tab);
    p.tecla(Key::Delete);

    let sub = original.parent().unwrap().join("otra carpeta");
    std::fs::create_dir_all(&sub).unwrap();
    // Sin «.pdf», se le pone
    assert!(control.guardar_como(sub.join("copia v1.2")));
    let copia = sub.join("copia v1.2.pdf");
    assert_eq!((control.ruta().unwrap(), p.v.get_nombre().as_str(), p.v.get_modificado()), (copia.clone(), "copia v1.2.pdf", false));
    assert_eq!(std::fs::read(&original).unwrap(), antes);
    p.captura("17-guardado-como");

    // Lo siguiente se guarda ya en la copia
    p.tecla(Key::Tab);
    p.tecla(Key::Delete);
    p.con_control("s");
    assert!(!p.v.get_modificado() && std::fs::read(&original).unwrap() == antes);
    control.abrir(copia.clone());
    assert_eq!(p.v.get_campos().row_count(), cuantos - 2);

    // No pisa otro PDF sin avisar, y si no se puede guardar se sigue con el de antes
    assert!(!control.guardar_como(sub.join("copia v1.2")) && p.v.get_mensaje_de_error());
    assert!(!control.guardar_como(sub.join("no existe/x.pdf")) && p.v.get_mensaje_de_error());
    assert_eq!(control.ruta().unwrap(), copia);

    // El atajo y el botón, sin abrir el diálogo del sistema
    let veces = Rc::new(std::cell::Cell::new(0));
    let v = veces.clone();
    p.v.on_guardar_como(move || v.set(v.get() + 1));
    let mayusculas: slint::SharedString = Key::Shift.into();
    p.v.window().dispatch_event(WindowEvent::KeyPressed { text: mayusculas.clone() });
    p.con_control("S");
    p.v.window().dispatch_event(WindowEvent::KeyReleased { text: mayusculas });
    assert_eq!(veces.get(), 1);
    p.raton((110.0, 26.0), (110.0, 26.0), true);
    assert_eq!(veces.get(), 2);
}

/// Copiar y pegar campos con los atajos y los botones.
fn copiar_y_pegar(p: &Prueba, control: &editor::Control) {
    use slint::platform::Key;
    let abrir = || {
        control.abrir(control.ruta().unwrap());
        if p.v.get_aviso() == pdf_editable_app::Aviso::SinGuardar {
            p.v.invoke_seguir(false);
        }
    };
    abrir();
    let (cuantos, uno) = (p.v.get_campos().row_count(), "Salario base");
    let copias = |t: &str| p.v.get_campos().iter().filter(|c| c.texto == t).map(|c| c.zona).collect::<Vec<_>>();
    let z = p.campo(uno).1;
    // Sin nada copiado no pega
    p.con_control("v");
    assert!(!p.v.get_se_puede_pegar() && !p.v.get_se_puede_deshacer());
    let a = p.en_ventana(z.x + 6.0, z.y + z.alto / 2.0);
    p.raton(a, a, true);
    p.con_control("c");
    assert!(p.v.get_se_puede_pegar() && !p.v.get_modificado() && p.v.get_mensaje().starts_with("Campo copiado"));
    // Cada copia queda elegida, algo apartada de la anterior y del mismo tamaño
    p.con_control("v");
    p.captura("18-pegado");
    p.con_control("v");
    let v = copias(uno);
    assert_eq!((v.len(), p.v.get_cuantos(), p.v.get_campos().row_count()), (3, 1, cuantos + 2));
    for (i, c) in v.iter().enumerate() {
        let d = 12.0 * i as f32;
        assert!((c.x - z.x - d).abs() < 0.01 && (c.y - z.y - d).abs() < 0.01 && (c.ancho - z.ancho).abs() < 0.01, "{z:?} → {c:?}");
    }
    assert_eq!(p.v.get_texto(), uno);

    // La copia se cambia sin tocar el original, se borra, y todo se deshace y se rehace
    p.v.invoke_escribir("Copia inventada".into());
    p.tecla(Key::Escape);
    p.v.invoke_confirmar();
    p.con_control("z");
    p.con_control("y");
    assert_eq!((copias(uno).len(), copias("Copia inventada").len()), (2, 1));
    let b = p.en_ventana(v[2].x + v[2].ancho - 4.0, v[2].y + v[2].alto - 3.0);
    p.raton(b, b, true);
    assert_eq!(p.v.get_texto(), "Copia inventada");
    p.tecla(Key::Delete);
    assert_eq!(p.v.get_campos().row_count(), cuantos + 1);
    for _ in 0..4 {
        p.con_control("z");
    }
    assert!(p.v.get_campos().row_count() == cuantos && !p.v.get_modificado());
    for _ in 0..3 {
        p.con_control("y");
    }
    assert_eq!((copias(uno).len(), copias("Copia inventada").len()), (2, 1));

    // Copiar, borrar y pegar hace lo mismo que cortar. Con los botones y con varios campos
    control_a(p);
    let elegidos = p.v.get_cuantos();
    p.raton((256.0, 26.0), (256.0, 26.0), true);
    assert_eq!(p.v.get_mensaje(), format!("{elegidos} campos copiados. Pégalos con Ctrl+V en esta página o en otra."));
    p.tecla(Key::Delete);
    assert_eq!(p.v.get_campos().row_count(), 0);
    p.raton((296.0, 26.0), (296.0, 26.0), true);
    assert_eq!((p.v.get_cuantos(), p.v.get_campos().row_count() as i32), (elegidos, elegidos));
    p.captura("19-pegados-todos");
    let (ancho, alto) = (p.v.get_ancho_pagina(), p.v.get_alto_pagina());
    assert!(p.v.get_campos().iter().all(|c| c.zona.x >= 0.0 && c.zona.y >= 0.0 && c.zona.x + c.zona.ancho <= ancho + 0.01 && c.zona.y + c.zona.alto <= alto + 0.01));
    p.con_control("z");
    p.con_control("z");

    // Guardado, son campos como los demás
    p.con_control("s");
    assert!(!p.v.get_modificado(), "{}", p.v.get_mensaje());
    abrir();
    assert_eq!((p.v.get_campos().row_count(), copias("Copia inventada").len(), p.v.get_se_puede_pegar()), (cuantos + 2, 1, false));
}

fn control_a(p: &Prueba) {
    p.con_control("a");
    assert_eq!(p.v.get_cuantos() as usize, p.v.get_campos().row_count());
}

/// Varios campos a la vez y la barra del texto y la letra.
fn aspecto(p: &Prueba, control: &editor::Control) {
    use slint::platform::Key;
    let pulsar = |nombre: &str| {
        let z = p.campo(nombre).1;
        let a = p.en_ventana(z.x + 6.0, z.y + z.alto / 2.0);
        p.raton(a, a, true);
    };
    let elegidos = || p.v.get_campos().iter().filter(|c| c.elegido).count();

    // Ctrl+clic suma y quita; un clic normal deja solo ese
    let (uno, otro) = ("Salario base", "Antigüedad");
    pulsar(uno);
    let control_pulsado = |si: bool| {
        let text: slint::SharedString = Key::Control.into();
        p.v.window().dispatch_event(if si { WindowEvent::KeyPressed { text } } else { WindowEvent::KeyReleased { text } });
    };
    control_pulsado(true);
    pulsar(otro);
    assert_eq!((elegidos(), p.v.get_cuantos(), p.v.get_elegido()), (2, 2, p.campo(otro).0));
    pulsar(otro);
    assert_eq!((elegidos(), p.v.get_elegido()), (1, p.campo(uno).0));
    pulsar(otro);
    control_pulsado(false);
    p.captura("7-dos-elegidos");

    // Arrastrar uno de los dos los mueve a la vez, y se deshace de una vez
    let (a, b) = (p.campo(uno).1, p.campo(otro).1);
    let de = p.en_ventana(a.x + 6.0, a.y + a.alto / 2.0);
    p.raton(de, (de.0 + 30.0, de.1 + 6.0), true);
    let (a2, b2) = (p.campo(uno).1, p.campo(otro).1);
    assert!((a2.x - a.x - 30.0 / p.v.get_escala()).abs() < 0.1 && (b2.x - b.x - a2.x + a.x).abs() < 0.01 && (b2.y - b.y - a2.y + a.y).abs() < 0.01);
    p.con_control("z");
    assert_eq!((p.campo(uno).1, p.campo(otro).1, elegidos()), (a.clone(), b.clone(), 2));

    // Rodear con el ratón desde el papel
    let (de, hasta) = (p.en_ventana(a.x - 8.0, a.y - 1.0), p.en_ventana(a.x + 40.0, b.y + b.alto - 2.0));
    p.raton(de, hasta, false);
    p.captura("8-rodeando");
    p.soltar(hasta);
    assert!(elegidos() >= 2 && p.v.get_texto().is_empty());

    // Tamaño, separación y alineación de todos los elegidos
    let antes = p.v.get_aspecto();
    p.v.invoke_paso_cuerpo(2);
    p.v.invoke_poner_separacion("0,5".into());
    p.v.invoke_alinear(1);
    let d = p.v.get_aspecto();
    assert_eq!((d.separacion.as_str(), d.alineacion), ("0,5", 1), "{antes:?} → {d:?}");
    assert!(p.campo(uno).1.alto > a.alto && p.v.get_modificado());
    p.captura("9-aspecto");
    p.v.invoke_poner_cuerpo("letras".into());
    assert!(p.v.get_mensaje_de_error());

    // Escribir en el cuadro del texto: cambia el campo, se avisa si no cabe y se deshace entero
    pulsar("Empresa Inventada, S. A.");
    p.tecla(Key::Return);
    for c in "Otra persona".chars() {
        p.tecla(c);
    }
    assert_eq!(p.v.get_texto(), "Otra persona");
    p.v.invoke_confirmar();
    std::thread::sleep(std::time::Duration::from_millis(200));
    slint::platform::update_timers_and_animations();
    p.campo("Otra persona");
    p.captura("10-texto");
    // Supr y las flechas son del cuadro mientras se escribe
    p.tecla(Key::Backspace);
    assert_eq!((p.v.get_texto().as_str(), p.v.get_cuantos()), ("Otra person", 1));
    p.con_control("z");
    assert_eq!(p.v.get_texto(), "Empresa Inventada, S. A.");
    p.tecla(Key::Escape);

    // Tipografía: se busca, se pone y se guarda
    p.raton((100.0, 79.0), (100.0, 79.0), true);
    p.captura("11-lista");
    for c in "co".chars() {
        p.tecla(c);
    }
    let m = p.v.get_letras();
    assert!(m.row_count() > 1 && m.iter().filter(|l| !l.clave.is_empty()).all(|l| l.nombre.to_lowercase().contains("co")));
    let letra = m.row_data(1).unwrap();
    p.tecla(Key::Return);
    assert_eq!(p.v.get_aspecto().letra, letra.nombre);
    p.captura("12-letra");

    // Negrita, cursiva y subrayado, con los atajos; se quitan igual
    for (tecla, i) in [("b", 0), ("i", 1), ("u", 2)] {
        p.con_control(tecla);
        let a = p.v.get_aspecto();
        assert_eq!([a.negrita, a.cursiva, a.subrayado], [true, i >= 1, i >= 2], "{tecla}: {}", p.v.get_mensaje());
    }
    p.con_control("b");
    let a = p.v.get_aspecto();
    assert_eq!([a.negrita, a.cursiva, a.subrayado], [false, true, true]);
    p.con_control("i");
    // La lista no enseña las fuentes hechas por la app
    p.v.invoke_buscar_letra("".into());
    assert!(p.v.get_letras().iter().all(|l| !l.clave.ends_with("-PES")));

    // Colores: de la paleta, por su código y sin fondo
    p.v.invoke_poner_color("#C00000".into());
    p.v.invoke_poner_fondo("fff2cc".into());
    let a = p.v.get_aspecto();
    assert_eq!((a.color, a.fondo), (slint::Color::from_rgb_u8(0xC0, 0, 0), slint::Color::from_rgb_u8(0xFF, 0xF2, 0xCC)));
    assert!(p.v.get_colores().iter().any(|c| c.codigo == "#C00000"));
    p.v.invoke_poner_color("rojo".into());
    assert!(p.v.get_mensaje_de_error());
    p.captura("13-adornos");

    // Mayúsculas y minúsculas
    p.v.invoke_cambiar_caja(0);
    assert_eq!(p.v.get_texto(), "EMPRESA INVENTADA, S. A.");
    p.con_control("z");
    let letra = p.v.get_aspecto();

    p.con_control("s");
    assert!(!p.v.get_modificado(), "{}", p.v.get_mensaje());
    control.abrir(control.ruta().unwrap());
    pulsar("Empresa Inventada, S. A.");
    assert_eq!(p.v.get_aspecto(), letra);
    p.v.invoke_poner_fondo("".into());
    assert_eq!(p.v.get_aspecto().fondo, slint::Color::default());

    // Las opciones del menú «Aa», pulsándolas: llamar a la función no demuestra que el menú la llame
    let original = p.v.get_texto();
    for (i, esperado) in ["EMPRESA INVENTADA, S. A.", "empresa inventada, s. a.", "Empresa inventada, s. a.", "Empresa Inventada, S. A."].iter().enumerate() {
        p.raton((MENUS[0].0, 79.0), (MENUS[0].0, 79.0), true);
        let opcion = (740.0, 121.0 + 32.0 * i as f32);
        p.raton(opcion, opcion, true);
        assert_eq!(p.v.get_texto(), *esperado, "opción {i} del menú");
    }
    assert_eq!(p.v.get_texto(), original);
    // Y un color de cada paleta: el segundo de la primera fila
    for (x, _) in &MENUS[1..] {
        p.raton((*x, 79.0), (*x, 79.0), true);
        // Las dos paletas se abren pegadas al borde derecho de la ventana
        let muestra = (ANCHO as f32 - 236.0, 150.0);
        p.raton(muestra, muestra, true);
    }
    let a = p.v.get_aspecto();
    assert_eq!((a.color, a.fondo), (slint::Color::from_rgb_u8(0x40, 0x40, 0x40), slint::Color::from_rgb_u8(0xF2, 0xF2, 0xF2)));

    // Los menús se abren con el ratón y caben en la ventana
    for (x, nombre) in MENUS {
        p.raton((x, 79.0), (x, 79.0), true);
        p.captura(nombre);
        p.tecla(Key::Escape);
        p.raton((700.0, 700.0), (700.0, 700.0), true);
        pulsar("Empresa Inventada, S. A.");
    }
}
