// SPDX-License-Identifier: MIT
//! The controls: a gamepad as the PlayStation version's pad, and the game's "Configure input
//! devices" page with three tabs (keyboard and mouse, gamepad, touch).
//!
//! The PC version reads its keys, mouse and DirectInput joystick into the PlayStation pad's
//! buttons (RESEARCH.md, "The controls"): L2 0x01, R2 0x02, L1 0x04, R1 0x08, triangle 0x10,
//! circle 0x20, cross 0x40, square 0x80, select 0x100, L3 0x200, R3 0x400, start 0x800, the
//! directions 0x1000 (up), 0x2000 (right), 0x4000 (down) and 0x8000 (left). Its joystick's
//! buttons go through a table the game builds from the page's "Joy" bindings (none by default);
//! ours puts the PlayStation version's controller set-up in front of it. The HLE's joystick
//! reports the gamepads' buttons in the pad's order (`rc_platform::pad`), so a button means what
//! it meant on the PlayStation.

use rc_platform::overlay::OverlayImage;
use rc_runtime::cpu::ESP;
use rc_runtime::dispatch::{call_guest, call_original};
use rc_runtime::mem::Mem;
use rc_runtime::Cpu;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::Mutex;

/// The input page: run and drawn once per frame while it is open.
pub const CONFIG_PAGE: u32 = 0x0040_1140;
/// Sets the joystick's button table (its argument); returns the one before.
pub const SET_PAD_TABLE: u32 = 0x0053_8790;
/// The joystick's button table in use: entries of a button, a byte unused and the pad bits
/// (`u16`), up to a button 0xff.
const PAD_TABLE: u32 = 0x0080_88e0;
/// The pad's buttons pressed in this frame (with the game's repeat), as the page reads them.
const PRESSED: u32 = 0x00ee_93a4;
/// Whether the page waits for a key to bind (1 or 2: the column).
const CAPTURING: u32 = 0x0059_d72c;
/// The page's entries (0x50 bytes each, up to a null key): the label at +4, the bindings' names
/// at +0xa and +0x2c.
const ENTRIES: u32 = 0x0055_e8f8;
const ENTRY_SIZE: u32 = 0x50;
const ENTRY_COUNT: u32 = 18;
/// The page's font and line height.
const PAGE_FONT: u32 = 0x0059_d6d0;
const ROW_STEP: u32 = 0x0059_d6dc;
/// The pad's buttons held (the page clicks its switches while square or cross is).
const HELD: u32 = 0x0059_cb10;
/// The mouse's position in the game's pixels.
const MOUSE_X: u32 = 0x0059_cb14;
const MOUSE_Y: u32 = 0x0059_cb16;
const SCREEN_W: u32 = 0x00f5_b320;
const DRAW_TEXT: u32 = 0x0040_10d7;
/// Where the page puts its background at the next free primitive (`PRIM_NEXT`): a dark tile
/// over the screen (0x18 bytes), then two Gouraud quads (0x34 bytes each) of a yellow and a
/// cyan gradient behind the bindings' columns.
const PANEL_QUADS: [u32; 2] = [0x18, 0x18 + 0x34];
/// A Gouraud quad's command (its fourth byte): its vertices at +0x10, +0x18, +0x20 and +0x28.
const GOURAUD_QUAD: u8 = 0x38;

// The pad's bits, as the game's actions have them.
const L2: u16 = 0x01;
const R2: u16 = 0x02;
const L1: u16 = 0x04;
const R1: u16 = 0x08;
const TRIANGLE: u16 = 0x10;
const CIRCLE: u16 = 0x20;
const CROSS: u16 = 0x40;
const SQUARE: u16 = 0x80;
const SELECT: u16 = 0x100;
const L3: u16 = 0x200;
const R3: u16 = 0x400;
const START: u16 = 0x800;
const RIGHT: u32 = 0x2000;
/// The page's "walk to the pointer" entry (up and down at once: no pad button has it).
const MOUSE_WALK: u16 = 0x5000;
const LEFT: u32 = 0x8000;

/// The PlayStation version's controller set-ups (its options' "Set-up A" to "D"): for each of
/// the gamepad's buttons in `rc_platform::pad`'s order (square, triangle, cross, circle, L2,
/// L1, R2, R1, select, start, L3, R3), the pad bit it gives. Set-up A is the default the
/// manual shows: triangle a spell, circle a tool, cross a jump, square the action, L2 and R2
/// the camera, L1 the quest log, R1 the map. B swaps triangle with circle and cross with
/// square, C swaps L2 with R2 (the camera turns the other way), D does both (the PlayStation
/// executable's table at 0x80097a70, RESEARCH.md).
const SETUPS: [[u16; 12]; 4] = [
    [
        SQUARE, TRIANGLE, CROSS, CIRCLE, L2, L1, R2, R1, SELECT, START, L3, R3,
    ],
    [
        CROSS, CIRCLE, SQUARE, TRIANGLE, L2, L1, R2, R1, SELECT, START, L3, R3,
    ],
    [
        SQUARE, TRIANGLE, CROSS, CIRCLE, R2, L1, L2, R1, SELECT, START, L3, R3,
    ],
    [
        CROSS, CIRCLE, SQUARE, TRIANGLE, R2, L1, L2, R1, SELECT, START, L3, R3,
    ],
];

/// The set-up chosen (0 to 3).
static SETUP: AtomicU8 = AtomicU8::new(0);

/// The game's own joystick table (from the page's "Joy" bindings), behind ours.
static GAME_TABLE: AtomicU32 = AtomicU32::new(0);

/// The touch screen's layout while the game is played, in `TechnoMageRecomp.cfg`: `pad` (the
/// directional pad and the action, the default) or `pointer` (the fingers as the mouse).
pub const TOUCH_SETTING: &str = "touch_layout";

pub fn touch_setting() -> &'static str {
    if rc_platform::touch::pad_layout() {
        "pad"
    } else {
        "pointer"
    }
}

pub fn set_touch_setting(v: &str) {
    rc_platform::touch::set_pad_layout(v != "pointer");
}

/// The setting's name and value in `TechnoMageRecomp.cfg`.
pub const SETTING: &str = "gamepad_setup";

pub fn setting() -> String {
    char::from(b'A' + SETUP.load(Ordering::Relaxed)).to_string()
}

pub fn set_setting(v: &str) {
    if let Some(i) = v.bytes().next().and_then(|b| b.checked_sub(b'A')) {
        if usize::from(i) < SETUPS.len() {
            SETUP.store(i, Ordering::Relaxed);
        }
    }
}

// --- The joystick's table -----------------------------------------------------------------------

/// Our table, made on first use: the set-up's buttons, then the game's.
fn table(m: Mem) -> u32 {
    static AT: Mutex<u32> = Mutex::new(0);
    const CAP: u32 = 64;
    let mut at = AT.lock().expect("pad table");
    if *at == 0 {
        *at = rc_runtime::vm::heap_alloc(m, 4 * CAP, true);
    }
    let mut p = *at;
    let setup = SETUPS[usize::from(SETUP.load(Ordering::Relaxed))];
    for (button, bits) in setup.iter().enumerate() {
        m.st8(p, button as u8);
        m.st8(p + 1, 0);
        m.st16(p + 2, *bits);
        p += 4;
    }
    // The touch screen's on-screen buttons: their actions, whatever the set-up.
    for (k, (_, bits)) in TOUCH_BUTTONS.iter().enumerate() {
        m.st8(p, (rc_hle::dinput::TOUCH_FIRST + k as u32) as u8);
        m.st8(p + 1, 0);
        m.st16(p + 2, *bits);
        p += 4;
    }
    let mut g = GAME_TABLE.load(Ordering::Relaxed);
    while g != 0 && m.ld8(g) != 0xff && p < *at + 4 * (CAP - 1) {
        m.st32(p, m.ld32(g));
        p += 4;
        g += 4;
    }
    m.st8(p, 0xff);
    *at
}

/// The game sets the joystick's table (after reading the page's bindings): ours in its place.
pub fn set_pad_table(c: &mut Cpu) {
    let m = c.mem();
    let sp = c.r[ESP];
    GAME_TABLE.store(m.ld32(sp + 4), Ordering::Relaxed);
    m.st32(sp + 4, table(m));
    call_original(c, SET_PAD_TABLE);
}

/// The set-up changed: the joystick's table again.
fn apply(m: Mem) {
    if GAME_TABLE.load(Ordering::Relaxed) != 0 {
        m.st32(PAD_TABLE, table(m));
    }
}

// --- The dialogues' key pictures ---------------------------------------------------------------

/// The game's pictures of the actions' keys (its texts' `§`, `=`, `~` and the like): ten sprites
/// made from the input page's bindings (`0x40105f`), each 12 bytes with its texture's u, v,
/// width and height at +7 … +10.
const KEY_SPRITES: u32 = 0x014d_fa60;
/// Their actions (pad bits): action, spell, tool, jump, camera left and right, quest log, map,
/// none (a fixed picture), rucksack.
const SPRITE_ACTIONS: [u16; 10] = [SQUARE, TRIANGLE, CIRCLE, CROSS, L2, R2, L1, R1, 0, SELECT];

/// The key pictures of this frame: where (screen surface pixels), how large, whose action.
static KEY_PICTURES: Mutex<Vec<KeyPicture>> = Mutex::new(Vec::new());

/// A key picture's place (x, y, width, height) and its action.
type KeyPicture = (i32, i32, u32, u32, u16);

/// The key pictures' sprites as the game made them: their texture rectangle (u, v, width,
/// height, a byte each) and their action.
pub fn key_sprites(m: Mem) -> Vec<(u32, u16)> {
    SPRITE_ACTIONS
        .iter()
        .enumerate()
        .filter(|(_, a)| **a != 0)
        .filter_map(|(i, &a)| {
            let sp = m.ld32(KEY_SPRITES + 4 * i as u32);
            (sp != 0).then(|| (m.ld32(sp + 7), a))
        })
        .collect()
}

/// The action whose key picture the primitive `node` is, if it is one (a sprite showing the
/// rectangle of one of `sprites`, `key_sprites`).
pub fn key_sprite_action(m: Mem, node: u32, sprites: &[(u32, u16)]) -> Option<u16> {
    if m.ld8(node + 0xf) & 0xfc != 0x64 {
        return None;
    }
    // A sprite: u, v at +0x14, width and height at +0x18 (as u16), x and y at +0x10.
    let key = u32::from(m.ld8(node + 0x14))
        | u32::from(m.ld8(node + 0x15)) << 8
        | u32::from(m.ld8(node + 0x18)) << 16
        | u32::from(m.ld8(node + 0x1a)) << 24;
    sprites.iter().find(|(k, _)| *k == key).map(|&(_, a)| a)
}

/// Before the frame's ordering table is drawn (its last node): its interface's sprites that
/// are an action's key picture, noted (moved on the wider screen as they will be,
/// `patches::ui_shift`).
pub fn note_key_pictures(m: Mem, last: u32, ox: i32) {
    if !rc_hle::dinput::pad_in_use() {
        return;
    }
    let sprites = key_sprites(m);
    let first = last - 0x3ff * 16;
    let mut node = m.ld32(last);
    let mut bucket = 0x3ff;
    let mut guard = 0;
    let mut found = KEY_PICTURES.lock().expect("key pictures");
    while node != 0 && guard < 1 << 20 {
        if (first..=last).contains(&node) {
            bucket = (node - first) / 16;
        } else if bucket < crate::patches::WORLD_BUCKET {
            if let Some(action) = key_sprite_action(m, node, &sprites) {
                if found.len() < 64 {
                    let (x, y) = (
                        i32::from(m.ld16(node + 0x10) as i16),
                        i32::from(m.ld16(node + 0x12) as i16),
                    );
                    let (pw, ph) = (
                        u32::from(m.ld16(node + 0x18)),
                        u32::from(m.ld16(node + 0x1a)),
                    );
                    let shift = if ox == 0 {
                        0
                    } else {
                        crate::patches::ui_shift(m, bucket, x + pw as i32 / 2, y, 640, ox, true)
                    };
                    found.push((x + shift, y, pw, ph, action));
                }
            }
        }
        node = m.ld32(node);
        guard += 1;
    }
}

/// Over the frame, while the gamepad is in use: in each key picture's place the gamepad's
/// button that does its action now (the set-up's), drawn as its maker does.
pub fn overlay(_m: Mem, out: &mut Vec<OverlayImage>, w: u32, h: u32, scale: f32) {
    // Without widescreen, margins beside the 4:3 picture for the touch screen's buttons
    // (`rc_platform::render::margin_for`): black under them, as the screen's edge was (what the
    // game draws a little past its 640 pixels showed there).
    // Half a game's pixel into the picture: Direct3D's pixel centres are on whole coordinates,
    // so what the game draws from its edge on (a cut scene's black bars) begins half a pixel in,
    // and the world it draws a little past its edge showed in that column (a line of colour
    // between the margins and the bars).
    let ox = rc_hle::ddraw::margin() as f32 * scale;
    if ox > 0.0 && !rc_platform::render::widescreen() {
        let wide = (ox + 0.5 * scale).ceil();
        for x in [0.0, w as f32 - wide] {
            out.push(picture(
                ("margin", x as i32, wide as i32, h),
                (x, 0.0, wide, h as f32),
                None,
                |f, fw, fh, (px, py, pw, ph)| {
                    let (x0, y0) = (px.floor().max(0.0) as u32, py.floor().max(0.0) as u32);
                    let x1 = ((px + pw).ceil() as u32).min(fw);
                    let y1 = ((py + ph).ceil() as u32).min(fh);
                    for yy in y0..y1 {
                        for xx in x0..x1 {
                            let at = ((yy * fw + xx) * 4) as usize;
                            f[at..at + 3].fill(0);
                        }
                    }
                },
            ));
        }
    }
    let shown = std::mem::take(&mut *TOUCH_SHOWN.lock().expect("touch buttons"));
    let held = rc_platform::touch::held();
    for (k, [x, y, bw, bh]) in shown.into_iter().enumerate() {
        if bw == 0.0 {
            continue;
        }
        let place = (x * scale, y * scale, bw * scale, bh * scale);
        let pressed = held & (1 << k) != 0;
        let glyph = TOUCH_BUTTONS[k].0;
        out.push(picture(
            ("touch", k, pressed),
            place,
            None,
            |f, fw, fh, p| crate::icons::draw_touch(f, fw, fh, p, glyph, pressed),
        ));
    }
    if TOUCH_DPAD.load(Ordering::Relaxed) {
        // The directional pad: where a finger holds it, else faint where it would come.
        let r = rc_platform::touch::DPAD_RADIUS;
        let (centre, dir, knob, faint) = match rc_platform::touch::dpad() {
            Some(d) => {
                let (dx, dy) = (d.at.0 - d.origin.0, d.at.1 - d.origin.1);
                let far = (dx * dx + dy * dy).sqrt().max(r);
                (d.origin, d.dir, (dx / far, dy / far), false)
            }
            None => (*DPAD_AT.lock().expect("touch pad"), 0, (0.0, 0.0), true),
        };
        // On whole pixels: a picture is kept by its look and its place's fraction of a pixel.
        let place = (
            ((centre.0 - r) * scale).round(),
            ((centre.1 - r) * scale).round(),
            (2.0 * r * scale).round(),
            (2.0 * r * scale).round(),
        );
        // The ring by its direction (made once each), the knob a small picture moved about.
        let ring = picture(
            ("dpad", dir, faint, (r * scale) as i32),
            place,
            None,
            |f, fw, fh, p| crate::icons::draw_dpad(f, fw, fh, p, dir, faint),
        );
        let kr = 0.3 * r;
        let (kx, ky) = (centre.0 + knob.0 * r, centre.1 + knob.1 * r);
        let knob = picture(
            ("dpad knob", faint, (kr * scale) as i32),
            (
                ((kx - kr) * scale).round(),
                ((ky - kr) * scale).round(),
                (2.0 * kr * scale).round(),
                (2.0 * kr * scale).round(),
            ),
            None,
            |f, fw, fh, p| crate::icons::draw_dpad_knob(f, fw, fh, p, faint),
        )
        .over(&ring);
        out.extend([ring, knob]);
    }
    let found = std::mem::take(&mut *KEY_PICTURES.lock().expect("key pictures"));
    if !rc_hle::dinput::pad_in_use() {
        return;
    }
    let setup = SETUPS[usize::from(SETUP.load(Ordering::Relaxed))];
    let style = rc_platform::pad::style();
    for (x, y, pw, ph, action) in found {
        let Some(button) = setup.iter().position(|&b| b == action) else {
            continue;
        };
        let place = (
            x as f32 * scale,
            y as f32 * scale,
            pw as f32 * scale,
            ph as f32 * scale,
        );
        // The button covers its place, filled first with the colours left and right of it.
        let (x0, x1) = (
            place.0.floor().max(0.0) as u32,
            ((place.0 + place.2).ceil() as u32).min(w),
        );
        let (y0, y1) = (
            place.1.floor().max(0.0) as u32,
            ((place.1 + place.3).ceil() as u32).min(h),
        );
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let gradient = [x0, x1, y0, y1, x0.saturating_sub(1), x1.min(w - 1)];
        out.push(picture(
            ("pad", button, style as usize),
            place,
            Some(gradient),
            |f, fw, fh, p| crate::icons::draw(f, fw, fh, p, button, style),
        ));
    }
}

/// A picture of `draw` at `place` (frame pixels): drawn into a picture of its own (a pixel more
/// on the left, for a gradient's column), once for its key, its size and where in a pixel it
/// begins.
fn picture(
    key: impl std::hash::Hash,
    (x, y, w, h): (f32, f32, f32, f32),
    gradient: Option<[u32; 6]>,
    draw: impl Fn(&mut [u8], u32, u32, (f32, f32, f32, f32)),
) -> OverlayImage {
    use std::hash::{Hash, Hasher};
    let (x0, y0) = (x.floor() as i32 - 1, y.floor() as i32);
    let (iw, ih) = (
        ((x + w).ceil() as i32 - x0 + 1).max(1) as u32,
        ((y + h).ceil() as i32 - y0).max(1) as u32,
    );
    let local = (x - x0 as f32, y - y0 as f32, w, h);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    (
        iw,
        ih,
        local.0.to_bits(),
        local.1.to_bits(),
        w.to_bits(),
        h.to_bits(),
    )
        .hash(&mut hasher);
    OverlayImage::make(
        hasher.finish(),
        (x0, y0),
        (iw, ih),
        gradient,
        |f, fw, fh| {
            draw(f, fw, fh, local);
        },
    )
}

// --- The touch screen's on-screen buttons -----------------------------------------------------

/// The on-screen buttons (our pictures, all alike) and their actions (pad bits): the camera (left,
/// right), the tool, the spell, the jump, the quest log, the map, the rucksack and the pause
/// menu; placed by `touch_bar` (`TOP_BUTTONS`, `ACTION_BUTTONS`). Walking is the directional pad on the
/// left half, the action the right half's free part (`rc_platform::touch::finger`).
const TOUCH_BUTTONS: [(crate::icons::Glyph, u16); 11] = {
    use crate::icons::Glyph;
    [
        (Glyph::CameraLeft, L2),
        (Glyph::CameraRight, R2),
        (Glyph::Tool, CIRCLE),
        (Glyph::Spell, TRIANGLE),
        (Glyph::Jump, CROSS),
        (Glyph::QuestLog, L1),
        (Glyph::Map, R1),
        (Glyph::Rucksack, SELECT),
        // The pause menu, as Escape and a gamepad's Start open it: a phone without a Back
        // button (iOS) has no other way there.
        (Glyph::Menu, START),
        // In a menu or dialogue of the game's: closing it (as Start does).
        (Glyph::Close, START),
        // In a dialogue: going on (the action, as Ctrl).
        (Glyph::Ok, SQUARE),
    ]
};

/// The pause state's bit of a dialogue, and the one while a hint waits for the player.
const DIALOG_STATE: u32 = 0x10;
const HINT_WAITS: u32 = 0x8;

/// `TOUCH_BUTTONS`' close and OK buttons.
const CLOSE_BUTTON: usize = 9;
const OK_BUTTON: usize = 10;

/// The buttons as drawn this frame (the game's screen, margins included), for the overlay.
static TOUCH_SHOWN: Mutex<Vec<[f32; 4]>> = Mutex::new(Vec::new());

/// Whether the directional pad is shown (with the buttons, `touch_bar`).
static TOUCH_DPAD: AtomicBool = AtomicBool::new(false);

/// Where the directional pad shows while no finger holds it (the game's screen): low on the
/// left, right of the life and mana tubes; without widescreen in the left margin (`touch_bar`).
const DPAD_IDLE: (f32, f32) = (170.0, 404.0);
static DPAD_AT: Mutex<(f32, f32)> = Mutex::new(DPAD_IDLE);

/// The buttons at the top right, left to right (`TOUCH_BUTTONS`' indices): the camera (left,
/// right), the quest log, the map, the rucksack, the menu; and the actions down the right edge,
/// top to bottom: the tool, the spell, the jump.
const TOP_BUTTONS: [usize; 6] = [0, 1, 5, 6, 7, 8];
const ACTION_BUTTONS: [usize; 3] = [2, 3, 4];

/// The game's state while it is played (no menu, map, rucksack or dialogue open).
const PLAYING_STATE: u32 = 0x800;
const PAUSE_STATE: u32 = 0x0056_3c84;
const MENU_FLAGS: u32 = 0x0059_de34;

/// What the game shows now, for the fingers.
fn touch_mode(m: Mem) -> rc_platform::touch::Mode {
    use rc_platform::touch::Mode;
    let (state, flags) = (m.ld32(PAUSE_STATE), m.ld32(MENU_FLAGS));
    // The pause state's bit 0x10 is a dialogue (0x810 a character's, 0x18 a hint's, 0x870 a hint
    // in the character menu), 0x40 the character menu.
    // Played: 0x800, or 0x8 while a hint waits for what it asks (the first door's: walk there,
    // press the action).
    if state != 0 && state & !(PLAYING_STATE | HINT_WAITS) == 0 && flags == 0 {
        Mode::Play
    } else if state & DIALOG_STATE != 0 {
        Mode::Dialog
    } else {
        Mode::Menu
    }
}

/// Whether the touch screen's × or a gamepad's Start is held.
pub(crate) fn close_held() -> bool {
    let touch = rc_platform::touch::in_use() && rc_platform::touch::held() & 1 << CLOSE_BUTTON != 0;
    touch || rc_hle::dinput::pad_buttons() & rc_platform::pad::START != 0
}

/// Whether the hero is played with the on-screen pad and buttons now (not with the fingers as
/// the mouse, the other layout).
pub(crate) fn touch_plays(m: Mem) -> bool {
    rc_platform::touch::pad_layout() && touch_mode(m) == rc_platform::touch::Mode::Play
}

/// Once per frame, before its ordering table is drawn: while touch is used and the game is
/// played, the on-screen buttons (their places to the platform, their pictures to the overlay);
/// none otherwise.
pub fn touch_bar(c: &mut Cpu) {
    use rc_platform::touch::Mode;
    let m = c.mem();
    let state = m.ld32(PAUSE_STATE);
    let mode = touch_mode(m);
    #[cfg(target_os = "vita")]
    rc_platform::touch::set_mode(mode);
    if !rc_platform::touch::in_use() || crate::patches::video_playing() {
        rc_platform::touch::set_buttons(Vec::new());
        TOUCH_SHOWN.lock().expect("touch buttons").clear();
        TOUCH_DPAD.store(false, Ordering::Relaxed);
        return;
    }
    rc_platform::touch::set_mode(mode);
    let pad = rc_platform::touch::pad_layout();
    TOUCH_DPAD.store(pad, Ordering::Relaxed);
    // About an eighth of the screen's height: a finger's width on a phone (the 34 pixels before
    // were 4 to 5 mm there); the actions' larger, further apart.
    const SIZE: i32 = 52;
    const GAP: i32 = 8;
    const BIG: i32 = 76;
    const BIG_GAP: i32 = 16;
    const EDGE: i32 = 10;
    let w = m.ld32(SCREEN_W) as i32;
    // At the right edge of the screen, margins included (the interface's primitives are moved
    // by one margin into the middle; ours by one more). Without widescreen the margins are
    // beside the 4:3 picture, black, and the buttons go there (as many in a row as fit).
    let ox = rc_hle::ddraw::margin() as i32;
    let right = w + 2 * ox - EDGE;
    let room = if rc_platform::render::widescreen() || ox == 0 {
        right
    } else {
        ox - EDGE
    };
    // As many rows as end above the actions (three), so they never cover one: at least that
    // many in a row; in a narrow margin they reach into the picture instead.
    let n = ACTION_BUTTONS.len() as i32;
    let actions_top = 480 - EDGE - n * BIG - (n - 1) * BIG_GAP;
    let rows = ((actions_top - EDGE + GAP) / (SIZE + GAP)).max(1);
    let top = TOP_BUTTONS.len() as i32;
    let per_row = ((room + GAP) / (SIZE + GAP)).clamp((top + rows - 1) / rows, top);
    let mut places = vec![[0f32; 4]; TOUCH_BUTTONS.len()];
    // The six at the top right, the menu in the corner.
    for (i, &k) in TOP_BUTTONS.iter().enumerate() {
        let j = (TOP_BUTTONS.len() - 1 - i) as i32;
        let (row, col) = (j / per_row, j % per_row);
        places[k] = [
            (right - (col + 1) * SIZE - col * GAP) as f32,
            (EDGE + row * (SIZE + GAP)) as f32,
            SIZE as f32,
            SIZE as f32,
        ];
    }
    // The actions down the right edge, the jump at the bottom.
    for (a, &k) in ACTION_BUTTONS.iter().enumerate() {
        let below = (ACTION_BUTTONS.len() - a) as i32;
        places[k] = [
            (right - BIG) as f32,
            (480 - EDGE - below * BIG - (below - 1) * BIG_GAP) as f32,
            BIG as f32,
            BIG as f32,
        ];
    }
    // Close in the top right corner (where the menu's is), OK in the bottom right (where the jump
    // is), as large as those.
    places[CLOSE_BUTTON] = [(right - SIZE) as f32, EDGE as f32, SIZE as f32, SIZE as f32];
    places[OK_BUTTON] = [
        (right - BIG) as f32,
        (480 - EDGE - BIG) as f32,
        BIG as f32,
        BIG as f32,
    ];
    // Per mode only some of them: playing all but close and OK, in a dialogue OK (bottom right),
    // in a menu close (top right); the others nowhere (no place, never hit).
    for (k, place) in places.iter_mut().enumerate() {
        let shown = match mode {
            Mode::Play => k < CLOSE_BUTTON,
            Mode::Dialog => k == OK_BUTTON || (k == CLOSE_BUTTON && state & 0x40 != 0),
            Mode::Menu => k == CLOSE_BUTTON || k == OK_BUTTON,
        };
        if !shown {
            *place = [0.0; 4];
        }
    }
    *DPAD_AT.lock().expect("touch pad") = if rc_platform::render::widescreen() || ox == 0 {
        DPAD_IDLE
    } else {
        // In the left margin if it is wide enough, else as on a wide screen.
        let r = rc_platform::touch::DPAD_RADIUS;
        if ox as f32 >= 2.0 * r + 8.0 {
            (ox as f32 / 2.0, 480.0 - EDGE as f32 - r)
        } else {
            DPAD_IDLE
        }
    };
    rc_platform::touch::set_buttons(places.clone());
    *TOUCH_SHOWN.lock().expect("touch buttons") = places;
}

/// The next free primitive.
const PRIM_NEXT: u32 = 0x0059_de10;

// --- The page's tabs ----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Keys,
    Gamepad,
    Touch,
}

const TABS: [Tab; 3] = [Tab::Keys, Tab::Gamepad, Tab::Touch];

static TAB: AtomicU8 = AtomicU8::new(0);

fn tab() -> Tab {
    TABS[usize::from(TAB.load(Ordering::Relaxed)) % TABS.len()]
}

/// Our texts in the game's languages (German, English, French, Italian, Spanish, Dutch) and Czech
/// (without accents, as `patches::TEXTS`).
type Text = [&'static str; 7];

// The game's font has no slash: "+" joins.
const T_KEYS: Text = [
    "Tastatur + Maus",
    "Keyboard + mouse",
    "Clavier + souris",
    "Tastiera + mouse",
    "Teclado + ratón",
    "Toetsenbord + muis",
    "Klavesnice + mys",
];
const T_GAMEPAD: Text = [
    "Gamepad", "Gamepad", "Manette", "Gamepad", "Mando", "Gamepad", "Gamepad",
];
const T_TOUCH: Text = [
    "Touch", "Touch", "Tactile", "Touch", "Táctil", "Aanraken", "Dotyk",
];
const T_SETUP: Text = [
    "Belegung",
    "Set-up",
    "Configuration",
    "Configurazione",
    "Configuración",
    "Indeling",
    "Rozlozeni",
];
const T_DPAD: Text = [
    "Steuerkreuz",
    "D-pad",
    "Croix",
    "Croce direzionale",
    "Cruceta",
    "Kruistoets",
    "Smerovy kriz",
];
const T_STICK: Text = [
    "Linker Stick",
    "Left stick",
    "Stick gauche",
    "Levetta sinistra",
    "Stick izquierdo",
    "Linker stick",
    "Leva packa",
];
const T_MENU: Text = [
    "Spielmenü",
    "Game menu",
    "Menu du jeu",
    "Menu di gioco",
    "Menú del juego",
    "Spelmenu",
    "Herni menu",
];
const T_LAYOUT: Text = [
    "Layout",
    "Layout",
    "Disposition",
    "Layout",
    "Diseño",
    "Indeling",
    "Rozvrzeni",
];
const T_PAD: Text = [
    "Steuerkreuz",
    "Directional pad",
    "Croix",
    "Croce",
    "Cruceta",
    "Richtingspad",
    "Smerovy kriz",
];
const T_POINTER: Text = [
    "Zeiger",
    "Pointer",
    "Pointeur",
    "Puntatore",
    "Puntero",
    "Aanwijzer",
    "Ukazatel",
];
const T_ONE_FINGER: Text = [
    "Ein Finger",
    "One finger",
    "Un doigt",
    "Un dito",
    "Un dedo",
    "Eén vinger",
    "Jeden prst",
];
const T_ONE_FINGER_DOES: Text = [
    "Zeiger, linker Mausknopf",
    "Pointer, left button",
    "Pointeur, bouton gauche",
    "Puntatore, tasto sinistro",
    "Puntero, botón izquierdo",
    "Aanwijzer, linkerknop",
    "Ukazatel, leve tlacitko",
];
const T_TWO_FINGER: Text = [
    "Zweiter Finger",
    "Second finger",
    "Deuxième doigt",
    "Secondo dito",
    "Segundo dedo",
    "Tweede vinger",
    "Druhy prst",
];
const T_TWO_FINGER_DOES: Text = [
    "Rechter Mausknopf",
    "Right button",
    "Bouton droit",
    "Tasto destro",
    "Botón derecho",
    "Rechterknop",
    "Prave tlacitko",
];
const T_FINGER: Text = [
    "Linke Hälfte",
    "Left half",
    "Moitié gauche",
    "Metà sinistra",
    "Mitad izquierda",
    "Linkerhelft",
    "Leva polovina",
];
const T_FINGER_DOES: Text = [
    "Steuerkreuz (in Menüs: Zeiger)",
    "Directional pad (menus: pointer)",
    "Croix directionnelle (menus : pointeur)",
    "Croce direzionale (menu: puntatore)",
    "Cruceta (menús: puntero)",
    "Richtingspad (menu's: aanwijzer)",
    "Smerovy kriz (v menu: ukazatel)",
];
const T_SECOND: Text = [
    "Rechte Hälfte",
    "Right half",
    "Moitié droite",
    "Metà destra",
    "Mitad derecha",
    "Rechterhelft",
    "Prava polovina",
];
const T_SECOND_DOES: Text = [
    "Aktion, Angriff",
    "Action, attack",
    "Action, attaque",
    "Azione, attacco",
    "Acción, ataque",
    "Actie, aanval",
    "Akce, utok",
];
const T_BACK: Text = [
    "Zurück-Taste",
    "Back button",
    "Bouton Retour",
    "Tasto Indietro",
    "Botón Atrás",
    "Terugknop",
    "Tlacitko zpet",
];
const T_BOTTOM: Text = [
    "Knöpfe rechts",
    "Buttons right",
    "Boutons à droite",
    "Tasti a destra",
    "Botones derecha",
    "Knoppen rechts",
    "Tlacitka vpravo",
];
const T_BOTTOM_DOES: Text = [
    "Tool, Zauber, Sprung",
    "Tool, spell, jump",
    "Outil, sort, saut",
    "Attrezzo, magia, salto",
    "Herramienta, hechizo, salto",
    "Gereedschap, spreuk, sprong",
    "Nastroj, kouzlo, skok",
];
const T_TOP: Text = [
    "Knöpfe oben rechts",
    "Buttons top right",
    "Boutons en haut",
    "Tasti in alto",
    "Botones arriba",
    "Knoppen boven",
    "Tl. vpravo nahore",
];
const T_TOP_DOES: Text = [
    "Kamera, Questlog, Karte, Rucksack",
    "Camera, quest log, map, rucksack",
    "Caméra, journal, carte, sac",
    "Visuale, diario, mappa, zaino",
    "Cámara, diario, mapa, mochila",
    "Camera, logboek, kaart, rugzak",
    "Kamera, denik ukolu, mapa, batoh",
];
const T_SQUARE: Text = [
    "Quadrat", "Square", "Carré", "Quadrato", "Cuadrado", "Vierkant", "Ctverec",
];
const T_TRIANGLE: Text = [
    "Dreieck",
    "Triangle",
    "Triangle",
    "Triangolo",
    "Triángulo",
    "Driehoek",
    "Trojuhelnik",
];
const T_CROSS: Text = [
    "Kreuz", "Cross", "Croix", "Croce", "Equis", "Kruis", "Krizek",
];
const T_CIRCLE: Text = [
    "Kreis", "Circle", "Rond", "Cerchio", "Círculo", "Cirkel", "Kolecko",
];

/// The buttons as the PlayStation names them, in `rc_platform::pad`'s order.
const PS_NAMES: [Text; 12] = [
    T_SQUARE,
    T_TRIANGLE,
    T_CROSS,
    T_CIRCLE,
    // (The Vita's: `rc_platform::vita::pad`.)
    [if cfg!(target_os = "vita") { "L" } else { "L2" }; 7],
    [if cfg!(target_os = "vita") { "R+" } else { "L1" }; 7],
    [if cfg!(target_os = "vita") { "R" } else { "R2" }; 7],
    [if cfg!(target_os = "vita") { "R-" } else { "R1" }; 7],
    ["Select"; 7],
    ["Start"; 7],
    ["L3"; 7],
    ["R3"; 7],
];
/// As Xbox and Nintendo controllers name them (by place: the button below is Xbox's A and
/// Nintendo's B).
const XBOX_NAMES: [&str; 12] = [
    "X", "Y", "A", "B", "LT", "LB", "RT", "RB", "View", "Menu", "LS", "RS",
];
const NINTENDO_NAMES: [&str; 12] = [
    "Y", "X", "B", "A", "ZL", "L", "ZR", "R", "-", "+", "LS", "RS",
];

/// Button `i`'s names: as the gamepad in use has it, then as another maker (the PlayStation's,
/// or Xbox's for a PlayStation pad).
fn button_names(i: usize, l: usize) -> (String, String) {
    use rc_platform::pad::Style;
    let ps = PS_NAMES[i][l].to_string();
    match rc_platform::pad::style() {
        Style::PlayStation => (ps, XBOX_NAMES[i].to_string()),
        Style::Xbox => (XBOX_NAMES[i].to_string(), ps),
        Style::Nintendo => (NINTENDO_NAMES[i].to_string(), ps),
    }
}

fn lang(m: Mem) -> usize {
    crate::patches::language(m).min(6)
}

/// Guest strings of ours for one frame's texts.
struct Strings {
    base: u32,
    next: u32,
}

const STRING_SIZE: u32 = 64;
const STRINGS: u32 = 48;

impl Strings {
    fn new(m: Mem) -> Strings {
        static AT: Mutex<u32> = Mutex::new(0);
        let mut at = AT.lock().expect("strings");
        if *at == 0 {
            *at = rc_runtime::vm::heap_alloc(m, STRING_SIZE * STRINGS, true);
        }
        Strings { base: *at, next: 0 }
    }

    /// `s` as a guest string (Windows-1252, as the game's texts are).
    fn put(&mut self, m: Mem, s: &str) -> u32 {
        let at = self.base + STRING_SIZE * (self.next % STRINGS);
        self.next += 1;
        let bytes: Vec<u8> = s
            .chars()
            .map(|ch| u8::try_from(u32::from(ch)).unwrap_or(b'?'))
            .take(STRING_SIZE as usize - 1)
            .collect();
        m.write(at, &bytes);
        m.st8(at + bytes.len() as u32, 0);
        at
    }
}

/// Colours as the page has them: labels white, the first column yellow, the second cyan.
const WHITE: [u32; 3] = [0x80, 0x80, 0x80];
const YELLOW: [u32; 3] = [0x80, 0x80, 0x40];
const CYAN: [u32; 3] = [0x40, 0x80, 0x80];
const GREY: [u32; 3] = [0x48, 0x48, 0x48];

fn draw(c: &mut Cpu, text: u32, x: i32, y: i32, [r, g, b]: [u32; 3]) {
    let font = c.mem().ld32(PAGE_FONT);
    call_guest(
        c,
        DRAW_TEXT,
        &[font, text, x as u32, y as u32, 0x14, r, g, b, 2, 0],
    );
}

/// The page's columns (thousandths of the width: label, first and second binding) and its
/// first line, as the page places them.
fn columns(m: Mem) -> [i32; 3] {
    let w = m.ld32(SCREEN_W) as i32;
    [w * 50 / 1000, w * 300 / 1000, w * 630 / 1000]
}

fn line_y(m: Mem, row: u32) -> i32 {
    let w = m.ld32(SCREEN_W) as i32;
    w * 30 / 1000 + m.ld32(ROW_STEP) as i32 * row as i32
}

/// Where the tabs are: their x and the line (beside the page's two switches, at the bottom).
fn tab_places(m: Mem) -> ([i32; 3], i32) {
    let w = m.ld32(SCREEN_W) as i32;
    (
        [w * 420 / 1000, w * 680 / 1000, w * 840 / 1000],
        line_y(m, 20),
    )
}

/// Where the set-up's line is: its label, the minus, the letter, the plus, the line.
fn setup_places(m: Mem) -> (i32, i32, i32, i32, i32) {
    let w = m.ld32(SCREEN_W) as i32;
    let (xs, y) = tab_places(m);
    let y = y + m.ld32(ROW_STEP) as i32 + 4;
    (xs[0], w * 700 / 1000, w * 740 / 1000, w * 775 / 1000, y)
}

/// Where the touch layout's line is (as the set-up's, wider for its word): its label, the minus,
/// the value, the plus, the line.
fn layout_places(m: Mem) -> (i32, i32, i32, i32, i32) {
    let w = m.ld32(SCREEN_W) as i32;
    let (label_x, ..) = setup_places(m);
    let (.., y) = setup_places(m);
    (label_x, w * 640 / 1000, w * 680 / 1000, w * 900 / 1000, y)
}

/// The width a tab's label is taken to have, for a click.
fn tab_width(m: Mem, i: usize) -> i32 {
    let (xs, _) = tab_places(m);
    let end = xs
        .get(i + 1)
        .copied()
        .unwrap_or(m.ld32(SCREEN_W) as i32 * 960 / 1000);
    end - xs[i]
}

/// The tabs' labels, the chosen one bright.
fn draw_tabs(c: &mut Cpu, s: &mut Strings) {
    let m = c.mem();
    let l = lang(m);
    let (xs, y) = tab_places(m);
    for (i, t) in [T_KEYS, T_GAMEPAD, T_TOUCH].iter().enumerate() {
        let colour = if TABS[i] == tab() { YELLOW } else { GREY };
        let text = s.put(m, t[l]);
        draw(c, text, xs[i], y, colour);
    }
}

/// The page's entries' texts empty while it runs (the other tabs draw their own), put back
/// after: the labels' pointers and the bindings' names.
fn hide_entries(m: Mem, empty: u32) -> Vec<(u32, u32)> {
    let mut saved = Vec::new();
    for i in 0..ENTRY_COUNT {
        let e = ENTRIES + ENTRY_SIZE * i;
        if m.ld32(e) == 0 {
            break;
        }
        saved.push((e + 4, m.ld32(e + 4)));
        m.st32(e + 4, empty);
        for name in [e + 0xa, e + 0x2c] {
            saved.push((name, m.ld32(name)));
            m.st8(name, 0);
        }
    }
    saved
}

/// The gamepad's lines in the page's rows: each action's button in the set-up (the
/// PlayStation's name, then the Xbox controller's), the directions, the game menu; the set-up
/// below.
fn draw_gamepad(c: &mut Cpu, s: &mut Strings, labels: &[u32]) {
    let m = c.mem();
    let l = lang(m);
    let [lx, x1, x2] = columns(m);
    let setup = SETUPS[usize::from(SETUP.load(Ordering::Relaxed))];
    for row in 0..ENTRY_COUNT {
        let e = ENTRIES + ENTRY_SIZE * row;
        if m.ld32(e) == 0 {
            break;
        }
        let bits = m.ld16(e + 8);
        let y = line_y(m, row);
        let label = labels.get(row as usize).copied().unwrap_or(0);
        // The directions: the directional buttons and the left stick.
        let (first, second) = if matches!(bits, 0x1000 | 0x2000 | 0x4000 | 0x8000) {
            (T_DPAD[l].to_string(), T_STICK[l].to_string())
        } else if bits == MOUSE_WALK {
            // Walking to the pointer (the mouse's): the game menu's button in its place.
            let i = setup.iter().position(|&b| b == START).unwrap_or(9);
            let menu = s.put(m, T_MENU[l]);
            draw(c, menu, lx, y, WHITE);
            let (a, b) = button_names(i, l);
            let (a, b) = (s.put(m, &a), s.put(m, &b));
            draw(c, a, x1, y, YELLOW);
            draw(c, b, x2, y, CYAN);
            continue;
        } else if bits != 0 {
            match setup.iter().position(|&b| b == bits) {
                Some(i) => button_names(i, l),
                None => continue,
            }
        } else {
            continue;
        };
        if label != 0 {
            draw(c, label, lx, y, WHITE);
        }
        let (a, b) = (s.put(m, &first), s.put(m, &second));
        draw(c, a, x1, y, YELLOW);
        draw(c, b, x2, y, CYAN);
    }
    // The set-up below the tabs: "Set-up:  - B +" (the font has no arrows); left and right, or
    // a click on the minus or the plus, change it.
    let (label_x, minus_x, letter_x, plus_x, y) = setup_places(m);
    let label = s.put(m, &format!("{}:", T_SETUP[l]));
    draw(c, label, label_x, y, WHITE);
    let letter = char::from(b'A' + SETUP.load(Ordering::Relaxed)).to_string();
    for (t, x, colour) in [
        ("-", minus_x, CYAN),
        (letter.as_str(), letter_x, YELLOW),
        ("+", plus_x, CYAN),
    ] {
        let t = s.put(m, t);
        draw(c, t, x, y, colour);
    }
}

/// The touch screen's controls by the layout (`touch_setting`): the left half, the right half
/// (or one finger, a second one), the back button, the on-screen buttons on the right; under them
/// the layout's line to choose it.
fn draw_touch(c: &mut Cpu, s: &mut Strings) {
    let m = c.mem();
    let l = lang(m);
    let [lx, x1, _] = columns(m);
    let pad = rc_platform::touch::pad_layout();
    let rows = if pad {
        [
            (T_FINGER, T_FINGER_DOES),
            (T_SECOND, T_SECOND_DOES),
            (T_BACK, T_MENU),
            (T_BOTTOM, T_BOTTOM_DOES),
            (T_TOP, T_TOP_DOES),
        ]
    } else {
        [
            (T_ONE_FINGER, T_ONE_FINGER_DOES),
            (T_TWO_FINGER, T_TWO_FINGER_DOES),
            (T_BACK, T_MENU),
            (T_BOTTOM, T_BOTTOM_DOES),
            (T_TOP, T_TOP_DOES),
        ]
    };
    let (label_x, minus_x, value_x, plus_x, y) = layout_places(m);
    let label = s.put(m, &format!("{}:", T_LAYOUT[l]));
    draw(c, label, label_x, y, WHITE);
    let value = if pad { T_PAD[l] } else { T_POINTER[l] };
    for (t, x, colour) in [
        ("-", minus_x, CYAN),
        (value, value_x, YELLOW),
        ("+", plus_x, CYAN),
    ] {
        let t = s.put(m, t);
        draw(c, t, x, y, colour);
    }
    for (row, (what, does)) in rows.iter().enumerate() {
        // The buttons a line further down.
        let row = if row >= 3 { row + 1 } else { row };
        let y = line_y(m, row as u32);
        let (a, b) = (s.put(m, what[l]), s.put(m, does[l]));
        draw(c, a, lx, y, WHITE);
        draw(c, b, x1, y, YELLOW);
    }
}

/// A click of the mouse's left button, where it was: told the frame after the button went
/// down, since the button (DirectInput) arrives a frame before the game's mouse position
/// (`WM_MOUSEMOVE`); a tap on a touch screen moves and presses at once, and would be taken
/// where the last one was.
fn click(m: Mem) -> Option<(i32, i32)> {
    static HELD: AtomicU8 = AtomicU8::new(0);
    static PENDING: AtomicU8 = AtomicU8::new(0);
    let down = rc_hle::dinput::mouse_button_down(0);
    let was = HELD.swap(u8::from(down), Ordering::Relaxed) != 0;
    let pending = PENDING.swap(u8::from(down && !was), Ordering::Relaxed) != 0;
    pending.then(|| {
        (
            i32::from(m.ld16(MOUSE_X) as i16),
            i32::from(m.ld16(MOUSE_Y) as i16),
        )
    })
}

/// The game's page, without the yellow and cyan gradient behind its columns: its two quads
/// are made to cover no area (the ordering table still holds them; drawn at the frame's end).
fn page(c: &mut Cpu) {
    let m = c.mem();
    let at = m.ld32(PRIM_NEXT);
    call_original(c, CONFIG_PAGE);
    for q in PANEL_QUADS.map(|o| at + o) {
        if m.ld8(q + 0xf) != GOURAUD_QUAD {
            continue;
        }
        let (x, y) = (m.ld16(q + 0x10), m.ld16(q + 0x12));
        for v in [0x18, 0x20, 0x28] {
            m.st16(q + v, x);
            m.st16(q + v + 2, y);
        }
    }
}

/// The input page, once per frame: the tabs (L1 and R1, or a click), then the keyboard's
/// page as the game has it or one of ours on its frame.
pub fn config_page(c: &mut Cpu) {
    let m = c.mem();
    let pressed = m.ld32(PRESSED);
    let capturing = m.ld32(CAPTURING) != 0;
    let clicked = if capturing { None } else { click(m) };
    if !capturing {
        let n = TABS.len() as u8;
        let mut t = TAB.load(Ordering::Relaxed) % n;
        if pressed & u32::from(L1) != 0 {
            t = (t + n - 1) % n;
        }
        if pressed & u32::from(R1) != 0 {
            t = (t + 1) % n;
        }
        if let Some((x, y)) = clicked {
            let (xs, ty) = tab_places(m);
            for (i, tx) in xs.iter().enumerate() {
                if (*tx..tx + tab_width(m, i)).contains(&x) && (ty..ty + 20).contains(&y) {
                    t = i as u8;
                }
            }
        }
        TAB.store(t, Ordering::Relaxed);
        m.st32(PRESSED, pressed & !u32::from(L1 | R1));
    }
    let mut s = Strings::new(m);
    if tab() == Tab::Keys {
        page(c);
        draw_tabs(c, &mut s);
        return;
    }
    let mut step = 0i8;
    if tab() == Tab::Gamepad {
        if pressed & LEFT != 0 {
            step = -1;
        } else if pressed & RIGHT != 0 {
            step = 1;
        } else if let Some((x, y)) = clicked {
            let (_, minus_x, _, plus_x, line) = setup_places(m);
            if (line..line + 20).contains(&y) {
                if (minus_x - 8..minus_x + 16).contains(&x) {
                    step = -1;
                } else if (plus_x - 8..plus_x + 16).contains(&x) {
                    step = 1;
                }
            }
        }
    }
    if tab() == Tab::Touch {
        let clicked_step = clicked.and_then(|(x, y)| {
            let (_, minus_x, _, plus_x, line) = layout_places(m);
            let on = |at: i32| (at - 8..at + 16).contains(&x);
            ((line..line + 20).contains(&y) && (on(minus_x) || on(plus_x))).then_some(())
        });
        if pressed & (LEFT | RIGHT) != 0 || clicked_step.is_some() {
            rc_platform::touch::set_pad_layout(!rc_platform::touch::pad_layout());
            crate::patches::save_settings();
        }
    }
    if step != 0 {
        let n = SETUPS.len() as u8;
        let now = SETUP.load(Ordering::Relaxed);
        let next = if step < 0 {
            (now + n - 1) % n
        } else {
            (now + 1) % n
        };
        SETUP.store(next, Ordering::Relaxed);
        apply(m);
        crate::patches::save_settings();
    }
    // The page itself only frames ours and is left as it is on the keyboard's tab (escape and
    // start, select): nothing else reaches it, neither keys nor confirming (square, cross).
    let labels: Vec<u32> = (0..ENTRY_COUNT)
        .map(|i| ENTRIES + ENTRY_SIZE * i)
        .take_while(|&e| m.ld32(e) != 0)
        .map(|e| m.ld32(e + 4))
        .collect();
    let empty = s.put(m, "");
    let saved = hide_entries(m, empty);
    m.st32(PRESSED, m.ld32(PRESSED) & u32::from(START | SELECT));
    let held = m.ld32(HELD);
    m.st32(HELD, held & !u32::from(SQUARE | CROSS));
    page(c);
    m.st32(HELD, held);
    for (a, v) in saved.into_iter().rev() {
        m.st32(a, v);
    }
    match tab() {
        Tab::Gamepad => draw_gamepad(c, &mut s, &labels),
        _ => draw_touch(c, &mut s),
    }
    draw_tabs(c, &mut s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setup_gives_every_button_once() {
        let mut a = SETUPS[0];
        a.sort_unstable();
        for s in SETUPS {
            let mut s = s;
            s.sort_unstable();
            assert_eq!(s, a);
        }
    }

    #[test]
    fn setups_as_the_playstation_has_them() {
        // Its table at 0x80097a70, by the button's bit (L2, R2, L1, R1, triangle, circle,
        // cross, square): the bit the button gives.
        const PS: [[u16; 8]; 4] = [
            [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80],
            [0x01, 0x02, 0x04, 0x08, 0x20, 0x10, 0x80, 0x40],
            [0x02, 0x01, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80],
            [0x02, 0x01, 0x04, 0x08, 0x20, 0x10, 0x80, 0x40],
        ];
        // Our buttons' order (square, triangle, cross, circle, L2, L1, R2, R1) as those bits.
        const OURS: [u16; 8] = [SQUARE, TRIANGLE, CROSS, CIRCLE, L2, L1, R2, R1];
        for (ours, ps) in SETUPS.iter().zip(PS) {
            for (i, button) in OURS.iter().enumerate() {
                let k = button.trailing_zeros() as usize;
                assert_eq!(ours[i], ps[k], "button {button:#x}");
            }
        }
    }

    #[test]
    fn the_setting_round_trips() {
        set_setting("C");
        assert_eq!(setting(), "C");
        set_setting("Z");
        assert_eq!(setting(), "C");
        set_setting("A");
    }
}
