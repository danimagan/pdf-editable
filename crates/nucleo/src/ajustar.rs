//! El editor de campos: moverlos, cambiarlos de tamaño, copiarlos, borrarlos y cambiar su texto y su aspecto en un PDF ya convertido,
//! aunque se haya editado y guardado después con otro programa.
//!
//! Las zonas van en puntos y como se ve la página: desde la esquina de arriba a la izquierda, ya girada y recortada.

use crate::aspecto::{self, Alineacion, Aspecto, Escritura, Letra};
use crate::contenido::Caja;
use crate::convertir::{medidas, proteger};
use crate::escribir::MARGEN;
use crate::{Catalogo, Error, codigos, tipografia};
use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId};
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Un campo, para enseñarlo en el editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Puesto {
    /// Lo identifica dentro del PDF.
    pub id: u32,
    /// Desde 0.
    pub pagina: usize,
    pub zona: Caja,
    pub aspecto: Aspecto,
    /// Es una copia hecha en el editor: solo está en el PDF si hay un cambio para ella. Así se deshace como los demás.
    pub nuevo: bool,
    /// Lo que el campo sigue más allá de `zona`, en puntos. Los justificados se enseñan al ancho de su párrafo, pero en el
    /// PDF llegan más lejos, para poder alargarlos en otro lector.
    holgura: f64,
    /// Grados que está girado en la página del PDF.
    giro: i64,
}

/// Lo que se le hace a un campo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Cambio {
    pub borrado: bool,
    /// Lo lleva a otra zona, del mismo tamaño o no. El tamaño de la letra no cambia.
    pub zona: Option<Caja>,
    pub aspecto: Option<Aspecto>,
}

/// Lo que se le hace a cada campo, por su número.
pub type Cambios = BTreeMap<u32, Cambio>;

impl Cambio {
    pub fn borrar() -> Cambio {
        Cambio { borrado: true, ..Cambio::default() }
    }

    pub fn mover(zona: Caja) -> Cambio {
        Cambio { zona: Some(zona), ..Cambio::default() }
    }
}

/// Lado mínimo de un campo, en puntos: más pequeño no se podría volver a coger.
pub const LADO_MINIMO: f64 = 4.0;

struct Hoja {
    id: ObjectId,
    caja: Caja,
    giro: i64,
}

impl Hoja {
    fn tamano(&self) -> (f64, f64) {
        let (a, b) = (self.caja[2] - self.caja[0], self.caja[3] - self.caja[1]);
        if self.giro % 180 == 90 { (b, a) } else { (a, b) }
    }

    /// De la página del PDF a como se ve.
    fn a_la_vista(&self, r: &Caja) -> Caja {
        let [x0, y0, x1, y1] = self.caja;
        match self.giro {
            90 => [r[1] - y0, r[0] - x0, r[3] - y0, r[2] - x0],
            180 => [x1 - r[2], r[1] - y0, x1 - r[0], r[3] - y0],
            270 => [y1 - r[3], x1 - r[2], y1 - r[1], x1 - r[0]],
            _ => [r[0] - x0, y1 - r[3], r[2] - x0, y1 - r[1]],
        }
    }

    /// Lo contrario.
    fn al_pdf(&self, v: &Caja) -> Caja {
        let [x0, y0, x1, y1] = self.caja;
        match self.giro {
            90 => [v[1] + x0, v[0] + y0, v[3] + x0, v[2] + y0],
            180 => [x1 - v[2], v[1] + y0, x1 - v[0], v[3] + y0],
            270 => [x1 - v[3], y1 - v[2], x1 - v[1], y1 - v[0]],
            _ => [v[0] + x0, y1 - v[3], v[2] + x0, y1 - v[1]],
        }
    }
}

/// Un PDF editable abierto en el editor. El original no cambia: los cambios se aplican al guardar.
pub struct Editor {
    doc: Document,
    clave: Option<String>,
    hojas: Vec<Hoja>,
    letras: Vec<Letra>,
    pub campos: Vec<Puesto>,
}

impl Editor {
    pub fn abrir(datos: &[u8], clave: Option<&str>) -> Result<Editor, Error> {
        if !crate::es_pdf(datos) {
            return Err(Error::NoEsPdf);
        }
        let doc = match clave {
            Some(c) => Document::load_mem_with_options(datos, LoadOptions::with_password(c)).map_err(|_| Error::ClaveIncorrecta)?,
            None => Document::load_mem(datos).map_err(|_| Error::PdfDanado)?,
        };
        if doc.is_encrypted() {
            return Err(Error::Protegido);
        }
        let hojas: Vec<Hoja> = doc.page_iter().map(|id| medidas(&doc, id)).zip(doc.page_iter()).map(|((caja, giro), id)| Hoja { id, caja, giro }).collect();
        let fuentes = aspecto::fuentes(&doc).unwrap_or_default();
        let (mut campos, mut letras) = (Vec::new(), Vec::new());
        for (pagina, h) in hojas.iter().enumerate() {
            let notas = doc.get_dictionary(h.id).ok().and_then(|d| codigos::lista(&doc, d, b"Annots")).cloned().unwrap_or_default();
            for id in notas.iter().filter_map(|o| o.as_reference().ok()) {
                let Ok(c) = doc.get_dictionary(id) else { continue };
                // Solo los que ha creado la app: los del formulario original no son suyos
                if !c.get(b"T").and_then(Object::as_str).is_ok_and(|t| texto(t).starts_with("pe_")) {
                    continue;
                }
                let Some(&[a, b, x, d]) = codigos::numeros(&doc, c, b"Rect").as_deref() else { continue };
                let mut zona = [a.min(x), b.min(d), a.max(x), b.max(d)];
                let (aspecto, giro) = (Aspecto::leer(&doc, c, &fuentes, &mut letras), giro(&doc, c));
                let largo = if giro % 180 == 90 { zona[3] - zona[1] } else { zona[2] - zona[0] };
                let holgura = aspecto.justificado_a.map_or(0.0, |j| (largo - j - 2.0 * MARGEN).max(0.0));
                alargar(&mut zona, giro, -holgura);
                campos.push(Puesto { id: id.0, pagina, zona: h.a_la_vista(&zona), aspecto, nuevo: false, holgura, giro });
            }
        }
        Ok(Editor { doc, clave: clave.filter(|c| !c.is_empty()).map(str::to_string), hojas, letras, campos })
    }

    /// Ancho y alto de cada página, en puntos.
    pub fn paginas(&self) -> Vec<(f64, f64)> {
        self.hojas.iter().map(Hoja::tamano).collect()
    }

    /// Las tipografías del documento, con las del equipo que se hayan pedido.
    pub fn letras(&self) -> &[Letra] {
        &self.letras
    }

    fn letra(&self, clave: &str) -> Option<&Letra> {
        self.letras.iter().find(|l| l.clave == clave)
    }

    /// Prepara una tipografía del equipo para usarla en los campos. Falso si no se puede.
    pub fn traer(&mut self, catalogo: &Catalogo, clave: &str) -> bool {
        if self.letra(clave).is_none()
            && let Some(l) = catalogo.elegida(clave).and_then(|c| Letra::incrustar(&mut self.doc, c))
        {
            self.letras.push(l);
        }
        self.letra(clave).is_some()
    }

    /// La tipografía con esa negrita, esa cursiva y ese subrayado: la auténtica si está en el documento o en el equipo, y si
    /// no, una imitada. `None` si haría falta quitar la negrita o la cursiva y no está la normal.
    pub fn variante(&mut self, catalogo: &Catalogo, clave: &str, negrita: bool, cursiva: bool, subrayada: bool) -> Option<String> {
        let l = self.letra(clave)?;
        if (l.negrita, l.cursiva, l.subrayada) == (negrita, cursiva, subrayada) {
            return Some(clave.to_string());
        }
        let cara = aspecto::partir(clave).0.to_string();
        let (familia, n, c) = tipografia::familia(&cara);
        // La que tiene las dos cosas; si no, la que tiene una, y la otra se imita
        let mut base = None;
        for (n2, c2) in [(negrita, cursiva), (negrita, false), (false, cursiva), (false, false)] {
            if (n2 && !negrita) || (c2 && !cursiva) {
                continue;
            }
            let suya = || self.letras.iter().find(|l| !l.derivada && tipografia::familia(&l.clave) == (familia.clone(), n2, c2)).map(|l| l.clave.clone());
            let nombre = if (n2, c2) == (n, c) { Some(cara.clone()) } else { suya().or_else(|| catalogo.cara(&familia, n2, c2).map(str::to_string)) };
            if let Some(nombre) = nombre {
                base = Some((nombre, negrita && !n2, cursiva && !c2));
                break;
            }
        }
        let (nombre, imitar_negrita, imitar_cursiva) = base?;
        if !self.traer(catalogo, &nombre) {
            // Solo queda la subrayada: se le quita la raya
            let l = self.letra(clave).filter(|l| l.subrayada && aspecto::partir(clave).1 == (false, false))?.clone();
            let l = l.sin_raya(&mut self.doc)?;
            self.letras.push(l);
        }
        if !imitar_negrita && !imitar_cursiva && !subrayada {
            return Some(nombre);
        }
        let marcas = [(imitar_negrita, "N"), (imitar_cursiva, "C"), (subrayada, "S")].iter().filter(|m| m.0).map(|m| m.1).collect::<String>();
        let nueva = format!("{nombre}-PE{marcas}");
        if self.letra(&nueva).is_none() {
            let l = self.letra(&nombre)?.clone().derivar(&mut self.doc, imitar_negrita, imitar_cursiva, subrayada)?;
            self.letras.push(l);
        }
        Some(nueva)
    }

    pub fn campo(&self, id: u32) -> Option<&Puesto> {
        self.campos.iter().find(|p| p.id == id)
    }

    /// Copia un campo, con su cambio, en una página: en el mismo sitio y con el mismo aspecto. Devuelve la copia y el cambio
    /// con el que existe. `None` si la página está girada de otra forma y no se conoce la tipografía.
    pub fn copiar(&mut self, id: u32, c: Option<&Cambio>, pagina: usize) -> Option<(Puesto, Cambio)> {
        let p = self.campo(id)?.clone();
        let h = self.hojas.get(pagina)?;
        let mut cambio = Cambio { borrado: false, zona: Some(c.and_then(|c| c.zona).unwrap_or(p.zona)), aspecto: c.and_then(|c| c.aspecto.clone()) };
        let mut campo = self.doc.get_dictionary((id, self.generacion(id)?)).ok()?.clone();
        // Que se siga viendo derecho
        let giro = (p.giro + h.giro - self.hojas[p.pagina].giro).rem_euclid(360);
        if giro != p.giro {
            let a = self.aspecto(&p, c);
            self.letra(&a.letra)?;
            cambio.aspecto = Some(a.clone());
            let mut mk = campo.get(b"MK").ok().and_then(|o| codigos::diccionario(&self.doc, o)).cloned().unwrap_or_default();
            mk.set("R", giro);
            campo.set("MK", mk);
        }
        // Dos campos con el mismo nombre serían el mismo: al escribir en uno, cambiaría el otro
        let nombres: HashSet<String> = self.campos.iter().filter_map(|p| Some(texto(self.doc.get_dictionary((p.id, self.generacion(p.id)?)).ok()?.get(b"T").ok()?.as_str().ok()?))).collect();
        let nombre = (1..).map(|i| format!("pe_{}_c{i}", pagina + 1)).find(|n| !nombres.contains(n))?;
        campo.set("T", Object::string_literal(nombre));
        campo.set("P", h.id);
        campo.set("FT", "Tx");
        for k in ["Parent", "StructParent", "NM"] {
            campo.remove(k.as_bytes());
        }
        // El dibujo, aparte: cada uno cambia el suyo
        let dibujo = campo.get(b"AP").ok().and_then(|o| codigos::diccionario(&self.doc, o)).and_then(|d| d.get(b"N").ok()?.as_reference().ok());
        if let Some(s) = dibujo.and_then(|i| self.doc.get_object(i).ok()).cloned() {
            campo.set("AP", lopdf::dictionary! { "N" => self.doc.add_object(s) });
        }
        let copia = Puesto { id: self.doc.add_object(campo).0, pagina, giro, nuevo: true, ..p };
        self.campos.push(copia.clone());
        Some((copia, cambio))
    }

    /// El aspecto de un campo con su cambio.
    pub fn aspecto<'a>(&'a self, p: &'a Puesto, c: Option<&'a Cambio>) -> &'a Aspecto {
        c.and_then(|c| c.aspecto.as_ref()).unwrap_or(&p.aspecto)
    }

    /// El cambio que deja un campo en otra zona. Si está justificado y cambia de ancho, se justifica al nuevo.
    pub fn a_zona(&self, id: u32, c: Option<&Cambio>, zona: Caja) -> Option<Cambio> {
        let p = self.campo(id)?;
        let mut c = c.cloned().unwrap_or_default();
        let vieja = c.zona.unwrap_or(p.zona);
        let a = self.aspecto(p, Some(&c));
        let largo = |z: &Caja| if self.de_lado(p) { z[3] - z[1] } else { z[2] - z[0] };
        let estira = a.alineacion == Alineacion::Justificada && (largo(&zona) - largo(&vieja)).abs() > 0.01;
        if (estira || a.fondo.is_some()) && self.letra(&a.letra).is_some() {
            // Se vuelve a escribir: el espaciado o el fondo cambian con la caja
            c.aspecto = Some(Aspecto { justificado_a: a.justificado_a.filter(|_| !estira), ..a.clone() });
        }
        c.zona = Some(zona);
        Some(c)
    }

    /// El cambio que da a un campo otro aspecto. Con otra letra u otro tamaño, el campo crece o mengua lo que haga falta
    /// sin que el texto suba ni baje. Los caracteres que la tipografía no tiene se quitan. `None` si no la conoce.
    pub fn a_aspecto(&self, id: u32, c: Option<&Cambio>, mut a: Aspecto) -> Option<Cambio> {
        let p = self.campo(id)?;
        let nueva = self.letra(&a.letra)?;
        let mut c = c.cloned().unwrap_or_default();
        a.texto = crate::lineas::como_se_escribe(&a.texto).chars().filter(|c| nueva.faltan(&c.to_string()).is_empty()).collect();
        a.cuerpo = a.cuerpo.clamp(1.0, 500.0);
        let vieja = self.aspecto(p, Some(&c));
        if let Some(l) = self.letra(&vieja.letra)
            && (vieja.letra != a.letra || vieja.cuerpo != a.cuerpo)
        {
            let h = &self.hojas[p.pagina];
            let mut z = h.al_pdf(&c.zona.unwrap_or(p.zona));
            let ((alto, baja), (alto2, baja2)) = (l.alto(vieja.cuerpo), nueva.alto(a.cuerpo));
            let (debajo, encima) = ((alto2 - alto) / 2.0 - (baja2 - baja), (alto2 - alto) / 2.0 + (baja2 - baja));
            match p.giro {
                90 => (z[0], z[2]) = (z[0] - encima, z[2] + debajo),
                180 => (z[1], z[3]) = (z[1] - encima, z[3] + debajo),
                270 => (z[0], z[2]) = (z[0] - debajo, z[2] + encima),
                _ => (z[1], z[3]) = (z[1] - debajo, z[3] + encima),
            }
            c.zona = Some(h.a_la_vista(&z));
        }
        c.aspecto = Some(a);
        Some(c)
    }

    /// El texto de un campo se ve entero. También si no se sabe medir.
    pub fn cabe(&self, p: &Puesto, c: Option<&Cambio>) -> bool {
        let z = c.and_then(|c| c.zona).unwrap_or(p.zona);
        let a = self.aspecto(p, c);
        self.letra(&a.letra).is_none_or(|l| a.cabe(l, if self.de_lado(p) { z[3] - z[1] } else { z[2] - z[0] }))
    }

    /// Los caracteres de un texto que no tiene una tipografía.
    pub fn faltan(&self, letra: &str, texto: &str) -> Vec<char> {
        self.letra(letra).map_or(Vec::new(), |l| l.faltan(&crate::lineas::como_se_escribe(texto)))
    }

    /// Su texto se ve en vertical.
    fn de_lado(&self, p: &Puesto) -> bool {
        (p.giro + self.hojas[p.pagina].giro) % 180 != 0
    }

    /// El PDF con los cambios. Si se abrió con contraseña, sale protegido con la misma. Con `limpio`, se le quita además lo
    /// mismo que al convertir: JavaScript, adjuntos, acciones peligrosas y firmas digitales que otro programa haya puesto.
    pub fn guardar(&self, cambios: &Cambios, limpio: bool) -> Result<Vec<u8>, Error> {
        let mut doc = self.aplicar(cambios).ok_or(Error::PdfDanado)?;
        // El valor de fábrica de un campo es el texto de antes de cambiarlo
        for p in &self.campos {
            if let Some(c) = self.generacion(p.id).and_then(|g| doc.get_dictionary_mut((p.id, g)).ok()) {
                c.remove(b"DV");
            }
        }
        if limpio {
            crate::limpiar::limpiar(&mut doc).map_err(|_| Error::PdfDanado)?;
            doc.prune_objects();
        }
        // Las tipografías traídas que al final no se han usado
        aspecto::barrer(&mut doc);
        match &self.clave {
            Some(c) => proteger(doc, c).ok_or(Error::PdfDanado),
            None => escrito(doc),
        }
    }

    /// Cómo queda una página con los cambios, a `escala` píxeles por punto.
    pub fn dibujar(&self, pdfium: &Pdfium, cambios: &Cambios, pagina: usize, escala: f32) -> Result<image::RgbImage, Error> {
        let pdf = escrito(self.aplicar(cambios).ok_or(Error::PdfDanado)?)?;
        let doc = crate::lector::abrir(pdfium, &pdf, None)?;
        let conf = PdfRenderConfig::new().scale_page_by_factor(escala).render_form_data(true);
        let pagina = doc.pages().get(pagina as PdfPageIndex).map_err(|_| Error::PdfDanado)?;
        Ok(pagina.render_with_config(&conf).and_then(|b| b.as_image()).map_err(|_| Error::PdfDanado)?.to_rgb8())
    }

    fn aplicar(&self, cambios: &Cambios) -> Option<Document> {
        let mut doc = self.doc.clone();
        let mut escritura = Escritura::new(aspecto::fuentes(&doc).unwrap_or_default());
        let (mut borrados, mut nuevos) = (HashSet::new(), Vec::new());
        for p in &self.campos {
            let id = (p.id, self.generacion(p.id)?);
            let c = match cambios.get(&p.id) {
                Some(c) if !c.borrado => c,
                None if !p.nuevo => continue,
                _ => {
                    borrados.insert(id);
                    continue;
                }
            };
            if p.nuevo {
                nuevos.push((self.hojas[p.pagina].id, Object::Reference(id)));
            }
            let mut zona = self.hojas[p.pagina].al_pdf(&valida(&c.zona.unwrap_or(p.zona))?);
            let a = self.aspecto(p, Some(c));
            // Con fondo, la caja es justo la que se ve
            if a.alineacion == Alineacion::Justificada && a.justificado_a.is_some() && a.fondo.is_none() {
                alargar(&mut zona, p.giro, p.holgura);
            }
            match &c.aspecto {
                Some(a) => escritura.campo(&mut doc, id, &zona, p.giro, a, self.letra(&a.letra)?)?,
                None => mover(&mut doc, id, &zona)?,
            }
        }
        if let Some(v) = escritura.recursos() {
            aspecto::poner_fuentes(&mut doc, v)?;
        }
        if !borrados.is_empty() {
            let quitar = |v: &mut Vec<Object>| v.retain(|o| !o.as_reference().is_ok_and(|id| borrados.contains(&id)));
            for h in &self.hojas {
                en_la_pagina(&mut doc, h.id, quitar);
            }
            en_el_formulario(&mut doc, quitar);
            for &id in &borrados {
                let aspecto = doc.get_dictionary(id).ok()?.get(b"AP").ok().and_then(|o| codigos::diccionario(&doc, o)).and_then(|d| d.get(b"N").ok()?.as_reference().ok());
                doc.objects.remove(&id);
                aspecto.map(|a| doc.objects.remove(&a));
            }
        }
        for (hoja, campo) in nuevos {
            en_la_pagina(&mut doc, hoja, |v| v.push(campo.clone()))?;
            en_el_formulario(&mut doc, |v| v.push(campo))?;
        }
        Some(doc)
    }

    fn generacion(&self, n: u32) -> Option<u16> {
        self.doc.objects.range((n, 0)..=(n, u16::MAX)).next().map(|(id, _)| id.1)
    }
}

/// Lleva más lejos el lado de una zona del PDF por el que acaba el texto.
fn alargar(z: &mut Caja, giro: i64, puntos: f64) {
    match giro {
        90 => z[3] += puntos,
        180 => z[0] -= puntos,
        270 => z[1] -= puntos,
        _ => z[2] += puntos,
    }
}

/// La zona con los lados en orden y un tamaño razonable.
fn valida(z: &Caja) -> Option<Caja> {
    if !z.iter().all(|v| v.is_finite() && v.abs() < 100_000.0) {
        return None;
    }
    let (x, y) = (z[0].min(z[2]), z[1].min(z[3]));
    Some([x, y, z[0].max(z[2]).max(x + LADO_MINIMO), z[1].max(z[3]).max(y + LADO_MINIMO)])
}

/// Cambia la zona de un campo. Lo que se ve de su texto no se estira: sigue pegado al lado por el que empieza y
/// centrado en vertical, como lo colocan los lectores al editarlo.
fn mover(doc: &mut Document, id: ObjectId, nueva: &Caja) -> Option<()> {
    let c = doc.get_dictionary(id).ok()?;
    let v = codigos::numeros(doc, c, b"Rect")?;
    let &[a, b, x, d] = v.as_slice() else { return None };
    let giro = giro(doc, c);
    let lado = c.get(b"Q").and_then(Object::as_i64).unwrap_or(0);
    let aspecto = c.get(b"AP").ok().and_then(|o| codigos::diccionario(doc, o)).and_then(|d| d.get(b"N").ok()?.as_reference().ok());
    let (mut mas_ancho, mut mas_alto) = ((nueva[2] - nueva[0]) - (x - a).abs(), (nueva[3] - nueva[1]) - (d - b).abs());
    if giro % 180 == 90 {
        std::mem::swap(&mut mas_ancho, &mut mas_alto);
    }
    if let Some(s) = aspecto.and_then(|a| doc.get_object_mut(a).ok()).and_then(|o| o.as_stream_mut().ok()) {
        let caja: Vec<f64> = s.dict.get(b"BBox").ok()?.as_array().ok()?.iter().filter_map(|o| o.as_float().ok()).map(f64::from).collect();
        let &[x0, y0, x1, y1] = caja.as_slice() else { return None };
        let (x0, x1) = match lado {
            1 => (x0 - mas_ancho / 2.0, x1 + mas_ancho / 2.0),
            2 => (x0 - mas_ancho, x1),
            _ => (x0, x1 + mas_ancho),
        };
        s.dict.set("BBox", [x0, y0 - mas_alto / 2.0, x1, y1 + mas_alto / 2.0].map(crate::escribir::real).to_vec());
    }
    doc.get_dictionary_mut(id).ok()?.set("Rect", nueva.map(crate::escribir::real).to_vec());
    Some(())
}

/// Lo que está girado un campo: 0, 90, 180 o 270.
fn giro(doc: &Document, c: &Dictionary) -> i64 {
    c.get(b"MK").ok().and_then(|o| codigos::diccionario(doc, o)).and_then(|m| m.get(b"R").ok()?.as_i64().ok()).unwrap_or(0).rem_euclid(360)
}

/// Cambia la lista de anotaciones de una página, que puede ser un objeto aparte o no estar.
fn en_la_pagina(doc: &mut Document, pagina: ObjectId, hacer: impl FnOnce(&mut Vec<Object>)) -> Option<()> {
    let mut v = codigos::lista(doc, doc.get_dictionary(pagina).ok()?, b"Annots").cloned().unwrap_or_default();
    hacer(&mut v);
    doc.get_dictionary_mut(pagina).ok()?.set("Annots", v);
    Some(())
}

/// Cambia la lista de campos del formulario.
fn en_el_formulario(doc: &mut Document, hacer: impl FnOnce(&mut Vec<Object>)) -> Option<()> {
    let form = codigos::diccionario(doc, doc.catalog().ok()?.get(b"AcroForm").ok()?)?;
    let mut v = codigos::lista(doc, form, b"Fields").cloned().unwrap_or_default();
    hacer(&mut v);
    aspecto::formulario(doc)?.set("Fields", v);
    Some(())
}

fn escrito(mut doc: Document) -> Result<Vec<u8>, Error> {
    let mut pdf = Vec::new();
    doc.save_to(&mut pdf).map_err(|_| Error::PdfDanado)?;
    Ok(pdf)
}

/// Un texto del PDF, en UTF-16 o en Latin-1.
pub fn texto(b: &[u8]) -> String {
    match b.strip_prefix(&[0xFE, 0xFF]) {
        Some(r) => String::from_utf16_lossy(&r.as_chunks::<2>().0.iter().map(|p| u16::from_be_bytes(*p)).collect::<Vec<_>>()),
        None => b.iter().map(|&c| crate::tipografia::winansi(c).unwrap_or(' ')).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta_con_la_pagina_girada() {
        for giro in [0, 90, 180, 270] {
            let h = Hoja { id: (1, 0), caja: [10.0, 20.0, 605.0, 862.0], giro };
            let r = [100.0, 200.0, 160.0, 212.0];
            let v = h.a_la_vista(&r);
            let (ancho, alto) = h.tamano();
            assert!(v[0] >= 0.0 && v[1] >= 0.0 && v[2] <= ancho && v[3] <= alto && v[0] < v[2] && v[1] < v[3], "{giro}: {v:?}");
            assert_eq!(h.al_pdf(&v), r, "{giro}");
        }
    }

    #[test]
    fn zonas_imposibles() {
        assert_eq!(valida(&[f64::NAN, 0.0, 1.0, 1.0]), None);
        assert_eq!(valida(&[10.0, 10.0, 5.0, 10.0]), Some([5.0, 10.0, 10.0, 14.0]));
    }
}
