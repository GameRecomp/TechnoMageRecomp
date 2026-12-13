// SPDX-License-Identifier: MIT
//! Every byte of a saved game, as fields: offset, type, path and meaning. Worked out from the
//! game's code (docs/RESEARCH.md, "Saved games"): the pack function that copies the live state
//! into the block, the code that restores it, and the code that uses each part.
//!
//! [`fields`] covers the 30,232 bytes exactly once for a given saved game (the world state's
//! layout depends on the world it is in); [`views`] adds single bits of the levels' bitfields
//! by their meaning (doors, creatures, …), which overlap those bytes and are not exported.

use crate::{names::Names, worlds, Save, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ty {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    Bytes(usize),
    /// One bit (0 = lowest) of the byte at the field's offset.
    Bit(u8),
}

impl Ty {
    pub fn size(self) -> usize {
        match self {
            Ty::U8 | Ty::I8 | Ty::Bit(_) => 1,
            Ty::U16 | Ty::I16 => 2,
            Ty::U32 | Ty::I32 => 4,
            Ty::Bytes(n) => n,
        }
    }

    pub fn name(self) -> String {
        match self {
            Ty::U8 => "u8".into(),
            Ty::I8 => "i8".into(),
            Ty::U16 => "u16".into(),
            Ty::I16 => "i16".into(),
            Ty::U32 => "u32".into(),
            Ty::I32 => "i32".into(),
            Ty::Bytes(n) => format!("[{n}]"),
            Ty::Bit(b) => format!("bit{b}"),
        }
    }
}

/// How a field's number reads (and which names `set` takes for it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    None,
    /// An item table index (−1 or any negative = none).
    Item,
    /// The 1-based position in an equipment ring whose first item is this item index (0 =
    /// none), with this many entries.
    Ring(usize, usize),
    /// Named bits, lowest first.
    Flags(&'static [&'static str]),
    /// Named values.
    Enum(&'static [(i64, &'static str)]),
    /// A world number (1..=8).
    World,
    /// A stage of the saved game's world (1-based).
    Stage,
    /// A level slot of the saved game's world.
    Slot,
    /// A 12-bit angle (4096 = 360°).
    Angle,
    /// Play time, 1/3840 s.
    PlayTime,
    /// Zero-padded text (a byte field).
    Text,
    /// A torch timer: bit 31 lit, the rest 1/480 s.
    Torch,
    /// A shop's item type (its own numbering, the trade screen's name table; 127 ends a list).
    ShopItem,
    /// Yes or no (1 or 0).
    YesNo,
    /// A time in 1/480 s.
    Time,
    /// Hit points in 1/4096.
    HitPoints,
    /// A position in 30 bits: x, y (signed) and z, 10 bits each, in 512 units.
    Packed,
    /// A position in 32 bits: x (bits 0..10) and z (11..21) in 256 units, y (22..31, signed) in 64.
    Place,
    /// A chalk mark: x (bits 0..11) and z (12..23) in 64 units, its angle (24..31) in 16 of 4096.
    Chalk,
    /// A coordinate in this many units.
    Times(i64),
    /// The numbers of the bits set, of this many.
    Bits(usize),
    /// Made again by the game or the same as another field: it tells nothing.
    Derived,
    /// No code reads or writes it: always 0.
    Unused,
}

const CRYSTALS: &[&str] = &["green", "yellow", "blue", "red", "white"];
const VIDEOS: &[(i64, &str)] = &[
    (0, "logo"),
    (1, "intro"),
    (2, "cut_1"),
    (3, "cut_2"),
    (4, "vision_1"),
    (5, "cut_3"),
    (6, "vision_2"),
    (7, "cut_4"),
    (8, "vision_3"),
    (9, "cut_5"),
    (10, "vision_4"),
    (11, "cut_6"),
    (12, "vision_5"),
    (13, "cut_7"),
    (14, "outro"),
    (15, "end"),
];
const DONE: &[&str] = &["done"];
/// The bits each cheat word leaves when its word was typed in a pause menu (the lowest 27 and the
/// highest are never set).
const CHEATS: &[&str] = &[
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "cooper",
    "cult",
    "bughouse",
    "apocalyptica",
    "",
];

/// World names by number (the level tables' own names).
pub const WORLDS: [&str; 9] = [
    "", "DREAMER", "STEAMER", "THEHIVE", "FOREST", "CANYON", "TOWER", "VULCANO", "RUINS",
];

impl Label {
    /// The name of `n`, if the label gives it one.
    pub fn show(&self, n: i64, names: Option<&Names>, s: Option<&Save>) -> Option<String> {
        let world = s.map(|s| s.bytes()[LOCATION_WORLD] as i8);
        match *self {
            Label::None => None,
            Label::Item => {
                if n < 0 {
                    Some("empty".into())
                } else {
                    names
                        .and_then(|nm| nm.item(n as usize))
                        .map(str::to_owned)
                        .or_else(|| Some(format!("item {n}")))
                }
            }
            Label::Ring(first, len) => match n {
                0 => Some("none".into()),
                1.. if (n as usize) <= len => Some(
                    names
                        .and_then(|nm| nm.item(first + n as usize - 1))
                        .map_or_else(|| format!("item {}", first + n as usize - 1), str::to_owned),
                ),
                _ => Some("invalid".into()),
            },
            Label::Flags(fl) => {
                let set: Vec<String> = (0..64)
                    .filter(|b| n >> b & 1 == 1)
                    .map(|b| {
                        fl.get(b)
                            .filter(|s| !s.is_empty())
                            .map_or_else(|| format!("bit{b}"), |s| (*s).to_owned())
                    })
                    .collect();
                Some(if set.is_empty() {
                    "none".into()
                } else {
                    set.join("|")
                })
            }
            Label::Enum(e) => e
                .iter()
                .find(|(v, _)| *v == n)
                .map(|(_, s)| (*s).to_owned()),
            Label::World => WORLDS
                .get(n as usize)
                .filter(|w| n > 0 && !w.is_empty())
                .map(|w| (*w).to_owned()),
            Label::Stage => {
                let w = world? as usize;
                names?.stage(w, n as usize).map(str::to_owned)
            }
            Label::Slot => {
                let w = world? as usize;
                names?.slot_name(w, n as usize).map(str::to_owned)
            }
            Label::Angle => Some(format!("{:.1}°", (n & 0xfff) as f64 * 360.0 / 4096.0)),
            Label::PlayTime => {
                let secs = n as f64 / 3840.0;
                Some(format!(
                    "{}:{:02}:{:04.1}",
                    (secs / 3600.0) as u64,
                    (secs / 60.0) as u64 % 60,
                    secs % 60.0
                ))
            }
            Label::Text => None,
            Label::ShopItem => match n {
                127 => Some("end of list".into()),
                _ => names.and_then(|nm| nm.shop_item(n)).map(str::to_owned),
            },
            Label::YesNo => match n {
                0 => Some("no".into()),
                1 => Some("yes".into()),
                _ => None,
            },
            Label::Time => Some(format!("{:.1} s", n as f64 / 480.0)),
            Label::HitPoints => Some(format!("{:.2} hit points", n as f64 / 4096.0)),
            Label::Packed => {
                let [x, y, z] = unpack(n as u32);
                Some(format!("x {x}, y {y}, z {z}"))
            }
            Label::Place if n == -1 || n == 0xffff_ffff => Some("none".into()),
            Label::Place => {
                let [x, y, z] = place(n as u32);
                Some(format!("x {x}, y {y}, z {z}"))
            }
            Label::Chalk if n == -1 => Some("none".into()),
            Label::Chalk => {
                let [x, z, a] = chalk(n as u32);
                Some(format!(
                    "x {x}, z {z}, {:.1}°",
                    f64::from(a) * 360.0 / 4096.0
                ))
            }
            Label::Times(unit) => Some(format!("at {}", n * unit)),
            Label::Bits(len) => Some(format!(
                "{:?}",
                (0..len).filter(|b| n >> b & 1 == 1).collect::<Vec<_>>()
            )),
            Label::Derived | Label::Unused => None,
            Label::Torch => Some(format!(
                "{}, {:.0} s left",
                if n >> 31 & 1 == 1 { "lit" } else { "out" },
                (n & 0x7fff_ffff) as f64 / 480.0
            )),
        }
    }

    /// The number a name stands for in this field.
    pub fn parse(&self, text: &str, names: Option<&Names>) -> Option<i64> {
        match *self {
            Label::Item => {
                if text.eq_ignore_ascii_case("empty") || text.eq_ignore_ascii_case("none") {
                    return Some(-1);
                }
                names?.item_index(text).map(|i| i as i64)
            }
            Label::Ring(first, len) => {
                if text.eq_ignore_ascii_case("none") {
                    return Some(0);
                }
                let i = names?.item_index(text)?;
                (first..first + len)
                    .contains(&i)
                    .then(|| (i - first + 1) as i64)
            }
            Label::Flags(fl) => {
                if text.eq_ignore_ascii_case("none") {
                    return Some(0);
                }
                let mut v = 0i64;
                for part in text.split('|') {
                    let part = part.trim();
                    let b = fl
                        .iter()
                        .position(|f| f.eq_ignore_ascii_case(part))
                        .or_else(|| part.strip_prefix("bit").and_then(|b| b.parse().ok()))?;
                    v |= 1 << b;
                }
                Some(v)
            }
            Label::Enum(e) => e
                .iter()
                .find(|(_, s)| s.eq_ignore_ascii_case(text))
                .map(|(v, _)| *v),
            Label::World => WORLDS
                .iter()
                .position(|w| !w.is_empty() && w.eq_ignore_ascii_case(text))
                .map(|w| w as i64),
            Label::ShopItem => {
                if text.eq_ignore_ascii_case("end") {
                    return Some(127);
                }
                names?.shop_index(text)
            }
            _ => match text {
                "true" | "yes" => Some(1),
                "false" | "no" => Some(0),
                _ => None,
            },
        }
    }
}

/// `v`'s low `bits` as a signed number.
fn signed(v: u32, bits: u32) -> i32 {
    ((v << (32 - bits)) as i32) >> (32 - bits)
}

/// A [`Label::Packed`] position as x, y, z.
pub fn unpack(v: u32) -> [i32; 3] {
    [
        (v & 0x3ff) as i32 * 512,
        signed(v >> 10 & 0x3ff, 10) * 512,
        (v >> 20 & 0x3ff) as i32 * 512,
    ]
}

/// A [`Label::Place`] as x, y, z.
pub fn place(v: u32) -> [i32; 3] {
    [
        (v & 0x7ff) as i32 * 256,
        signed(v >> 22, 10) * 64,
        (v >> 11 & 0x7ff) as i32 * 256,
    ]
}

/// A [`Label::Chalk`] mark as x, z and its angle.
pub fn chalk(v: u32) -> [i32; 3] {
    [
        (v & 0xfff) as i32 * 64,
        (v >> 12 & 0xfff) as i32 * 64,
        (v >> 24) as i32 * 16,
    ]
}

#[derive(Debug, Clone)]
pub struct Field {
    pub path: String,
    pub offset: usize,
    pub ty: Ty,
    pub label: Label,
    pub doc: String,
    /// A view onto bits of another field: not exported, not part of the coverage.
    pub view: bool,
}

// Offsets the checks and labels use.
pub const ITEMS: usize = 0x4b14;
pub const BAG: usize = 0x4f14;
pub const BAG_SLOTS: usize = 27;
pub const SLOT_MASK: usize = 0x4f70;
pub const SLOTS: usize = 0x4f74;
pub const SLOT_SIZE: usize = 0x18c;
pub const SLOT_COUNT: usize = 22;
pub const ENEMIES: usize = 0x717c;
pub const NPCS: usize = 0x71fc;
pub const CHARACTER: usize = 0x738c;
pub const EQUIP: usize = 0x73b4;
pub const LOCATION_WORLD: usize = 0x73ba;
pub const WORLD_STATE: usize = 0x73c4;
pub const QUESTS: usize = 0x74c4;
pub const QUEST_COUNT: usize = 0x7604;
/// The names of the level bitfield's groups, in their order (their sizes are the counts).
pub const GROUPS: [(&str, &str); 9] = [
    ("trigger", "trigger box used up: it fires no more (any trigger; 0 lets a one-shot dialogue or event fire again)"),
    ("door", "door open (opened or shut at once on loading)"),
    ("creature", "creature alive (0 kills it on loading)"),
    ("pickup", "placed item, two bits: 2i still there (0 removes it), 2i+1 hidden, not yet revealed by its script or crate"),
    ("lever", "lever pulled (an odd number of times); what it works is not switched with it on loading"),
    ("magtorch", "magic torch lit"),
    ("star", "BLINKINGSTAR still there"),
    ("trap", "trap still there"),
    ("web", "spider web intact"),
];

const PLATFORM_FLAGS: &[&str] = &[
    "rider_cannot_walk",
    "rider_is_carried",
    "rider_must_get_off_first",
    "rider_aboard",
    "skips_next_stop",
    "passes_switch_stops",
    "moving",
    "keeps_its_path",
];

struct B(Vec<Field>);

impl B {
    fn f(&mut self, offset: usize, ty: Ty, path: impl Into<String>, label: Label, doc: &str) {
        self.0.push(Field {
            path: path.into(),
            offset,
            ty,
            label,
            doc: doc.to_owned(),
            view: false,
        });
    }
}

/// The fields of `s`: the static ones and its world's state layout (an unknown world's state
/// as raw bytes). Without a saved game, the layout of world 1.
pub fn fields_for(s: Option<&Save>) -> Vec<Field> {
    let world = s.map_or(1, |s| s.bytes()[LOCATION_WORLD]);
    let mut v = static_fields();
    v.extend(world_fields(world));
    v.sort_by_key(|f| f.offset);
    v
}

/// The fields every saved game has, with the world state of world 1 (for listings).
pub fn fields() -> Vec<Field> {
    fields_for(None)
}

/// The world state's fields for `world` (raw bytes for a world without a layout).
pub fn world_fields(world: u8) -> Vec<Field> {
    let layout = worlds::layout(world);
    if layout.is_empty() {
        return vec![Field {
            path: "world.raw".into(),
            offset: WORLD_STATE,
            ty: Ty::Bytes(0x100),
            label: Label::None,
            doc: "the world's script state (no layout: the world number is not 1..8)".into(),
            view: false,
        }];
    }
    layout
        .into_iter()
        .map(|w| Field {
            path: format!("world.{}", w.name),
            offset: WORLD_STATE + w.off,
            ty: w.ty,
            label: w.label,
            doc: format!("{}: {}", WORLDS[world as usize], w.doc),
            view: false,
        })
        .collect()
}

fn static_fields() -> Vec<Field> {
    let mut b = B(Vec::new());
    use Label as L;
    use Ty::*;
    // The header: what the load/save book shows; copies of fields further on.
    b.f(0x00, U8, "header.picture_width", L::None, "picture width: the screen width / 4 when saved (the book shows the picture only if it is the current screen's / 4: keep 160)");
    b.f(
        0x01,
        U8,
        "header.picture_height",
        L::None,
        "picture height: the screen height / 4 (keep 120; the picture is always 160 x 120)",
    );
    b.f(
        0x02,
        I8,
        "header.world",
        L::World,
        "world shown in the book (copy of location.world; 9 makes the slot look empty)",
    );
    b.f(
        0x03,
        I8,
        "header.stage",
        L::Stage,
        "stage shown in the book (copy of location.stage)",
    );
    b.f(
        0x04,
        I16,
        "header.hp",
        L::None,
        "hit points shown in the book (copy of character.hp)",
    );
    b.f(
        0x06,
        I16,
        "header.hp_max",
        L::None,
        "maximum hit points shown (copy of character.hp_max)",
    );
    b.f(
        0x08,
        I16,
        "header.mana",
        L::None,
        "mana shown (copy of character.mana)",
    );
    b.f(
        0x0a,
        I16,
        "header.mana_max",
        L::None,
        "maximum mana shown (copy of character.mana_max)",
    );
    b.f(
        0x0c,
        U8,
        "header.crystals",
        L::Flags(CRYSTALS),
        "crystal icons shown: bit i set when item CRYSTAL_* i (52 + i) is owned",
    );
    b.f(
        0x0d,
        Bytes(3),
        "header.pad",
        L::Unused,
        "padding, never written (0)",
    );
    b.f(
        0x10,
        U32,
        "header.play_time",
        L::PlayTime,
        "play time shown (copy of play_time)",
    );
    b.f(
        0x14,
        Bytes(crate::picture::LEN),
        "picture",
        L::None,
        "the picture, 160 x 120, RGB 3-3-2 (tmsave picture)",
    );
    // Items: a count per item table entry.
    for i in 0..256 {
        b.f(ITEMS + 4 * i, U32, format!("items[{i}]"), L::None, "count (0..99; GOLDCOIN: gold, no upper limit; weapons, spells, defence, tools: owned when not 0; 255 (not gold): adding and removing leave it, so it never runs out; entries past the table stay 0)");
    }
    for i in 0..BAG_SLOTS {
        b.f(
            BAG + 2 * i,
            I16,
            format!("bag[{i}]"),
            L::Item,
            "inventory bag slot (column i % 3, row i / 3): an item, -1 = empty",
        );
    }
    b.f(
        0x4f4a,
        I16,
        "player.heading",
        L::Angle,
        "the player's heading (12-bit angle)",
    );
    b.f(
        0x4f4c,
        I16,
        "player.camera",
        L::Angle,
        "the camera's yaw (12-bit angle; keep 0..4095)",
    );
    b.f(0x4f4e, Bytes(2), "player.pad", L::Unused, "padding (0)");
    b.f(
        0x4f50,
        I32,
        "player.x",
        L::None,
        "the player's position: x (2048 units a map tile)",
    );
    b.f(
        0x4f54,
        I32,
        "player.y",
        L::None,
        "the player's position: y (height)",
    );
    b.f(0x4f58, I32, "player.z", L::None, "the player's position: z");
    b.f(
        0x4f5c,
        I32,
        "player.spawn_x",
        L::None,
        "the activated SPAWN point: x (-1 = none)",
    );
    b.f(
        0x4f60,
        I32,
        "player.spawn_y",
        L::None,
        "the activated SPAWN point: y (-1 = none)",
    );
    b.f(
        0x4f64,
        I32,
        "player.spawn_z",
        L::None,
        "the activated SPAWN point: z (-1 = none)",
    );
    b.f(0x4f68, U32, "player.torch", L::Torch, "torch: bit 31 lit, bits 0..30 burn time left in 1/480 s (432000 a TORCH_OFF; at most 42768000)");
    b.f(
        0x4f6c,
        I32,
        "player.shield",
        L::None,
        "magic shield (SP_OSHIELD) strength, 0 = none (100 + 10 INT when cast; keep <= 32767)",
    );
    b.f(
        SLOT_MASK,
        U32,
        "levels.mask",
        L::Bits(32),
        "bit s: level slot s of the current world holds saved state (bits 22..31 unused); 0: loading starts the whole world fresh (its levels and its script state)",
    );
    for s in 0..SLOT_COUNT {
        let r = SLOTS + s * SLOT_SIZE;
        let p = format!("slots[{s}]");
        for i in 0..16 {
            let q = r + 8 * i;
            b.f(q, U32, format!("{p}.platform[{i}].pos"), L::Packed, "moving platform, elevator, raft: packed position (10 bits each of x, y (signed), z, in 512 units; restored snapped to 512)");
            b.f(q + 4, U8, format!("{p}.platform[{i}].flags"), L::Flags(PLATFORM_FLAGS), "its flags: rider_cannot_walk (the hero stands still on it while it moves), rider_is_carried (he goes with it), rider_must_get_off_first (before it goes on with him), rider_aboard (since it last moved), skips_next_stop (the next waypoint's stop code), passes_switch_stops (stop code 2, until a script calls it to a halt), moving (clear: parked), keeps_its_path (never changes to another one)");
            b.f(q + 5, I8, format!("{p}.platform[{i}].prev"), L::None, "the waypoint it came from, -1..8 (prev <= target: forward); waiting at k: prev k, target k +- 1");
            b.f(q + 6, U8, format!("{p}.platform[{i}].target"), L::None, "the waypoint it heads to, 0..7 (to send it to k forward: target k, prev k - 1, flags moving)");
            b.f(q + 7, U8, format!("{p}.platform[{i}].path_stop"), L::None, "low nibble: its path 0..3 (it must exist, or the platform freezes); high nibble: the stop code of the waypoint reached (0 go on, 1 pause, 4 wait for a rider; the others pass within the frame)");
        }
        b.f(
            r + 0x80,
            U32,
            format!("{p}.map_lo"),
            L::Bits(32),
            "automap sections revealed, bits 0..31",
        );
        b.f(
            r + 0x84,
            U32,
            format!("{p}.map_hi"),
            L::Bits(32),
            "automap sections revealed, bits 32..63",
        );
        b.f(
            r + 0x88,
            U32,
            format!("{p}.markers"),
            L::Bits(32),
            "automap markers shown",
        );
        for (g, (name, _)) in GROUPS.iter().enumerate() {
            b.f(r + 0x8c + g, U8, format!("{p}.count.{name}"), L::None, "size of this group in the bitfield: a constant of the level (keep it; all groups <= 256 bits)");
        }
        b.f(r + 0x95, Bytes(32), format!("{p}.bits"), L::None, "the level's object bitfield (groups in order: triggers, doors, creatures, pickups x2, levers, magic torches, stars, traps, webs; see the views slots[s].<group>[i])");
        for i in 0..64 {
            b.f(
                r + 0xb5 + 2 * i,
                U8,
                format!("{p}.crate[{i}].a"),
                L::None,
                "crate or chest (by creation order): a container: 1 = still there, 0 = broken or gone (deleted on loading); a drag crate: its map tile x (put at x * 2048, never 0; the game does not check the tile is free)",
            );
            b.f(
                r + 0xb6 + 2 * i,
                U8,
                format!("{p}.crate[{i}].b"),
                L::None,
                "a drag crate: its map tile z; a container: unused",
            );
        }
        b.f(
            r + 0x135,
            Bytes(3),
            format!("{p}.pad"),
            L::Unused,
            "padding (0)",
        );
        b.f(r + 0x138, I32, format!("{p}.return_pos"), L::Place, "the SPAWN point activated in this level (x >> 8 in bits 0..10, z >> 8 in 11..21, y >> 6 in 22..31; -1 = none)");
        for i in 0..20 {
            b.f(r + 0x13c + 4 * i, I32, format!("{p}.chalk[{i}]"), L::Chalk, "chalk mark (x >> 6 in bits 0..11, z >> 6 in 12..23, angle >> 4 in 24..31; -1 = empty)");
        }
    }
    for i in 0..16 {
        let r = ENEMIES + 8 * i;
        b.f(
            r,
            U32,
            format!("enemies[{i}].pos"),
            L::Place,
            "a creature of the current level, alive and within its activation radius when saved (others come back at their place with full hit points): packed position (as the levels' return_pos); applied only when loading",
        );
        b.f(
            r + 4,
            U16,
            format!("enemies[{i}].hp"),
            L::None,
            "its hit points (0 = free record)",
        );
        b.f(
            r + 6,
            I16,
            format!("enemies[{i}].creature"),
            L::None,
            "its index in the creature group (-2 = free)",
        );
    }
    for i in 0..40 {
        let r = NPCS + 10 * i;
        b.f(
            r,
            U16,
            format!("npcs[{i}].x"),
            L::Times(256),
            "a person of the current level: x >> 8",
        );
        b.f(r + 2, U16, format!("npcs[{i}].z"), L::Times(256), "z >> 8");
        b.f(
            r + 4,
            U16,
            format!("npcs[{i}].heading"),
            L::Angle,
            "heading",
        );
        b.f(
            r + 6,
            I16,
            format!("npcs[{i}].node"),
            L::None,
            "path node index (-1 = none)",
        );
        b.f(
            r + 8,
            U8,
            format!("npcs[{i}].script_state"),
            L::None,
            "the person's script state: 0 walks the path network, 100 frozen in an animation, other values the character's quest script's own",
        );
        b.f(
            r + 9,
            U8,
            format!("npcs[{i}].path_dir"),
            L::YesNo,
            "walking backwards along the path",
        );
    }
    b.f(
        0x738c,
        U32,
        "character.xp",
        L::None,
        "experience (level L needs XP >= table[L]: 0, 0, 10000, 22000, ..., 1000000 for 20)",
    );
    b.f(
        0x7390,
        U32,
        "character.xp_pending",
        L::None,
        "experience from kills, added when xp_timer runs out",
    );
    b.f(
        0x7394,
        U32,
        "character.xp_reward",
        L::None,
        "experience from quest rewards, shown with particles, then moved to xp_pending",
    );
    b.f(
        0x7398,
        I16,
        "character.xp_timer",
        L::Time,
        "experience flush timer, 1/480 s",
    );
    b.f(0x739a, I16, "character.hp", L::None, "hit points");
    b.f(
        0x739c,
        I16,
        "character.hp_max",
        L::None,
        "maximum hit points = 5 CON + 6 level + 4 (recomputed on level-up; keep >= 2)",
    );
    b.f(
        0x739e,
        I16,
        "character.poison",
        L::None,
        "poison: hit points still to drain",
    );
    b.f(0x73a0, I16, "character.mana", L::None, "mana");
    b.f(
        0x73a2,
        I16,
        "character.mana_max",
        L::None,
        "maximum mana = 10 INT + 5",
    );
    b.f(
        0x73a4,
        I16,
        "character.poison_timer",
        L::Time,
        "poison tick timer, 1/480 s",
    );
    b.f(
        0x73a6,
        I16,
        "character.poison_effect",
        L::None,
        "poison screen effect strength, 0..4096",
    );
    b.f(
        0x73a8,
        I16,
        "character.hp_regen_timer",
        L::Time,
        "hit point regeneration timer, 1/480 s (only below half)",
    );
    b.f(
        0x73aa,
        I16,
        "character.mana_regen_timer",
        L::Time,
        "mana regeneration timer, 1/480 s",
    );
    b.f(0x73ac, I8, "character.level", L::None, "level, 1..20");
    b.f(0x73ad, I8, "character.str", L::None, "strength, 0..40");
    b.f(
        0x73ae,
        I8,
        "character.int",
        L::None,
        "intelligence, 0..40 (maximum mana, shield)",
    );
    b.f(
        0x73af,
        I8,
        "character.con",
        L::None,
        "constitution, 0..40 (maximum hit points)",
    );
    b.f(
        0x73b0,
        I8,
        "character.mys",
        L::None,
        "mysticism, 0..40 (mana regeneration from 7)",
    );
    b.f(0x73b1, Bytes(3), "character.pad", L::Unused, "padding (0)");
    b.f(
        EQUIP,
        U8,
        "equip.weapon",
        L::Ring(0, 8),
        "selected weapon: 1..8 = WP_DAGGER..WP_BOW_WATER, 0 = none (must be owned)",
    );
    b.f(
        EQUIP + 1,
        U8,
        "equip.spell",
        L::Ring(8, 7),
        "selected spell: 1..7 = SP_FIREBALL..SP_EARTHQUAKE, 0 = none (must be owned)",
    );
    b.f(
        EQUIP + 2,
        U8,
        "equip.tool",
        L::Ring(23, 4),
        "selected tool: 1..4 = TL_BOMB..TL_CLAW, 0 = none (must be owned)",
    );
    b.f(EQUIP + 3, U8, "equip.defense", L::Ring(15, 8), "selected defence item: 1..8 = DEF_AMULET_ANKH..DEF_GLOVES_DEXTERITY, 0 = none (must be owned)");
    b.f(
        0x73b8,
        I8,
        "bag_cursor.x",
        L::None,
        "inventory cursor column, 0..2",
    );
    b.f(
        0x73b9,
        I8,
        "bag_cursor.y",
        L::None,
        "inventory cursor row, 0..8",
    );
    b.f(
        LOCATION_WORLD,
        I8,
        "location.world",
        L::World,
        "world, 1..8 (selects the world state's layout)",
    );
    b.f(
        0x73bb,
        I8,
        "location.stage",
        L::Stage,
        "stage of the world, 1-based (a level of the world's table)",
    );
    b.f(
        0x73bc,
        I8,
        "location.entry",
        L::None,
        "entry point the level was entered by, 0..23 (loading takes the position from the save and only the entry's camera angle; some scripts read it)",
    );
    b.f(
        0x73bd,
        I8,
        "location.map_variant",
        L::None,
        "the level's alternative tile layer, 0 or 1 (walk-in triggers in CRYPT_B, HIVE_3_B and TOWER5 set it)",
    );
    b.f(
        0x73be,
        I8,
        "videos_seen",
        L::Enum(VIDEOS),
        "the furthest story video seen (the video menu offers those up to it)",
    );
    b.f(0x73bf, U8, "pad", L::Unused, "padding (0)");
    b.f(
        0x73c0,
        U32,
        "play_time",
        L::PlayTime,
        "play time in 1/3840 s (counts while playing, not in menus)",
    );
    for i in 0..16 {
        let r = QUESTS + 20 * i;
        b.f(
            r,
            Bytes(15),
            format!("quests[{i}].key"),
            L::Text,
            "quest log entry: the quest's key without QUESTLOG_ (zero-padded; one of 15 characters has no terminator); the log is cleared on changing worlds",
        );
        b.f(
            r + 15,
            U8,
            format!("quests[{i}].flags"),
            L::Flags(DONE),
            "bit 0: done",
        );
        b.f(
            r + 16,
            U32,
            format!("quests[{i}].text"),
            L::Derived,
            "a pointer the game sets on entering a level (stale in the file; write 0)",
        );
    }
    b.f(
        QUEST_COUNT,
        U32,
        "quest_count",
        L::None,
        "quest log entries in use, 0..16",
    );
    for i in 0..4 {
        b.f(
            0x7608 + 4 * i,
            U32,
            format!("cheats[{i}]"),
            L::Flags(CHEATS),
            "cheat markers: a bit per cheat used (never read by the game)",
        );
    }
    b.0
}

/// The single bits of the levels' bitfields by meaning: `slots[s].door[i]` and so on, sized by
/// the slot's group counts.
pub fn views(s: &Save) -> Vec<Field> {
    let mut out = Vec::new();
    let b = s.bytes();
    for slot in 0..SLOT_COUNT {
        let r = SLOTS + slot * SLOT_SIZE;
        let mut bit = 0usize;
        for (g, (name, doc)) in GROUPS.iter().enumerate() {
            let n = b[r + 0x8c + g] as usize;
            for i in 0..n {
                let at = bit + i;
                if at >= 256 {
                    break;
                }
                out.push(Field {
                    path: format!("slots[{slot}].{name}[{i}]"),
                    offset: r + 0x95 + at / 8,
                    ty: Ty::Bit((at % 8) as u8),
                    label: Label::None,
                    doc: (*doc).to_owned(),
                    view: true,
                });
            }
            bit += n;
        }
    }
    out
}

/// Whether `v` is the value `f` has when unused (0, or the empty marker of bag slots, chalk
/// marks, positions and records): `show` leaves those out.
pub fn is_unused(f: &Field, v: &Value) -> bool {
    match v {
        Value::Bytes(b) => b.iter().all(|&x| x == 0),
        Value::Int(n) => {
            *n == 0
                || (*n == -1
                    && (f.label == Label::Item
                        || f.path.ends_with(".return_pos")
                        || f.path.contains(".chalk[")
                        || f.path.starts_with("player.spawn_")
                        || f.path.ends_with(".node")))
                || (*n == -2 && f.path.ends_with(".creature"))
                // An empty world timer slot (0xdeadbeef in all three words).
                || (f.path.starts_with("world.timers[") && (*n == 0xdead_beef || *n == -0x2152_4111))
        }
    }
}

/// A path as typed to the schema's: `items.NAME` to `items[i]`.
pub fn resolve(path: &str, names: Option<&Names>) -> String {
    if let Some(rest) = path.strip_prefix("items.") {
        if let Some(i) = names.and_then(|n| n.item_index(rest)) {
            return format!("items[{i}]");
        }
    }
    path.to_owned()
}

/// A field's path as shown: items by name where the names are known, slots with their level.
pub fn display_path(f: &Field, names: Option<&Names>, s: Option<&Save>) -> String {
    if let Some(i) = f
        .path
        .strip_prefix("items[")
        .and_then(|r| r.strip_suffix(']'))
        .and_then(|i| i.parse::<usize>().ok())
    {
        if let Some(n) = names.and_then(|n| n.item(i)) {
            return format!("items.{n}");
        }
    }
    if let (Some(rest), Some(nm), Some(s)) = (f.path.strip_prefix("slots["), names, s) {
        if let Some((n, tail)) = rest.split_once(']') {
            if let Some(level) = n
                .parse::<usize>()
                .ok()
                .and_then(|n| nm.slot_name(s.bytes()[LOCATION_WORLD] as usize, n))
            {
                return format!("slots[{n}:{level}]{tail}");
            }
        }
    }
    f.path.clone()
}

/// Read a bit view (or any field) as a number or bytes.
pub fn value(s: &Save, f: &Field) -> Value {
    s.get(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every byte belongs to exactly one field, in every world's layout.
    #[test]
    fn the_fields_cover_every_byte_once() {
        for world in 0..=9u8 {
            let mut b = vec![0u8; crate::SIZE];
            b[LOCATION_WORLD] = world;
            let s = Save::from_bytes(b).unwrap();
            let fields = fields_for(Some(&s));
            let mut at = 0;
            for f in &fields {
                assert!(!f.view);
                assert_eq!(
                    f.offset, at,
                    "world {world}: {} starts at {:#x}",
                    f.path, f.offset
                );
                at += f.ty.size();
            }
            assert_eq!(at, crate::SIZE, "world {world}");
            let mut paths: Vec<&str> = fields.iter().map(|f| f.path.as_str()).collect();
            paths.sort_unstable();
            let n = paths.len();
            paths.dedup();
            assert_eq!(paths.len(), n, "world {world}: a path twice");
        }
    }

    #[test]
    fn views_follow_the_group_counts() {
        let mut b = vec![0u8; crate::SIZE];
        let r = SLOTS + 4 * SLOT_SIZE;
        b[r + 0x8c] = 19; // triggers
        b[r + 0x8d] = 2; // doors
        let s = Save::from_bytes(b).unwrap();
        let v = views(&s);
        let door1 = v.iter().find(|f| f.path == "slots[4].door[1]").unwrap();
        assert_eq!(
            (door1.offset, door1.ty),
            (r + 0x95 + 20 / 8, Ty::Bit(20 % 8))
        );
        assert_eq!(v.len(), 21);
    }
}
