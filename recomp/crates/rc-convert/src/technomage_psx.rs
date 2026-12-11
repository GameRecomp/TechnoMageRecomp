// SPDX-License-Identifier: MIT
//! TechnoMage's PlayStation disc as a language of the PC game (the Dutch one, SLES-03245, which
//! no PC release has): its texts and its speech in the PC's formats, for a package of the PC game
//! (`install::Multi`, below `lang/<language>/`). The program, the pictures and the rest come from
//! the PC release the variant names as its base (the manifest's `base`).
//!
//! The disc (a CHD or a raw `.bin`, Mode 2 with 2352-byte sectors) keeps the PC's texts as they
//! are (`TXT/<folder>/*.DLG`: a header and pairs of key and text, Windows-1252). Its speech is a
//! world's lines in `XA/<world>.XA`, interleaved XA audio in 32 channels (sector by sector, Form 2,
//! ADPCM of 4 bits at 18 900 Hz, mono), with `XA/<world>.CUE` beside it: a count (u32), then per
//! line 40 bytes: its name (`<key>`, NUL, `XA`), its channel (byte 31), its first sector in the
//! file and the sectors it spans (u32 each); a line is its channel's sectors within that span, up
//! to the one marked as a record's end.
//!
//! The PC's speech (`SPC\<world>.PCK`, which the game opens per line, docs/RESEARCH.md): a count
//! (u32), per line 40 bytes (the name: `<key>`, NUL, `WAV`; the line's offset from the end of this
//! directory and its length, u32 each), then the lines, each a WAV file (Microsoft IMA ADPCM, mono,
//! blocks of 512 bytes) with every byte XORed with 0xAA plus its position (mod 256), as the game
//! undoes it. The lines here keep the disc's 18 900 Hz.

use std::cell::RefCell;
use std::io::{Read, Seek, SeekFrom};
use std::rc::Rc;

use rc_media::chd::Chd;
use rc_media::iso::Iso;
use rc_media::{Archive, ReadSeek};

use crate::Error;

const RAW: u64 = 2352;
/// The disc's speech rate (XA, coding byte 0x04: 18 900 Hz, mono, 4 bits).
const RATE: u32 = 18_900;
/// IMA ADPCM blocks as the PC's speech has them.
const BLOCK: usize = 512;
const SAMPLES_PER_BLOCK: usize = 1 + (BLOCK - 4) * 2;

/// The disc's raw sectors: a CHD's, or a raw image's.
enum Sectors {
    Chd(Box<Chd>),
    Raw(Box<dyn ReadSeek>),
}

impl Sectors {
    fn sector(&mut self, lba: u64) -> Result<[u8; RAW as usize], Error> {
        match self {
            Sectors::Chd(c) => c.sector(lba).map_err(|e| e.to_string()),
            Sectors::Raw(r) => {
                let mut s = [0u8; RAW as usize];
                r.seek(SeekFrom::Start(lba * RAW))
                    .and_then(|_| r.read_exact(&mut s))
                    .map_err(|e| e.to_string())?;
                Ok(s)
            }
        }
    }

    fn count(&mut self) -> u64 {
        match self {
            Sectors::Chd(c) => c.sectors(),
            Sectors::Raw(r) => r.seek(SeekFrom::End(0)).map_or(0, |n| n / RAW),
        }
    }
}

/// The disc's user data (Mode 2 Form 1, from byte 24) as cooked sectors, for the ISO reader.
struct Cooked {
    disc: Rc<RefCell<Sectors>>,
    pos: u64,
    len: u64,
}

impl Read for Cooked {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let within = (self.pos % 2048) as usize;
        let s = self
            .disc
            .borrow_mut()
            .sector(self.pos / 2048)
            .map_err(std::io::Error::other)?;
        let n = buf.len().min(2048 - within);
        buf[..n].copy_from_slice(&s[24 + within..24 + within + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Cooked {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let p = match to {
            SeekFrom::Start(p) => i128::from(p),
            SeekFrom::End(d) => i128::from(self.len) + i128::from(d),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
        };
        if p < 0 {
            return Err(std::io::Error::other("seek before the start"));
        }
        self.pos = p as u64;
        Ok(self.pos)
    }
}

/// A language from the PlayStation disc: its files for the PC game, made when it is opened.
pub struct PsxLanguage {
    pub language: String,
    /// The variant (the manifest's) and the release it runs on.
    pub variant: String,
    pub base: String,
    /// The files, as below the install (`Txt/NL/…`, `cd/Spc/…`, `techmage.cfg`).
    pub files: Vec<(String, Vec<u8>)>,
}

/// The game's folder and number of a language (its `LANGUAGE=`), by its code: the PC program's
/// table (docs/RESEARCH.md).
fn game_language(code: &str) -> Option<(&'static str, u32)> {
    match code {
        "nl" => Some(("NL", 5)),
        _ => None,
    }
}

impl PsxLanguage {
    /// Whether `r` is a CHD (the archived PlayStation disc's form).
    pub fn is_disc(r: &mut dyn ReadSeek) -> bool {
        Chd::is_chd(r)
    }

    /// Open the disc in `reader` (a variant of one of the manifests `ms` with a base release,
    /// recognised by its volume name), and make its files: the texts, the speech, the language
    /// setting. `progress(done, total)` hears the worlds' speech converted.
    pub fn open(
        reader: Box<dyn ReadSeek>,
        ms: &[rc_manifest::Manifest],
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<PsxLanguage, Error> {
        let mut reader = reader;
        let sectors = if Chd::is_chd(&mut *reader) {
            Sectors::Chd(Box::new(Chd::open(reader).map_err(|e| e.to_string())?))
        } else {
            Sectors::Raw(reader)
        };
        let disc = Rc::new(RefCell::new(sectors));
        let len = disc.borrow_mut().count() * 2048;
        let mut iso = Iso::from_reader(Box::new(Cooked {
            disc: disc.clone(),
            pos: 0,
            len,
        }))
        .map_err(|e| format!("the PlayStation disc: {e}"))?;
        let volume = iso.volume_id().to_string();
        let v = ms
            .iter()
            .flat_map(|m| &m.variants)
            .find(|v| v.base.is_some() && v.disc_id.as_deref() == Some(volume.as_str()))
            .ok_or_else(|| format!("{volume}: not a PlayStation disc the converter knows"))?;
        let (folder, number) = game_language(&v.language)
            .ok_or_else(|| format!("{}: a language the game has no folder for", v.language))?;
        let entries: Vec<String> = iso.entries().iter().map(|e| e.path.clone()).collect();
        let mut files = Vec::new();
        // The texts, as they are.
        let txt = format!("TXT/{folder}/");
        for (i, path) in entries.iter().enumerate() {
            if path.to_ascii_uppercase().starts_with(&txt) {
                let data = iso.read_entry(i).map_err(|e| e.to_string())?;
                let name = &path[txt.len()..];
                files.push((format!("Txt/{folder}/{name}"), data));
            }
        }
        if files.is_empty() {
            return Err(format!("{volume}: no texts in TXT/{folder}"));
        }
        // The speech: each world's lines (the music's stream has no lines).
        let cues: Vec<(usize, String)> = entries
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let up = p.to_ascii_uppercase();
                let world = up.strip_prefix("XA/")?.strip_suffix(".CUE")?.to_string();
                (world != "MUSIC").then_some((i, world))
            })
            .collect();
        for (k, (cue_index, world)) in cues.iter().enumerate() {
            progress(k, cues.len());
            let cue = iso.read_entry(*cue_index).map_err(|e| e.to_string())?;
            let xa = entries
                .iter()
                .position(|p| p.eq_ignore_ascii_case(&format!("XA/{world}.XA")))
                .ok_or_else(|| format!("{volume}: no XA/{world}.XA"))?;
            // The stream read once, in order (its lines take every 32nd sector of a span).
            let (first, bytes) = iso.extent(xa);
            let count = bytes / 2048;
            let mut stream = Vec::with_capacity((count * RAW) as usize);
            for lba in first / 2048..first / 2048 + count {
                stream.extend_from_slice(&disc.borrow_mut().sector(lba)?);
            }
            let pck = speech(&cue, |lba| {
                let at = (lba * RAW) as usize;
                stream
                    .get(at..at + RAW as usize)
                    .map(|s| s.try_into().expect("a sector"))
                    .ok_or_else(|| format!("{world}: a line past its stream"))
            })?;
            files.push((format!("cd/Spc/{}.PCK", world.to_ascii_lowercase()), pck));
        }
        progress(cues.len(), cues.len());
        files.push((
            "techmage.cfg".into(),
            format!("LANGUAGE = {number};\r\n").into_bytes(),
        ));
        Ok(PsxLanguage {
            language: v.language.clone(),
            variant: v.id.clone(),
            base: v.base.clone().unwrap_or_default(),
            files,
        })
    }
}

/// A world's speech file (PCK) from its cue and its XA stream's sectors (by number in the file).
fn speech(
    cue: &[u8],
    mut sector: impl FnMut(u64) -> Result<[u8; RAW as usize], Error>,
) -> Result<Vec<u8>, Error> {
    let count = u32_at(cue, 0)? as usize;
    let mut lines = Vec::with_capacity(count);
    for i in 0..count {
        let e = cue
            .get(4 + i * 40..4 + (i + 1) * 40)
            .ok_or("a cue shorter than its count")?;
        let name: Vec<u8> = e[..31].iter().take_while(|&&b| b != 0).copied().collect();
        let (channel, start, span) = (e[31], u32_at(e, 32)?, u32_at(e, 36)?);
        let mut pcm = Vec::new();
        let mut state = (0i32, 0i32);
        for s in u64::from(start)..u64::from(start) + u64::from(span) {
            let raw = sector(s)?;
            let (file_channel, submode, coding) = (raw[17], raw[18], raw[19]);
            // This line's channel, audio, ADPCM of 4 bits at 18 900 Hz mono.
            if file_channel != channel || submode & 0x04 == 0 {
                continue;
            }
            if coding != 0x04 {
                return Err(format!(
                    "{}: XA coding {coding:#x} (only 18 900 Hz mono)",
                    String::from_utf8_lossy(&name)
                ));
            }
            xa_sector(&raw[24..24 + 2304], &mut state, &mut pcm);
            if submode & 0x80 != 0 {
                break;
            }
        }
        lines.push((name, wav(&pcm)));
    }
    // The PC's directory, by name (the game looks a line up by its name).
    lines.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    out.extend_from_slice(&(lines.len() as u32).to_le_bytes());
    let mut at = 0u32;
    for (name, data) in &lines {
        let mut entry = [0u8; 40];
        let n = name.len().min(28);
        entry[..n].copy_from_slice(&name[..n]);
        entry[n + 1..n + 4].copy_from_slice(b"WAV");
        entry[32..36].copy_from_slice(&at.to_le_bytes());
        entry[36..40].copy_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&entry);
        at += data.len() as u32;
    }
    for (_, data) in &lines {
        out.extend(
            data.iter()
                .enumerate()
                .map(|(i, &b)| b ^ (0xaa_u8.wrapping_add(i as u8))),
        );
    }
    Ok(out)
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, Error> {
    b.get(at..at + 4)
        .map(|v| u32::from_le_bytes(v.try_into().expect("4 bytes")))
        .ok_or_else(|| "a cue shorter than its entries".into())
}

/// XA ADPCM's filters.
const K0: [i32; 5] = [0, 60, 115, 98, 122];
const K1: [i32; 5] = [0, 0, -52, -55, -60];

/// One XA sector's 18 sound groups (4 bits, mono: 8 units of 28 samples each) into `out`.
fn xa_sector(data: &[u8], state: &mut (i32, i32), out: &mut Vec<i16>) {
    let (mut s1, mut s2) = *state;
    for group in data.as_chunks::<128>().0.iter().take(18) {
        for unit in 0..8 {
            let param = group[4 + unit];
            let shift = u32::from(param & 15).min(12);
            let filter = usize::from(param >> 4).min(4);
            for j in 0..28 {
                let byte = group[16 + j * 4 + unit / 2];
                let nibble = if unit & 1 == 1 { byte >> 4 } else { byte & 15 };
                let n = i32::from(((nibble << 4) as i8) >> 4);
                let mut v = (n << 12) >> shift;
                v += (s1 * K0[filter] + s2 * K1[filter] + 32) >> 6;
                let v = v.clamp(-32768, 32767);
                out.push(v as i16);
                s2 = s1;
                s1 = v;
            }
        }
    }
    *state = (s1, s2);
}

const IMA_STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];
const IMA_INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// One sample as IMA ADPCM, the predictor and step index carried on.
fn ima_nibble(sample: i16, predictor: &mut i32, index: &mut i32) -> u8 {
    let step = IMA_STEPS[*index as usize];
    let mut diff = i32::from(sample) - *predictor;
    let mut nibble = 0u8;
    if diff < 0 {
        nibble = 8;
        diff = -diff;
    }
    let mut delta = step >> 3;
    if diff >= step {
        nibble |= 4;
        diff -= step;
        delta += step;
    }
    if diff >= step >> 1 {
        nibble |= 2;
        diff -= step >> 1;
        delta += step >> 1;
    }
    if diff >= step >> 2 {
        nibble |= 1;
        delta += step >> 2;
    }
    *predictor = if nibble & 8 != 0 {
        *predictor - delta
    } else {
        *predictor + delta
    }
    .clamp(-32768, 32767);
    *index = (*index + IMA_INDEX[usize::from(nibble & 7)]).clamp(0, 88);
    nibble
}

/// Samples as a WAV file in Microsoft IMA ADPCM (mono, the PC speech's blocks), with its `fact`.
fn wav(pcm: &[i16]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut index = 0i32;
    for block in pcm.chunks(SAMPLES_PER_BLOCK) {
        let mut predictor = i32::from(block[0]);
        data.extend_from_slice(&block[0].to_le_bytes());
        data.push(index as u8);
        data.push(0);
        let mut nibbles = block[1..]
            .iter()
            .map(|&s| ima_nibble(s, &mut predictor, &mut index))
            .collect::<Vec<u8>>();
        nibbles.resize(SAMPLES_PER_BLOCK - 1, 0);
        data.extend(
            nibbles
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| p[0] | (p[1] << 4)),
        );
    }
    let avg = RATE * BLOCK as u32 / SAMPLES_PER_BLOCK as u32;
    let mut w = Vec::with_capacity(60 + data.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&((52 + data.len()) as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&20u32.to_le_bytes());
    w.extend_from_slice(&0x11u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&RATE.to_le_bytes());
    w.extend_from_slice(&avg.to_le_bytes());
    w.extend_from_slice(&(BLOCK as u16).to_le_bytes());
    w.extend_from_slice(&4u16.to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&(SAMPLES_PER_BLOCK as u16).to_le_bytes());
    w.extend_from_slice(b"fact");
    w.extend_from_slice(&4u32.to_le_bytes());
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(data.len() as u32).to_le_bytes());
    w.extend_from_slice(&data);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IMA ADPCM decoded as Microsoft's (the HLE's) decoder does: for the round trip.
    fn ima_decode(block: &[u8]) -> Vec<i16> {
        let mut p = i32::from(i16::from_le_bytes([block[0], block[1]]));
        let mut index = i32::from(block[2]);
        let mut out = vec![p as i16];
        for &b in &block[4..] {
            for nibble in [b & 15, b >> 4] {
                let step = IMA_STEPS[index as usize];
                let mut diff = step >> 3;
                if nibble & 4 != 0 {
                    diff += step;
                }
                if nibble & 2 != 0 {
                    diff += step >> 1;
                }
                if nibble & 1 != 0 {
                    diff += step >> 2;
                }
                p = if nibble & 8 != 0 { p - diff } else { p + diff }.clamp(-32768, 32767);
                index = (index + IMA_INDEX[usize::from(nibble & 7)]).clamp(0, 88);
                out.push(p as i16);
            }
        }
        out
    }

    #[test]
    fn ima_adpcm_follows_a_tone() {
        let tone: Vec<i16> = (0..3000)
            .map(|i| ((i as f32 * 0.05).sin() * 12000.0) as i16)
            .collect();
        let w = wav(&tone);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize + 8,
            w.len()
        );
        let data = &w[60..];
        assert_eq!(data.len() % BLOCK, 0);
        let back: Vec<i16> = data.chunks(BLOCK).flat_map(ima_decode).collect();
        // A clean tone through 4 bits: well above 20 dB (the start, where the step grows from
        // its smallest, included).
        let (signal, noise) = tone.iter().zip(&back).fold((0f64, 0f64), |(s, n), (a, b)| {
            let (a, b) = (f64::from(*a), f64::from(*b));
            (s + a * a, n + (a - b) * (a - b))
        });
        let snr = 10.0 * (signal / noise).log10();
        assert!(snr > 20.0, "signal to noise {snr:.1} dB");
    }

    /// A sector of one group of silence in unit 0 decodes to zeros; a constant nibble with the
    /// first filter rises.
    #[test]
    fn xa_adpcm_decodes() {
        let mut data = vec![0u8; 2304];
        let mut out = Vec::new();
        let mut st = (0, 0);
        xa_sector(&data, &mut st, &mut out);
        assert_eq!(out.len(), 18 * 8 * 28);
        assert!(out.iter().all(|&s| s == 0));
        // Unit 0 of group 0: shift 8, filter 1, every nibble 1 → 16 then accumulating.
        data[4] = 0x18;
        for j in 0..28 {
            data[16 + j * 4] = 0x01;
        }
        out.clear();
        st = (0, 0);
        xa_sector(&data, &mut st, &mut out);
        assert_eq!(out[0], 16);
        assert!(out[27] > out[1]);
    }

    #[test]
    fn a_speech_file_is_the_pcs_layout() {
        // Two lines in channels 0 and 1, one sector each, both ending their record.
        let mut cue = vec![0u8; 4 + 80];
        cue[..4].copy_from_slice(&2u32.to_le_bytes());
        for (i, name) in [&b"!B_LINE"[..], b"!A_LINE"].iter().enumerate() {
            let e = &mut cue[4 + i * 40..4 + (i + 1) * 40];
            e[..name.len()].copy_from_slice(name);
            e[name.len() + 1..name.len() + 3].copy_from_slice(b"XA");
            e[31] = i as u8;
            e[32..36].copy_from_slice(&0u32.to_le_bytes());
            e[36..40].copy_from_slice(&2u32.to_le_bytes());
        }
        let pck = speech(&cue, |lba| {
            let mut s = [0u8; RAW as usize];
            s[17] = lba as u8; // channel
            s[18] = 0x64 | 0x80;
            s[19] = 0x04;
            Ok(s)
        })
        .unwrap();
        assert_eq!(u32::from_le_bytes(pck[..4].try_into().unwrap()), 2);
        // Sorted by name, `WAV` after the name, the first line at 0.
        assert_eq!(&pck[4..11], b"!A_LINE");
        assert_eq!(&pck[12..15], b"WAV");
        assert_eq!(u32::from_le_bytes(pck[36..40].try_into().unwrap()), 0);
        let len = u32::from_le_bytes(pck[40..44].try_into().unwrap()) as usize;
        let first = &pck[4 + 80..4 + 80 + len];
        let plain: Vec<u8> = first
            .iter()
            .enumerate()
            .map(|(i, &b)| b ^ 0xaa_u8.wrapping_add(i as u8))
            .collect();
        assert_eq!(&plain[..4], b"RIFF");
        assert_eq!(&plain[8..12], b"WAVE");
    }
}

/// `RC_PSX_DISC=<disc> RC_PSX_OUT=<folder> cargo test -p rc-convert -- --ignored convert_a_disc`:
/// the disc's language converted, its files written to the folder.
#[cfg(test)]
mod disc {
    #[test]
    #[ignore = "needs RC_PSX_DISC, a PlayStation disc (CHD or raw .bin)"]
    fn convert_a_disc() {
        let disc = std::env::var("RC_PSX_DISC").expect("RC_PSX_DISC");
        let out = std::path::PathBuf::from(std::env::var("RC_PSX_OUT").expect("RC_PSX_OUT"));
        let f = std::fs::File::open(&disc).unwrap();
        if let Ok(chd) = rc_media::chd::Chd::open(Box::new(std::fs::File::open(&disc).unwrap())) {
            // Hunks per codec (the header's four), stored, and repeated.
            eprintln!("CHD hunks: {:?}", chd.codec_counts());
        }
        let ms = crate::lift::manifests().unwrap();
        let t0 = std::time::Instant::now();
        let lang = super::PsxLanguage::open(
            Box::new(std::io::BufReader::with_capacity(1 << 20, f)),
            &ms,
            &mut |k, n| eprintln!("speech {k}/{n} ({:.1} s)", t0.elapsed().as_secs_f64()),
        )
        .unwrap();
        eprintln!("{} ({}, on {})", lang.language, lang.variant, lang.base);
        for (path, data) in &lang.files {
            let p = out.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, data).unwrap();
            eprintln!("{path} {}", data.len());
        }
    }
}
