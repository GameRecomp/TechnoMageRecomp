// SPDX-License-Identifier: MIT
//! The game's manual, from the main menu: the German cover CD brings it as a PDF; the English one
//! is the PlayStation version's, scanned, which the converter takes from archive.org
//! (docs/TARGETS.md). Shown over the game by `rc_viewer`.

use rc_runtime::cpu::Cpu;
use std::path::PathBuf;

/// The manuals of their own by the game's language; every other language has the English one.
const OWN: [(u32, &str); 1] = [(0, "Handbuch.pdf")];
const ENGLISH: &str = "Manual.pdf";

/// The manual for a language, if the game has one.
pub fn file(language: u32) -> Option<PathBuf> {
    OWN.iter()
        .filter(|(l, _)| *l == language)
        .map(|(_, name)| *name)
        .chain([ENGLISH])
        .find_map(rc_runtime::vfs::host_path)
}

struct Game<'a>(&'a mut Cpu);

impl rc_viewer::Host for Game<'_> {
    fn now(&mut self) -> f64 {
        rc_runtime::clock::ticks_ns() as f64 / 1e6
    }

    fn shown(&mut self) {
        rc_hle::frame_done(self.0);
    }

    fn idle(&mut self) {
        rc_hle::idle(self.0);
    }

    fn always(&self) -> bool {
        rc_runtime::clock::is_virtual() || rc_runtime::host::env("RC_INPUT").is_some()
    }
}

/// Show the manual for a language until the player closes it.
pub fn show(c: &mut Cpu, language: u32, font: &[u8]) {
    let Some(path) = file(language) else {
        return;
    };
    let shown = rc_runtime::host::read(&path)
        .map(|data| rc_viewer::show(data, font, &mut Game(c)))
        .unwrap_or(false);
    if !shown {
        rc_runtime::log!("technomage: {}: not shown", path.display());
    }
}
