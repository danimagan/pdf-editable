//! «Hacer PDF editable» en el menú contextual: directo en los PDF y, en las carpetas, el fondo de una carpeta abierta y las
//! unidades, con «Solo esta carpeta» y «Con subcarpetas».
//!
//! Va en el registro del usuario (`HKCU\Software\Classes`), sin permisos de administrador, y apunta a este ejecutable.
//! Solo se toca si está activado en Configuración. Entonces se vuelve a escribir cada vez que se abre la app, por si el
//! ejecutable ha cambiado de sitio.

#[cfg(windows)]
use crate::instancia::{CON, SIN};

/// Pone o quita el menú.
#[cfg(windows)]
pub fn menu_contextual(puesto: bool) -> std::io::Result<()> {
    use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    if puesto {
        // Sin el «\\?\» que a veces trae: el Explorador no lo entiende
        let exe = std::env::current_exe()?.display().to_string();
        poner_menu(CLASES, exe.trim_start_matches(r"\\?\"))?;
    } else {
        quitar_menu(CLASES);
    }
    // SAFETY: este aviso, para que el Explorador lo vuelva a leer, no lleva datos
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
    Ok(())
}

/// Lo quita si abre este ejecutable: puede ser el de otra copia de la app, la portable.
#[cfg(windows)]
pub fn quitar_el_mio() {
    if let Ok(exe) = std::env::current_exe()
        && es_de(CLASES, exe.display().to_string().trim_start_matches(r"\\?\"))
    {
        let _ = menu_contextual(false);
    }
}

#[cfg(not(windows))]
pub fn quitar_el_mio() {}

#[cfg(not(windows))]
pub fn menu_contextual(_puesto: bool) -> std::io::Result<()> {
    Ok(())
}

#[cfg(windows)]
const CLASES: &str = r"Software\Classes";
/// En los PDF, sea cual sea el programa que los abre.
#[cfg(windows)]
const PDF: &str = r"SystemFileAssociations\.pdf\shell\pdf-editable";
/// En las carpetas, el fondo de la que está abierta y las unidades, con lo que Windows cambia por la ruta. La de una unidad
/// acaba en «\», y pegada a las comillas las anularía: el punto lo evita y no cambia la carpeta.
#[cfg(windows)]
const CARPETAS: [(&str, &str); 3] = [(r"Directory\shell\pdf-editable", "%1"), (r"Directory\Background\shell\pdf-editable", r"%V\."), (r"Drive\shell\pdf-editable", r"%1\.")];

#[cfg(windows)]
fn poner_menu(clases: &str, exe: &str) -> std::io::Result<()> {
    let entrada = |clave: &str| {
        registro::poner(clave, "MUIVerb", "Hacer PDF editable")?;
        registro::poner(clave, "Icon", &format!("\"{exe}\",0"))?;
        // Sin esto, el menú no sale si se eligen más de 15 archivos
        registro::poner(clave, "MultiSelectModel", "Player")
    };
    let pdf = format!(r"{clases}\{PDF}");
    entrada(&pdf)?;
    registro::poner(&format!(r"{pdf}\command"), "", &format!("\"{exe}\" \"%1\""))?;
    for (d, ruta) in CARPETAS {
        let clave = format!(r"{clases}\{d}");
        // La orden de la 2.0.2 y las anteriores, que no tenían submenú
        registro::quitar(&format!(r"{clave}\command"));
        entrada(&clave)?;
        registro::poner(&clave, "SubCommands", "")?;
        for (sub, texto, opcion) in [("1-solo", "Solo esta carpeta", SIN), ("2-con", "Con subcarpetas", CON)] {
            registro::poner(&format!(r"{clave}\shell\{sub}"), "MUIVerb", texto)?;
            registro::poner(&format!(r"{clave}\shell\{sub}\command"), "", &format!("\"{exe}\" {opcion} \"{ruta}\""))?;
        }
    }
    Ok(())
}

/// Lo dice la orden de los PDF, que está en todas las versiones.
#[cfg(windows)]
fn es_de(clases: &str, exe: &str) -> bool {
    let inicio = format!("\"{exe}\" ").to_lowercase();
    registro::leer(&format!(r"{clases}\{PDF}\command"), "").is_some_and(|o| o.to_lowercase().starts_with(&inicio))
}

#[cfg(windows)]
fn quitar_menu(clases: &str) {
    for d in std::iter::once(PDF).chain(CARPETAS.map(|(d, _)| d)) {
        registro::quitar(&format!(r"{clases}\{d}"));
    }
}

#[cfg(windows)]
mod registro {
    use std::ptr::null;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteTreeW, RegSetKeyValueW};

    fn ancha(t: &str) -> Vec<u16> {
        t.encode_utf16().chain([0]).collect()
    }

    /// Escribe un texto y crea la clave si falta. Sin nombre, es el valor predeterminado.
    pub fn poner(clave: &str, nombre: &str, valor: &str) -> std::io::Result<()> {
        let (clave, cual, valor) = (ancha(clave), ancha(nombre), ancha(valor));
        // SAFETY: las cadenas acaban en 0, y el tamaño del valor, en bytes, cuenta el suyo
        let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), if nombre.is_empty() { null() } else { cual.as_ptr() }, REG_SZ, valor.as_ptr().cast(), size_of_val(&*valor) as u32) };
        if r == 0 { Ok(()) } else { Err(std::io::Error::from_raw_os_error(r as i32)) }
    }

    /// Borra una clave con todo lo que tiene dentro, si está.
    pub fn quitar(clave: &str) {
        // SAFETY: la cadena acaba en 0
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, ancha(clave).as_ptr()) };
    }

    pub fn leer(clave: &str, nombre: &str) -> Option<String> {
        use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
        let mut texto = [0u16; 2048];
        let mut largo = size_of_val(&texto) as u32;
        // SAFETY: las cadenas acaban en 0 y `largo` es lo que cabe en `texto`
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, ancha(clave).as_ptr(), ancha(nombre).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), texto.as_mut_ptr().cast(), &mut largo) };
        (r == 0).then(|| String::from_utf16_lossy(&texto[..largo as usize / 2 - 1]))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// En otra rama del registro, para no tocar el menú de verdad.
    #[test]
    fn se_pone_y_se_quita() {
        const PRUEBA: &str = r"Software\PDF Editable (pruebas)";
        let lee = |clave: &str, nombre: &str| registro::leer(&format!(r"{PRUEBA}\{clave}"), nombre);
        // Lo que dejaba la 2.0.2 en las carpetas
        registro::poner(&format!(r"{PRUEBA}\{}\command", CARPETAS[0].0), "", r#""C:\Mis programas\app.exe" --menu "%1""#).unwrap();
        poner_menu(PRUEBA, r"C:\Mis programas\app.exe").unwrap();
        assert_eq!(lee(PDF, "MUIVerb").as_deref(), Some("Hacer PDF editable"));
        assert_eq!(lee(&format!(r"{PDF}\command"), "").as_deref(), Some(r#""C:\Mis programas\app.exe" "%1""#));
        for (d, ruta) in CARPETAS {
            assert_eq!((lee(d, "MUIVerb").as_deref(), lee(d, "SubCommands").as_deref()), (Some("Hacer PDF editable"), Some("")));
            assert_eq!(lee(&format!(r"{d}\command"), ""), None);
            assert_eq!(lee(&format!(r"{d}\shell\1-solo\command"), ""), Some(format!(r#""C:\Mis programas\app.exe" --sin-subcarpetas "{ruta}""#)));
            assert_eq!(lee(&format!(r"{d}\shell\2-con\command"), ""), Some(format!(r#""C:\Mis programas\app.exe" --subcarpetas "{ruta}""#)));
        }
        assert!(es_de(PRUEBA, r"c:\mis programas\APP.exe") && !es_de(PRUEBA, r"C:\otra\app.exe"));
        quitar_menu(PRUEBA);
        assert!(!es_de(PRUEBA, r"C:\Mis programas\app.exe"));
        assert!(std::iter::once(PDF).chain(CARPETAS.map(|(d, _)| d)).all(|d| lee(d, "MUIVerb").is_none()));
        registro::quitar(PRUEBA);
    }
}
