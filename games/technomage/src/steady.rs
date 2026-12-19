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

use std::sync::Mutex;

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
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lens {
    scale: f32,
    centre: [f32; 2],
}

/// A projected point: the pixel the game put it on (x, y: two `i16`), where it is as the camera
/// sees it, and how it is projected.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    pixel: u32,
    at: [f32; 3],
    lens: Lens,
}

impl Point {
    /// Its place on the screen.
    fn place(&self) -> [f32; 2] {
        let by = self.lens.scale / self.at[2].min(FARTHEST);
        [0, 1].map(|k| self.at[k] * by + self.lens.centre[k])
    }
}

/// The frame's projected points.
static FRAME: Mutex<Vec<Point>> = Mutex::new(Vec::new());

fn pixel(x: i16, y: i16) -> u32 {
    u32::from(x as u16) | u32::from(y as u16) << 16
}

/// A matrix's entry before the game cut it off. It rounds down, so the matrices of tiles turned
/// by half a circle have -365 and 364 for the same number, and their common corners came to lie
/// up to some twenty units apart at the screen's sides: the middle of what it may have been is
/// 364.5 in both. (Nothing was cut off 0 and one.)
fn uncut(entry: i16) -> f64 {
    match entry {
        0 | 4096 | -4096 => f64::from(entry),
        _ => f64::from(entry) + 0.5,
    }
}

/// A point as the camera sees it, without rounding.
fn seen(point: [i16; 3], matrix: [[i16; 3]; 3], translation: [i32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|r| {
        let sum: f64 = (0..3)
            .map(|k| uncut(matrix[r][k]) * f64::from(point[k]))
            .sum();
        (sum / 4096.0 + f64::from(translation[r])) as f32
    })
}

fn note(m: Mem, points: usize) {
    if !rc_platform::render::steady() {
        return;
    }
    let matrix = m.ld32(MATRIX);
    let matrix = [0, 1, 2].map(|r| [0, 1, 2].map(|k| m.ld16(matrix + 6 * r + 2 * k) as i16));
    let translation = TRANSLATION.map(|a| m.ld32(a) as i32);
    let lens = Lens {
        scale: 2.0 * m.ld32(SCALE) as i32 as f32,
        centre: CENTER.map(|a| m.ld32(a) as i32 as f32),
    };
    let mut frame = FRAME.lock().expect("places");
    for i in 0..points {
        let p = m.ld32(POINTS[i]);
        let from = [0, 2, 4].map(|o| m.ld16(p + o) as i16);
        let at = seen(from, matrix, translation);
        // Behind the camera the game's result is no place.
        if at[2] < 1.0 {
            continue;
        }
        let to = m.ld32(PLACES[i]);
        let (x, y) = (m.ld16(to) as i16, m.ld16(to + 2) as i16);
        let point = Point {
            pixel: pixel(x, y),
            at,
            lens,
        };
        // The game cuts fractions off: the place's, the point's as the camera sees it and the
        // matrix's, which far from the middle is more. Not one whose place did not fit its 16
        // bits.
        let cut = 1.0 + from.iter().map(|v| f32::from(*v).abs()).sum::<f32>() / 8192.0;
        let off = 1.0 + cut * (lens.scale + f32::from(x).abs().max(f32::from(y).abs())) / at[2];
        let place = point.place();
        if (place[0] - f32::from(x)).abs() <= off && (place[1] - f32::from(y)).abs() <= off {
            frame.push(point);
        }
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

/// `points` in the order of `key`: short keys sorted, not the points (some ten thousand a frame).
fn sorted(points: &[Point], key: impl Fn(&Point) -> u32) -> Vec<Point> {
    let mut order: Vec<u64> = (0u64..)
        .zip(points)
        .map(|(i, p)| u64::from(key(p)) << 32 | i)
        .collect();
    order.sort_unstable();
    order.iter().map(|&o| points[o as u32 as usize]).collect()
}

/// The first of the points welded to point `i`.
fn root(of: &mut [u32], mut i: usize) -> usize {
    while of[i] as usize != i {
        of[i] = of[of[i] as usize];
        i = of[i] as usize;
    }
    i
}

/// Points within `WELD` of each other (and of ones within it of them) put in their middle.
fn weld(points: &[Point]) -> Vec<Point> {
    // From left to right, so that only the next few can be near.
    let mut points = sorted(points, |p| (p.at[0] + 1e6) as u32);
    // Each once: meshes project a corner anew for each of its faces.
    points.dedup();
    let mut of: Vec<u32> = (0..points.len() as u32).collect();
    for (i, a) in points.iter().enumerate() {
        for (j, b) in points.iter().enumerate().skip(i + 1) {
            // (Sorted by whole units.)
            if b.at[0] - a.at[0] > WELD + 1.0 {
                break;
            }
            let [x, y, z] = [0, 1, 2].map(|k| a.at[k] - b.at[k]);
            if y.abs() <= WELD && x * x + y * y + z * z <= WELD * WELD && a.lens == b.lens {
                let (p, q) = (root(&mut of, i), root(&mut of, j));
                of[p.max(q)] = p.min(q) as u32;
            }
        }
    }
    let mut sums = vec![[0f32; 4]; points.len()];
    for (i, p) in points.iter().enumerate() {
        let sum = &mut sums[root(&mut of, i)];
        for (s, v) in sum.iter_mut().zip([p.at[0], p.at[1], p.at[2], 1.0]) {
            *s += v;
        }
    }
    for (i, p) in points.iter_mut().enumerate() {
        let [x, y, z, n] = sums[root(&mut of, i)];
        p.at = [x / n, y / n, z / n];
    }
    points
}

/// Where a frame's corners are, by the pixel the game put them on.
struct Places(Vec<Point>);

impl Places {
    fn new(points: &[Point]) -> Self {
        let mut points = sorted(&weld(points), |p| p.pixel);
        points.dedup();
        Self(points)
    }

    /// The place of a corner at pixel (x, y) of a primitive about `distance` away.
    fn of(&self, x: i16, y: i16, distance: f32) -> Option<[f32; 2]> {
        let pixel = pixel(x, y);
        let from = self.0.partition_point(|p| p.pixel < pixel);
        self.0[from..]
            .iter()
            .take_while(|p| p.pixel == pixel)
            .min_by(|a, b| {
                let off = |p: &Point| (p.at[2] - distance).abs();
                off(a).total_cmp(&off(b))
            })
            .map(Point::place)
    }
}

/// Draw the frame's ordering table (`draw`) with the world's corners where they were projected.
pub fn draw(m: Mem, draw: impl FnOnce()) {
    let points = std::mem::take(&mut *FRAME.lock().expect("places"));
    if points.is_empty() {
        return draw();
    }
    let places = Places::new(&points);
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
            places.of(x as i16, y as i16, (z - near) * per)
        }),
        fill,
        draw,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENS: Lens = Lens {
        scale: 880.0,
        centre: [320.0, 240.0],
    };

    fn point(at: [f32; 3]) -> Point {
        let mut p = Point {
            pixel: 0,
            at,
            lens: LENS,
        };
        let [x, y] = p.place();
        p.pixel = pixel(x as i16, y as i16);
        p
    }

    fn on_screen(p: &Point) -> (i16, i16) {
        (p.pixel as i16, (p.pixel >> 16) as i16)
    }

    #[test]
    fn a_point_is_seen_without_rounding() {
        let matrix = [[4096, 0, 0], [0, 0, -4096], [0, 4096, 0]];
        let at = seen([3, 5, 7], matrix, [10, 20, 4000]);
        assert_eq!(at, [13.0, 13.0, 4005.0]);
        // Two tiles' matrices as found in Dreamertown, one turned by half a circle.
        let a = [[-365, 0, -201], [141, -295, -258], [-142, -295, 257]];
        let b = [[364, 0, 200], [-142, -295, 257], [141, -295, -258]];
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
        let places = Places::new(&[a, b, far, a]);
        let of = |p: &Point| {
            let (x, y) = on_screen(p);
            places.of(x, y, p.at[2]).expect("its place")
        };
        assert_eq!(of(&a), of(&b));
        assert_eq!(of(&far), far.place());
        assert_eq!(places.of(5, 5, 4768.0), None);
    }

    #[test]
    fn points_on_one_pixel_are_told_apart_by_distance() {
        let (near, far) = (point([10.0, 10.0, 2000.0]), point([25.2, 25.1, 5000.0]));
        assert_eq!(near.pixel, far.pixel);
        let places = Places::new(&[far, near]);
        let (x, y) = on_screen(&near);
        assert_eq!(places.of(x, y, 2100.0), Some(near.place()));
        assert_eq!(places.of(x, y, 4700.0), Some(far.place()));
    }
}
