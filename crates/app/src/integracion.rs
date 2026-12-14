//! «Hacer PDF editable» en el menú contextual de los PDF y de las carpetas.
//!
//! Va en el registro del usuario (`HKCU\Software\Classes`), sin permisos de administrador, y apunta a este ejecutable.
//! Solo se toca si se activa en Configuración.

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
/// En los PDF, sea cual sea el programa que los abre, y en las carpetas.
#[cfg(windows)]
const DONDE: [&str; 2] = [r"SystemFileAssociations\.pdf\shell\pdf-editable", r"Directory\shell\pdf-editable"];

#[cfg(windows)]
fn poner_menu(clases: &str, exe: &str) -> std::io::Result<()> {
    for d in DONDE {
        let clave = format!(r"{clases}\{d}");
        registro::poner(&clave, "MUIVerb", "Hacer PDF editable")?;
        registro::poner(&clave, "Icon", &format!("\"{exe}\",0"))?;
        // Sin esto, el menú no sale si se eligen más de 15 archivos
        registro::poner(&clave, "MultiSelectModel", "Player")?;
        registro::poner(&format!(r"{clave}\command"), "", &format!("\"{exe}\" --menu \"%1\""))?;
    }
    Ok(())
}

#[cfg(windows)]
fn es_de(clases: &str, exe: &str) -> bool {
    let inicio = format!("\"{exe}\" ").to_lowercase();
    DONDE.iter().any(|d| registro::leer(&format!(r"{clases}\{d}\command"), "").is_some_and(|o| o.to_lowercase().starts_with(&inicio)))
}

#[cfg(windows)]
fn quitar_menu(clases: &str) {
    for d in DONDE {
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
        poner_menu(PRUEBA, r"C:\Mis programas\app.exe").unwrap();
        for d in DONDE {
            let clave = format!(r"{PRUEBA}\{d}");
            assert_eq!(registro::leer(&clave, "MUIVerb").as_deref(), Some("Hacer PDF editable"));
            assert_eq!(registro::leer(&format!(r"{clave}\command"), "").as_deref(), Some(r#""C:\Mis programas\app.exe" --menu "%1""#));
        }
        assert!(es_de(PRUEBA, r"c:\mis programas\APP.exe") && !es_de(PRUEBA, r"C:\otra\app.exe"));
        quitar_menu(PRUEBA);
        assert!(!es_de(PRUEBA, r"C:\Mis programas\app.exe"));
        assert!(DONDE.iter().all(|d| registro::leer(&format!(r"{PRUEBA}\{d}"), "MUIVerb").is_none()));
        registro::quitar(PRUEBA);
    }
}
