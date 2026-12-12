// SPDX-License-Identifier: MIT
//! TechnoMage in Czech: the unofficial translation by Ondřej Regal (Corvus), version 1.0, as a
//! language of the PC game. No release has Czech. The translation replaces the nine text files of
//! the English one (`Txt/Eng/*.dlg`); the speech, the pictures and the program stay the English
//! release's.
//!
//! It is archived as a zip with a Windows installer, whose files are bzip2 streams behind its
//! program (the first is the installer's picture, then the texts in the order of [`NAMES`]) and
//! whose texts (the author's notes and terms among them) are a zlib stream. The converter page
//! cannot read the archived zip (no CORS), so `tools/build-web` publishes a pack beside the page
//! ([`pack`]): the nine files **as they are** and the author's notes and terms. The author does
//! not allow the files to be changed without asking. What is wrong with them (an encoding the
//! game cannot read, a missing text) is put right by the program while it reads them
//! (`games/technomage/src/czech.rs`), not here.

use std::io::SeekFrom;

use rc_media::zip::Zip;
use rc_media::{Archive, ReadSeek};

use crate::Error;
use crate::converted::Converted;
use crate::zip::ZipWriter;

/// The language's code.
const CODE: &str = "cs";
/// The texts' folder (the English release's, whose place they take).
const FOLDER: &str = "Txt/Eng/";
/// The text files, in the installer's order.
const NAMES: [&str; 9] = [
    "Canyon.dlg",
    "dreamer.dlg",
    "forest.dlg",
    "globals.dlg",
    "Ruins.dlg",
    "steamer.dlg",
    "thehive.dlg",
    "Tower.dlg",
    "Vulcano.dlg",
];
/// The installer in the archived zip.
const INSTALLER: &str = "Technomage_CZ.exe";
/// The author's notes and terms, in the pack and in the game's folder.
const NOTES: &str = "cestina.txt";

/// The names of a zip's files; none if it is not one.
fn zip_names(r: &mut dyn ReadSeek) -> Vec<String> {
    let mut tag = [0u8; 4];
    let is_zip = r.seek(SeekFrom::Start(0)).is_ok()
        && r.read_exact(&mut tag).is_ok()
        && &tag == b"PK\x03\x04";
    let names = if is_zip {
        Zip::from_reader(&mut *r).map_or_else(
            |_| Vec::new(),
            |z| z.entries().iter().map(|e| e.path.clone()).collect(),
        )
    } else {
        Vec::new()
    };
    let _ = r.seek(SeekFrom::Start(0));
    names
}

/// Whether `r` is the translation: the archived zip or the pack.
pub fn is_translation(r: &mut dyn ReadSeek) -> bool {
    let names = zip_names(r);
    names.iter().any(|n| n.eq_ignore_ascii_case(INSTALLER)) || names.iter().any(|n| n == NOTES)
}

/// The translation's files out of the archived zip or the pack: the nine texts, unchanged, and the
/// author's notes and terms.
fn files(reader: Box<dyn ReadSeek>) -> Result<Vec<(String, Vec<u8>)>, Error> {
    let mut zip = Zip::from_reader(reader).map_err(|e| e.to_string())?;
    let names: Vec<String> = zip.entries().iter().map(|e| e.path.clone()).collect();
    if let Some(k) = names.iter().position(|n| n.eq_ignore_ascii_case(INSTALLER)) {
        return from_installer(&zip.read_entry(k).map_err(|e| e.to_string())?);
    }
    let mut out = Vec::new();
    for want in NAMES
        .iter()
        .map(|n| format!("{FOLDER}{n}"))
        .chain([NOTES.to_string()])
    {
        let k = names
            .iter()
            .position(|n| *n == want)
            .ok_or_else(|| format!("the Czech translation's pack lacks {want}"))?;
        out.push((want, zip.read_entry(k).map_err(|e| e.to_string())?));
    }
    Ok(out)
}

/// The files out of the installer.
fn from_installer(exe: &[u8]) -> Result<Vec<(String, Vec<u8>)>, Error> {
    let mut streams = Vec::new();
    let mut at = 0;
    while let Some(k) = find(&exe[at..], b"BZh") {
        at += k;
        match rc_media::bzip2::decompress(&exe[at..]) {
            Ok((data, used)) => {
                streams.push(data);
                at += used;
            }
            Err(_) => at += 3,
        }
    }
    // The picture, then the texts.
    let texts: Vec<Vec<u8>> = streams.into_iter().skip(1).collect();
    if texts.len() != NAMES.len() || texts.iter().any(|t| t.len() < 1000) {
        return Err(format!(
            "{INSTALLER}: {} texts instead of {}",
            texts.len(),
            NAMES.len()
        ));
    }
    let mut out: Vec<(String, Vec<u8>)> = NAMES
        .iter()
        .map(|n| format!("{FOLDER}{n}"))
        .zip(texts)
        .collect();
    out.push((NOTES.into(), notes(exe)?.into_bytes()));
    Ok(out)
}

fn find(data: &[u8], what: &[u8]) -> Option<usize> {
    data.windows(what.len()).position(|w| w == what)
}

/// The author's notes and terms out of the installer's texts, below a line on what this is.
fn notes(exe: &[u8]) -> Result<String, Error> {
    let mut at = 0;
    while let Some(k) = find(&exe[at..], b"x\xda") {
        at += k + 2;
        let text = match miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
            &exe[at - 2..],
            1 << 20,
        ) {
            Ok(t) => t,
            Err(_) => continue,
        };
        // From a text's first words to the NUL or the control byte that ends it.
        let part = |from: &[u8]| -> Option<String> {
            let t = &text[find(&text, from)?..];
            let n = t
                .iter()
                .position(|&b| b < 32 && !matches!(b, b'\r' | b'\n' | b'\t'))
                .unwrap_or(t.len());
            let s: String = t[..n].iter().map(|&b| char::from(b)).collect();
            Some(s.replace("\r\n", "\n").trim().to_string())
        };
        if let (Some(words), Some(terms)) = (part(b"****** Prosim"), part(b"1 - Obsah")) {
            return Ok(format!(
                "Čeština do hry TechnoMage: Return of Eternity, verze 1.0 (neoficiální překlad)\n\
                 Autor: Ondřej Regal – Corvus\n\
                 https://www.abcgames.cz/?p=preklady_zobraz&id=3911\n\n\
                 Unofficial Czech translation of TechnoMage: Return of Eternity, version 1.0, by\n\
                 Ondřej Regal (Corvus). The texts are his, unchanged. His notes and terms:\n\n\
                 {words}\n\n{terms}\n"
            ));
        }
    }
    Err(format!("{INSTALLER}: the author's notes are missing"))
}

/// Open the translation (the variant of one of the manifests `ms` in Czech with a base release).
pub fn open(reader: Box<dyn ReadSeek>, ms: &[rc_manifest::Manifest]) -> Result<Converted, Error> {
    let v = ms
        .iter()
        .flat_map(|m| &m.variants)
        .find(|v| v.base.is_some() && v.language == CODE)
        .ok_or("no game with a Czech translation")?;
    Ok(Converted {
        language: v.language.clone(),
        variant: v.id.clone(),
        base: v.base.clone().unwrap_or_default(),
        files: files(reader)?,
    })
}

/// The pack the converter page downloads, from the archived zip: the same bytes every time.
pub fn pack(reader: Box<dyn ReadSeek>) -> Result<Vec<u8>, Error> {
    let mut w = ZipWriter::new(Vec::new());
    for (path, data) in files(reader)? {
        w.file(&path, 0o644, &data).map_err(|e| e.to_string())?;
    }
    w.finish().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn a_pack_is_the_translation_and_another_zip_is_not() {
        let mut w = ZipWriter::new(Vec::new());
        for n in NAMES {
            w.file(&format!("{FOLDER}{n}"), 0o644, n.as_bytes())
                .unwrap();
        }
        w.file(NOTES, 0o644, b"notes").unwrap();
        let zip = w.finish().unwrap();
        assert!(is_translation(&mut Cursor::new(zip.clone())));
        let f = files(Box::new(Cursor::new(zip.clone()))).unwrap();
        assert_eq!(f.len(), 10);
        assert_eq!(
            f[8],
            ("Txt/Eng/Vulcano.dlg".into(), b"Vulcano.dlg".to_vec())
        );
        // A pack of a pack is the same pack.
        assert_eq!(pack(Box::new(Cursor::new(zip.clone()))).unwrap(), zip);

        let mut w = ZipWriter::new(Vec::new());
        w.file("readme.txt", 0o644, b"x").unwrap();
        assert!(!is_translation(&mut Cursor::new(w.finish().unwrap())));
        assert!(!is_translation(&mut Cursor::new(b"MComprHD".to_vec())));
    }
}
