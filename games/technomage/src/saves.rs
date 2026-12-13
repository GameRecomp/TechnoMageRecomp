// SPDX-License-Identifier: MIT
//! The saved games as JSON (`Saves/TMN_NN.json`, the form: `technomage_save::json`). The game goes
//! on reading and writing its `Saves\\TMN_NN.TSG`; the file system hands it the bytes it knows and
//! takes them (`vfs::Keeper`). A saved game in the original's form is read as ever; saved again,
//! the JSON takes its place.

use rc_runtime::cpu::{Cpu, EAX};
use rc_runtime::dispatch::{call_guest, call_original};
use rc_runtime::mem::Mem;
use rc_runtime::{clock, host, vfs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};
use technomage_save::{json, time, Save, SIZE};

/// Saves the game into a slot (the argument): not 0 if it worked.
pub const SAVE_GAME: u32 = 0x0040_253b;

/// Whether the last saved game could not be written.
static FAILED: AtomicBool = AtomicBool::new(false);

/// When the games in the book were saved, by their place (from 1 on), as last read or written.
static SAVED_AT: Mutex<[Option<i64>; PLACES]> = Mutex::new([None; PLACES]);
const PLACES: usize = 100;

fn set_saved_at(path: &str, at: Option<i64>) {
    let place = path[..path.len() - 4].rsplit('_').next();
    if let Some(i) = place.and_then(|n| n.parse::<usize>().ok()) {
        if let Some(s) = SAVED_AT.lock().expect("saved at").get_mut(i) {
            *s = at;
        }
    }
}

struct Saves;

pub fn register() {
    vfs::set_keeper(&Saves);
}

/// The game takes a saved game as saved once its bytes are handed over; what went wrong after
/// that (no room left) it is told here, and it does not say that it saved.
pub fn save_game(c: &mut Cpu) {
    FAILED.store(false, Ordering::Relaxed);
    call_original(c, SAVE_GAME);
    if FAILED.load(Ordering::Relaxed) {
        c.r[EAX] = 0;
    }
}

/// The JSON's path beside the original's.
fn json_path(path: &str) -> String {
    format!("{}.json", &path[..path.len() - 4])
}

/// The saved game in the JSON file `p`, the names in it that mean nothing told in the log.
fn read_json(p: &std::path::Path) -> Result<Save, String> {
    let text = host::read_to_string(p).ok_or("cannot be read")?;
    let (save, unknown) = json::import(&text)?;
    for name in unknown {
        rc_runtime::log!("[saves] {}: {name}: no such name, left out", p.display());
    }
    Ok(save)
}

impl vfs::Keeper for Saves {
    fn keeps(&self, path: &str) -> bool {
        let mut parts = path.rsplit('\\');
        let name = parts.next().unwrap_or("").to_ascii_uppercase();
        let folder = parts.next().unwrap_or("");
        folder.eq_ignore_ascii_case("Saves")
            && name.is_ascii()
            && name.starts_with("TMN_")
            && name.ends_with(".TSG")
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        if let Some(p) = vfs::host_path(&json_path(path)) {
            return match read_json(&p) {
                Ok(s) => {
                    set_saved_at(path, s.saved_at);
                    Some(s.bytes().to_vec())
                }
                Err(e) => {
                    set_saved_at(path, None);
                    rc_runtime::log!("[saves] {}: {e}", p.display());
                    None
                }
            };
        }
        // The original's: the game checks its size itself.
        set_saved_at(path, None);
        host::read(&vfs::host_path(path)?).ok()
    }

    fn write(&self, path: &str, data: &[u8]) {
        if let Err(e) = write(path, data) {
            rc_runtime::log!("[saves] {path}: {e}");
            FAILED.store(true, Ordering::Relaxed);
        }
    }

    fn remove(&self, path: &str) -> bool {
        set_saved_at(path, None);
        // Both: else the older one came back.
        [json_path(path), path.to_owned()]
            .iter()
            .filter_map(|p| vfs::host_path_for_write(p))
            .filter(|p| host::remove_file(p))
            .count()
            > 0
    }
}

fn write(path: &str, data: &[u8]) -> Result<(), String> {
    if data.len() != SIZE {
        return Err(format!("{} bytes, not {SIZE}", data.len()));
    }
    let mut save = Save::from_bytes(data.to_vec())?;
    save.saved_at = Some(clock::unix_time());
    let text = json::export(&save);
    let place = |p: &str| vfs::host_path_for_write(p).ok_or("no place for it");
    let target: PathBuf = place(&json_path(path))?;
    // A file somebody changed and that cannot be read is not written over.
    if host::is_file(&target) && read_json(&target).is_err() {
        host::rename(&target, &target.with_extension("unreadable.json"));
    }
    // Whole or not at all: the old one stays until the new one is there.
    let new = target.with_extension("json.new");
    let how = host::Open {
        write: true,
        create: true,
        truncate: true,
        ..host::Open::default()
    };
    let written = host::File::open(&new, how).and_then(|mut f| {
        f.write_all(text.as_bytes())?;
        f.flush()
    });
    if let Err(e) = written {
        host::remove_file(&new);
        return Err(e.to_string());
    }
    if !host::rename(&new, &target) {
        return Err(format!("{} cannot be written", target.display()));
    }
    let old = place(path)?;
    if host::is_file(&old) {
        host::remove_file(&old);
    }
    set_saved_at(path, save.saved_at);
    Ok(())
}

// --- The book ------------------------------------------------------------------------------------

/// Draws the book's pages: the places on the left, the chosen one's picture and numbers on the
/// right.
pub const BOOK_PAGES: u32 = 0x0044_f320;
/// The book's font, and its places (0x1c bytes each: whether one is used, then its header).
const BOOK_FONT: u32 = 0x0059_db70;
const BOOK_PLACES: u32 = 0x0059_d9d8;
const PLACE_BYTES: u32 = 0x1c;
/// The place chosen (from 0 on).
const PLACE: u32 = 0x0059_dc3c;
/// What a place is being chosen for (1 load, 2 save, 3 delete; 0: it is not), the question whether
/// to really do it, and the message that something did not work (0: none of them).
const CHOOSING: u32 = 0x0059_dc40;
const ASKING: u32 = 0x0059_dc44;
const MESSAGE: u32 = 0x0059_dc50;

/// What is pressed, as the pad's bits: the triangle (Escape in the book) goes back a step in it.
const PAD_BITS: u32 = 0x00ee_93a4;
const TRIANGLE: u32 = 0x10;

/// The touch screen's × or a gamepad's Start was just pressed. The game drops Start while the book is
/// open, so there was no way back with the touch screen.
fn close_pressed() -> bool {
    static HELD: AtomicBool = AtomicBool::new(false);
    let held = crate::controls::close_held();
    !HELD.swap(held, Ordering::Relaxed) && held
}

pub fn book_pages(c: &mut Cpu) {
    let m = c.mem();
    if close_pressed() {
        // From the question to the places, from them to the book's menu; there it ends.
        let deep = [CHOOSING, ASKING, MESSAGE].iter().any(|&a| m.ld32(a) != 0);
        if deep {
            m.st32(PAD_BITS, m.ld32(PAD_BITS) | TRIANGLE);
        } else {
            crate::patches::end_book(m);
        }
        crate::patches::put_pointer_away(m);
    }
    crate::patches::book_is_open(m);
    // The places' names are the first texts drawn, from the first place on.
    TEXTS_TO_ROW.store(m.ld32(PLACE) as i32, Ordering::Relaxed);
    call_original(c, BOOK_PAGES);
    TEXTS_TO_ROW.store(-1, Ordering::Relaxed);
    draw_saved_at(c);
}

/// While the pages are drawn, how many texts come before the chosen place's name (below 0: it is
/// past, or no pages are drawn).
static TEXTS_TO_ROW: AtomicI32 = AtomicI32::new(-1);
/// The clock the chosen entry of a menu changes its colour by, and the game's sines (4096 steps,
/// every other i16).
const MENU_CLOCK: u32 = 0x0059_e294;
const SINES: u32 = 0x0058_6a30;

/// A text about to be drawn (`patches::DRAW_TEXT`, its arguments at `args`): the name of the
/// place chosen in the book in the colour of the entry chosen above it, changing as that does
/// while a place is being chosen. The original tells it by a thin frame alone, and only then.
pub fn colour_row(m: Mem, args: u32) {
    if TEXTS_TO_ROW.load(Ordering::Relaxed) < 0 || TEXTS_TO_ROW.fetch_sub(1, Ordering::Relaxed) != 0
    {
        return;
    }
    let wave = if m.ld32(CHOOSING) != 0 {
        let at = SINES + 4 * (m.ld32(MENU_CLOCK) & 0xfff);
        u32::from((m.ld16(at) as i16).unsigned_abs())
    } else {
        0x800
    };
    // Darker, as the game draws a place that cannot be taken.
    let light = m.ld32(args + 4 * 5) & 0xff;
    for (i, v) in (5..).zip([wave / 128, wave / 64 + 0x40, 0x80]) {
        m.st32(args + 4 * i, v * light / 0x80);
    }
}

/// When the chosen game was saved, under its time, HP and mana (if it is known).
fn draw_saved_at(c: &mut Cpu) {
    let m = c.mem();
    let place = m.ld32(PLACE);
    if place > 9 || m.ld8(BOOK_PLACES + PLACE_BYTES * place) != 1 {
        return;
    }
    let Some(at) = SAVED_AT.lock().expect("saved at")[place as usize + 1] else {
        return;
    };
    // A scripted run draws the same wherever it runs.
    let here = if clock::is_virtual() {
        None
    } else {
        host::local_time(at)
    };
    let [y, mo, d, h, mi, _] = time::civil(at);
    let text = date(
        crate::patches::language(m),
        here.unwrap_or([y, mo, d, h, mi]),
    );
    static BUFFER: OnceLock<u32> = OnceLock::new();
    let buffer = *BUFFER.get_or_init(|| rc_runtime::vm::heap_alloc(m, 64, true));
    put_text(m, buffer, &text);
    // As the lines above it: right-aligned, in thousandths of the width, one line on.
    let w = m.ld32(crate::patches::SCREEN_W);
    call_guest(
        c,
        crate::patches::DRAW_TEXT,
        &[
            m.ld32(BOOK_FONT),
            buffer,
            830 * w / 1000,
            560 * w / 1000,
            0x14,
            0x80,
            0x80,
            0x80,
            0,
            9,
        ],
    );
}

fn put_text(m: Mem, at: u32, text: &str) {
    m.write(at, text.as_bytes());
    m.st8(at + text.len() as u32, 0);
}

/// A moment as one writes it in the game's language (German, English, French, Italian, Spanish,
/// Dutch, Czech).
fn date(language: usize, [y, mo, d, h, mi]: [i32; 5]) -> String {
    let day = match language {
        0 => format!("{d:02}.{mo:02}.{y}"),
        5 => format!("{d:02}-{mo:02}-{y}"),
        6 => format!("{d}. {mo}. {y}"),
        _ => format!("{d:02}/{mo:02}/{y}"),
    };
    format!("{day} {h:02}:{mi:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rc_runtime::vfs::Keeper;
    use technomage_save::{schema, Value};

    fn game(gold: i64) -> Vec<u8> {
        let mut s = Save::zeroed();
        for (path, v) in [
            ("location.world", 5),
            ("items[51]", gold),
            ("world.fans_blown_up", 4),
            ("levels.mask", 1),
        ] {
            let f = schema::fields_for(Some(&s));
            let f = f.iter().find(|f| f.path == path).expect(path);
            s.set(f, &Value::Int(v)).unwrap();
        }
        // As JSON and back: what it says nothing about (the header, free places) as that makes it.
        json::import(&json::export(&s)).unwrap().0.bytes().to_vec()
    }

    #[test]
    fn dates_as_the_languages_write_them() {
        let t = [2026, 3, 7, 9, 5];
        assert_eq!(date(0, t), "07.03.2026 09:05");
        for l in 1..=4 {
            assert_eq!(date(l, t), "07/03/2026 09:05");
        }
        assert_eq!(date(5, t), "07-03-2026 09:05");
        assert_eq!(date(6, t), "7. 3. 2026 09:05");
        // Where this runs: another day at most.
        let here = host::local_time(1_797_125_798).unwrap();
        assert_eq!(here[0], 2026);
        assert!((12..=13).contains(&here[2]) && (0..60).contains(&here[4]));
    }

    /// The game writes and reads its file; on the host there is the JSON.
    #[test]
    fn the_json_takes_the_place_of_the_original() {
        let dir = std::env::temp_dir().join(format!("technomage-saves-{}", std::process::id()));
        let saves = dir.join("user/Saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::create_dir_all(dir.join("game")).unwrap();
        vfs::init(&dir.join("game"), Some(dir.join("user")));
        let path = vfs::absolute("Saves\\TMN_01.TSG");
        let (tsg, json) = (saves.join("TMN_01.TSG"), saves.join("TMN_01.json"));
        assert!(Saves.keeps(&path) && Saves.keeps(&path.to_lowercase()));
        for other in ["Saves\\TMN_01.json", "TechnoMage.ini", "Mov\\TMN_01.TSG"] {
            assert!(!Saves.keeps(&vfs::absolute(other)), "{other}");
        }
        assert_eq!(Saves.read(&path), None);
        assert!(!Saves.remove(&path));

        // The original's is read as it is, and nothing is written for it.
        std::fs::write(&tsg, game(7)).unwrap();
        assert_eq!(Saves.read(&path), Some(game(7)));
        assert!(!json.exists());
        let saved_at = || SAVED_AT.lock().unwrap()[1];
        assert_eq!(saved_at(), None);

        // Saved, it is JSON, and the other one is gone.
        Saves.write(&path, &game(1234));
        assert!(!FAILED.load(Ordering::Relaxed));
        assert!(!tsg.exists());
        let text = std::fs::read_to_string(&json).unwrap();
        assert!(text.contains("\"gold_coins\": 1234"));
        assert!(text.contains("\"mine_level_2_fan_1\": true"));
        let now = saved_at().expect("the time it was saved");
        assert!((clock::unix_time() - now).abs() < 60);
        assert!(text.contains(&format!("\"saved_at\": \"{}\"", time::iso(now))));
        set_saved_at(&path, None);
        assert_eq!(Saves.read(&path), Some(game(1234)));
        assert_eq!(saved_at(), Some(now));

        // With both there the JSON counts.
        std::fs::write(&tsg, game(7)).unwrap();
        assert_eq!(Saves.read(&path), Some(game(1234)));

        // Half a saved game (the game could not write it) leaves what there is.
        Saves.write(&path, &game(5)[..1000]);
        assert!(FAILED.swap(false, Ordering::Relaxed));
        assert_eq!(Saves.read(&path), Some(game(1234)));

        // One that cannot be read is an empty place, and kept aside when that is used again.
        std::fs::write(&json, &text[..text.len() / 2]).unwrap();
        assert_eq!(Saves.read(&path), None);
        Saves.write(&path, &game(9));
        assert_eq!(Saves.read(&path), Some(game(9)));
        let aside = std::fs::read_to_string(saves.join("TMN_01.unreadable.json")).unwrap();
        assert_eq!(aside, text[..text.len() / 2]);

        // Deleted, neither comes back.
        std::fs::write(&tsg, game(7)).unwrap();
        assert!(Saves.remove(&path));
        assert!(!tsg.exists() && !json.exists());
        assert_eq!(saved_at(), None);
        assert_eq!(Saves.read(&path), None);

        // No place to write: told, not lost in silence.
        std::fs::remove_dir_all(&saves).unwrap();
        std::fs::write(&saves, "no folder").unwrap();
        Saves.write(&path, &game(1));
        assert!(FAILED.swap(false, Ordering::Relaxed));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
