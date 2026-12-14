//! Fuera de Windows no hay aislamiento: es otro proceso, pero con todos los permisos. Solo sirve para desarrollar; la
//! app no se publica para otros sistemas.

use crate::mensajes::Canal;
use crate::{ARGUMENTO, Taller};
use std::fs::File;
use std::os::fd::{AsFd, OwnedFd};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

pub struct Hijo(Mutex<Child>);

impl Hijo {
    pub fn matar(&self) {
        if let Ok(mut h) = self.0.lock() {
            let _ = h.kill();
            let _ = h.wait();
        }
    }
}

pub fn lanzar(t: &Taller) -> Option<(Hijo, Canal, PathBuf)> {
    let mut h = Command::new(&t.programa).arg(ARGUMENTO).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    let canal = Canal { entrada: File::from(OwnedFd::from(h.stdout.take()?)), salida: File::from(OwnedFd::from(h.stdin.take()?)) };
    Some((Hijo(Mutex::new(h)), canal, t.pdfium.clone()))
}

pub fn quitar_identidad() {}

pub fn avisar(_que: &str) {}

pub fn avisado(_que: &str) -> bool {
    false
}

pub fn preparar_aislado() -> Option<Canal> {
    let copia = |f: std::os::fd::BorrowedFd| Some(File::from(f.try_clone_to_owned().ok()?));
    Some(Canal { entrada: copia(std::io::stdin().as_fd())?, salida: copia(std::io::stdout().as_fd())? })
}
