// SPDX-License-Identifier: MIT
//! The Vita's buttons as the game's PlayStation pad, the left stick with them. It has no L2 and
//! R2 (the camera): the right stick to the left and right is them, and the back touch pad's left
//! and right half.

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

/// `SCE_CTRL_MODE_ANALOG`; the back touch pad's port and its width in its own units.
const ANALOG: i32 = 1;
const BACK: u32 = 1;
const BACK_WIDTH: i16 = 1920;

const BUTTONS: [(u32, u16); 8] = [
    (0x0001, pad::SELECT),
    (0x0008, pad::START),
    (0x0100, pad::L1),
    (0x0200, pad::R1),
    (0x1000, pad::TRIANGLE),
    (0x2000, pad::CIRCLE),
    (0x4000, pad::CROSS),
    (0x8000, pad::SQUARE),
];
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

fn read(c: &Ctrl, t: &Touch) -> (u16, i16, i16) {
    let mut buttons = BUTTONS
        .iter()
        .filter(|(b, _)| c.buttons & b != 0)
        .fold(0, |all, (_, b)| all | b);
    match axis(c.rx) {
        ..=-16384 => buttons |= pad::L2,
        16384.. => buttons |= pad::R2,
        _ => {}
    }
    for r in &t.reports[..(t.count as usize).min(t.reports.len())] {
        buttons |= if r.x < BACK_WIDTH / 2 {
            pad::L2
        } else {
            pad::R2
        };
    }
    let held = |b: u32| i16::from(c.buttons & b != 0);
    let way = (held(RIGHT) - held(LEFT), held(DOWN) - held(UP));
    if way == (0, 0) {
        (buttons, axis(c.lx), axis(c.ly))
    } else {
        (buttons, way.0 * 32767, way.1 * 32767)
    }
}

/// The buttons to the game as they change.
pub fn run() -> ! {
    pad::set_style(pad::Style::PlayStation);
    // SAFETY: plain calls.
    unsafe {
        sceCtrlSetSamplingMode(ANALOG);
        sceTouchSetSamplingState(BACK, 1);
    }
    let mut last = (0, 0, 0);
    loop {
        let (mut c, mut t) = (Ctrl::default(), Touch::default());
        // SAFETY: room for one of each.
        let ok = unsafe {
            sceTouchPeek(BACK, &mut t, 1);
            sceCtrlPeekBufferPositive(0, &mut c, 1) >= 0
        };
        if ok {
            let now = read(&c, &t);
            if now != last {
                last = now;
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
