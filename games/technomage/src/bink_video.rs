// SPDX-License-Identifier: MIT
//! A Bink picture (revision `i`, the one the game's videos have) unpacked in Rust, for the PlayStation
//! Vita: `binkw32.dll`'s own unpacking, lifted, took more time there than a picture is shown.
//!
//! A picture is planes of 8 × 8 blocks: the brightness, and the two colour differences at half its size.
//! Everything a plane's blocks need (their types, colours, movements, …) comes in nine streams, each with
//! a Huffman tree of its own, refilled at the start of a row of blocks; between the refills stand the
//! coefficients of the blocks that have some. The library's tables are read where they lie ([`Tables`]),
//! and the pictures are the same as its own to the bit.

/// The library's constant tables, in its memory.
pub struct Tables<'a> {
    /// The factors of the coefficients (16 strengths of 64, 32 bits each): of blocks on their own, and of
    /// blocks added to another picture's.
    pub intra: &'a [[[u8; 4]; 64]; 16],
    pub inter: &'a [[[u8; 4]; 64]; 16],
    /// The 16 orders in which a block of runs is filled.
    pub orders: &'a [[u8; 64]; 16],
    /// The 16 Huffman codes: by the next bits (as many as `bits` says), the symbol's number and, in
    /// the upper half, how many of the bits it takes.
    pub codes: [&'a [u8]; 16],
    pub bits: [u8; 16],
}

/// A plane's place: `pitch` bytes a row; `width` and `height` are multiples of 8.
pub struct Plane<'a> {
    pub to: &'a mut [u8],
    pub before: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub pitch: usize,
    /// Which blocks of 16 × 16 of the picture change (set to 1), `pitch` / 16 × `scale` a row; and how many of
    /// its eight pixels one of this plane's stands for (1 or 2).
    pub changed: &'a mut [u8],
    pub scale: usize,
}

/// Bits from the lowest up.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    /// The next 25 bits or more.
    #[inline(always)]
    fn peek(&self) -> u32 {
        let i = self.at >> 3;
        let w = self
            .data
            .get(i..i + 4)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        w >> (self.at & 7)
    }

    #[inline(always)]
    fn get(&mut self, n: u32) -> u32 {
        let v = self.peek() & ((1 << n) - 1);
        self.at += n as usize;
        v
    }

    #[inline(always)]
    fn bit(&mut self) -> bool {
        self.get(1) != 0
    }

    /// `v` with the sign that follows.
    #[inline(always)]
    fn signed(&mut self, v: i32) -> i32 {
        if self.bit() {
            -v
        } else {
            v
        }
    }
}

/// A Huffman tree: one of the library's codes, and what its symbols stand for.
#[derive(Clone, Copy)]
struct Tree<'a> {
    code: &'a [u8],
    bits: u32,
    symbols: [u8; 16],
}

impl<'a> Tree<'a> {
    fn read(b: &mut Bits, t: &Tables<'a>) -> Tree<'a> {
        let n = b.get(4) as usize;
        let mut symbols: [u8; 16] = std::array::from_fn(|i| i as u8);
        if n != 0 {
            if b.bit() {
                // Some symbols, then the others in their order.
                let len = b.get(3) as usize + 1;
                let mut used = [false; 16];
                let mut made = [0; 16];
                for s in &mut made[..len] {
                    *s = b.get(4) as u8;
                    used[usize::from(*s)] = true;
                }
                let others = (0..16).filter(|&s| !used[usize::from(s)]);
                for (s, other) in made[len..].iter_mut().zip(others) {
                    *s = other;
                }
                symbols = made;
            } else {
                // Sorted by merging: runs of 1, 2, 4, 8.
                for step in 0..=b.get(2) {
                    let size = 1 << step;
                    let from = symbols;
                    for (from, to) in from
                        .chunks_exact(2 * size)
                        .zip(symbols.chunks_exact_mut(2 * size))
                    {
                        let (first, second) = from.split_at(size);
                        let (mut i, mut j) = (0, 0);
                        for s in to {
                            let second_next = i == size || (j < size && b.bit());
                            *s = if second_next {
                                j += 1;
                                second[j - 1]
                            } else {
                                i += 1;
                                first[i - 1]
                            };
                        }
                    }
                }
            }
        }
        Tree {
            code: t.codes[n],
            bits: u32::from(t.bits[n]),
            symbols,
        }
    }

    #[inline(always)]
    fn next(&self, b: &mut Bits) -> u8 {
        let e = self.code[(b.peek() & ((1 << self.bits) - 1)) as usize];
        b.at += usize::from(e >> 4);
        self.symbols[usize::from(e & 15)]
    }
}

/// A stream of values, refilled when all are taken.
struct Stream<T> {
    values: Vec<T>,
    taken: usize,
    /// How many bits the number of values has.
    bits: u32,
    ended: bool,
}

impl<T: Copy + Default> Stream<T> {
    /// For up to `most` values a row.
    fn new(most: usize) -> Stream<T> {
        Stream {
            values: Vec::with_capacity(most + 512),
            taken: 0,
            bits: (most + 511).ilog2() + 1,
            ended: false,
        }
    }

    /// How many values follow, when it is time for them.
    fn refill(&mut self, b: &mut Bits) -> Option<usize> {
        if self.ended || self.taken < self.values.len() {
            return None;
        }
        self.values.clear();
        self.taken = 0;
        let n = b.get(self.bits) as usize;
        self.ended = n == 0;
        (n != 0).then_some(n)
    }

    #[inline(always)]
    fn next(&mut self) -> T {
        let v = self.values.get(self.taken).copied().unwrap_or_default();
        self.taken += 1;
        v
    }

    #[inline(always)]
    fn take(&mut self, n: usize) -> &[T] {
        let v = self.values.get(self.taken..self.taken + n);
        self.taken += n;
        v.unwrap_or(&[])
    }
}

/// How often a block's type is repeated, for the codes from 12 on.
const REPEATS: [usize; 4] = [4, 8, 12, 32];

fn types(s: &mut Stream<u8>, tree: &Tree, b: &mut Bits) {
    let Some(n) = s.refill(b) else { return };
    if b.bit() {
        let v = b.get(4) as u8;
        s.values.resize(n, v);
        return;
    }
    let mut last = 0;
    while s.values.len() < n {
        let v = tree.next(b);
        if v < 12 {
            last = v;
            s.values.push(v);
        } else {
            let to = s.values.len() + REPEATS[usize::from(v) - 12];
            s.values.resize(to, last);
        }
    }
}

fn runs(s: &mut Stream<u8>, tree: &Tree, b: &mut Bits) {
    let Some(n) = s.refill(b) else { return };
    if b.bit() {
        let v = b.get(4) as u8;
        s.values.resize(n, v);
    } else {
        s.values.extend((0..n).map(|_| tree.next(b)));
    }
}

fn moves(s: &mut Stream<i8>, tree: &Tree, b: &mut Bits) {
    let Some(n) = s.refill(b) else { return };
    let signed = |b: &mut Bits, v: u8| {
        if v == 0 {
            0
        } else {
            b.signed(i32::from(v)) as i8
        }
    };
    if b.bit() {
        let v = b.get(4) as u8;
        let v = signed(b, v);
        s.values.resize(n, v);
    } else {
        for _ in 0..n {
            let v = tree.next(b);
            s.values.push(signed(b, v));
        }
    }
}

fn patterns(s: &mut Stream<u8>, tree: &Tree, b: &mut Bits) {
    let Some(n) = s.refill(b) else { return };
    for _ in 0..n {
        let low = tree.next(b);
        s.values.push(low | tree.next(b) << 4);
    }
}

/// The colours: the upper half by a tree chosen by the one before.
struct Colors<'a> {
    upper: [Tree<'a>; 16],
    lower: Tree<'a>,
    last: u8,
}

impl Colors<'_> {
    fn fill(&mut self, s: &mut Stream<u8>, b: &mut Bits) {
        let Some(n) = s.refill(b) else { return };
        let mut next = |b: &mut Bits| {
            self.last = self.upper[usize::from(self.last)].next(b);
            self.last << 4 | self.lower.next(b)
        };
        if b.bit() {
            let v = next(b);
            s.values.resize(n, v);
        } else {
            for _ in 0..n {
                let v = next(b);
                s.values.push(v);
            }
        }
    }
}

/// The first coefficients of blocks: the differences from one to the next, in groups of eight.
fn firsts(s: &mut Stream<i16>, signed: bool, b: &mut Bits) {
    let Some(n) = s.refill(b) else { return };
    let mut v = b.get(11 - u32::from(signed)) as i32;
    if signed && v != 0 {
        v = b.signed(v);
    }
    s.values.push(v as i16);
    let mut left = n - 1;
    while left > 0 {
        let group = left.min(8);
        left -= group;
        let bits = b.get(4);
        for _ in 0..group {
            if bits != 0 {
                let d = b.get(bits) as i32;
                if d != 0 {
                    v += b.signed(d);
                }
            }
            s.values.push(v as i16);
        }
    }
}

/// The order of the coefficients.
const SCAN: [u8; 64] = [
    0, 1, 8, 9, 2, 3, 10, 11, 4, 5, 12, 13, 6, 7, 14, 15, 20, 21, 28, 29, 22, 23, 30, 31, 16, 17,
    24, 25, 32, 33, 40, 41, 34, 35, 42, 43, 48, 49, 56, 57, 50, 51, 58, 59, 18, 19, 26, 27, 36, 37,
    44, 45, 38, 39, 46, 47, 52, 53, 60, 61, 54, 55, 62, 63,
];

/// What the list of groups still to be looked at says of one: 16 coefficients whose first four come
/// now, the twelve after those, four, or a single one.
#[derive(Clone, Copy, PartialEq)]
enum Group {
    Sixteen,
    Twelve,
    Four,
    One,
    Done,
}

/// The list: singles are put before its start, groups at its end.
struct List {
    groups: [(u8, Group); 128],
    start: usize,
    end: usize,
}

impl List {
    fn new(first: &[(u8, Group)]) -> List {
        let mut groups = [(0, Group::Done); 128];
        groups[64..64 + first.len()].copy_from_slice(first);
        List {
            groups,
            start: 64,
            end: 64 + first.len(),
        }
    }

    /// One pass over it: `found` for every coefficient that begins here; `false` from it ends all.
    #[inline(always)]
    fn pass(&mut self, b: &mut Bits, mut found: impl FnMut(&mut Bits, u8) -> bool) -> bool {
        let mut at = self.start;
        while at < self.end {
            let (first, group) = self.groups[at & 127];
            if group == Group::Done || !b.bit() {
                at += 1;
                continue;
            }
            match group {
                Group::Sixteen | Group::Four => {
                    if group == Group::Sixteen {
                        self.groups[at & 127] = (first + 4, Group::Twelve);
                    } else {
                        self.groups[at & 127].1 = Group::Done;
                        at += 1;
                    }
                    for c in first..first + 4 {
                        if b.bit() {
                            self.start -= 1;
                            self.groups[self.start & 127] = (c, Group::One);
                        } else if !found(b, c) {
                            return false;
                        }
                    }
                }
                Group::Twelve => {
                    self.groups[at & 127].1 = Group::Four;
                    for i in 1..4 {
                        self.groups[self.end & 127] = (first + 4 * i, Group::Four);
                        self.end += 1;
                    }
                }
                Group::One => {
                    self.groups[at & 127].1 = Group::Done;
                    at += 1;
                    if !found(b, first) {
                        return false;
                    }
                }
                Group::Done => {}
            }
        }
        true
    }
}

/// A block's coefficients, its first one given, multiplied; and whether there are others.
fn coefficients(b: &mut Bits, first: i16, factors: &[[[u8; 4]; 64]; 16]) -> ([[i32; 8]; 8], bool) {
    let mut block = [[0i32; 8]; 8];
    let mut found = [0u8; 64];
    let mut n = 0;
    let mut list = List::new(&[
        (4, Group::Sixteen),
        (24, Group::Sixteen),
        (44, Group::Sixteen),
        (1, Group::One),
        (2, Group::One),
        (3, Group::One),
    ]);
    for bits in (0..b.get(4)).rev() {
        list.pass(b, |b, c| {
            let v = if bits == 0 {
                1
            } else {
                (b.get(bits) | 1 << bits) as i32
            };
            let at = SCAN[usize::from(c & 63)];
            block[usize::from(at >> 3)][usize::from(at & 7)] = b.signed(v);
            found[n & 63] = at;
            n += 1;
            true
        });
    }
    let factors = &factors[b.get(4) as usize];
    let by = |v: i32, at: usize| v.wrapping_mul(i32::from_le_bytes(factors[at])) >> 11;
    block[0][0] = by(i32::from(first), 0);
    for &at in &found[..n.min(64)] {
        let v = &mut block[usize::from(at >> 3)][usize::from(at & 7)];
        *v = by(*v, usize::from(at));
    }
    (block, n != 0)
}

/// Eight transforms beside each other.
#[inline(always)]
fn transform(s: &[[i32; 8]; 8]) -> [[i32; 8]; 8] {
    let mut d = [[0; 8]; 8];
    for i in 0..8 {
        let m = |a: i32, b: i32| a.wrapping_mul(b) >> 11;
        let (a0, a1) = (s[0][i] + s[4][i], s[0][i] - s[4][i]);
        let (a2, a3) = (s[2][i] + s[6][i], m(2896, s[2][i] - s[6][i]));
        let (a4, a5) = (s[5][i] + s[3][i], s[5][i] - s[3][i]);
        let (a6, a7) = (s[1][i] + s[7][i], s[1][i] - s[7][i]);
        let b0 = a4 + a6;
        let b1 = m(3784, a5 + a7);
        let b2 = m(-5352, a5) - b0 + b1;
        let b3 = m(2896, a6 - a4) - b2;
        let b4 = m(2217, a7) + b3 - b1;
        d[0][i] = a0 + a2 + b0;
        d[1][i] = a1 + a3 - a2 + b2;
        d[2][i] = a1 - a3 + a2 + b3;
        d[3][i] = a0 - a2 - b4;
        d[4][i] = a0 - a2 + b4;
        d[5][i] = a1 - a3 + a2 - b3;
        d[6][i] = a1 + a3 - a2 - b2;
        d[7][i] = a0 + a2 - b0;
    }
    d
}

#[inline(always)]
fn turned(s: &[[i32; 8]; 8]) -> [[i32; 8]; 8] {
    std::array::from_fn(|y| std::array::from_fn(|x| s[x][y]))
}

/// The pixels (or the differences) of a block's coefficients.
fn pixels((block, more): ([[i32; 8]; 8], bool)) -> [[u8; 8]; 8] {
    if !more {
        return [[((block[0][0] + 0x7f) >> 8) as u8; 8]; 8];
    }
    let rows = turned(&transform(&turned(&transform(&block))));
    rows.map(|r| r.map(|v| ((v + 0x7f) >> 8) as u8))
}

/// The differences of a block given bit by bit, the highest first, `left` of them set at most.
/// They are bytes with a sign, and so is the bit's worth: from 128 on it is negative, and stays so
/// as it is halved, as in the library.
fn residue(b: &mut Bits, mut left: i32) -> [[i8; 8]; 8] {
    let mut block = [0i8; 64];
    let mut found = [0u8; 64];
    let mut n = 0;
    let mut list = List::new(&[
        (4, Group::Sixteen),
        (24, Group::Sixteen),
        (44, Group::Sixteen),
        (0, Group::Four),
    ]);
    let steps = b.get(3);
    'all: for step in 0..=steps {
        let bit = (1u8 << steps) as i8 >> step;
        for &at in &found[..n] {
            if b.bit() {
                let v = &mut block[usize::from(at)];
                *v = if *v < 0 {
                    v.wrapping_sub(bit)
                } else {
                    v.wrapping_add(bit)
                };
                left -= 1;
                if left < 0 {
                    break 'all;
                }
            }
        }
        let on = list.pass(b, |b, c| {
            let at = SCAN[usize::from(c & 63)];
            found[n & 63] = at;
            n = (n + 1).min(64);
            block[usize::from(at)] = b.signed(i32::from(bit)) as i8;
            left -= 1;
            left >= 0
        });
        if !on {
            break;
        }
    }
    std::array::from_fn(|y| std::array::from_fn(|x| block[8 * y + x]))
}

/// A block's rows at `at`.
#[inline(always)]
fn put(to: &mut [u8], at: usize, pitch: usize, block: &[[u8; 8]; 8]) {
    let to = &mut to[at..at + 7 * pitch + 8];
    for (y, row) in block.iter().enumerate() {
        to[y * pitch..y * pitch + 8].copy_from_slice(row);
    }
}

/// A block's rows at `at`, every pixel four times.
fn put_large(to: &mut [u8], at: usize, pitch: usize, block: &[[u8; 8]; 8]) {
    let to = &mut to[at..at + 15 * pitch + 16];
    for (y, row) in block.iter().enumerate() {
        let wide: [u8; 16] = std::array::from_fn(|x| row[x / 2]);
        to[2 * y * pitch..2 * y * pitch + 16].copy_from_slice(&wide);
        to[(2 * y + 1) * pitch..(2 * y + 1) * pitch + 16].copy_from_slice(&wide);
    }
}

#[inline(always)]
fn taken(from: &[u8], at: usize, pitch: usize) -> [[u8; 8]; 8] {
    let Some(from) = from.get(at..at + 7 * pitch + 8) else {
        return [[0; 8]; 8];
    };
    std::array::from_fn(|y| {
        let r = &from[y * pitch..y * pitch + 8];
        [r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7]]
    })
}

/// A block filled in runs along one of the orders.
fn block_of_runs(
    b: &mut Bits,
    t: &Tables,
    lengths: &mut Stream<u8>,
    colors: &mut Stream<u8>,
) -> [[u8; 8]; 8] {
    let order = &t.orders[b.get(4) as usize];
    let mut block = [0u8; 64];
    let mut i = 0;
    while i < 63 {
        let same = b.bit();
        let n = usize::from(lengths.next()) + 1;
        let to = &order[i..(i + n).min(64)];
        if same {
            let v = colors.next();
            to.iter().for_each(|&o| block[usize::from(o & 63)] = v);
        } else {
            let from = colors.take(to.len());
            for (&o, &v) in to.iter().zip(from) {
                block[usize::from(o & 63)] = v;
            }
        }
        i += n;
    }
    if i == 63 {
        block[usize::from(order[63] & 63)] = colors.next();
    }
    std::array::from_fn(|y| std::array::from_fn(|x| block[8 * y + x]))
}

/// A block of two colours.
fn two_colors(colors: &mut Stream<u8>, patterns: &mut Stream<u8>) -> [[u8; 8]; 8] {
    let (first, second) = (colors.next(), colors.next());
    std::array::from_fn(|_| {
        let p = patterns.next();
        std::array::from_fn(|x| if p >> x & 1 != 0 { second } else { first })
    })
}

fn raw(colors: &mut Stream<u8>) -> [[u8; 8]; 8] {
    std::array::from_fn(|_| {
        let row = colors.take(8);
        std::array::from_fn(|x| row.get(x).copied().unwrap_or(0))
    })
}

/// Unpack one plane from `data`: how many bytes of it were read.
pub fn plane(p: &mut Plane, data: &[u8], t: &Tables) -> usize {
    let b = &mut Bits { data, at: 0 };
    let (width, pitch) = (p.width, p.pitch);
    let (small, large) = (width / 8, width / 16);
    let mut kinds = Stream::<u8>::new(small);
    let mut large_kinds = Stream::<u8>::new(large);
    let mut colors = Stream::<u8>::new(small * 64);
    let mut pattern = Stream::<u8>::new(small * 8);
    let (mut right, mut down) = (Stream::<i8>::new(small), Stream::<i8>::new(small));
    let mut own_firsts = Stream::<i16>::new(small);
    let mut other_firsts = Stream::<i16>::new(small);
    let mut lengths = Stream::<u8>::new(small * 48);
    let kinds_tree = Tree::read(b, t);
    let large_tree = Tree::read(b, t);
    let mut color_trees = Colors {
        upper: std::array::from_fn(|_| Tree::read(b, t)),
        lower: Tree::read(b, t),
        last: 0,
    };
    let pattern_tree = Tree::read(b, t);
    let right_tree = Tree::read(b, t);
    let down_tree = Tree::read(b, t);
    let lengths_tree = Tree::read(b, t);
    for row in 0..p.height / 8 {
        types(&mut kinds, &kinds_tree, b);
        types(&mut large_kinds, &large_tree, b);
        color_trees.fill(&mut colors, b);
        patterns(&mut pattern, &pattern_tree, b);
        moves(&mut right, &right_tree, b);
        moves(&mut down, &down_tree, b);
        firsts(&mut own_firsts, false, b);
        firsts(&mut other_firsts, true, b);
        runs(&mut lengths, &lengths_tree, b);
        let changed = row * p.scale / 2 * (pitch * p.scale / 16);
        let mut column = 0;
        while column < small {
            let at = 8 * (row * pitch + column);
            let kind = kinds.next();
            if kind == 0 || kind > 9 {
                if kind == 0 {
                    let block = taken(p.before, at, pitch);
                    put(p.to, at, pitch, &block);
                }
                column += 1;
                continue;
            }
            if let Some(c) = p.changed.get_mut(changed + column * p.scale / 2) {
                *c = 1;
            }
            let mut moved = || {
                let (x, y) = (right.next(), down.next());
                let from = at as isize + isize::from(y) * pitch as isize + isize::from(x);
                taken(
                    p.before,
                    usize::try_from(from).unwrap_or(usize::MAX / 2),
                    pitch,
                )
            };
            let block = match kind {
                1 => {
                    // Twice as large, two rows of blocks high: made with the first.
                    if let Some(c) = p.changed.get_mut(changed + (column + 1) * p.scale / 2) {
                        *c = 1;
                    }
                    if row & 1 == 0 {
                        let block = match large_kinds.next() {
                            3 => Some(block_of_runs(b, t, &mut lengths, &mut colors)),
                            5 => Some(pixels(coefficients(b, own_firsts.next(), t.intra))),
                            6 => Some([[colors.next(); 8]; 8]),
                            8 => Some(two_colors(&mut colors, &mut pattern)),
                            9 => Some(raw(&mut colors)),
                            _ => None,
                        };
                        if let Some(block) = block {
                            put_large(p.to, at, pitch, &block);
                        }
                    }
                    column += 2;
                    continue;
                }
                2 => moved(),
                3 => block_of_runs(b, t, &mut lengths, &mut colors),
                4 => {
                    let from = moved();
                    let n = b.get(7) as i32;
                    let more = residue(b, n);
                    std::array::from_fn(|y| {
                        std::array::from_fn(|x| from[y][x].wrapping_add(more[y][x] as u8))
                    })
                }
                5 => pixels(coefficients(b, own_firsts.next(), t.intra)),
                6 => [[colors.next(); 8]; 8],
                7 => {
                    let from = moved();
                    let more = pixels(coefficients(b, other_firsts.next(), t.inter));
                    std::array::from_fn(|y| {
                        std::array::from_fn(|x| from[y][x].wrapping_add(more[y][x]))
                    })
                }
                8 => two_colors(&mut colors, &mut pattern),
                _ => raw(&mut colors),
            };
            put(p.to, at, pitch, &block);
            column += 1;
        }
    }
    b.at.div_ceil(32) * 4
}
