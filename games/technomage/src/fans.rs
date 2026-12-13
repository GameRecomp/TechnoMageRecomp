// SPDX-License-Identifier: MIT
//! The fans of the Canyon's mine stay blown up (docs/ORIGINAL-BUGS.md, 23). The original keeps
//! nothing of it: a fan flies off its place when a bomb goes off near it, and hung there again as
//! soon as the level was left or a saved game loaded. Kept in two bytes of the world's state the
//! game has no use for (`worlds::FANS_BLOWN_UP`), so it is forgotten and saved as the rest of it is:
//! `fans_blown_up` in the saved game.

use rc_runtime::cpu::Cpu;
use rc_runtime::dispatch::{call_guest, call_original};
use rc_runtime::mem::Mem;
use technomage_save::worlds::{FANS, FANS_BLOWN_UP};

/// A fan's turn each frame (its argument): it spins, flies off, or lies on the ground.
pub const FAN: u32 = 0x0047_4fc0;
/// Ends an animated picture, the blur of a fan's blades (its argument).
const END_PICTURE: u32 = 0x0040_1e51;

const WORLD: u32 = 0x0056_3c6c;
const STAGE: u32 = 0x0056_3c70;
const CANYON: u32 = 5;
/// The Canyon's state (a pointer).
const STATE: u32 = 0x0056_4df8;

// A fan: what it does, and for how long it has been flying (up to `FLIGHT`).
const DOING: u32 = 0x8c;
const HANGS: u8 = 0;
const FLIES: u8 = 1;
const FLOWN: u32 = 0x70;
const FLIGHT: u32 = 0x400;

/// Which of the mine's fans `fan` is, by the tile it was hung up at.
fn which(m: Mem, fan: u32) -> Option<usize> {
    if m.ld32(WORLD) != CANYON {
        return None;
    }
    let tile = |at: u32| m.ld32(fan + at) as i32 >> 11;
    let here = (m.ld32(STAGE) as u8, tile(0x74), tile(0x7c));
    FANS.iter().position(|f| *f == here)
}

pub fn fan(c: &mut Cpu) {
    let m = c.mem();
    let fan = c.arg(0);
    let which = which(m, fan).filter(|_| m.ld8(fan + DOING) == HANGS);
    let Some(i) = which else {
        return call_original(c, FAN);
    };
    let blown_up = m.ld32(STATE) + FANS_BLOWN_UP as u32;
    if m.ld16(blown_up) >> i & 1 == 1 {
        take_down(c, fan);
    }
    call_original(c, FAN);
    if m.ld8(fan + DOING) != HANGS {
        m.st16(blown_up, m.ld16(blown_up) | 1 << i);
    }
}

/// A fan that was blown up before, at the end of its flight: it drops to the ground from there.
fn take_down(c: &mut Cpu, fan: u32) {
    let m = c.mem();
    // As the game moves it while it flies: its direction, from where it hung.
    for (at, direction, from) in [(0x20, 0x80, 0x74), (0x28, 0x84, 0x7c)] {
        let way = m.ld32(fan + direction).wrapping_mul(FLIGHT) >> 10;
        m.st32(fan + at, m.ld32(fan + from).wrapping_add(way));
    }
    m.st32(fan + FLOWN, FLIGHT);
    m.st8(fan + DOING, FLIES);
    // It lies flat, falls, and does not turn any more.
    m.st16(fan + 0x42, 0x400);
    m.st16(fan + 0x44, 0xc00);
    m.st16(fan + 0xfc, 0);
    m.st32(fan + 0xdc, m.ld32(fan + 0xdc) | 1);
    let blades = m.ld32(fan + 0x88);
    if blades != 0 {
        call_guest(c, END_PICTURE, &[blades]);
    }
}
