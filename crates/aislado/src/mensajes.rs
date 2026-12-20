//! Lo que se dicen los dos procesos. Cada mensaje lleva detrás, aparte, los bytes del archivo o de la imagen.

use nucleo::{Analisis, Aspecto, Cambio, Cambios, Convertido, Error, Limites, Lista, Medidas, Puesto};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::PathBuf;

/// Del programa al proceso aislado.
#[derive(Serialize, Deserialize)]
pub enum Orden {
    Empezar { pdfium: PathBuf },
    /// Las fuentes que puede pedir.
    Fuentes(Lista),
    Analizar { clave: Option<String> },
    Convertir { clave: Option<String>, mantener_clave: bool, limites: Limites, enlaces_editables: bool },
    Abrir { clave: Option<String> },
    Traer(String),
    Variante { clave: String, negrita: bool, cursiva: bool, subrayada: bool },
    AZona { id: u32, cambio: Option<Cambio>, zona: [f64; 4] },
    AAspecto { id: u32, cambio: Option<Cambio>, aspecto: Aspecto },
    Cabe { id: u32, cambio: Option<Cambio> },
    Copiar { id: u32, cambio: Option<Cambio>, pagina: usize },
    Faltan { letra: String, texto: String },
    Dibujar { cambios: Cambios, pagina: usize, escala: f32 },
    Guardar { cambios: Cambios, limpio: bool },
    /// Contesta a [`Respuesta::PideFuente`]: si está o no.
    Fuente(bool),
    /// Contesta a [`Respuesta::PideMedidas`].
    Medidas(Option<Medidas>),
    /// Contesta a [`Respuesta::PideModelos`]: lo que ocupa cada uno. Van detrás, seguidos.
    Modelos(Option<[usize; 3]>),
}

/// Del proceso aislado al programa.
#[derive(Serialize, Deserialize)]
pub enum Respuesta {
    Listo,
    Analisis(Analisis),
    /// Con el PDF detrás, no dentro.
    Convertido(Convertido),
    Abierto { paginas: Vec<(f64, f64)>, campos: Vec<Puesto>, letras: Vec<Letra> },
    /// La tipografía preparada, si se ha podido, y cómo queda la lista.
    Letras(Option<String>, Vec<Letra>),
    Cambio(Option<Cambio>),
    Cabe(bool),
    Copia(Option<(Puesto, Cambio)>),
    Faltan(Vec<char>),
    Imagen { ancho: u32, alto: u32 },
    Guardado,
    Error(Error),
    PideFuente(String),
    PideMedidas(String),
    /// Los archivos con los que se reconoce el texto de los escaneados.
    PideModelos,
}

/// Una tipografía del documento, para enseñarla en el editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Letra {
    pub clave: String,
    pub nombre: String,
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayada: bool,
    /// Imita la negrita o la cursiva de otra, o le pone la raya: no se ofrece en la lista.
    pub derivada: bool,
}

/// Lo más que pueden ocupar los bytes del archivo o de la imagen: un proceso aislado con malas intenciones no llena la
/// memoria.
const MAXIMO: u32 = 1 << 30;
/// Y el propio mensaje. Menos, porque al leerlo ocupa varias veces más. Da para los campos de miles de páginas.
const MAXIMO_MENSAJE: u32 = 64 << 20;

/// Las dos tuberías por las que habla un proceso.
pub struct Canal {
    pub entrada: File,
    pub salida: File,
}

impl Canal {
    pub fn enviar(&mut self, mensaje: &impl Serialize, datos: &[u8]) -> io::Result<()> {
        let m = postcard::to_stdvec(mensaje).map_err(io::Error::other)?;
        for (parte, maximo) in [(&m[..], MAXIMO_MENSAJE), (datos, MAXIMO)] {
            let n = u32::try_from(parte.len()).ok().filter(|n| *n <= maximo).ok_or(io::ErrorKind::FileTooLarge)?;
            self.salida.write_all(&n.to_le_bytes())?;
            self.salida.write_all(parte)?;
        }
        Ok(())
    }

    pub fn recibir<T: DeserializeOwned>(&mut self) -> io::Result<(T, Vec<u8>)> {
        let m = self.parte(MAXIMO_MENSAJE)?;
        Ok((postcard::from_bytes(&m).map_err(io::Error::other)?, self.parte(MAXIMO)?))
    }

    fn parte(&mut self, maximo: u32) -> io::Result<Vec<u8>> {
        let mut n = [0; 4];
        self.entrada.read_exact(&mut n)?;
        let n = u32::from_le_bytes(n);
        if n > maximo {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        // La memoria se pide según llega, no por lo que diga el tamaño
        let mut v = Vec::with_capacity(n.min(1 << 20) as usize);
        (&mut self.entrada).take(n.into()).read_to_end(&mut v)?;
        if v.len() == n as usize { Ok(v) } else { Err(io::ErrorKind::UnexpectedEof.into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nucleo::Limite as L;

    /// Un canal que se lee a sí mismo, en un archivo temporal.
    fn eco(nombre: &str, escribir: impl FnOnce(&mut Canal)) -> Canal {
        let ruta = std::env::temp_dir().join(format!("pdf-editable-{}-{nombre}", std::process::id()));
        let salida = File::create(&ruta).unwrap();
        let mut c = Canal { entrada: File::open(&ruta).unwrap(), salida };
        escribir(&mut c);
        let _ = std::fs::remove_file(ruta);
        c
    }

    #[test]
    fn los_errores_llegan_iguales() {
        use Error::*;
        let todos = [SinPdfium, NoEsPdf, Protegido, ClaveIncorrecta, PdfDanado, Cancelado, Limite(L::Tamano), Limite(L::Paginas), Limite(L::Tiempo), Escaneado, SinTexto, Detenido, SinAislar];
        for e in todos {
            let mut c = eco("errores", |c| c.enviar(&Respuesta::Error(e.clone()), b"detras").unwrap());
            let (r, datos) = c.recibir::<Respuesta>().unwrap();
            assert!(matches!(&r, Respuesta::Error(x) if *x == e), "{e:?}");
            assert_eq!(datos, b"detras");
        }
    }

    #[test]
    fn mensajes_con_malas_intenciones() {
        let leer = |b: &[u8]| eco("malos", |c| c.salida.write_all(b).unwrap()).recibir::<Respuesta>().is_ok();
        // Cortado, más grande de lo permitido, más corto de lo que dice y con una variante que no existe
        assert!(!leer(&[1, 0]));
        assert!(!leer(&[0xFF; 8]));
        assert!(!leer(&[0, 0, 0, 0x20, 1, 2, 3]));
        assert!(!leer(&[1, 0, 0, 0, 200, 0, 0, 0, 0]));
        // Un mensaje enorme, aunque llegue entero: `Listo` y relleno
        let con = |n: u32| [&n.to_le_bytes()[..], &vec![0; n as usize], &[0; 4]].concat();
        assert!(leer(&con(1)) && leer(&con(MAXIMO_MENSAJE)) && !leer(&con(MAXIMO_MENSAJE + 1)));
    }
}
