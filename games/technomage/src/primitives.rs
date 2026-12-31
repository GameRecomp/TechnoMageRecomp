// SPDX-License-Identifier: MIT
//! The game's drawing of its commonest primitives on 32-bit ARM, done here instead of by the game's
//! code. The ordering table holds the PlayStation's: a kind, colours, places and texture coordinates
//! in bytes and 16 bits. A function for each kind (from the table at `0x5816e8`) makes Direct3D's
//! vertices of one, 28 bytes each: with a division for each coordinate, and its place in the buffer
//! read again for each field, some 1,600 instructions a quad and several hundred quads a frame. The
//! same vertices are written here, to the bit.

use rc_runtime::cpu::{Cpu, ECX, EDX, ESP};
use rc_runtime::dispatch::{call_original, hook};
use rc_runtime::imports::ret_cdecl;
use rc_runtime::mem::Mem;

/// The functions: a triangle and a quad with a texture and a colour at each corner, a quad with one
/// colour, a rectangle.
const TRIANGLE: u32 = 0x0053_35a0;
const QUAD: u32 = 0x0053_4fe0;
const PLAIN_QUAD: u32 = 0x0053_40d0;
const RECTANGLE: u32 = 0x0053_5cc0;

/// The vertices' buffer: where the next goes, how many still fit; the triangles in it, and the lines and
/// points, which are drawn before triangles go in.
const NEXT: u32 = 0x0080_4fa4;
const LEFT: u32 = 0x0080_4704;
const TRIANGLES: u32 = 0x0080_4924;
const LINES: u32 = 0x0080_53c4;
const DOTS: u32 = 0x0080_46f8;
/// Texture coordinates are divided by one and moved by the other; so are depths, where a primitive has
/// some. The depth of those that have none.
const TEXELS: u32 = 0x0080_4f6c;
const TEXEL_AT: u32 = 0x0080_4fa0;
const FAR: u32 = 0x0058_16a4;
const NEAR: u32 = 0x0080_5590;
const DEPTH: u32 = 0x0080_466c;
/// How bright a byte of a colour is shown; an alpha for all, if not 0; what a rectangle's places are
/// moved by.
const BRIGHT: u32 = 0x0080_4718;
const ALPHA: u32 = 0x0058_16c4;
const HALF: u32 = 0x0055_7030;

const VERTEX: usize = 28;

pub fn register() {
    hook(TRIANGLE, |c| cornered::<3>(c, TRIANGLE, 0x30, 0x36));
    hook(QUAD, |c| cornered::<4>(c, QUAD, 0x3c, 0x44));
    hook(PLAIN_QUAD, plain_quad);
    hook(RECTANGLE, rectangle);
}

/// Guest memory from an address on.
#[derive(Clone, Copy)]
struct At(*mut u8);

impl At {
    fn new(m: Mem, a: u32) -> At {
        At(m.unchecked(a))
    }

    // SAFETY (all of these): the game's own variables, the primitive it draws and the vertices'
    // buffer, which it reads and writes itself at this moment; no host reference into them is held.
    #[inline(always)]
    fn byte(self, o: usize) -> u32 {
        u32::from(unsafe { self.0.add(o).read() })
    }

    #[inline(always)]
    fn short(self, o: usize) -> i32 {
        i32::from(unsafe { self.0.add(o).cast::<i16>().read_unaligned() })
    }

    #[inline(always)]
    fn word(self, o: usize) -> u32 {
        unsafe { self.0.add(o).cast::<u32>().read_unaligned() }
    }

    #[inline(always)]
    fn put(self, o: usize, v: u32) {
        unsafe { self.0.add(o).cast::<u32>().write_unaligned(v) }
    }

    #[inline(always)]
    fn add(self, o: usize) -> At {
        At(unsafe { self.0.add(o) })
    }
}

fn single(m: Mem, a: u32) -> f32 {
    f32::from_bits(At::new(m, a).word(0))
}

/// `v / by + plus` as the game's code has it: in doubles, then a single.
#[derive(Clone, Copy)]
struct Scale {
    by: f64,
    plus: f64,
    /// `by` is a power of two (it always is): multiplied by its inverse, the same.
    times: Option<f64>,
}

impl Scale {
    fn new(m: Mem, by: u32, plus: u32) -> Scale {
        let by = single(m, by);
        let exact = by.is_normal() && by.to_bits() << 9 == 0;
        let by = f64::from(by);
        Scale {
            by,
            plus: f64::from(single(m, plus)),
            times: exact.then(|| 1.0 / by),
        }
    }

    #[inline(always)]
    fn double(self, v: i32) -> f64 {
        let v = f64::from(v);
        self.times.map_or_else(|| v / self.by, |t| v * t) + self.plus
    }

    #[inline(always)]
    fn of(self, v: i32) -> u32 {
        (self.double(v) as f32).to_bits()
    }
}

/// The primitive, and what its vertices are made with. `None`: lines or points are to be drawn first,
/// which the game's own function does.
struct Begun {
    m: Mem,
    from: At,
    to: At,
    next: u32,
    texel: Scale,
    bright: At,
    alpha: u32,
}

impl Begun {
    #[inline(always)]
    fn new(c: &Cpu) -> Option<Begun> {
        let m = c.mem();
        let var = |a: u32| At::new(m, a).word(0);
        if var(LINES) | var(DOTS) != 0 {
            return None;
        }
        let next = var(NEXT);
        Some(Begun {
            m,
            from: At::new(m, var(c.r[ESP] + 4)),
            to: At::new(m, next),
            next,
            texel: Scale::new(m, TEXELS, TEXEL_AT),
            bright: At::new(m, BRIGHT),
            alpha: var(ALPHA),
        })
    }

    /// The colour at `o`, with `alpha` unless there is one for all.
    #[inline(always)]
    fn color(&self, o: usize, alpha: u32) -> u32 {
        let of = |k: usize| self.bright.byte(self.from.byte(o + k) as usize);
        let alpha = if self.alpha != 0 {
            self.alpha
        } else {
            alpha << 24
        };
        alpha | of(0) << 16 | of(1) << 8 | of(2)
    }

    /// The one colour of a primitive: white if it shows its texture as it is.
    #[inline(always)]
    fn only_color(&self) -> u32 {
        let alpha = self.from.byte(6);
        if self.from.byte(0xf) & 1 == 0 {
            return self.color(0xc, alpha);
        }
        let alpha = if self.alpha != 0 {
            self.alpha
        } else {
            alpha << 24
        };
        alpha | 0x00ff_ffff
    }

    /// Where corners get their depth: at `o` in the primitive, two bytes each, if it has some.
    #[inline(always)]
    fn depths(&self, o: usize) -> impl Fn(usize) -> u32 {
        let from = self.from;
        let own = (from.byte(7) & 4 != 0).then(|| Scale::new(self.m, FAR, NEAR));
        let all = At::new(self.m, DEPTH).word(0);
        move |i| own.map_or(all, |s| s.of(from.short(o + 2 * i)))
    }

    #[inline(always)]
    fn vertex(&self, i: usize, place: [u32; 2], depth: u32, color: u32, texel: [u32; 2]) {
        let to = self.to.add(VERTEX * i);
        to.put(0, place[0]);
        to.put(4, place[1]);
        to.put(8, depth);
        // (1/w, at 12, is always 1 there.)
        to.put(16, color);
        to.put(20, texel[0]);
        to.put(24, texel[1]);
    }

    /// The vertices are there, a quad's four: made two triangles, and all counted.
    #[inline(always)]
    fn done<const N: usize>(self, c: &mut Cpu) {
        let (vertices, triangles) = if N == 4 { (6, 2) } else { (3, 1) };
        if N == 4 {
            for o in (VERTEX..3 * VERTEX).step_by(4) {
                self.to.put(3 * VERTEX + o, self.to.word(o));
            }
        }
        let var = |a: u32| At::new(self.m, a);
        let next = self.next + (vertices * VERTEX) as u32;
        let count = var(TRIANGLES).word(0).wrapping_add(triangles);
        let left = var(LEFT).word(0).wrapping_sub(vertices as u32);
        var(NEXT).put(0, next);
        var(TRIANGLES).put(0, count);
        var(LEFT).put(0, left);
        (c.r[ECX], c.r[EDX]) = (count, next);
        ret_cdecl(c, left);
    }
}

fn whole(v: i32) -> u32 {
    (v as f32).to_bits()
}

/// A triangle or a quad with a colour at each corner: colour, place and texture coordinates, 12 bytes a
/// corner, then the depths at `depths` and alphas at `alphas`.
#[inline(always)]
fn cornered<const N: usize>(c: &mut Cpu, function: u32, depths: usize, alphas: usize) {
    let Some(b) = Begun::new(c) else {
        return call_original(c, function);
    };
    let p = b.from;
    let depth = b.depths(depths);
    let faded = p.byte(7) & 0x10 != 0;
    let alpha = p.byte(6);
    for i in 0..N {
        let o = 0xc + 12 * i;
        let alpha = if faded {
            p.short(alphas + 2 * i) as u32
        } else {
            alpha
        };
        b.vertex(
            i,
            [whole(p.short(o + 4)), whole(p.short(o + 6))],
            depth(i),
            b.color(o, alpha),
            [
                b.texel.of(p.byte(o + 8) as i32),
                b.texel.of(p.byte(o + 9) as i32),
            ],
        );
    }
    b.done::<N>(c);
}

/// A quad with one colour: place and texture coordinates, 8 bytes a corner.
fn plain_quad(c: &mut Cpu) {
    let Some(b) = Begun::new(c) else {
        return call_original(c, PLAIN_QUAD);
    };
    let p = b.from;
    let depth = b.depths(0x30);
    let color = b.only_color();
    for i in 0..4 {
        let o = 0x10 + 8 * i;
        b.vertex(
            i,
            [whole(p.short(o)), whole(p.short(o + 2))],
            depth(i),
            color,
            [
                b.texel.of(p.byte(o + 4) as i32),
                b.texel.of(p.byte(o + 5) as i32),
            ],
        );
    }
    b.done::<4>(c);
}

/// A rectangle: its place, the texture coordinates there, its size.
fn rectangle(c: &mut Cpu) {
    let Some(b) = Begun::new(c) else {
        return call_original(c, RECTANGLE);
    };
    let p = b.from;
    let half = f64::from(single(b.m, HALF));
    let color = b.only_color();
    let depth = At::new(b.m, DEPTH).word(0);
    let sides = [0, 1].map(|k| {
        let (at, size) = (p.short(0x10 + 2 * k), p.short(0x18 + 2 * k));
        let place = |v: i32| ((f64::from(v) - half) as f32).to_bits();
        let first = b.texel.double(p.byte(0x14 + k) as i32) as f32;
        let second = (b.texel.double(size) + f64::from(first)) as f32;
        [
            (place(at), first.to_bits()),
            (place(at + size), second.to_bits()),
        ]
    });
    for i in 0..4 {
        let ((x, u), (y, v)) = (sides[0][i & 1], sides[1][i >> 1]);
        b.vertex(i, [x, y], depth, color, [u, v]);
    }
    b.done::<4>(c);
}
