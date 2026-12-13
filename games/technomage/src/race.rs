// SPDX-License-Identifier: MIT
//! The beetle race steers alike at every frame rate (docs/ORIGINAL-BUGS.md, 24; issue #11). Each
//! frame the original takes 10 parts of a frame's time off the steering and puts 14 on while the
//! hero steers, each cut to a whole number: from 210 frames a second on, and 140 to 149, both
//! are the same number and nothing is left of the steering. The mouse's share is rounded down with
//! its sign, so only the way to the left was left of it.
//!
//! The steering is worked out here, in steps of a sixtieth of a second and with its fractions, and
//! the game's own values are set so that its sums come to the same: the rest of the hero's turn
//! (speed, camera, the beetle itself) stays the game's.

use std::sync::Mutex;

use rc_runtime::cpu::Cpu;
use rc_runtime::dispatch::call_original;
use rc_runtime::mem::Mem;

use crate::patches::{MOUSE, PAD_BITS, POINTER_ON, RACING, SINE};

/// The hero's turn each frame: the input moves him, or his beetle.
pub const HERO_TURN: u32 = 0x0040_1172;

/// A frame's time (4096: a thirtieth of a second; 512 at the least).
const FRAME_TIME: u32 = 0x00de_8f60;
/// How hard the hero steers (left above 0), at most `HARDEST`.
const STEERING: u32 = 0x0059_a4d4;
/// The camera's direction, in the race the beetle's too (4096 to a turn).
const DIRECTION: u32 = 0x0059_8ab0;
/// The direction from the hero to the pointer on the screen.
const TO_POINTER: u32 = 0x014d_b400;
/// The game's state; in this one the beetle runs by itself (a scene).
const STATE: u32 = 0x0056_3c84;
const SCENE: u32 = 8;

const LEFT: u32 = 0x8001;
const RIGHT: u32 = 0x2002;

const ONE: i32 = 4096;
/// Put on the steering and taken off it in a thirtieth of a second.
const PUT_ON: i32 = 14;
const TAKEN_OFF: i32 = 10;
const HARDEST: i32 = 112;
/// A step: a sixtieth of a second.
const STEP: i32 = 2048;

/// The steering with its fractions.
#[derive(Clone, Copy, Default)]
struct Race {
    steering: f32,
    /// The part of the direction's change not yet given to the game.
    turned: f32,
    /// Time not yet stepped through.
    time: i32,
}

static RACE: Mutex<Race> = Mutex::new(Race {
    steering: 0.0,
    turned: 0.0,
    time: 0,
});

impl Race {
    /// A frame of `dt`, steered by `by` (`-PUT_ON` to `PUT_ON`): how far the direction turns.
    fn frame(&mut self, dt: i32, by: i32) -> i32 {
        self.time += dt;
        while self.time >= STEP {
            self.time -= STEP;
            let part = STEP as f32 / ONE as f32;
            let off = (TAKEN_OFF as f32 * part).min(self.steering.abs());
            let steering = self.steering - off * self.steering.signum() + by as f32 * part;
            self.steering = steering.clamp(-HARDEST as f32, HARDEST as f32);
        }
        self.turned += self.steering * 2.0 / 3.0 * dt as f32 / ONE as f32;
        let whole = self.turned.trunc();
        self.turned -= whole;
        whole as i32
    }

    fn whole(&self) -> i32 {
        self.steering.round() as i32
    }
}

/// What the game turns by itself with the steering `s`.
fn game_turns(s: i32, dt: i32) -> i32 {
    (s * 2 / 3 * dt) >> 12
}

/// The steering that the game's frame makes `s` of, after it took its part off and put `on` on.
fn before(s: i32, on: i32, dt: i32) -> i32 {
    let left = s - on;
    left + left.signum() * ((dt * TAKEN_OFF) >> 12)
}

/// How the pointer steers with the hero looking in `direction` (right above 0, as the game has it).
fn pointer_steers(m: Mem, direction: i32) -> i32 {
    let angle = (i32::from(m.ld16(TO_POINTER)) + direction) as u32 & 0xfff;
    let sine = i32::from(m.ld16(SINE + 4 * angle) as i16);
    (sine * 22 / ONE).clamp(-PUT_ON, PUT_ON)
}

pub fn hero_turn(c: &mut Cpu) {
    let m = c.mem();
    if m.ld32(RACING) == 0 {
        return call_original(c, HERO_TURN);
    }
    let dt = m.ld32(FRAME_TIME) as i32;
    let direction = m.ld32(DIRECTION) as i32;
    let mouse = m.ld32(MOUSE) & POINTER_ON != 0;
    let scene = m.ld32(STATE) & SCENE != 0;
    let pad = m.ld32(PAD_BITS);
    let keys = i32::from(pad & LEFT != 0) - i32::from(pad & RIGHT != 0);

    let mut race = RACE.lock().expect("race");
    // A race begun or loaded: the game set its value anew.
    let steering = m.ld32(STEERING) as i32;
    if race.whole() != steering {
        *race = Race {
            steering: steering as f32,
            ..Race::default()
        };
    }
    let by = match (scene, mouse) {
        (true, _) => 0,
        (_, true) => -pointer_steers(m, direction),
        _ => keys * PUT_ON,
    };
    let turns = race.frame(dt, by);
    let s = race.whole();
    drop(race);

    let direction = direction + turns - game_turns(s, dt);
    m.st32(DIRECTION, direction as u32);
    // What the game will put on, cut as it does.
    let on = match (scene, mouse) {
        (true, _) => 0,
        (_, true) => -((dt * pointer_steers(m, direction)) >> 12),
        _ => keys * ((dt * PUT_ON) >> 12),
    };
    m.st32(STEERING, before(s, on, dt) as u32);
    call_original(c, HERO_TURN);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame times of 30 to 240 frames a second, those without any steering among them.
    const TIMES: [i32; 8] = [4096, 2048, 1228, 1024, 860, 819, 585, 512];

    #[test]
    fn steers_alike_at_every_frame_rate() {
        for by in [PUT_ON, -PUT_ON, 12] {
            let turned = TIMES.map(|dt| {
                let mut race = Race::default();
                // Two seconds.
                (0..60 * ONE / dt).map(|_| race.frame(dt, by)).sum::<i32>()
            });
            for t in turned {
                assert!((t - turned[1]).abs() <= turned[1].abs() / 25, "{turned:?}");
            }
            assert_eq!(turned[1].signum(), by.signum());
        }
    }

    #[test]
    fn left_and_right_are_the_same() {
        for dt in TIMES {
            let [mut left, mut right] = [Race::default(); 2];
            for _ in 0..500 {
                assert_eq!(left.frame(dt, 9), -right.frame(dt, -9));
            }
        }
    }

    #[test]
    fn the_game_comes_to_the_same() {
        for dt in TIMES {
            for s in -HARDEST..=HARDEST {
                for on in [0, (dt * PUT_ON) >> 12, -((dt * PUT_ON) >> 12)] {
                    // As the game does it: towards 0, not past it, then the steering.
                    let b = before(s, on, dt);
                    let off = ((dt * TAKEN_OFF) >> 12).min(b.abs());
                    assert_eq!(b - b.signum() * off + on, s);
                }
            }
        }
    }
}
