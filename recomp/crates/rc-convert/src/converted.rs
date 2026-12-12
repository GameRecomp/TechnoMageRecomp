// SPDX-License-Identifier: MIT
//! A language of a game that has no release of its own for the PC: its own files, made from
//! another medium when that is opened, for a package of several languages (`install::Multi`, below
//! `lang/<language>/`). The program and everything else come from the release the variant names as
//! its base (the manifest's `base`). Two kinds of medium: another system's disc
//! ([`crate::technomage_psx`]) and players' own translation ([`crate::technomage_cs`]).

use rc_media::ReadSeek;

use crate::Error;

/// A language's files for the PC game.
pub struct Converted {
    pub language: String,
    /// The variant (the manifest's) and the release it runs on.
    pub variant: String,
    pub base: String,
    /// The files, as below the install (`Txt/NL/…`, `cd/Spc/…`).
    pub files: Vec<(String, Vec<u8>)>,
}

impl Converted {
    /// Whether the medium in `r` is one of these (not a release's CD image).
    pub fn is_medium(r: &mut dyn ReadSeek) -> bool {
        crate::technomage_psx::is_disc(r) || crate::technomage_cs::is_translation(r)
    }

    /// Open such a medium (a variant of one of the manifests `ms`) and make its files.
    /// `progress(done, total)` hears how far it is.
    pub fn open(
        mut reader: Box<dyn ReadSeek>,
        ms: &[rc_manifest::Manifest],
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Converted, Error> {
        if crate::technomage_cs::is_translation(&mut *reader) {
            crate::technomage_cs::open(reader, ms)
        } else {
            crate::technomage_psx::open(reader, ms, progress)
        }
    }
}
