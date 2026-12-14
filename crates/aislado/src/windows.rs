//! El aislamiento de Windows: un AppContainer sin ningún permiso, dentro de un trabajo con límites.
//!
//! El proceso no puede usar la red, ni leer o escribir archivos, ni abrir programas. Solo se le deja leer su ejecutable y
//! PDFium, y habla con el programa por dos tuberías.

use crate::mensajes::Canal;
use crate::{ARGUMENTO, Taller};
use std::ffi::{OsStr, c_void};
use std::fs::File;
use std::mem::{size_of, size_of_val, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::*;
use windows_sys::Win32::Security::Isolation::{CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Diagnostics::Debug::*;
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::SystemServices::*;
use windows_sys::Win32::System::Threading::*;

/// De él sale la identidad del proceso. Windows la registra la primera vez, con una carpeta propia en `Packages`: es el
/// único sitio donde el proceso puede escribir.
const NOMBRE: &str = "dmgtools.pdf-editable.aislado";
/// Memoria que puede usar: 2 GB. Un PDF de 200 MB, el máximo por defecto, se tiene varias veces a la vez.
const MEMORIA: usize = 2 << 30;
const LEER_Y_EJECUTAR: u32 = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE;

/// Defensas de Windows que se activan en el proceso (`PROCESS_CREATION_MITIGATION_POLICY_*`).
const DEFENSAS: u64 = 1 << 8 // direcciones al azar, también en las bibliotecas que no lo piden
    | 1 << 12 // se cierra si se estropea la memoria dinámica
    | 1 << 16 | 1 << 20 // direcciones al azar, de 64 bits
    | 1 << 24 // se cierra si usa un identificador que no es suyo
    | 1 << 32 // sin extensiones de otros programas
    | 1 << 36 // no puede crear código nuevo
    | 1 << 48 // sin fuentes que no sean del sistema
    | 1 << 52 | 1 << 56 // sin bibliotecas de la red ni escritas por procesos sin permisos
    | 1 << 60; // las bibliotecas de Windows, siempre las del sistema
// Quitarle también las funciones gráficas de Windows (1 << 28) impide cargar PDFium. Por eso desde dentro se puede copiar lo
// que hay en la pantalla, aunque solo dejarlo en el resultado o en su propia carpeta. Con un escritorio aparte
// (`CreateDesktopW`) no se evita: puede volver al del usuario

fn ancho(t: impl AsRef<OsStr>) -> Vec<u16> {
    t.as_ref().encode_wide().chain([0]).collect()
}

/// El proceso aislado. Al soltarlo, Windows lo cierra.
pub struct Hijo {
    trabajo: OwnedHandle,
    /// El que le pone Windows.
    pub numero: u32,
}

impl Hijo {
    pub fn matar(&self) {
        unsafe { TerminateJobObject(self.trabajo.as_raw_handle(), 1) };
    }
}

/// Identidad del AppContainer.
struct Sid(PSID);

impl Sid {
    fn nuevo() -> Option<Sid> {
        let (nombre, mut sid) = (ancho(NOMBRE), null_mut());
        let n = nombre.as_ptr();
        (unsafe { DeriveAppContainerSidFromAppContainerName(n, &mut sid) } == 0).then_some(Sid(sid))
    }

    /// La registra en Windows. Solo cuando falta: mientras se registra, aunque ya esté, no se puede lanzar ningún proceso.
    fn registrar() {
        let (nombre, mut sid) = (ancho(NOMBRE), null_mut());
        let n = nombre.as_ptr();
        if unsafe { CreateAppContainerProfile(n, n, n, null(), 0, &mut sid) } == 0 {
            drop(Sid(sid));
        }
    }
}

impl Drop for Sid {
    fn drop(&mut self) {
        unsafe { FreeSid(self.0) };
    }
}

pub fn quitar_identidad() {
    unsafe { DeleteAppContainerProfile(ancho(NOMBRE).as_ptr()) };
}

/// Un nombre que Windows conoce mientras dure este proceso: por eso no se cierra.
pub fn avisar(que: &str) {
    unsafe { CreateMutexW(null(), 0, ancho(que).as_ptr()) };
}

pub fn avisado(que: &str) -> bool {
    let h = unsafe { OpenMutexW(SYNCHRONIZE, 0, ancho(que).as_ptr()) };
    // Al soltarlo, se cierra
    !h.is_null() && { drop(unsafe { OwnedHandle::from_raw_handle(h) }); true }
}

/// Quién puede hacer algo con un objeto de Windows, en el idioma en que él lo escribe (SDDL).
struct Permisos(PSECURITY_DESCRIPTOR);

impl Permisos {
    fn nuevos(sddl: &str) -> Option<Permisos> {
        let mut p = null_mut();
        (unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(ancho(sddl).as_ptr(), SDDL_REVISION_1, &mut p, null_mut()) } != 0).then_some(Permisos(p))
    }

    fn atributos(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: self.0, bInheritHandle: 0 }
    }
}

impl Drop for Permisos {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

/// El sistema y el usuario. Los procesos aislados no: todos tienen la misma identidad, y si no se dice, Windows se la
/// añade a cada uno, así que uno podría leer el PDF de otro.
const SOLO_EL_USUARIO: &str = "D:P(A;;GA;;;SY)(A;;GA;;;OW)";

pub fn lanzar(t: &Taller) -> Option<(Hijo, Canal, PathBuf)> {
    let sid = Sid::nuevo()?;
    let (programa, pdfium) = (accesible(&t.programa, &sid)?, accesible(&t.pdfium, &sid)?);
    let solo_el_usuario = Permisos::nuevos(SOLO_EL_USUARIO)?;
    unsafe {
        let trabajo = trabajo()?;
        let (suya, entrada) = tuberia()?;
        let (salida, suyo) = tuberia()?;
        let hereda = [suya.as_raw_handle(), suyo.as_raw_handle()];
        for h in hereda {
            if SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
                return None;
            }
        }
        let permisos = SECURITY_CAPABILITIES { AppContainerSid: sid.0, Capabilities: null_mut(), CapabilityCount: 0, Reserved: 0 };
        // Ni abrir programas ni lo que Windows deja leer a todas las apps
        let (sin_hijos, sin_lo_comun, defensas) = (1u32, 1u32, DEFENSAS);
        let trabajos = [trabajo.as_raw_handle()];
        // Cada atributo, con su valor y lo que ocupa
        let atributos: [(u32, *const c_void, usize); 6] = [
            (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, hereda.as_ptr().cast(), size_of_val(&hereda)),
            (PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, (&raw const permisos).cast(), size_of_val(&permisos)),
            (PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY, (&raw const sin_lo_comun).cast(), size_of_val(&sin_lo_comun)),
            (PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, (&raw const sin_hijos).cast(), size_of_val(&sin_hijos)),
            (PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, (&raw const defensas).cast(), size_of_val(&defensas)),
            (PROC_THREAD_ATTRIBUTE_JOB_LIST, trabajos.as_ptr().cast(), size_of_val(&trabajos)),
        ];
        let mut tamano = 0;
        InitializeProcThreadAttributeList(null_mut(), atributos.len() as u32, 0, &mut tamano);
        let mut memoria = vec![0u64; tamano.div_ceil(8)];
        let lista: LPPROC_THREAD_ATTRIBUTE_LIST = memoria.as_mut_ptr().cast();
        if InitializeProcThreadAttributeList(lista, atributos.len() as u32, 0, &mut tamano) == 0 {
            return None;
        }
        let puestos = atributos.iter().all(|&(a, valor, n)| UpdateProcThreadAttribute(lista, 0, a as usize, valor, n, null_mut(), null()) != 0);

        let mut inicio: STARTUPINFOEXW = zeroed();
        inicio.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        inicio.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        (inicio.StartupInfo.hStdInput, inicio.StartupInfo.hStdOutput) = (hereda[0], hereda[1]);
        inicio.lpAttributeList = lista;
        let suyos = solo_el_usuario.atributos();
        let sistema = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let mut linea = ancho(format!("\"{}\" {ARGUMENTO}", programa.display()));
        // Del entorno, solo lo que Windows necesita para crearlo, por orden alfabético
        let datos = std::env::var_os("LOCALAPPDATA")?;
        let mut entorno: Vec<u16> = ["LOCALAPPDATA=".as_ref(), &*datos, "\0SystemRoot=".as_ref(), &*sistema].into_iter().flat_map(OsStr::encode_wide).collect();
        entorno.extend([0, 0]);
        let mut p: PROCESS_INFORMATION = zeroed();
        // Sin consola: un AppContainer que intenta usarla se queda colgado
        let modo = EXTENDED_STARTUPINFO_PRESENT | DETACHED_PROCESS | CREATE_UNICODE_ENVIRONMENT;
        let mut crear = || CreateProcessW(ancho(&programa).as_ptr(), linea.as_mut_ptr(), &suyos, &suyos, 1, modo, entorno.as_ptr().cast(), ancho(&sistema).as_ptr(), &inicio.StartupInfo, &mut p) != 0;
        // Sin la identidad registrada, dice que no encuentra el archivo. Otro hilo u otro programa puede estar en ello
        let creado = puestos
            && (crear()
                || (0..5).any(|i| {
                    if GetLastError() != ERROR_FILE_NOT_FOUND {
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(20 * i));
                    Sid::registrar();
                    crear()
                }));
        DeleteProcThreadAttributeList(lista);
        if !creado {
            return None;
        }
        CloseHandle(p.hThread);
        CloseHandle(p.hProcess);
        Some((Hijo { trabajo, numero: p.dwProcessId }, Canal { entrada: salida.into(), salida: entrada.into() }, pdfium))
    }
}

/// Un trabajo con todo limitado: la memoria, un solo proceso y nada del escritorio. El proceso muere con él.
unsafe fn trabajo() -> Option<OwnedHandle> {
    unsafe {
        let t = CreateJobObjectW(null(), null());
        if t.is_null() {
            return None;
        }
        let t = OwnedHandle::from_raw_handle(t);
        let mut l: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
        l.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        l.BasicLimitInformation.ActiveProcessLimit = 1;
        l.ProcessMemoryLimit = MEMORIA;
        let escritorio: u32 = JOB_OBJECT_UILIMIT_DESKTOP
            | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
            | JOB_OBJECT_UILIMIT_EXITWINDOWS
            | JOB_OBJECT_UILIMIT_GLOBALATOMS
            | JOB_OBJECT_UILIMIT_HANDLES
            | JOB_OBJECT_UILIMIT_READCLIPBOARD
            | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
            | JOB_OBJECT_UILIMIT_WRITECLIPBOARD;
        let bien = SetInformationJobObject(t.as_raw_handle(), JobObjectExtendedLimitInformation, (&raw const l).cast(), size_of_val(&l) as u32) != 0
            && SetInformationJobObject(t.as_raw_handle(), JobObjectBasicUIRestrictions, (&raw const escritorio).cast(), 4) != 0;
        bien.then_some(t)
    }
}

/// Una tubería: por dónde se lee y por dónde se escribe.
unsafe fn tuberia() -> Option<(OwnedHandle, OwnedHandle)> {
    unsafe {
        let (mut lee, mut escribe) = (null_mut(), null_mut());
        (CreatePipe(&mut lee, &mut escribe, null(), 1 << 20) != 0).then(|| (OwnedHandle::from_raw_handle(lee), OwnedHandle::from_raw_handle(escribe)))
    }
}

/// Un archivo que el proceso aislado puede leer: el mismo, dándole permiso, o una copia si está en un sitio que no lo
/// admite (una carpeta de red, una memoria USB).
fn accesible(archivo: &Path, sid: &Sid) -> Option<PathBuf> {
    if en_este_equipo(archivo) && dar_permiso(archivo, sid) {
        return Some(archivo.to_path_buf());
    }
    let carpeta = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("PDF Editable").join("aislado").join(nucleo::VERSION);
    let copia = carpeta.join(archivo.file_name()?);
    let datos = std::fs::read(archivo).ok()?;
    if std::fs::read(&copia).ok().as_ref() != Some(&datos) {
        std::fs::create_dir_all(&carpeta).ok()?;
        nucleo::escribir_seguro(&copia, &datos).ok()?;
    }
    dar_permiso(&copia, sid).then_some(copia)
}

/// El archivo no está en la red, donde el proceso aislado no llega.
fn en_este_equipo(archivo: &Path) -> bool {
    let mut raiz = [0u16; 1024];
    unsafe { GetVolumePathNameW(ancho(archivo).as_ptr(), raiz.as_mut_ptr(), raiz.len() as u32) != 0 && matches!(GetDriveTypeW(raiz.as_ptr()), DRIVE_FIXED | DRIVE_REMOVABLE) }
}

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

/// Deja que el proceso aislado lea y ejecute un archivo, y comprueba que ha quedado puesto. Nadie más gana permisos.
fn dar_permiso(archivo: &Path, sid: &Sid) -> bool {
    let ruta = ancho(archivo);
    // Lo que se hace con su lista de permisos, que luego se suelta
    let con_lista = |hacer: &dyn Fn(*mut ACL) -> bool| unsafe {
        let (mut lista, mut todo) = (null_mut(), null_mut());
        let leida = GetNamedSecurityInfoW(ruta.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), &mut lista, null_mut(), &mut todo) == ERROR_SUCCESS;
        let bien = leida && !lista.is_null() && hacer(lista);
        LocalFree(todo);
        bien
    };
    let puede = |lista: *mut ACL| unsafe {
        (0..(*lista).AceCount as u32).any(|i| {
            let mut ace: *mut c_void = null_mut();
            if GetAce(lista, i, &mut ace) == 0 {
                return false;
            }
            let a = &*ace.cast::<ACCESS_ALLOWED_ACE>();
            a.Header.AceType as u32 == ACCESS_ALLOWED_ACE_TYPE && a.Mask & LEER_Y_EJECUTAR == LEER_Y_EJECUTAR && EqualSid((&raw const a.SidStart).cast_mut().cast(), sid.0) != 0
        })
    };
    if con_lista(&puede) {
        return true;
    }
    con_lista(&|vieja| unsafe {
        let mut quien: TRUSTEE_W = zeroed();
        (quien.TrusteeForm, quien.TrusteeType, quien.ptstrName) = (TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP, sid.0.cast());
        let permiso = EXPLICIT_ACCESS_W { grfAccessPermissions: LEER_Y_EJECUTAR, grfAccessMode: GRANT_ACCESS, grfInheritance: NO_INHERITANCE, Trustee: quien };
        let mut nueva = null_mut();
        if SetEntriesInAclW(1, &permiso, vieja, &mut nueva) != ERROR_SUCCESS {
            return false;
        }
        let puesta = SetNamedSecurityInfoW(ruta.as_ptr().cast_mut(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), nueva, null_mut()) == ERROR_SUCCESS;
        LocalFree(nueva.cast());
        puesta
    }) && con_lista(&puede)
}

/// Ya dentro del proceso: comprueba que de verdad está aislado y prepara el canal.
pub fn preparar_aislado() -> Option<Canal> {
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
        let mut testigo = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut testigo) == 0 {
            return None;
        }
        let testigo = OwnedHandle::from_raw_handle(testigo);
        let (mut aislado, mut n) = (0u32, 0);
        if GetTokenInformation(testigo.as_raw_handle(), TokenIsAppContainer, (&raw mut aislado).cast(), 4, &mut n) == 0 || aislado == 0 {
            return None;
        }
    }
    let copia = |h: BorrowedHandle| Some(File::from(h.try_clone_to_owned().ok()?));
    Some(Canal { entrada: copia(std::io::stdin().as_handle())?, salida: copia(std::io::stdout().as_handle())? })
}
