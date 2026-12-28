// SPDX-License-Identifier: MIT
//! PlayStation Vita packages (`.vpk`, a zip VitaShell installs): the program `eboot.bin` with the
//! game's 32-bit ARM code inside it, its system file and icon (`sce_sys/`), the licences and the
//! game's files (`data/game/`, which the program reads as `app0:data/game`).
//!
//! The shell's template carries the program as the Vita's ELF (`eboot.velf`, as VitaSDK's
//! `vita-elf-create` makes it): its text segment holds an empty code section (marked by
//! [`crate::nro::SPACE_MAGIC`] and its size, zeros else), which the converter fills as the
//! Switch's; the system maps the text segment executable with the rest of
//! the program, and `rc_runtime::native` runs the code in place. The converter then makes the
//! fake-signed program (a SELF) as VitaSDK's `vita-make-fself -s` (uncompressed) does, byte for
//! byte (checked against the pinned image's): the module's NID and the ELF's digest come from
//! the filled ELF, which follows the SELF's header whole.

use sha2::{Digest, Sha256};

use crate::Error;

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The ELF's program headers: (type, offset, vaddr, paddr, filesz, memsz, flags, align).
type Phdr = [u32; 8];

fn phdrs(elf: &[u8]) -> Result<Vec<Phdr>, Error> {
    if elf.get(..4) != Some(b"\x7fELF") || elf.get(4) != Some(&1) || elf.get(5) != Some(&1) {
        return Err("not the Vita's program (a 32-bit ELF)".into());
    }
    let bad = || "a damaged Vita program (ELF header)".to_string();
    let phoff = u32_at(elf, 28).ok_or_else(bad)? as usize;
    let phentsize = u16_at(elf, 42).ok_or_else(bad)? as usize;
    let phnum = u16_at(elf, 44).ok_or_else(bad)? as usize;
    if phentsize != 32 {
        return Err(bad());
    }
    (0..phnum)
        .map(|i| {
            let at = phoff + 32 * i;
            let mut p = [0u32; 8];
            for (k, v) in p.iter_mut().enumerate() {
                *v = u32_at(elf, at + 4 * k).ok_or_else(bad)?;
            }
            let end = (p[1] as usize).checked_add(p[4] as usize).ok_or_else(bad)?;
            if end > elf.len() {
                return Err(bad());
            }
            Ok(p)
        })
        .collect()
}

/// The shell's empty code section in its ELF: file offset and size.
pub fn code_space(elf: &[u8]) -> Result<(usize, usize), Error> {
    const ALIGN: usize = 0x1000;
    for p in phdrs(elf)? {
        // A loaded, executable segment.
        if p[0] != 1 || p[6] & 1 == 0 {
            continue;
        }
        let (start, end) = (p[1] as usize, p[1] as usize + p[4] as usize);
        let mut at = start;
        while at + 16 <= end {
            if &elf[at..at + 8] == crate::nro::SPACE_MAGIC {
                let size = u32_at(elf, at + 8).unwrap_or(0) as usize;
                if size >= 16 && at + size <= end {
                    return Ok((at, size));
                }
            }
            at += ALIGN;
        }
    }
    Err("the Vita shell has no code section: a shell for another system?".into())
}

/// The shell's ELF with its code section holding `blobs` (the program's name, the blob).
pub fn fill(elf: &[u8], blobs: &[(String, &[u8])]) -> Result<Vec<u8>, Error> {
    let (at, space) = code_space(elf)?;
    let section = crate::nro::section(space, blobs, "Vita")?;
    let mut out = elf.to_vec();
    out[at..at + space].copy_from_slice(&section);
    Ok(out)
}

/// `vita-make-fself`'s constant in the first control information.
const DIGEST_CONSTANT: [u8; 0x14] = [
    0x62, 0x7C, 0xB1, 0x80, 0x8A, 0xB9, 0x38, 0xE3, 0x2C, 0x8C, 0x09, 0x17, 0x08, 0x72, 0x6A, 0x57,
    0x9E, 0x25, 0x86, 0xE4,
];

const HEADER_LEN: usize = 0x1000;
const ET_SCE_EXEC: u16 = 0xfe00;
const ET_SCE_RELEXEC: u16 = 0xfe04;

/// The fake-signed program (a SELF) of an ELF, as `vita-make-fself -s` makes it: an application
/// (NPDRM type) of the "safe" kind, uncompressed, with address space randomisation.
pub fn fself(elf: &[u8]) -> Result<Vec<u8>, Error> {
    let phdrs = phdrs(elf)?;
    let bad = || "a damaged Vita program (module information)".to_string();
    // The module's NID: the first four bytes of SHA-256 of SHA-256 of the file, big-endian, into
    // its module information (little-endian).
    let nid = {
        let h = Sha256::digest(Sha256::digest(elf));
        u32::from_be_bytes([h[0], h[1], h[2], h[3]])
    };
    let mut input = elf.to_vec();
    let e_type = u16_at(elf, 16).ok_or_else(bad)?;
    let e_entry = u32_at(elf, 24).ok_or_else(bad)?;
    let info = match e_type {
        ET_SCE_EXEC => {
            let p = phdrs.first().ok_or_else(bad)?;
            Some(p[1] as usize + p[3] as usize)
        }
        ET_SCE_RELEXEC => {
            let p = phdrs.get((e_entry >> 30) as usize).ok_or_else(bad)?;
            Some(p[1] as usize + (e_entry & 0x3fff_ffff) as usize)
        }
        _ => None,
    };
    if let Some(at) = info {
        // `module_nid` in `sce_module_info`.
        let at = at + 52;
        input
            .get_mut(at..at + 4)
            .ok_or_else(bad)?
            .copy_from_slice(&nid.to_le_bytes());
    }
    let digest = Sha256::digest(&input);

    let phnum = phdrs.len();
    let elf_offset = 128 + 32;
    let phdr_offset = (elf_offset + 52 + 0xf) & !0xf;
    let section_info_offset = phdr_offset + 32 * phnum;
    let sceversion_offset = section_info_offset + 32 * phnum;
    let controlinfo_offset = sceversion_offset + 16;
    let controlinfo_size = 80 + 272 + 272 + 80;
    if controlinfo_offset + controlinfo_size > HEADER_LEN {
        return Err("the Vita program has too many segments".into());
    }

    let mut out = vec![0u8; HEADER_LEN];
    let put32 =
        |o: &mut Vec<u8>, at: usize, v: u32| o[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let put64 =
        |o: &mut Vec<u8>, at: usize, v: u64| o[at..at + 8].copy_from_slice(&v.to_le_bytes());
    // The application information: safe (authid 0x2F00000000000002), NPDRM application.
    put64(&mut out, 0x80, 0x2F00_0000_0000_0002);
    put32(&mut out, 0x88, 0);
    put32(&mut out, 0x8c, 8);
    put64(&mut out, 0x90, 0x1_0000_0000_0000);
    // The ELF header.
    out[elf_offset..elf_offset + 8].copy_from_slice(b"\x7fELF\x01\x01\x01\x00");
    out[elf_offset + 16..elf_offset + 18].copy_from_slice(&e_type.to_le_bytes());
    out[elf_offset + 18..elf_offset + 20].copy_from_slice(&0x28u16.to_le_bytes());
    put32(&mut out, elf_offset + 20, 1);
    put32(&mut out, elf_offset + 24, e_entry);
    put32(&mut out, elf_offset + 28, 0x34);
    put32(&mut out, elf_offset + 36, 0x0500_0000);
    out[elf_offset + 40..elf_offset + 42].copy_from_slice(&0x34u16.to_le_bytes());
    out[elf_offset + 42..elf_offset + 44].copy_from_slice(&0x20u16.to_le_bytes());
    out[elf_offset + 44..elf_offset + 46].copy_from_slice(&(phnum as u16).to_le_bytes());
    // The program headers (alignment at most a page).
    for (i, p) in phdrs.iter().enumerate() {
        for (k, v) in p.iter().enumerate() {
            let v = if k == 7 { (*v).min(0x1000) } else { *v };
            put32(&mut out, phdr_offset + 32 * i + 4 * k, v);
        }
    }
    // The version and the control information.
    put32(&mut out, sceversion_offset, 1);
    put32(&mut out, sceversion_offset + 8, 16);
    let c = controlinfo_offset;
    put32(&mut out, c, 4);
    put32(&mut out, c + 4, 80);
    put32(&mut out, c + 8, 1);
    out[c + 16..c + 16 + 0x14].copy_from_slice(&DIGEST_CONSTANT);
    out[c + 16 + 0x14..c + 16 + 0x34].copy_from_slice(&digest);
    let c = c + 80;
    put32(&mut out, c, 5);
    put32(&mut out, c + 4, 272);
    put32(&mut out, c + 8, 1);
    let c = c + 272;
    put32(&mut out, c, 6);
    put32(&mut out, c + 4, 272);
    put32(&mut out, c + 8, 1);
    put32(&mut out, c + 16, 1);
    let c = c + 272;
    put32(&mut out, c, 7);
    put32(&mut out, c + 4, 80);
    // The ELF as it is (its module NID set) after the header; the segments point into it.
    out.extend_from_slice(&input);
    for (i, p) in phdrs.iter().enumerate() {
        let s = section_info_offset + 32 * i;
        put64(&mut out, s, (HEADER_LEN + p[1] as usize) as u64);
        put64(&mut out, s + 8, u64::from(p[4]));
        put64(&mut out, s + 16, 1);
        put64(&mut out, s + 24, 2);
    }
    // The header.
    let self_size = out.len() as u64;
    put32(&mut out, 0, 0x0045_4353);
    put32(&mut out, 4, 3);
    out[8..10].copy_from_slice(&0xC0u16.to_le_bytes());
    out[10..12].copy_from_slice(&1u16.to_le_bytes());
    put32(&mut out, 12, 0x600);
    put64(&mut out, 16, HEADER_LEN as u64);
    put64(&mut out, 24, elf.len() as u64);
    put64(&mut out, 32, self_size);
    put64(&mut out, 48, 4);
    put64(&mut out, 56, 0x80);
    put64(&mut out, 64, elf_offset as u64);
    put64(&mut out, 72, phdr_offset as u64);
    put64(&mut out, 88, section_info_offset as u64);
    put64(&mut out, 96, sceversion_offset as u64);
    put64(&mut out, 104, controlinfo_offset as u64);
    put64(&mut out, 112, controlinfo_size as u64);
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A Vita ELF in miniature: one executable segment with a code section, one data segment,
    /// the module information at the entry.
    pub(crate) fn shell() -> Vec<u8> {
        let mut e = vec![0u8; 0x3000];
        e[..8].copy_from_slice(b"\x7fELF\x01\x01\x01\x00");
        e[16..18].copy_from_slice(&ET_SCE_RELEXEC.to_le_bytes());
        e[18..20].copy_from_slice(&0x28u16.to_le_bytes());
        e[24..28].copy_from_slice(&0x100u32.to_le_bytes()); // segment 0, offset 0x100
        e[28..32].copy_from_slice(&52u32.to_le_bytes());
        e[42..44].copy_from_slice(&32u16.to_le_bytes());
        e[44..46].copy_from_slice(&2u16.to_le_bytes());
        let ph = |e: &mut Vec<u8>, i: usize, v: [u32; 8]| {
            for (k, x) in v.iter().enumerate() {
                let at = 52 + 32 * i + 4 * k;
                e[at..at + 4].copy_from_slice(&x.to_le_bytes());
            }
        };
        ph(
            &mut e,
            0,
            [1, 0x1000, 0x8100_0000, 0, 0x1800, 0x1800, 5, 0x10],
        );
        ph(
            &mut e,
            1,
            [1, 0x2800, 0x8100_2000, 0, 0x7ff, 0x800, 6, 0x10000],
        );
        e[0x1000..0x1008].copy_from_slice(crate::nro::SPACE_MAGIC);
        e[0x1008..0x100c].copy_from_slice(&0x800u32.to_le_bytes());
        e
    }

    #[test]
    fn the_code_goes_into_the_text_segment() {
        let e = shell();
        assert_eq!(code_space(&e).unwrap(), (0x1000, 0x800));
        let filled = fill(&e, &[("technomage.exe".into(), b"code")]).unwrap();
        assert_eq!(&filled[0x1000..0x1008], b"RCCODES\0");
        assert_eq!(filled.len(), e.len());
        assert!(fill(&e, &[("technomage.exe".into(), &[0u8; 0x900][..])]).is_err());
    }

    #[test]
    fn a_fake_signed_program_as_vita_make_fself_makes_it() {
        let e = shell();
        let s = fself(&e).unwrap();
        assert_eq!(&s[..4], b"SCE\0");
        // The ELF after the header, the segments in it.
        let seg = |i: usize| {
            let at = 0x120 + 32 * i; // section_info_offset: 0xe0 + 2 * 32
            (
                u64::from_le_bytes(s[at..at + 8].try_into().unwrap()),
                u64::from_le_bytes(s[at + 8..at + 16].try_into().unwrap()),
            )
        };
        assert_eq!(seg(0), (0x2000, 0x1800));
        assert_eq!(seg(1), (0x3800, 0x7ff));
        assert_eq!(s.len(), 0x1000 + e.len());
        // The ELF as it is, but for the module's NID at the entry.
        assert_eq!(&s[0x1000..0x2100], &e[..0x1100]);
        assert_ne!(&s[0x2100 + 52..0x2100 + 56], &[0u8; 4]);
        // The phdrs' alignment at most a page.
        assert_eq!(
            u32::from_le_bytes(s[0xe0 + 32 + 28..0xe0 + 32 + 32].try_into().unwrap()),
            0x1000
        );
    }
}
