//! The plan sheet as a one-page PDF, with its text encoding and font widths.

use super::*;

/// A text in the PDF's encoding, as it is written and measured. A symbol
/// the fonts lack is spelt out (`≥` as `>=`, `№` as `No.`) and a letter
/// they lack is written without its marks (`ș` as `s`, `ŵ` as `w`), so
/// only what has no such form (CJK, emoji) becomes "?" (audit 2026-11-21
/// HUNTIO-007).
pub(super) fn ansi(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        let b = win_ansi(c);
        if b != b'?' || c == '?' {
            out.push(b);
        } else if let Some(s) = spelt(c) {
            out.extend(s.chars().map(win_ansi));
        } else if let Some(base) = crate::nfc::base_letter(c) {
            out.push(win_ansi(base));
        } else {
            out.push(b'?');
        }
    }
    out
}

/// The spelling of a symbol users type that the sheet fonts lack, in
/// characters they have.
pub(super) fn spelt(c: char) -> Option<&'static str> {
    Some(match c {
        '≥' => ">=",
        '≤' => "<=",
        '≠' => "!=",
        '≈' | '∼' => "~",
        '№' => "No.",
        '✓' | '✔' => "OK",
        '✗' | '✘' => "x",
        '→' => "->",
        '←' => "<-",
        '↔' => "<->",
        '−' => "-",
        '∅' | '⌀' => "\u{d8}",
        '′' => "'",
        '″' => "\"",
        '∙' | '⋅' => "\u{b7}",
        'Ω' => "Ohm",
        '\u{a0}' | '\u{2009}' | '\u{202f}' => " ",
        _ => return None,
    })
}

/// Helvetica glyph widths (Adobe AFM, 1/1000 em) for ASCII 32-126.
pub(super) const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Letters of Czech, Slovak, Polish and Hungarian names that WinAnsi lacks:
/// the character, the plain letter it is measured as and its Adobe glyph
/// name. The PDF fonts carry them in codes 1.. through `/Differences`, so
/// "Dvořák" prints with its háček (MATH2-004).
pub(super) const EXTRA_LETTERS: [(char, u8, &str); 31] = [
    ('č', b'c', "ccaron"),
    ('Č', b'C', "Ccaron"),
    ('ď', b'd', "dcaron"),
    ('Ď', b'D', "Dcaron"),
    ('ě', b'e', "ecaron"),
    ('Ě', b'E', "Ecaron"),
    ('ľ', b'l', "lcaron"),
    ('Ľ', b'L', "Lcaron"),
    ('ĺ', b'l', "lacute"),
    ('Ĺ', b'L', "Lacute"),
    ('ň', b'n', "ncaron"),
    ('Ň', b'N', "Ncaron"),
    ('ř', b'r', "rcaron"),
    ('Ř', b'R', "Rcaron"),
    ('ť', b't', "tcaron"),
    ('Ť', b'T', "Tcaron"),
    ('ů', b'u', "uring"),
    ('Ů', b'U', "Uring"),
    ('ŕ', b'r', "racute"),
    ('Ŕ', b'R', "Racute"),
    ('ő', b'o', "ohungarumlaut"),
    ('Ő', b'O', "Ohungarumlaut"),
    ('ű', b'u', "uhungarumlaut"),
    ('Ű', b'U', "Uhungarumlaut"),
    ('ć', b'c', "cacute"),
    ('Ć', b'C', "Cacute"),
    ('ę', b'e', "eogonek"),
    ('Ę', b'E', "Eogonek"),
    ('ą', b'a', "aogonek"),
    ('Ą', b'A', "Aogonek"),
    ('ł', b'l', "lslash"),
];

/// A character in PDF's WinAnsiEncoding (cp1252) or, for the letters in
/// [`EXTRA_LETTERS`], its code 1.. in the fonts' `/Differences`; anything
/// else as "?".
pub(super) fn win_ansi(c: char) -> u8 {
    let u = c as u32;
    if (0x20..0x7f).contains(&u) || (0xa0..=0xff).contains(&u) {
        return u as u8;
    }
    if let Some(i) = EXTRA_LETTERS.iter().position(|e| e.0 == c) {
        return i as u8 + 1;
    }
    match c {
        '€' => 0x80,
        '‚' => 0x82,
        'ƒ' => 0x83,
        '„' => 0x84,
        '…' => 0x85,
        '†' => 0x86,
        '‡' => 0x87,
        'ˆ' => 0x88,
        '‰' => 0x89,
        'Š' => 0x8a,
        '‹' => 0x8b,
        'Œ' => 0x8c,
        'Ž' => 0x8e,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '˜' => 0x98,
        '™' => 0x99,
        'š' => 0x9a,
        '›' => 0x9b,
        'œ' => 0x9c,
        'ž' => 0x9e,
        'Ÿ' => 0x9f,
        '·' => 0xb7,
        'Σ' => b'S',
        // Letters of other languages without a code of their own: the plain letter.
        'ń' => b'n',
        'Ń' => b'N',
        'ś' => b's',
        'Ś' => b'S',
        'ź' | 'ż' => b'z',
        'Ź' | 'Ż' => b'Z',
        'Ł' => b'L',
        _ => b'?',
    }
}

/// The `/Differences` of the sheet fonts: codes 1.. take the glyphs of
/// [`EXTRA_LETTERS`].
pub(super) fn pdf_differences() -> String {
    let names: Vec<String> = EXTRA_LETTERS.iter().map(|e| format!("/{}", e.2)).collect();
    format!("[1 {}]", names.join(" "))
}

/// The plain ASCII form of a PDF text (for the document title, which the
/// PDF info dictionary keeps in a literal string).
pub(super) fn ascii_fold(text: &str) -> String {
    text.chars()
        .filter_map(|c| match EXTRA_LETTERS.iter().find(|e| e.0 == c) {
            Some(e) => Some(char::from(e.1)),
            None => Some(win_ansi(c))
                .filter(|b| (32..=126).contains(b) && !matches!(b, b'(' | b')' | b'\\'))
                .map(char::from),
        })
        .collect()
}

pub(super) fn text_width(text: &[u8], size: f64, bold: bool) -> f64 {
    let w: f64 = text
        .iter()
        .map(|&b| match b {
            32..=126 => f64::from(HELVETICA[usize::from(b - 32)]),
            // The accented letters measure as their plain letter.
            1..=31 => f64::from(HELVETICA[usize::from(EXTRA_LETTERS[usize::from(b) - 1].1 - 32)]),
            0x91 | 0x92 => 222.0,
            0x93 | 0x94 => 333.0,
            0x95 => 350.0,
            0xb2 => 333.0,
            0xb0 => 400.0,
            0xb7 => 278.0,
            _ => 556.0,
        })
        .sum();
    w * size / 1000.0 * if bold { 1.05 } else { 1.0 }
}

pub(super) fn rgb(hex: &str) -> String {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let c = |s: u32| format!("{:.3}", f64::from((v >> s) & 0xff) / 255.0);
    format!("{} {} {}", c(16), c(8), c(0))
}

/// The sheet as a one-page PDF (vector, Helvetica; no fonts embedded).
pub fn sheet_pdf(shapes: &[Shape], title: &str) -> Vec<u8> {
    let f = |v: f64| format!("{:.2}", v);
    let mut c = String::new();
    for sh in shapes {
        match sh {
            Shape::Line {
                a,
                b,
                color,
                width,
                dashed,
            } => {
                let dash = if *dashed { "[3 2] 0 d" } else { "[] 0 d" };
                let _ = writeln!(
                    c,
                    "{} RG {} w 1 J {dash} {} {} m {} {} l S",
                    rgb(color),
                    f(*width),
                    f(a[0]),
                    f(PAGE_H - a[1]),
                    f(b[0]),
                    f(PAGE_H - b[1])
                );
            }
            Shape::Text {
                at,
                angle,
                size,
                color,
                bold,
                anchor,
                text,
            } => {
                let bytes = ansi(text);
                let w = text_width(&bytes, *size, *bold) * anchor;
                let r = angle.to_radians();
                let (cs, sn) = (r.cos(), r.sin());
                let (x, y) = (at[0] - w * cs, PAGE_H - at[1] - w * sn);
                let mut lit = String::new();
                for b in bytes {
                    match b {
                        b'(' | b')' | b'\\' => {
                            lit.push('\\');
                            lit.push(b as char);
                        }
                        32..=126 => lit.push(b as char),
                        _ => {
                            let _ = write!(lit, "\\{:03o}", b);
                        }
                    }
                }
                let font = if *bold { "F2" } else { "F1" };
                let _ = writeln!(
                    c,
                    "BT {} rg /{font} {} Tf {:.4} {:.4} {:.4} {:.4} {} {} Tm ({lit}) Tj ET",
                    rgb(color),
                    f(*size),
                    cs,
                    sn,
                    -sn,
                    cs,
                    f(x),
                    f(y)
                );
            }
        }
    }
    let title = ascii_fold(title);
    let enc = format!(
        "/Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences {} >>",
        pdf_differences()
    );
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>",
            f(PAGE_W),
            f(PAGE_H)
        ),
        format!("<< /Length {} >>\nstream\n{c}endstream", c.len()),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica {enc} >>"),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold {enc} >>"),
        format!("<< /Title ({title}) /Producer (Tectora) >>"),
    ];
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for o in offsets {
        let _ = writeln!(tail, "{o:010} 00000 n ");
    }
    let _ = write!(
        tail,
        "trailer\n<< /Size {} /Root 1 0 R /Info 7 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.extend_from_slice(tail.as_bytes());
    out
}
