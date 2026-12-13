//! Compila la interfaz con el estilo Fluent, el de Windows 11.

fn main() {
    let ui = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui");
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config(ui.join("editor.slint"), config).expect("no se puede compilar la interfaz");
}
