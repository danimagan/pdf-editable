//! Hace lo mismo que quien edita en Chrome, que lleva este PDFium: pulsa en cada campo, borra lo escrito, vuelve a
//! escribir lo mismo y sale. Luego mide cuánto se ha movido el texto. Solo da números.

use pdfium_render::prelude::*;
use std::os::raw::c_int;

/// `FPDF_FORMFIELD_TEXTFIELD` de PDFium.
const CAMPO_DE_TEXTO: c_int = 6;
/// Píxeles por punto.
const ESCALA: f64 = 4.0;

/// Lo que se ha movido el borde de lo dibujado en un campo al volver a escribir su texto, en puntos.
pub struct Movido {
    pub pagina: usize,
    pub zona: [f64; 4],
    pub izquierda: f64,
    pub derecha: f64,
    pub arriba: f64,
    pub abajo: f64,
}

/// Reescribe todos los campos de texto que tienen algo escrito.
pub fn reescribir(pdfium: &Pdfium, pdf: &[u8]) -> Vec<Movido> {
    let b = pdfium.bindings();
    let mut v = Vec::new();
    // SAFETY: todo lo que se abre se comprueba y se cierra en orden inverso. `info` y `pdf` viven hasta después de cerrar
    // el formulario y el documento. Una estructura de funciones con ceros es válida: son `Option` vacías
    unsafe {
        let doc = b.FPDF_LoadMemDocument64(pdf, None);
        assert!(!doc.is_null(), "el PDF no se abre");
        let mut info: FPDF_FORMFILLINFO = std::mem::zeroed();
        info.version = 1;
        info.FFI_Invalidate = Some(invalidar);
        info.FFI_SetCursor = Some(cursor);
        info.FFI_SetTimer = Some(reloj);
        info.FFI_KillTimer = Some(parar);
        let form = b.FPDFDOC_InitFormFillEnvironment(doc, &mut info);
        assert!(!form.is_null());
        for pagina in 0..b.FPDF_GetPageCount(doc) {
            let p = b.FPDF_LoadPage(doc, pagina);
            assert!(!p.is_null());
            b.FORM_OnAfterLoadPage(p, form);
            let antes = Imagen::de(b, form, p);
            let mut hechos = Vec::new();
            for i in 0..b.FPDFPage_GetAnnotCount(p) {
                let nota = b.FPDFPage_GetAnnot(p, i);
                let mut r = FS_RECTF { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };
                let sirve = b.FPDFAnnot_GetFormFieldType(form, nota) == CAMPO_DE_TEXTO && b.FPDFAnnot_GetRect(nota, &mut r) != 0;
                b.FPDFPage_CloseAnnot(nota);
                if !sirve {
                    continue;
                }
                let zona = [r.left.min(r.right) as f64, r.top.min(r.bottom) as f64, r.left.max(r.right) as f64, r.top.max(r.bottom) as f64];
                let (x, y) = ((zona[0] + zona[2]) / 2.0, (zona[1] + zona[3]) / 2.0);
                let entrar = || {
                    b.FORM_OnLButtonDown(form, p, 0, x, y);
                    b.FORM_OnLButtonUp(form, p, 0, x, y);
                    b.FORM_SelectAllText(form, p);
                };
                entrar();
                let largo = b.FORM_GetSelectedText(form, p, std::ptr::null_mut(), 0);
                let mut texto = vec![0u16; largo as usize / 2 + 1];
                b.FORM_GetSelectedText(form, p, texto.as_mut_ptr().cast(), largo);
                if texto.iter().any(|c| *c > 32) {
                    b.FORM_ReplaceSelection(form, p, [122u16, 122, 0].as_ptr());
                    b.FORM_ForceToKillFocus(form);
                    entrar();
                    // Dos letras y el cero del final: se ha escrito de verdad
                    assert_eq!(b.FORM_GetSelectedText(form, p, std::ptr::null_mut(), 0), 6, "página {}, campo {i}", pagina + 1);
                    b.FORM_ReplaceSelection(form, p, texto.as_ptr());
                    hechos.push(zona);
                }
                b.FORM_ForceToKillFocus(form);
            }
            let despues = Imagen::de(b, form, p);
            for (i, &zona) in hechos.iter().enumerate() {
                // Lo que se monta con otro campo no cuenta, porque ahí asoma la tinta de la línea de al lado. Salvo si no queda nada más
                let otras: Vec<[f64; 4]> = hechos.iter().enumerate().filter(|(k, o)| *k != i && o[0] < zona[2] && o[2] > zona[0] && o[1] < zona[3] && o[3] > zona[1]).map(|(_, o)| *o).collect();
                if let Some((a, d)) = [&otras[..], &[]].into_iter().find_map(|o| antes.tinta(zona, o).zip(despues.tinta(zona, o))) {
                    v.push(Movido { pagina: pagina as usize, zona, izquierda: d[0] - a[0], derecha: d[2] - a[2], arriba: d[1] - a[1], abajo: d[3] - a[3] });
                }
            }
            b.FORM_OnBeforeClosePage(p, form);
            b.FPDF_ClosePage(p);
        }
        b.FPDFDOC_ExitFormFillEnvironment(form);
        b.FPDF_CloseDocument(doc);
    }
    v
}

struct Imagen {
    ancho: usize,
    alto: usize,
    grises: Vec<u8>,
}

impl Imagen {
    unsafe fn de(b: &dyn PdfiumLibraryBindings, form: FPDF_FORMHANDLE, p: FPDF_PAGE) -> Imagen {
        unsafe {
            let (w, h) = ((b.FPDF_GetPageWidthF(p) as f64 * ESCALA) as c_int, (b.FPDF_GetPageHeightF(p) as f64 * ESCALA) as c_int);
            let mapa = b.FPDFBitmap_Create(w, h, 0);
            assert!(!mapa.is_null());
            b.FPDFBitmap_FillRect(mapa, 0, 0, w, h, 0xFFFF_FFFF);
            b.FPDF_RenderPageBitmap(mapa, p, 0, 0, w, h, 0, 0);
            b.FPDF_FFLDraw(form, mapa, p, 0, 0, w, h, 0, 0);
            let paso = b.FPDFBitmap_GetStride(mapa) as usize;
            let datos = std::slice::from_raw_parts(b.FPDFBitmap_GetBuffer(mapa) as *const u8, paso * h as usize);
            let grises = datos.chunks(paso).flat_map(|f| f[..w as usize * 4].chunks(4).map(|c| ((c[0] as u16 + c[1] as u16 * 2 + c[2] as u16) / 4) as u8)).collect();
            b.FPDFBitmap_Destroy(mapa);
            Imagen { ancho: w as usize, alto: h as usize, grises }
        }
    }

    /// Izquierda, arriba, derecha y abajo de lo que destaca sobre el fondo dentro de un campo, en puntos.
    fn tinta(&self, z: [f64; 4], otras: &[[f64; 4]]) -> Option<[f64; 4]> {
        let dentro = |v: f64, tope: usize| (v.max(0.0) as usize).min(tope);
        let (x0, x1) = (dentro(z[0] * ESCALA, self.ancho), dentro(z[2] * ESCALA, self.ancho));
        let (y0, y1) = (dentro(self.alto as f64 - z[3] * ESCALA, self.alto), dentro(self.alto as f64 - z[1] * ESCALA, self.alto));
        let mut cuantos = [0usize; 256];
        for y in y0..y1 {
            self.grises[y * self.ancho + x0..y * self.ancho + x1].iter().for_each(|g| cuantos[*g as usize] += 1);
        }
        let fondo = (0..256).max_by_key(|g| cuantos[*g])?;
        let mut t: Option<[usize; 4]> = None;
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = ((x as f64 + 0.5) / ESCALA, (self.alto as f64 - y as f64 - 0.5) / ESCALA);
                if otras.iter().any(|o| px > o[0] - 0.5 && px < o[2] + 0.5 && py > o[1] - 0.5 && py < o[3] + 0.5) {
                    continue;
                }
                if (self.grises[y * self.ancho + x] as usize).abs_diff(fondo) > 100 {
                    let c = t.get_or_insert([x, y, x, y]);
                    *c = [c[0].min(x), c[1].min(y), c[2].max(x), c[3].max(y)];
                }
            }
        }
        t.map(|t| t.map(|v| v as f64 / ESCALA))
    }
}

unsafe extern "C" fn invalidar(_: *mut FPDF_FORMFILLINFO, _: FPDF_PAGE, _: f64, _: f64, _: f64, _: f64) {}
unsafe extern "C" fn cursor(_: *mut FPDF_FORMFILLINFO, _: c_int) {}
unsafe extern "C" fn reloj(_: *mut FPDF_FORMFILLINFO, _: c_int, _: Option<unsafe extern "C" fn(c_int)>) -> c_int {
    1
}
unsafe extern "C" fn parar(_: *mut FPDF_FORMFILLINFO, _: c_int) {}
