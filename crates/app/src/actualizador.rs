//! El actualizador por dentro, sin ventana: busca la última versión en GitHub, la descarga y comprueba que es auténtica.
//!
//! - **Buscar:** una petición a la API de GitHub, sin nada del usuario.
//! - **Descargar:** primero `SHA256SUMS.txt` y la firma `<archivo>.minisig`; después el instalador.
//! - **Comprobar:** tienen que coincidir la suma SHA-256 y la firma minisign, y la firma tiene que nombrar ese archivo,
//!   que lleva la versión en el nombre: así tampoco sirve el instalador auténtico de otra. Si algo falla, se borra.

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Dónde se publican las versiones: se pregunta en el primero. El segundo es donde estaba antes el repositorio, y se sigue
/// aceptando. Las apps hasta la 2.0.1 preguntan ahí, y GitHub las manda a la dirección nueva.
const REPOSITORIOS: [&str; 2] = ["dmgtools/pdf-editable", "danimagan/pdf-editable"];

/// Clave pública minisign de las versiones. La secreta nunca está en el repositorio. Si se cambia, las apps ya
/// instaladas no aceptarán las versiones nuevas.
const CLAVE_PUBLICA: &str = "RWS0eN9lJ5zYmVt99eLfXi7mhGiDrt/zmlmi6oHVMvvUAg/K5J/GO++F";

// Una respuesta manipulada no puede llenar la memoria ni el disco
const MAX_JSON: u64 = 4 << 20;
const MAX_SUMAS: u64 = 64 << 10;
// Las de las claves nuevas de minisign, SLH-DSA, pasan de 10 KB
const MAX_FIRMA: u64 = 64 << 10;
const MAX_ARCHIVO: u64 = 512 << 20;

/// `mayor.menor.parche`, con o sin la «v» de las etiquetas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    pub fn leer(texto: &str) -> Option<Version> {
        let t = texto.trim();
        let mut partes = t.strip_prefix('v').unwrap_or(t).split('.');
        let mut numero = || partes.next().filter(|p| (1..=9).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))?.parse().ok();
        let v = Version(numero()?, numero()?, numero()?);
        partes.next().is_none().then_some(v)
    }

    /// La de esta app.
    pub fn actual() -> Version {
        Version::leer(nucleo::VERSION).unwrap_or(Version(0, 0, 0))
    }

    /// Cómo se llama su instalador.
    pub fn instalador(self) -> String {
        format!("pdf-editable-{self}-windows-x64-instalador.exe")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// De dónde salen las versiones y con qué clave se comprueban.
#[derive(Debug, Clone)]
pub struct Origen {
    api: String,
    /// `https://github.com/<repositorio>/`: solo se descarga, y solo se abre, lo que empieza así.
    paginas: Vec<String>,
    clave: String,
    solo_https: bool,
}

impl Origen {
    pub fn github() -> Origen {
        Origen {
            api: format!("https://api.github.com/repos/{}/releases/latest", REPOSITORIOS[0]),
            paginas: REPOSITORIOS.map(|r| format!("https://github.com/{r}/")).into(),
            clave: CLAVE_PUBLICA.into(),
            solo_https: true,
        }
    }

    /// Un servidor de este equipo que imita a GitHub, para las pruebas.
    #[doc(hidden)]
    pub fn de_pruebas(base: &str, clave: &str) -> Origen {
        Origen { api: format!("{base}/latest"), paginas: vec![format!("{base}/repo/")], clave: clave.into(), solo_https: false }
    }

    /// La lista de versiones, para abrirla en el navegador.
    pub fn versiones(&self) -> String {
        format!("{}releases", self.paginas[0])
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Recurso {
    nombre: String,
    url: String,
    tamano: u64,
}

/// La última versión publicada.
#[derive(Debug, Clone, PartialEq)]
pub struct Publicacion {
    pub version: Version,
    /// Su página, con las novedades.
    pub pagina: String,
    /// El instalador, su firma y las sumas. Si falta alguno, solo se puede descargar a mano.
    archivos: Option<[Recurso; 3]>,
}

impl Publicacion {
    pub fn completa(&self) -> bool {
        self.archivos.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fallo {
    /// Sin conexión, o una respuesta rara.
    Red,
    /// La suma o la firma no coinciden: no es auténtico.
    Firma,
    Escribir,
    Instalar,
    Cancelado,
}

fn leer_publicacion(json: &str, origen: &Origen) -> Option<Publicacion> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let etiqueta = v["tag_name"].as_str()?;
    let version = Version::leer(etiqueta)?;
    let pagina = v["html_url"].as_str().filter(|p| origen.paginas.iter().any(|o| *p == format!("{o}releases/tag/v{version}"))).map_or_else(|| origen.versiones(), String::from);
    // Cada archivo tiene que estar justo en su sitio: este repositorio, esta versión y este nombre
    let buscar = |nombre: String| {
        let r = v["assets"].as_array()?.iter().find(|r| r["name"] == nombre.as_str())?;
        let url = r["browser_download_url"].as_str()?;
        let vale = origen.paginas.iter().any(|o| url == format!("{o}releases/download/{etiqueta}/{nombre}"));
        vale.then(|| Recurso { nombre, url: url.into(), tamano: r["size"].as_u64().unwrap_or(0) })
    };
    let archivos = (|| Some([buscar(version.instalador())?, buscar(format!("{}.minisig", version.instalador()))?, buscar("SHA256SUMS.txt".into())?]))();
    Some(Publicacion { version, pagina, archivos })
}

// rustls da ring por obsoleto porque no tiene intercambio de claves postcuántico. Aquí basta: lo que se instala no se fía
// de la conexión, sino de la firma
#[allow(deprecated)]
fn agente(origen: &Origen) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(origen.solo_https)
        .user_agent(format!("pdf-editable/{}", nucleo::VERSION))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .max_redirects(5)
        .build()
        .into()
}

fn leer_texto(agente: &ureq::Agent, url: &str, maximo: u64) -> Result<String, Fallo> {
    let mut r = agente.get(url).call().map_err(|_| Fallo::Red)?;
    r.body_mut().with_config().limit(maximo).read_to_string().map_err(|_| Fallo::Red)
}

/// La última versión, o `None` si aún no hay ninguna publicada.
pub fn buscar(origen: &Origen) -> Result<Option<Publicacion>, Fallo> {
    let mut r = match agente(origen).get(&origen.api).header("Accept", "application/vnd.github+json").call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(_) => return Err(Fallo::Red),
    };
    let json = r.body_mut().with_config().limit(MAX_JSON).read_to_string().map_err(|_| Fallo::Red)?;
    leer_publicacion(&json, origen).map(Some).ok_or(Fallo::Red)
}

/// La suma de un archivo en `SHA256SUMS.txt`: líneas «<suma>  <archivo>», o «<suma> *<archivo>».
fn suma_de(sumas: &str, nombre: &str) -> Option<String> {
    sumas.lines().find_map(|l| {
        let (suma, archivo) = l.trim().split_once(char::is_whitespace)?;
        let archivo = archivo.trim_start();
        (archivo.strip_prefix('*').unwrap_or(archivo) == nombre && suma.len() == 64).then(|| suma.to_ascii_lowercase())
    })
}

/// Descarga el instalador en `carpeta`, que vacía antes. Solo queda allí si es auténtico. `avance` recibe de 0 a 1.
pub fn descargar(origen: &Origen, p: &Publicacion, carpeta: &Path, cancelado: &AtomicBool, avance: &mut dyn FnMut(f32)) -> Result<PathBuf, Fallo> {
    let Some([archivo, firma, sumas]) = &p.archivos else { return Err(Fallo::Red) };
    let agente = agente(origen);
    let esperada = suma_de(&leer_texto(&agente, &sumas.url, MAX_SUMAS)?, &archivo.nombre).ok_or(Fallo::Firma)?;
    let firma = Signature::decode(&leer_texto(&agente, &firma.url, MAX_FIRMA)?).map_err(|_| Fallo::Firma)?;
    let clave = PublicKey::from_base64(&origen.clave).map_err(|_| Fallo::Firma)?;
    // El comentario va firmado: «timestamp:…	file:<nombre>	hashed»
    if !firma.trusted_comment().split('\t').any(|c| c.strip_prefix("file:") == Some(&archivo.nombre)) {
        return Err(Fallo::Firma);
    }
    let mut verificador = clave.verify_stream(&firma).map_err(|_| Fallo::Firma)?;

    vaciar(carpeta);
    std::fs::create_dir_all(carpeta).map_err(|_| Fallo::Escribir)?;
    let (parcial, destino) = (carpeta.join("descarga.part"), carpeta.join(&archivo.nombre));
    let hecho = (|| {
        let mut r = agente.get(&archivo.url).call().map_err(|_| Fallo::Red)?;
        let total = r.body().content_length().unwrap_or(archivo.tamano).max(1);
        let mut lector = r.body_mut().with_config().limit(MAX_ARCHIVO).reader();
        let mut f = std::fs::File::create(&parcial).map_err(|_| Fallo::Escribir)?;
        let (mut sha, mut trozo, mut leido) = (Sha256::new(), vec![0; 64 << 10], 0u64);
        loop {
            if cancelado.load(Ordering::SeqCst) {
                return Err(Fallo::Cancelado);
            }
            let n = lector.read(&mut trozo).map_err(|_| Fallo::Red)?;
            if n == 0 {
                break;
            }
            sha.update(&trozo[..n]);
            verificador.update(&trozo[..n]);
            f.write_all(&trozo[..n]).map_err(|_| Fallo::Escribir)?;
            leido += n as u64;
            avance((leido as f32 / total as f32).min(1.0));
        }
        f.sync_all().map_err(|_| Fallo::Escribir)?;
        drop(f);
        let suma: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if suma != esperada || verificador.finalize().is_err() {
            return Err(Fallo::Firma);
        }
        std::fs::rename(&parcial, &destino).map_err(|_| Fallo::Escribir)
    })();
    if hecho.is_err() {
        vaciar(carpeta);
    }
    hecho.map(|()| destino)
}

/// Borra las descargas anteriores.
pub fn vaciar(carpeta: &Path) {
    for e in std::fs::read_dir(carpeta).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())) {
        let _ = std::fs::remove_file(e.path());
    }
}

/// Lo que se recuerda de una vez a otra, en `actualizaciones.txt`, junto a la configuración.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Recuerdo {
    /// Segundos desde 1970.
    pub ultima_busqueda: u64,
    /// La última versión que se abrió.
    pub version: Option<Version>,
}

impl Recuerdo {
    fn archivo() -> Option<PathBuf> {
        crate::ajustes::carpeta().map(|c| c.join("actualizaciones.txt"))
    }

    pub fn leer() -> Recuerdo {
        Recuerdo::de_texto(&Recuerdo::archivo().and_then(|r| std::fs::read_to_string(r).ok()).unwrap_or_default())
    }

    fn de_texto(texto: &str) -> Recuerdo {
        let valor = |clave: &str| texto.lines().filter_map(|l| l.split_once('=')).find(|(c, _)| c.trim() == clave).map(|(_, v)| v.trim());
        Recuerdo { ultima_busqueda: valor("ultima_busqueda").and_then(|v| v.parse().ok()).unwrap_or(0), version: valor("version").and_then(Version::leer) }
    }

    fn texto(&self) -> String {
        format!("ultima_busqueda = {}\nversion = {}\n", self.ultima_busqueda, self.version.map_or(String::new(), |v| v.to_string()))
    }

    pub fn guardar(&self) {
        if let Some(ruta) = Recuerdo::archivo() {
            let _ = ruta.parent().map(std::fs::create_dir_all);
            let _ = nucleo::escribir_seguro(&ruta, self.texto().as_bytes());
        }
    }

    /// Han pasado 24 horas, nunca se ha buscado o el reloj ha ido hacia atrás.
    pub fn toca_buscar(&self, ahora: u64) -> bool {
        self.ultima_busqueda == 0 || ahora.checked_sub(self.ultima_busqueda).is_none_or(|s| s >= 24 * 3600)
    }
}

pub fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_clave_publica_vale() {
        assert!(minisign_verify::PublicKey::from_base64(CLAVE_PUBLICA).is_ok());
    }

    #[test]
    fn versiones() {
        assert_eq!(Version::leer("v0.9.1"), Some(Version(0, 9, 1)));
        assert_eq!(Version::leer(" 1.10.0 "), Some(Version(1, 10, 0)));
        assert!(Version(1, 10, 0) > Version(1, 9, 9));
        for mala in ["", "v", "1.0", "1.0.0.0", "1.0.0-beta", "1..0", "١.٠.٠", "+1.0.0", "9999999999.0.0"] {
            assert_eq!(Version::leer(mala), None, "{mala}");
        }
    }

    fn json(repositorio: &str, descargas: &str) -> String {
        let nombre = Version(1, 2, 0).instalador();
        let archivo = |n: &str| format!(r#"{{"name": "{n}", "size": 9, "browser_download_url": "{descargas}/{n}"}}"#);
        let lista = [archivo(&nombre), archivo(&format!("{nombre}.minisig")), archivo("SHA256SUMS.txt")].join(",");
        format!(r#"{{"tag_name": "v1.2.0", "html_url": "https://github.com/{repositorio}/releases/tag/v1.2.0", "assets": [{lista}]}}"#)
    }

    #[test]
    fn solo_vale_lo_de_su_repositorio() {
        let o = Origen::github();
        for r in REPOSITORIOS {
            let p = leer_publicacion(&json(r, &format!("https://github.com/{r}/releases/download/v1.2.0")), &o).unwrap();
            assert!(p.completa() && p.pagina.contains(r) && p.version == Version(1, 2, 0));
        }
        // De otro sitio, de otra versión o con rodeos
        for d in ["https://example.com/releases/download/v1.2.0", "https://github.com/danimagan/pdf-editable/releases/download/v1.1.0", "https://github.com/danimagan/pdf-editable/releases/download/v1.2.0/..", "http://github.com/danimagan/pdf-editable/releases/download/v1.2.0"] {
            let p = leer_publicacion(&json("otro/pdf-editable", d), &o).unwrap();
            assert!(!p.completa() && p.pagina == o.versiones(), "{d}");
        }
        // La página se abre en el navegador: tampoco vale con rodeos
        let bueno = json(REPOSITORIOS[0], "");
        for r in ["v1.2.0/../../../../../otro/malo", "v1.2.0%2e%2e", "v1.1.0", "v1.2.0\\\" --otra", "v1.2.0?a"] {
            let p = leer_publicacion(&bueno.replace("tag/v1.2.0", &format!("tag/{r}")), &o).unwrap();
            assert_eq!(p.pagina, o.versiones(), "{r}");
        }
        for malo in ["no es json", "{}", r#"{"tag_name": "nightly"}"#] {
            assert_eq!(leer_publicacion(malo, &o), None);
        }
    }

    #[test]
    fn sumas_y_recuerdo() {
        let s = "a".repeat(64);
        let texto = format!("{s}  uno.exe\n{} *dos.exe\nxyz  tres.exe\n", "B".repeat(64));
        assert_eq!(suma_de(&texto, "uno.exe"), Some(s));
        assert_eq!(suma_de(&texto, "dos.exe"), Some("b".repeat(64)));
        assert_eq!((suma_de(&texto, "tres.exe"), suma_de(&texto, "uno")), (None, None));

        let r = Recuerdo { ultima_busqueda: 100_000, version: Some(Version(1, 0, 0)) };
        assert_eq!(Recuerdo::de_texto(&r.texto()), r);
        assert_eq!(Recuerdo::de_texto("basura"), Recuerdo::default());
        assert!(!r.toca_buscar(100_000 + 3600) && r.toca_buscar(100_000 + 24 * 3600) && r.toca_buscar(5) && Recuerdo::default().toca_buscar(5));
    }
}
