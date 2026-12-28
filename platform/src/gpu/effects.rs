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
    /// What the lights throw on the world.
    Lit = 16,
    LitSmooth = 17,
}
#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub(crate) const SLOTS: usize = 18;

/// The shaders' entry points, by number (`build.rs` has them in this order for WebGL2).
pub(crate) const ENTRIES: [&str; 9] = [
    "fs_info",
    "fs_light",
    "fs_water",
    "fs_shade",
    "fs_shade_smooth",
    "fs_halve",
    "fs_double",
    "fs_whole",
    "fs_lit",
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

/// What a surface is made of, for the shaders.
const GRASS: f32 = 0.25;
const STONE: f32 = 0.5;
const GLOSSY: f32 = 1.0;

/// The most lights a frame has.
const LIGHTS: usize = 16;
/// The most places a frame has where something touched water.
const DROPS: usize = 12;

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
    /// `Scene::turn` with `camera` beside it; `away` with 1 / `shrink`.
    turn: [[f32; 4]; 3],
    away: [f32; 4],
    /// How much of the grass's blades and of the stones' relief.
    grass: [f32; 4],
    lights: [[f32; 4]; 2 * LIGHTS],
    /// Where water was touched (x and z), how long ago and how much.
    drops: [[f32; 4]; DROPS],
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
    /// The textures 1 to 6.
    pub from: [Slot; 6],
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
    /// Leaves: a plant's colour with holes between.
    leaves: bool,
    /// Ground with grass; stone.
    grass: bool,
    stone: bool,
    /// It shines itself.
    lamp: bool,
}

/// A light as a frame shows it: where the camera sees it, its colour, how much of it there is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Light {
    at: [f32; 3],
    color: [f32; 3],
    much: f32,
}

/// A light of the world, kept while it burns, also when it is out of the picture.
#[derive(Debug, Clone, Copy, Default)]
struct Lamp {
    /// Where it is in the world.
    place: [f32; 3],
    color: [f32; 3],
    much: f32,
    /// It comes up and goes out in some frames (0 to 1).
    strength: f32,
    /// The frame it was last seen in, and for how many it has stood still (a spell flies).
    seen: u64,
    still: u32,
    /// The ground around it as the game lights it: farther off, and how much brighter by it, for
    /// each colour.
    ground: Option<([f32; 3], [f32; 3])>,
}

/// A texture (its key) and a rectangle of its texels.
type PieceKey = ((u32, u32, u32), [u32; 4]);

/// What is kept from frame to frame.
#[derive(Default)]
pub(crate) struct Effects {
    looks: HashMap<PieceKey, Look>,
    lamps: Vec<Lamp>,
    frame: u64,
    /// The camera's place in the frame before.
    camera: [f32; 3],
    /// Where something touched water: the place, when, how much, and the frame the game's ring there
    /// was last seen in.
    drops: Vec<([f32; 3], f32, f32, u64)>,
    /// How low plants reach, by place (they are not always drawn whole).
    lowest: HashMap<[i32; 2], f32>,
    /// Floors that shine: the game puts mirror pictures of people on them.
    glossy: std::collections::HashSet<PieceKey>,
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
                let look = match &d.textures[0] {
                    Some(tex) if kind == 1.0 => self.look(tex, t),
                    _ => Look::default(),
                };
                let shines = |tex| self.glossy.contains(&piece(tex, t));
                let of = if d.textures[0].as_ref().is_some_and(shines) && level(t, s) {
                    GLOSSY
                } else if look.grass {
                    GRASS
                } else if look.stone {
                    STONE
                } else {
                    0.0
                };
                // (With how bright the game lights it, for a solid one: what a lamp adds to that.)
                corners.extend(t.iter().map(|v| {
                    let lit = bright(&[v.diffuse[0], v.diffuse[1], v.diffuse[2]]).min(1.0);
                    let kind = if kind == 1.0 { 0.5 + 0.5 * lit } else { kind };
                    corner(v, [kind, of, 0.0, 1.0])
                }));
            }
            push(&mut pieces, d.textures[0].clone(), start, corners.len());
        }
        let info = 0..pieces.len();

        // Water: the game lays a half transparent tile of it over another that moves.
        let first = pieces.len();
        let mut waters: Vec<[Vertex; 3]> = Vec::new();
        // (Far out only the lower one is there: it is the surface then. The upper ones after it.)
        for d in draws().filter(|d| d.blend.is_none()) {
            let Some(tex) = &d.textures[0] else { continue };
            let start = corners.len() as u32;
            for t in d.vertices.as_chunks::<3>().0.iter().filter(|t| inside(t)) {
                if self.look(tex, t).water && level(t, s) {
                    corners.extend(t.iter().map(|v| corner(v, [1.0, 0.8, 1.0, 1.0])));
                }
            }
            push(&mut pieces, None, start, corners.len());
        }
        for d in draws().filter(|d| d.blend == Some((ALPHA, LESS_ALPHA))) {
            let Some(tex) = &d.textures[0] else { continue };
            let start = corners.len() as u32;
            for t in d.vertices.as_chunks::<3>().0.iter().filter(|t| inside(t)) {
                // (Where the level ends it fades away.)
                let half = t.iter().all(|v| v.diffuse[3] < 0.6);
                if half && self.look(tex, t).water {
                    let much = |v: &Vertex| (v.diffuse[3] * 2.0).min(1.0);
                    corners.extend(t.iter().map(|v| corner(v, [much(v), 1.0, 1.0, 1.0])));
                    waters.push(*t);
                }
            }
            push(&mut pieces, None, start, corners.len());
        }
        let water = first..pieces.len();

        // The lights: what is drawn adding.
        let first = pieces.len();
        let mut found: Vec<Light> = Vec::new();
        let adds = |d: &&Draw| matches!(d.blend, Some((ONE | ALPHA, ONE)));
        for d in draws().filter(adds) {
            let start = corners.len() as u32;
            for t in d.vertices.as_chunks::<3>().0.iter().filter(|t| inside(t)) {
                let look = match &d.textures[0] {
                    Some(tex) => self.look(tex, t),
                    None => Look {
                        mean: [1.0; 3],
                        ..Look::default()
                    },
                };
                if no_light(t, look.mean, &waters, s) {
                    self.touched(t, &waters, s);
                    continue;
                }
                let by = |v: &Vertex| {
                    let a = if d.blend == Some((ALPHA, ONE)) {
                        v.diffuse[3]
                    } else {
                        1.0
                    };
                    [v.diffuse[0] * a, v.diffuse[1] * a, v.diffuse[2] * a, 1.0]
                };
                corners.extend(t.iter().map(|v| corner(v, by(v))));
                gather(&mut found, t, look.mean, by(&t[0]), s);
            }
            push(&mut pieces, d.textures[0].clone(), start, corners.len());
        }
        // And lamps and flames the game draws as anything else.
        for d in draws().filter(|d| !adds(d)) {
            let Some(tex) = &d.textures[0] else { continue };
            let start = corners.len() as u32;
            for t in d.vertices.as_chunks::<3>().0.iter().filter(|t| inside(t)) {
                let look = self.look(tex, t);
                if look.lamp {
                    // (It shines also where the game draws it dark, but not out of the black beyond.)
                    let by = |v: &Vertex| {
                        let c = [v.diffuse[0], v.diffuse[1], v.diffuse[2]];
                        0.8 * (4.0 * bright(&c)).min(1.0)
                    };
                    corners.extend(t.iter().map(|v| {
                        let c = 0.7 * by(v);
                        corner(v, [c, c, c, 1.0])
                    }));
                    let hot = [1.2 * by(&t[0]); 4];
                    gather(&mut found, t, look.mean, hot, s);
                }
            }
            push(&mut pieces, Some(tex.clone()), start, corners.len());
        }
        let light = first..pieces.len();
        self.settle(found, s, view);

        let much = match crate::render::extended() {
            1 => 0.55,
            _ => 1.0,
        };
        let (tint, saturation, contrast) =
            MOODS[(s.number.clamp(1, MOODS.len() as u32) - 1) as usize];
        let toward = |v: f32| 1.0 + (v - 1.0) * much;
        let mut drops = [[0.0; 4]; DROPS];
        let rings = self.drops.len().min(DROPS);
        for (to, (at, when, much, _)) in drops.iter_mut().zip(self.drops.iter().rev()) {
            *to = [at[0], at[2], s.time - when, *much];
        }
        let mut lights = [[0.0; 4]; 2 * LIGHTS];
        let mut n = 0;
        for l in &self.lamps {
            // As far as there is light: a lamp two tiles (some 208 each), a column of it four.
            let reach = (800.0 + 1.2 * l.much.sqrt()).min(1200.0);
            let at = to_camera(&l.place, s);
            let x = at[0] * s.scale / at[2].max(1.0) + s.centre[0];
            let y = at[1] * s.scale / at[2].max(1.0) + s.centre[1];
            let wide = reach * s.scale / at[2].max(1.0);
            let out = at[2] < 1.0
                || x < -wide
                || y < -wide
                || x > view.0 as f32 + wide
                || y > view.1 as f32 + wide;
            if out || n == LIGHTS {
                continue;
            }
            // At least as bright as the game has the ground there, of that colour; and as any lamp is.
            let own = 1.5 * l.much / (l.much + 1500.0);
            let game = l.ground.map_or([0.0; 3], |g| g.1);
            let color = [0, 1, 2].map(|c| (1.9 * game[c]).max(own * l.color[c]) * l.strength);
            lights[2 * n] = [at[0], at[1], at[2], reach];
            lights[2 * n + 1] = [color[0], color[1], color[2], 0.0];
            n += 1;
        }
        // Rather testing than playing: one effect alone, or none (the picture as it was).
        let only = |k: usize| only().is_none_or(|o| o == k + 1);
        let on = |k: usize, v: f32| if only(k) { v * much } else { 0.0 };
        let base = Uniforms {
            turn: [0, 1, 2].map(|r| [s.turn[r][0], s.turn[r][1], s.turn[r][2], s.camera[r]]),
            away: [s.away[0], s.away[1], s.away[2], 1.0 / s.shrink.max(1e-3)],
            view: [view.0 as f32, view.1 as f32, size.0 as f32, size.1 as f32],
            lens: [s.scale, s.centre[0], s.centre[1], s.time],
            depth: [
                s.per,
                s.least,
                if flip { 1.0 } else { 2.0 },
                if flip { 0.0 } else { -1.0 },
            ],
            size: [0.0, 0.0, 0.0, if flip { -1.0 } else { 1.0 }],
            grass: [on(5, 1.0), on(6, 1.0), 0.0, 0.0],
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
                rings as f32,
            ],
            lights,
            drops,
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
                let mut all = [Slot::Nothing; 6];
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
        if n > 0 && (only(3) || only(4)) {
            pass("fs_lit", Lit, by(2), &[Info], none.clone());
            pass(
                "fs_shade_smooth",
                LitSmooth,
                by(2),
                &[Lit, Info],
                none.clone(),
            );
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
            &[World, Info, glow, ShadeSmooth, Water, LitSmooth],
            none,
        );
        Plan {
            corners,
            pieces,
            passes,
        }
    }

    /// The world's draws as the extended graphics have them, before they are drawn: leaves sway in the
    /// wind, and stones are round and rough where the game has a few flat triangles.
    pub fn dress(&mut self, world: &mut [Command], s: &Scene) {
        if only().is_some_and(|o| o > 6) {
            return;
        }
        let much = if crate::render::extended() == 1 {
            0.55
        } else {
            1.0
        };
        self.shine(world, s);
        self.look_at_ground(world, s);
        self.soften(world, s);
        let mut stones = Stones::default();
        for c in world.iter() {
            let Command::Draw(d) = c else { continue };
            if d.blend.is_some() {
                continue;
            }
            let Some(tex) = &d.textures[0] else { continue };
            for t in d.vertices.as_chunks::<3>().0 {
                if in_world_depth(t, s) && self.look(tex, t).stone {
                    stones.add(t, s);
                }
            }
        }
        stones.smooth();
        let plants = self.plants(world, s);
        let mut made = 0;
        for c in world.iter_mut() {
            let Command::Draw(d) = c else { continue };
            if matches!(d.blend, Some((ONE | ALPHA, ONE))) {
                continue;
            }
            let Some(tex) = d.textures[0].clone() else {
                continue;
            };
            let mut out: Option<Vec<Vertex>> = None;
            for (i, t) in d.vertices.as_chunks::<3>().0.iter().enumerate() {
                let look = if in_world_depth(t, s) {
                    self.look(&tex, t)
                } else {
                    Look::default()
                };
                let flat = t[0].pos[2] == t[1].pos[2] && t[1].pos[2] == t[2].pos[2];
                let round = look.stone && d.blend.is_none() && made < 24_000;
                let new = if look.leaves && !flat {
                    let low = |v: &Vertex| plants.get(&Stones::key(v)).copied();
                    Some(t.map(|v| swayed(&v, low(&v), s, much)).to_vec())
                } else if round {
                    stones.divided(t, s, much)
                } else {
                    None
                };
                match (new, &mut out) {
                    (Some(new), out) => {
                        made += new.len();
                        out.get_or_insert_with(|| d.vertices[..3 * i].to_vec())
                            .extend(new);
                    }
                    (None, Some(out)) => out.extend_from_slice(t),
                    (None, None) => {}
                }
            }
            if let Some(out) = out {
                d.vertices = out;
            }
        }
    }

    /// The mirror pictures the game puts on shining floors (the lowest line of a person's picture drawn
    /// out long) taken away, and the floors under them noted: they mirror what is there.
    fn shine(&mut self, world: &mut [Command], s: &Scene) {
        let mut at = Vec::new();
        for c in world.iter_mut() {
            let Command::Draw(d) = c else { continue };
            let Some(tex) = &d.textures[0] else { continue };
            if !matches!(d.blend, Some((ONE, ONE))) {
                continue;
            }
            let lines = tex.height as f32 / d.enlarged.max(1) as f32;
            let streak = |t: &[Vertex; 3]| {
                let b = bounds(t);
                in_world_depth(t, s)
                    && t[0].pos[2] == t[1].pos[2]
                    && t[1].pos[2] == t[2].pos[2]
                    && (b[3] - b[1]) * lines < 1.6
                    && (b[2] - b[0]) * lines > 4.0
            };
            if !d.vertices.as_chunks::<3>().0.iter().any(streak) {
                continue;
            }
            let mut rest = Vec::new();
            for t in d.vertices.as_chunks::<3>().0 {
                if streak(t) {
                    at.push([0, 1, 2].map(|k| (t[0].pos[k] + t[1].pos[k] + t[2].pos[k]) / 3.0));
                } else {
                    rest.extend_from_slice(t);
                }
            }
            d.vertices = rest;
        }
        for c in world.iter().filter(|_| !at.is_empty()) {
            let Command::Draw(d) = c else { continue };
            let (None, Some(tex)) = (d.blend, &d.textures[0]) else {
                continue;
            };
            for t in d.vertices.as_chunks::<3>().0 {
                if in_world_depth(t, s) && level(t, s) && at.iter().any(|p| over(p, t, 0.05)) {
                    self.glossy.insert(piece(tex, t));
                }
            }
        }
    }

    /// The squares of light around the lamps dimmed to the ground's own: the lamps light it round.
    fn soften(&self, world: &mut [Command], s: &Scene) {
        let lamps: Vec<([f32; 3], &Lamp, [f32; 3])> = (self.lamps.iter())
            .filter_map(|k| Some((to_camera(&k.place, s), k, k.ground?.0)))
            .collect();
        for c in world.iter_mut().filter(|_| !lamps.is_empty()) {
            let Command::Draw(d) = c else { continue };
            if d.blend.is_some() {
                continue;
            }
            for t in d.vertices.as_chunks_mut::<3>().0 {
                if !in_world_depth(t, s) || upward(t, s) < 0.5 {
                    continue;
                }
                for v in t {
                    let p = seen(v, s);
                    for (at, k, base) in &lamps {
                        let d = ((560.0 - far(at, &p)) / 200.0).clamp(0.0, 1.0);
                        let c = [v.diffuse[0], v.diffuse[1], v.diffuse[2]];
                        let over = bright(&c) - bright(base);
                        if d <= 0.0 || over <= 0.0 {
                            continue;
                        }
                        let by = 0.85 * d * k.strength;
                        for i in 0..3 {
                            v.diffuse[i] += (base[i] - c[i]).min(0.0) * by;
                        }
                    }
                }
            }
        }
    }

    /// The look of the piece of `tex` that `t` shows (kept: the texels are gone through once).
    fn look(&mut self, tex: &Texture, t: &[Vertex; 3]) -> Look {
        let key = piece(tex, t);
        let at = key.1;
        if self.looks.len() > 8192 {
            self.looks.clear();
        }
        let mid = |k: usize| (t[0].uv0[k] + t[1].uv0[k] + t[2].uv0[k]) / 3.0;
        let known = || super::materials::material(tex.key.0, tex.key.1, [mid(0), mid(1)]);
        *self.looks.entry(key).or_insert_with(|| {
            let mut sum = [0u64; 3];
            let (mut n, mut blue, mut there, mut grey) = (0u64, 0u64, 0u64, 0u64);
            for y in at[1]..at[3].max(at[1] + 1) {
                for x in at[0]..at[2].max(at[0] + 1) {
                    let Some(&[r, g, b, a]) = tex.rgba.get((y * tex.width + x) as usize) else {
                        continue;
                    };
                    n += 1;
                    if a > 127 {
                        there += 1;
                        let (most, less) = (r.max(g).max(b), r.min(g).min(b));
                        grey += u64::from(u32::from(most - less) * 100 < u32::from(most) * 34);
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
            let [r, g, b] = mean;
            let whole = there * 100 >= n * 97;
            let green = g > r * 1.12 && g > b * 1.25;
            let blossom = r > g * 1.45 && b > g * 1.1;
            let bright = r + g + b;
            if let Some(m) = known() {
                use super::materials::Material;
                return Look {
                    mean,
                    water: m == Material::Water,
                    leaves: m == Material::Plant,
                    grass: m == Material::Grass,
                    stone: m == Material::Stone,
                    lamp: m == Material::Lamp,
                };
            }
            // A page the table does not have (another edition's, a changed one).
            Look {
                mean,
                water: blue * 100 >= n * 92 && b > r * 1.2 && n > 64,
                leaves: there * 100 < n * 92 && there * 100 > n * 15 && (green || blossom),
                grass: whole && green && n > 256,
                stone: whole && grey * 100 >= there * 60 && (0.4..2.3).contains(&bright) && n > 256,
                lamp: false,
            }
        })
    }

    /// The lights of this frame put to the lamps known: they flicker as the game moves its sparks,
    /// and go on burning beside the picture.
    fn settle(&mut self, found: Vec<Light>, s: &Scene, view: (u32, u32)) {
        self.frame += 1;
        // Another level, or another place in it.
        if far(&self.camera, &s.camera) > 16_000.0 {
            self.lamps.clear();
            self.drops.clear();
            self.lowest.clear();
        }
        self.drops.retain(|d| (0.0..4.0).contains(&(s.time - d.1)));
        self.camera = s.camera;
        for l in found {
            let place = to_world(&l.at, s);
            let near = |k: &&mut Lamp| far(&k.place, &place) < 900.0;
            let known = self
                .lamps
                .iter_mut()
                .filter(near)
                .min_by(|a, b| far(&a.place, &place).total_cmp(&far(&b.place, &place)));
            let Some(k) = known else {
                self.lamps.push(Lamp {
                    place,
                    color: l.color,
                    much: l.much,
                    strength: 0.05,
                    seen: self.frame,
                    still: 0,
                    ground: None,
                });
                continue;
            };
            let go = |a: f32, b: f32, by: f32| a + (b - a) * by;
            k.much = go(k.much, l.much, 0.12);
            if far(&k.place, &place) < 350.0 {
                k.still += 1;
            } else {
                (k.still, k.ground) = (0, None);
            }
            for c in 0..3 {
                k.place[c] = go(k.place[c], place[c], 0.3);
                k.color[c] = go(k.color[c], l.color[c], 0.15);
            }
            if k.seen != self.frame {
                k.strength = (k.strength + 0.09).min(1.0);
            }
            k.seen = self.frame;
        }
        let frame = self.frame;
        for k in &mut self.lamps {
            let at = to_camera(&k.place, s);
            let x = at[0] * s.scale / at[2].max(1.0) + s.centre[0];
            let y = at[1] * s.scale / at[2].max(1.0) + s.centre[1];
            let inside = at[2] > 1.0
                && (0.0..view.0 as f32).contains(&x)
                && (0.0..view.1 as f32).contains(&y);
            // Not there where it would be seen: it went out. (Behind something for a moment it is not.)
            if k.seen + 6 < frame && inside {
                k.strength -= 0.06;
            }
        }
        self.lamps
            .retain(|k| k.strength > 0.0 && k.seen + 3600 > frame);
        self.lamps.sort_by(|a, b| b.much.total_cmp(&a.much));
        self.lamps.truncate(4 * LIGHTS);
    }

    /// The game shows a ring or a splash on water: something touched it there.
    fn touched(&mut self, t: &[Vertex; 3], waters: &[[Vertex; 3]], s: &Scene) {
        let mid = [0, 1, 2].map(|k| (t[0].pos[k] + t[1].pos[k] + t[2].pos[k]) / 3.0);
        if !waters.iter().any(|w| over(&mid, w, 0.04)) {
            return;
        }
        // (A ring is a square of two triangles: its middle is that of their longest side.)
        let p = t.map(|v| to_world(&seen(&v, s), s));
        let sides = [(0, 1), (1, 2), (2, 0)];
        let long = |&(a, b): &(usize, usize)| far(&p[a], &p[b]);
        let Some((a, b)) = sides.into_iter().max_by(|x, y| long(x).total_cmp(&long(y))) else {
            return;
        };
        let at = [0, 1, 2].map(|k| (p[a][k] + p[b][k]) / 2.0);
        let away = |d: &[f32; 3]| ((d[0] - at[0]).powi(2) + (d[2] - at[2]).powi(2)).sqrt();
        let frame = self.frame;
        if let Some(d) = (self.drops.iter_mut())
            .find(|d| away(&d.0) < 380.0 && (d.3 + 8 > frame || s.time - d.1 < 0.3))
        {
            d.3 = frame;
            return;
        }
        // The first touch, a leap into it, makes more of a wave than a step in it.
        let calm = !(self.drops.iter()).any(|d| away(&d.0) < 5000.0 && s.time - d.1 < 1.5);
        self.drops
            .push((at, s.time, if calm { 2.4 } else { 1.0 }, frame));
        if self.drops.len() > 4 * DROPS {
            self.drops.remove(0);
        }
    }

    /// How low each of the plants reaches that the leaves of `world` belong to, by their corners.
    fn plants(&mut self, world: &[Command], s: &Scene) -> HashMap<Place, f32> {
        let mut at: HashMap<Place, usize> = HashMap::new();
        let mut up: Vec<usize> = Vec::new();
        let mut low: Vec<f32> = Vec::new();
        let mut cells: Vec<([i32; 2], usize)> = Vec::new();
        fn root(up: &mut [usize], mut i: usize) -> usize {
            while up[i] != i {
                up[i] = up[up[i]];
                i = up[i];
            }
            i
        }
        for c in world {
            let Command::Draw(d) = c else { continue };
            let Some(tex) = &d.textures[0] else { continue };
            for t in d.vertices.as_chunks::<3>().0 {
                if !in_world_depth(t, s) || !self.look(tex, t).leaves {
                    continue;
                }
                let mut one = None;
                for v in t {
                    let w = to_world(&seen(v, s), s);
                    let i = *at.entry(Stones::key(v)).or_insert_with(|| {
                        up.push(up.len());
                        low.push(w[1]);
                        up.len() - 1
                    });
                    let i = root(&mut up, i);
                    let cell = [w[0], w[2]].map(|v| (v / 512.0).floor() as i32);
                    if let Some(one) = one {
                        let one = root(&mut up, one);
                        low[one] = low[one].min(low[i]);
                        up[i] = one;
                    } else {
                        cells.push((cell, i));
                    }
                    one = Some(i);
                }
            }
        }
        // As low as it was once seen to reach there.
        for (cell, i) in &cells {
            let i = root(&mut up, *i);
            if let Some(l) = self.lowest.get(cell) {
                low[i] = low[i].min(*l);
            }
        }
        for (cell, i) in &cells {
            let l = low[root(&mut up, *i)];
            let e = self.lowest.entry(*cell).or_insert(l);
            *e = e.min(l);
        }
        at.into_iter()
            .map(|(k, i)| (k, low[root(&mut up, i)]))
            .collect()
    }

    /// How the game lights the ground around each lamp: by whole tiles, in squares.
    fn look_at_ground(&mut self, world: &[Command], s: &Scene) {
        let lamps: Vec<[f32; 3]> = self.lamps.iter().map(|k| to_camera(&k.place, s)).collect();
        let mut around: Vec<(Vec<[f32; 3]>, [f32; 3], u32)> = vec![Default::default(); lamps.len()];
        for c in world {
            let Command::Draw(d) = c else { continue };
            if d.blend.is_some() || lamps.is_empty() {
                continue;
            }
            for t in d.vertices.as_chunks::<3>().0 {
                if !in_world_depth(t, s) || !level(t, s) {
                    continue;
                }
                for v in t {
                    let p = seen(v, s);
                    let c = [v.diffuse[0], v.diffuse[1], v.diffuse[2]];
                    for (at, a) in lamps.iter().zip(&mut around) {
                        let d = far(at, &p);
                        if d < 230.0 {
                            a.2 += 1;
                            if bright(&c) > bright(&a.1) {
                                a.1 = c;
                            }
                        } else if (430.0..760.0).contains(&d) {
                            a.0.push(c);
                        }
                    }
                }
            }
        }
        for (k, (mut away, most, near)) in self.lamps.iter_mut().zip(around) {
            // (Beside the picture there is no ground to see: as it was.)
            if away.len() < 24 || k.still < 20 || near < 6 {
                continue;
            }
            // (The darker half's middle: other lamps may stand there.)
            away.sort_by(|a, b| bright(a).total_cmp(&bright(b)));
            let base = away[away.len() * 3 / 10];
            let more = [0, 1, 2].map(|c| (most[c] - base[c]).max(0.0));
            let new = (base, more);
            k.ground = Some(match k.ground {
                Some((b, t)) => (
                    [0, 1, 2].map(|c| b[c] + (new.0[c] - b[c]) * 0.08),
                    [0, 1, 2].map(|c| t[c] + (new.1[c] - t[c]) * 0.08),
                ),
                None => new,
            });
        }
    }
}

fn in_world_depth(t: &[Vertex; 3], s: &Scene) -> bool {
    t.iter()
        .all(|v| (s.world[0]..s.world[1]).contains(&v.pos[2]))
}

/// A corner of leaves in the wind: farther the higher it is above the plant's foot (`low`), and all corners at one place alike, so that nothing tears.
fn swayed(v: &Vertex, low: Option<f32>, s: &Scene, much: f32) -> Vertex {
    let p = seen(v, s);
    let world = to_world(&p, s);
    let high = (world[1] - low.unwrap_or(s.camera[1])).clamp(0.0, 2600.0);
    let (x, z) = (world[0], world[2]);
    // A storm bends more than it hastens (and leans the plant away from it).
    let t = s.time * s.wind.sqrt();
    // Gusts that go over the land, and a flutter of each twig.
    let gust = (t * 0.9 + x * 0.0009 + z * 0.0006).sin() * 0.5 + 0.7;
    let wave = (t * 1.9 + x * 0.0021 + z * 0.0017).sin() * gust
        + 0.35 * (t * 4.7 + x * 0.013 + world[1] * 0.011).sin();
    let lean = 0.35 * (s.wind - 1.0) * gust;
    // (Its foot stands still.)
    let wide = 0.06 * high * much * (wave * s.wind.sqrt() + lean);
    let d = [wide, 0.12 * wide * (t * 2.6 + z * 0.01).cos(), wide * 0.45];
    let by = [0, 1, 2].map(|r| (0..3).map(|c| s.turn[r][c] * d[c]).sum::<f32>() * s.shrink);
    put([p[0] + by[0], p[1] + by[1], p[2] + by[2]], v, s)
}

/// `v` where the camera sees `p`.
fn put(p: [f32; 3], v: &Vertex, s: &Scene) -> Vertex {
    let far = p[2].max(1.0);
    let mut v = *v;
    v.pos[0] = p[0] * s.scale / far + s.centre[0];
    v.pos[1] = p[1] * s.scale / far + s.centre[1];
    v.pos[2] = far / s.per + s.least;
    v
}

type Place = [i32; 3];
/// The directions of the triangles that meet at a corner, their mean, and whether it is round.
type Meeting = (Vec<[f32; 3]>, [f32; 3], bool);

/// The corners of the stones of a frame: each with the directions of the triangles that meet there. A
/// corner stays where it is, and the lines from it straight, if it lies on a rim or a sharp edge (a
/// wall's, a stair's) or all is flat around it.
#[derive(Default)]
struct Stones {
    corners: HashMap<Place, Meeting>,
    /// How many triangles have a side (an odd one out is a rim).
    sides: HashMap<(Place, Place), u32>,
}

impl Stones {
    fn key(v: &Vertex) -> Place {
        [
            (v.pos[0] * 2.0).round() as i32,
            (v.pos[1] * 2.0).round() as i32,
            (v.pos[2] * 1000.0).round() as i32,
        ]
    }

    fn add(&mut self, t: &[Vertex; 3], s: &Scene) {
        let n = unit(cross(&t.map(|v| seen(&v, s))));
        let k = t.map(|v| Self::key(&v));
        for i in 0..3 {
            self.corners.entry(k[i]).or_default().0.push(n);
            let (a, b) = (k[i], k[(i + 1) % 3]);
            *self.sides.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }

    fn smooth(&mut self) {
        for (n, mean, round) in self.corners.values_mut() {
            let sum = n
                .iter()
                .fold([0.0; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
            *mean = unit(sum);
            let least = n.iter().map(|n| dot(n, mean)).fold(1.0, f32::min);
            *round = n.len() > 2 && (0.62..0.992).contains(&least);
        }
        for ((a, b), n) in &self.sides {
            if *n != 2 {
                for k in [a, b] {
                    if let Some(c) = self.corners.get_mut(k) {
                        c.2 = false;
                    }
                }
            }
        }
    }

    /// A triangle as nine (Phong's tessellation: each point drawn toward the planes its corners'
    /// directions make), a little rough. A side's points depend on its two ends only: the next
    /// triangle has the same.
    fn divided(&self, t: &[Vertex; 3], s: &Scene, much: f32) -> Option<Vec<Vertex>> {
        const N: usize = 3;
        let c = [0, 1, 2].map(|i| {
            self.corners
                .get(&Self::key(&t[i]))
                .cloned()
                .unwrap_or_default()
        });
        if c.iter().all(|c| !c.2) {
            return None;
        }
        let p = t.map(|v| seen(&v, s));
        let at = |i: usize, j: usize| {
            let b = [(N - i - j) as f32, i as f32, j as f32].map(|v| v / N as f32);
            let mix = |f: &dyn Fn(usize) -> f32| (0..3).map(|k| b[k] * f(k)).sum::<f32>();
            let flat = [0, 1, 2].map(|a| mix(&|k| p[k][a]));
            let mut to = flat;
            let mut rough = 0.0;
            for k in (0..3).filter(|&k| c[k].2) {
                let off = [0, 1, 2].map(|a| flat[a] - p[k][a]);
                let by = dot(&off, &c[k].1) * b[k] * 0.8 * much;
                for a in 0..3 {
                    to[a] -= by * c[k].1[a];
                }
                rough += b[k];
            }
            // Rough by where it is in the world, so that it stays as the camera moves.
            let w = to_world(&flat, s);
            let bump = (w[0] * 0.013 + w[1] * 0.021).sin() * (w[2] * 0.017 - w[1] * 0.011).sin();
            let inner = rough * (1.0 - b.iter().copied().fold(0.0, f32::max));
            for a in 0..3 {
                let n = mix(&|k| c[k].1[a]);
                to[a] += n * bump * inner * 9.0 * much;
            }
            let mut v = t[0];
            for a in 0..4 {
                v.diffuse[a] = mix(&|k| t[k].diffuse[a]);
                v.specular[a] = mix(&|k| t[k].specular[a]);
            }
            for a in 0..2 {
                v.uv0[a] = mix(&|k| t[k].uv0[a]);
                v.uv1[a] = mix(&|k| t[k].uv1[a]);
            }
            put(to, &v, s)
        };
        let mut out = Vec::with_capacity(3 * N * N);
        for i in 0..N {
            for j in 0..N - i {
                out.extend([at(i, j), at(i + 1, j), at(i, j + 1)]);
                if i + j + 1 < N {
                    out.extend([at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
                }
            }
        }
        Some(out)
    }
}

fn dot(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let long = dot(&a, &a).sqrt().max(1e-6);
    a.map(|v| v / long)
}

/// Testing: one effect alone (1 glow, 2 shade, 3 mood, 4 light, 5 water, 6 wind and stones), 9 none (`RC_EXTENDED_ONLY`).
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

/// Whether a triangle that adds light is none: what the hero stirs up in water (its rings, its splashes),
/// and flat on the ground without a colour the dust where he lands. (A spell's circle has a colour.)
fn no_light(t: &[Vertex; 3], mean: [f32; 3], waters: &[[Vertex; 3]], s: &Scene) -> bool {
    let mid = [0, 1, 2].map(|k| (t[0].pos[k] + t[1].pos[k] + t[2].pos[k]) / 3.0);
    if waters.iter().any(|w| over(&mid, w, 0.04)) {
        return true;
    }
    if !level(t, s) {
        return false;
    }
    let color = [0, 1, 2].map(|k| mean[k] * t[0].diffuse[k]);
    let most = color.iter().copied().fold(1e-3, f32::max);
    let least = color.iter().copied().fold(f32::MAX, f32::min);
    least > 0.72 * most
}

/// Whether `p` (on the screen, with its depth) lies in the triangle `t`, about as far away.
fn over(p: &[f32; 3], t: &[Vertex; 3], off: f32) -> bool {
    let side = |a: usize, b: usize| {
        let (a, b) = (&t[a].pos, &t[b].pos);
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    };
    let (a, b, c) = (side(0, 1), side(1, 2), side(2, 0));
    let within = (a >= 0.0 && b >= 0.0 && c >= 0.0) || (a <= 0.0 && b <= 0.0 && c <= 0.0);
    within && (p[2] - t[0].pos[2]).abs() < off
}

/// The piece of `tex` that `t` shows.
fn piece(tex: &Texture, t: &[Vertex; 3]) -> PieceKey {
    let (w, h) = (tex.width as f32, tex.height as f32);
    let b = bounds(t);
    let at = [
        (b[0] * w).floor().clamp(0.0, w - 1.0) as u32,
        (b[1] * h).floor().clamp(0.0, h - 1.0) as u32,
        (b[2] * w).ceil().clamp(1.0, w) as u32,
        (b[3] * h).ceil().clamp(1.0, h) as u32,
    ];
    (tex.key, at)
}

fn bright(c: &[f32; 3]) -> f32 {
    0.3 * c[0] + 0.6 * c[1] + 0.1 * c[2]
}

/// A place the camera sees at `p`, in the world, and the other way.
fn to_world(p: &[f32; 3], s: &Scene) -> [f32; 3] {
    let q = [0, 1, 2].map(|k| (p[k] - s.away[k]) / s.shrink.max(1e-3));
    [0, 1, 2].map(|c| (0..3).map(|r| s.turn[r][c] * q[r]).sum::<f32>() + s.camera[c])
}

fn to_camera(p: &[f32; 3], s: &Scene) -> [f32; 3] {
    let q = [0, 1, 2].map(|k| p[k] - s.camera[k]);
    [0, 1, 2].map(|r| (0..3).map(|c| s.turn[r][c] * q[c]).sum::<f32>() * s.shrink + s.away[r])
}

/// Whether a triangle lies level, as the ground does.
fn level(t: &[Vertex; 3], s: &Scene) -> bool {
    upward(t, s) >= 0.85
}

/// How much a triangle looks up (1: level, 0: a wall).
fn upward(t: &[Vertex; 3], s: &Scene) -> f32 {
    let normal = cross(&t.map(|v| seen(&v, s)));
    let long = normal.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
    // The world's up as the camera sees it.
    let up = (0..3).map(|r| s.turn[r][1] * normal[r]).sum::<f32>() / long;
    up.abs()
}

/// Where the camera sees a corner.
fn seen(v: &Vertex, s: &Scene) -> [f32; 3] {
    let far = (v.pos[2] - s.least) * s.per;
    let at = |k: usize| (v.pos[k] - s.centre[k]) * far / s.scale.max(1.0);
    [at(0), at(1), far]
}

/// Across a triangle, twice as long as it is large.
fn cross(p: &[[f32; 3]; 3]) -> [f32; 3] {
    let side = |k: usize| [0, 1, 2].map(|c| p[k][c] - p[0][c]);
    let (a, b) = (side(1), side(2));
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A triangle that adds light, put to the light it belongs to: one within a tile, else a new one.
fn gather(lights: &mut Vec<Light>, t: &[Vertex; 3], mean: [f32; 3], by: [f32; 4], s: &Scene) {
    let seen = t.map(|v| seen(&v, s));
    let area = cross(&seen).iter().map(|c| c * c).sum::<f32>().sqrt() / 2.0;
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
            turn: [[1.0, 0.0, 0.0], [0.0, -0.8, -0.6], [0.0, -0.6, 0.8]],
            shrink: 0.1,
            away: [0.0, 0.0, 2000.0],
            camera: [0.0; 3],
            wind: 1.0,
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
        assert_eq!(e.lamps.len(), 1);
        let at = to_camera(&e.lamps[0].place, &scene());
        assert!((at[2] - 18000.0).abs() < 40.0, "{at:?}");
        assert_eq!(plan.passes.last().map(|p| p.to), Some(Slot::Whole));
    }
}
