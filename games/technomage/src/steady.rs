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
//!
//! People and creatures are flat pictures around one projected point, at whole pixels from it:
//! they are moved as that point is (`character`), or they would jitter on the steady ground.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicI32};
use std::sync::{Arc, Mutex};

use rc_runtime::cpu::{Cpu, ESP};
#[cfg(not(target_arch = "arm"))]
use rc_runtime::dispatch::call_original;
use rc_runtime::mem::Mem;

/// One point and three points projected, as the PlayStation's geometry processor does
/// (`RTPS`, `RTPT`): from the registers to the registers below.
pub const PROJECT_ONE: u32 = 0x0053_bb70;
pub const PROJECT_THREE: u32 = 0x0053_bcf0;

/// Pointers to the three points (3 × `i16` each) and to the matrix (3 × 3 `i16`, 4096 is one).
pub(crate) const POINTS: [u32; 3] = [0x014f_c688, 0x014f_c690, 0x014f_c68c];
pub(crate) const MATRIX: u32 = 0x014f_c67c;
pub(crate) const TRANSLATION: [u32; 3] = [0x014f_c754, 0x014f_c758, 0x014f_c75c];
/// The projection's centre on the screen and half its scale.
pub(crate) const CENTER: [u32; 2] = [0x014f_c7a0, 0x014f_c7a4];
pub(crate) const SCALE: u32 = 0x014f_c7a8;
/// Pointers to the results: where on the screen (2 × `i16`).
pub(crate) const PLACES: [u32; 3] = [0x014f_c660, 0x014f_c658, 0x014f_c65c];
/// And to the distances, a quarter of them (`i32`).
pub(crate) const DISTANCES: [u32; 3] = [0x014f_c638, 0x014f_c640, 0x014f_c63c];
/// Farther away the game takes this distance.
const FARTHEST: f32 = 65536.0;

/// The depth of an ordering table's bucket as the renderer makes it: `bucket / this + that`;
/// and that of a distance: `distance / 4 / this + that`.
const BUCKET_DEPTH: [u32; 2] = [0x0058_16a0, 0x0080_558c];
const DISTANCE_DEPTH: [u32; 2] = [0x0058_16a4, 0x0080_5590];

/// The world the game is in, from 1 on.
const WORLD_NUMBER: u32 = 0x0056_3c6c;

/// The level of that world, from 1 on.
const STAGE: u32 = 0x0056_3c70;
/// Dreamertown at night: a storm.
const STORM: (u32, u32) = (1, 12);

/// What the game's textures show (made from all its levels: docs/RESEARCH.md).
const MATERIALS: &str = include_str!("../materials.txt");

/// Where the camera is, in the world's units by 256 (three `i32`).
const CAMERA_AT: u32 = 0x0059_8ac0;

/// How the camera is turned (rows of length 1), how much smaller it sees the world, its matrix the other
/// way round, and how far it
/// stands off.
type Turned = ([[f32; 3]; 3], f32, [[f32; 3]; 3], [f32; 3]);

/// The level's lens and camera as it was drawn with this frame, for the extended graphics.
static LEVEL_LENS: Mutex<Option<(Lens, Option<Turned>)>> = Mutex::new(None);

/// The camera's turn from the matrix the level's last corners were projected with; none if it is
/// something else's (its rows are not of one length).
fn turned(m: Mem) -> Option<Turned> {
    let matrix = m.ld32(MATRIX);
    let row =
        |r: u32| [0, 1, 2].map(|c| f32::from(m.ld16(matrix + 2 * (3 * r + c)) as i16) / 4096.0);
    let rows = [row(0), row(1), row(2)];
    let long = rows.map(|r| r.iter().map(|v| v * v).sum::<f32>().sqrt());
    let shrink = (long[0] + long[1] + long[2]) / 3.0;
    if shrink < 1e-3 || long.iter().any(|l| (l / shrink - 1.0).abs() > 0.05) {
        return None;
    }
    let turn = [0, 1, 2].map(|r| rows[r].map(|v| v / long[r]));
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let c = [
        cross(rows[1], rows[2]),
        cross(rows[2], rows[0]),
        cross(rows[0], rows[1]),
    ];
    let by = (0..3).map(|k| rows[0][k] * c[0][k]).sum::<f32>();
    if by.abs() < 1e-9 {
        return None;
    }
    let back = [0, 1, 2].map(|k| [c[0][k] / by, c[1][k] / by, c[2][k] / by]);
    Some((
        turn,
        shrink,
        back,
        TRANSLATION.map(|a| m.ld32(a) as i32 as f32),
    ))
}

/// After the level's geometry was projected: with what.
pub fn note_lens(m: Mem) {
    if rc_platform::render::extended() == 0 {
        return;
    }
    let at = |a: u32| m.ld32(a) as i32 as f32;
    let lens = Lens {
        scale: 2.0 * at(SCALE),
        centre: CENTER.map(at),
    };
    *LEVEL_LENS.lock().expect("lens") = Some((lens, turned(m)));
}

/// Before the frame's table is drawn: what it shows, if it shows a level.
pub fn tell_scene(m: Mem) {
    if rc_platform::render::extended() == 0 {
        return;
    }
    let Some((lens, turned)) = LEVEL_LENS.lock().expect("lens").take() else {
        return;
    };
    static TOLD: std::sync::Once = std::sync::Once::new();
    TOLD.call_once(|| rc_platform::gpu::materials::set_materials(MATERIALS));
    // (Not known: as the camera stands most of the time.)
    const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let (turn, shrink, back, away) = turned.unwrap_or((
        [[1.0, 0.0, 0.0], [0.0, -HALF, -HALF], [0.0, -HALF, HALF]],
        0.1,
        [
            [10.0, 0.0, 0.0],
            [0.0, -10.0 * HALF, -10.0 * HALF],
            [0.0, -10.0 * HALF, 10.0 * HALF],
        ],
        [0.0, 0.0, 2000.0],
    ));
    let f = |a: u32| f32::from_bits(m.ld32(a));
    let depth = |bucket: f32| bucket / f(BUCKET_DEPTH[0]) + f(BUCKET_DEPTH[1]);
    rc_platform::render::set_scene(rc_platform::render::Scene {
        scale: lens.scale,
        centre: lens.centre,
        per: 4.0 * f(DISTANCE_DEPTH[0]),
        least: f(DISTANCE_DEPTH[1]),
        world: [
            depth(crate::patches::RADAR_LAST_BUCKET as f32 + 1.0),
            depth(BACKGROUND_BUCKET - 0.5),
        ],
        number: m.ld32(WORLD_NUMBER),
        time: (rc_runtime::clock::ticks_ms() % 1_000_000) as f32 / 1000.0,
        turn,
        shrink,
        back,
        away,
        camera: [0, 4, 8].map(|o| m.ld32(CAMERA_AT + o) as i32 as f32 / 256.0),
        wind: if (m.ld32(WORLD_NUMBER), m.ld32(STAGE)) == STORM {
            3.0
        } else {
            1.0
        },
    });
}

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
    /// The characters' pictures: the arena's part their primitives are in, and how they are moved;
    /// the last character's and the hero's.
    characters: Vec<((u32, u32), Moved)>,
    /// The last three points projected at once: where they are and the pixels the game has.
    corners: Option<[Corner; 3]>,
    last: Option<Moved>,
    hero: Option<Moved>,
    /// The last frame's places: their memory is used again.
    places: Places,
}

/// How far a flat picture is moved, and its distance.
#[derive(Clone, Copy)]
struct Moved {
    by: [f32; 2],
    distance: f32,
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
    fn seen(&self, point: [i32; 3]) -> [f32; 3] {
        let p = point.map(|v| v as f32);
        let row = |r: usize| {
            let m = &self.matrix[r];
            m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + self.translation[r]
        };
        [row(0), row(1), row(2)]
    }

    /// Keep a point the game projected to pixel (x, y). Where it is on the screen, if that is known.
    fn note(&mut self, from: [i32; 3], x: i16, y: i16) -> Option<[f32; 2]> {
        let at = self.seen(from);
        // Behind the camera the game's result is no place.
        if at[2] < 1.0 {
            return None;
        }
        let lens = self.lenses.len() - 1;
        let (by, [px, py]) = (self.lenses[lens].scale, self.lenses[lens].place(at));
        let (fx, fy) = (f32::from(x), f32::from(y));
        // The game cuts fractions off: the place's, the point's as the camera sees it and the
        // matrix's, which far from the middle is more. Not one whose place did not fit its 16
        // bits.
        let sum: i32 = from.iter().map(|v| v.abs()).sum();
        let cut = 1.0 + sum as f32 / 8192.0;
        let off = 1.0 + cut * (by + fx.abs().max(fy.abs())) / at[2];
        if (px - fx).abs() > off || (py - fy).abs() > off {
            return None;
        }
        self.points.push(Point {
            pixel: pixel(x, y),
            at,
            lens: lens as u32,
        });
        Some([px, py])
    }
}

/// The points about to be projected.
#[inline(always)]
#[allow(clippy::needless_return)]
fn points<const N: usize>(m: Mem) -> [[i32; 3]; N] {
    #[cfg(target_arch = "arm")]
    if true {
        return crate::project::given(m);
    }
    let mut out = [[0; 3]; N];
    for (out, from) in out.iter_mut().zip(POINTS) {
        let p = m.ld32(from);
        let of = |o: u32| i32::from(m.ld16(p + o) as i16);
        *out = [of(0), of(2), of(4)];
    }
    out
}

fn registers(m: Mem) -> Registers {
    let matrix = m.ld32(MATRIX);
    let matrix = std::array::from_fn(|k| m.ld16(matrix + 2 * k as u32) as i16);
    let [tx, ty, tz] = TRANSLATION;
    let rest = [tx, ty, tz, SCALE, CENTER[0], CENTER[1]].map(|a| m.ld32(a) as i32);
    (matrix, rest)
}

/// (`fourth`: a point that is a quad's fourth corner.)
#[inline(always)]
fn note(m: Mem, points: &[[i32; 3]], fourth: bool) {
    if rc_platform::render::steady() {
        note_places(m, points, fourth);
    }
}

fn note_places(m: Mem, points: &[[i32; 3]], fourth: bool) {
    let mut frame = FRAME.lock().expect("places");
    let frame = frame.get_or_insert_with(Frame::default);
    frame.set(registers(m));
    let mut corners = [None; 3];
    for ((&from, to), corner) in points.iter().zip(PLACES).zip(&mut corners) {
        let to = m.ld32(to);
        let pixel = [m.ld16(to) as i16, m.ld16(to + 2) as i16];
        let at = frame.note(from, pixel[0], pixel[1]);
        *corner = at.map(|at| Corner { at, pixel });
    }
    let moved = match (corners, frame.corners) {
        // Three at once are a triangle, or a quad's first; its fourth makes the other one with the last two.
        ([Some(a), Some(b), Some(c)], _) => {
            let mut all = [a, b, c];
            let moved = face(&mut all, 0..3);
            frame.corners = Some(all);
            moved
        }
        ([Some(d), None, None], Some([_, b, c])) if fourth => {
            frame.corners = None;
            face(&mut [d, b, c], 0..1)
        }
        _ => {
            frame.corners = None;
            None
        }
    };
    if let Some((i, to)) = moved {
        // It is found by its pixel when it is drawn: known at the new one, too.
        let at = frame.points.len() - points.len() + i;
        let mut point = frame.points[at];
        point.pixel = pixel(to[0], to[1]);
        frame.points.push(point);
        let place = m.ld32(PLACES[i]);
        m.st16(place, to[0] as u16);
        m.st16(place + 2, to[1] as u16);
    }
}

/// A corner: where it is on the screen, and the pixel the game put it on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Corner {
    at: [f32; 2],
    pixel: [i16; 2],
}

/// The game draws a triangle if it is turned towards the camera, which it tells by its corners' pixels:
/// of one a pixel or two thin, a twig's, now the front and now the back as the camera moves. If the
/// pixels have it the other way round than the corners are, the one of `may` that has the shortest
/// way is put on another pixel: which, and where.
fn face(corners: &mut [Corner; 3], may: std::ops::Range<usize>) -> Option<(usize, [i16; 2])> {
    let turn = |p: [[f32; 2]; 3]| {
        let [a, b, c] = p;
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let of = |c: &[Corner; 3]| turn(c.map(|c| c.pixel.map(f32::from)));
    let right = turn(corners.map(|c| c.at));
    let is = of(corners);
    // (Neither: so thin that nothing of it is seen.)
    if right.abs() < 0.01 || is * right > 0.0 || is.abs() > MOST_TURNED {
        return None;
    }
    let mut best: Option<(f32, usize, [i16; 2])> = None;
    for i in may {
        for (dx, dy) in (-2..=2).flat_map(|y| (-2..=2).map(move |x| (x, y))) {
            let mut c = *corners;
            let Corner { at, pixel } = &mut c[i];
            *pixel = [pixel[0].saturating_add(dx), pixel[1].saturating_add(dy)];
            let far = (f32::from(pixel[0]) - at[0]).powi(2) + (f32::from(pixel[1]) - at[1]).powi(2);
            let to = *pixel;
            if of(&c) * right > 0.0 && best.is_none_or(|b| far < b.0) {
                best = Some((far, i, to));
            }
        }
    }
    let (_, i, to) = best?;
    corners[i].pixel = to;
    Some((i, to))
}

/// Twice the area of a triangle whose corners' rounding may have turned it, at most: some hundred
/// pixels long, and one or two off.
const MOST_TURNED: f32 = 4000.0;

/// The game's projection of its points (as `points` read them).
#[inline(always)]
fn original<const N: usize>(c: &mut Cpu, function: u32, game: &[[i32; 3]; N]) {
    #[cfg(target_arch = "arm")]
    {
        let _ = function;
        crate::project::points(c, game);
    }
    #[cfg(not(target_arch = "arm"))]
    {
        let _ = game;
        call_original(c, function);
    }
}

pub fn project_one(c: &mut Cpu) {
    let m = c.mem();
    let mut p = points::<1>(m);
    let game = p;
    let fourth = m.ld32(c.r[ESP]) == FOURTH_RETURN;
    let far = fourth
        && IN_LEVEL.load(Relaxed)
        && beside(&mut p[0], LAST.each_ref().map(|v| v.load(Relaxed)));
    original(c, PROJECT_ONE, &game);
    if far {
        put(m, &p);
    }
    note(m, &p, fourth);
}

pub fn project_three(c: &mut Cpu) {
    let m = c.mem();
    let mut p = points::<3>(m);
    let game = p;
    let far = IN_LEVEL.load(Relaxed) && {
        let far = together(&mut p);
        for (last, v) in LAST.iter().zip(p[0]) {
            last.store(v, Relaxed);
        }
        far
    };
    original(c, PROJECT_THREE, &game);
    if far {
        put(m, &p);
    }
    note(m, &p, false);
}

// --- The level's far corners ---------------------------------------------------------------------

/// Where the projection of a quad's fourth corner returns to in the level's geometry (it projects
/// lights one by one as well, which may be anywhere).
const FOURTH_RETURN: u32 = 0x0044_962b;

/// Whether the level's geometry is being made, and the first of the last three points projected
/// (a quad's fourth is projected on its own).
static IN_LEVEL: AtomicBool = AtomicBool::new(false);
static LAST: [AtomicI32; 3] = [const { AtomicI32::new(0) }; 3];

/// `f` makes the level's geometry. Its corners are `i16` around the camera: on a wide screen,
/// with more tiles drawn, one of a piece that reaches past the last tile (16 tiles of 2048) comes
/// out on the other side of the camera, and the piece is a strip over the whole width (half
/// transparent ones of the ground, in Dreamertown at many places). It is put where it belongs.
pub fn level(f: impl FnOnce()) {
    IN_LEVEL.store(true, Relaxed);
    f();
    IN_LEVEL.store(false, Relaxed);
}

/// What an `i16` too small for its value is off by.
const ROUND: i32 = 1 << 16;

/// `p` put as near to `to` as it can be meant (along the ground: x and z); whether it moved.
#[inline(always)]
fn beside(p: &mut [i32; 3], to: [i32; 3]) -> bool {
    let mut moved = false;
    for k in [0, 2] {
        if p[k] - to[k] >= ROUND / 2 {
            p[k] -= ROUND;
            moved = true;
        } else if p[k] - to[k] < -ROUND / 2 {
            p[k] += ROUND;
            moved = true;
        }
    }
    moved
}

/// A triangle's corners as they are meant, if one came out on the other side: no piece of a level
/// is half as wide as that. Of the two sides it can be on, the one nearer to the camera.
#[inline(always)]
fn together(p: &mut [[i32; 3]; 3]) -> bool {
    let mut far = false;
    for k in [0, 2] {
        let v = [p[0][k], p[1][k], p[2][k]];
        let (low, high) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
        if high - low < ROUND / 2 {
            continue;
        }
        far = true;
        let reach = |by: [i32; 2]| {
            let at = v.map(|v| v + by[usize::from(v < 0)]);
            (at, at.map(i32::abs).into_iter().max())
        };
        let (right, left) = (reach([0, ROUND]), reach([-ROUND, 0]));
        let at = if right.1 <= left.1 { right.0 } else { left.0 };
        for (p, v) in p.iter_mut().zip(at) {
            p[k] = v;
        }
    }
    far
}

/// Project points as the game does, with its rounding, but for their size.
fn put(m: Mem, points: &[[i32; 3]]) {
    let (matrix, rest) = registers(m);
    for (i, p) in points.iter().enumerate() {
        let at = [0, 1, 2].map(|r| {
            let sum: i64 = (0..3)
                .map(|k| i64::from(matrix[3 * r + k]) * i64::from(p[k]))
                .sum();
            (sum >> 12) + i64::from(rest[r])
        });
        let distance = at[2].clamp(1, FARTHEST as i64);
        let to = m.ld32(PLACES[i]);
        for k in 0..2 {
            let v = 2 * i64::from(rest[3]) * at[k] / distance + i64::from(rest[4 + k]);
            let v = v.clamp(i64::from(i16::MIN), i64::from(i16::MAX));
            m.st16(to + 2 * k as u32, v as u16);
        }
        m.st32(m.ld32(DISTANCES[i]), (distance >> 2) as u32);
    }
}

// --- Characters ----------------------------------------------------------------------------------

/// How a flat picture is moved, at whole pixels as the game puts it together.
#[derive(Clone, Copy, PartialEq)]
pub enum With {
    /// A character's: as the first point projected for it. Its further parts (the legs' come
    /// first, the body and the head hang on them) have none of their own and go with it.
    Own { hero: bool },
    /// What belongs to the character just drawn (its shadow).
    Last,
    /// What belongs to the hero (his cape).
    Hero,
}

/// `f` puts a flat picture into the frame and tells the arena's part its primitives are in.
pub fn character(with: With, f: impl FnOnce() -> (u32, u32)) {
    let before = {
        let frame = FRAME.lock().expect("places");
        frame.as_ref().map_or(0, |f| f.points.len())
    };
    let span = f();
    let mut frame = FRAME.lock().expect("places");
    let Some(frame) = frame.as_mut() else {
        return;
    };
    let moved = match with {
        With::Own { hero } => {
            if let Some(p) = frame.points.get(before) {
                let [x, y] = frame.lenses[p.lens as usize].place(p.at);
                let (px, py) = (p.pixel as i16, (p.pixel >> 16) as i16);
                frame.last = Some(Moved {
                    by: [x - f32::from(px), y - f32::from(py)],
                    distance: p.at[2],
                });
                if hero {
                    frame.hero = frame.last;
                }
            }
            frame.last
        }
        With::Last => frame.last,
        With::Hero => frame.hero,
    };
    if let Some(moved) = moved.filter(|_| span.1 > span.0) {
        frame.characters.push((span, moved));
    }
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
    /// From this point on they are characters' corners, not projected ones.
    characters: usize,
}

/// A corner belongs to a projected point on its pixel rather than to a character's when that is
/// about as far away: no polygon of the world is as deep as this, so that all that meet there
/// agree.
const POLYGON: f32 = 400.0;

/// A corner's distance as the game has it and as it is differ by no more than this: what the cut off
/// matrices make at the screen's sides, and the step.
const SAME: f32 = 28.0;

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
        self.characters = self.points.len();
    }

    /// Add a character's corner at pixel (x, y).
    fn add(&mut self, [x, y]: [i16; 2], Moved { by, distance }: Moved) {
        let i = self.points.len();
        let pixel = pixel(x, y);
        self.points.push(Point {
            pixel,
            at: [0.0; 3],
            lens: 0,
        });
        self.of.push(i as u32);
        let (x, y) = (f32::from(x) + by[0], f32::from(y) + by[1]);
        self.welded.push([x, y, distance, 1.0]);
        self.chains.push(pixel);
    }

    /// The place of a corner at pixel (x, y) of a primitive about `distance` away, and its distance.
    fn of(&self, x: i16, y: i16, distance: f32) -> Option<[f32; 3]> {
        let pixel = pixel(x, y);
        let mut best: Option<(f32, [f32; 3])> = None;
        for i in self.chains.of(pixel) {
            if self.points[i].pixel != pixel {
                continue;
            }
            let [x, y, far, _] = self.welded[self.of[i] as usize];
            let mut off = (far - distance).abs();
            if i >= self.characters {
                off += POLYGON;
            }
            // The game has distances in steps of four units: two sides of a twig, nearer to each other,
            // showed through each other in turn. Not one that is more off than the rounding makes it, nor a
            // character's.
            let far = if off <= SAME { far } else { distance };
            if best.is_none_or(|b| off < b.0) {
                best = Some((off, [x, y, far]));
            }
        }
        best.map(|b| b.1)
    }
}

/// Draw the frame's ordering table (`draw`) with the world's corners where they were projected.
/// `corners` finds the corners of the primitives in parts of the arena, with the part's number.
pub fn draw(
    m: Mem,
    corners: impl FnOnce(&[(u32, u32)]) -> Vec<(usize, [i16; 2])>,
    draw: impl FnOnce(),
) {
    let mut places = {
        let mut frame = FRAME.lock().expect("places");
        let Some(frame) = frame.as_mut().filter(|f| !f.points.is_empty()) else {
            return draw();
        };
        let mut places = std::mem::take(&mut frame.places);
        places.fill(&frame.points, &frame.lenses);
        frame.points.clear();
        frame.lenses.clear();
        let characters = std::mem::take(&mut frame.characters);
        (frame.last, frame.hero) = (None, None);
        let spans: Vec<_> = characters.iter().map(|c| c.0).collect();
        for (i, at) in corners(&spans) {
            places.add(at, characters[i].1);
        }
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
            let distance = (z - near) * per;
            let [x, y, far] = of.of(x as i16, y as i16, distance)?;
            // (As it was, to the bit, where nothing better is known.)
            let z = if far == distance { z } else { far / per + near };
            Some([x, y, z])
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

    /// Where on the screen the corner at a pixel is.
    fn on(p: &Places, x: i16, y: i16, distance: f32) -> Option<[f32; 2]> {
        p.of(x, y, distance).map(|[x, y, _]| [x, y])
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
    fn a_corner_has_its_own_distance() {
        // The two sides of a twig, a step of the game's apart at most.
        let (front, back) = (point([10.2, 10.0, 3001.0]), point([40.0, 10.0, 3003.0]));
        let places = places(&[front, back]);
        for p in [front, back] {
            let (x, y) = on_screen(&p);
            assert_eq!(places.of(x, y, 3000.0).map(|p| p[2]), Some(p.at[2]));
        }
        // Of a primitive elsewhere at that pixel it stays the game's.
        let (x, y) = on_screen(&front);
        assert_eq!(places.of(x, y, 2900.0).map(|p| p[2]), Some(2900.0));
    }

    #[test]
    fn a_thin_face_is_turned_as_it_is() {
        let corner = |x: f32, y: f32| Corner {
            at: [x, y],
            pixel: [x as i16, y as i16],
        };
        // A twig's side, a tenth of a pixel wide: on whole pixels it is not turned at all.
        let thin = [corner(10.1, 10.0), corner(40.9, 50.1), corner(10.9, 10.9)];
        let turn = |c: [Corner; 3], p: fn(&Corner) -> [f32; 2]| {
            let [a, b, c] = [p(&c[0]), p(&c[1]), p(&c[2])];
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        };
        let (at, pixels) = (|c: &Corner| c.at, |c: &Corner| c.pixel.map(f32::from));
        assert!(turn(thin, at) * turn(thin, pixels) <= 0.0);
        let mut now = thin;
        let (i, to) = face(&mut now, 0..3).expect("a corner moved");
        assert!(turn(now, at) * turn(now, pixels) > 0.0);
        assert!((0..2).all(|k| (thin[i].pixel[k] - to[k]).abs() <= 2));
        // Only the fourth of a quad may move: the others are drawn with by now.
        let mut now = thin;
        assert!(face(&mut now, 0..1).is_none_or(|(i, _)| i == 0));
        // A wide one stays.
        let mut wide = [corner(0.5, 0.5), corner(50.5, 0.5), corner(0.5, 50.5)];
        assert_eq!(face(&mut wide, 0..3), None);
    }

    #[test]
    fn a_corner_too_far_for_its_sixteen_bits() {
        // A piece at the right edge, one corner past 32767.
        let mut p = [[30_000, 0, 5], [31_500, 8, 5], [-32_000, 0, 5]];
        assert!(together(&mut p));
        assert_eq!(p, [[30_000, 0, 5], [31_500, 8, 5], [33_536, 0, 5]]);
        let mut fourth = [-32_100, 1, 7];
        assert!(beside(&mut fourth, p[0]));
        assert_eq!(fourth, [33_436, 1, 7]);
        // At the left one, along the other axis.
        let mut p = [[0, 0, 32_700], [0, 0, -31_000], [0, 0, -32_500]];
        assert!(together(&mut p));
        assert_eq!(p.map(|p| p[2]), [-32_836, -31_000, -32_500]);
        // Around the camera: nothing is off.
        let mut p = [[-2048, 0, 2048], [2048, 0, 2048], [0, 0, -2048]];
        assert!(!together(&mut p));
        let mut fourth = p[0];
        assert!(!beside(&mut fourth, p[1]));
        assert_eq!(fourth, p[0]);
    }

    #[test]
    fn a_character_goes_with_its_point() {
        let ground = point([10.0, 10.0, 3000.0]);
        let mut places = places(&[ground]);
        let (x, y) = on_screen(&ground);
        places.add(
            [x + 20, y],
            Moved {
                by: [0.25, -0.5],
                distance: 3000.0,
            },
        );
        let at = on(&places, x + 20, y, 2990.0);
        assert_eq!(at, Some([f32::from(x) + 20.25, f32::from(y) - 0.5]));
        // On a pixel with the ground's corner both go with that: no gap in the ground.
        places.add(
            [x, y],
            Moved {
                by: [0.25, -0.5],
                distance: 3000.0,
            },
        );
        assert_eq!(on(&places, x, y, 3100.0), Some(LENS.place(ground.at)));
        // But not with what lies far behind.
        assert_ne!(on(&places, x, y, 2000.0), None);
        places.add(
            [x, y],
            Moved {
                by: [0.25, -0.5],
                distance: 1500.0,
            },
        );
        assert_eq!(
            on(&places, x, y, 1500.0),
            Some([f32::from(x) + 0.25, f32::from(y) - 0.5])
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
            on(&places, x, y, p.at[2]).expect("its place")
        };
        assert_eq!(of(&a), of(&b));
        assert_eq!(of(&far), LENS.place(far.at));
        assert_eq!(on(&places, 5, 5, 4768.0), None);
        assert_eq!(places.points.len(), 3, "each point once");
    }

    #[test]
    fn points_on_one_pixel_are_told_apart_by_distance() {
        let (near, far) = (point([10.0, 10.0, 2000.0]), point([25.2, 25.1, 5000.0]));
        assert_eq!(near.pixel, far.pixel);
        let places = places(&[far, near]);
        let (x, y) = on_screen(&near);
        assert_eq!(on(&places, x, y, 2100.0), Some(LENS.place(near.at)));
        assert_eq!(on(&places, x, y, 4700.0), Some(LENS.place(far.at)));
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
