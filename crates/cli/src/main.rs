//! `pdf-editable`: línea de comandos de «PDF Editable».

use aislado::{Proceso, Taller};
use nucleo::{Catalogo, Limites, Opciones, Pagina, SiExiste};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const AYUDA: &str = "\
pdf-editable — PDF Editable

Uso: pdf-editable [opciones] <archivo.pdf | carpeta>...

Crea nombre-editable.pdf junto a cada PDF, con el texto editable.

Opciones:
  --si-existe <qué>    si el editable ya existe: dejar (por defecto), sustituir o numerar
  --sin-subcarpetas    en las carpetas, no entra en las subcarpetas
  --max-paginas <n>    páginas como mucho (por defecto 30; 0 = sin límite)
  --clave              lee de la entrada estándar la contraseña de los PDF que la pidan
  --quitar-clave       el editable de esos PDF sale sin contraseña (por defecto, con la misma)
  --conservar-enlaces  los enlaces siguen abriéndose y su texto no se edita
  --analizar           no convierte: cuenta las páginas, con texto, escaneadas o vacías, y dice si está firmado
  --pdfium <carpeta>   carpeta donde está la biblioteca PDFium
  --fuentes <carpeta>  otra carpeta donde buscar fuentes
  -h, --help           esta ayuda
  -V, --version        versión
";

fn main() -> ExitCode {
    aislado::si_soy_el_aislado();
    aislado::avisar(aislado::EN_USO);
    let mut rutas = Vec::new();
    let (mut analizar, mut subcarpetas, mut pdfium) = (false, true, None);
    let (mut pedir, mut mantener_clave, mut enlaces_editables, mut si_existe) = (false, true, true, SiExiste::default());
    let mut fuentes = Catalogo::carpetas_del_sistema();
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
            Some("--clave") => pedir = true,
            Some("--conservar-enlaces") => enlaces_editables = false,
            Some("--quitar-clave") => mantener_clave = false,
            Some("--sin-subcarpetas") => subcarpetas = false,
            Some("--si-existe") => match args.next().as_deref().and_then(|v| v.to_str()) {
                Some("dejar") => si_existe = SiExiste::Dejar,
                Some("sustituir") => si_existe = SiExiste::Sustituir,
                Some("numerar") => si_existe = SiExiste::Numerar,
                _ => return uso("--si-existe admite dejar, sustituir o numerar"),
            },
            Some("--max-paginas") => match args.next().and_then(|v| v.to_str()?.parse::<usize>().ok()) {
                Some(n) => limites.paginas = (n > 0).then_some(n),
                None => return uso("--max-paginas necesita un número"),
            },
            Some("--pdfium") => match args.next() {
                Some(v) => pdfium = Some(PathBuf::from(v)),
                None => return uso("--pdfium necesita una carpeta"),
            },
            Some("--fuentes") => match args.next() {
                Some(v) => fuentes.push(PathBuf::from(v)),
                None => return uso("--fuentes necesita una carpeta"),
            },
            Some(s) if s.starts_with("--") => return uso(&format!("opción desconocida: {s}")),
            _ => rutas.push(PathBuf::from(a)),
        }
    }
    if rutas.is_empty() {
        return uso("indica al menos un PDF o una carpeta");
    }
    let mut clave = String::new();
    if pedir {
        eprint!("Contraseña de los PDF protegidos: ");
        if std::io::stdin().read_line(&mut clave).is_err() {
            return uso("no se puede leer la contraseña");
        }
    }
    let clave = pedir.then(|| clave.trim_end_matches(['\r', '\n']));
    let taller = match Taller::nuevo(pdfium.as_deref()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let catalogo = if analizar { Catalogo::default() } else { Catalogo::leer(&fuentes) };
    let mut bien = true;
    for ruta in nucleo::expandir(&rutas, subcarpetas) {
        let nombre = ruta.file_name().unwrap_or_default().to_string_lossy();
        let hecho = if analizar {
            analisis(&taller, &ruta, clave, &limites)
        } else {
            let Some(destino) = si_existe.destino(&ruta) else {
                println!("{nombre}: ya existe el editable, se deja como está");
                continue;
            };
            conversion(&taller, &catalogo, &ruta, &destino, &Opciones { clave, mantener_clave, limites, enlaces_editables })
        };
        println!("{nombre}: {}", hecho.unwrap_or_else(|e| {
            bien = false;
            e.to_string()
        }));
    }
    if bien { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn leer(ruta: &Path) -> Result<Vec<u8>, nucleo::Error> {
    std::fs::read(ruta).map_err(|e| nucleo::Error::Lectura(e.kind()))
}

/// «1 página», «2 páginas»
fn cuenta(n: usize, uno: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { uno } else { varios })
}

fn analisis(taller: &Taller, ruta: &Path, clave: Option<&str>, limites: &Limites) -> Result<String, nucleo::Error> {
    let datos = leer(ruta)?;
    let mut p = Proceso::nuevo(taller)?;
    // La contraseña solo se usa con los que la piden
    let a = match p.analizar(&datos, None) {
        Err(nucleo::Error::Protegido) if clave.is_some() => p.analizar(&datos, clave)?,
        otro => otro?,
    };
    limites.comprobar(datos.len() as u64, a.paginas.len())?;
    Ok(format!(
        "{} ({} con texto, {} escaneadas, {} vacías){}",
        cuenta(a.paginas.len(), "página", "páginas"),
        a.cuantas(Pagina::Digital),
        a.cuantas(Pagina::Escaneada),
        a.cuantas(Pagina::Vacia),
        if a.firmas > 0 { ", firmado digitalmente" } else { "" }
    ))
}

fn conversion(
    taller: &Taller,
    catalogo: &Catalogo,
    ruta: &Path,
    destino: &Path,
    op: &Opciones,
) -> Result<String, nucleo::Error> {
    let datos = leer(ruta)?;
    let mut p = Proceso::nuevo(taller)?;
    let c = match p.convertir(catalogo, &datos, &Opciones { clave: None, ..*op }) {
        Err(nucleo::Error::Protegido) if op.clave.is_some() => p.convertir(catalogo, &datos, op)?,
        otro => otro?,
    };
    nucleo::escribir_seguro(destino, &c.pdf)?;
    let mut t = format!("convertido, {}, {}", cuenta(c.paginas, "página", "páginas"), cuenta(c.campos, "campo", "campos"));
    // Las leídas no se comparan con el original: salen derechas
    if c.reconocidas < c.paginas {
        t += &format!(", fidelidad {:.1} %", c.fidelidad * 100.0);
    }
    if c.reconocidas > 0 {
        t += &format!(", {} con texto leído: revísalo", cuenta(c.reconocidas, "página escaneada", "páginas escaneadas"));
    }
    if c.escaneadas > 0 {
        t += &format!(", {} sin convertir", cuenta(c.escaneadas, "página escaneada", "páginas escaneadas"));
    }
    if c.letras_fijas > 0 {
        t += &format!(", {} de {} letras sin poder editarse", c.letras_fijas, c.letras);
    }
    if c.quitado.firmas > 0 {
        t += ", sin la firma digital";
    }
    if c.quitado.activo {
        t += ", sin JavaScript ni acciones automáticas";
    }
    if c.quitado.adjuntos {
        t += ", sin adjuntos";
    }
    Ok(t)
}

fn uso(motivo: &str) -> ExitCode {
    eprintln!("{motivo}\n\n{AYUDA}");
    ExitCode::from(2)
}
