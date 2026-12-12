// SPDX-License-Identifier: MIT
//! bzip2 streams (`BZh1`..`BZh9`), decompressed from memory: the files in some installers
//! (TechnoMage's Czech translation). Every block's checksum and the stream's are checked.

use crate::{Error, Result};

const BLOCK: u64 = 0x3141_5926_5359;
const END: u64 = 0x1772_4538_5090;
/// Symbols coded with one table before the next selector.
const GROUP: usize = 50;

fn bad(what: &str) -> Error {
    Error::Format(format!("bzip2: {what}"))
}

/// Bits from the highest of each byte on.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    have: u32,
    n: u32,
}

impl Bits<'_> {
    fn bits(&mut self, count: u32) -> Result<u32> {
        while self.n < count {
            let b = *self.data.get(self.at).ok_or_else(|| bad("cut short"))?;
            self.at += 1;
            self.have = self.have << 8 | u32::from(b);
            self.n += 8;
        }
        self.n -= count;
        Ok(self.have >> self.n & ((1u32 << count) - 1))
    }
    fn bit(&mut self) -> Result<bool> {
        Ok(self.bits(1)? == 1)
    }
    fn long(&mut self, count: u32) -> Result<u64> {
        let hi = u64::from(self.bits(count - 24)?);
        Ok(hi << 24 | u64::from(self.bits(24)?))
    }
}

/// A canonical Huffman code (lengths 1..=20).
struct Table {
    /// Per length: the first code past this length's, left as it compares, and the symbols'
    /// index minus the first code.
    limit: [i64; 22],
    base: [i64; 22],
    symbols: Vec<u16>,
    min: u32,
}

impl Table {
    fn new(lengths: &[u8]) -> Table {
        let mut symbols = Vec::with_capacity(lengths.len());
        for l in 1..=20u8 {
            symbols.extend(
                (0..lengths.len())
                    .filter(|&i| lengths[i] == l)
                    .map(|i| i as u16),
            );
        }
        let (mut limit, mut base) = ([-1i64; 22], [0i64; 22]);
        let (mut code, mut index) = (0i64, 0i64);
        for l in 1..=20usize {
            let count = lengths.iter().filter(|&&x| usize::from(x) == l).count() as i64;
            base[l] = index - code;
            limit[l] = code + count - 1;
            code = (code + count) << 1;
            index += count;
        }
        let min = u32::from(lengths.iter().copied().min().unwrap_or(1));
        Table {
            limit,
            base,
            symbols,
            min,
        }
    }

    fn symbol(&self, b: &mut Bits) -> Result<u16> {
        let mut l = self.min;
        let mut code = i64::from(b.bits(l)?);
        loop {
            if code <= self.limit[l as usize] {
                return self
                    .symbols
                    .get((code + self.base[l as usize]) as usize)
                    .copied()
                    .ok_or_else(|| bad("a code of no symbol"));
            }
            if l == 20 {
                return Err(bad("a code too long"));
            }
            code = code << 1 | i64::from(b.bits(1)?);
            l += 1;
        }
    }
}

fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    for (i, e) in t.iter_mut().enumerate() {
        let mut c = (i as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 {
                c << 1 ^ 0x04c1_1db7
            } else {
                c << 1
            };
        }
        *e = c;
    }
    t
}

/// The stream at the start of `data`: its contents and the bytes it takes.
pub fn decompress(data: &[u8]) -> Result<(Vec<u8>, usize)> {
    let level = match data {
        [b'B', b'Z', b'h', l @ b'1'..=b'9', ..] => usize::from(l - b'0'),
        _ => return Err(bad("not a stream")),
    };
    let max = level * 100_000;
    let crcs = crc_table();
    let mut b = Bits {
        data,
        at: 4,
        have: 0,
        n: 0,
    };
    let mut out = Vec::new();
    let mut combined = 0u32;
    loop {
        match b.long(48)? {
            BLOCK => {
                let want = b.long(32)? as u32;
                let start = out.len();
                block(&mut b, max, &mut out)?;
                let crc = !out[start..].iter().fold(!0u32, |c, &x| {
                    c << 8 ^ crcs[(c >> 24 ^ u32::from(x)) as usize]
                });
                if crc != want {
                    return Err(bad("a block's checksum"));
                }
                combined = combined.rotate_left(1) ^ crc;
            }
            END => {
                if b.long(32)? as u32 != combined {
                    return Err(bad("the checksum"));
                }
                return Ok((out, b.at));
            }
            _ => return Err(bad("no block where one should be")),
        }
    }
}

/// One block's bytes onto `out`.
fn block(b: &mut Bits, max: usize, out: &mut Vec<u8>) -> Result<()> {
    if b.bit()? {
        return Err(bad("a randomised block"));
    }
    let origin = b.bits(24)? as usize;
    // The bytes in use.
    let ranges = b.bits(16)?;
    let mut used = Vec::new();
    for r in 0..16 {
        if ranges >> (15 - r) & 1 == 1 {
            let m = b.bits(16)?;
            used.extend(
                (0..16)
                    .filter(|k| m >> (15 - k) & 1 == 1)
                    .map(|k| (r * 16 + k) as u8),
            );
        }
    }
    if used.is_empty() {
        return Err(bad("a block of no bytes"));
    }
    let symbols = used.len() + 2;
    // The tables and which codes each group of symbols.
    let tables = b.bits(3)? as usize;
    let selectors = b.bits(15)? as usize;
    if !(2..=6).contains(&tables) || selectors == 0 {
        return Err(bad("its tables"));
    }
    let mut order: Vec<u8> = (0..tables as u8).collect();
    let mut selector = Vec::with_capacity(selectors);
    for _ in 0..selectors {
        let mut j = 0;
        while b.bit()? {
            j += 1;
            if j >= tables {
                return Err(bad("a selector"));
            }
        }
        let t = order.remove(j);
        order.insert(0, t);
        selector.push(t);
    }
    let mut codes = Vec::with_capacity(tables);
    for _ in 0..tables {
        let mut l = b.bits(5)?;
        let mut lengths = Vec::with_capacity(symbols);
        for _ in 0..symbols {
            while b.bit()? {
                l = if b.bit()? { l.wrapping_sub(1) } else { l + 1 };
            }
            if !(1..=20).contains(&l) {
                return Err(bad("a code's length"));
            }
            lengths.push(l as u8);
        }
        codes.push(Table::new(&lengths));
    }
    // The symbols: runs of the front byte (bijective base 2), else a byte moved to the front.
    let end = (symbols - 1) as u16;
    let mut front = used;
    let mut last: Vec<u8> = Vec::new();
    let (mut run, mut weight) = (0usize, 1usize);
    let mut k = 0;
    loop {
        let t = *selector
            .get(k / GROUP)
            .ok_or_else(|| bad("too few selectors"))?;
        k += 1;
        let s = codes[usize::from(t)].symbol(b)?;
        if s < 2 {
            run += weight << s;
            weight <<= 1;
            if run > max {
                return Err(bad("a block too long"));
            }
            continue;
        }
        if run > 0 {
            last.resize(last.len() + run, front[0]);
            (run, weight) = (0, 1);
        }
        if last.len() > max {
            return Err(bad("a block too long"));
        }
        if s == end {
            break;
        }
        let x = front.remove(usize::from(s) - 1);
        front.insert(0, x);
        last.push(x);
    }
    // The Burrows-Wheeler transform undone.
    if origin >= last.len() {
        return Err(bad("its origin"));
    }
    let mut starts = [0usize; 256];
    for &x in &last {
        starts[usize::from(x)] += 1;
    }
    let mut sum = 0;
    for s in &mut starts {
        let n = *s;
        *s = sum;
        sum += n;
    }
    let mut next = vec![0u32; last.len()];
    for (i, &x) in last.iter().enumerate() {
        next[starts[usize::from(x)]] = i as u32;
        starts[usize::from(x)] += 1;
    }
    // The first run lengths undone: after four equal bytes, how many more.
    let mut at = next[origin] as usize;
    let (mut same, mut before) = (0, None);
    for _ in 0..last.len() {
        let x = last[at];
        at = next[at] as usize;
        if same == 4 {
            out.resize(out.len() + usize::from(x), before.unwrap_or(0));
            (same, before) = (0, None);
            continue;
        }
        same = if before == Some(x) { same + 1 } else { 1 };
        before = Some(x);
        out.push(x);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `printf 'hello hello hello hello\n' | bzip2` and 1000 zero bytes, by bzip2 1.0.8.
    #[test]
    fn streams_of_the_real_program() {
        let hello = [
            0x42, 0x5a, 0x68, 0x39, 0x31, 0x41, 0x59, 0x26, 0x53, 0x59, 0x6f, 0x4f, 0x10, 0xf3,
            0x00, 0x00, 0x05, 0xd1, 0x00, 0x00, 0x10, 0x40, 0x00, 0x02, 0x44, 0xa0, 0x00, 0x30,
            0xc0, 0x02, 0xa8, 0x34, 0x71, 0x0d, 0xad, 0x87, 0x0f, 0x17, 0x72, 0x45, 0x38, 0x50,
            0x90, 0x6f, 0x4f, 0x10, 0xf3,
        ];
        let zeros = [
            0x42, 0x5a, 0x68, 0x39, 0x31, 0x41, 0x59, 0x26, 0x53, 0x59, 0x01, 0xe8, 0xd0, 0x60,
            0x00, 0x00, 0x01, 0xc0, 0x01, 0xc0, 0x00, 0x00, 0x80, 0x00, 0x08, 0x20, 0x00, 0x20,
            0xaa, 0x6d, 0x41, 0x98, 0xba, 0x83, 0xc5, 0xdc, 0x91, 0x4e, 0x14, 0x24, 0x00, 0x7a,
            0x34, 0x18, 0x00,
        ];
        let (out, used) = decompress(&hello).expect("a stream");
        assert_eq!(out, b"hello hello hello hello\n");
        assert_eq!(used, hello.len());
        // Bytes after the stream stay out.
        let mut more = zeros.to_vec();
        more.extend_from_slice(b"rest");
        let (out, used) = decompress(&more).expect("a stream");
        assert_eq!(out, vec![0u8; 1000]);
        assert_eq!(used, zeros.len());
        // Cut short or changed: an error.
        assert!(decompress(&hello[..hello.len() - 8]).is_err());
        let mut broken = hello;
        broken[20] ^= 1;
        assert!(decompress(&broken).is_err());
        assert!(decompress(b"PK\x03\x04").is_err());
    }
}
