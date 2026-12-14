//! Mete en el ejecutable sus datos de versión.

#[path = "../../herramientas/recursos_windows.rs"]
mod recursos;

fn main() {
    println!("cargo:rerun-if-changed=../../herramientas/recursos_windows.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|s| s == "windows") {
        let mut res = recursos::nuevo();
        recursos::version(&mut res, "PDF Editable (terminal)", "pdf-editable.exe");
        recursos::enlazar(&res);
    }
}
