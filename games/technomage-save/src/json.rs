// SPDX-License-Identifier: MIT
//! A saved game as JSON (`Saves/TMN_NN.json`): everything the game keeps, under readable names,
//! and back to the 30,232 bytes the game works with. Only the picture is a blob (a PNG, base64).
//!
//! Left out is what tells nothing: padding and bytes no code uses, the header's copies of other
//! fields (made again here), pointers the game renews, and the state of levels it does not keep.
//! A name left out of a file means 0, no or none, so a file may be as short as one likes.

use crate::schema::{self, Field, Label, Ty};
use crate::{items, picture, time, worlds, Save, Value};
use serde_json::{Map, Number, Value as Json};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub const FORMAT: &str = "technomage-save";
pub const VERSION: i64 = 1;

/// The fields outside the levels and the world's state: their names here and in the schema.
const PLAIN: &[(&str, &str)] = &[
    ("play_time_seconds", "play_time"),
    ("location.world", "location.world"),
    ("location.stage", "location.stage"),
    ("location.entry_point", "location.entry"),
    ("location.map_variant", "location.map_variant"),
    ("story_videos_seen_up_to", "videos_seen"),
    ("hero.level", "character.level"),
    ("hero.experience", "character.xp"),
    ("hero.experience_from_fights_to_add", "character.xp_pending"),
    ("hero.experience_from_quests_to_add", "character.xp_reward"),
    ("hero.experience_added_in_seconds", "character.xp_timer"),
    ("hero.hit_points", "character.hp"),
    ("hero.maximum_hit_points", "character.hp_max"),
    ("hero.mana", "character.mana"),
    ("hero.maximum_mana", "character.mana_max"),
    ("hero.strength", "character.str"),
    ("hero.intelligence", "character.int"),
    ("hero.constitution", "character.con"),
    ("hero.mysticism", "character.mys"),
    ("hero.poison.hit_points_to_lose", "character.poison"),
    ("hero.poison.next_loss_in_seconds", "character.poison_timer"),
    ("hero.poison.screen_effect", "character.poison_effect"),
    (
        "hero.regeneration.hit_points_in_seconds",
        "character.hp_regen_timer",
    ),
    (
        "hero.regeneration.mana_in_seconds",
        "character.mana_regen_timer",
    ),
    ("hero.magic_shield", "player.shield"),
    ("hero.torch", "player.torch"),
    ("hero.position.x", "player.x"),
    ("hero.position.y", "player.y"),
    ("hero.position.z", "player.z"),
    ("hero.heading_degrees", "player.heading"),
    ("hero.camera_degrees", "player.camera"),
    ("selected.weapon", "equip.weapon"),
    ("selected.spell", "equip.spell"),
    ("selected.tool", "equip.tool"),
    ("selected.defence", "equip.defense"),
    ("rucksack.cursor_column", "bag_cursor.x"),
    ("rucksack.cursor_row", "bag_cursor.y"),
];

/// The groups of a level's bitfield (`schema::GROUPS`): their names here, and those of their bits.
const GROUPS: [(&str, &[&str]); 9] = [
    ("triggers", &["used_up"]),
    ("doors", &["open"]),
    ("creatures", &["alive"]),
    ("pickups", &["there", "hidden"]),
    ("levers", &["pulled"]),
    ("magic_torches", &["lit"]),
    ("blinking_stars", &["there"]),
    ("traps", &["there"]),
    ("spider_webs", &["intact"]),
];

// --- Reading and writing one field ----------------------------------------------------------------

/// A number of `per` a second as seconds, short but exact (read back it is the same number).
fn seconds(n: i64, per: f64) -> Json {
    float((n as f64 / per * 1e4).round() / 1e4)
}

/// A number, without a fraction if it has none.
fn float(v: f64) -> Json {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        Json::from(v as i64)
    } else {
        Number::from_f64(v).map_or(Json::Null, Json::Number)
    }
}

const DEGREES: f64 = 360.0 / 4096.0;

/// `n` as the JSON value of a field with this label.
fn value(label: Label, n: i64) -> Json {
    let name = |s: Option<&str>| s.map_or(Json::from(n), Json::from);
    let xyz = |[x, y, z]: [i32; 3]| object([("x", x.into()), ("y", y.into()), ("z", z.into())]);
    match label {
        Label::Item if n < 0 => Json::Null,
        Label::Item => name(items::item(n)),
        Label::Ring(..) if n == 0 => Json::Null,
        Label::Ring(first, len) if n as usize <= len => name(items::item(first as i64 + n - 1)),
        Label::Enum(names) => name(names.iter().find(|x| x.0 == n).map(|x| x.1)),
        Label::World if (1..=8).contains(&n) => items::WORLDS[n as usize].into(),
        Label::Angle => float(n as f64 * DEGREES),
        Label::PlayTime => seconds(n, 3840.0),
        Label::Time => seconds(n, 480.0),
        Label::HitPoints => float(n as f64 / 4096.0),
        Label::Torch => object([
            ("lit", (n >> 31 & 1 == 1).into()),
            ("seconds_left", seconds(n & 0x7fff_ffff, 480.0)),
        ]),
        Label::ShopItem if n == 127 => "end_of_list".into(),
        Label::ShopItem => name(items::shop_item(n)),
        Label::YesNo if n == 0 || n == 1 => (n == 1).into(),
        Label::Packed => xyz(schema::unpack(n as u32)),
        Label::Place if n as u32 == u32::MAX => Json::Null,
        Label::Place => xyz(schema::place(n as u32)),
        Label::Chalk if n as u32 == u32::MAX => Json::Null,
        Label::Chalk => {
            let [x, z, a] = schema::chalk(n as u32);
            object([
                ("x", x.into()),
                ("z", z.into()),
                ("heading_degrees", float(f64::from(a) * DEGREES)),
            ])
        }
        Label::Times(unit) => (n * unit).into(),
        Label::Bits(len) => (0..len).filter(|b| n >> b & 1 == 1).collect(),
        _ => n.into(),
    }
}

/// The number the JSON value `v` stands for in a field with this label ([`value`] undone; a plain
/// number also where a name belongs).
fn number(label: Label, v: &Json) -> Result<i64, String> {
    let wrong = |what: &str| Err(format!("{what} wanted, not {v}"));
    let part = |key: &str| -> Result<f64, String> {
        match v.get(key) {
            None => Ok(0.0),
            Some(x) => x.as_f64().ok_or_else(|| format!("{key}: a number wanted")),
        }
    };
    // `bits` bits of a coordinate in `unit`s.
    let coordinate = |key: &str, unit: f64, bits: u32, signed: bool| -> Result<u32, String> {
        let n = (part(key)? / unit).floor() as i64;
        let (lo, hi) = if signed {
            (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1)
        } else {
            (0, (1i64 << bits) - 1)
        };
        if !(lo..=hi).contains(&n) {
            return Err(format!(
                "{key}: {} to {} wanted",
                lo as f64 * unit,
                hi as f64 * unit
            ));
        }
        Ok(n as u32 & ((1u32 << bits) - 1))
    };
    let int = || match v {
        Json::Bool(b) => Ok(i64::from(*b)),
        _ => v
            .as_i64()
            .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
            .map_or_else(|| wrong("a whole number"), Ok),
    };
    let scaled = |per: f64| match v.as_f64() {
        Some(f) => Ok((f * per).round() as i64),
        None => wrong("a number"),
    };
    let named = |index: &dyn Fn(&str) -> Option<i64>, what: &str| match v {
        Json::String(s) => index(s).ok_or_else(|| format!("no {what} is called {s:?}")),
        _ => int(),
    };
    match label {
        Label::Item if v.is_null() => Ok(-1),
        Label::Item => named(&items::item_index, "item"),
        Label::Ring(..) if v.is_null() => Ok(0),
        Label::Ring(first, len) => named(
            &|s| {
                items::item_index(s)
                    .map(|i| i - first as i64 + 1)
                    .filter(|n| (1..=len as i64).contains(n))
            },
            "item of this kind",
        ),
        Label::Flags(names) => {
            let Some(o) = v.as_object() else {
                return wrong("names with true or false");
            };
            let mut n = 0;
            for (k, x) in o {
                let b = names
                    .iter()
                    .position(|s| !s.is_empty() && s == k)
                    .ok_or_else(|| format!("no {k:?} here"))?;
                match x.as_bool().or_else(|| x.as_i64().map(|i| i != 0)) {
                    Some(true) => n |= 1i64 << b,
                    Some(false) => {}
                    None => return Err(format!("{k}: true or false wanted")),
                }
            }
            Ok(n)
        }
        Label::Enum(names) => named(
            &|s| names.iter().find(|x| x.1 == s).map(|x| x.0),
            "state of it",
        ),
        Label::World => named(
            &|s| {
                items::WORLDS
                    .iter()
                    .position(|w| !w.is_empty() && *w == s)
                    .map(|w| w as i64)
            },
            "world",
        ),
        Label::Angle => scaled(1.0 / DEGREES),
        Label::PlayTime => scaled(3840.0),
        Label::Time => scaled(480.0),
        Label::HitPoints => scaled(4096.0),
        Label::Times(unit) => int().map(|n| n.div_euclid(unit)),
        Label::Torch => {
            if !v.is_object() {
                return wrong("\"lit\" and \"seconds_left\"");
            }
            let lit = v.get("lit").and_then(Json::as_bool).unwrap_or(false);
            let left = (part("seconds_left")? * 480.0).round();
            if !(0.0..2_147_483_648.0).contains(&left) {
                return Err("seconds_left: 0 to 4473924 wanted".into());
            }
            Ok(i64::from(lit) << 31 | left as i64)
        }
        Label::ShopItem => named(
            &|s| {
                if s == "end_of_list" {
                    Some(127)
                } else {
                    items::shop_index(s)
                }
            },
            "shop item",
        ),
        Label::Place | Label::Chalk if v.is_null() => Ok(-1),
        Label::Packed | Label::Place | Label::Chalk if !v.is_object() => wrong("x, y and z"),
        Label::Packed => Ok(i64::from(
            coordinate("x", 512.0, 10, false)?
                | coordinate("y", 512.0, 10, true)? << 10
                | coordinate("z", 512.0, 10, false)? << 20,
        )),
        Label::Place => Ok(i64::from(
            (coordinate("x", 256.0, 11, false)?
                | coordinate("z", 256.0, 11, false)? << 11
                | coordinate("y", 64.0, 10, true)? << 22) as i32,
        )),
        Label::Chalk => Ok(i64::from(
            (coordinate("x", 64.0, 12, false)?
                | coordinate("z", 64.0, 12, false)? << 12
                | coordinate("heading_degrees", 16.0 * DEGREES, 8, false)? << 24)
                as i32,
        )),
        Label::Bits(len) => {
            let Some(l) = v.as_array() else {
                return wrong("a list of numbers");
            };
            l.iter().try_fold(0i64, |n, x| match x.as_u64() {
                Some(b) if b < len as u64 => Ok(n | 1 << b),
                _ => Err(format!("{x}: 0 to {} wanted", len - 1)),
            })
        }
        _ => int(),
    }
}

/// A field's name in the world's state here: with the unit its value is in.
fn with_unit(name: &str, label: Label) -> String {
    let unit = match label {
        Label::Angle => "_degrees",
        Label::Time => "_seconds",
        _ => return name.to_owned(),
    };
    match name.find('[') {
        Some(i) if !name[i..].contains('.') => format!("{}{unit}{}", &name[..i], &name[i..]),
        _ => format!("{name}{unit}"),
    }
}

fn object<const N: usize>(parts: [(&str, Json); N]) -> Json {
    Json::Object(
        parts
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect::<Map<_, _>>(),
    )
}

// --- The document ---------------------------------------------------------------------------------

/// A JSON value whose objects keep the order their names were put in.
enum Node {
    Object(Vec<(String, Node)>),
    List(Vec<Node>),
    Value(Json),
}

/// `a.b[3].c` as its steps: names, and places in a list.
fn steps(path: &str) -> Vec<Result<usize, &str>> {
    let mut out = Vec::new();
    for part in path.split('.') {
        let (name, rest) = part.split_once('[').map_or((part, ""), |(n, r)| (n, r));
        if !name.is_empty() {
            out.push(Err(name));
        }
        out.extend(
            rest.split('[')
                .filter_map(|i| i.trim_end_matches(']').parse().ok().map(Ok)),
        );
    }
    out
}

/// What is as short as this goes on one line.
const LINE: usize = 140;

impl Node {
    fn put(&mut self, path: &str, v: Json) {
        let mut at = self;
        for s in steps(path) {
            match s {
                Err(name) => {
                    if !matches!(at, Node::Object(_)) {
                        *at = Node::Object(Vec::new());
                    }
                    let Node::Object(o) = at else { unreachable!() };
                    let i = match o.iter().position(|(k, _)| k == name) {
                        Some(i) => i,
                        None => {
                            o.push((name.to_owned(), Node::Value(Json::Null)));
                            o.len() - 1
                        }
                    };
                    at = &mut o[i].1;
                }
                Ok(i) => {
                    if !matches!(at, Node::List(_)) {
                        *at = Node::List(Vec::new());
                    }
                    let Node::List(l) = at else { unreachable!() };
                    while l.len() <= i {
                        l.push(Node::Value(Json::Null));
                    }
                    at = &mut l[i];
                }
            }
        }
        *at = Node::Value(v);
    }

    /// A field's value at `path`.
    fn put_value(&mut self, path: &str, label: Label, n: i64) {
        match label {
            Label::Flags(names) => {
                for (b, name) in names.iter().enumerate().filter(|(_, s)| !s.is_empty()) {
                    self.put(&format!("{path}.{name}"), (n >> b & 1 == 1).into());
                }
            }
            _ => self.put(path, value(label, n)),
        }
    }

    /// On one line.
    fn short(&self) -> String {
        match self {
            Node::Value(v) => short(v),
            Node::List(l) => format!(
                "[{}]",
                l.iter().map(Node::short).collect::<Vec<_>>().join(", ")
            ),
            Node::Object(o) => format!(
                "{{{}}}",
                o.iter()
                    .map(|(k, v)| format!("{}: {}", Json::from(k.as_str()), v.short()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    /// Everything that fits on a line on one, but the top levels spread out.
    fn write(&self, depth: usize, out: &mut String) {
        let line = self.short();
        let flat = match self {
            Node::Value(_) => true,
            Node::List(l) => line.len() <= LINE || l.iter().all(|n| matches!(n, Node::Value(_))),
            Node::Object(_) => depth > 1 && line.len() <= LINE,
        };
        let pad = "  ".repeat(depth + 1);
        let (open, close, lines): (_, _, Vec<(String, &Node)>) = match self {
            _ if flat => {
                out.push_str(&line);
                return;
            }
            Node::Object(o) => (
                '{',
                '}',
                o.iter()
                    .map(|(k, v)| (format!("{}: ", Json::from(k.as_str())), v))
                    .collect(),
            ),
            Node::List(l) => ('[', ']', l.iter().map(|v| (String::new(), v)).collect()),
            Node::Value(_) => unreachable!("flat"),
        };
        out.push(open);
        for (i, (name, v)) in lines.iter().enumerate() {
            out.push_str(if i == 0 { "\n" } else { ",\n" });
            out.push_str(&pad);
            out.push_str(name);
            v.write(depth + 1, out);
        }
        out.push('\n');
        out.push_str(&"  ".repeat(depth));
        out.push(close);
    }
}

fn short(v: &Json) -> String {
    match v {
        Json::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", Json::from(k.as_str()), short(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Json::Array(l) => format!("[{}]", l.iter().map(short).collect::<Vec<_>>().join(", ")),
        v => v.to_string(),
    }
}

/// A JSON document read by paths; what was asked for is noted, the rest are names we do not know.
struct Document {
    root: Json,
    used: HashSet<String>,
}

impl Document {
    fn get(&mut self, path: &str) -> Option<Json> {
        self.used.insert(path.to_owned());
        steps(path)
            .into_iter()
            .try_fold(&self.root, |v, s| match s {
                Err(name) => v.get(name),
                Ok(i) => v.get(i),
            })
            .cloned()
    }

    /// The names below `path`.
    fn names(&self, path: &str) -> Vec<String> {
        self.root
            .get(path)
            .and_then(Json::as_object)
            .map_or_else(Vec::new, |o| o.keys().cloned().collect())
    }

    fn unknown(&self) -> Vec<String> {
        fn walk(v: &Json, path: String, used: &HashSet<String>, out: &mut Vec<String>) {
            if used.contains(&path) {
                return;
            }
            match v {
                Json::Object(o) => {
                    for (k, v) in o {
                        let p = if path.is_empty() {
                            k.clone()
                        } else {
                            format!("{path}.{k}")
                        };
                        walk(v, p, used, out);
                    }
                }
                Json::Array(l) => {
                    for (i, v) in l.iter().enumerate() {
                        walk(v, format!("{path}[{i}]"), used, out);
                    }
                }
                _ => out.push(path),
            }
        }
        let mut out = Vec::new();
        walk(&self.root, String::new(), &self.used, &mut out);
        out
    }
}

/// The schema's fields by their path.
type Fields = HashMap<String, Field>;

/// The fields of a saved game in `s`'s world; made once for each.
fn fields(s: &Save) -> &'static Fields {
    static MADE: [OnceLock<Fields>; 9] = [const { OnceLock::new() }; 9];
    let world = usize::from(s.bytes()[schema::LOCATION_WORLD]);
    MADE.get(world).unwrap_or(&MADE[0]).get_or_init(|| {
        schema::fields_for(Some(s))
            .into_iter()
            .map(|f| (f.path.clone(), f))
            .collect()
    })
}

fn int(s: &Save, f: &Fields, path: &str) -> i64 {
    match s.get(&f[path]) {
        Value::Int(n) => n,
        Value::Bytes(_) => unreachable!("{path} is a number"),
    }
}

/// The world's state's fields as they stand here: those that tell something, the timers and the
/// cheats (several fields in one) aside.
fn world_fields(world: u8) -> Vec<(String, Field)> {
    let name = items::WORLDS.get(usize::from(world)).copied().unwrap_or("");
    if name.is_empty() {
        return Vec::new();
    }
    schema::world_fields(world)
        .into_iter()
        .filter(|f| !matches!(f.label, Label::Unused | Label::Derived))
        .filter(|f| !f.path.starts_with("world.timers["))
        .map(|f| {
            let own = f.path.strip_prefix("world.").unwrap_or(&f.path);
            (format!("{name}.{}", with_unit(own, f.label)), f)
        })
        .collect()
}

/// How many timers `world`'s state has, and what stands in a free one.
fn timers(world: u8) -> (usize, i64) {
    match world {
        1 | 6 => (8, 0xdead_beef),
        8 => (5, 0),
        _ => (0, 0),
    }
}

/// The bits of a level's groups in its bitfield: for each the first bit and how many.
fn groups(s: &Save, slot: usize) -> Vec<(usize, usize)> {
    let r = schema::SLOTS + slot * schema::SLOT_SIZE;
    let mut at = 0;
    (0..GROUPS.len())
        .map(|g| {
            let n = usize::from(s.bytes()[r + 0x8c + g]);
            at += n;
            (at - n, n)
        })
        .collect()
}

const LEVEL_BITS: usize = 0x95;
const CRATES: usize = 64;

/// `s` as JSON.
pub fn export(s: &Save) -> String {
    let f = fields(s);
    let world = s.bytes()[schema::LOCATION_WORLD];
    let get = |path: &str| int(s, f, path);
    let json = |path: &str| value(f[path].label, get(path));
    let label = |path: &str| f[path].label;
    let mut doc = Node::Object(Vec::new());
    doc.put("format", FORMAT.into());
    doc.put("version", VERSION.into());
    if let Some(t) = s.saved_at {
        doc.put("saved_at", time::iso(t).into());
    }
    for (name, path) in PLAIN {
        doc.put_value(name, label(path), get(path));
        if *name == "location.stage" {
            let level = items::stage(world, get("location.stage"));
            doc.put("location.level", level.into());
        }
        if *name == "hero.position.z" {
            let spawn = ["x", "y", "z"].map(|a| get(&format!("player.spawn_{a}")));
            let v = if spawn == [-1; 3] {
                Json::Null
            } else {
                object([
                    ("x", spawn[0].into()),
                    ("y", spawn[1].into()),
                    ("z", spawn[2].into()),
                ])
            };
            doc.put("hero.spawn_point", v);
        }
    }
    for (i, b) in (0..schema::BAG_SLOTS).map(|i| (i, format!("bag[{i}]"))) {
        doc.put(
            &format!("rucksack.contents[{}][{}]", i / 3, i % 3),
            json(&b),
        );
    }
    for (i, (group, name)) in items::ITEMS.iter().enumerate() {
        doc.put(
            &format!("items.{group}.{name}"),
            get(&format!("items[{i}]")).into(),
        );
    }
    doc.put("quest_log", Json::Array(Vec::new()));
    for i in 0..get("quest_count").clamp(0, 16) as usize {
        let key = match s.get(&f[&format!("quests[{i}].key")]) {
            Value::Bytes(b) => b.into_iter().take_while(|&x| x != 0).map(char::from),
            Value::Int(_) => unreachable!("a quest's key is text"),
        };
        doc.put(
            &format!("quest_log[{i}].quest"),
            key.collect::<String>().into(),
        );
        doc.put(
            &format!("quest_log[{i}].done"),
            (get(&format!("quests[{i}].flags")) & 1 == 1).into(),
        );
    }
    // The world: what its scripts keep, then its levels.
    let (count, free) = timers(world);
    for i in 0..count {
        let [event, left, argument] =
            ["event", "countdown", "arg"].map(|p| get(&format!("world.timers[{i}].{p}")));
        let path = format!("{}.timers[{i}]", items::WORLDS[usize::from(world)]);
        if [event, left & 0xffff_ffff, argument] == [free; 3] {
            doc.put(&path, Json::Null);
            continue;
        }
        let stage = s.bytes()[schema::LOCATION_WORLD + 1];
        let name = worlds::event_name(world, stage, event);
        doc.put(
            &format!("{path}.event"),
            name.map_or(event.into(), Json::from),
        );
        doc.put(&format!("{path}.seconds_left"), seconds(left, 480.0));
        doc.put(&format!("{path}.argument"), argument.into());
    }
    for (name, f) in world_fields(world) {
        let Value::Int(n) = s.get(&f) else { continue };
        doc.put_value(&name, f.label, n);
    }
    let mask = get("levels.mask");
    doc.put("levels", Json::Object(Map::new()));
    for slot in (0..schema::SLOT_COUNT).filter(|b| mask >> b & 1 == 1) {
        export_level(s, f, slot, &mut doc);
    }
    // Who was near in the current level.
    doc.put("creatures_nearby", Json::Array(Vec::new()));
    let near = (0..16).filter(|i| get(&format!("enemies[{i}].creature")) != -2);
    for (i, r) in near.enumerate() {
        let path = format!("creatures_nearby[{i}]");
        doc.put(
            &format!("{path}.creature"),
            get(&format!("enemies[{r}].creature")).into(),
        );
        doc.put(
            &format!("{path}.hit_points"),
            get(&format!("enemies[{r}].hp")).into(),
        );
        doc.put(
            &format!("{path}.position"),
            json(&format!("enemies[{r}].pos")),
        );
    }
    doc.put("people", Json::Object(Map::new()));
    for i in 0..40 {
        let r = schema::NPCS + 10 * i;
        if s.bytes()[r..r + 10].iter().all(|&b| b == 0) {
            continue;
        }
        for (name, own) in PERSON {
            doc.put(
                &format!("people.{i}.{name}"),
                json(&format!("npcs[{i}].{own}")),
            );
        }
    }
    let cheats = (0..4).fold(0, |n, i| n | get(&format!("cheats[{i}]")));
    doc.put_value("cheat_words_used", label("cheats[0]"), cheats);
    doc.put("picture.width", get("header.picture_width").into());
    doc.put("picture.height", get("header.picture_height").into());
    let px = &s.bytes()[0x14..0x14 + picture::LEN];
    doc.put("picture.png_base64", base64(&picture::to_png(px)).into());
    let mut out = String::new();
    doc.write(0, &mut out);
    out.push('\n');
    out
}

/// A person's record: the names here and in the schema.
const PERSON: [(&str, &str); 6] = [
    ("position.x", "x"),
    ("position.z", "z"),
    ("heading_degrees", "heading"),
    ("path_node", "node"),
    ("script_state", "script_state"),
    ("walks_backwards", "path_dir"),
];

/// A platform's record: the names here and in the schema.
const PLATFORM: [(&str, &str); 4] = [
    ("position", "pos"),
    ("came_from_waypoint", "prev"),
    ("heads_to_waypoint", "target"),
    ("state", "flags"),
];

fn export_level(s: &Save, f: &Fields, slot: usize, doc: &mut Node) {
    let world = s.bytes()[schema::LOCATION_WORLD];
    let p = format!("levels.{}", items::level(world, slot));
    let own = format!("slots[{slot}]");
    let get = |path: &str| int(s, f, &format!("{own}.{path}"));
    let json = |path: &str| value(f[&format!("{own}.{path}")].label, get(path));
    let r = schema::SLOTS + slot * schema::SLOT_SIZE;
    let record = &s.bytes()[r..r + schema::SLOT_SIZE];
    doc.put(&format!("{p}.spawn_point"), json("return_pos"));
    let map = get("map_lo") | get("map_hi") << 32;
    doc.put(
        &format!("{p}.map_sections_revealed"),
        (0..64).filter(|b| map >> b & 1 == 1).collect(),
    );
    doc.put(&format!("{p}.map_markers_shown"), json("markers"));
    for ((name, bits), (first, n)) in GROUPS.iter().zip(groups(s, slot)) {
        let each = bits.len();
        doc.put(&format!("{p}.{name}.count"), (n / each).into());
        for (k, bit) in bits.iter().enumerate() {
            let set = (0..n / each)
                .filter(|i| {
                    let b = first + each * i + k;
                    b < 256 && record[LEVEL_BITS + b / 8] >> (b % 8) & 1 == 1
                })
                .collect();
            doc.put(&format!("{p}.{name}.{bit}"), set);
        }
    }
    let crates: Vec<(i64, i64)> = (0..CRATES)
        .map(|i| (get(&format!("crate[{i}].a")), get(&format!("crate[{i}].b"))))
        .collect();
    doc.put(
        &format!("{p}.containers_there"),
        (0..CRATES).filter(|&i| crates[i] == (1, 0)).collect(),
    );
    for (i, &(x, z)) in crates.iter().enumerate() {
        if (x, z) != (0, 0) && (x, z) != (1, 0) {
            doc.put(
                &format!("{p}.crates_at_tiles.{i}"),
                object([("x", x.into()), ("z", z.into())]),
            );
        }
    }
    for i in (0..16).filter(|i| record[8 * i..8 * i + 8].iter().any(|&b| b != 0)) {
        let q = format!("{p}.platforms.{i}");
        for (name, path) in PLATFORM {
            let path = format!("platform[{i}].{path}");
            let label = f[&format!("{own}.{path}")].label;
            doc.put_value(&format!("{q}.{name}"), label, get(&path));
        }
        let v = get(&format!("platform[{i}].path_stop"));
        doc.put(&format!("{q}.path"), (v & 15).into());
        doc.put(&format!("{q}.stop_code"), (v >> 4).into());
    }
    let marks: Vec<Json> = (0..20).map(|i| json(&format!("chalk[{i}]"))).collect();
    let used = marks
        .iter()
        .rposition(|m| !m.is_null())
        .map_or(0, |i| i + 1);
    doc.put(
        &format!("{p}.chalk_marks"),
        Json::Array(marks.into_iter().take(used).collect()),
    );
}

/// A saved game from JSON, and the names in it that mean nothing here (or their value does not).
pub fn import(text: &str) -> Result<(Save, Vec<String>), String> {
    let root: Json =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let mut doc = Document {
        root,
        used: HashSet::new(),
    };
    if doc.get("format").as_ref().and_then(Json::as_str) != Some(FORMAT) {
        return Err(format!("no {FORMAT} (\"format\" is missing or different)"));
    }
    match doc.get("version").as_ref().and_then(Json::as_i64) {
        Some(1..=VERSION) => {}
        v => {
            return Err(format!(
                "version {} (this program knows up to {VERSION})",
                v.map_or("missing".into(), |v| v.to_string())
            ))
        }
    }
    let mut s = Save::zeroed();
    // The world first: the state's layout is its.
    let world = doc
        .get("location.world")
        .ok_or("location.world is missing")?;
    let world = number(Label::World, &world).map_err(|e| format!("location.world: {e}"))?;
    if !(1..=8).contains(&world) {
        return Err(format!("location.world: there is no world {world}"));
    }
    let world = world as u8;
    let all = {
        let f = fields(&s);
        s.set(&f["location.world"], &Value::Int(world.into()))?;
        fields(&s)
    };
    let mut set =
        |s: &mut Save, path: &str, name: &str, v: Option<Json>, none: i64| -> Result<(), String> {
            let f = &all[path];
            let n = match v {
                Some(v) => number(f.label, &v).map_err(|e| format!("{name}: {e}"))?,
                None => none,
            };
            // What is kept as 32 bits may come signed or not.
            let n = match f.ty {
                Ty::U32 if n < 0 => i64::from(n as i32 as u32),
                Ty::I32 if n > 0x7fff_ffff => i64::from(n as u32 as i32),
                _ => n,
            };
            s.set(f, &Value::Int(n)).map_err(|e| format!("{name}: {e}"))
        };
    for (name, path) in PLAIN {
        let v = doc.get(name);
        set(&mut s, path, name, v, 0)?;
    }
    doc.used.insert("location.level".into());
    let spawn = doc.get("hero.spawn_point").filter(|v| !v.is_null());
    for a in ["x", "y", "z"] {
        let v = spawn
            .as_ref()
            .map(|p| p.get(a).cloned().unwrap_or(0.into()));
        set(
            &mut s,
            &format!("player.spawn_{a}"),
            "hero.spawn_point",
            v,
            -1,
        )?;
    }
    for i in 0..schema::BAG_SLOTS {
        let name = format!("rucksack.contents[{}][{}]", i / 3, i % 3);
        let v = doc.get(&name);
        set(&mut s, &format!("bag[{i}]"), &name, v, -1)?;
    }
    for (i, (group, item)) in items::ITEMS.iter().enumerate() {
        let name = format!("items.{group}.{item}");
        let v = doc.get(&name);
        set(&mut s, &format!("items[{i}]"), &name, v, 0)?;
    }
    let quests = doc.root.get("quest_log").and_then(Json::as_array);
    let quests = quests.map_or(0, Vec::len);
    if quests > 16 {
        return Err(format!(
            "quest_log: {quests} quests, the log has room for 16"
        ));
    }
    for i in 0..quests {
        let name = format!("quest_log[{i}]");
        let key = doc.get(&format!("{name}.quest"));
        let key = key.as_ref().and_then(Json::as_str).unwrap_or("");
        let mut b: Vec<u8> = key.chars().map(|c| u32::from(c) as u8).collect();
        if key.is_empty() || b.len() > 15 || !key.is_ascii() {
            return Err(format!("{name}.quest: 1 to 15 plain characters wanted"));
        }
        b.resize(15, 0);
        s.set(&all[&format!("quests[{i}].key")], &Value::Bytes(b))?;
        let done = doc.get(&format!("{name}.done")).map(|v| {
            // The field is a set of flags with this one.
            object([("done", v)])
        });
        set(&mut s, &format!("quests[{i}].flags"), &name, done, 0)?;
    }
    s.set(&all["quest_count"], &Value::Int(quests as i64))?;
    // The world's scripts.
    let (count, free) = timers(world);
    let stage = s.bytes()[schema::LOCATION_WORLD + 1];
    for i in 0..count {
        let name = format!("{}.timers[{i}]", items::WORLDS[usize::from(world)]);
        let v = doc.get(&name).filter(|v| !v.is_null());
        let parts = match &v {
            None => [free; 3],
            Some(v) => {
                let event = match v.get("event") {
                    Some(Json::String(e)) => worlds::event_id(world, stage, e)
                        .ok_or_else(|| format!("{name}.event: no event {e:?} here"))?,
                    Some(e) => number(Label::None, e).map_err(|e| format!("{name}.event: {e}"))?,
                    None => return Err(format!("{name}.event is missing")),
                };
                let part = |key: &str, label| {
                    v.get(key).map_or(Ok(0), |x| {
                        number(label, x).map_err(|e| format!("{name}.{key}: {e}"))
                    })
                };
                [
                    event,
                    part("seconds_left", Label::Time)?,
                    part("argument", Label::None)?,
                ]
            }
        };
        for (p, n) in ["event", "countdown", "arg"].iter().zip(parts) {
            let f = &all[&format!("world.timers[{i}].{p}")];
            let n = if f.ty == Ty::I32 {
                i64::from(n as i32)
            } else {
                n & 0xffff_ffff
            };
            s.set(f, &Value::Int(n))
                .map_err(|e| format!("{name}: {e}"))?;
        }
    }
    for (name, f) in world_fields(world) {
        let v = doc.get(&name);
        set(&mut s, &f.path, &name, v, 0)?;
    }
    if let Some(f) = all.get("world.drill_a.shaking_phase_copy") {
        // The copies the original writes along.
        for d in ["drill_a", "drill_b"] {
            let n = int(&s, all, &format!("world.{d}.shaking_phase"));
            debug_assert_eq!(f.label, Label::Derived);
            s.set(
                &all[&format!("world.{d}.shaking_phase_copy")],
                &Value::Int(n),
            )?;
        }
    }
    // The levels.
    let mut mask = 0u32;
    for name in doc.names("levels") {
        let slot = (0..schema::SLOT_COUNT)
            .find(|&b| items::level(world, b) == name)
            .ok_or_else(|| {
                let w = items::WORLDS[usize::from(world)];
                format!("levels.{name}: {w} has no such level")
            })?;
        mask |= 1 << slot;
        import_level(&mut s, &mut doc, &mut set, slot, &name)?;
    }
    s.set(&all["levels.mask"], &Value::Int(mask.into()))?;
    let near = doc.root.get("creatures_nearby").and_then(Json::as_array);
    let near = near.map_or(0, Vec::len);
    if near > 16 {
        return Err(format!("creatures_nearby: {near}, at most 16 are kept"));
    }
    for i in 0..16 {
        let name = format!("creatures_nearby[{i}]");
        for (own, key, none) in [
            ("creature", "creature", -2),
            ("hp", "hit_points", 0),
            ("pos", "position", 0),
        ] {
            let path = format!("{name}.{key}");
            let v = (i < near).then(|| doc.get(&path)).flatten();
            set(&mut s, &format!("enemies[{i}].{own}"), &path, v, none)?;
        }
    }
    for i in 0..40 {
        for (key, own) in PERSON {
            let path = format!("people.{i}.{key}");
            let v = doc.get(&path);
            set(&mut s, &format!("npcs[{i}].{own}"), &path, v, 0)?;
        }
    }
    let v = doc.get("cheat_words_used");
    set(&mut s, "cheats[0]", "cheat_words_used", v, 0)?;
    for (key, path, none) in [
        ("picture.width", "header.picture_width", 160),
        ("picture.height", "header.picture_height", 120),
    ] {
        let v = doc.get(key);
        set(&mut s, path, key, v, none)?;
    }
    if let Some(v) = doc.get("picture.png_base64") {
        let px = v
            .as_str()
            .ok_or_else(|| "text wanted".to_owned())
            .and_then(unbase64)
            .and_then(|b| picture::from_png(&b))
            .map_err(|e| format!("picture.png_base64: {e}"))?;
        s.set(&all["picture"], &Value::Bytes(px))?;
    }
    header(&mut s, all)?;
    let moment = doc.get("saved_at").filter(|v| !v.is_null());
    s.saved_at = moment.as_ref().and_then(Json::as_str).and_then(time::parse);
    let mut unknown = doc.unknown();
    // No reason not to load the game.
    if moment.is_some() && s.saved_at.is_none() {
        unknown.push("saved_at (a time like 2026-12-13T01:36:38Z wanted)".into());
    }
    Ok((s, unknown))
}

/// The header the book shows: copies of other fields.
fn header(s: &mut Save, f: &Fields) -> Result<(), String> {
    for (copy, of) in [
        ("world", "location.world"),
        ("stage", "location.stage"),
        ("hp", "character.hp"),
        ("hp_max", "character.hp_max"),
        ("mana", "character.mana"),
        ("mana_max", "character.mana_max"),
        ("play_time", "play_time"),
    ] {
        let v = s.get(&f[of]);
        s.set(&f[&format!("header.{copy}")], &v)?;
    }
    let crystals = (0..5).fold(0, |n, i| {
        n | i64::from(int(s, f, &format!("items[{}]", 52 + i)) != 0) << i
    });
    s.set(&f["header.crystals"], &Value::Int(crystals))
}

type Set<'a> = dyn FnMut(&mut Save, &str, &str, Option<Json>, i64) -> Result<(), String> + 'a;

fn import_level(
    s: &mut Save,
    doc: &mut Document,
    set: &mut Set,
    slot: usize,
    name: &str,
) -> Result<(), String> {
    let p = format!("levels.{name}");
    let own = format!("slots[{slot}]");
    let r = schema::SLOTS + slot * schema::SLOT_SIZE;
    // A list of numbers below `most`.
    let list = |doc: &mut Document, path: &str, most: usize| -> Result<Vec<usize>, String> {
        let Some(v) = doc.get(path) else {
            return Ok(Vec::new());
        };
        v.as_array()
            .and_then(|l| {
                l.iter()
                    .map(|x| x.as_u64().map(|n| n as usize).filter(|&n| n < most))
                    .collect()
            })
            .ok_or_else(|| format!("{path}: a list of numbers below {most} wanted"))
    };
    let spawn = format!("{p}.spawn_point");
    let v = doc.get(&spawn);
    set(s, &format!("{own}.return_pos"), &spawn, v, -1)?;
    let map = list(doc, &format!("{p}.map_sections_revealed"), 64)?;
    let map = map.into_iter().fold(0u64, |n, b| n | 1 << b);
    let markers = list(doc, &format!("{p}.map_markers_shown"), 32)?;
    let markers = markers.into_iter().fold(0u32, |n, b| n | 1 << b);
    let mut record = [0u8; schema::SLOT_SIZE];
    record[0x80..0x88].copy_from_slice(&map.to_le_bytes());
    record[0x88..0x8c].copy_from_slice(&markers.to_le_bytes());
    let mut first = 0;
    for (g, (group, bits)) in GROUPS.iter().enumerate() {
        let path = format!("{p}.{group}.count");
        let n = doc.get(&path).map_or(Ok(0), |v| number(Label::None, &v));
        let n = n.map_err(|e| format!("{path}: {e}"))? as usize;
        if first + n * bits.len() > 256 || n * bits.len() > 255 {
            return Err(format!(
                "{path}: {n} are too many (256 bits for all groups)"
            ));
        }
        record[0x8c + g] = (n * bits.len()) as u8;
        for (k, bit) in bits.iter().enumerate() {
            for i in list(doc, &format!("{p}.{group}.{bit}"), n)? {
                let b = first + bits.len() * i + k;
                record[LEVEL_BITS + b / 8] |= 1 << (b % 8);
            }
        }
        first += n * bits.len();
    }
    for i in list(doc, &format!("{p}.containers_there"), CRATES)? {
        record[0xb5 + 2 * i] = 1;
    }
    for i in 0..CRATES {
        for (k, a) in ["x", "z"].iter().enumerate() {
            let path = format!("{p}.crates_at_tiles.{i}.{a}");
            if let Some(v) = doc.get(&path) {
                record[0xb5 + 2 * i + k] = number(Label::None, &v)
                    .ok()
                    .and_then(|n| u8::try_from(n).ok())
                    .ok_or_else(|| format!("{path}: 0 to 255 wanted"))?;
            }
        }
    }
    let kept = s.bytes()[r + 0x138..r + 0x13c].to_vec();
    record[0x138..0x13c].copy_from_slice(&kept);
    s.put(r, &record);
    for i in 0..16 {
        let q = format!("{p}.platforms.{i}");
        for (key, path) in PLATFORM {
            let name = format!("{q}.{key}");
            let v = doc.get(&name);
            set(s, &format!("{own}.platform[{i}].{path}"), &name, v, 0)?;
        }
        let mut nibble = |key: &str| -> Result<i64, String> {
            let path = format!("{q}.{key}");
            match doc.get(&path) {
                None => Ok(0),
                Some(v) => number(Label::None, &v)
                    .ok()
                    .filter(|n| (0..16).contains(n))
                    .ok_or_else(|| format!("{path}: 0 to 15 wanted")),
            }
        };
        let v = nibble("path")? | nibble("stop_code")? << 4;
        s.put(r + 8 * i + 7, &[v as u8]);
    }
    for i in 0..20 {
        let path = format!("{p}.chalk_marks[{i}]");
        let v = doc.get(&path);
        set(s, &format!("{own}.chalk[{i}]"), &path, v, -1)?;
    }
    Ok(())
}

// --- Base64 ---------------------------------------------------------------------------------------

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = c.iter().fold(0u32, |n, &b| n << 8 | u32::from(b)) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i <= c.len() {
                char::from(DIGITS[(n >> (18 - 6 * i) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

fn unbase64(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut n, mut bits) = (0u32, 0);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        if c == b'=' {
            break;
        }
        let d = DIGITS.iter().position(|&x| x == c).ok_or("not base64")?;
        n = n << 6 | d as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A saved game of `world` with something else in every field: what the game can have there.
    fn full(world: u8, seed: u64) -> Save {
        let mut seed = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut random = move |n: i64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 16) as i64 % n
        };
        let mut s = Save::zeroed();
        let f = fields(&s);
        s.set(&f["location.world"], &Value::Int(world.into()))
            .unwrap();
        s.set(&f["location.stage"], &Value::Int(1 + random(8)))
            .unwrap();
        let mut all = schema::fields_for(Some(&s));
        all.retain(|f| !f.path.starts_with("location.") && !f.path.starts_with("header."));
        for f in &all {
            let n = match f.label {
                Label::Unused | Label::Derived => continue,
                Label::YesNo => random(2),
                Label::Item => random(164) - 1,
                Label::Ring(_, len) => random(len as i64 + 1),
                Label::Flags(names) => (0..names.len())
                    .filter(|&b| !names[b].is_empty())
                    .fold(0, |n, b| n | random(2) << b),
                Label::Enum(names) => names[random(names.len() as i64) as usize].0,
                Label::ShopItem => random(106) - 33,
                Label::Packed => random(1 << 30),
                Label::Bits(len) => random(1 << len),
                _ => match f.ty {
                    Ty::Bytes(_) => continue,
                    Ty::U8 | Ty::Bit(_) => random(256),
                    Ty::I8 => random(256) - 128,
                    Ty::U16 => random(1 << 16),
                    Ty::I16 => random(1 << 16) - (1 << 15),
                    Ty::U32 => random(1 << 32),
                    Ty::I32 => random(1 << 32) - (1 << 31),
                },
            };
            s.set(f, &Value::Int(n)).unwrap();
        }
        let px: Vec<u8> = (0..picture::LEN).map(|_| random(256) as u8).collect();
        s.put(0x14, &px);
        // What has rules of its own.
        let f = fields(&s);
        let set = |s: &mut Save, path: &str, n: i64| s.set(&f[path], &Value::Int(n)).unwrap();
        for i in 163..256 {
            set(&mut s, &format!("items[{i}]"), 0);
        }
        for i in 0..16 {
            let used = i < 11;
            let key = if used {
                format!("QUEST_{i}")
            } else {
                String::new()
            };
            let mut key = key.into_bytes();
            key.resize(15, 0);
            s.set(&f[&format!("quests[{i}].key")], &Value::Bytes(key))
                .unwrap();
            if !used {
                set(&mut s, &format!("quests[{i}].flags"), 0);
                set(&mut s, &format!("enemies[{i}].creature"), -2);
                set(&mut s, &format!("enemies[{i}].hp"), 0);
                set(&mut s, &format!("enemies[{i}].pos"), 0);
            }
        }
        set(&mut s, "quest_count", 11);
        for i in 1..4 {
            set(&mut s, &format!("cheats[{i}]"), 0);
        }
        // Every second level kept.
        set(&mut s, "levels.mask", 0x15_5555);
        for slot in 0..schema::SLOT_COUNT {
            let r = schema::SLOTS + slot * schema::SLOT_SIZE;
            if slot % 2 == 1 {
                s.put(r, &[0; schema::SLOT_SIZE]);
                continue;
            }
            let counts = [40, 7, 60, 2 * 30, 9, 12, 3, 20, 31];
            s.put(r + 0x8c, &counts);
            let bits: usize = counts.iter().map(|&n| usize::from(n)).sum();
            let mut b: Vec<u8> = (0..32).map(|_| random(256) as u8).collect();
            for i in bits..256 {
                b[i / 8] &= !(1 << (i % 8));
            }
            s.put(r + LEVEL_BITS, &b);
        }
        if world == 5 {
            for d in ["drill_a", "drill_b"] {
                let n = int(&s, f, &format!("world.{d}.shaking_phase"));
                set(&mut s, &format!("world.{d}.shaking_phase_copy"), n);
            }
        }
        set(&mut s, "header.picture_width", 160);
        set(&mut s, "header.picture_height", 120);
        header(&mut s, f).unwrap();
        s.saved_at = Some(random(1 << 32));
        s
    }

    fn differences(a: &Save, b: &Save) -> Vec<String> {
        crate::diff(&schema::fields_for(Some(a)), a, b)
            .into_iter()
            .map(|(f, x, y)| format!("{}: {x} -> {y}", f.path))
            .collect()
    }

    /// Whatever the game can keep comes back, in every world.
    #[test]
    fn nothing_is_lost() {
        for world in 1..=8 {
            for seed in 1..=6 {
                let s = full(world, seed);
                let (back, unknown) = import(&export(&s)).unwrap();
                assert_eq!(
                    differences(&s, &back),
                    Vec::<String>::new(),
                    "world {world}"
                );
                assert!(back == s, "world {world}");
                assert_eq!(unknown, Vec::<String>::new());
            }
        }
    }

    /// Free places, levels not kept and an empty log are none, not zeros.
    #[test]
    fn an_empty_game_stays_one() {
        for world in 1..=8 {
            let text = format!(
                "{{\"format\": \"{FORMAT}\", \"version\": 1, \"location\": {{\"world\": \"{}\"}}}}",
                items::WORLDS[world]
            );
            let (s, unknown) = import(&text).unwrap();
            assert!(unknown.is_empty());
            let f = fields(&s);
            assert_eq!(int(&s, f, "bag[0]"), -1);
            assert_eq!(int(&s, f, "player.spawn_x"), -1);
            assert_eq!(int(&s, f, "enemies[15].creature"), -2);
            assert_eq!(int(&s, f, "levels.mask"), 0);
            let (back, _) = import(&export(&s)).unwrap();
            assert!(back == s, "world {world}");
        }
    }

    /// Every name says something: no padding, no numbers of bits or offsets, no "unused".
    #[test]
    fn the_names_are_readable() {
        fn walk(v: &Json, path: &str, out: &mut Vec<String>) {
            match v {
                Json::Object(o) => {
                    for (k, v) in o {
                        out.push(format!("{path}.{k}"));
                        walk(v, &format!("{path}.{k}"), out);
                    }
                }
                Json::Array(l) => l.iter().for_each(|v| walk(v, path, out)),
                _ => {}
            }
        }
        for world in 1..=8 {
            let v: Json = serde_json::from_str(&export(&full(world, 3))).unwrap();
            let mut names = Vec::new();
            walk(&v, "", &mut names);
            for path in names {
                let name = path.rsplit('.').next().unwrap();
                let numbered = [".people.", ".platforms.", ".crates_at_tiles."]
                    .iter()
                    .any(|p| path.contains(p));
                let plain = name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
                assert!(plain, "{path}");
                assert!(
                    numbered || name.starts_with(|c: char| c.is_ascii_lowercase()),
                    "{path}"
                );
                for bad in ["unused", "unknown", "pad", "raw", "beyond", "flags", "copy"] {
                    assert!(!name.split('_').any(|w| w == bad), "{path}");
                }
                let bit = name.strip_prefix("bit").or(name.strip_prefix('b'));
                assert!(
                    !bit.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())),
                    "{path}"
                );
            }
        }
    }

    /// Every field the schema has is in the JSON, or tells nothing.
    #[test]
    fn every_field_is_there() {
        for world in 1..=8 {
            let s = full(world, 7);
            let text = export(&s);
            for f in schema::fields_for(Some(&s)) {
                let silent = matches!(f.label, Label::Unused | Label::Derived)
                    || f.path.starts_with("header.")
                    || f.path.contains(".count.")
                    || f.path == "quest_count"
                    || (163..256).any(|i| f.path == format!("items[{i}]"))
                    || (1..4).any(|i| f.path == format!("cheats[{i}]"))
                    || (11..16).any(|i| {
                        f.path.starts_with(&format!("enemies[{i}]"))
                            || f.path.starts_with(&format!("quests[{i}]"))
                    })
                    // One level and one world are enough for what all have alike.
                    || f.path.starts_with("slots[") && !f.path.starts_with("slots[0]")
                    || world > 1 && !f.path.starts_with("world.")
                    // And the first few and the last where there are many.
                    || (3..162).any(|i| f.path.contains(&format!("[{i}]")));
                if silent {
                    continue;
                }
                // Another value there makes another file, and comes back.
                let mut t = s.clone();
                let other = match (f.ty, s.get(&f)) {
                    (Ty::Bytes(_), Value::Bytes(mut b)) => {
                        b[0] ^= 1;
                        Value::Bytes(b)
                    }
                    (_, Value::Int(n)) => Value::Int(n ^ 1),
                    _ => unreachable!(),
                };
                let flag = match f.label {
                    Label::Flags(names) => names.iter().position(|n| !n.is_empty()),
                    _ => Some(0),
                };
                let other = match (other, flag) {
                    (Value::Int(n), Some(b)) => Value::Int((n ^ 1) ^ 1 << b),
                    (v, _) => v,
                };
                if t.set(&f, &other).is_err() || f.path.starts_with("location.world") {
                    continue;
                }
                let changed = export(&t);
                assert_ne!(changed, text, "world {world}: {}", f.path);
                let (back, _) = import(&changed).unwrap_or_else(|e| panic!("{}: {e}", f.path));
                assert_eq!(back.get(&f), other, "world {world}: {}", f.path);
            }
        }
    }

    #[test]
    fn mistakes_are_told() {
        let text = export(&full(1, 5));
        let with = |from: &str, to: &str| {
            assert!(text.contains(from), "{from}");
            import(&text.replacen(from, to, 1))
        };
        assert!(with("\"version\": 1", "\"version\": 2").is_err());
        assert!(with("\"dreamertown\"", "\"atlantis\"").is_err());
        assert!(with("\"dreamertown_by_day\": {", "\"moon\": {").is_err());
        let (_, unknown) = with("\"hit_points\"", "\"hitpoints\"").unwrap();
        assert_eq!(unknown, ["hero.hitpoints"]);
        // Not a reason to lose the game.
        let moment = time::iso(full(1, 5).saved_at.unwrap());
        let (s, unknown) = with(&moment, "yesterday").unwrap();
        assert_eq!((s.saved_at, unknown.len()), (None, 1));
        assert!(import("{}").is_err());
        assert!(import(&text[..text.len() / 2]).is_err());
    }

    #[test]
    fn base64_is_the_usual() {
        for (data, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(data.as_bytes()), text);
            assert_eq!(unbase64(text).unwrap(), data.as_bytes());
        }
        assert!(unbase64("a*b=").is_err());
    }
}
