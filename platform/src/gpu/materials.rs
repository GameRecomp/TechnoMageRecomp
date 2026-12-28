// SPDX-License-Identifier: MIT
//! What a game's textures show, for the extended graphics: a table made once from all of the game's
//! levels, not guessed from colours while it runs.
//!
//! A line of the table is a texture page (the FNV-1a hash of its texels as the game has them, in
//! hexadecimal) and its cells, 32 by 32, row by row: a letter for the material, before it how often it
//! follows (none: once).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Cells of a page across and down.
const CELLS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    /// Ground with grass on it, also partly (a path's border).
    Grass,
    Stone,
    /// A plant's leaves and branches: the wind moves them.
    Plant,
    Water,
    /// It shines itself: a flame, a lamp's glass.
    Lamp,
    /// Known, and none of these.
    Other,
}

impl Material {
    fn of(letter: u8) -> Option<Self> {
        Some(match letter {
            b'G' => Self::Grass,
            b'S' => Self::Stone,
            b'P' => Self::Plant,
            b'W' => Self::Water,
            b'L' => Self::Lamp,
            b'o' => Self::Other,
            _ => return None,
        })
    }
}

type Cells = Vec<Option<Material>>;

static TABLE: OnceLock<HashMap<u64, Cells>> = OnceLock::new();
/// The hash of each texture seen, by its surface and version.
static PAGES: Mutex<Option<HashMap<(u32, u32), u64>>> = Mutex::new(None);

/// The game's table.
pub fn set_materials(table: &str) {
    let _ = TABLE.set(read(table));
}

fn read(table: &str) -> HashMap<u64, Cells> {
    let line = |l: &str| {
        let (hash, runs) = l.split_once(' ')?;
        let hash = u64::from_str_radix(hash, 16).ok()?;
        let mut cells = Vec::with_capacity(CELLS * CELLS);
        let mut n = 0;
        for b in runs.bytes() {
            if b.is_ascii_digit() {
                n = (10 * n + usize::from(b - b'0')).min(CELLS * CELLS);
            } else {
                cells.extend(std::iter::repeat_n(Material::of(b), n.max(1)));
                n = 0;
            }
        }
        cells.resize(CELLS * CELLS, None);
        Some((hash, cells))
    };
    table.lines().filter_map(line).collect()
}

/// A texture is about to be drawn: `texels`, as the game has it, tells which page it is.
pub fn note_page(surface: u32, version: u32, texels: impl FnOnce() -> u64) {
    if TABLE.get().is_none() {
        return;
    }
    let mut pages = PAGES.lock().expect("pages");
    let pages = pages.get_or_insert_with(HashMap::new);
    if pages.len() > 4096 {
        pages.clear();
    }
    pages.entry((surface, version)).or_insert_with(texels);
}

/// A page's hash.
pub fn page_hash(texels: &[[u8; 4]]) -> u64 {
    texels.iter().fold(0xcbf2_9ce4_8422_2325, |h, t| {
        (h ^ u64::from(u32::from_le_bytes(*t))).wrapping_mul(0x100_0000_01b3)
    })
}

/// What the texture shows at `uv`; none if the table does not know.
pub fn material(surface: u32, version: u32, uv: [f32; 2]) -> Option<Material> {
    let hash = *(PAGES.lock().expect("pages").as_ref()?).get(&(surface, version))?;
    let cells = TABLE.get()?.get(&hash)?;
    let at = |v: f32| ((v * CELLS as f32) as usize).min(CELLS - 1);
    cells[at(uv[1]) * CELLS + at(uv[0])]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_are_read() {
        let t = read("00000000000000ff 33GS2.P\nno line\n");
        let c = &t[&0xff];
        assert_eq!(c.len(), CELLS * CELLS);
        assert_eq!(c[32], Some(Material::Grass));
        assert_eq!(c[33], Some(Material::Stone));
        assert_eq!(c[34], None);
        assert_eq!(c[36], Some(Material::Plant));
        assert_eq!(c[37], None);
    }
}
