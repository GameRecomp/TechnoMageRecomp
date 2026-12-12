// SPDX-License-Identifier: MIT
//! The unofficial Czech translation's text files as the game can read them (`rc-convert`'s
//! `technomage_cs` on where they come from). The files stay as their author made them; what is
//! wrong with them is put right here, in memory, while the game reads them:
//!
//! - `Vulcano.dlg` was saved as UTF-8, which the game reads as Windows-1252: a stray sign before
//!   each no-break space (the author knew the fault: "signs that have nothing to do with the
//!   text").
//! - No-break spaces (0xA0, and 0xFF, MS-DOS's) are no signs of the game's fonts, which left odd
//!   gaps ("the letters oddly apart"): plain spaces. So are the typographic dashes and quotes.
//! - The head of every file still has the English file's size and count. The game reads by them:
//!   of `globals.dlg`, longer than the English one, the end was cut off.
//! - `Canyon.dlg` lacks a text the English one has, and the options' "off" has the English word
//!   behind it.

/// Texts the translation lacks, has wrong or too long for their place (the input page's, beside
/// its second column and our tabs), by file (lower case) and key.
const TEXTS: [(&str, &[u8], &[u8]); 4] = [
    (
        "canyon.dlg",
        b"TM_BROKENDOOR",
        b"%GL_MELVIN Tyhle dvere urcite nepujdou otevrit.",
    ),
    ("globals.dlg", b"OPT_OFF", b"Vypnuto"),
    ("globals.dlg", b"KFG_MOUSEWALK", b"Chozeni mysi"),
    ("globals.dlg", b"KFG_MWHEEL", b"Kolecko otaci kamerou"),
];

/// A text in signs the game's fonts have.
fn mend_text(t: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        let (n, sign): (usize, &[u8]) = match &t[i..] {
            // In UTF-8: the no-break space, the dash.
            [0xc2, 0xa0, ..] => (2, b" "),
            [0xe2, 0x80, 0x93 | 0x94, ..] => (3, b"-"),
            [0xa0 | 0xff, ..] => (1, b" "),
            [0x96 | 0x97, ..] => (1, b"-"),
            [0x84 | 0x93 | 0x94, ..] => (1, b"\""),
            // Two letters left with their accents (the rest of the translation has none).
            [0x9a, ..] => (1, b"s"),
            [0xed, ..] => (1, b"i"),
            [b, ..] => (1, std::slice::from_ref(b)),
            [] => break,
        };
        out.extend_from_slice(sign);
        i += n;
    }
    out
}

/// The text file `name` with the bytes `data` (a head: the size and the count of what follows;
/// keys and texts, each ended by a NUL) put right; `None` for another file.
pub fn mend_file(name: &str, data: &[u8]) -> Option<Vec<u8>> {
    let name = name.to_ascii_lowercase();
    if !name.ends_with(".dlg") || data.len() < 8 {
        return None;
    }
    let mut parts = data[8..].split(|&b| b == 0);
    let mut pairs: Vec<(&[u8], Vec<u8>)> = Vec::new();
    while let (Some(key), Some(text)) = (parts.next(), parts.next()) {
        pairs.push((key, mend_text(text)));
    }
    for (_, key, text) in TEXTS.iter().filter(|t| t.0 == name) {
        match pairs.iter_mut().find(|p| p.0 == *key) {
            Some(p) => p.1 = text.to_vec(),
            None => pairs.push((key, text.to_vec())),
        }
    }
    let mut body = Vec::with_capacity(data.len() + 64);
    for (key, text) in &pairs {
        body.extend_from_slice(key);
        body.push(0);
        body.extend_from_slice(text);
        body.push(0);
    }
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&(pairs.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_put_right() {
        // The head of another file, a text in UTF-8, the line end the author's editor left.
        let mut f = vec![99, 0, 0, 0, 77, 0, 0, 0];
        f.extend_from_slice(b"A\0k\xc2\xa0mestu \xe2\x80\x93 ne\0B\0s\xffvodou\xa0\x84x\x93\0\r\n");
        let m = mend_file("Vulcano.dlg", &f).expect("a text file");
        let body = b"A\0k mestu - ne\0B\0s vodou \"x\"\0";
        assert_eq!(m[..4], (body.len() as u32).to_le_bytes());
        assert_eq!(m[4..8], 2u32.to_le_bytes());
        assert_eq!(m[8..], body[..]);
        // Once more: nothing more to do.
        assert_eq!(mend_file("Vulcano.dlg", &m).as_deref(), Some(&m[..]));
        assert_eq!(mend_file("TechnoMage.exe", &f), None);
    }

    #[test]
    fn texts_missing_or_wrong() {
        let file = |body: &[u8]| [&[0u8; 8][..], body].concat();
        let m = mend_file("CANYON.DLG", &file(b"A\0a\0")).unwrap();
        assert_eq!(m[4], 2);
        assert!(m.ends_with(b"TM_BROKENDOOR\0%GL_MELVIN Tyhle dvere urcite nepujdou otevrit.\0"));
        let m = mend_file("globals.dlg", &file(b"OPT_OFF\0VypnutoOff\0")).unwrap();
        assert!(m[8..].starts_with(b"OPT_OFF\0Vypnuto\0"));
        // The signs of the texts are those of the game's fonts.
        assert!(TEXTS.iter().all(|t| t.2.is_ascii()));
    }
}
