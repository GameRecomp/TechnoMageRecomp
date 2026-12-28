// SPDX-License-Identifier: MIT
//! The Vita's buttons as the game's PlayStation pad, the left stick with them, and the touch screen
//! in front as the other systems' (`crate::touch`: buttons to touch while playing, the mouse in the
//! menus). It has no L2 and R2, which turn the camera and are held far more than L1 and R1: L and R
//! are those, and the right stick pushed up is L1 (the quest log), down R1 (the map); in the
//! menus, where L1 and R1 turn pages, L and R are both. The touch pad on the back is left alone: the
//! hands that hold the console lie on it.

use crate::{input, pad, Input};

/// `SceCtrlData`.
#[repr(C)]
#[derive(Default)]
struct Ctrl {
    time: u64,
    buttons: u32,
    lx: u8,
    ly: u8,
    rx: u8,
    ry: u8,
    rest: [u8; 16],
}

/// `SceTouchReport` and `SceTouchData`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Report {
    id: u8,
    force: u8,
    x: i16,
    y: i16,
    rest: [u8; 10],
}

#[repr(C)]
#[derive(Default)]
struct Touch {
    time: u64,
    status: u32,
    count: u32,
    reports: [Report; 8],
}

#[link(name = "SceCtrl_stub")]
unsafe extern "C" {
    fn sceCtrlSetSamplingMode(mode: i32) -> i32;
    fn sceCtrlPeekBufferPositive(port: i32, data: *mut Ctrl, count: i32) -> i32;
}
#[link(name = "SceTouch_stub")]
unsafe extern "C" {
    fn sceTouchSetSamplingState(port: u32, state: i32) -> i32;
    fn sceTouchPeek(port: u32, data: *mut Touch, count: u32) -> i32;
}

/// `SCE_CTRL_MODE_ANALOG`; the touch screen's port, its units for a pixel of the screen.
const ANALOG: i32 = 1;
const FRONT: u32 = 0;
const UNITS: f32 = 2.0;

const BUTTONS: [(u32, u16); 6] = [
    (0x0001, pad::SELECT),
    (0x0008, pad::START),
    (0x1000, pad::TRIANGLE),
    (0x2000, pad::CIRCLE),
    (0x4000, pad::CROSS),
    (0x8000, pad::SQUARE),
];
/// L and R.
const L: u32 = 0x100;
const R: u32 = 0x200;
const UP: u32 = 0x10;
const RIGHT: u32 = 0x20;
const DOWN: u32 = 0x40;
const LEFT: u32 = 0x80;

/// A stick's axis (0 to 255, 128 its middle, where it never rests exactly).
fn axis(v: u8) -> i16 {
    let v = i32::from(v) - 128;
    if v.abs() < 24 {
        0
    } else {
        (v * 256).clamp(-32767, 32767) as i16
    }
}

fn read(c: &Ctrl) -> (u16, i16, i16) {
    let mut buttons = BUTTONS
        .iter()
        .filter(|(b, _)| c.buttons & b != 0)
        .fold(0, |all, (_, b)| all | b);
    let menu = crate::touch::mode() == crate::touch::Mode::Menu;
    for (held, camera, page) in [(L, pad::L2, pad::L1), (R, pad::R2, pad::R1)] {
        if c.buttons & held != 0 {
            buttons |= camera | if menu { page } else { 0 };
        }
    }
    let pushed = |v: i16, less, more| match v {
        ..=-16384 => less,
        16384.. => more,
        _ => 0,
    };
    // The way it is pushed most, not both.
    let (x, y) = (axis(c.rx), axis(c.ry));
    buttons |= if x.unsigned_abs() >= y.unsigned_abs() {
        pushed(x, pad::L2, pad::R2)
    } else {
        pushed(y, pad::L1, pad::R1)
    };
    let held = |b: u32| i16::from(c.buttons & b != 0);
    let way = (held(RIGHT) - held(LEFT), held(DOWN) - held(UP));
    if way == (0, 0) {
        (buttons, axis(c.lx), axis(c.ly))
    } else {
        (buttons, way.0 * 32767, way.1 * 32767)
    }
}

/// The fingers on the screen, by the system's numbers, and what they do in the game's menus: the
/// first is the mouse with its left button, a second one meanwhile the right button.
#[derive(Default)]
struct Fingers {
    down: Vec<(u8, (f32, f32))>,
    /// The first finger, where, whether its button is down yet, and the game's frame it came in.
    first: Option<(u8, (i32, i32), bool, u64)>,
    second: Option<u8>,
}

impl Fingers {
    /// A place on the touch screen as one of the game's screen (margins included).
    fn place(r: &Report) -> ((f32, f32), f32) {
        let (w, h) = crate::latest_game_size();
        let (w, h) = (w.max(1), h.max(1));
        let (x, y, pw, ph) = super::place(w, h);
        let to = |v: i16, from: u32, size: u32, of: u32| {
            let v = (f32::from(v) / UNITS - from as f32) * of as f32 / size.max(1) as f32;
            v.clamp(0.0, of as f32 - 1.0)
        };
        ((to(r.x, x, pw, w), to(r.y, y, ph, h)), w as f32)
    }

    fn follow(&mut self, t: &Touch) {
        use crate::touch::Phase;
        // The button goes down a frame after the pointer moved there: the game takes them apart.
        if let Some((_, _, down @ false, since)) = &mut self.first {
            if crate::frame_number() > *since {
                *down = true;
                button(0, true);
            }
        }
        let now = &t.reports[..(t.count as usize).min(t.reports.len())];
        if !now.is_empty() {
            crate::touch::set_in_use(true);
        }
        let gone: Vec<_> = self
            .down
            .iter()
            .filter(|(id, _)| !now.iter().any(|r| r.id == *id))
            .copied()
            .collect();
        for (id, at) in gone {
            self.down.retain(|d| d.0 != id);
            let width = crate::latest_game_size().0 as f32;
            if !crate::touch::finger(u64::from(id), Phase::End, at.0, at.1, width) {
                self.lifted(id);
            }
        }
        for r in now {
            let (at, width) = Fingers::place(r);
            let known = self.down.iter().position(|d| d.0 == r.id);
            let phase = match known {
                Some(k) if self.down[k].1 == at => continue,
                Some(k) => {
                    self.down[k].1 = at;
                    Phase::Move
                }
                None => {
                    self.down.push((r.id, at));
                    Phase::Start
                }
            };
            if crate::touch::finger(u64::from(r.id), phase, at.0, at.1, width) {
                continue;
            }
            let to = (at.0 as i32, at.1 as i32);
            if phase == Phase::Start {
                if self.first.is_none() {
                    input(Input::Cursor { x: to.0, y: to.1 });
                    self.first = Some((r.id, to, false, crate::frame_number()));
                } else if self.second.is_none() {
                    self.second = Some(r.id);
                    button(1, true);
                }
            } else if let Some((id, was, ..)) = &mut self.first {
                if *id == r.id {
                    input(Input::MouseMotion {
                        dx: to.0 - was.0,
                        dy: to.1 - was.1,
                    });
                    *was = to;
                    input(Input::Cursor { x: to.0, y: to.1 });
                }
            }
        }
    }

    fn lifted(&mut self, id: u8) {
        if self.first.is_some_and(|f| f.0 == id) {
            // Lifted within the frame: a click all the same.
            if self.first.take().is_some_and(|f| !f.2) {
                button(0, true);
            }
            button(0, false);
        } else if self.second == Some(id) {
            self.second = None;
            button(1, false);
        }
    }
}

fn button(button: u8, down: bool) {
    input(Input::MouseButton { button, down });
}

/// The buttons and the fingers to the game as they change.
pub fn run() -> ! {
    pad::set_style(pad::Style::PlayStation);
    // SAFETY: plain calls.
    unsafe {
        sceCtrlSetSamplingMode(ANALOG);
        sceTouchSetSamplingState(FRONT, 1);
    }
    let mut last = (0, 0, 0);
    let mut fingers = Fingers::default();
    loop {
        let (mut c, mut t) = (Ctrl::default(), Touch::default());
        // SAFETY: room for one of each.
        let (buttons, touch) = unsafe {
            (
                sceCtrlPeekBufferPositive(0, &mut c, 1) >= 0,
                sceTouchPeek(FRONT, &mut t, 1) >= 0,
            )
        };
        if touch {
            fingers.follow(&t);
        }
        if buttons {
            let now = read(&c);
            if now != last {
                last = now;
                if now != (0, 0, 0) {
                    crate::touch::set_in_use(false);
                }
                input(Input::Pad {
                    buttons: now.0,
                    x: now.1,
                    y: now.2,
                });
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
}
