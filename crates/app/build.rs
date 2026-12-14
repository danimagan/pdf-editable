//! Compila la interfaz con el estilo Fluent, el de Windows 11, y mete los iconos en el ejecutable.

use resvg::{tiny_skia, usvg};
use std::path::{Path, PathBuf};

fn main() {
    let ui = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui");
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config(ui.join("app.slint"), config).expect("no se puede compilar la interfaz");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|s| s == "windows") {
        poner_iconos(&ui.join("icono"));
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

/// Escribe un archivo de recursos (.res) con los iconos en todos sus tamaños. El enlazador lo acepta tal cual, así que no
/// hace falta `rc.exe`.
///
/// Formato: <https://learn.microsoft.com/windows/win32/menurc/resourceheader>. Cada tamaño es un recurso RT_ICON (3), y
/// la lista de los de un icono, un RT_GROUP_ICON (14).
fn poner_iconos(carpeta: &Path) {
    const LADOS: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut res = Vec::new();
    let mut recurso = |tipo: u16, numero: u16, opciones: u16, contenido: &[u8]| {
        res.extend((contenido.len() as u32).to_le_bytes());
        res.extend(32u32.to_le_bytes()); // Lo que mide esta cabecera
        for n in [0xFFFF, tipo, 0xFFFF, numero, 0, 0, opciones, 0x0409, 0, 0, 0, 0] {
            res.extend(n.to_le_bytes());
        }
        res.extend(contenido);
        res.resize(res.len().next_multiple_of(4), 0);
    };
    recurso(0, 0, 0, &[]); // Así empieza todo archivo .res

    for (i, icono) in ICONOS.into_iter().enumerate() {
        let mut grupo: Vec<u8> = [0, 1, LADOS.len() as u16].iter().flat_map(|n: &u16| n.to_le_bytes()).collect();
        for (j, lado) in LADOS.into_iter().enumerate() {
            let png = dibujar(&carpeta.join(format!("{icono}{}.svg", if lado < 32 { "-pequeno" } else { "" })), lado);
            let numero = (i * LADOS.len() + j + 1) as u16;
            recurso(3, numero, 0x1010, &png);
            // Ancho y alto (256 se escribe 0), sin paleta, 1 plano y 32 bits por punto
            grupo.extend([lado as u8, lado as u8, 0, 0, 1, 0, 32, 0]);
            grupo.extend((png.len() as u32).to_le_bytes());
            grupo.extend(numero.to_le_bytes());
        }
        recurso(14, i as u16 + 1, 0x1030, &grupo);
    }

    let destino = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("icono.res");
    std::fs::write(&destino, res).expect("no se puede escribir el icono");
    println!("cargo:rustc-link-arg-bins={}", destino.display());
}
