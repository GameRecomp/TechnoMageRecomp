// SPDX-License-Identifier: MIT
//! The extended graphics' passes (`effects.rs`) run by the player's WebGL2 renderer (web/gl.js), which
//! gets the shaders naga made of `effects.wgsl` and the passes as words:
//!
//! | words | what |
//! |---|---|
//! | 1 | the pass's number (`effects::ENTRIES`) |
//! | 3 | the picture it draws into (`effects::Slot`), its width and height |
//! | 6 | the pictures it reads (0: none) |
//! | 1 | flags: 1 adds to what is there, 2 has a depth of its own |
//! | 1 | how many pieces of triangles `n` (0: the whole picture) |
//! | 4 n | each: its texture's id and flags (as in `web.rs`), its first corner, how many |
//! | 236 | the uniforms (`effects::Uniforms`) |

use super::effects::{Corner, Effects, Slot, Uniforms, DRAWING};
use super::web::Renderer;
use super::Command;
use crate::render::Scene;

/// A program's shaders; `names`: the uniform blocks of the two, the textures 1 to 6 (empty: not read).
struct Program {
    vertex: &'static str,
    fragment: &'static str,
    names: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/glsl.rs"));

#[link(wasm_import_module = "rc_js")]
unsafe extern "C" {
    /// Program `i`'s shaders and names (UTF-8); 1 if WebGL took them.
    fn gl_extend_program(
        i: u32,
        vertex: *const u8,
        vertex_len: usize,
        fragment: *const u8,
        fragment_len: usize,
        names: *const u8,
        names_len: usize,
    ) -> i32;
    /// Run the passes over the target.
    fn gl_extend(corners: *const f32, corners_len: usize, words: *const u32, passes: usize);
}

pub(super) struct Extended {
    effects: Effects,
    /// Whether WebGL took the shaders; else the world stays as it is.
    works: bool,
}

impl Extended {
    fn new() -> Extended {
        // SAFETY: the texts are valid for the calls.
        let works = GLSL.iter().enumerate().all(|(i, p)| unsafe {
            gl_extend_program(
                i as u32,
                p.vertex.as_ptr(),
                p.vertex.len(),
                p.fragment.as_ptr(),
                p.fragment.len(),
                p.names.as_ptr(),
                p.names.len(),
            ) == 1
        });
        Extended {
            effects: Effects::default(),
            works,
        }
    }
}

impl Renderer {
    /// The world's draws made ready (`Effects::dress`).
    pub(super) fn dress(&mut self, world: &mut [Command], s: &Scene) {
        let x = self
            .extended
            .get_or_insert_with(|| Box::new(Extended::new()));
        if x.works {
            x.effects.dress(world, s);
        }
    }

    /// The passes over the target (`size`), which holds the world as `world` draws it.
    pub(super) fn extend(
        &mut self,
        world: &[Command],
        view: (u32, u32),
        size: (u32, u32),
        s: &Scene,
    ) {
        let mut x = self
            .extended
            .take()
            .unwrap_or_else(|| Box::new(Extended::new()));
        if x.works {
            let plan = x.effects.plan(world, view, size, s, false);
            let mut words: Vec<u32> = Vec::new();
            for p in &plan.passes {
                words.extend([p.entry as u32, p.to as u32, p.size.0, p.size.1]);
                words.extend(p.from.map(|s| s as u32));
                words.push(u32::from(p.adds) | u32::from(p.to == Slot::Info) << 1);
                let pieces = &plan.pieces[p.pieces.clone()];
                debug_assert!(p.entry < DRAWING || pieces.is_empty());
                words.push(pieces.len() as u32);
                for piece in pieces {
                    let (id, flags) = piece
                        .texture
                        .as_ref()
                        .map_or((0, 0), |t| self.game_texture(t));
                    words.extend([id, flags, piece.corners.start, piece.corners.len() as u32]);
                }
                words.extend_from_slice(bytemuck::cast_slice::<Uniforms, u32>(&[p.uniforms]));
            }
            let corners = bytemuck::cast_slice::<Corner, f32>(&plan.corners);
            // SAFETY: both lists are valid for the call.
            unsafe {
                gl_extend(
                    corners.as_ptr(),
                    corners.len(),
                    words.as_ptr(),
                    plan.passes.len(),
                );
            }
        }
        self.extended = Some(x);
    }
}
