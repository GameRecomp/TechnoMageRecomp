// SPDX-License-Identifier: MIT
//! A GOG installer or a zip of an installed copy (the Saga) as the converter reads it, from any
//! reader (in a browser: the chosen file in pieces): which game it holds, its lifted programs, and
//! its files, streamed to a sink.

use std::collections::BTreeMap;

use rc_manifest::Manifest;
use rc_media::{Archive, Entry, ReadSeek, Sink};
use std::io::Read as _;

use crate::Error;
use crate::lift::Program;

/// The file the runtime reads the installer's registry entries from (advapi32).
pub const REGISTRY_FILE: &str = "registry-install.txt";
/// The file that names the release (its variant id: "cd-de", "pl"), for the runtime's language
/// and code page.
pub const VARIANT_FILE: &str = "recomp-variant.txt";
/// In a package of every language ([`Multi`]): the languages, a line each, the one a new player
/// starts in first; the others' own files are below `lang/<language>/`.
pub const LANGUAGES_FILE: &str = "recomp-languages.txt";
/// Where a language's own files are in a package of every language.
pub fn language_dir(language: &str) -> String {
    format!("lang/{language}/")
}

pub struct Install {
    pub installer: Box<dyn Archive>,
    pub manifest: Manifest,
    pub variant: String,
    /// The manifest's binaries found in the installer, by lower-case name.
    binaries: BTreeMap<String, Vec<u8>>,
    registry: String,
    /// Supplements given so far ([`Install::supply`]): their archives and the paths taken.
    supplements: Vec<(Box<dyn Archive>, Vec<String>)>,
    /// The CD's own files ([`Install::add_cd`]): the folders the game reads from the disc.
    cd: Option<(rc_media::iso::Iso, Vec<String>, String)>,
}

/// Prefixes every path (the CD's files go to `cd/`).
struct Prefixed<'a>(&'a mut dyn Sink, &'a str);

impl Sink for Prefixed<'_> {
    fn dir(&mut self, _: &str) -> rc_media::Result<()> {
        Ok(())
    }
    fn begin(&mut self, path: &str, size: u64) -> rc_media::Result<()> {
        self.0.begin(&format!("{}{path}", self.1), size)
    }
    fn write(&mut self, data: &[u8]) -> rc_media::Result<()> {
        self.0.write(data)
    }
    fn end(&mut self) -> rc_media::Result<()> {
        self.0.end()
    }
}

/// Collects selected files in memory.
struct MemSink<'a> {
    files: &'a mut BTreeMap<String, Vec<u8>>,
    current: String,
}

impl Sink for MemSink<'_> {
    fn dir(&mut self, _: &str) -> rc_media::Result<()> {
        Ok(())
    }
    fn begin(&mut self, path: &str, size: u64) -> rc_media::Result<()> {
        self.current = path.to_ascii_lowercase();
        self.files
            .insert(self.current.clone(), Vec::with_capacity(size as usize));
        Ok(())
    }
    fn write(&mut self, data: &[u8]) -> rc_media::Result<()> {
        if let Some(f) = self.files.get_mut(&self.current) {
            f.extend_from_slice(data);
        }
        Ok(())
    }
    fn end(&mut self) -> rc_media::Result<()> {
        Ok(())
    }
}

impl Install {
    /// Read the installer (or zip) and identify its game: the manifests' binaries are unpacked into
    /// memory and hashed.
    pub fn open(reader: Box<dyn ReadSeek>, ms: &[Manifest]) -> Result<Install, Error> {
        Self::open_with(reader, Vec::new(), ms)
    }

    /// [`Install::open`] for an installer whose data is in external slices (`setup_….exe` and
    /// its `-1.bin`, …), given in slice order.
    pub fn open_with(
        reader: Box<dyn ReadSeek>,
        slices: Vec<Box<dyn ReadSeek>>,
        ms: &[Manifest],
    ) -> Result<Install, Error> {
        let (_, mut installer) =
            rc_media::open_readers(reader, slices).map_err(|e| e.to_string())?;
        let names: std::collections::BTreeSet<String> = ms
            .iter()
            .flat_map(|m| m.binaries.iter().map(|b| b.name.to_ascii_lowercase()))
            .collect();
        let mut binaries = BTreeMap::new();
        let select = |e: &Entry| names.contains(&e.path.to_ascii_lowercase());
        installer
            .extract_to(
                &mut MemSink {
                    files: &mut binaries,
                    current: String::new(),
                },
                &select,
            )
            .map_err(|e| e.to_string())?;
        let (m, variant) = crate::lift::identify(ms, &mut |name| {
            binaries.get(&name.to_ascii_lowercase()).cloned()
        })
        .ok_or("this installer holds none of the games the converter knows")?;
        let registry = rc_media::registry_file(installer.registry());
        Ok(Install {
            manifest: m.clone(),
            variant,
            installer,
            binaries,
            registry,
            supplements: Vec::new(),
            cd: None,
        })
    }

    /// The variant's language (`de`, `en`).
    pub fn language(&self) -> &str {
        self.variant_entry().map_or("", |v| v.language.as_str())
    }

    /// The variant's manifest entry.
    fn variant_entry(&self) -> Option<&rc_manifest::Variant> {
        self.manifest.variants.iter().find(|v| v.id == self.variant)
    }

    /// The supplements (the caller downloads their media and hands the readers to
    /// [`Install::supply`], by the supplement's place here; an optional one may be left out).
    pub fn supplements_needed(&self) -> Vec<rc_manifest::Supplement> {
        self.variant_entry()
            .map(|v| v.supplements.clone())
            .unwrap_or_default()
    }

    /// Paths (lower case) a supplement provides instead of the medium.
    fn supplied(&self) -> Vec<String> {
        self.variant_entry()
            .map(|v| {
                v.supplements
                    .iter()
                    .flat_map(|s| s.files.iter().map(|f| f.path.to_ascii_lowercase()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Supplement `index`'s media, in the manifest's order: its files replace or add to the
    /// medium's, and a binary among them is the one lifted.
    pub fn supply(
        &mut self,
        index: usize,
        mut readers: Vec<Box<dyn ReadSeek>>,
    ) -> Result<(), Error> {
        let Some(sup) = self
            .variant_entry()
            .and_then(|v| v.supplements.get(index))
            .cloned()
        else {
            return Err(format!("no supplement {index}"));
        };
        if readers.is_empty() {
            return Err("a supplement needs its media".into());
        }
        let mut ar: Box<dyn Archive> = if sup.media[0].kind == rc_manifest::MediaKind::Iscab {
            let mut hdr = Vec::new();
            readers[0]
                .read_to_end(&mut hdr)
                .map_err(|e| e.to_string())?;
            let vols = readers.drain(1..).map(Some).collect();
            Box::new(rc_media::iscab::Cabinet::open_volumes(&hdr, vols).map_err(|e| e.to_string())?)
        } else if sup.media[0].kind == rc_manifest::MediaKind::File {
            let path = &sup.files.first().ok_or("a supplement without a file")?.path;
            let file = rc_media::single::Single::new(path, readers.remove(0));
            Box::new(file.map_err(|e| e.to_string())?)
        } else {
            let first = readers.remove(0);
            rc_media::open_readers(first, readers)
                .map_err(|e| e.to_string())?
                .1
        };
        let paths: Vec<String> = sup
            .files
            .iter()
            .map(|f| f.path.to_ascii_lowercase())
            .collect();
        // Binaries among them (the English variant's executable) go to the lifter.
        let names: std::collections::BTreeSet<String> = self
            .manifest
            .binaries
            .iter()
            .map(|b| b.name.to_ascii_lowercase())
            .collect();
        let mut found = BTreeMap::new();
        let select = |e: &Entry| {
            let p = e.path.to_ascii_lowercase();
            paths.contains(&p) && names.contains(&p)
        };
        ar.extract_to(
            &mut MemSink {
                files: &mut found,
                current: String::new(),
            },
            &select,
        )
        .map_err(|e| e.to_string())?;
        for (name, data) in found {
            let want = sup
                .files
                .iter()
                .find(|f| f.path.eq_ignore_ascii_case(&name));
            if want.is_some_and(|f| rc_manifest::sha256_hex(&data) != f.sha256) {
                return Err(format!(
                    "{name}: the supplied file differs from the manifest's"
                ));
            }
            self.binaries.insert(name, data);
        }
        self.supplements.push((ar, paths));
        Ok(())
    }

    /// The CD image itself (the medium again, read as ISO 9660): the folders the game reads from
    /// its disc (`cd_dirs`) go to `cd/`, with the disc's label.
    pub fn add_cd(&mut self, reader: Box<dyn ReadSeek>) -> Result<(), Error> {
        let dirs = self
            .variant_entry()
            .map(|v| v.cd_dirs.clone())
            .unwrap_or_default();
        if dirs.is_empty() {
            return Ok(());
        }
        let iso = rc_media::open_cd_files(reader).map_err(|e| e.to_string())?;
        let label = iso.volume_id().to_string();
        self.cd = Some((iso, dirs, label));
        Ok(())
    }

    fn in_cd_dirs(dirs: &[String], path: &str) -> bool {
        let top = path.split('/').next().unwrap_or("");
        dirs.iter().any(|d| d.eq_ignore_ascii_case(top))
    }

    /// The game's lifted programs (the main one first).
    pub fn programs(&self, ms: &[Manifest]) -> Result<Vec<Program>, Error> {
        let (_, _, mut progs) = crate::lift::lift_install(ms, &mut |name| {
            self.binaries.get(&name.to_ascii_lowercase()).cloned()
        })?;
        let main = self
            .manifest
            .binaries
            .iter()
            .find(|b| {
                matches!(b.role, rc_manifest::Role::Main) && b.variants.contains(&self.variant)
            })
            .map(|b| b.name.to_ascii_lowercase());
        progs.sort_by_key(|p| Some(p.exe.to_ascii_lowercase()) != main);
        Ok(progs)
    }

    /// The game's directories and files (path, size) as [`Install::files`] writes them.
    pub fn plan(&self) -> (Vec<String>, Vec<(String, u64)>) {
        let dirs = self.dirs();
        let mut files = self.data_files();
        if let Some((_, _, label)) = &self.cd {
            files.push(("cd/volume-label.txt".into(), label.len() as u64 + 1));
        }
        if !self.registry.is_empty() {
            files.push((REGISTRY_FILE.into(), self.registry.len() as u64));
        }
        files.push((VARIANT_FILE.into(), self.variant.len() as u64));
        (dirs, files)
    }

    /// The files of the installer, the supplements and the CD (below `cd/`), with their sizes.
    fn data_files(&self) -> Vec<(String, u64)> {
        let supplied = self.supplied();
        let mut files: Vec<(String, u64)> = self
            .installer
            .entries()
            .iter()
            .filter(|e| !supplied.contains(&e.path.to_ascii_lowercase()))
            .map(|e| (e.path.clone(), e.size))
            .collect();
        for (ar, paths) in &self.supplements {
            files.extend(
                ar.entries()
                    .iter()
                    .filter(|e| paths.contains(&e.path.to_ascii_lowercase()))
                    .map(|e| (e.path.clone(), e.size)),
            );
        }
        if let Some((iso, cd_dirs, _)) = &self.cd {
            files.extend(
                iso.entries()
                    .iter()
                    .filter(|e| Self::in_cd_dirs(cd_dirs, &e.path))
                    .map(|e| (format!("cd/{}", e.path), e.size)),
            );
        }
        files
    }

    /// Of [`Install::data_files`], those `keep` takes (given the path in lower case).
    fn data_files_kept(&self, keep: &dyn Fn(&str) -> bool) -> Vec<(String, u64)> {
        self.data_files()
            .into_iter()
            .filter(|(p, _)| keep(&p.to_ascii_lowercase()))
            .collect()
    }

    /// The files `keep` takes (given the path in lower case, as [`Install::plan`] lists it) into
    /// `sink` below `prefix`, without directories: the parts a package of every language takes
    /// from a language's medium.
    fn files_kept(
        &mut self,
        sink: &mut dyn Sink,
        prefix: &str,
        keep: &dyn Fn(&str) -> bool,
    ) -> Result<(), Error> {
        let err = |e: rc_media::Error| e.to_string();
        let supplied = self.supplied();
        self.installer
            .extract_to(&mut Prefixed(sink, prefix), &|e| {
                let p = e.path.to_ascii_lowercase();
                !supplied.contains(&p) && keep(&p)
            })
            .map_err(err)?;
        for (ar, paths) in &mut self.supplements {
            let paths = paths.clone();
            ar.extract_to(&mut Prefixed(sink, prefix), &|e| {
                let p = e.path.to_ascii_lowercase();
                paths.contains(&p) && keep(&p)
            })
            .map_err(err)?;
        }
        if let Some((iso, cd_dirs, _)) = &mut self.cd {
            let dirs = cd_dirs.clone();
            let cd_prefix = format!("{prefix}cd/");
            iso.extract_to(&mut Prefixed(sink, &cd_prefix), &|e| {
                Self::in_cd_dirs(&dirs, &e.path)
                    && keep(&format!("cd/{}", e.path.to_ascii_lowercase()))
            })
            .map_err(err)?;
        }
        Ok(())
    }

    /// Every directory the files need, and those the installer creates.
    fn dirs(&self) -> Vec<String> {
        let mut dirs: std::collections::BTreeSet<String> =
            self.installer.directories().iter().cloned().collect();
        let mut add = |path: &str| {
            let mut p = path;
            while let Some(cut) = p.rfind('/') {
                p = &p[..cut];
                dirs.insert(p.to_string());
            }
        };
        for e in self.installer.entries() {
            add(&e.path);
        }
        for (ar, paths) in &self.supplements {
            for e in ar
                .entries()
                .iter()
                .filter(|e| paths.contains(&e.path.to_ascii_lowercase()))
            {
                add(&e.path);
            }
        }
        if let Some((iso, cd_dirs, _)) = &self.cd {
            for e in iso
                .entries()
                .iter()
                .filter(|e| Self::in_cd_dirs(cd_dirs, &e.path))
            {
                add(&format!("cd/{}", e.path));
            }
            add("cd/x");
        }
        dirs.into_iter().collect()
    }

    /// The game's files into `sink`: the directories, the installer's files, then the registry
    /// entries the runtime reads (`registry-install.txt`) and the release's name
    /// (`recomp-variant.txt`).
    pub fn files(&mut self, sink: &mut dyn Sink) -> Result<(), Error> {
        let err = |e: rc_media::Error| e.to_string();
        for d in self.dirs() {
            sink.dir(&d).map_err(err)?;
        }
        let supplied = self.supplied();
        self.installer
            .extract_to(&mut NoDirs(sink), &|e| {
                !supplied.contains(&e.path.to_ascii_lowercase())
            })
            .map_err(err)?;
        for (ar, paths) in &mut self.supplements {
            let paths = paths.clone();
            ar.extract_to(&mut NoDirs(sink), &|e| {
                paths.contains(&e.path.to_ascii_lowercase())
            })
            .map_err(err)?;
        }
        if let Some((iso, cd_dirs, label)) = &mut self.cd {
            let dirs = cd_dirs.clone();
            iso.extract_to(&mut Prefixed(sink, "cd/"), &|e| {
                Self::in_cd_dirs(&dirs, &e.path)
            })
            .map_err(err)?;
            let text = format!("{label}\n");
            sink.begin("cd/volume-label.txt", text.len() as u64)
                .map_err(err)?;
            sink.write(text.as_bytes()).map_err(err)?;
            sink.end().map_err(err)?;
        }
        if !self.registry.is_empty() {
            sink.begin(REGISTRY_FILE, self.registry.len() as u64)
                .map_err(err)?;
            sink.write(self.registry.as_bytes()).map_err(err)?;
            sink.end().map_err(err)?;
        }
        sink.begin(VARIANT_FILE, self.variant.len() as u64)
            .map_err(err)?;
        sink.write(self.variant.as_bytes()).map_err(err)?;
        sink.end().map_err(err)?;
        Ok(())
    }
}

/// Languages of a game in one package (the manifest's `[multilang]`): the base variant's install
/// whole, of each other language's install the files the manifest lists for it, and the files of
/// a language converted from another medium ([`crate::converted`]), below
/// [`language_dir`], with [`LANGUAGES_FILE`] naming the languages, the one to start in first.
pub struct Multi {
    pub base: Install,
    /// The other languages: the language, its install and its files (lower case), the
    /// manifest's order.
    others: Vec<(String, Install, Vec<String>)>,
    /// Languages converted from another medium.
    converted: Vec<crate::converted::Converted>,
    languages: String,
}

impl Multi {
    /// Every language given, of those the manifest's `[multilang]` names, in any order: the base
    /// one's install (with its supplements and CD folders given) and any of the others' (with
    /// their CD folders), the converted ones apart. The package starts in `default` (one of
    /// them; the base's language if `None`).
    pub fn new(
        installs: Vec<Install>,
        converted: Vec<crate::converted::Converted>,
        default: Option<&str>,
    ) -> Result<Multi, Error> {
        let mut installs: Vec<Option<Install>> = installs.into_iter().map(Some).collect();
        let first = installs
            .iter()
            .flatten()
            .next()
            .ok_or("the base release's medium is needed")?;
        let manifest = first.manifest.clone();
        let game = &manifest.game.title;
        let ml = manifest.multilang.as_ref().ok_or_else(|| {
            format!("{game} is not offered with several languages in one package")
        })?;
        let mut take = |id: &str| -> Option<Install> {
            installs
                .iter_mut()
                .find(|i| i.as_ref().is_some_and(|i| i.variant == id))
                .and_then(Option::take)
        };
        let base = take(&ml.base).ok_or_else(|| {
            let v = manifest.variants.iter().find(|v| v.id == ml.base);
            format!(
                "the {} release ({}), which the others run with, is missing",
                v.map_or("?", |v| v.language.as_str()),
                ml.base
            )
        })?;
        let mut others = Vec::new();
        let mut order = vec![base.language().to_string()];
        let mut converted = converted;
        let mut kept = Vec::new();
        for l in &ml.languages {
            if let Some(k) = converted.iter().position(|c| c.variant == l.variant) {
                let c = converted.remove(k);
                if c.base != ml.base {
                    return Err(format!(
                        "{}: runs with {}, not {}",
                        c.variant, c.base, ml.base
                    ));
                }
                order.push(c.language.clone());
                kept.push(c);
                continue;
            }
            let Some(inst) = take(&l.variant) else {
                continue;
            };
            let files: Vec<String> = l.files.iter().map(|f| f.to_ascii_lowercase()).collect();
            let have: std::collections::BTreeSet<String> = inst
                .data_files()
                .into_iter()
                .map(|(p, _)| p.to_ascii_lowercase())
                .collect();
            if let Some(f) = files.iter().find(|f| !have.contains(*f)) {
                return Err(format!("{}: no {f} in its medium", inst.variant));
            }
            order.push(inst.language().to_string());
            others.push((inst.language().to_string(), inst, files));
        }
        if let Some(extra) = installs.iter().flatten().next() {
            return Err(format!(
                "{} ({}): given twice, or not one of the languages",
                extra.variant,
                extra.language()
            ));
        }
        if let Some(extra) = converted.first() {
            return Err(format!("{}: not one of the languages", extra.variant));
        }
        if let Some(d) = default {
            let k = order
                .iter()
                .position(|l| l == d)
                .ok_or_else(|| format!("{d}: not among the languages given"))?;
            let l = order.remove(k);
            order.insert(0, l);
        }
        let languages = order.iter().map(|l| format!("{l}\n")).collect();
        Ok(Multi {
            base,
            others,
            converted: kept,
            languages,
        })
    }

    /// The languages, the one the package starts in first.
    pub fn languages(&self) -> Vec<&str> {
        self.languages.lines().collect()
    }

    /// The directories and files (path, size) [`Multi::files`] writes.
    pub fn plan(&self) -> (Vec<String>, Vec<(String, u64)>) {
        let (mut dirs, mut files) = self.base.plan();
        for (lang, inst, own) in &self.others {
            let prefix = language_dir(lang);
            for (p, n) in inst.data_files_kept(&|p| own.iter().any(|f| f == p)) {
                files.push((format!("{prefix}{p}"), n));
            }
        }
        for c in &self.converted {
            let prefix = language_dir(&c.language);
            for (p, data) in &c.files {
                files.push((format!("{prefix}{p}"), data.len() as u64));
            }
        }
        let mut all: std::collections::BTreeSet<String> = dirs.drain(..).collect();
        for (p, _) in &files {
            let mut at = p.as_str();
            while let Some(cut) = at.rfind('/') {
                at = &at[..cut];
                all.insert(at.to_string());
            }
        }
        files.push((LANGUAGES_FILE.into(), self.languages.len() as u64));
        (all.into_iter().collect(), files)
    }

    /// The package's game files into `sink`: the directories, the base install's files, each
    /// language's own, then [`LANGUAGES_FILE`].
    pub fn files(&mut self, sink: &mut dyn Sink) -> Result<(), Error> {
        let err = |e: rc_media::Error| e.to_string();
        let (dirs, _) = self.plan();
        for d in &dirs {
            sink.dir(d).map_err(err)?;
        }
        self.base.files(&mut NoDirs(sink))?;
        for (lang, inst, own) in &mut self.others {
            let own = own.clone();
            inst.files_kept(sink, &language_dir(lang), &|p| own.iter().any(|f| f == p))?;
        }
        for c in &self.converted {
            let prefix = language_dir(&c.language);
            for (p, data) in &c.files {
                sink.begin(&format!("{prefix}{p}"), data.len() as u64)
                    .map_err(err)?;
                sink.write(data).map_err(err)?;
                sink.end().map_err(err)?;
            }
        }
        sink.begin(LANGUAGES_FILE, self.languages.len() as u64)
            .map_err(err)?;
        sink.write(self.languages.as_bytes()).map_err(err)?;
        sink.end().map_err(err)?;
        Ok(())
    }
}

/// A sink that has had its directories already.
struct NoDirs<'a>(&'a mut dyn Sink);

impl Sink for NoDirs<'_> {
    fn dir(&mut self, _: &str) -> rc_media::Result<()> {
        Ok(())
    }
    fn begin(&mut self, path: &str, size: u64) -> rc_media::Result<()> {
        self.0.begin(path, size)
    }
    fn write(&mut self, data: &[u8]) -> rc_media::Result<()> {
        self.0.write(data)
    }
    fn end(&mut self) -> rc_media::Result<()> {
        self.0.end()
    }
}
