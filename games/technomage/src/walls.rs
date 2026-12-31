// SPDX-License-Identifier: MIT
//! The hero stands still when he walks against a wall (issue #12), a deviation from the original
//! (docs/ORIGINAL-BUGS.md, 25). The game lets him walk in as far as a limit and then puts him back,
//! by the middle of the cells of a coarse grid that are in the way: up to a sixth of a tile more
//! than needed. So he walked in for some frames, sprang back and walked in again, and the camera
//! with him.
//!
//! The springing also carries him past corners, and doors and people ask where he is. So the game's
//! own numbers stay as they are, to the unit, and he is only drawn at another place ([`shown`]) and
//! followed there by the camera ([`follow`]). That one is put back only as far as the game itself would let him
//! stand, follows a wall without leaving it, and is never farther from his own than [`LEASH`]. Away
//! from walls the two are one.
//!
//! At a jagged corner of the grid even that place finds no rest: what is left of a step along the
//! wall leads him to one side and back again, a pixel or three each frame, and on uneven ground
//! his height springs with his own place. So he is drawn on a short rope behind it ([`SLACK`]): where he is
//! while it only goes to and fro around him, and after it, evenly, when it goes on.

use std::sync::Mutex;

use rc_runtime::cpu::{Cpu, ESP};
use rc_runtime::dispatch::call_original;
use rc_runtime::mem::Mem;

/// Keeps a character (its first argument) out of walls and on the ground, after it has moved.
pub const KEEP_OUT: u32 = 0x0040_1d89;

/// Moves the camera towards what it follows (its second argument, the hero's place from the frame
/// before in `TARGET`, x, height, z in 256ths), in the hero's turn.
pub const FOLLOW: u32 = 0x0040_1adc;
const TARGET: u32 = 0x0059_a490;

/// The hero's character.
const HERO: u32 = 0x0059_142c;
/// Where a character is (x, height, z) and was the frame before: all that `KEEP_OUT` changes, but
/// for a note that nobody stands on a moving platform.
const PLACE: u32 = 0x20;
const PLACE_WORDS: usize = 6;
const BEFORE: usize = 3;
const PLATFORM: u32 = 0x0059_a41c;

/// The farthest the place shown is from his own (a tile is 2048 wide): more than he springs back
/// at a wall.
const LEASH: i64 = 512;
/// How far the place he is drawn at stays behind the one worked out, at a wall (two pixels), and of
/// that how much in height.
const SLACK: i32 = 28;
const SLACK_UP: (i32, i32) = (4, 7);
/// Moved by more than this between two turns, he was put elsewhere (a door, a saved game).
const ELSEWHERE: i32 = 256;
/// How often the way back is halved: to a thirty-second of it.
const HALVINGS: u32 = 5;

/// A place on the ground (x, z), or a step.
type Ground = [i32; 2];

fn add(a: Ground, b: Ground) -> Ground {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: Ground, b: Ground) -> Ground {
    [a[0] - b[0], a[1] - b[1]]
}

fn square(a: Ground) -> i64 {
    a.iter().map(|&v| i64::from(v).pow(2)).sum()
}

/// Where the hero is, the place next to the wall worked out for him, and what the one he is drawn at is
/// off from his own (x, height, z).
#[derive(Clone, Copy)]
struct Places {
    his: Ground,
    shown: Ground,
    height: i32,
    drawn: [i32; 3],
    /// The rope's length now.
    slack: i32,
}

static PLACES: Mutex<Places> = Mutex::new(Places {
    his: [0; 2],
    shown: [0; 2],
    height: 0,
    drawn: [0; 3],
    slack: 0,
});

/// What a call finds and leaves: the character's place, the note, the registers.
#[derive(Clone, Copy)]
struct State {
    place: [u32; PLACE_WORDS],
    platform: u32,
    registers: [u32; 8],
}

impl State {
    fn of(c: &Cpu, character: u32) -> State {
        let m = c.mem();
        State {
            place: std::array::from_fn(|i| m.ld32(character + PLACE + 4 * i as u32)),
            platform: m.ld32(PLATFORM),
            registers: c.r,
        }
    }

    fn put(&self, c: &mut Cpu, character: u32) {
        let m = c.mem();
        for (i, &v) in self.place.iter().enumerate() {
            m.st32(character + PLACE + 4 * i as u32, v);
        }
        m.st32(PLATFORM, self.platform);
        c.r = self.registers;
    }

    /// The place on the ground now (0) or the frame before (`BEFORE`).
    fn ground(&self, when: usize) -> Ground {
        [self.place[when] as i32, self.place[when + 2] as i32]
    }

    fn set_ground(&mut self, when: usize, to: Ground) {
        self.place[when] = to[0] as u32;
        self.place[when + 2] = to[1] as u32;
    }
}

/// A call of `KEEP_OUT`, to be made again for other places.
struct Call {
    character: u32,
    state: State,
    /// The return address and the arguments.
    stack: [u32; 4],
}

impl Call {
    fn new(c: &Cpu) -> Call {
        let (m, character) = (c.mem(), c.arg(0));
        Call {
            character,
            state: State::of(c, character),
            stack: std::array::from_fn(|i| m.ld32(c.r[ESP] + 4 * i as u32)),
        }
    }

    /// Make it for a character that went from `from` to `to`: what it leaves.
    fn make(&self, c: &mut Cpu, from: Ground, to: Ground) -> State {
        let mut state = self.state;
        state.set_ground(0, to);
        state.set_ground(BEFORE, from);
        state.put(c, self.character);
        let m: Mem = c.mem();
        for (i, &v) in self.stack.iter().enumerate() {
            m.st32(c.r[ESP] + 4 * i as u32, v);
        }
        call_original(c, KEEP_OUT);
        State::of(c, self.character)
    }

    /// Whether the game lets it stand at `at`. (It looks at the place before, too, and adds up what
    /// each of them is put back by: standing, they are one.)
    fn stands(&self, c: &mut Cpu, at: Ground) -> bool {
        self.make(c, at, at).ground(0) == at
    }

    /// The place next to a wall for a step from `from` to `to`: `to` itself where nothing is in the
    /// way, else as near to it as the game lets it stand, on the way to where it would be put.
    fn settle(&self, c: &mut Cpu, from: Ground, to: Ground) -> Ground {
        if self.stands(c, to) {
            return to;
        }
        let put = self.make(c, to, to).ground(0);
        if !self.stands(c, put) {
            // A corner: another wall puts it back again.
            return if self.stands(c, from) { from } else { put };
        }
        let back = sub(put, to);
        let part = |n: i32| [0, 1].map(|k| to[k] + back[k] * n / (1 << HALVINGS));
        let (mut blocked, mut free) = (0, 1 << HALVINGS);
        while free - blocked > 1 {
            let middle = (free + blocked) / 2;
            if self.stands(c, part(middle)) {
                free = middle;
            } else {
                blocked = middle;
            }
        }
        // The grid's edge is jagged. Away from the wall it goes only when it has to: of the step
        // that is left, it takes the part along the wall if it may stand there. If not, and the
        // step leads at least as much away from the wall as along it, it stays, if it may.
        let to = part(free);
        let along = along(from, to, back);
        if along != to && self.stands(c, along) {
            return along;
        }
        if square(sub(to, along)) >= square(sub(along, from)) && self.stands(c, from) {
            return from;
        }
        to
    }
}

/// The end of the step from `from` to `to` without what of it goes the way `back`.
fn along(from: Ground, to: Ground, back: Ground) -> Ground {
    let step = sub(to, from).map(i64::from);
    let away = step[0] * i64::from(back[0]) + step[1] * i64::from(back[1]);
    if away <= 0 {
        return to;
    }
    [0, 1].map(|k| to[k] - (away * i64::from(back[k]) / square(back)) as i32)
}

/// `at` pulled after `to` on a rope of `slack`.
fn pulled(at: Ground, to: Ground, slack: i32) -> Ground {
    let off = sub(at, to);
    let long = square(off);
    if long <= i64::from(slack).pow(2) {
        return at;
    }
    let by = f64::from(slack) / (long as f64).sqrt();
    add(to, off.map(|v| (f64::from(v) * by) as i32))
}

/// `off` no longer than the leash.
fn held(off: Ground) -> Ground {
    let long = square(off);
    if long <= LEASH * LEASH {
        return off;
    }
    let by = LEASH as f64 / (long as f64).sqrt();
    off.map(|v| (f64::from(v) * by) as i32)
}

pub fn keep_out(c: &mut Cpu) {
    let character = c.arg(0);
    if character != c.mem().ld32(HERO) || !rc_platform::render::steady() {
        return call_original(c, KEEP_OUT);
    }
    let call = Call::new(c);
    call_original(c, KEEP_OUT);
    let after = State::of(c, character);
    let (from, to, his) = (
        call.state.ground(BEFORE),
        call.state.ground(0),
        after.ground(0),
    );
    let height = after.place[1] as i32;
    let mut places = PLACES.lock().expect("the hero's places");
    let [x, up, z] = places.drawn;
    let mut drawn = add(places.his, [x, z]);
    let mut drawn_up = places.height + up;
    if sub(from, places.his).iter().any(|v| v.abs() > ELSEWHERE) {
        places.shown = from;
        drawn = from;
        drawn_up = height;
    }
    let mut shown = his;
    let mut free = true;
    if places.shown != from || his != to {
        // The same step from where he is shown.
        let step = add(places.shown, sub(to, from));
        let at = call.settle(c, places.shown, step);
        let mut off = sub(his, at);
        free = at == step && his == to;
        if free {
            // Nothing in the way of either: they come together.
            off = off.map(|v| v * 7 / 8);
        }
        shown = sub(his, held(off));
        after.put(c, character);
    }
    let slack = if free { places.slack * 7 / 8 } else { SLACK };
    drawn = pulled(drawn, shown, slack);
    let slack_up = slack * SLACK_UP.0 / SLACK_UP.1;
    drawn_up = drawn_up.clamp(height - slack_up, height + slack_up);
    let [x, z] = sub(drawn, his);
    *places = Places {
        his,
        shown,
        height,
        drawn: [x, drawn_up - height, z],
        slack,
    };
}

/// Where the hero is (x, height, z) and how far from there he is drawn, if he is not there. (Moved since
/// by something else, a door or a platform, he is drawn where he is.)
fn apart(m: Mem) -> Option<([i32; 3], [i32; 3])> {
    let hero = m.ld32(HERO);
    if hero == 0 || !rc_platform::render::steady() {
        return None;
    }
    let places = *PLACES.lock().expect("the hero's places");
    let at = [0, 4, 8].map(|o| m.ld32(hero + PLACE + o) as i32);
    (places.drawn != [0; 3] && [at[0], at[2]] == places.his).then_some((at, places.drawn))
}

/// `f`, which draws the hero, with him at the place he is drawn at.
pub fn shown(c: &mut Cpu, f: impl FnOnce(&mut Cpu)) {
    let m = c.mem();
    let Some((at, off)) = apart(m) else {
        return f(c);
    };
    let hero = m.ld32(HERO) + PLACE;
    let put = |to: [i32; 3]| {
        for (o, v) in [0, 4, 8].into_iter().zip(to) {
            m.st32(hero + o, v as u32);
        }
    };
    put([0, 1, 2].map(|k| at[k] + off[k]));
    f(c);
    put(at);
}

/// The camera follows him where he is drawn, as smoothly as the game has it. (What it looks at, set
/// elsewhere, stays his own place: a level's script goes by that.)
pub fn follow(c: &mut Cpu) {
    let m = c.mem();
    let apart = apart(m).filter(|_| c.arg(1) == TARGET);
    let Some((_, off)) = apart else {
        return call_original(c, FOLLOW);
    };
    let place = [0, 4, 8].map(|o| TARGET + o);
    let target = place.map(|a| m.ld32(a));
    for ((a, v), by) in place.into_iter().zip(target).zip(off) {
        m.st32(a, v.wrapping_add((by as u32) << 8));
    }
    call_original(c, FOLLOW);
    for (a, v) in place.into_iter().zip(target) {
        m.st32(a, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_along_the_wall_keeps_its_way() {
        // The wall is at larger z: he is put back towards smaller ones.
        let along = |to| along([1000, 2000], to, [0, -336]);
        // Nearer to it, or past it: as it is.
        assert_eq!(along([989, 2008]), [989, 2008]);
        assert_eq!(along([989, 2000]), [989, 2000]);
        // Away from it: only the way along it is left.
        assert_eq!(along([989, 1997]), [989, 2000]);
        assert_eq!(along([1000, 1946]), [1000, 2000]);
    }

    #[test]
    fn a_wall_at_an_angle() {
        // (-50, 10) is 20 back along (-1, -1) and 30 along the wall.
        assert_eq!(super::along([0, 0], [-50, 10], [-300, -300]), [-30, 30]);
    }

    #[test]
    fn to_and_fro_moves_nothing() {
        // As at a tree in Dreamertown.
        let mut at = [65_536, 135_940];
        for to in [[65_524, 135_938], [65_548, 135_942], [65_523, 135_942]] {
            at = pulled(at, to, SLACK);
        }
        assert_eq!(at, [65_536, 135_940]);
        // Going on, it goes along, as fast.
        for k in 1..20 {
            at = pulled(at, [65_536 + 12 * k, 135_940], SLACK);
        }
        assert_eq!(at, [65_536 + 12 * 19 - SLACK, 135_940]);
        // Without a rope it is there.
        assert_eq!(pulled(at, [7, 8], 0), [7, 8]);
    }

    #[test]
    fn the_leash() {
        assert_eq!(held([300, -400]), [300, -400]);
        assert_eq!(held([600, -800]), [307, -409]);
    }
}
