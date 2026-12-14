//! El editor de campos, con el PDF abierto en un proceso aislado. Se usa igual que [`nucleo::Editor`].

use crate::mensajes::{Letra, Orden, Respuesta};
use crate::proceso::ESPERA;
use crate::{Proceso, Taller};
use nucleo::{Aspecto, Cambio, Cambios, Catalogo, Error, Puesto};
use std::cell::RefCell;

pub struct Editor {
    proceso: RefCell<Proceso>,
    paginas: Vec<(f64, f64)>,
    letras: Vec<Letra>,
    pub campos: Vec<Puesto>,
}

/// Una página dibujada: ancho, alto y los píxeles, en rojo, verde y azul.
pub struct Imagen {
    pub ancho: u32,
    pub alto: u32,
    pub pixeles: Vec<u8>,
}

/// Una medida de una página, que llega de un proceso del que no se fía.
fn bien(v: f64) -> bool {
    v.is_finite() && v.abs() < 1e6
}

impl Editor {
    pub fn abrir(taller: &Taller, datos: &[u8], clave: Option<&str>) -> Result<Editor, Error> {
        if !nucleo::es_pdf(datos) {
            return Err(Error::NoEsPdf);
        }
        let mut proceso = Proceso::nuevo(taller)?;
        let (r, _) = proceso.pedir(&Orden::Abrir { clave: clave.map(str::to_string) }, datos, None, Some(ESPERA))?;
        let Respuesta::Abierto { paginas, campos, letras } = r else { return Err(Error::Detenido) };
        if paginas.is_empty() || !paginas.iter().all(|(a, b)| bien(*a) && bien(*b) && *a > 0.0 && *b > 0.0) {
            return Err(Error::PdfDanado);
        }
        let campos = campos.into_iter().filter(|c| c.pagina < paginas.len() && c.zona.into_iter().all(bien)).collect();
        Ok(Editor { proceso: RefCell::new(proceso), paginas, letras, campos })
    }

    fn pedir(&self, orden: Orden, catalogo: Option<&Catalogo>) -> Result<(Respuesta, Vec<u8>), Error> {
        self.proceso.borrow_mut().pedir(&orden, &[], catalogo, Some(ESPERA))
    }

    /// Ancho y alto de cada página, en puntos. Siempre hay alguna.
    pub fn paginas(&self) -> &[(f64, f64)] {
        &self.paginas
    }

    /// Las tipografías del documento, con las del equipo que se hayan pedido.
    pub fn letras(&self) -> &[Letra] {
        &self.letras
    }

    pub fn campo(&self, id: u32) -> Option<&Puesto> {
        self.campos.iter().find(|p| p.id == id)
    }

    /// El aspecto de un campo con su cambio.
    pub fn aspecto<'a>(&'a self, p: &'a Puesto, c: Option<&'a Cambio>) -> &'a Aspecto {
        c.and_then(|c| c.aspecto.as_ref()).unwrap_or(&p.aspecto)
    }

    /// Prepara una tipografía del equipo para usarla en los campos. Falso si no se puede.
    pub fn traer(&mut self, catalogo: &Catalogo, clave: &str) -> bool {
        self.preparar(Orden::Traer(clave.into()), catalogo).is_some()
    }

    /// La tipografía con esa negrita, esa cursiva y ese subrayado, auténtica o imitada. `None` si no se puede.
    pub fn variante(&mut self, catalogo: &Catalogo, clave: &str, negrita: bool, cursiva: bool, subrayada: bool) -> Option<String> {
        self.preparar(Orden::Variante { clave: clave.into(), negrita, cursiva, subrayada }, catalogo)
    }

    fn preparar(&mut self, orden: Orden, catalogo: &Catalogo) -> Option<String> {
        let Ok((Respuesta::Letras(clave, letras), _)) = self.pedir(orden, Some(catalogo)) else { return None };
        self.letras = letras;
        clave
    }

    /// El cambio que deja un campo en otra zona.
    pub fn a_zona(&self, id: u32, c: Option<&Cambio>, zona: [f64; 4]) -> Option<Cambio> {
        self.cambio(Orden::AZona { id, cambio: c.cloned(), zona })
    }

    /// El cambio que da a un campo otro aspecto. `None` si no se conoce la tipografía.
    pub fn a_aspecto(&self, id: u32, c: Option<&Cambio>, aspecto: Aspecto) -> Option<Cambio> {
        self.cambio(Orden::AAspecto { id, cambio: c.cloned(), aspecto })
    }

    fn cambio(&self, orden: Orden) -> Option<Cambio> {
        match self.pedir(orden, None) {
            Ok((Respuesta::Cambio(c), _)) => c,
            _ => None,
        }
    }

    /// El texto de un campo se ve entero. También si no se sabe medir.
    pub fn cabe(&self, p: &Puesto, c: Option<&Cambio>) -> bool {
        !matches!(self.pedir(Orden::Cabe { id: p.id, cambio: c.cloned() }, None), Ok((Respuesta::Cabe(false), _)))
    }

    /// Copia un campo, con su cambio, en una página. Devuelve el número de la copia y el cambio con el que existe.
    pub fn copiar(&mut self, id: u32, c: Option<&Cambio>, pagina: usize) -> Option<(u32, Cambio)> {
        let Ok((Respuesta::Copia(Some((copia, cambio))), _)) = self.pedir(Orden::Copiar { id, cambio: c.cloned(), pagina }, None) else { return None };
        if copia.pagina != pagina || !copia.nuevo || self.campo(copia.id).is_some() || !copia.zona.into_iter().chain(cambio.zona?).all(bien) {
            return None;
        }
        let id = copia.id;
        self.campos.push(copia);
        Some((id, cambio))
    }

    /// Los caracteres de un texto que no tiene una tipografía.
    pub fn faltan(&self, letra: &str, texto: &str) -> Vec<char> {
        match self.pedir(Orden::Faltan { letra: letra.into(), texto: texto.into() }, None) {
            Ok((Respuesta::Faltan(v), _)) => v,
            _ => Vec::new(),
        }
    }

    /// El PDF con los cambios. Si se abrió con contraseña, sale protegido con la misma. Con `limpio`, sin JavaScript, adjuntos,
    /// acciones peligrosas ni firmas digitales.
    pub fn guardar(&self, cambios: &Cambios, limpio: bool) -> Result<Vec<u8>, Error> {
        match self.pedir(Orden::Guardar { cambios: cambios.clone(), limpio }, None)? {
            (Respuesta::Guardado, pdf) if nucleo::es_pdf(&pdf) => Ok(pdf),
            _ => Err(Error::Detenido),
        }
    }

    /// Cómo queda una página con los cambios, a `escala` píxeles por punto.
    pub fn dibujar(&self, cambios: &Cambios, pagina: usize, escala: f32) -> Result<Imagen, Error> {
        match self.pedir(Orden::Dibujar { cambios: cambios.clone(), pagina, escala }, None)? {
            (Respuesta::Imagen { ancho, alto }, pixeles) if bien_medida(ancho, alto, pixeles.len()) => Ok(Imagen { ancho, alto, pixeles }),
            _ => Err(Error::Detenido),
        }
    }
}

/// Tiene justo los píxeles que dice. Lo que mide lo dice el proceso aislado: multiplicado puede no caber en un número.
fn bien_medida(ancho: u32, alto: u32, bytes: usize) -> bool {
    ancho > 0 && alto > 0 && (ancho as u64 * alto as u64).checked_mul(3) == Some(bytes as u64)
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_imagen_mide_lo_que_dice() {
        use super::bien_medida;
        assert!(bien_medida(2, 5, 30));
        assert!(!bien_medida(2, 5, 29) && !bien_medida(0, 5, 0) && !bien_medida(5, 0, 0));
        // Por tres, da la vuelta y sale justo ese número de bytes
        assert!(!bien_medida(2_272_212_871, 2_706_134_962, 248_936_090));
    }
}
