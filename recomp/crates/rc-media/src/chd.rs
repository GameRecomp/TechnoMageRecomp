// SPDX-License-Identifier: MIT
//! MAME's compressed hunks of data (CHD, version 5) for CD images: their raw 2352-byte sectors.
//!
//! A CHD holds the disc as hunks (here 8 frames of 2448 bytes: a 2352-byte sector and 96 bytes
//! of subcode), each compressed on its own. The header (124 bytes, big-endian) names up to four
//! codecs and points to the hunk map, which is compressed too: a Huffman tree of the 16 kinds of
//! entry (stored as run lengths of code lengths), then per hunk its kind (with runs of the last
//! kind), then per hunk its compressed length (and a 16-bit CRC) or the hunk it repeats. The
//! hunks follow one another from the map header's first offset.
//!
//! The CD codecs compress the hunk's sectors and its subcode apart: a bitmap of sectors whose
//! sync, header and error correction were taken out (regenerable; they stay zeros here: only the
//! subheader and the user data are read), the base's compressed length (2 or 3 bytes), the base
//! (LZMA for `cdlz`, deflate for `cdzl`) and the subcode (deflate). `cdfl` (FLAC, for audio
//! tracks) is not read: a hunk in it is an error.

use crate::{Error, ReadSeek, Result};
use std::io::{Read, Seek, SeekFrom};

const HEADER: usize = 124;
/// A frame: the raw sector and its subcode.
pub const FRAME: usize = 2448;
pub const SECTOR: usize = 2352;

/// The kinds of map entry.
const TYPE_0: u8 = 0;
const TYPE_3: u8 = 3;
const NONE: u8 = 4;
const SELF: u8 = 5;
const PARENT: u8 = 6;
const RLE_SMALL: u8 = 7;
const RLE_LARGE: u8 = 8;
const SELF_0: u8 = 9;
const SELF_1: u8 = 10;
const PARENT_SELF: u8 = 11;
const PARENT_0: u8 = 12;
const PARENT_1: u8 = 13;

fn bad(what: &str) -> Error {
    Error::Format(format!("CHD: {what}"))
}

fn be(b: &[u8]) -> u64 {
    b.iter().fold(0, |v, &x| (v << 8) | u64::from(x))
}

/// Bits read from the most significant on.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn read(&mut self, n: u32) -> u32 {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = self.data.get(self.at / 8).copied().unwrap_or(0);
            v = (v << 1) | u32::from((byte >> (7 - self.at % 8)) & 1);
            self.at += 1;
        }
        v
    }

    fn peek(&self, n: u32) -> u32 {
        Bits {
            data: self.data,
            at: self.at,
        }
        .read(n)
    }
}

/// The map's Huffman code: 16 symbols, at most 8 bits.
struct Huffman {
    /// By the next 8 bits: the symbol and its length.
    lookup: Vec<(u8, u8)>,
}

impl Huffman {
    const CODES: usize = 16;
    const MAX_BITS: u32 = 8;

    /// The tree as the map stores it: code lengths in 4 bits, a 1 escaping a run.
    fn read(bits: &mut Bits) -> Result<Huffman> {
        let mut lengths = [0u8; Self::CODES];
        let mut i = 0;
        while i < Self::CODES {
            let n = bits.read(4) as u8;
            if n != 1 {
                lengths[i] = n;
                i += 1;
                continue;
            }
            let n = bits.read(4) as u8;
            if n == 1 {
                lengths[i] = 1;
                i += 1;
                continue;
            }
            let count = bits.read(4) + 3;
            for _ in 0..count {
                if i >= Self::CODES {
                    return Err(bad("the map's code lengths overrun"));
                }
                lengths[i] = n;
                i += 1;
            }
        }
        // Canonical codes, the longest first (MAME's order).
        let mut histogram = [0u32; 33];
        for &l in &lengths {
            if u32::from(l) > Self::MAX_BITS {
                return Err(bad("a map code is too long"));
            }
            histogram[usize::from(l)] += 1;
        }
        let mut start = 0u32;
        for len in (1..=32).rev() {
            let next = (start + histogram[len]) >> 1;
            if len != 1 && next * 2 != start + histogram[len] {
                return Err(bad("the map's code is not complete"));
            }
            histogram[len] = start;
            start = next;
        }
        let mut lookup = vec![(0u8, 0u8); 1 << Self::MAX_BITS];
        for (symbol, &l) in lengths.iter().enumerate() {
            if l == 0 {
                continue;
            }
            let code = histogram[usize::from(l)];
            histogram[usize::from(l)] += 1;
            let shift = Self::MAX_BITS - u32::from(l);
            let first = (code << shift) as usize;
            for e in &mut lookup[first..first + (1 << shift)] {
                *e = (symbol as u8, l);
            }
        }
        Ok(Huffman { lookup })
    }

    fn decode(&self, bits: &mut Bits) -> u8 {
        let (symbol, len) = self.lookup[bits.peek(Self::MAX_BITS) as usize];
        bits.at += usize::from(len.max(1));
        symbol
    }
}

/// A hunk's place: compressed with codec `0..=3`, stored, or the same as another hunk.
#[derive(Clone, Copy, Debug)]
enum Hunk {
    Codec { codec: u8, offset: u64, length: u32 },
    Stored { offset: u64 },
    Same(u32),
}

/// A CHD of a CD: its sectors by number.
pub struct Chd {
    reader: Box<dyn ReadSeek>,
    codecs: [[u8; 4]; 4],
    hunk_bytes: usize,
    map: Vec<Hunk>,
    frames: u64,
    /// The last hunk read: its number and bytes.
    cache: Option<(u32, Vec<u8>)>,
}

impl Chd {
    /// Whether `r` starts as a CHD.
    pub fn is_chd(r: &mut dyn ReadSeek) -> bool {
        let mut tag = [0u8; 8];
        r.seek(SeekFrom::Start(0)).is_ok() && r.read_exact(&mut tag).is_ok() && &tag == b"MComprHD"
    }

    pub fn open(mut reader: Box<dyn ReadSeek>) -> Result<Chd> {
        let mut h = [0u8; HEADER];
        reader.seek(SeekFrom::Start(0))?;
        reader.read_exact(&mut h)?;
        if &h[..8] != b"MComprHD" || be(&h[12..16]) != 5 {
            return Err(bad("not a CHD of version 5"));
        }
        let mut codecs = [[0u8; 4]; 4];
        for (i, c) in codecs.iter_mut().enumerate() {
            c.copy_from_slice(&h[16 + 4 * i..20 + 4 * i]);
        }
        let logical = be(&h[32..40]);
        let map_at = be(&h[40..48]);
        let hunk_bytes = be(&h[56..60]) as usize;
        let unit = be(&h[60..64]) as usize;
        if unit != FRAME || hunk_bytes == 0 || !hunk_bytes.is_multiple_of(FRAME) {
            return Err(bad("not a CD image (frames of 2448 bytes)"));
        }
        if h[104..124].iter().any(|&b| b != 0) {
            return Err(bad("a CHD with a parent is not supported"));
        }
        let hunks = logical.div_ceil(hunk_bytes as u64) as usize;
        let map = read_map(&mut *reader, map_at, hunks, hunk_bytes)?;
        Ok(Chd {
            reader,
            codecs,
            hunk_bytes,
            map,
            frames: logical / FRAME as u64,
            cache: None,
        })
    }

    /// The number of sectors.
    pub fn sectors(&self) -> u64 {
        self.frames
    }

    /// How many hunks each codec compressed (the four codecs, stored, repeated): to see what a
    /// CHD needs.
    pub fn codec_counts(&self) -> [usize; 6] {
        let mut n = [0; 6];
        for h in &self.map {
            match h {
                Hunk::Codec { codec, .. } => n[usize::from(*codec)] += 1,
                Hunk::Stored { .. } => n[4] += 1,
                Hunk::Same(_) => n[5] += 1,
            }
        }
        n
    }

    /// Raw sector `lba` (2352 bytes; sync, header and error correction may be zeros).
    pub fn sector(&mut self, lba: u64) -> Result<[u8; SECTOR]> {
        if lba >= self.frames {
            return Err(bad("a sector past the end"));
        }
        let per_hunk = (self.hunk_bytes / FRAME) as u64;
        let hunk = (lba / per_hunk) as u32;
        let at = (lba % per_hunk) as usize * FRAME;
        let data = self.hunk(hunk)?;
        let mut s = [0u8; SECTOR];
        s.copy_from_slice(&data[at..at + SECTOR]);
        Ok(s)
    }

    fn hunk(&mut self, n: u32) -> Result<&[u8]> {
        if self.cache.as_ref().is_none_or(|(c, _)| *c != n) {
            let data = self.read_hunk(n, 0)?;
            self.cache = Some((n, data));
        }
        Ok(&self.cache.as_ref().expect("cached").1)
    }

    fn read_hunk(&mut self, n: u32, depth: u32) -> Result<Vec<u8>> {
        let entry = *self
            .map
            .get(n as usize)
            .ok_or_else(|| bad("a hunk past the end"))?;
        match entry {
            Hunk::Same(other) if depth < 4 && other != n => self.read_hunk(other, depth + 1),
            Hunk::Same(_) => Err(bad("a hunk repeats itself")),
            Hunk::Stored { offset } => {
                let mut data = vec![0u8; self.hunk_bytes];
                self.reader.seek(SeekFrom::Start(offset))?;
                self.reader.read_exact(&mut data)?;
                Ok(data)
            }
            Hunk::Codec {
                codec,
                offset,
                length,
            } => {
                let mut src = vec![0u8; length as usize];
                self.reader.seek(SeekFrom::Start(offset))?;
                self.reader.read_exact(&mut src)?;
                let tag = self.codecs[usize::from(codec)];
                cd_hunk(&tag, &src, self.hunk_bytes)
            }
        }
    }
}

/// The map: per hunk its kind, then where it is.
fn read_map(r: &mut dyn ReadSeek, at: u64, hunks: usize, hunk_bytes: usize) -> Result<Vec<Hunk>> {
    let mut head = [0u8; 16];
    r.seek(SeekFrom::Start(at))?;
    r.read_exact(&mut head)?;
    let length = be(&head[0..4]) as usize;
    let first = be(&head[4..10]);
    let (length_bits, self_bits, parent_bits) = (
        u32::from(head[12]),
        u32::from(head[13]),
        u32::from(head[14]),
    );
    let mut data = vec![0u8; length];
    r.read_exact(&mut data)?;
    let mut bits = Bits { data: &data, at: 0 };
    let huffman = Huffman::read(&mut bits)?;
    let mut kinds = Vec::with_capacity(hunks);
    let (mut last, mut repeat) = (0u8, 0u32);
    for _ in 0..hunks {
        if repeat > 0 {
            kinds.push(last);
            repeat -= 1;
            continue;
        }
        match huffman.decode(&mut bits) {
            RLE_SMALL => {
                kinds.push(last);
                repeat = 2 + u32::from(huffman.decode(&mut bits));
            }
            RLE_LARGE => {
                kinds.push(last);
                repeat = 2 + 16 + (u32::from(huffman.decode(&mut bits)) << 4);
                repeat += u32::from(huffman.decode(&mut bits));
            }
            k => {
                kinds.push(k);
                last = k;
            }
        }
    }
    let mut map = Vec::with_capacity(hunks);
    let mut offset = first;
    let (mut last_self, mut _last_parent) = (0u32, 0u64);
    for (n, &kind) in kinds.iter().enumerate() {
        let entry = match kind {
            TYPE_0..=TYPE_3 => {
                let length = bits.read(length_bits);
                let at = offset;
                offset += u64::from(length);
                let _crc = bits.read(16);
                Hunk::Codec {
                    codec: kind,
                    offset: at,
                    length,
                }
            }
            NONE => {
                let at = offset;
                offset += hunk_bytes as u64;
                let _crc = bits.read(16);
                Hunk::Stored { offset: at }
            }
            SELF => {
                last_self = bits.read(self_bits);
                Hunk::Same(last_self)
            }
            SELF_0 => Hunk::Same(last_self),
            SELF_1 => {
                last_self += 1;
                Hunk::Same(last_self)
            }
            PARENT => {
                _last_parent = u64::from(bits.read(parent_bits));
                return Err(bad("a hunk of a parent CHD"));
            }
            PARENT_SELF | PARENT_0 | PARENT_1 => {
                let _ = n;
                return Err(bad("a hunk of a parent CHD"));
            }
            _ => return Err(bad("an unknown kind of hunk")),
        };
        map.push(entry);
    }
    Ok(map)
}

/// A hunk compressed by a CD codec: its frames (sectors with their subcode).
fn cd_hunk(tag: &[u8; 4], src: &[u8], hunk_bytes: usize) -> Result<Vec<u8>> {
    let frames = hunk_bytes / FRAME;
    let length_bytes = if hunk_bytes < 65536 { 2 } else { 3 };
    let ecc_bytes = frames.div_ceil(8);
    let head = ecc_bytes + length_bytes;
    if src.len() < head {
        return Err(bad("a hunk too short"));
    }
    let base_len = be(&src[ecc_bytes..head]) as usize;
    let base_end = head
        .checked_add(base_len)
        .filter(|&e| e <= src.len())
        .ok_or_else(|| bad("a hunk's base runs past it"))?;
    let base_src = &src[head..base_end];
    let base = match tag {
        b"cdlz" => lzma(base_src, frames * SECTOR, hunk_bytes)?,
        b"cdzl" => inflate(base_src, frames * SECTOR)?,
        b"cdfl" => return Err(bad("a hunk in FLAC (an audio track): not supported")),
        _ => {
            return Err(bad(&format!(
                "codec {} not supported",
                String::from_utf8_lossy(tag)
            )))
        }
    };
    let sub = inflate(&src[base_end..], frames * 96).unwrap_or_else(|_| vec![0; frames * 96]);
    let mut out = vec![0u8; hunk_bytes];
    for f in 0..frames {
        out[f * FRAME..f * FRAME + SECTOR].copy_from_slice(&base[f * SECTOR..(f + 1) * SECTOR]);
        out[f * FRAME + SECTOR..(f + 1) * FRAME].copy_from_slice(&sub[f * 96..(f + 1) * 96]);
    }
    Ok(out)
}

/// Raw deflate to exactly `size` bytes.
fn inflate(src: &[u8], size: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(size);
    flate2::read::DeflateDecoder::new(src)
        .take(size as u64)
        .read_to_end(&mut out)?;
    if out.len() != size {
        return Err(bad("a deflated part too short"));
    }
    Ok(out)
}

/// MAME's LZMA: no header, the encoder's level 9 with lc 3, lp 0, pb 2, no end marker.
fn lzma(src: &[u8], size: usize, hunk_bytes: usize) -> Result<Vec<u8>> {
    let mut stream = Vec::with_capacity(5 + src.len());
    stream.push((2 * 5) * 9 + 3);
    stream.extend_from_slice(&(hunk_bytes as u32).next_power_of_two().to_le_bytes());
    stream.extend_from_slice(src);
    let mut out = Vec::with_capacity(size);
    crate::lzma::decode_lzma1(&mut &stream[..], &mut out, Some(size as u64))?;
    if out.len() != size {
        return Err(bad("an LZMA part too short"));
    }
    Ok(out)
}

/// A CD's data track as the cooked 2048-byte sectors of its user data (Mode 2 Form 1: from
/// byte 24), for the ISO 9660 reader.
pub struct Cooked {
    chd: Chd,
    pos: u64,
    offset: usize,
}

impl Cooked {
    /// The user data from byte `offset` of each sector (16 for Mode 1, 24 for Mode 2).
    pub fn new(chd: Chd, offset: usize) -> Cooked {
        Cooked {
            chd,
            pos: 0,
            offset,
        }
    }

    pub fn into_inner(self) -> Chd {
        self.chd
    }
}

impl Read for Cooked {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len = self.chd.sectors() * 2048;
        if self.pos >= len || buf.is_empty() {
            return Ok(0);
        }
        let lba = self.pos / 2048;
        let within = (self.pos % 2048) as usize;
        let s = self
            .chd
            .sector(lba)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let n = buf.len().min(2048 - within);
        buf[..n].copy_from_slice(&s[self.offset + within..self.offset + within + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Cooked {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let len = (self.chd.sectors() * 2048) as i128;
        let p = match to {
            SeekFrom::Start(p) => i128::from(p),
            SeekFrom::End(d) => len + i128::from(d),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
        };
        if p < 0 {
            return Err(std::io::Error::other("seek before the start"));
        }
        self.pos = p as u64;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_are_read_from_the_top() {
        let data = [0b1010_0000, 0b1111_0000];
        let mut b = Bits { data: &data, at: 0 };
        assert_eq!(b.read(3), 0b101);
        // Five zeros, then the next byte's first bit.
        assert_eq!(b.peek(6), 0b00_0001);
        assert_eq!(b.read(6), 0b00_0001);
        assert_eq!(b.read(3), 0b111);
    }

    /// A tree of 16 codes of 4 bits each: one length (4) and a run of 15 more ("1", 4, 15 - 3).
    #[test]
    fn a_flat_tree_decodes_every_symbol() {
        // 4 | 1 4 12 → lengths: 4, then 15 × 4.
        let data = [0x41, 0x4c, 0b0011_1111];
        let mut b = Bits { data: &data, at: 0 };
        let h = Huffman::read(&mut b).unwrap();
        assert_eq!(b.at, 16);
        // Symbol 3's code: canonical, 0011.
        assert_eq!(h.decode(&mut b), 3);
        assert_eq!(h.decode(&mut b), 15);
    }
}
