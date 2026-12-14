//! Configuración, en `%APPDATA%\PDF Editable\config.toml`.
//!
//! Solo lleva `clave = número` y `clave = true/false`, así que se lee y se escribe a mano. Lo que falte o tenga un valor
//! raro se queda como de fábrica.

use crate::Ajustes;
use nucleo::{Limites, SiExiste};
use std::path::PathBuf;

const CABECERA: &str = "# Configuración de «PDF Editable». Se guarda sola al cambiar algo en la app.\n";

/// Donde se guarda la configuración.
pub(crate) fn carpeta() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("PDF Editable"));
    // Solo para desarrollar
    #[cfg(not(windows))]
    return std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|c| c.join("pdf-editable"));
}

fn archivo() -> Option<PathBuf> {
    carpeta().map(|c| c.join("config.toml"))
}

pub fn de_fabrica() -> Ajustes {
    Ajustes {
        max_paginas: Limites::default().paginas.unwrap_or(0) as i32,
        enlaces_editables: true,
        mantener_clave: true,
        si_existe: 0,
        subcarpetas: true,
        abrir_carpeta: false,
        limpiar_al_guardar: false,
        tema: 0,
        tamano_texto: 0,
        menu_contextual: false,
        segundo_plano: false,
        actualizaciones: true,
    }
}

pub fn cargar() -> Ajustes {
    leer(&archivo().and_then(|r| std::fs::read_to_string(r).ok()).unwrap_or_default())
}

pub fn guardar(a: &Ajustes) -> Result<(), nucleo::Error> {
    let Some(ruta) = archivo() else { return Ok(()) };
    if let Some(d) = ruta.parent() {
        std::fs::create_dir_all(d).map_err(|e| nucleo::Error::Escritura(e.kind()))?;
    }
    nucleo::escribir_seguro(&ruta, escribir(a).as_bytes())
}

fn leer(texto: &str) -> Ajustes {
    let mut a = de_fabrica();
    for (clave, valor) in texto.lines().filter_map(|l| l.split_once('=')) {
        let valor = valor.trim();
        let si_no = |v: &mut bool| *v = valor.parse().unwrap_or(*v);
        let numero = |v: &mut i32, vale: fn(i32) -> bool| *v = valor.parse().ok().filter(|n| vale(*n)).unwrap_or(*v);
        match clave.trim() {
            "max_paginas" => numero(&mut a.max_paginas, |n| (0..=9999).contains(&n)),
            "enlaces_editables" => si_no(&mut a.enlaces_editables),
            "mantener_clave" => si_no(&mut a.mantener_clave),
            "si_existe" => numero(&mut a.si_existe, |n| (0..3).contains(&n)),
            "subcarpetas" => si_no(&mut a.subcarpetas),
            "abrir_carpeta" => si_no(&mut a.abrir_carpeta),
            "limpiar_al_guardar" => si_no(&mut a.limpiar_al_guardar),
            "tema" => numero(&mut a.tema, |n| (0..3).contains(&n)),
            "tamano_texto" => numero(&mut a.tamano_texto, |n| n == 0 || (80..=225).contains(&n)),
            "menu_contextual" => si_no(&mut a.menu_contextual),
            "segundo_plano" => si_no(&mut a.segundo_plano),
            "actualizaciones" => si_no(&mut a.actualizaciones),
            _ => {}
        }
    }
    a
}

fn escribir(a: &Ajustes) -> String {
    let &Ajustes { max_paginas, enlaces_editables, mantener_clave, si_existe, subcarpetas, abrir_carpeta, limpiar_al_guardar, tema, tamano_texto, menu_contextual, segundo_plano, actualizaciones } = a;
    format!(
        "{CABECERA}max_paginas = {max_paginas}\nenlaces_editables = {enlaces_editables}\nmantener_clave = {mantener_clave}\n\
         si_existe = {si_existe}\nsubcarpetas = {subcarpetas}\nabrir_carpeta = {abrir_carpeta}\n\
         limpiar_al_guardar = {limpiar_al_guardar}\ntema = {tema}\ntamano_texto = {tamano_texto}\n\
         menu_contextual = {menu_contextual}\nsegundo_plano = {segundo_plano}\nactualizaciones = {actualizaciones}\n"
    )
}

/// Cuántas páginas como mucho, o `None` sin límite.
pub fn max_paginas(a: &Ajustes) -> Option<usize> {
    usize::try_from(a.max_paginas).ok().filter(|n| *n > 0)
}

pub fn si_existe(a: &Ajustes) -> SiExiste {
    match a.si_existe {
        1 => SiExiste::Sustituir,
        2 => SiExiste::Numerar,
        _ => SiExiste::Dejar,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let a = Ajustes {
            max_paginas: 0,
            enlaces_editables: false,
            mantener_clave: false,
            si_existe: 2,
            subcarpetas: false,
            abrir_carpeta: true,
            limpiar_al_guardar: true,
            tema: 2,
            tamano_texto: 135,
            menu_contextual: true,
            segundo_plano: true,
            actualizaciones: false,
        };
        assert_eq!(leer(&escribir(&a)), a);
        assert_eq!(leer(&escribir(&de_fabrica())), de_fabrica());
        assert_eq!(max_paginas(&a), None);
        assert_eq!(max_paginas(&de_fabrica()), Some(30));
    }

    #[test]
    fn los_valores_raros_no_valen() {
        let raro = "max_paginas = -1\nsi_existe = 7\nsubcarpetas = quizá\ntema = x\ntamano_texto = 500\nnueva = 3\nsin igual\n";
        assert_eq!(leer(raro), de_fabrica());
    }
}
