// Recursos de los ejecutables de Windows, en formato .res. Lo incluyen los build.rs de la app y de la terminal. El
// enlazador lo acepta tal cual, así que no hace falta `rc.exe`.
//
// Formato: <https://learn.microsoft.com/windows/win32/menurc/resourceheader>.

use std::path::{Path, PathBuf};

/// Así empieza todo archivo .res: con un recurso vacío.
pub fn nuevo() -> Vec<u8> {
    let mut res = Vec::new();
    recurso(&mut res, 0, 0, 0, &[]);
    res
}

pub fn recurso(res: &mut Vec<u8>, tipo: u16, numero: u16, opciones: u16, contenido: &[u8]) {
    res.extend((contenido.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes()); // Lo que mide esta cabecera
    for n in [0xFFFF, tipo, 0xFFFF, numero, 0, 0, opciones, 0x0409, 0, 0, 0, 0] {
        res.extend(n.to_le_bytes());
    }
    res.extend(contenido);
    res.resize(res.len().next_multiple_of(4), 0);
}

/// Lo que enseña Windows en Propiedades › Detalles y en el Administrador de tareas.
///
/// Formato: <https://learn.microsoft.com/windows/win32/menurc/vs-versioninfo>.
pub fn version(res: &mut Vec<u8>, descripcion: &str, archivo: &str) {
    let v = env!("CARGO_PKG_VERSION");
    let n: Vec<u16> = v.split(['.', '-', '+']).take(3).map(|n| n.parse().unwrap_or(0)).collect();
    let numero = [n[1], n[0], 0, n[2]].map(u16::to_le_bytes).concat();
    let mut fija = [0xFEEF_04BDu32, 0x0001_0000].map(u32::to_le_bytes).concat();
    fija.extend([&numero[..], &numero[..]].concat()); // La del archivo y la del producto
    fija.extend([0x3Fu32, 0, 0x0004_0004, 1, 0, 0, 0].map(u32::to_le_bytes).concat()); // Un programa de Windows

    let textos = [
        ("CompanyName", "dmgtools"),
        ("FileDescription", descripcion),
        ("FileVersion", v),
        ("InternalName", archivo),
        ("LegalCopyright", "© 2026 dmgtools. Licencia MIT"),
        ("OriginalFilename", archivo),
        ("ProductName", "PDF Editable"),
        ("ProductVersion", v),
    ];
    let textos: Vec<u8> = textos.iter().flat_map(|(k, t)| { let t = utf16(t); bloque(k, 1, t.len() / 2, &t, &[]) }).collect();
    // 0C0A: español de España; 04B0: Unicode
    let textos = bloque("StringFileInfo", 1, 0, &[], &bloque("0C0A04B0", 1, 0, &[], &textos));
    let idioma = bloque("VarFileInfo", 1, 0, &[], &bloque("Translation", 0, 4, &[0x0A, 0x0C, 0xB0, 0x04], &[]));
    recurso(res, 16, 1, 0x30, &bloque("VS_VERSION_INFO", 0, fija.len(), &fija, &[textos, idioma].concat()));
}

/// Con el cero del final.
fn utf16(t: &str) -> Vec<u8> {
    t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// Un trozo de los datos de versión, con los que lleva dentro. Todo empieza en un múltiplo de 4.
fn bloque(clave: &str, tipo: u16, largo: usize, valor: &[u8], dentro: &[u8]) -> Vec<u8> {
    let mut b = [0, largo as u16, tipo].map(u16::to_le_bytes).concat();
    for parte in [&utf16(clave), valor, dentro] {
        b.extend(parte);
        b.resize(b.len().next_multiple_of(4), 0);
    }
    let total = b.len() as u16;
    b[..2].copy_from_slice(&total.to_le_bytes());
    b
}

/// Lo guarda y lo enlaza en el ejecutable.
pub fn enlazar(res: &[u8]) {
    let destino = salida().join("recursos.res");
    std::fs::write(&destino, res).expect("no se pueden escribir los recursos");
    println!("cargo:rustc-link-arg-bins={}", destino.display());
}

pub fn salida() -> PathBuf {
    std::env::var_os("OUT_DIR").map(|d| Path::new(&d).to_path_buf()).unwrap()
}
