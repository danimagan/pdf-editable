//! Compila la interfaz con el estilo Fluent, el de Windows 11, y mete en el ejecutable los iconos y los datos de versión.

#[path = "../../herramientas/recursos_windows.rs"]
mod recursos;

use resvg::{tiny_skia, usvg};
use std::path::{Path, PathBuf};

fn main() {
    let ui = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui");
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config(ui.join("app.slint"), config).expect("no se puede compilar la interfaz");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|s| s == "windows") {
        println!("cargo:rerun-if-changed=../../herramientas/recursos_windows.rs");
        let mut res = recursos::nuevo();
        poner_iconos(&mut res, &ui.join("icono"));
        recursos::version(&mut res, "PDF Editable", "pdf-editable-app.exe");
        recursos::enlazar(&res);
    }
}

/// Dibuja el SVG en un cuadrado, como PNG.
fn dibujar(svg: &Path, lado: u32) -> Vec<u8> {
    println!("cargo:rerun-if-changed={}", svg.display());
    let arbol = usvg::Tree::from_data(&std::fs::read(svg).expect("falta el icono"), &usvg::Options::default()).expect("el icono no es un SVG");
    let mut dibujo = tiny_skia::Pixmap::new(lado, lado).unwrap();
    let escala = lado as f32 / arbol.size().width();
    resvg::render(&arbol, tiny_skia::Transform::from_scale(escala, escala), &mut dibujo.as_mut());
    dibujo.encode_png().expect("no se puede dibujar el icono")
}

/// Los iconos, por su número: el 1, que es el del ejecutable, y el de las ventanas del editor.
const ICONOS: [&str; 2] = ["pdf-editable", "editor"];

/// Los iconos en todos sus tamaños, dentro del ejecutable. Cada tamaño es un recurso RT_ICON (3), y la lista de los de un
/// icono, un RT_GROUP_ICON (14). El de la app se guarda también como .ico, para el instalador.
fn poner_iconos(res: &mut Vec<u8>, carpeta: &Path) {
    const LADOS: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    for (i, icono) in ICONOS.into_iter().enumerate() {
        let cabecera: Vec<u8> = [0, 1, LADOS.len() as u16].iter().flat_map(|n: &u16| n.to_le_bytes()).collect();
        let (mut grupo, mut ico, mut dibujos) = (cabecera.clone(), cabecera, Vec::new());
        for (j, lado) in LADOS.into_iter().enumerate() {
            let png = dibujar(&carpeta.join(format!("{icono}{}.svg", if lado < 32 { "-pequeno" } else { "" })), lado);
            let numero = (i * LADOS.len() + j + 1) as u16;
            recursos::recurso(res, 3, numero, 0x1010, &png);
            // Ancho y alto (256 se escribe 0), sin paleta, 1 plano y 32 bits por punto
            let mut ficha = vec![lado as u8, lado as u8, 0, 0, 1, 0, 32, 0];
            ficha.extend((png.len() as u32).to_le_bytes());
            grupo.extend(ficha.iter().copied().chain(numero.to_le_bytes()));
            ico.extend(ficha.into_iter().chain(((6 + 16 * LADOS.len() + dibujos.len()) as u32).to_le_bytes()));
            dibujos.extend(png);
        }
        recursos::recurso(res, 14, i as u16 + 1, 0x1030, &grupo);
        if i == 0 {
            std::fs::write(recursos::salida().join("pdf-editable.ico"), [ico, dibujos].concat()).expect("no se puede escribir el icono");
        }
    }
}
