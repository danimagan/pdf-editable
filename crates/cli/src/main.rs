//! `pdf-editable`: línea de comandos de «PDF Editable».

use nucleo::{Limites, Pagina};
use std::path::PathBuf;
use std::process::ExitCode;

const AYUDA: &str = "\
pdf-editable — PDF Editable

Versión en desarrollo: de momento solo analiza los PDF, todavía no los convierte.

Uso: pdf-editable --analizar [opciones] <archivo.pdf | carpeta>...

Opciones:
  --sin-subcarpetas    en las carpetas, no entra en las subcarpetas
  --max-paginas <n>    páginas como mucho (por defecto 30; 0 = sin límite)
  --pdfium <carpeta>   carpeta donde está la biblioteca PDFium
  -h, --help           esta ayuda
  -V, --version        versión
";

fn main() -> ExitCode {
    let mut rutas = Vec::new();
    let (mut analizar, mut subcarpetas, mut pdfium) = (false, true, None);
    let mut limites = Limites::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("-h" | "--help") => {
                print!("{AYUDA}");
                return ExitCode::SUCCESS;
            }
            Some("-V" | "--version") => {
                println!("pdf-editable {}", nucleo::VERSION);
                return ExitCode::SUCCESS;
            }
            Some("--analizar") => analizar = true,
            Some("--sin-subcarpetas") => subcarpetas = false,
            Some("--max-paginas") => match args.next().and_then(|v| v.to_str()?.parse::<usize>().ok()) {
                Some(n) => limites.paginas = (n > 0).then_some(n),
                None => return uso("--max-paginas necesita un número"),
            },
            Some("--pdfium") => match args.next() {
                Some(v) => pdfium = Some(PathBuf::from(v)),
                None => return uso("--pdfium necesita una carpeta"),
            },
            Some(s) if s.starts_with("--") => return uso(&format!("opción desconocida: {s}")),
            _ => rutas.push(PathBuf::from(a)),
        }
    }
    if !analizar || rutas.is_empty() {
        return uso("indica --analizar y al menos un PDF o una carpeta");
    }
    let pdfium = match nucleo::cargar_pdfium(pdfium.as_deref()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let mut bien = true;
    for ruta in nucleo::expandir(&rutas, subcarpetas) {
        let nombre = ruta.file_name().unwrap_or_default().to_string_lossy();
        let resultado = std::fs::read(&ruta).map_err(|e| nucleo::Error::Lectura(e.kind())).and_then(|datos| {
            let a = nucleo::analizar(&pdfium, &datos, None)?;
            limites.comprobar(datos.len() as u64, a.paginas.len())?;
            Ok(a)
        });
        match resultado {
            Ok(a) => println!(
                "{nombre}: {} {} ({} con texto, {} escaneadas, {} vacías)",
                a.paginas.len(),
                if a.paginas.len() == 1 { "página" } else { "páginas" },
                a.cuantas(Pagina::Digital),
                a.cuantas(Pagina::Escaneada),
                a.cuantas(Pagina::Vacia)
            ),
            Err(e) => {
                bien = false;
                println!("{nombre}: {e}");
            }
        }
    }
    if bien { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn uso(motivo: &str) -> ExitCode {
    eprintln!("{motivo}\n\n{AYUDA}");
    ExitCode::from(2)
}
