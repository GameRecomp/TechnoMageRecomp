// SPDX-License-Identifier: MIT
//! Steady polygons (issue #12): the game projects its points with fractions and then puts them
//! on whole pixels of its 640 × 480 screen, so that the corners of floors and walls jump from
//! pixel to pixel as the camera moves, each at its own moment; drawn larger, by several of the
//! screen's pixels. Here the places are kept as they were projected, and the world is drawn with
//! them. The game's own numbers stay whole: what it culls, hits and points at is as before.
//!
//! No gap may open between polygons that met on a whole pixel. Two meshes' common corner is not
//! quite the same point in both: the game rounds each mesh's matrix down, which is put right as
//! far as it can be (`uncut`), and what is left is a few units (a tile is 2048 wide), up to a
//! pixel on the screen, which the whole pixels hid or showed as it came. So points that lie so near each other in space are one
//! (`weld`), wherever the camera is. What lies open in the level itself, between two objects
//! that only seem to touch, the renderer fills (`rc_platform::gpu::Draw::fill`).

use std::sync::{Arc, Mutex};

use rc_runtime::cpu::Cpu;
use rc_runtime::dispatch::call_original;
use rc_runtime::mem::Mem;

/// One point and three points projected, as the PlayStation's geometry processor does
/// (`RTPS`, `RTPT`): from the registers to the registers below.
pub const PROJECT_ONE: u32 = 0x0053_bb70;
pub const PROJECT_THREE: u32 = 0x0053_bcf0;

/// Pointers to the three points (3 × `i16` each) and to the matrix (3 × 3 `i16`, 4096 is one).
const POINTS: [u32; 3] = [0x014f_c688, 0x014f_c690, 0x014f_c68c];
const MATRIX: u32 = 0x014f_c67c;
const TRANSLATION: [u32; 3] = [0x014f_c754, 0x014f_c758, 0x014f_c75c];
/// The projection's centre on the screen and half its scale.
const CENTER: [u32; 2] = [0x014f_c7a0, 0x014f_c7a4];
const SCALE: u32 = 0x014f_c7a8;
/// Pointers to the results: where on the screen (2 × `i16`).
const PLACES: [u32; 3] = [0x014f_c660, 0x014f_c658, 0x014f_c65c];
/// Farther away the game takes this distance.
const FARTHEST: f32 = 65536.0;

/// The depth of an ordering table's bucket as the renderer makes it: `bucket / this + that`;
/// and that of a distance: `distance / 4 / this + that`.
const BUCKET_DEPTH: [u32; 2] = [0x0058_16a0, 0x0080_558c];
const DISTANCE_DEPTH: [u32; 2] = [0x0058_16a4, 0x0080_5590];

/// Points at most this far from each other in space are one. Counted in four worlds: the same
/// corner in two meshes is up to some 8 units apart, different corners from 16 on.
const WELD: f32 = 12.0;

/// The background's bucket, the last one: an opening between two objects is filled before it.
const BACKGROUND_BUCKET: f32 = 1023.0;

/// What a point is projected with: the scale and the centre on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Lens {
    scale: f32,
    centre: [f32; 2],
}

impl Lens {
    /// Where on the screen a point is that the camera sees at `at`.
    fn place(&self, at: [f32; 3]) -> [f32; 2] {
        let by = self.scale / at[2].min(FARTHEST);
        [0, 1].map(|k| at[k] * by + self.centre[k])
    }
}

/// A projected point: the pixel the game put it on (x, y: two `i16`), where it is as the camera
/// sees it, and which lens projected it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    pixel: u32,
    at: [f32; 3],
    lens: u32,
}

/// The game's registers a point is projected with: the matrix, the translation, the scale and
/// the centre.
type Registers = ([i16; 9], [i32; 6]);

/// The frame's projected points (some ten thousand), and what the next ones are projected with:
/// worked out anew only when the game's registers change.
#[derive(Default)]
struct Frame {
    points: Vec<Point>,
    lenses: Vec<Lens>,
    registers: Registers,
    matrix: [[f32; 3]; 3],
    translation: [f32; 3],
    /// The last frame's places: their memory is used again.
    places: Places,
}

static FRAME: Mutex<Option<Frame>> = Mutex::new(None);

fn pixel(x: i16, y: i16) -> u32 {
    u32::from(x as u16) | u32::from(y as u16) << 16
}

/// A matrix's entry before the game cut it off. It rounds down, so the matrices of tiles turned
/// by half a circle have -365 and 364 for the same number, and their common corners came to lie
/// up to some twenty units apart at the screen's sides: the middle of what it may have been is
/// 364.5 in both. (Nothing was cut off 0 and one.)
fn uncut(entry: i16) -> f32 {
    match entry {
        0 | 4096 | -4096 => f32::from(entry) / 4096.0,
        _ => (f32::from(entry) + 0.5) / 4096.0,
    }
}

impl Frame {
    /// The game's registers as they are now, if they changed.
    fn set(&mut self, now: Registers) {
        if now == self.registers && !self.lenses.is_empty() {
            return;
        }
        self.registers = now;
        let (matrix, rest) = now;
        self.matrix = [0, 1, 2].map(|r| [0, 1, 2].map(|k| uncut(matrix[3 * r + k])));
        self.translation = [0, 1, 2].map(|r| rest[r] as f32);
        let lens = Lens {
            scale: 2.0 * rest[3] as f32,
            centre: [rest[4] as f32, rest[5] as f32],
        };
        if self.lenses.last() != Some(&lens) {
            self.lenses.push(lens);
        }
    }

    /// A point as the camera sees it, without rounding.
    fn seen(&self, point: [i16; 3]) -> [f32; 3] {
        let p = point.map(f32::from);
        let row = |r: usize| {
            let m = &self.matrix[r];
            m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + self.translation[r]
        };
        [row(0), row(1), row(2)]
    }

    /// Keep a point the game projected to pixel (x, y).
    fn note(&mut self, from: [i16; 3], x: i16, y: i16) {
        let at = self.seen(from);
        // Behind the camera the game's result is no place.
        if at[2] < 1.0 {
            return;
        }
        let lens = self.lenses.len() - 1;
        let (by, [px, py]) = (self.lenses[lens].scale, self.lenses[lens].place(at));
        let (fx, fy) = (f32::from(x), f32::from(y));
        // The game cuts fractions off: the place's, the point's as the camera sees it and the
        // matrix's, which far from the middle is more. Not one whose place did not fit its 16
        // bits.
        let sum: i32 = from.iter().map(|&v| i32::from(v).abs()).sum();
        let cut = 1.0 + sum as f32 / 8192.0;
        let off = 1.0 + cut * (by + fx.abs().max(fy.abs())) / at[2];
        if (px - fx).abs() <= off && (py - fy).abs() <= off {
            self.points.push(Point {
                pixel: pixel(x, y),
                at,
                lens: lens as u32,
            });
        }
    }
}

fn note(m: Mem, points: usize) {
    if !rc_platform::render::steady() {
        return;
    }
    let matrix = m.ld32(MATRIX);
    let matrix = std::array::from_fn(|k| m.ld16(matrix + 2 * k as u32) as i16);
    let [tx, ty, tz] = TRANSLATION;
    let rest = [tx, ty, tz, SCALE, CENTER[0], CENTER[1]].map(|a| m.ld32(a) as i32);
    let mut frame = FRAME.lock().expect("places");
    let frame = frame.get_or_insert_with(Frame::default);
    frame.set((matrix, rest));
    for i in 0..points {
        let (from, to) = (m.ld32(POINTS[i]), m.ld32(PLACES[i]));
        let from = [0, 2, 4].map(|o| m.ld16(from + o) as i16);
        frame.note(from, m.ld16(to) as i16, m.ld16(to + 2) as i16);
    }
}

pub fn project_one(c: &mut Cpu) {
    call_original(c, PROJECT_ONE);
    note(c.mem(), 1);
}

pub fn project_three(c: &mut Cpu) {
    call_original(c, PROJECT_THREE);
    note(c.mem(), 3);
}

/// No point (the end of a chain).
const END: u32 = u32::MAX;

/// Chains of points by a number (hashed): the first of each chain and the next of each point.
#[derive(Default)]
struct Chains {
    heads: Vec<u32>,
    next: Vec<u32>,
}

impl Chains {
    fn clear(&mut self, points: usize) {
        self.heads.clear();
        self.heads.resize(points.next_power_of_two().max(1024), END);
        self.next.clear();
    }

    fn slot(&self, number: u32) -> usize {
        let bits = self.heads.len().trailing_zeros();
        (number.wrapping_mul(0x9e37_79b1) >> (32 - bits)) as usize
    }

    /// Put the next point (they come in order) into the chain of `number`.
    fn push(&mut self, number: u32) {
        let slot = self.slot(number);
        self.next.push(self.heads[slot]);
        self.heads[slot] = self.next.len() as u32 - 1;
    }

    /// The points of `number`'s chain, and others whose hash is the same.
    fn of(&self, number: u32) -> impl Iterator<Item = usize> + '_ {
        let mut i = self.heads[self.slot(number)];
        std::iter::from_fn(move || {
            let now = (i != END).then_some(i as usize)?;
            i = self.next[now];
            Some(now)
        })
    }
}

/// The first of the points welded to point `i`.
fn root(of: &mut [u32], mut i: usize) -> usize {
    while of[i] as usize != i {
        of[i] = of[of[i] as usize];
        i = of[i] as usize;
    }
    i
}

/// Where a frame's corners are, by the pixel the game put them on.
#[derive(Default)]
struct Places {
    points: Vec<Point>,
    chains: Chains,
    /// The first point of those each is one with.
    of: Vec<u32>,
    /// For the first points: the sum of those welded to it and their number; then the place on
    /// the screen and the distance of their middle.
    welded: Vec<[f32; 4]>,
}

impl Places {
    /// Points within `WELD` of each other (and of ones within it of them) are put in their
    /// middle. Nothing is sorted: each point is compared with those before it in its square of
    /// the camera's view, and in the next one where that is near.
    fn fill(&mut self, points: &[Point], lenses: &[Lens]) {
        // A square is larger than `WELD`, so one or two of them each way.
        const SQUARE: f32 = 64.0;
        let square = |v: f32| (v * (1.0 / SQUARE) + 1024.0) as i32 as u32;
        self.points.clear();
        self.of.clear();
        self.chains.clear(points.len());
        'points: for a in points {
            let i = self.points.len();
            let (x0, x1) = (square(a.at[0] - WELD), square(a.at[0] + WELD));
            let (y0, y1) = (square(a.at[1] - WELD), square(a.at[1] + WELD));
            let mut first = i;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    for j in self.chains.of(x | y << 16) {
                        let b = &self.points[j];
                        let d = [0, 1, 2].map(|k| a.at[k] - b.at[k]);
                        if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > WELD * WELD || a.lens != b.lens
                        {
                            continue;
                        }
                        // Each once: meshes project a corner anew for each of its faces.
                        if a == b {
                            // (What it was welded to so far is near that one, too.)
                            continue 'points;
                        }
                        let r = root(&mut self.of, j);
                        if first == i {
                            first = r;
                        } else if r != first {
                            let (low, high) = (r.min(first), r.max(first));
                            self.of[high] = low as u32;
                            first = low;
                        }
                    }
                }
            }
            self.points.push(*a);
            self.of.push(first as u32);
            self.chains.push(square(a.at[0]) | square(a.at[1]) << 16);
        }
        self.welded.clear();
        self.welded.resize(self.points.len(), [0.0; 4]);
        self.chains.clear(self.points.len());
        for i in 0..self.points.len() {
            let r = root(&mut self.of, i);
            self.of[i] = r as u32;
            let p = &self.points[i];
            let sum = &mut self.welded[r];
            for (s, v) in sum.iter_mut().zip([p.at[0], p.at[1], p.at[2], 1.0]) {
                *s += v;
            }
            self.chains.push(p.pixel);
        }
        for (i, p) in self.points.iter().enumerate() {
            if self.of[i] as usize == i {
                let [x, y, z, n] = self.welded[i];
                let at = [x / n, y / n, z / n];
                let [x, y] = lenses[p.lens as usize].place(at);
                self.welded[i] = [x, y, at[2], n];
            }
        }
    }

    /// The place of a corner at pixel (x, y) of a primitive about `distance` away.
    fn of(&self, x: i16, y: i16, distance: f32) -> Option<[f32; 2]> {
        let pixel = pixel(x, y);
        let mut best: Option<(f32, [f32; 2])> = None;
        for i in self.chains.of(pixel) {
            if self.points[i].pixel != pixel {
                continue;
            }
            let [x, y, far, _] = self.welded[self.of[i] as usize];
            let off = (far - distance).abs();
            if best.is_none_or(|b| off < b.0) {
                best = Some((off, [x, y]));
            }
        }
        best.map(|b| b.1)
    }
}

/// Draw the frame's ordering table (`draw`) with the world's corners where they were projected.
pub fn draw(m: Mem, draw: impl FnOnce()) {
    let mut places = {
        let mut frame = FRAME.lock().expect("places");
        let Some(frame) = frame.as_mut().filter(|f| !f.points.is_empty()) else {
            return draw();
        };
        let mut places = std::mem::take(&mut frame.places);
        places.fill(&frame.points, &frame.lenses);
        frame.points.clear();
        frame.lenses.clear();
        Arc::new(places)
    };
    let of = places.clone();
    let f = |a: u32| f32::from_bits(m.ld32(a));
    let depth = |bucket: f32| bucket / f(BUCKET_DEPTH[0]) + f(BUCKET_DEPTH[1]);
    // The interface lies before the world's first bucket: it stays on its pixels.
    let world = depth(crate::patches::WORLD_BUCKET as f32);
    let fill = depth(BACKGROUND_BUCKET - 0.5);
    let (per, near) = (f(DISTANCE_DEPTH[0]) * 4.0, f(DISTANCE_DEPTH[1]));
    rc_hle::d3d::placed(
        Box::new(move |[x, y, z]| {
            // The renderer makes its vertices of the game's whole numbers.
            if z < world || x != x.trunc() || y != y.trunc() {
                return None;
            }
            of.of(x as i16, y as i16, (z - near) * per)
        }),
        fill,
        draw,
    );
    // The drawing has let go of them: their memory for the next frame.
    if let (Some(places), Some(frame)) = (
        Arc::get_mut(&mut places),
        FRAME.lock().expect("places").as_mut(),
    ) {
        frame.places = std::mem::take(places);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENS: Lens = Lens {
        scale: 880.0,
        centre: [320.0, 240.0],
    };

    fn point(at: [f32; 3]) -> Point {
        let [x, y] = LENS.place(at);
        Point {
            pixel: pixel(x as i16, y as i16),
            at,
            lens: 0,
        }
    }

    fn places(points: &[Point]) -> Places {
        let mut p = Places::default();
        // Twice: what a frame before left does not count.
        p.fill(&[point([7.0, 7.0, 900.0]); 3], &[LENS]);
        p.fill(points, &[LENS]);
        p
    }

    fn on_screen(p: &Point) -> (i16, i16) {
        (p.pixel as i16, (p.pixel >> 16) as i16)
    }

    #[test]
    fn a_point_is_seen_without_rounding() {
        let seen = |point, matrix, translation: [i32; 3]| {
            let mut f = Frame::default();
            let [x, y, z] = translation;
            f.set((matrix, [x, y, z, 440, 320, 240]));
            f.seen(point)
        };
        let matrix = [4096, 0, 0, 0, 0, -4096, 0, 4096, 0];
        assert_eq!(
            seen([3, 5, 7], matrix, [10, 20, 4000]),
            [13.0, 13.0, 4005.0]
        );
        // Two tiles' matrices as found in Dreamertown, one turned by half a circle.
        let a = [-365, 0, -201, 141, -295, -258, -142, -295, 257];
        let b = [364, 0, 200, -142, -295, 257, 141, -295, -258];
        let middle = [0, -10, 3513];
        assert_eq!(
            seen([9000, 4000, 20000], a, middle),
            seen([-9000, 4000, -20000], b, middle)
        );
    }

    #[test]
    fn a_corner_of_two_meshes_is_one_place() {
        // As found in Dreamertown: the same corner in two tiles, on two pixels.
        let (a, b) = (
            point([-646.5, -1256.1, 4768.0]),
            point([-642.9, -1259.5, 4762.0]),
        );
        let far = point([-646.5, -1230.0, 4768.0]);
        let places = places(&[a, b, far, a]);
        let of = |p: &Point| {
            let (x, y) = on_screen(p);
            places.of(x, y, p.at[2]).expect("its place")
        };
        assert_eq!(of(&a), of(&b));
        assert_eq!(of(&far), LENS.place(far.at));
        assert_eq!(places.of(5, 5, 4768.0), None);
        assert_eq!(places.points.len(), 3, "each point once");
    }

    #[test]
    fn points_on_one_pixel_are_told_apart_by_distance() {
        let (near, far) = (point([10.0, 10.0, 2000.0]), point([25.2, 25.1, 5000.0]));
        assert_eq!(near.pixel, far.pixel);
        let places = places(&[far, near]);
        let (x, y) = on_screen(&near);
        assert_eq!(places.of(x, y, 2100.0), Some(LENS.place(near.at)));
        assert_eq!(places.of(x, y, 4700.0), Some(LENS.place(far.at)));
    }

    /// The squares find what comparing every point with every other finds.
    #[test]
    fn welded_as_if_all_were_compared() {
        let mut seed = 1u32;
        let mut next = |to: f32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0 * to
        };
        // Around the squares' borders and on both sides of the middle.
        let points: Vec<Point> = (0..600)
            .map(|_| {
                point([
                    next(300.0) - 150.0,
                    next(300.0) - 150.0,
                    3000.0 + next(60.0),
                ])
            })
            .collect();
        let mut of: Vec<usize> = (0..points.len()).collect();
        for i in 0..points.len() {
            for j in 0..i {
                let d: f32 = (0..3)
                    .map(|k| (points[i].at[k] - points[j].at[k]).powi(2))
                    .sum();
                if d <= WELD * WELD && of[i] != of[j] {
                    let (from, to) = (of[i], of[j]);
                    of.iter_mut().filter(|o| **o == from).for_each(|o| *o = to);
                }
            }
        }
        let p = places(&points);
        assert_eq!(p.points.len(), points.len());
        let mut groups = 0;
        for i in 0..points.len() {
            groups += usize::from(p.of[i] as usize == i);
            for j in 0..i {
                assert_eq!(of[i] == of[j], p.of[i] == p.of[j], "points {i} and {j}");
            }
        }
        assert!((50..550).contains(&groups), "{groups} groups");
    }
}
