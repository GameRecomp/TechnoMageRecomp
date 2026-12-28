# TechnoMageRecomp – orientation for a new working session

Static recompilation of Sunflowers' action RPG *TechnoMage: Return of Eternity* (German: *TechnoMage – Die
Rückkehr der Ewigkeit*, 2000/2001) into **Rust**, on a Rust runtime with a Bevy platform layer (Direct3D on
wgpu). Fifth project on the toolchain of `../TropicoRecomp`, `../CulturesRecomp`, `../HoMM4Recomp` and `../SackedRecomp`
(github.com/GameRecomp); SackedRecomp is the template for the shared recompiler crates. Unlike the sister
projects there is **no C anywhere** (not even for lifted code) and **no SDL**. Start here, then read
`docs/PLAN.md` (milestones, checklists, decision log), `docs/RESEARCH.md` and `docs/TARGETS.md`.

## State (2026-11-30)

**v1.0.1 released** (2026-11-30; v1.0.0 on 2026-11-29). M0–M9 done (docs/PLAN.md). The game is
playable from the intro to the end (the maintainer played it through, with saving and loading), natively (Bevy
window, Direct3D on wgpu) and in the browser (`technomage-web` + `web/player.js`, JSPI, WebGL2), in German,
English, French, Italian, Spanish, Dutch and Czech (an unofficial translation). The converter (CLI and page) builds packages from the archive.org media for
Windows and Linux (x86-64, ARM64), macOS, Android, iOS (sideloaded) and the browser. Every system checked by hand by
the maintainer. Since 2026-12-11 also the Nintendo Switch (homebrew `.nro`: Bevy and wgpu on Mesa's GLES, all of it
in `platform/src/horizon/`, built by `tools/build-switch` in devkitPro's image),
every language in one package (`--language all`) and Dutch, converted
from the PlayStation disc (`ps1-nl`, `rc_convert::technomage_psx`); since 2026-12-12 Czech, from a fan translation's
installer (`fan-cs`, `rc_convert::technomage_cs`; its files stay unchanged, `games/technomage/src/czech.rs` mends them
in memory). Since 2026-12-13 saved games are JSON (`Saves/TMN_NN.json`, `games/technomage-save/src/json.rs`; the original's
`.TSG` is still read). Since 2026-12-28 also the PlayStation Vita, a self-contained `.vpk` from the converter and its page
(`tools/build-vita --shell`, `rc_convert::vita`, the 32-bit ARM code generator `rc-emit-native/src/arm32`) or built from
source with the lifted code compiled in (`tools/build-vita`; `platform/src/vita/`, its renderer `platform/src/gpu/vita.rs` on SceGxm; no Bevy, no wgpu; some
30 frames/s in the game on the maintainer's console). The videos' pictures are unpacked in Rust on every system
(`games/technomage/src/bink_video.rs`). Open: the details marked **(open)** in `docs/RESEARCH.md`; release notes in
`docs/RELEASE-NOTES.md`.

```sh
cargo run -p rc-cli --release -- lift orig/technomage/cd-de # generated/ (16 shards), then:
cargo build --release -p technomage                         # ~7 min
target/release/technomage --game-dir orig/technomage/cd-de  # RC_* options: docs/DEVELOPMENT.md
tools/audit.sh                                              # what the pre-commit hook runs
```

VS Code: `CMakeLists.txt` + `.vscode/` wrap the same cargo commands (lift, build, debug; docs/DEVELOPMENT.md).
Scripted runs (`RC_HEADLESS`, `RC_INPUT`, `RC_FRAMES`, `RC_SCREENSHOT`) and the headless browser tests
(`tools/play-node.mjs`, `tools/web-test/`) are in docs/DEVELOPMENT.md. `/tmp` is a RAM disk: large artifacts go
under `target/`.

## Facts that matter

- Inputs (git-ignored, in `orig/`): the archive.org media listed in `docs/TARGETS.md`, abandonware; the converter
  downloads them itself. Five languages: German, English, French, Italian, Spanish; all but German run on the
  German cover CD's executable (a supplement) with their own `techmage.cfg`. German: SCREENFUN 03/2004 cover CD (`2004-03.BIN`, raw MODE2/2352, InstallShield 7).
  English: `TECHNOMAGE.mdf` (raw MODE1/2352, InstallShield 5), served by archive.org straight out of its
  `Disc.rar` (no RAR reader). German is version 1.04 (the last patch) without SecuROM: no patch applied.
- `TechnoMage.exe` is **UPX 1.07** packed; restored: MSVC 6, static CRT, base `0x400000`, `.text` 1.32 MiB plus a
  second code section `_GMCODE`, **with relocations**. Imports: kernel32, user32, gdi32 (gamma ramp only), ole32,
  winmm, `mss32.dll` (Miles 6, 45 functions, 3D samples), `binkw32.dll` (10). DirectDraw/Direct3D 7 and
  DirectInput are loaded with `LoadLibraryA`. No registry, no network. Settings in `TechnoMage.ini` (binary).
- Videos, music and speech stay on the CD (`Mov/`, `Mus/`, `Spc/`); the game looks for its CD drive.

## Conventions (same as the sister projects)

- **Rust only**: no C/C++/assembly sources, no SDL; `tools/audit.sh` refuses C sources.
- Shared recompiler code stays general; game-specific behaviour goes into `games/technomage/`.
- Never commit, upload or paste game files, generated code, disassembly or decompiled code. Addresses and
  behaviour described in our own words are fine.
- Every source file starts with `SPDX-License-Identifier: MIT`; no absolute home paths.
- Docs, code and comments in English (the maintainer writes in German).
- Commits in logical steps; author **and** committer `TerminShock <357108427+TerminShock@users.noreply.github.com>`
  (as in the initial commit). Never the local git identity. Messages describe the change only: no AI tools, models
  or attribution trailers (`tools/hooks/commit-msg` enforces it).
- No personal data anywhere in the repository.
- Keep the docs current: tick `docs/PLAN.md`, findings to `docs/RESEARCH.md` (unknowns **(open)**), decisions to
  the decision log, new builds to `docs/TARGETS.md` and the manifest first.
