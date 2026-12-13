//! Lo que un PDF puede dar por sabido: las 14 fuentes estándar (cuánto mide cada letra) y las codificaciones y
//! nombres de letras de toda la vida.

/// Las letras latinas, en el orden de las tablas de abajo.
const LETRAS: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~€‚ƒ„…†‡ˆ‰Š‹ŒŽ‘’“”•–—˜™š›œžŸ¡¢£¤¥¦§¨©ª«¬®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷øùúûüýþÿﬁﬂ";

/// El nombre de cada una en `/Differences`.
const NOMBRES: &str = "\
space exclam quotedbl numbersign dollar percent ampersand quotesingle parenleft parenright asterisk plus \
comma hyphen period slash zero one two three four five six seven eight nine colon semicolon less equal \
greater question at A B C D E F G H I J K L M N O P Q R S T U V W X Y Z bracketleft backslash bracketright \
asciicircum underscore grave a b c d e f g h i j k l m n o p q r s t u v w x y z braceleft bar braceright \
asciitilde Euro quotesinglbase florin quotedblbase ellipsis dagger daggerdbl circumflex perthousand Scaron \
guilsinglleft OE Zcaron quoteleft quoteright quotedblleft quotedblright bullet endash emdash tilde trademark \
scaron guilsinglright oe zcaron Ydieresis exclamdown cent sterling currency yen brokenbar section dieresis \
copyright ordfeminine guillemotleft logicalnot registered macron degree plusminus twosuperior threesuperior \
acute mu paragraph periodcentered cedilla onesuperior ordmasculine guillemotright onequarter onehalf \
threequarters questiondown Agrave Aacute Acircumflex Atilde Adieresis Aring AE Ccedilla Egrave Eacute \
Ecircumflex Edieresis Igrave Iacute Icircumflex Idieresis Eth Ntilde Ograve Oacute Ocircumflex Otilde \
Odieresis multiply Oslash Ugrave Uacute Ucircumflex Udieresis Yacute Thorn germandbls agrave aacute \
acircumflex atilde adieresis aring ae ccedilla egrave eacute ecircumflex edieresis igrave iacute icircumflex \
idieresis eth ntilde ograve oacute ocircumflex otilde odieresis divide oslash ugrave uacute ucircumflex \
udieresis yacute thorn ydieresis fi fl";

/// Anchos en milésimas de las fuentes estándar, medidos en las Liberation, que tienen las mismas medidas:
/// Helvetica, Helvetica-Bold, Times-Roman, Times-Bold, Times-Italic y Times-BoldItalic.
#[rustfmt::skip]
const ANCHOS: [[u16; 218]; 6] = [
    [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556,
        556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278,
        500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469,
        556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500,
        278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, 556, 222, 556, 333, 1000, 556, 556, 333, 1000, 667,
        333, 1000, 611, 222, 222, 333, 333, 350, 556, 1000, 333, 1000, 500, 333, 944, 500, 667, 333, 556, 556, 556,
        556, 260, 556, 333, 737, 370, 556, 584, 737, 552, 400, 549, 333, 333, 333, 576, 537, 333, 333, 333, 365,
        556, 834, 834, 834, 611, 667, 667, 667, 667, 667, 667, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278,
        722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611, 556, 556, 556, 556, 556,
        556, 889, 500, 556, 556, 556, 556, 278, 278, 278, 278, 556, 556, 556, 556, 556, 556, 556, 549, 611, 556,
        556, 556, 556, 500, 556, 500, 500, 500
    ],
    [
        278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556,
        556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667, 611, 778, 722, 278,
        556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584,
        556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556,
        333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584, 556, 278, 556, 500, 1000, 556, 556, 333, 1000, 667,
        333, 1000, 611, 278, 278, 500, 500, 350, 556, 1000, 333, 1000, 556, 333, 944, 500, 667, 333, 556, 556, 556,
        556, 280, 556, 333, 737, 370, 556, 584, 737, 552, 400, 549, 333, 333, 333, 576, 556, 333, 333, 333, 365,
        556, 834, 834, 834, 611, 722, 722, 722, 722, 722, 722, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278,
        722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611, 556, 556, 556, 556, 556,
        556, 889, 556, 556, 556, 556, 556, 278, 278, 278, 278, 611, 611, 611, 611, 611, 611, 611, 549, 611, 611,
        611, 611, 611, 556, 611, 556, 611, 611
    ],
    [
        250, 333, 408, 500, 500, 833, 778, 180, 333, 333, 500, 564, 250, 333, 250, 278, 500, 500, 500, 500, 500,
        500, 500, 500, 500, 500, 278, 278, 564, 564, 564, 444, 921, 722, 667, 667, 722, 611, 556, 722, 722, 333,
        389, 722, 611, 889, 722, 722, 556, 722, 667, 556, 611, 722, 722, 944, 722, 722, 611, 333, 278, 333, 469,
        500, 333, 444, 500, 444, 500, 444, 333, 500, 500, 278, 278, 500, 278, 778, 500, 500, 500, 500, 333, 389,
        278, 500, 500, 722, 500, 500, 444, 480, 200, 480, 541, 500, 333, 500, 444, 1000, 500, 500, 333, 1000, 556,
        333, 889, 611, 333, 333, 444, 444, 350, 500, 1000, 333, 980, 389, 333, 722, 444, 722, 333, 500, 500, 500,
        500, 200, 500, 333, 760, 276, 500, 564, 760, 500, 400, 549, 300, 300, 333, 576, 453, 333, 333, 300, 310,
        500, 750, 750, 750, 444, 722, 722, 722, 722, 722, 722, 889, 667, 611, 611, 611, 611, 333, 333, 333, 333,
        722, 722, 722, 722, 722, 722, 722, 564, 722, 722, 722, 722, 722, 722, 556, 500, 444, 444, 444, 444, 444,
        444, 667, 444, 444, 444, 444, 444, 278, 278, 278, 278, 500, 500, 500, 500, 500, 500, 500, 549, 500, 500,
        500, 500, 500, 500, 500, 500, 556, 556
    ],
    [
        250, 333, 555, 500, 500, 1000, 833, 278, 333, 333, 500, 570, 250, 333, 250, 278, 500, 500, 500, 500, 500,
        500, 500, 500, 500, 500, 333, 333, 570, 570, 570, 500, 930, 722, 667, 722, 722, 667, 611, 778, 778, 389,
        500, 778, 667, 944, 722, 778, 611, 778, 722, 556, 667, 722, 722, 1000, 722, 722, 667, 333, 278, 333, 581,
        500, 333, 500, 556, 444, 556, 444, 333, 500, 556, 278, 333, 556, 278, 833, 556, 500, 556, 556, 444, 389,
        333, 556, 500, 722, 500, 500, 444, 394, 220, 394, 520, 500, 333, 500, 500, 1000, 500, 500, 333, 1000, 556,
        333, 1000, 667, 333, 333, 500, 500, 350, 500, 1000, 333, 1000, 389, 333, 722, 444, 722, 333, 500, 500, 500,
        500, 220, 500, 333, 747, 300, 500, 570, 747, 500, 400, 549, 300, 300, 333, 576, 540, 333, 333, 300, 330,
        500, 750, 750, 750, 500, 722, 722, 722, 722, 722, 722, 1000, 722, 667, 667, 667, 667, 389, 389, 389, 389,
        722, 722, 778, 778, 778, 778, 778, 570, 778, 722, 722, 722, 722, 722, 611, 556, 500, 500, 500, 500, 500,
        500, 722, 444, 444, 444, 444, 444, 278, 278, 278, 278, 500, 556, 500, 500, 500, 500, 500, 549, 500, 556,
        556, 556, 556, 500, 556, 500, 556, 556
    ],
    [
        250, 333, 420, 500, 500, 833, 778, 214, 333, 333, 500, 675, 250, 333, 250, 278, 500, 500, 500, 500, 500,
        500, 500, 500, 500, 500, 333, 333, 675, 675, 675, 500, 920, 611, 611, 667, 722, 611, 611, 722, 722, 333,
        444, 667, 556, 833, 667, 722, 611, 722, 611, 500, 556, 722, 611, 833, 611, 556, 556, 389, 278, 389, 422,
        500, 333, 500, 500, 444, 500, 444, 278, 500, 500, 278, 278, 444, 278, 722, 500, 500, 500, 500, 389, 389,
        278, 500, 444, 667, 444, 444, 389, 400, 275, 400, 541, 500, 333, 500, 556, 889, 500, 500, 333, 1000, 500,
        333, 944, 556, 333, 333, 556, 556, 350, 500, 889, 333, 980, 389, 333, 667, 389, 556, 389, 500, 500, 500,
        500, 275, 500, 333, 760, 276, 500, 675, 760, 500, 400, 549, 300, 300, 333, 576, 523, 250, 333, 300, 310,
        500, 750, 750, 750, 500, 611, 611, 611, 611, 611, 611, 889, 667, 611, 611, 611, 611, 333, 333, 333, 333,
        722, 667, 722, 722, 722, 722, 722, 675, 722, 722, 722, 722, 722, 556, 611, 500, 500, 500, 500, 500, 500,
        500, 667, 444, 444, 444, 444, 444, 278, 278, 278, 278, 500, 500, 500, 500, 500, 500, 500, 549, 500, 500,
        500, 500, 500, 444, 500, 444, 500, 500
    ],
    [
        250, 389, 555, 500, 500, 833, 778, 278, 333, 333, 500, 570, 250, 333, 250, 278, 500, 500, 500, 500, 500,
        500, 500, 500, 500, 500, 333, 333, 570, 570, 570, 500, 832, 667, 667, 667, 722, 667, 667, 722, 778, 389,
        500, 667, 611, 889, 722, 722, 611, 722, 667, 556, 611, 722, 667, 889, 667, 611, 611, 333, 278, 333, 570,
        500, 333, 500, 500, 444, 500, 444, 333, 500, 556, 278, 278, 500, 278, 778, 556, 500, 500, 500, 389, 389,
        278, 556, 444, 667, 500, 444, 389, 348, 220, 348, 570, 500, 333, 500, 500, 1000, 500, 500, 333, 1000, 556,
        333, 944, 611, 333, 333, 500, 500, 350, 500, 1000, 333, 1000, 389, 333, 722, 389, 611, 389, 500, 500, 500,
        500, 220, 500, 333, 747, 266, 500, 606, 747, 500, 400, 549, 300, 300, 333, 576, 500, 250, 333, 300, 300,
        500, 750, 750, 750, 500, 667, 667, 667, 667, 667, 667, 944, 667, 667, 667, 667, 667, 389, 389, 389, 389,
        722, 722, 722, 722, 722, 722, 722, 570, 722, 722, 722, 722, 722, 611, 611, 500, 500, 500, 500, 500, 500,
        500, 722, 444, 444, 444, 444, 444, 278, 278, 278, 278, 500, 556, 500, 500, 500, 500, 500, 549, 500, 556,
        556, 556, 556, 444, 500, 444, 556, 556
    ],
];

/// MacRomanEncoding, del código 128 al 255.
const MAC: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»…\u{A0}ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\0ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";

/// StandardEncoding, los códigos altos que no están vacíos.
const ESTANDAR: [(u8, char); 33] = [
    (0xA1, '¡'), (0xA2, '¢'), (0xA3, '£'), (0xA4, '⁄'), (0xA5, '¥'), (0xA6, 'ƒ'), (0xA7, '§'), (0xA8, '¤'), (0xA9, '\''), (0xAA, '“'), (0xAB, '«'),
    (0xAC, '‹'), (0xAD, '›'), (0xAE, 'ﬁ'), (0xAF, 'ﬂ'), (0xB1, '–'), (0xB2, '†'), (0xB3, '‡'), (0xB4, '·'), (0xB6, '¶'), (0xB7, '•'), (0xB8, '‚'),
    (0xB9, '„'), (0xBA, '”'), (0xBB, '»'), (0xBC, '…'), (0xBD, '‰'), (0xBF, '¿'), (0xD0, '—'), (0xE1, 'Æ'), (0xF1, 'æ'), (0xFA, 'œ'), (0xFB, 'ß'),
];

/// El carácter de un código en una de las codificaciones con nombre. Sin nombre, la estándar.
pub fn caracter(codificacion: &str, c: u8) -> Option<char> {
    match (codificacion, c) {
        ("WinAnsiEncoding", _) => crate::tipografia::winansi(c),
        ("MacRomanEncoding", 0x80..) => MAC.chars().nth(c as usize - 0x80).filter(|&c| c != '\0'),
        ("MacRomanEncoding", _) => (0x20..=0x7E).contains(&c).then_some(c as char),
        (_, 0x27) => Some('’'),
        (_, 0x60) => Some('‘'),
        (_, 0x20..=0x7E) => Some(c as char),
        _ => ESTANDAR.iter().find(|e| e.0 == c).map(|e| e.1),
    }
}

/// `ntilde` → ñ, `uni00F1` → ñ
pub fn por_nombre(nombre: &str) -> Option<char> {
    if let Some(i) = NOMBRES.split(' ').position(|n| n == nombre) {
        return LETRAS.chars().nth(i);
    }
    let hex = nombre.strip_prefix("uni").or_else(|| nombre.strip_prefix('u'))?;
    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
}

/// Lo que mide cada letra en una fuente estándar, o `None` si no es una de ellas.
pub fn anchos(nombre: &str) -> Option<impl Fn(char) -> Option<f64>> {
    let n = nombre.to_lowercase();
    let (negrita, cursiva) = (n.contains("bold"), n.contains("italic") || n.contains("oblique"));
    let tabla = if n.starts_with("helvetica") || n.starts_with("arial") {
        Some(negrita as usize)
    } else if n.starts_with("times") {
        Some(2 + negrita as usize + 2 * cursiva as usize)
    } else if n.starts_with("courier") {
        None
    } else {
        return None;
    };
    Some(move |c: char| {
        let c = match c {
            '\u{A0}' => ' ',
            '\u{AD}' => '-',
            c => c,
        };
        let i = LETRAS.chars().position(|x| x == c)?;
        Some(tabla.map_or(600.0, |t| ANCHOS[t][i] as f64))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tablas_del_mismo_largo() {
        assert_eq!((LETRAS.chars().count(), NOMBRES.split(' ').count(), MAC.chars().count()), (218, 218, 128));
    }

    #[test]
    fn codificaciones_y_nombres() {
        assert_eq!((caracter("WinAnsiEncoding", 0xF1), caracter("MacRomanEncoding", 0x96), caracter("", 0x27)), (Some('ñ'), Some('ñ'), Some('’')));
        assert_eq!((por_nombre("ccedilla"), por_nombre("uni20AC"), por_nombre("g12")), (Some('ç'), Some('€'), None));
    }

    #[test]
    fn medidas_conocidas() {
        let ancho = |f: &str, c| anchos(f).unwrap()(c);
        assert_eq!((ancho("Helvetica", 'A'), ancho("Times-Bold", 'm'), ancho("Courier", 'ñ')), (Some(667.0), Some(833.0), Some(600.0)));
        assert!(anchos("OpenSans").is_none());
    }
}
