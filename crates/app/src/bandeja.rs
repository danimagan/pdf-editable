//! El icono junto al reloj, para convertir sin ventana lo que llega del menú contextual, y el aviso al terminar.
//!
//! Mientras está, la app sigue abierta aunque no tenga ventanas. Al terminar se queda hasta que se abre el resumen o se
//! pulsa «Cerrar»: así da tiempo a ver qué ha pasado. Al quitarlo, la app se cierra sola si no queda ninguna ventana.

use crate::Bandeja;
use crate::trabajo::Paso;
use std::cell::RefCell;

thread_local! {
    static PUESTO: RefCell<Option<Bandeja>> = const { RefCell::new(None) };
}

pub fn puesta() -> bool {
    PUESTO.with_borrow(Option::is_some)
}

/// Pone el icono, o lo prepara para otra tanda si ya estaba. Falso si no se puede.
pub fn poner(mostrar: impl Fn() + 'static, cancelar: impl Fn() + 'static, visto: impl Fn() + 'static) -> bool {
    if PUESTO.with_borrow(Option::is_none) {
        let Ok(icono) = Bandeja::new() else { return false };
        if icono.show().is_err() {
            return false;
        }
        icono.on_mostrar(mostrar);
        icono.on_cancelar(cancelar);
        icono.on_cerrar(move || {
            visto();
            // Desde fuera de su propio menú, que se va con él
            let _ = slint::invoke_from_event_loop(quitar);
        });
        PUESTO.set(Some(icono));
    }
    PUESTO.with_borrow(|p| {
        if let Some(icono) = p {
            icono.set_terminado(false);
            icono.set_total(0);
        }
    });
    true
}

pub fn quitar() {
    // Se suelta fuera: al irse el icono puede pedir que se cierre la app
    let puesto = PUESTO.take();
    drop(puesto);
}

/// Cuenta por dónde va y, al terminar, avisa.
pub fn paso(p: Paso) {
    let aviso = PUESTO.with_borrow(|puesto| {
        let icono = puesto.as_ref()?;
        match p {
            Paso::Va { hechos, total } => {
                icono.set_hechos(hechos);
                icono.set_total(total);
                None
            }
            Paso::Fin { titulo, texto, bien } => {
                icono.set_resumen(texto.as_str().into());
                icono.set_terminado(true);
                Some((titulo, texto, bien))
            }
        }
    });
    if let Some((titulo, texto, bien)) = aviso {
        avisar(&titulo, &texto, bien);
    }
}

/// La notificación de Windows: sale del icono, que pone Slint en una ventana oculta de este proceso.
#[cfg(windows)]
fn avisar(titulo: &str, texto: &str, bien: bool) {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::Shell::{NIF_INFO, NIIF_LARGE_ICON, NIIF_USER, NIIF_WARNING, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};

    fn copiar(destino: &mut [u16], texto: &str) {
        let cabe = destino.len() - 1;
        destino.iter_mut().zip(texto.encode_utf16().take(cabe)).for_each(|(d, c)| *d = c);
    }
    let clase: Vec<u16> = "SlintSystemTrayWindow".encode_utf16().chain([0]).collect();
    let mut ventana = null_mut();
    loop {
        // SAFETY: la clase acaba en 0, y `ventana` es nula o la que ha salido en la vuelta anterior
        ventana = unsafe { FindWindowExW(null_mut(), ventana, clase.as_ptr(), null()) };
        if ventana.is_null() {
            return;
        }
        let mut proceso = 0;
        // SAFETY: `proceso` es nuestro y vive durante la llamada
        unsafe { GetWindowThreadProcessId(ventana, &mut proceso) };
        if proceso == std::process::id() {
            break;
        }
    }
    let mut datos = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: ventana, uID: 1, uFlags: NIF_INFO, ..Default::default() };
    datos.dwInfoFlags = if bien { NIIF_USER | NIIF_LARGE_ICON } else { NIIF_WARNING };
    copiar(&mut datos.szInfoTitle, titulo);
    copiar(&mut datos.szInfo, texto);
    // SAFETY: `datos` está completa y mide lo que dice `cbSize`
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &datos) };
}

#[cfg(not(windows))]
fn avisar(titulo: &str, texto: &str, _bien: bool) {
    eprintln!("{titulo}: {texto}");
}
