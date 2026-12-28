// SPDX-License-Identifier: MIT
//! The extended graphics (`render::extended`, off unless chosen): lights that glow and light what is
//! around them, shade in corners, water that moves and glitters, each world's mood. Drawn by
//! the renderers of wgpu (all its backends) and of WebGL2; not on the Switch and the Vita, which have no
//! time left for it, nor in software.
//!
//! A frame's draws are the world's and the interface's ([`split`]: the interface lies nearer than
//! anything of the world). The world is drawn as ever, then the passes of a [`Plan`] go over it, then
//! the interface over that, untouched. The plan is the same for every renderer, as are the shaders
//! (`effects.wgsl`; `build.rs` makes WebGL2's of it): a renderer only runs the list.
//!
//! What the passes need besides the picture they draw from the world's triangles once more: what is
//! where (its depth and kind), the lights alone (the triangles that add light), the water's tiles.

use super::{Command, Draw, Texture, Vertex};
use crate::render::Scene;
use std::collections::HashMap;

/// The world's commands, the interface's, and the scene.
pub(crate) type Parts = (Vec<Command>, Vec<Command>, Scene);

/// A frame's [`Parts`], if the extended graphics are on and `commands`
/// draw a frame's world (once a frame).
pub(crate) fn wanted(commands: &[Command]) -> Option<Parts> {
    if crate::render::extended() == 0 {
        return None;
    }
    let mut scene = crate::render::SCENE.lock().expect("scene");
    let s = scene.filter(|s| s.scale > 1.0 && s.per > 1.0)?;
    let (world, front) = split(commands, &s)?;
    *scene = None;
    Some((world, front, s))
}

/// A pass's pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub(crate) enum Slot {
    Nothing = 0,
    /// The target: the world drawn; and what comes in its place.
    World = 1,
    Whole = 2,
    Info = 3,
    Lights = 4,
    Water = 5,
    Shade = 6,
    ShadeSmooth = 7,
    /// The glow's sizes, down (from a quarter on) and up again.
    Down0 = 8,
    Down1 = 9,
    Down2 = 10,
    Down3 = 11,
    Up0 = 12,
    Up1 = 13,
    Up2 = 14,
    Up3 = 15,
}
#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub(crate) const SLOTS: usize = 16;

/// The shaders' entry points, by number (`build.rs` has them in this order for WebGL2).
pub(crate) const ENTRIES: [&str; 8] = [
    "fs_info",
    "fs_light",
    "fs_water",
    "fs_shade",
    "fs_shade_smooth",
    "fs_halve",
    "fs_double",
    "fs_whole",
];
/// The first ones draw triangles, the others the whole picture.
pub(crate) const DRAWING: usize = 3;

/// A vertex of the passes that draw the world's triangles.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Corner {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// The most lights a frame has.
const LIGHTS: usize = 16;

/// `Fx` of the shaders.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Uniforms {
    view: [f32; 4],
    lens: [f32; 4],
    depth: [f32; 4],
    size: [f32; 4],
    amount: [f32; 4],
    tint: [f32; 4],
    more: [f32; 4],
    lights: [[f32; 4]; 2 * LIGHTS],
}

/// Some triangles of the plan's with their texture.
pub(crate) struct Piece {
    pub texture: Option<Texture>,
    pub corners: std::ops::Range<u32>,
}

pub(crate) struct Pass {
    /// Its number in [`ENTRIES`].
    pub entry: usize,
    pub to: Slot,
    pub size: (u32, u32),
    /// The textures 1 to 5.
    pub from: [Slot; 5],
    /// Added to what is there, else in its place.
    pub adds: bool,
    /// The triangles it draws, else the whole picture.
    pub pieces: std::ops::Range<usize>,
    pub uniforms: Uniforms,
}

pub(crate) struct Plan {
    pub corners: Vec<Corner>,
    pub pieces: Vec<Piece>,
    pub passes: Vec<Pass>,
}

/// `commands` in two: the world's draws, and the interface's, which lie before it; each in its order.
/// The interface's opaque draws come among the world's as the game sorts them, but win by their depth
/// wherever they come. None if there is no world, or the depth is cleared in between.
pub(crate) fn split(commands: &[Command], s: &Scene) -> Option<(Vec<Command>, Vec<Command>)> {
    let (mut world, mut front) = (Vec::with_capacity(commands.len()), Vec::new());
    let mut solid = false;
    for c in commands {
        let Command::Draw(d) = c else {
            if world.iter().any(|c| matches!(c, Command::Draw(_))) || !front.is_empty() {
                return None;
            }
            world.push(c.clone());
            continue;
        };
        let near = |t: &[Vertex; 3]| t.iter().all(|v| v.pos[2] < s.world[0]);
        let (triangles, _) = d.vertices.as_chunks::<3>();
        solid |= d.blend.is_none()
            && triangles.iter().any(|t| {
                t.iter()
                    .all(|v| (s.world[0]..s.world[1]).contains(&v.pos[2]))
            });
        match triangles.iter().filter(|t| near(t)).count() {
            0 => world.push(c.clone()),
            n if n == triangles.len() => front.push(c.clone()),
            _ => {
                let part = |of: bool| {
                    let vertices = triangles.iter().filter(|t| near(t) == of);
                    Command::Draw(Draw {
                        vertices: vertices.flatten().copied().collect(),
                        ..d.clone()
                    })
                };
                world.push(part(false));
                front.push(part(true));
            }
        }
    }
    solid.then_some((world, front))
}

/// A piece of a texture: the mean of its colours (times their alpha), and whether it looks like water.
#[derive(Clone, Copy, Default)]
struct Look {
    mean: [f32; 3],
    water: bool,
}

/// A light of a frame: where the camera sees it, its colour, how much of it there is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Light {
    at: [f32; 3],
    color: [f32; 3],
    much: f32,
}

/// A texture (its key) and a rectangle of its texels.
type PieceKey = ((u32, u32, u32), [u32; 4]);

/// What is kept from frame to frame.
#[derive(Default)]
pub(crate) struct Effects {
    looks: HashMap<PieceKey, Look>,
    lights: Vec<Light>,
}

/// D3DBLEND: one, the source's alpha, one less it.
const ONE: u32 = 2;
const ALPHA: u32 = 5;
const LESS_ALPHA: u32 = 6;

/// Each world's mood (tint, saturation, contrast): no more than a hint.
const MOODS: [([f32; 3], f32, f32); 8] = [
    // Dreamertown: a little warmer and fuller.
    ([1.03, 1.01, 0.97], 1.08, 0.10),
    // Steamertown, the crypt: rust and coal.
    ([1.04, 1.00, 0.96], 1.03, 0.14),
    // The Hive: green metal.
    ([0.97, 1.03, 1.00], 1.06, 0.12),
    // Fairytown and its forests.
    ([1.00, 1.03, 0.98], 1.10, 0.10),
    // The canyon: gold.
    ([1.05, 1.01, 0.94], 1.05, 0.12),
    // The towers: cold.
    ([0.98, 0.99, 1.05], 1.05, 0.14),
    // Shachtown and the volcano: embers.
    ([1.05, 1.00, 0.95], 1.08, 0.12),
    // The ruins.
    ([0.99, 1.02, 1.02], 1.06, 0.12),
];

impl Effects {
    /// The passes over the world's draws `world`, on a target of `size` that shows a screen of `view`.
    /// `flip`: whether the renderer's pictures begin at the top as wgpu's (else at the bottom, and
    /// its depth goes from -1).
    pub fn plan(
        &mut self,
        world: &[Command],
        view: (u32, u32),
        size: (u32, u32),
        s: &Scene,
        flip: bool,
    ) -> Plan {
        let mut corners = Vec::new();
        let mut pieces = Vec::new();
        let draws = || {
            world.iter().filter_map(|c| match c {
                Command::Draw(d) => Some(d),
                Command::ClearDepth(_) => None,
            })
        };
        let inside = |t: &[Vertex; 3]| {
            t.iter()
                .all(|v| (s.world[0]..s.world[1]).contains(&v.pos[2]))
        };

        // What is where: the solid world, people's flat pictures told apart (a hand's breadth in depth,
        // upright: they neither shade nor are shaded).
        for d in draws().filter(|d| d.blend.is_none() && d.depth.is_some_and(|d| d.1)) {
            let start = corners.len() as u32;
            for t in d.vertices.as_chunks::<3>().0.iter().filter(|t| inside(t)) {
                let flat = t[0].pos[2] == t[1].pos[2] && t[1].pos[2] == t[2].pos[2];
                let upright = t.iter().any(|a| {
                    t.iter()
                        .any(|b| a.pos[1] == b.pos[1] && a.pos[0] != b.pos[0])
                }) && t.iter().any(|a| {
                    t.iter()
                        .any(|b| a.pos[0] == b.pos[0] && a.pos[1] != b.pos[1])
                });
                let kind = if flat && upright { 1.0 / 3.0 } else { 1.0 };
                corners.extend(t.iter().map(|v| corner(v, [kind, 0.0, 0.0, 1.0])));
            }
            push(&mut pieces, d.textures[0].clone(), start, corners.len());
        }
        let info = 0..pieces.len();

        // The lights: what is drawn adding.
        let first = pieces.len();
        let mut found: Vec<Light> = Vec::new();
        let adds = |d: &&Draw| matches!(d.blend, Some((ONE | ALPHA, ONE)));
        for d in draws().filter(adds) {
            let start = corners.len() as u32;
            for t in d.vertices.as_chunks::<3>().0.iter().filter(|t| inside(t)) {
                let by = |v: &Vertex| {
                    let a = if d.blend == Some((ALPHA, ONE)) {
                        v.diffuse[3]
                    } else {
                        1.0
                    };
                    [v.diffuse[0] * a, v.diffuse[1] * a, v.diffuse[2] * a, 1.0]
                };
                corners.extend(t.iter().map(|v| corner(v, by(v))));
                let look = match &d.textures[0] {
                    Some(tex) => self.look(tex, t),
                    None => Look {
                        mean: [1.0; 3],
                        water: false,
                    },
                };
                gather(&mut found, t, look.mean, by(&t[0]), s);
            }
            push(&mut pieces, d.textures[0].clone(), start, corners.len());
        }
        let light = first..pieces.len();
        self.settle(found);

        // Water: the game lays a half transparent tile of it over another that moves.
        let first = pieces.len();
        for d in draws().filter(|d| d.blend == Some((ALPHA, LESS_ALPHA))) {
            let Some(tex) = &d.textures[0] else { continue };
            let start = corners.len() as u32;
            for t in d.vertices.as_chunks::<3>().0.iter().filter(|t| inside(t)) {
                let half = t.iter().all(|v| (0.4..0.6).contains(&v.diffuse[3]));
                if !half || !self.look(tex, t).water {
                    continue;
                }
                let b = bounds(t);
                let on =
                    |v: &Vertex| [0, 1].map(|k| (v.uv0[k] - b[k]) / (b[k + 2] - b[k]).max(1e-6));
                corners.extend(t.iter().map(|v| {
                    let [x, y] = on(v);
                    corner(v, [x, y, 0.0, 1.0])
                }));
            }
            push(&mut pieces, None, start, corners.len());
        }
        let water = first..pieces.len();

        let much = match crate::render::extended() {
            1 => 0.55,
            _ => 1.0,
        };
        let (tint, saturation, contrast) =
            MOODS[(s.number.clamp(1, MOODS.len() as u32) - 1) as usize];
        let toward = |v: f32| 1.0 + (v - 1.0) * much;
        let mut lights = [[0.0; 4]; 2 * LIGHTS];
        let mut n = 0;
        for l in self.lights.iter().take(LIGHTS) {
            // As far as there is light: a lamp a tile (256), a column of it three.
            let reach = (220.0 + 0.8 * l.much.sqrt()).min(800.0);
            lights[2 * n] = [l.at[0], l.at[1], l.at[2], reach];
            lights[2 * n + 1] = [l.color[0], l.color[1], l.color[2], 0.0];
            n += 1;
        }
        // Rather testing than playing: one effect alone, or none (the picture as it was).
        let only = |k: usize| only().is_none_or(|o| o == k + 1);
        let on = |k: usize, v: f32| if only(k) { v * much } else { 0.0 };
        let base = Uniforms {
            view: [view.0 as f32, view.1 as f32, size.0 as f32, size.1 as f32],
            lens: [s.scale, s.centre[0], s.centre[1], s.time],
            depth: [
                s.per,
                s.least,
                if flip { 1.0 } else { 2.0 },
                if flip { 0.0 } else { -1.0 },
            ],
            size: [0.0, 0.0, 0.0, if flip { -1.0 } else { 1.0 }],
            amount: [on(0, 1.0), on(1, 0.9), on(3, 1.4), on(4, 1.0)],
            tint: if only(2) {
                [
                    toward(tint[0]),
                    toward(tint[1]),
                    toward(tint[2]),
                    toward(saturation),
                ]
            } else {
                [1.0; 4]
            },
            more: [
                on(2, contrast),
                if only(3) || only(4) { n as f32 } else { 0.0 },
                f32::from(u8::from(!water.is_empty())),
                0.0,
            ],
            lights,
        };
        let by = |n: u32| ((size.0 / n).max(1), (size.1 / n).max(1));
        // A phone's GPU and memory: what is where at half the size.
        let fine = if cfg!(any(target_os = "android", target_os = "ios")) {
            2
        } else {
            1
        };
        let mut passes = Vec::new();
        let mut pass =
            |name: &str, to, size: (u32, u32), from: &[Slot], pieces: std::ops::Range<usize>| {
                let mut all = [Slot::Nothing; 5];
                all[..from.len()].copy_from_slice(from);
                let mut uniforms = base;
                (uniforms.size[0], uniforms.size[1]) = (size.0 as f32, size.1 as f32);
                passes.push(Pass {
                    entry: ENTRIES.iter().position(|e| *e == name).expect("a pass"),
                    to,
                    size,
                    from: all,
                    adds: name == "fs_light",
                    pieces,
                    uniforms,
                });
            };
        use Slot::*;
        let none = 0..0;
        pass("fs_info", Info, by(fine), &[], info);
        pass("fs_light", Lights, by(2), &[Nothing, Info], light.clone());
        if !water.is_empty() {
            pass("fs_water", Water, by(fine), &[Nothing, Info], water);
        }
        pass("fs_shade", Shade, by(2), &[Info], none.clone());
        pass(
            "fs_shade_smooth",
            ShadeSmooth,
            by(2),
            &[Shade, Info],
            none.clone(),
        );
        let glow = if light.is_empty() {
            // (Empty, as the lights were cleared.)
            Lights
        } else {
            for (from, to, n) in [
                (Lights, Down0, 4),
                (Down0, Down1, 8),
                (Down1, Down2, 16),
                (Down2, Down3, 32),
            ] {
                pass("fs_halve", to, by(n), &[from], none.clone());
            }
            for (from, own, to, n) in [
                (Down3, Down2, Up2, 16),
                (Up2, Down1, Up1, 8),
                (Up1, Down0, Up0, 4),
                (Up0, Lights, Up3, 2),
            ] {
                pass("fs_double", to, by(n), &[from, own], none.clone());
            }
            Up3
        };
        pass(
            "fs_whole",
            Whole,
            size,
            &[World, Info, glow, ShadeSmooth, Water],
            none,
        );
        Plan {
            corners,
            pieces,
            passes,
        }
    }

    /// The look of the piece of `tex` that `t` shows (kept: the texels are gone through once).
    fn look(&mut self, tex: &Texture, t: &[Vertex; 3]) -> Look {
        let (w, h) = (tex.width as f32, tex.height as f32);
        let b = bounds(t);
        let at = [
            (b[0] * w).floor().clamp(0.0, w - 1.0) as u32,
            (b[1] * h).floor().clamp(0.0, h - 1.0) as u32,
            (b[2] * w).ceil().clamp(1.0, w) as u32,
            (b[3] * h).ceil().clamp(1.0, h) as u32,
        ];
        if self.looks.len() > 8192 {
            self.looks.clear();
        }
        *self.looks.entry((tex.key, at)).or_insert_with(|| {
            let mut sum = [0u64; 3];
            let (mut n, mut blue) = (0u64, 0u64);
            for y in at[1]..at[3].max(at[1] + 1) {
                for x in at[0]..at[2].max(at[0] + 1) {
                    let Some(&[r, g, b, a]) = tex.rgba.get((y * tex.width + x) as usize) else {
                        continue;
                    };
                    n += 1;
                    if a > 127 {
                        for (s, c) in sum.iter_mut().zip([r, g, b]) {
                            *s += u64::from(c);
                        }
                        let least = i32::from(g.min(b));
                        blue += u64::from(least > i32::from(r) + 12 || least > 200);
                    }
                }
            }
            let n = n.max(1);
            let mean = sum.map(|s| s as f32 / (255 * n) as f32);
            Look {
                mean,
                water: blue * 100 >= n * 92 && mean[2] > mean[0] * 1.2 && n > 64,
            }
        })
    }

    /// The lights of this frame's, going over from the last one's: they flicker as the game moves its
    /// sparks, and would jump.
    fn settle(&mut self, mut found: Vec<Light>) {
        found.sort_by(|a, b| b.much.total_cmp(&a.much));
        found.truncate(LIGHTS);
        for l in &mut found {
            let near = |o: &&Light| far(&o.at, &l.at) < 120.0;
            let before = self
                .lights
                .iter()
                .filter(near)
                .min_by(|a, b| far(&a.at, &l.at).total_cmp(&far(&b.at, &l.at)));
            let Some(b) = before else {
                // A new one comes up from the dark.
                l.color = l.color.map(|c| c * 0.3);
                continue;
            };
            let go = |a: f32, b: f32| a + (b - a) * 0.25;
            l.much = go(b.much, l.much);
            for k in 0..3 {
                l.color[k] = go(b.color[k], l.color[k]);
            }
        }
        self.lights = found;
    }
}

/// Testing: one effect alone (1 glow, 2 shade, 3 mood, 4 light, 5 water), 9 none (`RC_EXTENDED_ONLY`).
fn only() -> Option<usize> {
    static ONLY: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    *ONLY.get_or_init(|| environment("RC_EXTENDED_ONLY")?.parse().ok())
}

#[cfg(not(target_family = "wasm"))]
fn environment(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

#[cfg(target_family = "wasm")]
fn environment(_: &str) -> Option<String> {
    None
}

fn far(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

fn corner(v: &Vertex, color: [f32; 4]) -> Corner {
    Corner {
        pos: [v.pos[0], v.pos[1], v.pos[2]],
        uv: v.uv0,
        color,
    }
}

/// The corners from `start` on as a piece, with the one before if it has the same texture.
fn push(pieces: &mut Vec<Piece>, texture: Option<Texture>, start: u32, end: usize) {
    if end as u32 > start {
        pieces.push(Piece {
            texture,
            corners: start..end as u32,
        });
    }
}

/// The rectangle of its texture that a triangle shows.
fn bounds(t: &[Vertex; 3]) -> [f32; 4] {
    let of = |k: usize, f: fn(f32, f32) -> f32| f(f(t[0].uv0[k], t[1].uv0[k]), t[2].uv0[k]);
    [
        of(0, f32::min),
        of(1, f32::min),
        of(0, f32::max),
        of(1, f32::max),
    ]
}

/// A triangle that adds light, put to the light it belongs to: one within a tile, else a new one.
fn gather(lights: &mut Vec<Light>, t: &[Vertex; 3], mean: [f32; 3], by: [f32; 4], s: &Scene) {
    let seen = t.map(|v| {
        let far = (v.pos[2] - s.least) * s.per;
        let at = |k: usize| (v.pos[k] - s.centre[k]) * far / s.scale.max(1.0);
        [at(0), at(1), far]
    });
    let side = |k: usize| [0, 1, 2].map(|c| seen[k][c] - seen[0][c]);
    let (a, b) = (side(1), side(2));
    let cross = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let area = cross.iter().map(|c| c * c).sum::<f32>().sqrt() / 2.0;
    let color = [0, 1, 2].map(|k| mean[k] * by[k]);
    let much = area * color.iter().copied().fold(0.0, f32::max);
    if much < 1.0 {
        return;
    }
    let at = [0, 1, 2].map(|k| (seen[0][k] + seen[1][k] + seen[2][k]) / 3.0);
    let room = lights.len() < 256;
    let near = lights.iter_mut().filter(|l| far(&l.at, &at) < 200.0);
    let hue = |c: [f32; 3]| {
        let most = c.iter().copied().fold(1e-3, f32::max);
        c.map(|v| v / most)
    };
    match near.min_by(|a, b| far(&a.at, &at).total_cmp(&far(&b.at, &at))) {
        Some(l) => {
            let share = much / (l.much + much);
            for k in 0..3 {
                l.at[k] += (at[k] - l.at[k]) * share;
                l.color[k] += (hue(color)[k] - l.color[k]) * share;
            }
            l.much += much;
        }
        None if room => lights.push(Light {
            at,
            color: hue(color),
            much,
        }),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle(z: [f32; 3], blend: Option<(u32, u32)>) -> Command {
        let at = |x: f32, y: f32, z: f32| Vertex {
            pos: [x, y, z, 1.0],
            diffuse: [1.0; 4],
            ..Default::default()
        };
        Command::Draw(Draw {
            vertices: vec![at(0.0, 0.0, z[0]), at(90.0, 7.0, z[1]), at(3.0, 80.0, z[2])],
            blend,
            depth: Some((4, blend.is_none())),
            ..super::super::empty_draw()
        })
    }

    fn scene() -> Scene {
        Scene {
            scale: 1000.0,
            centre: [320.0, 240.0],
            per: 60000.0,
            least: 0.0,
            world: [0.14, 0.98],
            number: 1,
            time: 0.0,
        }
    }

    /// The interface apart from the world, whatever its place; without a world nothing is done.
    #[test]
    fn the_interface_comes_after_the_world() {
        let ui = triangle([0.02; 3], None);
        let world = triangle([0.4, 0.41, 0.42], None);
        let glow = triangle([0.4, 0.41, 0.42], Some((2, 2)));
        let (w, f) = split(&[ui.clone(), world, glow], &scene()).expect("a world");
        assert_eq!((w.len(), f.len()), (2, 1));
        assert!(split(&[ui], &scene()).is_none());
    }

    /// Triangles that add light close together are one light, of their colour, where they are.
    #[test]
    fn a_light_is_found() {
        let world = triangle([0.4, 0.41, 0.42], None);
        let glow = triangle([0.3, 0.3, 0.3], Some((2, 2)));
        let mut e = Effects::default();
        let plan = e.plan(
            &[world, glow.clone(), glow],
            (640, 480),
            (640, 480),
            &scene(),
            true,
        );
        assert_eq!(e.lights.len(), 1);
        assert!((e.lights[0].at[2] - 18000.0).abs() < 1.0);
        assert_eq!(plan.passes.last().map(|p| p.to), Some(Slot::Whole));
    }
}
