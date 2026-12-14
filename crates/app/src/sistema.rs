//! Lo que se pide a Windows: abrir un archivo, enseñarlo en su carpeta y saber el tamaño del texto. Fuera de Windows,
//! solo lo justo para desarrollar.

use std::path::Path;

/// Abre un archivo o una página web con su programa.
#[cfg(windows)]
pub fn abrir(que: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let que: Vec<u16> = que.as_os_str().encode_wide().chain([0]).collect();
    let nulo = std::ptr::null();
    // SAFETY: la cadena acaba en 0 y vive hasta que vuelve la llamada; lo demás puede ser nulo
    unsafe { ShellExecuteW(std::ptr::null_mut(), nulo, que.as_ptr(), nulo, nulo, SW_SHOWNORMAL) };
}

/// Abre la carpeta de un archivo con él seleccionado.
#[cfg(windows)]
pub fn ensenar(archivo: &Path) {
    use std::os::windows::process::CommandExt;
    // El Explorador quiere todo esto como un solo argumento. Los nombres de Windows no pueden llevar comillas
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", archivo.display())).spawn();
}

/// Configuración › Accesibilidad › Tamaño del texto, en %.
#[cfg(windows)]
pub fn tamano_texto() -> i32 {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let ancha = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (clave, valor) = (ancha("Software\\Microsoft\\Accessibility"), ancha("TextScaleFactor"));
    let (mut dato, mut largo) = (0u32, size_of::<u32>() as u32);
    // SAFETY: las cadenas acaban en 0 y `largo` es lo que cabe en `dato`
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, clave.as_ptr(), valor.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut dato).cast(), &mut largo) };
    if r == 0 { dato.clamp(100, 225) as i32 } else { 100 }
}

/// Los iconos del ejecutable, con el número que les da `build.rs`.
#[derive(Clone, Copy)]
pub enum Icono {
    App = 1,
    Editor = 2,
}

/// Pone el icono en el título de una ventana que se acaba de enseñar y en la barra de tareas, con el tamaño que pide cada
/// pantalla. Windows tarda un momento en crear la ventana: se espera sin parar nada.
#[cfg(windows)]
pub fn poner_icono<V: slint::ComponentHandle + 'static>(v: &V, icono: Icono) {
    use slint::winit_030::WinitWindowAccessor;
    use slint::winit_030::winit::{dpi::PhysicalSize, platform::windows::{IconExtWindows, WindowExtWindows}, window::Icon};
    let v = v.clone_strong();
    let _ = slint::spawn_local(async move {
        if v.window().winit_window().await.is_err() {
            return;
        }
        v.window().with_winit_window(|w| {
            let a = |puntos: f64| {
                let lado = (puntos * w.scale_factor()).round() as u32;
                Icon::from_resource(icono as u16, Some(PhysicalSize::new(lado, lado))).ok()
            };
            w.set_window_icon(a(16.0));
            w.set_taskbar_icon(a(32.0));
        });
    });
}

#[cfg(not(windows))]
pub fn poner_icono<V>(_: &V, _: Icono) {}

/// Windows solo deja ponerse delante al programa que se acaba de abrir: este le cede el turno a la ventana que ya hay.
#[cfg(windows)]
pub fn dejar_ponerse_delante() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    // SAFETY: no recibe memoria nuestra
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

#[cfg(not(windows))]
pub fn dejar_ponerse_delante() {}

#[cfg(not(windows))]
pub fn abrir(que: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(que).spawn();
}

#[cfg(not(windows))]
pub fn ensenar(archivo: &Path) {
    abrir(archivo.parent().unwrap_or(archivo));
}

#[cfg(not(windows))]
pub fn tamano_texto() -> i32 {
    100
}
