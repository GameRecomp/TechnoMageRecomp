// SPDX-License-Identifier: MIT
//! The projection of the game's points (`steady::PROJECT_ONE`, `PROJECT_THREE`) on 32-bit ARM, done
//! here instead of by the game's code: some thousand calls a frame, each a rotation, a shift and
//! two divisions a point, which were a good part of a frame on the PlayStation Vita. The same whole
//! numbers in the same places, the registers the functions leave among them.

use rc_runtime::cpu::{Cpu, ECX, EDX};
use rc_runtime::imports::ret_cdecl;
use rc_runtime::mem::Mem;

use crate::steady::{CENTER, DISTANCES, MATRIX, PLACES, POINTS, SCALE, TRANSLATION};

/// Where the game keeps a point as the camera sees it: the last one, the same again, and the same
/// once more when it is done.
const SEEN: [[u32; 3]; 3] = [
    [0x014f_c5d0, 0x014f_c628, 0x014f_c62c],
    [0x014f_c6e4, 0x014f_c6e8, 0x014f_c6ec],
    [0x014f_c724, 0x014f_c728, 0x014f_c72c],
];
/// Twice the scale.
const TWICE: u32 = 0x014f_c648;
/// Copied by the projection of three.
const COPIED: [u32; 2] = [0x014f_c700, 0x014f_c70c];
/// Farther away the game takes this distance.
const FARTHEST: i32 = 0x1_0000;

/// The game's variables are reached from here.
const FROM: u32 = 0x014f_c5c0;

/// The game's variables, and what its pointers name.
#[derive(Clone, Copy)]
struct Vars {
    m: Mem,
    from: *mut u8,
}

impl Vars {
    fn new(m: Mem) -> Vars {
        Vars {
            m,
            from: m.unchecked(FROM),
        }
    }

    // SAFETY (all of these): variables of the game's and what its own code reads and writes through
    // them at this moment; the memory lives for the program, and no host reference into it is held.
    #[inline(always)]
    fn get(self, a: u32) -> u32 {
        unsafe {
            self.from
                .add((a - FROM) as usize)
                .cast::<u32>()
                .read_unaligned()
        }
    }

    #[inline(always)]
    fn set(self, a: u32, v: u32) {
        unsafe {
            self.from
                .add((a - FROM) as usize)
                .cast::<u32>()
                .write_unaligned(v);
        }
    }

    /// Three numbers of 16 bits at guest address `a`.
    #[inline(always)]
    fn three(self, a: u32) -> [i32; 3] {
        let p = self.m.unchecked(a).cast::<i16>();
        [0, 1, 2].map(|k| i32::from(unsafe { p.add(k).read_unaligned() }))
    }

    /// A place (two numbers of 16 bits) or a distance written at guest address `a`.
    #[inline(always)]
    fn put(self, a: u32, v: u32) {
        unsafe { self.m.unchecked(a).cast::<u32>().write_unaligned(v) }
    }
}

/// The points the game is about to project.
#[inline(always)]
pub fn given<const N: usize>(m: Mem) -> [[i32; 3]; N] {
    let v = Vars::new(m);
    let mut out = [[0; 3]; N];
    for (out, from) in out.iter_mut().zip(POINTS) {
        *out = v.three(v.get(from));
    }
    out
}

/// `points` projected as the game's function for so many does.
#[inline(always)]
pub fn points<const N: usize>(c: &mut Cpu, points: &[[i32; 3]; N]) {
    let v = Vars::new(c.mem());
    let matrix = v.get(MATRIX);
    let rows = [v.three(matrix), v.three(matrix + 6), v.three(matrix + 12)];
    let [sx, sy, sz] = TRANSLATION;
    let shift = [v.get(sx) as i32, v.get(sy) as i32, v.get(sz) as i32];
    let centre = [v.get(CENTER[0]) as i32, v.get(CENTER[1]) as i32];
    let twice = (v.get(SCALE) as i32).wrapping_mul(2);
    let mut at = [0i32; 3];
    let mut distances = [0i32; N];
    for i in 0..N {
        let p = &points[i];
        for r in 0..3 {
            let sum = rows[r][0]
                .wrapping_mul(p[0])
                .wrapping_add(rows[r][1].wrapping_mul(p[1]))
                .wrapping_add(rows[r][2].wrapping_mul(p[2]));
            at[r] = (sum >> 12).wrapping_add(shift[r]);
        }
        let distance = at[2].clamp(1, FARTHEST);
        distances[i] = distance;
        // (The processor divides no integers, and doubles in 25 cycles: once for both. The inverse is a
        // little off, by far less than a quarter of 1 / `distance`. So a quarter is put on the number
        // divided, away from 0: a whole quotient stays above its number, and none gets to the next.)
        let inverse = 1.0 / f64::from(distance);
        let over = |v: i32| {
            let v = f64::from(v);
            (v + 0.25f64.copysign(v)) * inverse
        };
        let x = over(twice.wrapping_mul(at[0]));
        let y = over(twice.wrapping_mul(at[1]));
        // SAFETY: numbers that fit: at most as large as the 32 bits divided.
        let (x, y) = unsafe { (x.to_int_unchecked::<i32>(), y.to_int_unchecked::<i32>()) };
        let x = x.wrapping_add(centre[0]) as u32 & 0xffff;
        let y = (y.wrapping_add(centre[1]) as u32) << 16;
        v.put(v.get(PLACES[i]), x | y);
    }
    for i in 0..N {
        v.put(v.get(DISTANCES[i]), (distances[i] >> 2) as u32);
    }
    v.set(TWICE, twice as u32);
    let [x, y, z] = [at[0] as u32, at[1] as u32, at[2] as u32];
    for [a, b, c] in SEEN {
        v.set(a, x);
        v.set(b, y);
        v.set(c, z);
    }
    if N == 3 {
        v.set(COPIED[1], v.get(COPIED[0]));
        (c.r[ECX], c.r[EDX]) = (x, y);
        ret_cdecl(c, z);
    } else {
        (c.r[ECX], c.r[EDX]) = (y, z);
        ret_cdecl(c, x);
    }
}
