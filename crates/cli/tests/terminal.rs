//! La orden de terminal entera, con su proceso aislado, sobre una copia de los documentos inventados.

use std::path::Path;
use std::process::Command;

#[test]
fn convierte_los_documentos_inventados() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let carpeta = std::env::temp_dir().join(format!("pdf-editable-terminal-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    for e in std::fs::read_dir(raiz.join("tests/corpus")).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "pdf")) {
        std::fs::copy(e.path(), carpeta.join(e.file_name())).unwrap();
    }
    std::fs::write(carpeta.join("falso.pdf"), "MZ").unwrap();
    // Con una ruta relativa: el proceso aislado trabaja desde otra carpeta y tiene que encontrarla igual
    let recursos = if cfg!(windows) { "recursos/win-x64" } else { "recursos/linux-x64" };
    let s = Command::new(env!("CARGO_BIN_EXE_pdf-editable")).current_dir(&raiz).args(["--pdfium", recursos]).args(["--fuentes", "/usr/share/fonts"]).arg(&carpeta).output().unwrap();
    let dicho = String::from_utf8_lossy(&s.stdout).into_owned();
    let linea = |nombre: &str| dicho.lines().find_map(|l| l.strip_prefix(nombre)?.strip_prefix(": ")).unwrap_or_else(|| panic!("falta {nombre} en:\n{dicho}"));
    assert!(!s.status.success(), "hay documentos que tienen que fallar");
    assert!(linea("largo-31-paginas-es.pdf").contains("límite de páginas"), "{dicho}");
    assert!(linea("nomina-protegida-es.pdf").contains("contraseña"), "{dicho}");
    assert!(linea("falso.pdf").contains("no es un PDF"), "{dicho}");
    assert!(linea("nomina-firmada-es.pdf").contains("sin la firma digital"), "{dicho}");
    for n in ["contrato-escaneado-es", "rebut-escanejat-ca"] {
        let l = linea(&format!("{n}.pdf"));
        assert!(l.starts_with("convertido") && l.contains("con texto leído: revísalo") && !l.contains("fidelidad"), "{l}");
        assert!(std::fs::read(carpeta.join(format!("{n}-editable.pdf"))).unwrap().starts_with(b"%PDF-"));
    }
    for n in ["contrato-es", "nomina-es", "rebut-ca"] {
        let l = linea(&format!("{n}.pdf"));
        assert!(l.starts_with("convertido") && !l.contains(" 0 campos"), "{l}");
        assert!(std::fs::read(carpeta.join(format!("{n}-editable.pdf"))).unwrap().starts_with(b"%PDF-"));
    }
    std::fs::remove_dir_all(&carpeta).unwrap();

    // Si el proceso que convierte devolviera algo peligroso, el que lo repasa lo quita
    let taller = aislado::Taller { programa: env!("CARGO_BIN_EXE_pdf-editable").into(), pdfium: std::path::absolute(nucleo::buscar_pdfium(Some(&raiz.join(recursos))).unwrap()).unwrap() };
    let peligroso = std::fs::read(raiz.join("tests/corpus/rebut-javascript-ca.pdf")).unwrap();
    let limpio = aislado::Proceso::nuevo(&taller).unwrap().repasar(&peligroso, None, None).unwrap();
    for resto in [&b"JavaScript"[..], b"Launch", b"EmbeddedFile", b"OpenAction"] {
        let hay = |v: &[u8]| v.windows(resto.len()).any(|w| w == resto);
        assert!(hay(&peligroso) && !hay(&limpio), "{}", String::from_utf8_lossy(resto));
    }
}
