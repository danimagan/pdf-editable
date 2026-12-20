//! El proceso aislado: recibe órdenes por la entrada y contesta por la salida hasta que el programa la cierra.

use crate::mensajes::{Canal, Letra, Orden, Respuesta};
use crate::sistema;
use nucleo::{Catalogo, Editor, Error, Medidas, Modelos, Opciones, Pdfium, Prestamista, Reconocedor};
use std::sync::{Arc, Mutex};

/// Pide las fuentes y los modelos al programa: este proceso no puede leer archivos.
struct Fuentes(Arc<Mutex<Canal>>);

impl Fuentes {
    fn pedir(&self, r: Respuesta) -> Option<(Orden, Vec<u8>)> {
        let mut c = self.0.lock().ok()?;
        c.enviar(&r, &[]).ok()?;
        c.recibir().ok()
    }

    fn reconocedor(&self) -> Option<Arc<Reconocedor>> {
        let (Orden::Modelos(Some([a, b, c])), mut datos) = self.pedir(Respuesta::PideModelos)? else { return None };
        if a.checked_add(b)?.checked_add(c)? != datos.len() {
            return None;
        }
        let alfabeto = datos.split_off(a + b);
        let leer = datos.split_off(a);
        Reconocedor::nuevo(&Modelos { detectar: datos, leer, alfabeto }).map(Arc::new)
    }
}

impl Prestamista for Fuentes {
    fn archivo(&self, llave: &str) -> Option<Vec<u8>> {
        match self.pedir(Respuesta::PideFuente(llave.into()))? {
            (Orden::Fuente(true), b) => Some(b),
            _ => None,
        }
    }

    fn medidas(&self, llave: &str) -> Option<Medidas> {
        match self.pedir(Respuesta::PideMedidas(llave.into()))? {
            (Orden::Medidas(m), _) => m,
            _ => None,
        }
    }
}

#[derive(Default)]
struct Trabajo {
    pdfium: Option<Pdfium>,
    catalogo: Catalogo,
    editor: Option<Editor>,
}

pub fn atender() {
    // Un fallo cierra el proceso sin escribir nada ni avisar al sistema, que podría guardar un volcado con texto del PDF
    std::panic::set_hook(Box::new(|_| std::process::exit(101)));
    let Some(canal) = sistema::preparar_aislado() else { std::process::exit(102) };
    let canal = Arc::new(Mutex::new(canal));
    let mut t = Trabajo::default();
    // El canal se suelta entre mensaje y mensaje: las fuentes también lo usan
    let recibir = || canal.lock().unwrap().recibir();
    // Si falla la lectura, el programa ya no está
    while let Ok((orden, datos)) = recibir() {
        let (respuesta, datos) = match orden {
            Orden::Fuentes(lista) => {
                t.catalogo = Catalogo::prestado(lista, Box::new(Fuentes(canal.clone())));
                (Respuesta::Listo, Vec::new())
            }
            orden => t.hacer(orden, &datos, &Fuentes(canal.clone())).unwrap_or_else(|e| (Respuesta::Error(e), Vec::new())),
        };
        if canal.lock().unwrap().enviar(&respuesta, &datos).is_err() {
            break;
        }
    }
}

impl Trabajo {
    fn hacer(&mut self, orden: Orden, datos: &[u8], fuera: &Fuentes) -> Result<(Respuesta, Vec<u8>), Error> {
        let pdfium = self.pdfium.as_ref().ok_or(Error::SinPdfium);
        let editor = self.editor.as_mut().ok_or(Error::Detenido);
        let solo = |r: Respuesta| Ok((r, Vec::new()));
        match orden {
            Orden::Empezar { pdfium } => {
                self.pdfium = Some(nucleo::enlazar_pdfium(&pdfium)?);
                solo(Respuesta::Listo)
            }
            Orden::Analizar { clave } => solo(Respuesta::Analisis(nucleo::analizar(pdfium?, datos, clave.as_deref())?)),
            Orden::Convertir { clave, mantener_clave, limites, enlaces_editables } => {
                let op = Opciones { clave: clave.as_deref(), mantener_clave, limites, enlaces_editables };
                let mut c = nucleo::convertir_con(pdfium?, &self.catalogo, datos, &op, &|| fuera.reconocedor())?;
                let pdf = std::mem::take(&mut c.pdf);
                Ok((Respuesta::Convertido(c), pdf))
            }
            Orden::Abrir { clave } => {
                let e = self.editor.insert(Editor::abrir(datos, clave.as_deref())?);
                solo(Respuesta::Abierto { paginas: e.paginas(), campos: e.campos.clone(), letras: letras(e) })
            }
            Orden::Traer(clave) => {
                let e = editor?;
                let vale = e.traer(&self.catalogo, &clave);
                solo(Respuesta::Letras(vale.then_some(clave), letras(e)))
            }
            Orden::Variante { clave, negrita, cursiva, subrayada } => {
                let e = editor?;
                let nueva = e.variante(&self.catalogo, &clave, negrita, cursiva, subrayada);
                solo(Respuesta::Letras(nueva, letras(e)))
            }
            Orden::AZona { id, cambio, zona } => solo(Respuesta::Cambio(editor?.a_zona(id, cambio.as_ref(), zona))),
            Orden::AAspecto { id, cambio, aspecto } => solo(Respuesta::Cambio(editor?.a_aspecto(id, cambio.as_ref(), aspecto))),
            Orden::Cabe { id, cambio } => {
                let e = editor?;
                solo(Respuesta::Cabe(e.campo(id).is_none_or(|p| e.cabe(p, cambio.as_ref()))))
            }
            Orden::Copiar { id, cambio, pagina } => solo(Respuesta::Copia(editor?.copiar(id, cambio.as_ref(), pagina))),
            Orden::Faltan { letra, texto } => solo(Respuesta::Faltan(editor?.faltan(&letra, &texto))),
            Orden::Dibujar { cambios, pagina, escala } => {
                let im = editor?.dibujar(pdfium?, &cambios, pagina, escala)?;
                Ok((Respuesta::Imagen { ancho: im.width(), alto: im.height() }, im.into_raw()))
            }
            Orden::Guardar { cambios, limpio } => Ok((Respuesta::Guardado, editor?.guardar(&cambios, limpio)?)),
            // Solo contestan a lo que se pide, y eso se lee en otro sitio
            Orden::Fuentes(_) | Orden::Fuente(_) | Orden::Medidas(_) | Orden::Modelos(_) => Err(Error::Detenido),
        }
    }
}

fn letras(e: &Editor) -> Vec<Letra> {
    e.letras()
        .iter()
        .map(|l| Letra { clave: l.clave.clone(), nombre: l.nombre.clone(), negrita: l.negrita, cursiva: l.cursiva, subrayada: l.subrayada, derivada: l.derivada })
        .collect()
}
