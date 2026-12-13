// SPDX-License-Identifier: MIT
//! The saved games as JSON (`Saves/TMN_NN.json`, the form: `technomage_save::json`). The game goes
//! on reading and writing its `Saves\\TMN_NN.TSG`; the file system hands it the bytes it knows and
//! takes them (`vfs::Keeper`). A saved game in the original's form is read as ever; saved again,
//! the JSON takes its place.

use rc_runtime::cpu::{Cpu, EAX};
use rc_runtime::dispatch::call_original;
use rc_runtime::{host, vfs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use technomage_save::{json, Save, SIZE};

/// Saves the game into a slot (the argument): not 0 if it worked.
pub const SAVE_GAME: u32 = 0x0040_253b;

/// Whether the last saved game could not be written.
static FAILED: AtomicBool = AtomicBool::new(false);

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
                Ok(s) => Some(s.bytes().to_vec()),
                Err(e) => {
                    rc_runtime::log!("[saves] {}: {e}", p.display());
                    None
                }
            };
        }
        // The original's: the game checks its size itself.
        host::read(&vfs::host_path(path)?).ok()
    }

    fn write(&self, path: &str, data: &[u8]) {
        if let Err(e) = write(path, data) {
            rc_runtime::log!("[saves] {path}: {e}");
            FAILED.store(true, Ordering::Relaxed);
        }
    }

    fn remove(&self, path: &str) -> bool {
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
    let text = json::export(&Save::from_bytes(data.to_vec())?);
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
    Ok(())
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

        // Saved, it is JSON, and the other one is gone.
        Saves.write(&path, &game(1234));
        assert!(!FAILED.load(Ordering::Relaxed));
        assert!(!tsg.exists());
        let text = std::fs::read_to_string(&json).unwrap();
        assert!(text.contains("\"gold_coins\": 1234"));
        assert!(text.contains("\"mine_level_2_fan_1\": true"));
        assert_eq!(Saves.read(&path), Some(game(1234)));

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
        assert_eq!(Saves.read(&path), None);

        // No place to write: told, not lost in silence.
        std::fs::remove_dir_all(&saves).unwrap();
        std::fs::write(&saves, "no folder").unwrap();
        Saves.write(&path, &game(1));
        assert!(FAILED.swap(false, Ordering::Relaxed));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
