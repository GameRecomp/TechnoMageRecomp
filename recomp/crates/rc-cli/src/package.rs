// SPDX-License-Identifier: MIT
//! `recomp template` and `recomp package`: packages that run without a compiler (rc-convert), as
//! TropicoRecomp's converter makes them.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use crate::native::{compile, programs};

/// `recomp template --game ID --system SYSTEM --shell PROGRAM [--runtime R --icon I.svg] -o
/// OUT.zip`: with the AppImage runtime and the icon a Linux template makes AppImages, with the
/// game's desktop entry and AppStream metadata from `games/<game>/linux/` ([`linux_files`]).
pub fn template(
    games: &Path,
    game: &str,
    system: &str,
    shell: &Path,
    appimage: Option<(&Path, &Path)>,
    ios_icon: Option<&Path>,
    out: &Path,
) -> Result<ExitCode, String> {
    let read = |p: &Path| fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let bytes = read(shell)?;
    let icons = match ios_icon {
        Some(svg) => ios_icons(&read(svg)?)?,
        None => Vec::new(),
    };
    // The Switch's program links the system libraries statically: their licences go into its
    // package (the RomFS, beside the game's files).
    let mut data = Vec::new();
    if system == "switch" {
        let licences = games.join("../LICENSES/Switch.txt");
        data.push(("LICENSES-Switch.txt".to_string(), read(&licences)?));
    }
    let name = shell
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("--shell needs a file")?;
    let parts = match appimage {
        Some((r, i)) => {
            let svg = read(i)?;
            let png = icon_png(&svg, 256)?;
            Some((read(r)?, svg, png, linux_files(games, game)?))
        }
        None => None,
    };
    let zip = rc_convert::make_template(
        game,
        system,
        name,
        &bytes,
        parts
            .as_ref()
            .map(|(r, svg, png, linux)| rc_convert::AppImageParts {
                runtime: r,
                icon_svg: svg,
                icon_png: Some(png),
                desktop: linux
                    .as_ref()
                    .map(|(id, desktop, metainfo)| rc_convert::DesktopFiles {
                        app_id: id,
                        desktop,
                        metainfo,
                    }),
            }),
        &icons,
        &data,
    )?;
    fs::write(out, zip).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("template    {game} for {system}: {}", out.display());
    Ok(ExitCode::SUCCESS)
}

/// The game's desktop entry and AppStream metadata for Linux: in `<games>/<game>/linux/`, the
/// `<app id>.metainfo.xml` and the `<app id>.desktop` beside it (the app id in reverse DNS, as
/// AppStream wants it). `None` when the game has none.
type LinuxFiles = (String, Vec<u8>, Vec<u8>);

fn linux_files(games: &Path, game: &str) -> Result<Option<LinuxFiles>, String> {
    let dir = games.join(game).join("linux");
    let Ok(list) = fs::read_dir(&dir) else {
        return Ok(None);
    };
    let mut ids: Vec<String> = list
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".metainfo.xml").map(str::to_string))
        .collect();
    ids.sort();
    let [id] = ids.as_slice() else {
        return match ids.len() {
            0 => Ok(None),
            _ => Err(format!("{}: more than one .metainfo.xml", dir.display())),
        };
    };
    let read = |p: std::path::PathBuf| fs::read(&p).map_err(|e| format!("{}: {e}", p.display()));
    let metainfo = read(dir.join(format!("{id}.metainfo.xml")))?;
    let desktop = read(dir.join(format!("{id}.desktop")))?;
    Ok(Some((id.clone(), desktop, metainfo)))
}

/// The icon as a PNG of `px` pixels a side, transparent around it (an AppImage's `.DirIcon`
/// and the hicolor theme's).
fn icon_png(svg: &[u8], px: u32) -> Result<Vec<u8>, String> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default())
        .map_err(|e| format!("the icon: {e}"))?;
    let size = tree.size();
    let mut pixmap = tiny_skia::Pixmap::new(px, px).ok_or("the icon: no pixmap")?;
    let scale = px as f32 / size.width().max(size.height());
    let (tx, ty) = (
        (px as f32 - size.width() * scale) / 2.0,
        (px as f32 - size.height() * scale) / 2.0,
    );
    resvg::render(
        &tree,
        tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, tx, ty),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().map_err(|e| format!("the icon: {e}"))
}

/// The iOS app's icons (`rc_convert::IOS_ICON_SIZES`) from the game's SVG: drawn on a dark
/// square (iOS shows transparency black and rounds the corners itself), the emblem filling most
/// of it.
fn ios_icons(svg: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default())
        .map_err(|e| format!("the icon: {e}"))?;
    let size = tree.size();
    rc_convert::IOS_ICON_SIZES
        .iter()
        .map(|&(name, px)| {
            let mut pixmap =
                tiny_skia::Pixmap::new(px, px).ok_or_else(|| format!("{name}: no pixmap"))?;
            pixmap.fill(tiny_skia::Color::from_rgba8(0x1b, 0x1d, 0x1f, 0xff));
            let scale = px as f32 * 0.86 / size.width().max(size.height());
            let (tx, ty) = (
                (px as f32 - size.width() * scale) / 2.0,
                (px as f32 - size.height() * scale) / 2.0,
            );
            resvg::render(
                &tree,
                tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, tx, ty),
                &mut pixmap.as_mut(),
            );
            let png = pixmap.encode_png().map_err(|e| format!("{name}: {e}"))?;
            Ok((name.to_string(), png))
        })
        .collect()
}

/// `recomp package --template T.zip [-o OUT.zip] INSTALL`: the install's programs compiled for the
/// template's targets, the template, and the install's files, as one zip.
pub fn package(
    games: &Path,
    template: &Path,
    out: Option<&Path>,
    install: &Path,
) -> Result<ExitCode, String> {
    let ms = rc_manifest::load_dir(games).map_err(|e| e.to_string())?;
    let (manifest, variant) = crate::lift::identify_dir(&ms, install)
        .ok_or_else(|| format!("{}: no known executable in it", install.display()))?;
    let id = manifest.game.id.clone();
    let tbytes = fs::read(template).map_err(|e| format!("{}: {e}", template.display()))?;
    let tpl = rc_convert::template(&tbytes)?;
    let files = crate::lift::liftable_in(&ms, install)?;
    let mut blobs = Vec::new();
    for (l, p) in programs(games, &files, &tpl.targets)? {
        let exe = l
            .known
            .as_ref()
            .map_or_else(String::new, |k| k.binary.name.to_ascii_lowercase());
        for &t in &tpl.targets {
            let blob = compile(t, &p)?;
            println!(
                "native      {exe} for {}: {:.1} MB",
                t.name(),
                blob.len() as f64 / 1e6
            );
            blobs.push((t, exe.clone(), blob));
        }
    }
    let out = match out {
        Some(o) => o.to_path_buf(),
        None => {
            let d = games
                .parent()
                .unwrap_or(Path::new("."))
                .join("out")
                .join(&id);
            fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
            d.join(format!(
                "{}-{variant}-{}.{}",
                rc_convert::stem(&id),
                tpl.targets[0].name(),
                extension(&tpl)
            ))
        }
    };
    let f = fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let w = std::io::BufWriter::new(f);
    let mut n = 0;
    let listing = rc_convert::folder_plan(install)?;
    rc_convert::package(
        w,
        &tpl,
        &blobs,
        Some(&listing),
        &mut |sink| rc_convert::folder_files(install, sink),
        None,
        &mut |_| n += 1,
    )?;
    executable(&out, &tpl)?;
    println!(
        "package     {id}/{variant}, {n} game files → {}",
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

/// A package's file extension: an APK, an AppImage, an IPA, a Switch program, a Vita package or a zip.
fn extension(tpl: &rc_convert::Template<'_>) -> &'static str {
    if tpl.nro {
        "nro"
    } else if tpl.vita {
        "vpk"
    } else if tpl.ios {
        "ipa"
    } else if tpl.apk {
        "apk"
    } else if tpl.appimage {
        "AppImage"
    } else {
        "zip"
    }
}

/// An AppImage is started itself: executable.
fn executable(out: &Path, tpl: &rc_convert::Template<'_>) -> Result<(), String> {
    #[cfg(unix)]
    if tpl.appimage {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(out, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("{}: {e}", out.display()))?;
    }
    let _ = (out, tpl);
    Ok(())
}

/// The systems a converter makes builds for.
const SYSTEMS: [&str; 9] = [
    "windows",
    "windows-arm64",
    "linux",
    "linux-arm64",
    "macos",
    "android",
    "ios",
    "switch",
    "vita",
];

/// The templates folder beside the running program (a converter download's).
fn templates_beside_program() -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("where recomp is: {e}"))?;
    let exe = exe.canonicalize().unwrap_or(exe);
    Ok(exe
        .parent()
        .ok_or("where recomp is: no folder")?
        .join("templates"))
}

/// Whether the file is a language of its own without a PC release (a CHD of another system's disc,
/// a translation: [`rc_convert::converted`]).
fn is_converted(p: &Path) -> bool {
    fs::File::open(p)
        .is_ok_and(|f| rc_convert::converted::Converted::is_medium(&mut std::io::BufReader::new(f)))
}

/// What a package holds: one release, or every language ([`rc_convert::install::Multi`]).
enum Game {
    One(Box<rc_convert::install::Install>),
    Multi(Box<rc_convert::install::Multi>),
}

impl Game {
    /// The install whose programs are lifted (the base language's).
    fn main(&self) -> &rc_convert::install::Install {
        match self {
            Game::One(i) => i,
            Game::Multi(m) => &m.base,
        }
    }
    fn plan(&self) -> rc_convert::Listing {
        match self {
            Game::One(i) => i.plan(),
            Game::Multi(m) => m.plan(),
        }
    }
    fn files(&mut self, sink: &mut dyn rc_convert::rc_media::Sink) -> Result<(), String> {
        match self {
            Game::One(i) => i.files(sink),
            Game::Multi(m) => m.files(sink),
        }
    }
}

/// What is said of an optional supplement that is not there.
pub(crate) fn left_out(s: &rc_convert::rc_manifest::Supplement) -> String {
    let names = |v: Vec<&str>| v.join(", ");
    format!(
        "{} is not there: the game goes without {} (`recomp download` fetches it)",
        names(s.media.iter().map(|m| m.file.as_str()).collect()),
        names(s.files.iter().map(|f| f.path.as_str()).collect())
    )
}

/// A medium opened as an install: identified, with its supplements from beside it (a package of
/// every language takes them only for its base language) and its CD folders. A CD image packed
/// for archiving (tar, 7z, split into parts) is taken out once, into memory.
fn open_medium(
    ms: &[rc_convert::rc_manifest::Manifest],
    media: &Path,
    multi: bool,
) -> Result<rc_convert::install::Install, String> {
    let image = rc_convert::rc_media::unpack_path(media)
        .map_err(|e| format!("{}: {e}", media.display()))?;
    let open_medium = || -> Result<Box<dyn rc_convert::rc_media::ReadSeek>, String> {
        Ok(match &image {
            Some(i) => Box::new(i.reader()),
            None => {
                let f = fs::File::open(media).map_err(|e| format!("{}: {e}", media.display()))?;
                Box::new(std::io::BufReader::with_capacity(1 << 20, f))
            }
        })
    };
    let reader = open_medium()?;
    // An installer's external data slices beside it (setup_x.exe: setup_x-1.bin, -2.bin, …).
    let mut slices: Vec<Box<dyn rc_convert::rc_media::ReadSeek>> = Vec::new();
    for n in 1.. {
        let p = media.with_file_name(format!(
            "{}-{n}.bin",
            media.file_stem().unwrap_or_default().to_string_lossy()
        ));
        let Ok(f) = fs::File::open(&p) else { break };
        slices.push(Box::new(std::io::BufReader::with_capacity(1 << 20, f)));
    }
    let mut inst = rc_convert::install::Install::open_with(reader, slices, ms)
        .map_err(|e| format!("{}: {e}", media.display()))?;
    let base = inst
        .manifest
        .multilang
        .as_ref()
        .is_none_or(|ml| ml.base == inst.variant);
    if !multi || base {
        // Supplements from beside the medium (where `recomp download` puts them).
        let beside = media.parent().unwrap_or(Path::new("."));
        for (k, sup) in inst.supplements_needed().into_iter().enumerate() {
            let mut readers: Vec<Box<dyn rc_convert::rc_media::ReadSeek>> = Vec::new();
            if sup.optional && sup.media.iter().any(|m| !beside.join(&m.file).is_file()) {
                println!("{}", left_out(&sup));
                continue;
            }
            for m in &sup.media {
                let p = beside.join(&m.file);
                let f = fs::File::open(&p).map_err(|e| {
                    format!(
                        "{}: {e}; `recomp download` fetches it ({})",
                        p.display(),
                        m.url.as_deref().unwrap_or("no address")
                    )
                })?;
                readers.push(Box::new(std::io::BufReader::with_capacity(1 << 20, f)));
            }
            inst.supply(k, readers)?;
        }
    }
    // The CD's own folders from the medium read as a disc.
    inst.add_cd(open_medium()?)?;
    Ok(inst)
}

/// The media of a game in several languages opened as one: each one's install, a language without
/// a PC release of its own converted (`multi` with more than one medium).
fn open_game(
    ms: &[rc_convert::rc_manifest::Manifest],
    media: &[std::path::PathBuf],
    language: Option<&str>,
) -> Result<Game, String> {
    let mut converted = Vec::new();
    let mut installs = Vec::new();
    let multi = media.len() > 1;
    for m in media {
        if is_converted(m) {
            let f = fs::File::open(m).map_err(|e| format!("{}: {e}", m.display()))?;
            eprintln!("{}: converting its texts and speech", m.display());
            let reader = Box::new(std::io::BufReader::with_capacity(1 << 20, f));
            converted.push(
                rc_convert::converted::Converted::open(reader, ms, &mut |_, _| {})
                    .map_err(|e| format!("{}: {e}", m.display()))?,
            );
        } else {
            installs.push(open_medium(ms, m, multi)?);
        }
    }
    if multi {
        Ok(Game::Multi(Box::new(rc_convert::install::Multi::new(
            installs, converted, language,
        )?)))
    } else if converted.is_empty() {
        Ok(Game::One(Box::new(installs.remove(0))))
    } else {
        Err("a language without a PC release of its own needs the one it runs with beside it (recomp download downloads both)".into())
    }
}

/// `recomp extract MEDIA MEDIA… [--out DIR]`: every language of a game into one folder as a
/// package of them holds its game (the base release whole, the others' own files below
/// `lang/<language>/`, `recomp-languages.txt`), to run the program on (`--game-dir`); by default
/// `orig/<game>/all` (written as `all.part` until it is whole). A folder there before is replaced.
pub fn extract_languages(
    games: &Path,
    media: &[std::path::PathBuf],
    language: Option<&str>,
    out: Option<&Path>,
) -> Result<ExitCode, String> {
    let t0 = std::time::Instant::now();
    let ms = rc_convert::lift::manifests()?;
    let mut game = open_game(&ms, media, language)?;
    let Game::Multi(multi) = &game else {
        return Err("every language needs the media of more than one".into());
    };
    let id = multi.base.manifest.game.id.clone();
    let dest = match out {
        Some(o) => o.to_path_buf(),
        None => games
            .parent()
            .unwrap_or(Path::new("."))
            .join("orig")
            .join(&id)
            .join("all"),
    };
    eprintln!(
        "{} ({}) → {}",
        multi.base.manifest.game.title,
        multi.languages().join("+"),
        dest.display()
    );
    // Written beside it first and put in its place when whole: a folder cut short (without
    // `recomp-languages.txt`, written last) would run as a game of one language.
    let part = dest.with_extension("part");
    for d in [&part, &dest] {
        if d.exists() {
            fs::remove_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
    }
    fs::create_dir_all(&part).map_err(|e| format!("{}: {e}", part.display()))?;
    let files = game.plan().1.len();
    game.files(&mut rc_convert::rc_media::DirSink::new(&part))?;
    fs::rename(&part, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    eprintln!(
        "{files} files written in {:.1} s",
        t0.elapsed().as_secs_f64()
    );
    Ok(ExitCode::SUCCESS)
}

/// `recomp convert MEDIA --system SYSTEM [--templates DIR] [--out FILE]` (or `--template T.zip`):
/// a GOG installer or the Saga's zip into a build for a system, without a compiler, as the
/// converter page does: the game's code compiled to native code into the shell template of the
/// game for that system (from DIR, by default the templates folder beside `recomp`), with the
/// game's files, as a zip or, for Android, an APK.
pub fn convert_package(
    media: &[std::path::PathBuf],
    language: Option<&str>,
    system: Option<&str>,
    templates: Option<&Path>,
    template: Option<&Path>,
    out: Option<&Path>,
) -> Result<ExitCode, String> {
    use std::io::Write as _;
    let t0 = std::time::Instant::now();
    if let Some(s) = system.filter(|s| !SYSTEMS.contains(s)) {
        return Err(format!("unknown system {s}: one of {}", SYSTEMS.join(", ")));
    }
    let ms = rc_convert::lift::manifests()?;
    // One medium: its release. Several: every language in one package (the manifest's
    // `[multilang]`), the base language's medium with its supplements, the others' alone.
    // A language without a PC release (TechnoMage's Dutch from the PlayStation CD, its Czech
    // translation) is converted and joins the base release's medium.
    let mut game = open_game(&ms, media, language)?;
    let listing = game.plan();
    let files = &listing.1;
    let game_bytes: u64 = files.iter().map(|f| f.1).sum();
    let inst = game.main();
    let release = match &game {
        Game::One(i) => i.variant.clone(),
        Game::Multi(m) => m.languages().join("+"),
    };
    eprintln!(
        "{} ({release}): {} files, {:.0} MiB",
        inst.manifest.game.title,
        files.len(),
        game_bytes as f64 / (1u64 << 20) as f64
    );
    let stem = rc_convert::stem(&inst.manifest.game.id);
    let (tpath, default_out) = match (template, system) {
        (Some(t), _) => (t.to_path_buf(), None),
        (None, Some(s)) => {
            let dir = match templates {
                Some(d) => d.to_path_buf(),
                None => templates_beside_program()?,
            };
            let t = dir.join(format!("{stem}-{s}.zip"));
            if !t.is_file() {
                return Err(format!(
                    "no template for {} on {s}: {} is missing",
                    inst.manifest.game.title,
                    t.display()
                ));
            }
            (t, Some(std::path::PathBuf::from(format!("{stem}-{s}"))))
        }
        (None, None) => return Err("convert needs --system SYSTEM or --template FILE".into()),
    };
    let tbytes = fs::read(&tpath).map_err(|e| format!("{}: {e}", tpath.display()))?;
    let tpl = rc_convert::template(&tbytes)?;
    let out = match (out, &default_out) {
        (Some(o), _) => o.to_path_buf(),
        (None, Some(o)) => o.with_extension(extension(&tpl)),
        (None, None) => return Err("convert --template needs --out FILE".into()),
    };
    let ms = rc_convert::lift::for_targets(ms, &tpl.targets);
    let progs = game.main().programs(&ms)?;
    eprintln!(
        "lifted {} programs ({:.1} s)",
        progs.len(),
        t0.elapsed().as_secs_f64()
    );
    let mut blobs = Vec::new();
    for p in &progs {
        for &t in &tpl.targets {
            blobs.push((t, p.exe.to_ascii_lowercase(), compile(t, p)?));
            eprintln!(
                "compiled {} for {} ({:.1} s)",
                p.exe,
                t.name(),
                t0.elapsed().as_secs_f64()
            );
        }
    }
    let f = fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let total = game_bytes.max(1);
    let (mut done, mut shown) = (0u64, 0u64);
    let w = rc_convert::package(
        std::io::BufWriter::with_capacity(1 << 20, f),
        &tpl,
        &blobs,
        Some(&listing),
        &mut |sink| game.files(sink),
        None,
        &mut |n| {
            done += n;
            let pct = done * 100 / total;
            if pct != shown {
                shown = pct;
                eprint!("\rpackaging {pct}%");
            }
        },
    )?;
    w.into_inner()
        .map_err(|e| e.to_string())?
        .flush()
        .map_err(|e| e.to_string())?;
    executable(&out, &tpl)?;
    eprintln!(
        "\rwrote {} ({:.0} MiB) in {:.1} s",
        out.display(),
        fs::metadata(&out).map(|m| m.len()).unwrap_or(0) as f64 / (1u64 << 20) as f64,
        t0.elapsed().as_secs_f64()
    );
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's AppStream metadata: its newest release is the workspace's version (bump both
    /// together), its desktop entry is there and leaves `X-AppImage-Version` to the template.
    #[test]
    fn the_linux_files_name_this_version() {
        let games = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games");
        let (id, desktop, metainfo) = linux_files(&games, "technomage").unwrap().unwrap();
        assert_eq!(id, "io.github.gamerecomp.technomagerecomp");
        let metainfo = String::from_utf8(metainfo).unwrap();
        assert!(metainfo.contains(&format!("<id>{id}</id>")));
        assert!(metainfo.contains(&format!(
            "<launchable type=\"desktop-id\">{id}.desktop</launchable>"
        )));
        let newest = metainfo
            .split("<release version=\"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .unwrap();
        assert_eq!(newest, env!("CARGO_PKG_VERSION"));
        // The file the build scripts read, one line (an empty one stops tools/build-android).
        assert_eq!(
            include_str!("../../../../VERSION"),
            concat!(env!("CARGO_PKG_VERSION"), "\n")
        );
        let desktop = String::from_utf8(desktop).unwrap();
        assert!(desktop.contains(&format!("Icon={id}\n")));
        assert!(desktop.contains(&format!("StartupWMClass={id}\n")));
        assert!(!desktop
            .lines()
            .any(|l| l.starts_with("X-AppImage-Version=")));
    }

    #[test]
    fn the_appimage_template_has_the_desktop_files() {
        let games = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games");
        let (id, desktop, metainfo) = linux_files(&games, "technomage").unwrap().unwrap();
        let svg = include_bytes!("../../../../tools/icons/technomage.svg");
        let png = icon_png(svg, 256).unwrap();
        let zip = rc_convert::make_template(
            "technomage",
            "linux",
            "technomage",
            b"shell",
            Some(rc_convert::AppImageParts {
                runtime: b"runtime",
                icon_svg: svg,
                icon_png: Some(&png),
                desktop: Some(rc_convert::DesktopFiles {
                    app_id: &id,
                    desktop: &desktop,
                    metainfo: &metainfo,
                }),
            }),
            &[],
            &[],
        )
        .unwrap();
        let entries = rc_convert::zip::read_stored(&zip).unwrap();
        let file = |name: &str| {
            entries
                .iter()
                .find(|e| e.name == format!("TechnoMage/{name}"))
                .unwrap_or_else(|| panic!("{name}"))
                .data
                .to_vec()
        };
        let top = String::from_utf8(file(&format!("{id}.desktop"))).unwrap();
        assert!(top.ends_with(&format!(
            "X-AppImage-Version={}\n",
            env!("CARGO_PKG_VERSION")
        )));
        assert_eq!(
            file(&format!("usr/share/applications/{id}.desktop")),
            top.as_bytes()
        );
        assert_eq!(
            file(&format!("usr/share/metainfo/{id}.metainfo.xml")),
            metainfo
        );
        assert_eq!(file(".DirIcon"), png);
        assert_eq!(
            file(&format!("usr/share/icons/hicolor/256x256/apps/{id}.png")),
            png
        );
        assert_eq!(
            file(&format!("usr/share/icons/hicolor/scalable/apps/{id}.svg")),
            svg
        );
        assert_eq!(file(&format!("{id}.svg")), svg.to_vec());
    }

    #[test]
    fn the_ios_icons_have_their_sizes() {
        let svg = include_bytes!("../../../../tools/icons/technomage.svg");
        let icons = ios_icons(svg).unwrap();
        assert_eq!(icons.len(), rc_convert::IOS_ICON_SIZES.len());
        for ((name, png), (want, px)) in icons.iter().zip(rc_convert::IOS_ICON_SIZES) {
            assert_eq!(name, want);
            assert_eq!(&png[1..4], b"PNG");
            // IHDR: width and height, big-endian, at 16 and 20.
            assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), px);
            assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), px);
            if let Ok(dir) = std::env::var("RC_ICON_OUT") {
                std::fs::write(std::path::Path::new(&dir).join(name), png).unwrap();
            }
        }
    }
}
