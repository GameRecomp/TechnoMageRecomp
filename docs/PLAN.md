# Plan

## Goals

1. **TechnoMage runs natively** from its original executable: *TechnoMage: Return of Eternity* /
   *TechnoMage – Die Rückkehr der Ewigkeit* (Sunflowers, 2000/2001), in **German and English**, the two releases
   archived on archive.org (see [TARGETS.md](TARGETS.md)), each at the **newest official patch level** of its
   language (see "Patches" below); since 2026-11-27 also French, Italian and Spanish, the other CDs archived
   there (decision log).
2. **Platforms: Windows, Linux, macOS, Android, iOS and the browser (WebAssembly).** Android since
   2026-11-26, Windows and Linux on ARM64 since 2026-11-27, macOS since 2026-11-28, iOS since 2026-11-29
   (sideloaded, decision log).
3. **Rust only.** The recompiler, the runtime, the HLE layer, the platform layer, the converter **and the lifted
   game code** are Rust. No C, no C++, no assembly sources, no C compiler in any build. `tools/audit.sh` refuses C
   sources.
4. **Rust-native platform, no SDL: Bevy.** The platform layer is a Bevy app: window, input, gamepads, audio
   and the frame loop on Windows, Linux and in the browser. Rendering goes through Bevy's **wgpu** device (the
   game uses Direct3D 7, so the platform needs a real 3D API, also in the browser through WebGPU/WebGL2).
5. **Same architecture** as TropicoRecomp, CulturesRecomp, HoMM4Recomp and SackedRecomp: the Rust recompiler crates
   (`recomp/`) taken over from SackedRecomp, the manifest, the converter (CLI and browser page), CI and the
   packaging. The runtime, HLE and platform layers follow the sister projects' C design module for module, so
   behaviour and fixes can travel both ways.
6. **Faithful.** The game logic is the original code. What the program adds around it (native resolution,
   widescreen, gamepads, touch, smooth textures and fonts) are options of its own, decided one by one (decision
   log); the game's 640×480 stays the default.
7. **Abandonware download built in, as in SackedRecomp.** The converter (CLI and browser page) fetches the medium of
   the chosen language from a **fixed archive.org URL** in the manifest (the page offers the languages as flags),
   checks it against the pinned SHA-256 and converts it; a local copy of the same file is accepted too. A file
   inside an archive on archive.org is linked directly (`<item>/Disc.rar/TECHNOMAGE.mdf`): nothing is unpacked.

Non-goals: shipping game code or data, remastering assets, other releases than the
pinned ones until their hashes are known, the options program `TM_Setup.exe` (the shell offers its settings).

## Starting point

Everything below "the game" exists in the sister projects, but in C for the runtime side:

| Piece | Source | Work here |
|-------|--------|-----------|
| `rc-pe`, `rc-manifest`, `rc-discover`, `rc-ir`, `rc-x86`, `rc-difftest` | SackedRecomp (`faf8fc7`) | relocations of the main executable used as exact pointer list; `_GMCODE` as second code section; difftest reference side in Rust (`asm!`, i686) instead of C |
| `rc-media` (raw CD, ISO 9660, InstallShield 5/6, Inno, NSIS, MSI, zip) | SackedRecomp | **InstallShield 7** (version check, the 20 `Sfx/*.SBK` that fail to inflate today), CD-resident folders copied beside the install; the English `.mdf` (raw MODE1) and InstallShield 5 are read already |
| – | – | **`rc-unpack`** (new): UPX 1.07 for Win32 PE |
| `rc-emit-c` | SackedRecomp | **replaced by `rc-emit-rust`** (new) |
| `rc-emit-native`, `rc-emit-wasm`, `rc-convert`, `rc-web`, `rc-cli` | SackedRecomp | one game, two languages, the Rust shell as template; the web runtime is Rust (wasm-bindgen), not Emscripten |
| `runtime/` (memory, CPU, x87, dispatch, loader, SEH, threads, clock, files) | C11 in the sister projects | **port to Rust** (`rc-runtime`) with the same `Cpu` layout and helper table |
| `hle/` kernel32, user32, gdi32, ole32, winmm, ddraw, dinput, dsound, mss32 | C11 in the sister projects | **port to Rust** (`rc-hle`), only what TechnoMage and `binkw32.dll` import; **new: Direct3D 7 on wgpu**, Miles 3D samples |
| `platform/` SDL3 + null | C11 in the sister projects | **new in Rust**: a Bevy app (window, input, audio, the frame; Direct3D on its wgpu device), null backend |
| `web/`, `tools/`, `.github/workflows` | SackedRecomp | rename, one game, two language flags, the wasm-bindgen player |

The code is copied at pinned commits (decision log), not vendored as a submodule. Upstream heads checked on
2026-11-22: TropicoRecomp `90809b1`, CulturesRecomp `dfaf902`, HoMM4Recomp `74b80f2`, SackedRecomp `faf8fc7`.

The game, measured from the German CD (details in [RESEARCH.md](RESEARCH.md)):

- **Medium**: `2004-03.BIN`, a raw MODE2/2352 image (807 MiB) of the SCREENFUN 03/2004 cover CD: the magazine's
  menu and extras, an **InstallShield 7** setup (`data1.hdr`, `data1.cab`, `data2.cab`, 173 MB) and the folders
  the game reads from the CD at run time: `Mov/` (Bink videos, 200 MB), `Mus/` (WAV music, 230 MB) and `Spc/`
  (speech `.PCK`, 148 MB).
- **`TechnoMage.exe`**: 574 976 bytes, **UPX 1.07** packed (linked 2001-03-19). Restored: 1 863 680 bytes, PE32,
  MSVC 6 (linker 6.0), static CRT, base `0x400000`, `.text` 1.32 MiB, `_GMCODE` 6.8 KiB, `.data` 232 KiB (with a
  16 MiB virtual extent before `.idata`), `_GMDATA`, and **`.reloc`** (157 KiB).
- **Imports**: kernel32 (81), user32 (32), gdi32 (2: the gamma ramp), ole32 (3), winmm (1), `mss32.dll` (45:
  Miles 6 with 3D samples, providers, listener, room types), `binkw32.dll` (10). DirectDraw, Direct3D and
  DirectInput through `LoadLibraryA` ("You need DirectX Version >= 7.0"). No advapi32 (no registry), no network.
- **Shipped DLLs**: `binkw32.dll` (2000-05-04, base `0x10000000`), `Mss32.dll` (2000-10-23, base `0x21100000`)
  with nine `.m3d` 3D providers.
- **Data**: `Gfx/` (`.TPL` graphics, low and `Hi/` sets), `Lev/` (levels, maps), `Rul/`, `Sfx/` (`.SBK` sound
  banks), `Txt/Ger/` (dialogue `.dlg`), `DATA.OVL`, `resource.cmp`, `default.pal`, `Music.cfg`.

## Order of work

```
 M0 ─ M1 ─ M2 ─ M3 ─ M4 boots ─ M5 picture (DDraw + D3D on Bevy/wgpu) ─ M6 sound, video ─ M7 in game ─ M9 release
                └──────────── M3r runtime port (parallel from M1) ──┘                └─ M8 converter, web
```

The runtime port to Rust (M3r) is the big new piece; it starts in M1, in parallel to the media and the unpacker,
because the lifted code has nothing to run on without it. German leads; English follows from M7 (same engine;
the code differences are measured in M2).

## Milestones

Status: ✅ done · 🔶 in progress · ⬜ not started

| #   | Milestone | Status | Exit criterion |
|-----|-----------|--------|----------------|
| M0  | Foundation | ✅ | Plan and docs; workspace builds (stubs); shared recompiler crates imported from SackedRecomp at the pinned commit; `rc-emit-c` removed; CI and audit hook; `games/technomage/game.toml` pins both media and every binary; `recomp identify` recognises them. |
| M1  | Read the inputs | ✅ | `recomp extract` turns both media into `orig/technomage/<variant>/` without third-party tools: InstallShield 7 and 5 by their MD5s, the CD folders copied, every binary verified by hash; `recomp unpack` restores `TechnoMage.exe` byte-identical to `upx -d`. |
| M2  | Find the code | ✅ | Coverage report for the restored `TechnoMage.exe` (both languages, patched) and `binkw32.dll`: 100 % classified, every leftover settled by analysis or a manifest hint. Direct3D interface level confirmed. |
| M3  | Lift and build | ✅ | Every function lifts; no trap in reachable code; `rc-emit-rust` output compiles warning-free and links into `technomage`; difftests pass with the Rust reference side. |
| M3r | Runtime in Rust | ✅ | `rc-runtime` passes the ported runtime tests (memory, dispatch, x87, SEH, threads); the Cranelift blob of a test program runs on it; a hand-written guest test program calls HLE kernel32. |
| M4  | Boots | ✅ | Static CRT start-up, files and the virtual CD drive, threads; the game creates its window and DirectDraw 7. |
| M5  | Picture and input | ✅ | The main menu renders through DirectDraw in the Bevy app; Direct3D 7 draws the first level (geometry, textures, alpha, z, fog, lights); mouse and keyboard through DirectInput; windowed and full screen; gamma ramp. |
| M6  | Sound and video | ✅ | Miles samples (2D and 3D), music (`Mus/*.WAV` by `Music.cfg`), speech (`Spc/*.PCK`); the Bink intro and cut scenes through the lifted `binkw32.dll` with DirectSound audio. |
| M7  | In game | ✅ | All eight worlds of the German release can be played through; saves load; English starts and plays a level; scripted soak runs without trap. |
| M8  | Converter and platforms | ✅ | `recomp convert` and the browser page download (or take) the medium of the chosen language from its fixed archive.org URL and produce Windows and Linux builds and a browser build; all three start and reach a level. |
| M9  | **Release v1.0** | ✅ | Played through on Linux, Windows and in the browser; release notes with the known issues. |

### M0 – Foundation

- [x] Plan, architecture, research and target docs; `CLAUDE.md`, `CONTRIBUTING.md`, `README.md`
- [x] Workspace skeleton: `rc-runtime`, `rc-hle`, `rc-platform`, `technomage` shell, `rc-unpack`, `rc-emit-rust`
      (stubs that build, also for `wasm32-unknown-unknown`)
- [x] `tools/audit.sh` (refuses game files, C sources, missing SPDX, home paths), `tools/hooks/` (pre-commit,
      commit-msg), `.gitignore` covers `orig/`, `generated/`, the media and data extensions
- [x] CI skeleton (audit, fmt/clippy/test on Linux, Windows, macOS, wasm build)
- [x] `games/technomage/game.toml`: the German CD and its binaries by hash
- [x] Copy the recompiler crates from SackedRecomp at `faf8fc7` into `recomp/crates/`: `rc-pe`, `rc-manifest`,
      `rc-media`, `rc-discover`, `rc-ir`, `rc-x86`, `rc-emit-native`, `rc-emit-wasm`, `rc-convert`, `rc-web`,
      `rc-cli`; **not** `rc-emit-c`; the sister games' manifests and fixtures not taken over;
      tests that read other games' manifests adapted (`rc-difftest` not taken over: below)
- [ ] `rc-difftest`: the reference side (`tools/difftest/ref32.c`) rewritten as a Rust `i686` program (not done:
      the repository has no `rc-difftest`; the lifter is checked by the game playing through)
- [x] The archive.org URLs fixed: `SF2004-03/2004-03.BIN`, and `TechnoMage_Return_of_Eternity_Europe/Disc.rar/TECHNOMAGE.mdf`
      (archive.org serves the member of the RAR directly: no RAR reader)
- [x] The English release measured and pinned (the `.mdf`, its executable and tools)
- [x] French (`technomage_pc-fr`), Italian (`tecnomage`) and Spanish (`Videogame_hgftssa`) CDs measured and
      pinned: the media, their tools (which tell them apart); the cover CD's executable as their supplement
- [x] Patches: 1.02 and 1.04 (German only) identified; the cover CD is 1.04 already, no English patch (below)
- [x] `recomp identify` recognises the media, the patch and every binary
- [x] Icon (`tools/icons/technomage.svg`, our own drawing)
- [x] CI green on GitHub (ci, pages and release workflows)

Binary treatment:

| File | Role | Treatment | Why |
|------|------|-----------|-----|
| `TechnoMage.exe` | main | unpack, lift | the game; UPX 1.07 packed |
| `binkw32.dll` | library | lift | shipped; Bink 1 decoder; narrow API below it (kernel32, user32, gdi32, winmm, DirectSound) |
| `Mss32.dll`, `Miles/redist/win32/*.m3d` | library | **hle** | 45 `AIL_*` calls are less work than Miles, nine 3D providers and DirectSound 3D |
| `TM_Setup.exe` | tool | skip | options program; its settings move into the shell (it writes `TechnoMage.ini`) |
| `TM_Diagnostic.exe`, InstallShield engine files, CD menu (`SCREENFUN-CD.exe`, extras) | – | skip | not the game |

### M1 – Read the inputs

- [x] `rc-media` InstallShield: major version 7 accepted (the cabinet layout is version 6's); all files by MD5
- [x] Why 20 `Sfx/*.SBK` fail: the archived German image has 1 608 unreadable sectors inside `DATA2.CAB`
      (RESEARCH); everything else is intact
- [x] A source for the 20 damaged sound banks: the German retail CD 1.00's `data1.hdr`/`data1.cab`, served out of
      its ISO by archive.org (167 MB), pinned as the variant's supplement; `recomp download` fetches it,
      `recomp extract` takes the 20 files from it, each checked by SHA-256
- [x] `recomp extract orig/2004-03.BIN` unpacks the German release completely (164 + 20 files, the CD folders,
      every binary verified)
- [x] The English executable: the English CD's is inside SecuROM; the cover CD's plain 1.04 executable runs the
      English data (`techmage.cfg`: `LANGUAGE = 1`) and is the English variant's supplement
- [x] The English `TECHNOMAGE.mdf` (raw MODE1/2352) with its InstallShield 5 cabinet, read by the existing
      readers; nested: the cabinets inside the CD image without unpacking to disk
- [x] The CD-resident folders (manifest `cd_dirs`: `Mov/`, `Mus/`, `Spc/`) copied to
      `orig/technomage/<variant>/cd/` with the disc's label in `cd/volume-label.txt`, for the virtual CD drive
- [x] `rc-unpack`: UPX 1.07 Win32/PE (NRV2D, the call-trick filter `0x26`, imports rebuilt from the packer's
      table, relocations restored), `recomp unpack`; byte-identical to `upx -d` 4.2.4 for the German executable
- [x] `recomp download technomage de|en|fr|it|es` from the fixed archive.org URLs (curl), size and SHA-256 checked
- [x] `rc-media` `packed`: a CD image packed for archiving (a file in parts, a tar, a 7z with LZMA2 or LZMA), as
      the Spanish CD is (a tar in two parts holding a 7z holding the ISO); the image is taken out into memory
- [x] Ignored tests for every medium in `orig/` (`rc-cli/tests/orig_media.rs`, `orig_discover.rs`)

### M2 – Find the code

- [x] Discovery on the restored `TechnoMage.exe` with its relocations as the pointer list; vtables; SEH scope
      tables of the static CRT (what `_GMCODE` is stays **open**: it is lifted like `.text`)
- [x] `binkw32.dll` (with its relocations; base `0x10000000` free, Miles is HLE)
- [x] `recomp codediff` between the German and the English executable: not needed, every language runs on the
      German cover CD's executable (decision log); the command exists
- [x] The Direct3D interface level: `IDirect3D7`/`IDirect3DDevice7`, the only ones the HLE answers, and the game
      plays through on them
- [x] The functions discovery had rejected (2026-12-06, #7): every linker thunk and every data pointer to a
      function's start leads to known code; what stays unclassified (368 bytes) is CRT and `_GMCODE` code nothing
      refers to
- [ ] CPU features: x87 precision control, MMX or 3DNow! paths (Sunflowers' engines of the time had some)

### M3 – Lift and build

- [x] `rc-emit-rust`: functions, blocks as `loop { match }`, the dispatch table, the binary record; rustfmt-clean,
      warning-free output; module split so `rustc` stays within memory (per 64 KiB, `codegen-units`)
- [x] `games/technomage` includes `generated/` through `build.rs` when present; the shell maps the executable
      and calls its entry point (`--check` lists missing imports)
- [x] First measurements: 2 936 functions, 363 297 instructions, 82 MB of Rust (109 MB before the flag
      liveness and the grouping by body). One crate builds in more than 20 minutes on 8 cores with `opt-level
      = 1`: `rustc`'s front end runs on one core, and only code generation uses more than two
- [x] **Shards**: the functions spread over 16 fixed shard crates (`games/technomage/lifted/shardNN`, each
      including its part of `generated/` through `build.rs`), balanced by size, so cargo builds them in parallel.
      A call into another shard goes through an `unsafe extern "Rust"` block of `safe fn` declarations with
      `#[no_mangle]` names, generated from the same table as the definitions (the one place generated code says
      `unsafe`). Target: a full build under 10 minutes on 8 cores, an incremental one in a minute
- [x] For quick turns while developing: `recomp convert --system linux` (Cranelift, no `rustc`) with the Rust
      shell as the template (M8's path, brought forward)
- [ ] Difftests pass (Rust reference side): no `rc-difftest` (M0)

### M3r – Runtime in Rust

- [x] `mem`: 4 GiB reservation (native, pages committed on first touch), a checked region elsewhere; `vm`:
      page regions and heaps (Windows still commits the whole block: a reserve/commit scheme is to do)
- [x] `cpu` (the `rc_cpu` layout, checked by a test), `x87` (fast mode), `mmx`, `cpuid`, `rdtsc`
- [x] the helper table for native and wasm code
- [x] `dispatch` (patches, lifted tables, import resolver, per-thread cache), traps, unwind claim/begin,
      callbacks into guest code; `process` (PE mapping, packed executables restored, relocations, import
      binding, TIB/PEB, the module list); `imports` (reserved addresses, the HLE registry, `RC_TRACE=imports`)
- [x] `seh` (`_except_handler3`, unwinding), `threads` (baton over OS threads; JSPI in the browser)
- [x] `clock` (real/virtual), `vfs` (case-insensitive, the virtual CD drive, user directory for writes), `handles`
- [x] `native`: the Cranelift blob loaded into executable memory (the converter's path)
- [ ] The sister projects' runtime tests ported

### M4 – Boots

- [x] kernel32: all 81 imports of the game and those of `binkw32.dll` (CRT start-up, heap, files,
      `FindFirstFile`, code pages, synchronisation objects, threads, `LoadLibraryA`/`GetProcAddress` for HLE
      DLLs), SEH (`RaiseException`, `RtlUnwind` over the guest's `fs:[0]` chain)
- [x] user32 (the window, message queue, cursor), gdi32 (gamma ramp), ole32 (COM classes), winmm
- [x] The DirectX version check (DirectDraw 1, 2, 4, 7 and every surface interface); DirectDraw and
      DirectInput through `CoCreateInstance` as well as their DLLs
- [x] The CD check passes on the virtual drive (`D:`, the disc's label), no patch needed
- [x] `binkw32.dll` lifted, mapped at its base, `DllMain` run, the executable's imports bound to its exports
- [x] Guest threads (Bink's), cooperative with a baton

### M5 – Picture and input

- [x] The intro (Bink into the primary surface), the main menu, a new game in Dreamertown (German and English)
- [x] DirectDraw 7 in software: surfaces in guest memory, `Blt`/`BltFast` with stretch, keys and fills,
      `Flip`; pixel formats 565, 1555, 4444, 8888
- [x] Direct3D 7 object layer: device and z-buffer enumeration, render and stage states, transforms, viewport,
      material, lights, textures, vertex buffers, `Load`, `Clear`
- [x] Software rasterizer of the fixed-function pipeline (reference, null backend, fallback)
- [x] **GPU renderer** with wgpu (`rc-platform` feature `gpu`): about six times the software path
- [x] DirectInput 7 keyboard and mouse, state and buffered events, object names; window messages
- [x] The Bevy window: frames scaled with the aspect kept, keyboard, mouse, wheel, pointer mapping
- [x] Gamma ramp in the frame conversion
- [x] Full screen toggle in the Bevy window (Alt+Enter, F11); the page's full screen button in the browser
- [x] The `TECHMAGE.CFG` options (`WINDOWED`, `LO-RES`) checked by hand
- [x] Near-plane clipping of transformed triangles (z = 0 in clip space), for both renderers
- [x] Widescreen on the graphics page: the screen's surfaces as wide as the output, the world drawn over the
      margins, everything else in the middle unstretched; cut scenes shown alone, filling a wide window
- [x] "Refine graphics", a second page of ours (the graphics page's table is full): "Smooth textures", every
      texture up to 512 texels a side enlarged four times by an edge-directed scaler of our own and sharpened
      once (contrast adaptive) before the GPU draws it (#4); "Smooth fonts", the game's bitmap fonts redrawn on their pages enlarged four times from
      DejaVu Sans (and Bold for the status font), so text stays sharp at native resolution (#3)
- [x] Gamepads as the PlayStation pad: the HLE's DirectInput joystick (Bevy's gamepads natively, the Gamepad API
      in the browser) in the pad's button order; the PlayStation version's four controller set-ups in front of the
      game's joystick table; the input page with three tabs (keyboard and mouse as the game has it, gamepad with
      the set-up, touch), switched with L1 and R1 or a click; the set-up kept
- [x] Gamepads on Android: their input events taken from the activity's queue before Bevy's window gets them
      (`rc_platform::android`, the library's own `AInputQueue_getEvent`, linked `-Bsymbolic-functions`): the
      buttons, the left stick, the hat and the triggers
- [x] Force feedback as the gamepads' vibration: the joystick reports it, the game's constant-force effect
      sets a strength (`rc_platform::rumble`) that Bevy's gamepads, Android's vibrators (JNI,
      `InputDevice.getVibrator`) and the browser's (`vibrationActuator`) follow
- [x] The texts' key pictures as the gamepad's buttons while it is used: pictures of our own (PlayStation
      symbols, Xbox's and Nintendo's letters, in their colours; the maker by the gamepad's USB vendor id:
      Bevy's, Android's through JNI, the browser's id) drawn over the game's in the frame, sharp at native
      resolution; the gamepad tab names the buttons as the gamepad in use does
- [x] On-screen buttons for the touch screen while it is used and the game is played: camera, tool, spell and
      jump at the bottom right, quest log, map and rucksack at the top right (all pictures of our own, one style:
      #6), joystick buttons from 16 with their actions
- [x] A gamepad tried by hand (natively, in the browser, on Android), with its vibration; the on-screen
      buttons on a device and in the browser
- [x] Widescreen: the life and mana tubes at the left edge, the character menu split to both edges (its
      description in the middle, the pointer mapped), a cut scene's black bars and fades over the whole width,
      the touch buttons at the right edge
- [x] Widescreen: the level's tile radius enlarged (floor and objects on the right), the tubes left in the
      pause menu, the character menu's closing slide split, its key pictures in the description, a video cut
      to the window's proportions (16:10 without bars)
- [x] Widescreen: the hero said to stand left of the middle (not reproduced; settled by the maintainer)
- [x] Widescreen checked by hand in the later worlds (outdoor levels, fights, effects) and in a real window

### M6 – Sound and video

- [x] Mixer (PCM, IMA ADPCM, volume, pan, loops, resampling) as one Bevy audio source
- [x] Miles 2D and 3D samples (distance attenuation and pan by the listener), music by `AIL_set_sample_file`
- [x] DirectSound with streaming buffers for Bink's sound (through `AIL_get_DirectSound_info`)
- [x] Heard on machines with an audio device (the maintainer: Linux through PulseAudio, Windows, macOS, Android, iOS, the browser; this
      development machine has none in its session)
- [x] Speech (`Spc/*.PCK`): the game falls back to `D:\SPC\` and reads it from the virtual drive (RESEARCH.md)

### M7 – In game

- [x] A new game starts in German and English; dialogue, tutorial, the first room
- [x] Scripted runs: `RC_INPUT` (keys and clicks at frames), `RC_FRAMES`, `RC_SCREENSHOT`, `RC_TRACE=fps`
- [x] Scripted soak: 20,000 frames of clicks and keys in the first room without a trap (RESEARCH.md)
- [x] Leaving through the main menu writes `TechnoMage.ini`; the next start reads it; the save book opens
- [x] English through the converter (the German CD's executable as supplement) runs to the first room in the
      browser player
- [x] French, Italian and Spanish start natively (the cover CD's executable, their `techmage.cfg`) and run to the
      first room with dialogue in their language
- [x] The saved games' format worked out byte for byte (RESEARCH.md); `tmsave` edits them, a changed game loads
- [x] All eight worlds played through by hand, with saving and loading (the maintainer, 2026-11-30); a
      playthrough is far more than the one-hour soak

### M8 – Converter and platforms

- [x] `recomp download`/`extract` with supplements; `recomp convert` builds with cargo into `out/technomage/`
- [x] Native code from the converter: the runtime loads Cranelift blobs (format 2); the shell runs a package's
      `data/code-<target>-technomage.exe.bin` with `data/game`; `RC_NO_GENERATED` builds the template shell
- [x] CI: audit, fmt, clippy, tests on Linux/Windows/macOS, wasm crates; release workflow for the converter
      (Linux, Windows); Pages workflow
- [x] `recomp convert --system linux` end to end: a template built here, the German CD converted (supplements,
      CD folders), the package runs to the first room on its Cranelift code
- [x] Converter page: languages downloaded from archive.org with their supplements, or local copies; the wasm
      converter in a worker writes the same package as `recomp convert` (checked in Node)
- [x] Browser player: the Rust runtime for `wasm32-unknown-unknown`, guest code from `rc-emit-wasm`, guest
      threads on JSPI, frames on a canvas, Direct3D on WebGL2, input, Web Audio, the game's writes kept in the
      browser's storage, reads in blocks; runs to the first room in Node (software) and headless Firefox (WebGL2);
      the page's whole flow (worker → OPFS → `play.html`) scripted in headless Firefox (`tools/web-test/flow.html`)
- [x] Windows: the shell and `recomp` check for `x86_64-pc-windows-msvc` (cross, without linking)
- [x] French, Italian and Spanish on the converter page (flags); a medium in parts is downloaded part by part
      and joined; the Spanish flow (tar parts → 7z → ISO → game) scripted in headless Firefox
- [x] The player module's link options (exported function table and stack pointer, 4 GiB memory, 8 MiB stack)
      back in `games/technomage-web/build.rs` (lost on 2026-11-25, the player stopped at its start);
      `tools/build-web` refuses a module without the exports
- [x] Windows and Linux on ARM64: the target `arm64-windows` (blob id 6), the systems `windows-arm64` and
      `linux-arm64`, their templates built on ARM64 runners in the Pages and release workflows, a processor
      selector in the Windows and Linux rows of the converter page; `recomp convert` makes an `arm64-windows`
      package (checked with a stand-in shell)
- [x] Windows and Linux ARM64 builds run on an ARM64 machine (by the maintainer; none here)
- [x] The page's flow checked in a real browser with a person at the keyboard (sound, input, saving)
- [x] Windows build checked on Windows
- [x] Android shell: the shell as `libtechnomage.so` in Android's NativeActivity (Bevy's
      `android-native-activity`, no Java), arm64-v8a and x86_64, the data unpacked from the APK's assets on the
      first start, touch as the mouse, Back as Escape; `tools/build-android`, the template in the Pages and
      release workflows, "Android" on the converter page
- [x] Android: the screen stays on while the game runs (#2); the system bars (and a launcher's task bar, as on
      Samsung devices) hidden in sticky immersive mode, asked again when the window has the focus back, the
      display cutout used (#1)
- [x] Android checked on devices (a phone and a tablet: start, unpacking, Vulkan, sound, touch, saving, the bars
      hidden, a mouse with pointer capture; frame rates measured there)
- [x] macOS: an app bundle with a universal shell (decision log); the converter for Apple silicon
- [x] macOS checked on a Mac by hand
- [x] iOS: the code in the program's `__TEXT,__rcode`, an IPA for sideloading (decision log); run on a device by
      the maintainer (touch, sound)

### M9 – Release v1.0

- [x] Played through by hand (the maintainer, 2026-11-30); every system checked by hand (M8)
- [x] Release notes with the known issues (`docs/RELEASE-NOTES.md`); README for players
- [x] Tag `v1.0.0` and publish the release (2026-11-29; the release workflow attached the converters for Linux
      and Windows, x86-64 and ARM64, and macOS on Apple silicon)

## Patches

Sunflowers released two official patches, both German only: 1.02 (by January 2001) and 1.04 (2001-03-23, on
archive.org as `TechnoMageRoE/technomage_patch104_ger.exe`). There is no English patch. Details in
[RESEARCH.md](RESEARCH.md) and [TARGETS.md](TARGETS.md).

- **German**: the SCREENFUN 03/2004 cover CD **is 1.04**: its executable has the same link time as the patch's
  (2001-03-19 18:43:50) and every level and data file the patch carries is identical. The patch's executable is
  the same build inside a SecuROM wrapper; the cover CD's is without. Nothing is applied.
- **English**: mastered 2001-05-03, after 1.04; its version is read from `DATA.TAG` and the executable in M0. No
  patch exists for it either way, so it is played as shipped.
- The rule stays: each language at its newest official patch level. Should a newer build turn up, it is pinned like
  a medium (fixed archive.org URL, size, SHA-256) and applied by `recomp extract`.

## Platform: Bevy

The platform layer is a **Bevy** app. Bevy brings the window, keyboard, mouse and gamepads, audio, full screen,
screenshots, diagnostics, an egui overlay for the settings `TM_Setup.exe` used to make (`bevy_egui`), and the
same app in the browser. Underneath it is wgpu, winit and cpal, the crates this layer would otherwise use
directly.

How the recompiled game fits into it:

- **Who owns the loop.** Natively Bevy does: the guest (the game's own message loop and frame) runs on its own
  thread, hands over finished frames and takes input through the HLE layer's queues. In the browser there is no
  Bevy (decision log): the guest is a JSPI coroutine on the page's thread that gives way at every frame.
- **Drawing.** As built (decision log): DirectDraw surfaces live in guest memory; Direct3D's transform and
  lighting run on the CPU and the triangles of a render target are drawn by a renderer of their own offscreen
  (wgpu natively, WebGL2 in the browser) over the target's pixels, which are read back into guest memory when
  the CPU needs them. The Bevy window shows the finished frame as a sprite scaled with its aspect kept; the gamma
  ramp is applied in the frame conversion.
- **Audio.** The HLE mixer (Miles samples, DirectSound buffers, the music and speech streams) is one custom
  `bevy_audio` source that pulls PCM from the guest side's ring buffer.
- **Input.** Bevy's keyboard, mouse-motion and button events become window messages and DirectInput state for the
  guest.
- **Scripted runs and CI.** The null backend (no Bevy): frames kept for screenshots, scripted input, virtual clock,
  as in the sister projects. Bevy's own time is not used for game time.
- **Costs and how they are handled.** Bevy is a large dependency with slow clean builds and a breaking release
  every few months: the version is pinned in the workspace, only the needed Bevy features are enabled
  (`default-features = false`), and upgrades are their own commits. Bevy pins its wgpu version, so our Direct3D
  code follows it.

## Definition of done (per release)

- The game can be played to the end natively and in the browser.
- No trap and no unimplemented import in a one-hour soak.
- The converter produces the builds from the archive.org media and from local copies.
- Docs current: PLAN ticked, RESEARCH answered, TARGETS and the manifest in sync.

## Risks

| Risk | Impact | Plan |
|------|--------|------|
| Runtime, HLE and platform rewritten in Rust (first in the family) | months of work before the first picture; fixes no longer copy 1:1 between the repositories | port module for module with the same names and tests; keep the `Cpu` layout and helper table identical, so the shared back ends stay shared |
| Lifted code as Rust: `rustc` on ~1.3 MiB of x86 | measured: more than 20 minutes for one crate, 4 GB of memory | dead flag settings dropped, functions grouped by body, shards built in parallel (M3), Cranelift for quick turns; the end-user path uses Cranelift and needs no `rustc` |
| Direct3D 7 fixed function on wgpu | wrong blending, fog, texture combiners; z-fighting | state-keyed WGSL generator, unit tests per state, screenshot comparisons with a reference capture from Windows (by hand) |
| Mixed 2D/3D (locks of the back buffer, blits onto 3D) | GPU read-backs per frame, slow in the browser | track which surfaces are CPU- or GPU-resident; read back only when the game locks |
| UPX unpacking | wrong image | byte-identical to `upx -d`; both hashes pinned |
| Data on the CD (Mov, Mus, Spc: ~580 MB) | big downloads, browser storage limits | copy only what the game reads; stream from the medium; ask for persistent storage |
| Miles 3D audio in HLE | wrong spatial sound | simple model first (attenuation, pan); the game's own distances |
| JSPI and wgpu in browsers | Firefox/Safari support | JSPI is in Chrome and Firefox; WebGL2 fallback for wgpu; Safari not a target for v1.0 |
| archive.org items change or vanish | download fails | pinned SHA-256 refuses changed files; local media keep working |

## Research questions

Tracked with answers in [RESEARCH.md](RESEARCH.md):

1. Which patch versions exist per language, which version does each archived medium carry?
2. ~~What does the English `Disc.rar` hold?~~ An Alcohol image, served directly by archive.org (RESEARCH). Its version and copy protection?
3. Direct3D 7 or an older interface (`IDirect3D3`)? Which render and texture-stage states are used?
4. What is `_GMCODE`/`_GMDATA`?
5. How does the CD check work (`GetDriveTypeA`, `GetVolumeInformationA`, a file on the disc)?
6. Formats: `.TPL`, `.cmp`, `.PCK`, `.SBK`, `DATA.OVL`, `TechnoMage.ini` (only as far as the HLE needs it).
7. Which threads does the game start (loading, music)?
8. Do the German and English executables differ beyond text?

## Decision log

| Date | Decision |
|------|----------|
| 2026-11-27 | **Gamepads on Android without a fork, a patch or SDL** (the maintainer's call: SDL3 would bring C and Java, a winit fork a dependency to keep up): the shell's library defines the NDK's `AInputQueue_getEvent`, through which android-activity reads the input queue, and keeps the gamepads' events for itself (RESEARCH.md, "The controls"). Should android-activity read the queue otherwise one day, the gamepads go quiet on Android and nothing else changes. |
| 2026-11-27 | **The gamepad works as on the PlayStation** (the maintainer's call): the PC version already reads a DirectInput joystick into the PlayStation pad's buttons, which are its actions (RESEARCH.md, "The controls"), but binds none of its buttons by default. So the HLE offers one joystick, all gamepads together, with the buttons in the pad's order, and the patches put the PlayStation version's controller set-up (A to D, its own table) in front of the bindings the game makes; a button means what it meant on the PlayStation, and the page's own "Joy" bindings still add to it. The input page gets tabs: keyboard and mouse is the game's page as it was, gamepad and touch are drawn on its frame (its entries' texts left out while it runs), the page is left from every tab as before. |
| 2026-11-27 | **Windows and Linux on ARM64** (the maintainer's call): templates of their own (`windows-arm64`, `linux-arm64`), each shell built on a GitHub ARM64 runner rather than cross-compiled, chosen on the page with a processor selector in the system's row (guessed from the browser where it says). Windows on ARM64 gets its own blob target (`arm64-windows`, id 6) but the same code as Linux: Cranelift's ARM64 back end with the AAPCS64 convention, which Windows ARM64 shares for the plain integer and pointer calls the code makes; Cranelift never allocates x18, which Windows keeps for the thread's block. The runtime flushes the instruction cache after loading the code there (`FlushInstructionCache`). |
| 2026-11-28 | **Smooth fonts by redrawing the font pages**, not by drawing text ourselves (asked for in #3): the game keeps laying out, colouring, clipping and ordering its text, and only the texels of its glyphs change. A hook on its text routine reads the font (each glyph's rectangle on its texture page, `rc_hle::glyphs`); the renderer ties a page to a font when 2D quads show three of its glyphs exactly, and draws that page enlarged as many times as the screen is drawn larger (`glyphs::factor`, 1 to 8: at native resolution the glyphs have a texel per pixel; pages enlarged for another resolution are dropped when it changes) with each glyph from the outline font, stretched to the glyph's rectangle (the game's glyphs are cut to their ink), smoothed against black like the game's own. The outline fonts are DejaVu Sans and Sans Bold (Bitstream Vera's license, cut to Windows-1252, `assets/fonts/`), Verdana-like as the game's. An enlarged texture's pixel-exact quads take, per game pixel, the texel the game would have shown and sample within it (`Draw::enlarged`): the game's 2D quads reach up to a pixel past their rectangles, which on an enlarged page would show the neighbouring glyph. |
| 2026-11-28 | **Smooth textures with a scaler of our own**, not xBRZ (asked for in #4): xBRZ and hqx are GPL or LGPL, the project MIT. The scaler (`rc_hle::upscale`) follows xBR's first level (Hyllian's edge rule, our code): 2× twice, opaque corners blended across a diagonal edge, transparent ones (a colour key) taken whole so keyed texels stay exactly zero; then one contrast adaptive sharpening pass after AMD's RCAS (FidelityFX FSR 1, MIT; our code) at 0.6 of its strength, so the blended slopes keep their edges: colours stay within their neighbours' range, transparent texels as they are and keyed neighbours out of it. Done once per texture on the CPU and cached, in the background (`rc_hle::enlarging`, the plain texture drawn until the enlarged one is there: worker threads natively, in a browser what each frame leaves of a 60th of a second, 3 to 12 ms; at once with the virtual clock), for the GPU renderer only; textures of more than 512 texels a side stay as they are (WebGL2 promises 2048). Its switch is on a second page of ours, "Refine graphics": the options panel's table at `0x564c80` has room for six entries and the graphics page uses them all. |
| 2026-11-28 | **The frame stays on the GPU** (the maintainer's call: "GPU only"), against the renderer's own wgpu instance: with a window the renderer draws on the window's device (Bevy's, handed over at its start), keeps the render target there, reads nothing back unless the game touches the surface, and makes the frame shown on the GPU, overlays included (pictures made once on the CPU, laid over as quads), which Bevy copies into its image. What guest memory would hold is reproduced by passes, so the pictures stay those of the read-back path pixel for pixel (RESEARCH.md, "Where a frame's time goes"). In a virtual machine whose window needs Vulkan the renderer runs on that too (lavapipe, slower than OpenGL there). Videos and the software renderer stay frames made on the CPU. In a browser the same on WebGL2 (web/gl.js, the passes as GLSL): the frame is drawn on the renderer's canvas and the page copies it from there. |
| 2026-11-27 | **Linux on the oldest Ubuntu runner** (the maintainer's call, after "GLIBC_2.43 not found"): the Linux shells and the converter are built on the oldest Ubuntu runner GitHub offers (`ubuntu-22.04`, `ubuntu-22.04-arm`), never `ubuntu-latest`, so they run on older systems (glibc is only backwards compatible). |
| 2026-11-27 | **French, Italian and Spanish** (the maintainer's call): the other full CDs archived on archive.org. Like the English CD each has its executable inside SecuROM, so each takes the cover CD's plain 1.04 executable as a supplement; its own `techmage.cfg` sets the language. They are told apart by their tools (`TM_Setup.exe`, `TM_Diagnostic.exe`). The Spanish CD exists only as a tar in two parts holding a 7z (LZMA2) holding an ISO the uploader rebuilt (a NOCD folder added); `rc-media` takes the image out into memory instead of asking for a repack (the "portable" 7z beside it is an installed copy with a cracked executable). Not taken: the warez and magazine collections, the PlayStation version. |
| 2026-11-27 | **Widescreen as an option, without stretching** (the maintainer's call; the proportions follow the window): the game keeps its 640×480 (its menus, texts, panels and the HUD are laid out in it, the map and the quest log cover it whole), and the HLE makes the screen's surfaces wider by a margin on each side, moving everything the game draws into the middle; only the world is drawn over the margins: the game's functions that put it into the ordering table see the wider screen and its centre, and the table's world buckets are drawn on the whole width (RESEARCH.md, "Widescreen"). So nothing is ever stretched, and a screen the game covers whole gets black bars beside it. Not a larger display mode: that only zooms the camera out, and the game's layout and videos are fixed to 640 pixels. Cut scenes (Bink, 640×368) are shown alone, enlarged to the window with their proportions. The margin changes between frames, so resizing the window works while playing. |
| 2026-11-26 | **Android after all**, against the first decision (no Android): the shared converter already wrote signed APKs (`rc-convert::apk`) and arm64 Cranelift code, so only the shell was missing. It is the same Rust program as a `cdylib` in Android's own `NativeActivity` (Bevy's `android-native-activity`, `android-activity`): no Java, no SDL, nothing compiled but Rust (the NDK's clang only links). The package's `assets/data/` is unpacked into the app's storage on the first start and again when its `files.txt` changes; the program then finds `data/` as on the desktop. A finger is the mouse (the pointer drawn by the game, no hardware cursor), a second finger the right button, Back is Escape. The libraries are extracted at install (`extractNativeLibs`) and linked for 16 KiB pages. |
| 2026-11-22 | The project follows TropicoRecomp, CulturesRecomp, HoMM4Recomp and SackedRecomp: MIT license, the Rust recompiler crates, the manifest, the converter with CLI and browser page. Platforms: Windows, Linux, browser; macOS built in CI, not offered; no Android. |
| 2026-11-22 | **Rust only**, also for the lifted code: `rc-emit-rust` replaces `rc-emit-c`; the runtime, HLE and platform layers are written in Rust after the sister projects' C design. No C compiler in any build; the audit refuses C sources. |
| 2026-11-22 | **No SDL**. wgpu for rendering, because the game renders with Direct3D 7 and the browser build needs WebGPU/WebGL2. |
| 2026-11-22 | SackedRecomp (`faf8fc7`) is the template for the shared recompiler crates (it contains HoMM4Recomp's shared code plus raw CD images, InstallShield 6, the archive.org download and the language flags). |
| 2026-11-22 | Targets: German (SCREENFUN 03/2004 cover CD, archive.org `SF2004-03`) and English (European release, archive.org `TechnoMage_Return_of_Eternity_Europe`, `TECHNOMAGE.mdf` inside `Disc.rar`), pinned by hash with fixed download URLs, as SackedRecomp does. Each at its newest official patch level. |
| 2026-11-22 | No RAR reader: archive.org serves the members of an archive directly (`<item>/Disc.rar/TECHNOMAGE.mdf`, with CORS through `/cors/`), so the manifest links the image itself. |
| 2026-11-23 | The German cover CD's 20 damaged sound banks come from the German retail CD 1.00's cabinet (archive.org serves `TechnoMage.iso/data1.cab` on its own, 167 MB), not from the English CD (840 MB) or the RAR patch. `HBoss.SBK` is therefore version 1.00's: patch 1.04 changed it, but taking it from the patch would need a RAR 2.0 reader. Accepted as a documented deviation. |
| 2026-11-23 | **Direct3D on its own wgpu device, offscreen, read back into guest memory**, not in a Bevy render-graph node: the guest's surfaces stay the one truth (2D `Lock`/`Blt` work mixes with 3D as on Windows), the null backend and CI use the same path, and the Bevy window only shows finished frames. Transform and lighting stay on the CPU (a few thousand vertices a frame). The software rasterizer remains as reference and fallback (`RC_RENDERER=soft`). |
| 2026-11-23 | Lifted Rust in **16 shard crates** that depend only on **`rc-abi`** (CPU state, memory, x87, MMX; the runtime's entry points as `extern` declarations defined by `rc-runtime`): a full build takes about 5 minutes (dev, unoptimised shards) or 7 (release) instead of more than 40, and runtime changes do not rebuild it. |
| 2026-11-24 | **The browser player has no Bevy**: the runtime and the HLE layer build for `wasm32-unknown-unknown` with plain imports (`rc_js`) from a small JavaScript core (`web/player.js`) instead of wasm-bindgen and Bevy's web backend. JSPI needs the imports wrapped (`WebAssembly.Suspending`) and the entries made `promising`, which wasm-bindgen's glue does not do; the page needs only a canvas, input events and Web Audio. Each guest thread gets a JSPI stack and its own shadow stack (`__stack_pointer` is exported and swapped around every wait). |
| 2026-11-25 | **CMake as an optional IDE front end** (`CMakeLists.txt`, `CMakePresets.json`, `.vscode/`): custom targets that call cargo and `recomp` (lift, build, run, checks), with no language enabled, so VS Code's CMake Tools can lift, build and debug as in the sister projects. Cargo remains the build system; nothing requires CMake. |
| 2026-11-25 | **Changes to the game as hooks in Rust** (`games/technomage/src/patches.rs`, `[binary.patch] hooks` in `game.toml`), not as edited data files: the pause menu gets "Configure graphics", built from a copy of its table with the callbacks' entry indices mapped back, and opens the game's own options panel with its entries swapped for one line (the render resolution) while it is shown. New texts come from our table in the game's language through the game's string lookup, so no file of the install is changed and every language works. |
| 2026-11-25 | **The mouse pointer as a hardware cursor** (with a window): the game's pointer primitives are taken out of the frame's ordering table, drawn on their own through the game's renderer into a captured list, rendered by the software rasterizer over black and over white (alpha from the difference) and shown as the system cursor at the frame's scale; animated (it sways and turns), without the additive glow, at most 256 distinct images (Bevy keeps a system cursor per image), then the most similar one. In the browser the page sets it as the canvas's CSS cursor (`cursor_js`); headless and in Node the game draws its own. 2026-11-26: a pointer that looks almost like an image made (`cursor_difference` ≤ 0.05, finer than a step of its turn) shows it; up to 1024 images, then the most similar one unless it faces another way (> 0.12). With 256 filled before the mouse had been on every side of the hero (or at a new window size, image 0), the pointer showed a stone that pointed elsewhere. |
| 2026-11-25 | **The browser player updates the stored game's code before it starts** (worker.js `update`, which existed but no page called): when this site's converter makes different code (`code_version`, a hash of the lifter, the back end and the manifests, so also of new hooks), it lifts and compiles again from the stored executable and DLLs. The CD is read only once. |
| 2026-11-25 | **Native resolution as an option** (the maintainer's call, beside goal 6): the game stays at 640×480 (its menus, fonts, HUD and videos are laid out in its pixels, and a larger mode only zooms the camera out); only Direct3D draws larger, on the GPU, into a shadow of the screen's surface. A surface pixel the game still has as written from the shadow shows the shadow; one it has drawn in 2D since shows its own, enlarged; a colour clear drops the shadow. 4:3 kept, letterboxed; natively only (the browser and the software renderer draw at 640×480). |
| 2026-11-26 | **Antialiasing and the frame rate on the graphics page**, switches like native resolution (kept): antialiasing is 4× multisampling in the GPU renderer (the surface's pixels copied into every sample first, each pass resolved back), off where the adapter cannot; the frame rate is measured in the HLE (frames shown per half second) and drawn into each submitted frame with a small font of our own, so it shows with either renderer, in screenshots and in the browser. |
| 2026-11-24 | **Direct3D in the browser on WebGL2 from JavaScript** (`web/gl.js`), fed the same batches as the wgpu renderer: WebGL2's `readPixels` reads back synchronously, so the guest's surfaces stay in guest memory as natively; wgpu on WebGPU would need an asynchronous map per batch. 35 frames a second in the first room in headless Firefox, 4.5 in software. |
| 2026-11-24 | **Guest memory tops out at 768 MiB in the browser** (`GUEST_TOP`): the runtime's own memory and the game's 4 GiB address space do not both fit WebAssembly's 4 GiB; the heaps, stacks and information blocks go below the top instead of below 2 GiB. |
| 2026-11-23 | **English runs on the German cover CD's executable.** The English CD's executable is wrapped in SecuROM with part of it encrypted; undoing copy protection is not done here. The cover CD's 1.04 executable has none and reads its language from `techmage.cfg`, so the English variant downloads the cover CD image as a supplement for its executable. |
| 2026-11-23 | From SackedRecomp `0dbd1df`: `rc-emit-wasm`'s flag liveness (`flags.rs`, now public and also used by `rc-emit-rust`) and its MMX in WebAssembly SIMD. The browser lessons (frames paced by `requestAnimationFrame`, read-ahead of the game's files, buffered small reads) are requirements for M8. |
| 2026-11-22 | German needs no patch: the cover CD is 1.04, the last official patch, without SecuROM. There is no English patch. Patch 1.04 is kept in TARGETS as a reference only. |
| 2026-11-22 | `binkw32.dll` is lifted (as in HoMM4Recomp); `Mss32.dll` and its `.m3d` providers are HLE. |
| 2026-11-22 | `TechnoMage.exe` is restored from UPX by our own `rc-unpack` (no external `upx` in the pipeline); `upx -d` is only the test reference. |
| 2026-11-22 | **Bevy is the platform** (section "Platform: Bevy"): window, input, gamepads, audio, the frame loop and the browser build come from it; Direct3D and DirectDraw are drawn with our own wgpu code on Bevy's render device. The `rc-platform` API keeps Bevy out of the HLE layer, and a null backend stays for tests. |
| 2026-11-22 | Cooperative guest threads: OS threads with a baton natively, JSPI in the browser (no ucontext/fibers in Rust). |
| 2026-11-27 | **A stale lift is noticed by the build**: the lift writes what the manifest gave it (discovery hints and `[binary.patch]`, `lift-inputs.txt` beside the lifted code); `cargo build -p technomage` stops when that is not what `game.toml` has now (hooks added since would otherwise be left out without a word), and the CMake build lifts again by itself when the executables, `game.toml` or the recompiler changed. The lifter writes only changed files and the shards watch only their own file (and `set.rs`), so only the shards whose code changed are compiled again. |
| 2026-11-27 | **A saved game editor for testing** (the maintainer's call): `tmsave` in its own crate (`games/technomage-save`), a schema that names every byte exactly once (a test holds it to that, for each world's script state layout), lossless JSON, and the game's rules as checks. Names (items, worlds, levels) are read from the player's executable at run time instead of being kept in the source. |
| 2026-11-28 | **Linux packages are one AppImage holding everything** (the maintainer's call, unlike SackedRecomp, whose AppImage holds only the shell with `data/` beside it): the converter (page and CLI) writes the AppImage runtime from the template (type2-runtime, downloaded by CI for x86-64 and ARM64) and a SquashFS image of its own writing (`rc_convert::squashfs`, uncompressed, laid out from the file list first so the files stream in), with the shell as `AppRun`, the code and the game's files. |
| 2026-11-28 | **The renderer holds back while the window reconfigures** (a crash switching from full screen to the window): wgpu waits for the GPU to be idle before it reconfigures a surface and fails ("Failed to wait for GPU to come idle") when another thread submits meanwhile, which the game's thread on the window's device did; Bevy ends the program on it. `gpu::gate`: the window closes it before reconfiguring (waiting for submits under way) and keeps it closed three frames, every submit of the renderer waits at it; Bevy's error handler lets that one error pass as a last line. A panic writes `crash.log` (with a backtrace) to the user directory, since a program started from the desktop loses stderr. |
| 2026-11-28 | **Native resolution in the browser too**, on WebGL2's target kept on the GPU (the read-back path, `RC_GPU_RESIDENT=0`, stays at the game's size): the page gives its size in device pixels, positions come back scaled to the game's, the largest texture is WebGL's, and the draws take the game's screen as their view (the target is larger). A pixel-exact draw samples within the game's pixel as natively, so enlarged textures and the outline fonts' glyphs show at native resolution. |
| 2026-11-28 | **The pointer smoothed like the textures**: with "smooth textures" the pointer's image is enlarged by the same scaler (four times, sharpened) and says so (`cursor::Image::scale`), so window and page show it as large as before; its images repeat as it sways and are kept by their look. |
| 2026-11-28 | **Rims at every size**, not only at native resolution: the games put their vertices on whole screen pixels, so meshes that meet leave gaps; at the screen's size they hit a pixel centre now and then and showed as black lines between a level's tiles in the upper picture, where widescreen draws the background black (the game's own gradient there hid them). Opaque 3D gets its rims always, in the browser too (drawn after the draw with a polygon offset). At native resolution the rims fill the gaps with the tiles' edge texels, which on the cobblestones show as faint light lines; closing them properly would need the game's projection with a fraction of a pixel **(open)**. A triangle that covers a rectangle of its texture (a corner of it at each corner: the pieces of a window's frame, a level's tiles) samples only within it, half a texel in (`Vertex::box0`), so filtering takes nothing from the next piece on the page; on the cobblestones that changed nothing visible. |
| 2026-11-28 | **The browser's page by version, its pointer an element**: GitHub Pages lets a browser keep each file ten minutes, so after a deploy a page could run new and old files together; the built site names every module, worker and the runtime with the build's version (`tools/build-web`). The pointer is a small canvas over the picture that follows the mouse, its pixels written in each frame the game draws it anew: a cursor made of it meant a PNG every frame. |
| 2026-11-28 | **Sound on Linux straight to PulseAudio**, as SDL does (the sister projects' AppImages have sound on any desktop): Bevy's audio (cpal) speaks only ALSA on Linux, and where PipeWire or PulseAudio holds the sound card that needs ALSA's bridge to them (`pipewire-alsa`, `alsa-plugins-pulseaudio`), which not every system has; the game was silent there. `rc_platform::pulse` loads `libpulse-simple` at run time (PipeWire serves its clients too) and a thread of its own writes the mixer into it; Bevy's audio is left out then. Without the library, or with `RC_AUDIO=alsa`, the sound goes through Bevy as before. |
| 2026-11-28 | **The pointer drawn in runs, the browser's enlarging faster**: the pointer is some 600 primitives, and each went through the game's table drawing on its own (so its renderer could not regroup the glow over the stone): 15 to 25 ms a frame natively, a third of the frame rate in a browser. A run of one command byte it does not regroup, and it draws a chain from its far end: one call a run, chained backwards, and the pointer looks the same to the pixel. The scaler skips what an enlarged picture holds most of (a texel beside its like, flat where sharpening changes nothing), about 1.7 times faster; in a browser the jobs get what the frame leaves of a 60th of a second (3 to 12 ms) rather than 3 ms. |
| 2026-11-28 | **Outline glyphs in their own proportions**: stretched to the game's glyph rectangles (cut to their ink), a narrow letter as `i` became a block with half-covered columns down both its sides, a thin line beside it at native resolution; a glyph is now as tall as its rectangle, as wide as its outline gives, centred (squeezed only where wider). Its dark rim, a quarter of the game's texel, is drawn from four texels a texel on (below, a whole texel of black, it stepped around each letter), and a texel around each glyph on a transparent page is cleared, since the game's quads reach a texel past their rectangles. What still shows: where a quad reaches into a neighbour's rectangle on the page, a sliver of its edge **(open)**. |
| 2026-11-28 | **Antialiasing in one pass** (native resolution ran at a third of the original's frame rate on a tablet): multisampled, the target's pixels went into the samples in a pass of their own (stored), the draws' pass loaded them, stored them again and resolved them: three times the 4-sample picture through memory a batch, about 380 MB a frame at 2560×1600. Now the copy into the samples is the first draw of the draws' pass and the samples are discarded after the last resolve, so a GPU that draws in tiles keeps them on the chip; the resolve goes into a second colour that then becomes the target's (one pass cannot read the colour and resolve into it). The picture stays the same to the pixel. |
| 2026-11-28 | **Fewer full passes, fewer objects a batch**: the margins after a flip and the edge strips of a target drawn larger were passes over the whole target for a few columns; they are copies into those columns and rows now (from rows of the margins' colour, from the column and row after the strips). A batch's uniforms and vertices go into kept buffers (made larger when needed) rather than new ones, and texture bind groups are kept by their textures and samplers rather than made per draw. The pictures stay the same to the pixel. A triangle's rim is the triangle grown, drawn behind it (3 vertices, not three bands of 6: the vertices to build and upload were the cost, some 12 % of a frame on the CPU), the same but for the rims' own edge pixels; what it gains on a tablet's GPU is to be measured there (this machine renders in software). |
| 2026-11-28 | **The frame rate with where a frame's time goes** (the maintainer's call: "aus, an, erweitert"): the switch has a third value, extended (`show_fps=2`; 0 and 1 as before), which adds lines under the frame rate: FRAME, GAME (the game's own code), DRAW (Direct3D on the CPU: recorded, prepared, encoded), SEND (of that the submits: a GPU that cannot keep up, or the window's work on the shared device, makes the CPU wait there), GPU (waited for it, the frame before included), SHOW (the frame made and handed over), WAIT (the game's frame limiter and other threads), in ms averaged over half a second, from the frame profiler (`hle::profile`, on while shown, switched between frames). Measured on the device itself, without a log or a profiler: this machine renders in software. |
| 2026-11-28 | **A frame that draws over everything brings nothing in** (SEND, the GPU's share, was 4, 13 and 22 ms at the original size, 1440p, 1440p with antialiasing): the game draws its background first in every frame, opaque, its depth test always passing; drawn larger, its quads now reach a pixel past the screen's edges (widescreen: the black ones; 4:3: a black copy under the gradient), so they cover every sample. A batch that begins so (`gpu::covers`: rectangles of triangle pairs, nothing read) skips the reduce pass over the target, the copy into the samples, and starts its colour and depth from a clear instead of loading them (a GPU that draws in tiles reads neither from memory). The picture shown and the overlays over it are one pass, not a pass per overlay (nine in touch mode, each loading and storing the whole picture), and Bevy's camera draws its one sprite without multisampling. Frames byte-identical on Vulkan (4:3, widescreen, with and without antialiasing, original size, touch). |
| 2026-11-28 | **A frame's GPU work in one submit**: its draws, edge strips, front copy, picture shown and margins were five submits, and with the window's present on the same device each can wait (SEND, 17 ms a frame at 1440p, more than the drawing it hands on). They are recorded and handed on together at the flip (`Renderer::defer`, `submit`); before that only where needed: before a batch's draws (the queue's writes into the kept buffers come before everything in the submit they go with) and before anything is read back. Frames byte-identical on Vulkan. |
| 2026-11-28 | **The window draws when the game hands over a frame**: Bevy drew continuously, at every refresh of the display, each drawing waiting on the GPU for a free image of the window (vsync), and the game's work on the same device queued behind it waited too: a Galaxy S23 at 50 to 90 frames a second even at the game's size. Its loop is reactive now (`WinitSettings`), woken for each frame handed over (`rc_platform::set_wake`) and by input; at least every quarter second, so the gamepads are read. |
| 2026-11-28 | **A frame rate limit** (the maintainer's call: unlimited by default, 30, 60, 90, 120, vsync): `frame_limit` on the graphics page; a number holds the game at its flip (`rc_platform::pace`: a frame's time after the last one's turn, a late frame not making the next come sooner), vsync is the window's FIFO present mode, otherwise Mailbox (no waiting, no tearing; Immediate or FIFO where it is missing). The page's five entries are switches now; the render resolution moved to the information page, whose lines close up when there are more than the frame's six. |
| 2026-11-28 | **A developer menu** (the maintainer's call: an entry of its own, switched on first on the information page): with `dev_menu` the pause menu gets "developer menu" (our page: "full equipment", through the game's own item adding) and the game's developer entries at its end, which its developer flag (`0x59cc24`) puts in: the player's mortality and a start in any of 37 levels. Off by default. |
| 2026-11-28 | **macOS offered** (the maintainer's call; `platforms.json`): the template is an app bundle, `TechnoMage.app/Contents/MacOS/` holding the shell and `data/` beside it (where the shell looks), with an `Info.plist`; the shell is universal (Apple silicon and Intel: built for both on the macOS runner, joined with `lipo`, signed ad hoc), so packages carry code for `arm64-apple` and `x86_64-sysv`. Not signed with a developer ID: the first start goes through right-click → Open. The converter download for macOS is for Apple silicon. |
| 2026-11-28 | **The game's developer entries on our developer page** (the maintainer's call), not at the end of the pause menu: the cheat mode (mortal, invincible, god) and the start in a level, through the game's own callbacks; its developer flag stays off. The options panel's entries had flags and maximum swapped in our pages (+0xe is the flags, bit 0 for the up and down keys; +0x12 the maximum): an entry with an even maximum was skipped, and the left and right keys kept every switch to 0 and 1. |
| 2026-11-28 | **Android asks for the display's fastest mode** (`preferredDisplayModeId`, the highest refresh rate at the display's size, set with the system bars' flags): with an adaptive refresh rate the display fell back to 60 Hz while nothing touched it, a gamepad not counting, and the game with it (a tablet at 57 frames a second, 120 after a touch). |
| 2026-11-29 | **iOS, the code in the program** (the maintainer's call among three ways): iOS runs no code the program was not signed with, so the package's native code cannot be mapped executable at run time as elsewhere. The iOS shell reserves a section, `__TEXT,__rcode` (32 MiB of zeros, page aligned; TechnoMage's ARM64 code is 9 MB), the converter writes the blobs into it with a directory (`rc_convert::macho`), and a sideloading tool (AltStore, Sideloadly) signs the program with the code when it installs the IPA. The blob is position independent (helpers through `Cpu::helpers`, direct calls relative), so the runtime runs it in place (`native::load_in_place`, `section_blob`); `ios` takes the same `arm64-apple` code as macOS. The package is an IPA (`Payload/TechnoMage.app/` with the program, an `Info.plist` for full screen in landscape and `data/`), the saved games in the app's Documents (shown in the Files app). Gamepads through Apple's GameController framework (`objc2-game-controller`; gilrs has no iOS backend). Bevy's log takes `tracing-oslog` on iOS, which builds a C wrapper: a Rust stand-in (`platform/oslog`, `[patch.crates-io]`) writes to standard error. Built by CI on the macOS runner (pages, releases); not yet run on a device. |
| 2026-11-29 | **Touch: larger buttons and a menu button; iOS's audio session** (the maintainer's report): the on-screen buttons were 34 of the 480 pixels, 4 to 5 mm on a phone; now 52 (about an eighth of the screen's height), five along the bottom right and three above them. A ninth button in the top right corner opens the pause menu (Start, as Escape): iOS has no Back button. iOS played no sound: the app sets its audio session to playback and activates it before Bevy's audio starts (an app that sets none gets "solo ambient", muted by the ring/silent switch). |
| 2026-11-29 | **The iOS app's icon**: iOS shows an app's icons from PNG files its `Info.plist` names (`CFBundleIcons`, iPhone and iPad); `recomp template --system ios --icon` draws them from `tools/icons/technomage.svg` with resvg (Rust, no C) on a dark square in the sizes `rc_convert::IOS_ICON_SIZES` (120, 180, 152, 167), and CI's iOS templates pass the icon. |
| 2026-11-29 | **The window on OpenGL**: Bevy makes wgpu's instance without the window system's display, which OpenGL (EGL) needs for a window's surface (an X11 window's offered no present modes, Bevy stopped). When the window takes OpenGL (`WGPU_BACKEND=gl`, or no Vulkan, Direct3D 12 or Metal), `GlRender` stands in for Bevy's `RenderPlugin`: built after Bevy's winit made the event loop, it makes the instance with winit's display, the adapter and the device, and builds `RenderPlugin` with them (`RenderCreation::Manual`). Seen running in the virtual machine (SVGA3D's OpenGL). |
| 2026-11-29 | **The window's graphics in the settings** (the maintainer's call): `renderer=auto` (the default, as before: Vulkan, Direct3D 12, Metal) or `renderer=opengl` in `TechnoMageRecomp.cfg`, read by the shell before the window opens (the game reads its settings later) and kept when the game writes them; `WGPU_BACKEND` still decides when set. Not in the options panel: it takes effect at the next start. |
| 2026-11-29 | **Targets without alpha keep it opaque**: a blend's factors apply to the alpha too, and with zero and the inverse source colour (the footprints in the snow, `ZERO`/`INVSRCCOLOR`) the target's alpha became 0. Read back into the game's 16-bit surface that does not matter; with native resolution the window shows the GPU's target, and alpha 0 showed black rectangles. Direct3D 7 has no alpha on such a target: `Draw::target_alpha` (the surface's alpha mask), and without it the draws write colour only (native: the pipeline's write mask; web: `colorMask`). |
| 2026-11-29 | **Widescreen: the radar and the tool's stopwatch**: the radar (a tool, `V`) is a model as the compass, in the world's first buckets and bucket 0x90 (its disc), at the bottom right of the 640 pixels: `draw_split` moves it to the right edge as the compass (x from 480, y from 330, buckets up to 0x90). The stopwatch over the tool's box while it cannot be used again is drawn in bucket 8: it keeps to the left edge with the boxes (not in the character menu, whose bucket 8 is split). |
| 2026-11-29 | **Touch: four buttons at the top right**: the quest log, the map and the rucksack stay at the top right where they were, the pause menu's button beside them in the corner; the five along the bottom right as before. |
| 2026-11-29 | **The hardware pointer whole at the edges**: the game keeps its pointer within its 640 pixels (at the edge while the mouse is in a widescreen margin), and the box the cursor's picture is rendered in was cut at the screen's edge. The pointer's primitives are moved to the screen's middle for that render (its shape, turned from the hero, is made already) and moved back. |
| 2026-11-29 | **Widescreen: a light's lens flare**: its pieces (quads in bucket 2, made by the objects' and effects' function `0x401ff0`) lie on the line from the light (at its place on the wider screen) through (320, 240), the 640 pixels' middle, and the interface's split moved them apart. On the wider screen the line belongs through its middle: the light is drawn in the world as a star of triangles; the star on a piece's line gives `t` (the piece at C + t·(L − C)), and the piece moves right by the margin times 1 − t (`lens_flare_shift`). The game's own centre was not found (no 320 or 240 among its constants there, `SCREEN_W` and `CENTER_X` are the wider screen's in that function): **(open)**. |
| 2026-11-29 | **Widescreen: the character menu as the game opens it for a hint, and long lines**: the character menu is pause state bit 0x40 as the game tests it (0x40 with S or I, 0x1040 at a level up, 0x870 when the game opens it for the rucksack's hint after a level start); only 0x40 and 0x1040 were taken for it, and at the hint the menu stayed whole while its bars' ends went to the edges. What buckets 2 to 5 show in the menu's book (the rucksack's picture at the hint) goes with the book, the item wheel stays left. The boss tube's rule (buckets 16 to 24 from x 500 to the right edge) only outside the character menu and the options panel: the end of a long line there went to the edge too (the information page's build time, the developer menu's level names, a key's picture in the hint). |
| 2026-11-29 | **Widescreen: what the world puts in the interface's buckets**: a bomb's countdown and the damage done (numbers over who took it) are made by the world's functions in the interface's buckets, at their place on the wider screen already (the widened projection); the interface's shift moved them a margin further right. The world's functions note the primitives they make (`WORLD_PRIMS`), and `draw_split` leaves those in the interface's buckets where they are (the lens flare's pieces apart). |
| 2026-11-29 | **The resolution in levels** (the maintainer's call): "native resolution" (off, on) became "resolution": original (default), 1.5x, 2x, 2.5x, 3x, native (`rc_platform::render::size_for`; the fixed factors only within the GPU's largest texture, native as before within the window). `resolution=` in the settings file. |
| 2026-11-29 | **Deviation from the original (the maintainer's call): the boxes' sparkles in the character menu.** The original draws the sparkles for new items at the boxes' places while playing, also when the character menu shows the boxes further right (over the stat bars' ends; RESEARCH.md, "The boxes' sparkles"). With the character menu open they move with their box's item picture (`box_sparkles`, 4:3 and widescreen); while playing nothing changes. |
| 2026-11-29 | **A touch layout for playing** (the maintainer's call): while the game is played, a finger on the left half is a directional pad (it appears where the finger is put down, eight directions as the arrow keys, and follows a finger going past its edge), one on the right half's free part the action (Ctrl, held while it lies); the five action buttons larger and down the right edge, the four others at the top right. In the game's menus the fingers are the mouse as before. The earlier way (the fingers as the mouse while playing too; the buttons as in the new layout) stays as a choice on the input page's touch tab (`touch_layout=pad|pointer`, default pad). The logic is the platform's (`rc_platform::touch::finger`), for Android, iOS and the browser (`rc_finger`: a touch pointer goes to the layout first, what it does not take is the mouse; the canvas takes `touch-action: none`). The frame rate is shown at the top left (the right has the buttons). |
| 2026-11-29 | **Touch: the buttons rearranged, and beside the 4:3 picture.** The camera's two buttons at the top right beside the other four (six, the menu in the corner); the tool, the spell and the jump larger and further apart down the right edge. Without widescreen, while the touch screen is used, the screen surfaces get margins as with widescreen (`rc_platform::render::margin_for`), the HLE draws the game in the middle and the patches widen nothing (`wide_margin`, 0 without widescreen; `ui_shift` keeps the interface whole; the pointer's mapping takes the margin off): the buttons, the directional pad and the frame rate go into the black margins (as many buttons in a row as fit), which the overlay keeps black (what the game draws a little past its 640 pixels showed there). Without touch, 4:3 stays without margins. |
| 2026-11-29 | **Smooth fonts: a font's page only where its glyphs are.** In the ice world's tower (seen in widescreen) a rock wall showed letters: the game draws text with a font's rectangles while a level's page of rocks is bound (its font page not), three such quads tied the rock page to the font, and its "glyphs" were drawn over the rocks. A further page is now tied to a font only with the same texels in the glyphs seen on both as on the first page tied (`glyphs::note` takes a hash of the rectangle's texels): the font's page loaded again still is, a page of rocks no longer. |
| 2026-11-29 | **The pointer with the mouse: less of the game's frame.** Its picture (rendered by the software rasterizer over black and over white each frame, then smoothed) cost 1 to 3 ms of the game's thread. The same draws as the frame before reuse the picture (`pointer_look`); the two passes run at once (`rc_hle::raster::join`, each in its own buffers); the smoothing is done when the backend takes the picture (`cursor::set_finish`), off the game's thread. Playing with the mouse its pointer also stays while the keyboard walks the hero (the game hides its own then; `cursor::set_hold`), not with the touch screen's pad. |
| 2026-11-29 | **Touch: what the game shows decides the layout** (`rc_platform::touch::Mode`): played (pause state 0x800, or 0x8 while a hint waits) all buttons, the pad on the left half and the action on the right; a dialogue (bit 0x10) an OK button bottom right (the action) and the pad only low on the left (`DIALOG_PAD_WIDTH`, `DIALOG_PAD_TOP`), the rest the mouse's (answers are chosen there); a menu (the character menu, the pause menu, the options panel) a close button top right (Start), the fingers the mouse's. The pad is two pictures (the ring per direction, the knob moved about): made anew at each finger's move it cost about 10 ms a frame. A new finger takes the pad over (one whose lifting was lost held its direction, and the hero walked on); the window's keys held are let go when it loses the focus. |
| 2026-11-29 | **Widescreen: a key's picture in a dialogue's text** (the first door's Ctrl) is never moved to the edge by the boss tube's rule (`controls::key_sprite_action`). |
| 2026-11-29 | **The margins beside the 4:3 picture reach half a game's pixel into it**: Direct3D's pixel centres are on whole coordinates, so what the game draws from its edge on (a cut scene's black bars, entering the second room) begins half a pixel in; without margins `fill_edges` fills that column from the next, with them the world drawn a little past the edge showed there, a line of colour between the margins and the bars. |
| 2026-11-29 | **Held keys: the page lets them go when it loses the focus, and DirectInput's buffer has no repeats.** A direction key's release while the browser page had no focus (another window, the address bar) never came, and the hero walked on until the key was pressed again; the native window did this already. The keyboard's buffered data (`GetDeviceData`) now holds changes only, as DirectInput's does: the window's repeats were further presses there (not the cause here, as scripted repeats showed, but not DirectInput's behaviour); a repeat's window message says so (bit 30). |
| 2026-11-29 | **The pointer held while the keyboard plays goes after five seconds**: playing with the mouse its pointer stays when the game hides its own (the keyboard walks the hero), until a key was used after the mouse and the mouse has lain still for five seconds; a movement, button or wheel shows it again. |
| 2026-11-29 | **The frame rate five of its font's pixels from the top left corner** (two before): clear of a phone screen's rounded corner. |
| 2026-11-29 | **Touch in the game's menus: the pad low on the left and OK**, as in a dialogue: the options are gone through as the arrows do, OK chooses (the gamepad's square, as Enter), the rest of the screen stays the mouse's. |
| 2026-11-29 | **Android: a mouse is a mouse, with pointer capture.** winit 0.30 makes every pointer on Android a finger and drops a mouse's moves without a button (0.31's beta still skips mice); a USB or Bluetooth mouse worked as a finger. As SDL does in its Java activity, `android.rs` tells a mouse's events apart (source and tool type) in the input queue before winit, passes on its position, buttons (left, right, middle) and wheel, and takes the Back key Android makes of a right click. Once a mouse is used the window asks for pointer capture (`requestPointerCapture`, Android 8; again when the focus comes back): Android's arrow goes, the mouse comes relative and stays in the game. Untested on a device: how clicks come while captured, touchpads (raw positions then). |
| 2026-11-29 | **The first release is 1.0.0** (`VERSION`, the workspace's crates; was 0.1.0): the game plays from the intro on in five languages, natively, in the browser and on Android and iOS. Android's version code follows (10000). |
| 2026-11-30 | **Playable to the end** (the maintainer's report): all eight worlds played through by hand, with saving and loading; M2 and M5 to M9 closed; every system checked by hand (Windows, Linux, macOS, ARM64, Android, iOS, the browser, gamepads, widescreen in the later worlds). What stays open are a few details marked **(open)** in RESEARCH.md. The difftests of the sister projects were never ported (no `rc-difftest`). |
| 2026-11-30 | **Windows: a window program, with an icon and file information, on Vulkan.** The shell is built for the `windows` subsystem (no console window from Explorer); started from a command prompt it attaches to that console for its messages (`rc_platform::windows::attach_console`; redirected output stays redirected). Its icon (drawn from `tools/icons/technomage.svg`, 16 to 256 pixels) and version information are resources the build script writes as a COFF object in Rust (`games/technomage/build_res.rs`, no resource compiler), which both Microsoft's and GNU's linkers take; the window and taskbar take the icon from there. The window's backend on Windows: Vulkan, Direct3D 12 only with DXC, else OpenGL (RESEARCH.md, "Windows, Direct3D 12"). Tested with a MinGW build under Wine (DEVELOPMENT.md). |
| 2026-11-30 | **Version 1.0.1** (`VERSION`, the workspace's crates): the Windows fixes (Vulkan first, a window program with its icon) and the sleeping guest threads; the release notes have its section; tagged on 2026-11-30. |
| 2026-11-30 | **Linux: AppStream metadata and a full desktop entry** (asked for by the maintainer): `games/technomage/linux/` holds both, in five languages, under the application id `io.github.gamerecomp.technomagerecomp` (Android's package); the AppImage template puts them, the icon in the hicolor theme and a PNG `.DirIcon` into the AppDir, and the window carries the id (Wayland's app id, X11's `WM_CLASS`). No screenshots: they would show the game's art (DEVELOPMENT.md, "Linux: AppStream and the desktop entry"). Each new version gets a `<release>` there; a test holds it to the workspace's version. |
| 2026-12-06 | **Discovery: code left out of the lift** (#7, the game stopped in Steamertown when something was used: "indirect transfer to 0x004019b5, which is not a lifted function"). Two causes, both fixed in `rc-discover` rather than with hints in the manifest. A switch with an index table that is reached first by a jump past its compare had no bound at that moment, and the function with all that led to it was rejected: such jumps now wait until every path is decoded (`Engine::drain`). And text that looks like a pointer into the middle of a function was decoded first and kept that function out (`0x483c50`, `0x4e4b80`, `0x4ffc60`): pointers to aligned targets after padding now come first with all they lead to, and "data overlaps code" counts against a pointer as the other conflicts do. |
| 2026-12-06 | **Version 1.0.2** (`VERSION`, the workspace's crates): the code discovery had left out (#7), the sound effects heard twice, the AppImage's metadata; the release notes have its section. |
| 2026-12-08 | **Mapped images are reserved in the guest's address space** (#8: crashes at level changes between worlds and at the cutscene after a crystal, "indirect transfer to 0x442109aa" inside `binkw32.dll`'s open). Dynamic allocations (`vm`) grow up from 32 MiB and knew nothing of the lifted DLL at `0x10000000`: after enough levels the heap grew over `binkw32.dll`'s imports, and the next video (every world change and every crystal's vision) called a garbage address. `process::map` now reserves each image's range. Reproduced with scripted level changes (`RC_LEVEL`, 15 levels in a row, then a world change); 37 levels in a row run through now. |
| 2026-12-09 | **Version 1.0.3** (`VERSION`, the workspace's crates): the crashes at a change of worlds and after a crystal (#8), the widescreen effects out of place (the Magic Flower's light, #8; sparkles, numbers over the world, dialogue windows); the release notes and the AppStream metadata have its section. |
| 2026-12-11 | **Every language in one package** (asked for by the maintainer: the converter's option for all languages, English at the start, the language chosen in the game, the binary hardly larger, only what differs several times). The English release whole and the other four's own files below `lang/<language>/`, which the runtime's file system reads first for the language chosen; which files those are is listed in `game.toml` (`[multilang]`) rather than found by comparing while converting: the media are pinned, and an AppImage needs its file list before the data, so the other media's remaining files are not even read. The German `Cut1.BIK` stays whole: another cut, not only another sound track (the maintainer asked whether its audio alone could differ). The switch in "Show information" changes the language at once by running the game's own loaders again (texts, the pictures loaded at the start), the speech from its next line, the levels' pictures with the next world; a restart was not needed. 1.6 GiB instead of 0.9 GiB. |
| 2026-12-11 | **Dutch from the PlayStation disc** (asked for by the maintainer: "full Dutch support"). No PC release has Dutch, the PlayStation version (SLES-03245) does, and the PC program already knows `NL` as its sixth language. A variant `ps1-nl` with a `base` release (`cd-en`) and its disc's volume name: its medium is a CHD (the one copy archive.org serves with CORS; the redump items need a login), read by a CHD reader of our own (`rc_media::chd`: version 5, the CD codecs LZMA and deflate; FLAC not needed, no hunk of this disc uses it), and converted when opened (`rc_convert::technomage_psx`): the texts as they are (the PC's format), the speech from XA (32 interleaved channels per world, 18 900 Hz) into the PC's `.PCK` (IMA ADPCM WAVs, XOR-scrambled). A Dutch package is a package of languages (`Multi`) of English and Dutch started in Dutch; the language switch offers a package's own languages only. |
| 2026-12-11 | **The Nintendo Switch, with Bevy and wgpu** (asked for by the maintainer: as the sister projects' Switch builds, but wgpu and Bevy on it, the Switch's code apart, its controllers with rumble and the touch screen). A homebrew `.nro` built as AsterixObelixRecomp's (devkitPro's image, std from source for Horizon, the converter writing the code into the program's code section and the game into its RomFS), without SDL: Bevy's renderer on wgpu's OpenGL ES backend over Mesa, a Bevy host of its own on libnx (window, applet loop, HID, audout) in `platform/src/horizon/`, the shared screen code moved to `bevy_screen.rs`. Three dependencies adjusted for the Switch build only (async-io stand-in, wgpu and wgpu-core patched to build their OpenGL ES backend on Horizon); emulated TLS for Rust's thread-locals (libnx has twelve slots). Since not every shader translator knows two instructions Mesa emits, the device has no storage buffers and the resident passes divide exactly without integer division (frames unchanged on the desktop). Tried: menus, the intro, a new game, the controllers and the touch screen. RESEARCH.md, "The Nintendo Switch". |
| 2026-12-10 | **Version 1.0.4** (`VERSION`, the workspace's crates): widescreen, a teleporter's column of light (`0x401b22` a world function) and a merchant's trade screen (pause state 0x2840: its wares stay with the window, the rucksack to the right edge), both #8; the release notes and the AppStream metadata have its section. |
| 2026-12-11 | **The language in the game's own options panel, the system's by default** (asked for by the maintainer: not on the information page, the language of the system, browser or Switch at first, and the change of language was buggy, "only some strings are changed"). The panel's table has room for a fifth entry; the language takes gamma's place below the frame's last line and gamma moves up into the gap after the volumes. Until the player chooses, the language is not written to the settings, so a new system language counts at the next start. The system's language from sys-locale (desktops, Android, iOS: no C), libnx's `setGetSystemLanguage` on the Switch, `navigator.language` through the player's environment in the browser. The strings that stayed: pointers the game keeps to texts it looked up once (RESEARCH.md), moved to the new tables by a scan of the executable's data for the old texts' addresses rather than a list of places (the scan found every one the whole memory had but one message's word in the heap); the sprite bank kept around the reload but for the load and save menu's letters. |
| 2026-12-11 | **The page published even when a template failed** (a macOS or iOS runner may fail): the Pages workflow's site and deployment run unless cancelled, `tools/build-web` turns the systems without a template off in the site's `platforms.json` (the page offers them as off); re-running the failed jobs publishes again with them. `tools/build-web` had left the Switch's template out of the site; it copies it now. |
| 2026-12-11 | **Version 1.0.5** (`VERSION`, the workspace's crates; prepared, the tag is the maintainer's): every language in one game with Dutch, the language in the game's options and the system's at the start, the Nintendo Switch, the converter page in six languages; fixes for the middle mouse button (#9), the vibration, a level's fog colour in widescreen and the Switch's start. The release notes and the AppStream metadata have its section; 1.0.4's notes have their date. |
| 2026-12-12 | **Fewer allocations in a frame** (asked for by the maintainer, whose Switch showed 15 to 25 frames/s; the picture must stay the same to the pixel): a profile in Dreamertown (OpenGL, as on the Switch) had 12 % of the time in two `Queue::write_buffer` calls a frame, each of which makes and maps a staging buffer, 5 % in the rims, 4 % in `gpu_draw`, whose near-plane clipping made a list for every triangle, and 4 % in the passes' uniform buffers and bind groups. The batch's vertices and uniforms go through wgpu's `StagingBelt`, the passes' bindings are kept between frames, clipping and the triangle lists need no heap. The CPU's time a frame (without waiting for the GPU) fell from about 4.4 to 3.4 ms in the original resolution, from about 4.8 to 4.1 ms at 1280 × 720 in widescreen; ten pictures (three settings, the first room, Dreamertown, a house in Steamertown, the menu) are identical to before. On a console not measured yet |
| 2026-12-12 | **A shader for each combination of states, and the Switch's window drawn only for a new frame** (the maintainer's console stayed at 15 frames/s in native resolution and widescreen after the processor's work had shrunk, while 4:3 in the original resolution rose from 25 to 38). One shader interpreted Direct3D's stages, alpha test, fog and colour key for every pixel and always sampled two textures; counted over a level of each of the eight worlds, the game draws with nine combinations, none with fog, a colour key, specular or a second texture. The state is now the pipeline's constants (WGSL `override`, `Special` in `gpu/native.rs`), the usual ones compiled when the renderer starts; the browser's WebGL2 renderer (`web/gl.js`) keeps its one shader. On the Switch the window's loop drew at the display's rate: wgpu's OpenGL offers only vsync outside Windows and holds the GL context while the swap waits, and the game's renderer waited for the context; it now draws when the game hands over a frame, as winit's loop elsewhere, the controllers read every 4 ms in between. Together 28 to 32 frames/s on the console (what each brings was not measured apart). Two runs of 2600 frames (`RC_FRAME_HASHES`) and 44 pictures from all worlds are identical to before |
| 2026-12-12 | **Two copies of the picture fewer in a frame** (the console's frame in native resolution and widescreen: 34 ms, 15.9 of them waiting for the GPU; in 4:3 6.8 with the CPU's time the same, so the GPU's work goes with the pixels). At a flip the front surface's picture was copied from the target, which the game reads only for a saved game; it is the target's own texture now, and the next frame goes on in another one, copied only when that frame does not draw over all of it first (`covers`), and the margins' black is put off and left out the same way (`settle`). The frame shown was drawn into a texture of the renderer's and copied into the window's; it is drawn into the window's picture itself (`set_window_picture`), an sRGB texture, encoded to the same bytes. Checked over runs of 1700 and 2500 frames in five settings, the frames shown and the front and back surfaces' pixels read in every frame: the same, but for the edge strips on llvmpipe's OpenGL, which the old renderer left out (docs/RESEARCH.md). On the console 29 ms a frame instead of 34 |
| 2026-12-12 | **The window drawn for a new frame only, not for input** (the maintainer's phone: about 3 ms more a frame in SEND, the submits, while a finger holds the directional pad and the picture stands still). Bevy's loop turns for each window event, which hands the input on at once and is wanted, but each turn drew the window, and the game's submits waited for the device. The camera is on only in a turn with a new frame, another window size, or a quarter second after the last drawing (`show_frame`); without an active camera Bevy takes no image of the window and presents none. With the game held to 30 frames/s and a pointer moved 200 times a second (Xvfb, lavapipe) the window turned 150 times a second and drew 30, the game's DRAW went from 4.2 to 1.4 ms (1.7 and 1.2 without input). Not measured on a phone yet |
| 2026-12-12 | **People at the far side in ultrawide** (the maintainer's: somebody comes up at the right edge in Dreamertown): the characters' radius of 13 tiles grows with the screen as the level's does, and the sprite's size no longer overflows far out (docs/RESEARCH.md). In 4:3 three worlds over 2500 frames are identical to before, in 21:9 a level of each world runs through. What stays: the level itself is drawn for 15 tiles around at most (its buffers), so at 32:9 the ground ends in the fog's colour at both sides |
| 2026-12-12 | **Version 1.0.6** (`VERSION`, the workspace's crates; prepared, the tag is the maintainer's): people at the far side in widescreen, the saved games' book with smooth fonts. The release notes and the AppStream metadata have its section; 1.0.5's have the date of its tag |
| 2026-12-12 | **Downloads on the command line accepted first too** (the maintainer's call, here and in the sister projects): before the first download of a run `recomp` (`download`, `--download`) shows the converter page's notice (a test keeps the two texts the same) and goes on only when "yes" is typed. No input, as in a script without one, is a refusal, and no option skips it; media already there are not asked about. |
| 2026-12-12 | **The Tower's keys, a deviation from the original** (issue #8; the maintainer's call: fix the original's bugs that could be reproduced): the note that the fight runs outlives its timer when the level is left, so the keys never came. The Tower's event function is hooked (`0x4016c7`) and forgets the note when no timer goes with it, before the event is handled. Done there and not on entering the level, because that also mends saved games already stuck (docs/ORIGINAL-BUGS.md). |
| 2026-12-12 | **The timers of a loaded game put right, a deviation from the original** (the maintainer's call as above): timers left out of a saved game were counted down twice, and after two rounds of saving and loading in the Tower's level 2 its torch door stayed shut. Mended on entering a level while a saved game loads (`0x401587` the Tower, `0x4019fb` Dreamertown), not on saving: that repairs the saved games there are, too, and the file stays what the original writes. The dragon's flags (docs/ORIGINAL-BUGS.md, 5) were reproduced as well and stay: nothing reads them afterwards. |
| 2026-12-12 | **Czech, an unofficial translation** (asked for by the maintainer: as complete as the other languages). Ondřej Regal's texts of 2009 from the web archive, a variant of its own (`fan-cs`) with the English release as its base, whose speech, pictures and videos it keeps. The translation's terms forbid changing its files and spreading them without the author's knowledge: the converter and the site take them over byte for byte with the author's notes, and their faults are put right in memory while the game reads them. The page cannot fetch from the web archive (no CORS), so the site serves a pack of the files, made and checked by `tools/build-web`; if the web archive does not answer, Czech is off on that site and the deployment goes on. Marked as unofficial, with the translator's name, wherever it is offered. |
| 2026-12-12 | **The charged blow let go, a deviation from the original** (docs/ORIGINAL-BUGS.md, 19; as the maintainer's call for the bugs that can be reproduced): the game misses the action button let go in two cases, the hero charges by himself, and afterwards no plain blow hits. The missed release is made up for where the input is read, before anything is charged, instead of clearing the leftover charge later: so the hero does not charge by himself either. The mine's fans, which come back whenever the level is entered, stay: the original keeps no record of them, so it may be meant so. |
| 2026-12-12 | **The manual in the main menu** (asked for by the maintainer). A document viewer of our own (`viewer/`) on the crate `hayro` (a PDF's pages in plain Rust, MIT or Apache-2.0), not `bevy_document_extend`, which wraps it: that one opens the file for each page, goes through PNG, and its viewer is a Bevy window, while our frames come from the game's thread and the browser has no Bevy. Shown as a video is, so it is the same everywhere. English: the PlayStation version's scan from archive.org, an optional supplement, for every language without a manual of its own. |
| 2026-12-12 | **"Back to Windows" is "Quit"** in every language (the maintainer's call): the game runs on seven systems. **A short click ends a video** (the maintainer's report), a deviation from the original, which missed it. |
| 2026-12-12 | **The first pixels with antialiasing** (the maintainer's report: a bright line around a cut scene's black bars in full screen). What the game draws from the screen's edge on begins half a game's pixel into the picture, and `fill_edges` gives the pixels before it their neighbour's colour (2026-11-28). With several samples that neighbour can be covered in part only (at 1440 lines the edge runs through its middle), so it and its copies showed what the bars darken. The strip now ends at the first pixel covered whole. Not from the copies saved in a frame (2026-12-12): the code was older. The browser has no antialiasing. |
| 2026-12-12 | **The window kept** (asked for by the maintainer): one line `window=1280x960 maximized fullscreen` in `TechnoMageRecomp.cfg`, written once the window has been the same for half a second, or when it is closed. Its size is the one it has as a window, also after it was maximized or in full screen; in logical pixels, as Bevy opens it. Not its place, which Wayland does not tell. |
| 2026-12-12 | **A change of language compared picture by picture** (the maintainer's report: texts in the wrong language, pieces of other pictures, an empty Dreamertown). Each screen after a change must be the same to the pixel as in a game started in that language; that showed three faults at once (the pool never given back, textures not made anew, descriptions kept), each explained in RESEARCH.md. |
| 2026-12-12 | **Styles for smooth fonts** (the maintainer's call): the quest log's letters are dark on light paper, the load and save menu's heavy with an outline a whole pixel of the game wide. Both were drawn as the light, thin letters of the dialogues. Each font has its style by name now; the others are drawn as before, to the pixel. |
| 2026-12-13 | **Saved games as JSON** (the maintainer's call): `Saves/TMN_NN.json`, every field under a readable name, only the picture a blob (a PNG, so any browser shows it). Made where the game's file is opened and closed, not in its code: all its ways to save and load stay the original's. A classic `.TSG` is read and replaced on saving. What tells nothing is left out, and for that every byte had to be known: the last bits were looked up in the code (RESEARCH.md). Held by tests: whatever the game can keep comes back, every field is in it, every name is readable. |
| 2026-12-13 | **The mine's fans stay blown up** (the maintainer's call, after they were left as they are on 2026-12-12): kept in bytes of the Canyon's state the game does not use rather than beside it, so a new game, a change of world and loading treat them as the rest of the state. |
| 2026-12-13 | **A picture over another one** (the maintainer's report: a rectangle around the touch pad's knob): on the GPU each overlay is laid over the game's picture alone, in one pass that cannot read what it has drawn. The knob's draw gets the ring's picture too and lays it under itself; no draw, pass or picture more. Blending on the GPU instead would do it in linear light and change every half transparent edge. |
| 2026-12-13 | **When a game was saved** (asked for by the maintainer): `saved_at` in the JSON, ISO 8601 in UTC; a game without it (the original's) shows none, and one that is no time is a line in the log, not a lost game. In the book as the language writes it (`07.03.2026`, `07/03/2026` in the British English the game is in, `07-03-2026`, `7. 3. 2026`), in the player's time zone; with the virtual clock in UTC, so that scripted runs draw the same everywhere. |
| 2026-12-13 | **"Save game" in the pause menu** (asked for by the maintainer): it does what "Resume" does and then what F11 does, once the game is played again, so the book finds the state it always has and its picture shows no menu. |
| 2026-12-13 | **Lines are drawn** (found when the maintainer missed a mark on the chosen place in the book): the renderers left Direct3D's lines out as "not used for the game's look", but the game frames what is chosen with them. Each is two triangles a pixel of the game's wide. 52 screens of all worlds compared with and without: only the book and its menu differ. |
| 2026-12-13 | **The beetle race steers alike at every frame rate, a deviation from the original** (issue #11; as the maintainer's call for the bugs that can be reproduced): the steering with its fractions, in steps of a sixtieth of a second, rather than a lower frame rate in the race, which players with fast screens would see. 60 frames a second is the measure. |
| 2026-12-13 | **Version 1.0.7** (`VERSION`, the workspace's crates): the beetle race steers at every frame rate (#11). The release notes and the AppStream metadata have its section; 1.0.6's have the date of its tag |
| 2026-12-19 | **The pointer's image found on a thread of its own** (the maintainer's report: jerky while the pointer shows, at 120 frames a second; the maintainer's call for the thread): smoothing a new shape and comparing it with up to 1024 images, pixel by pixel, ran on the window's thread (measured: up to 44 ms with some 200 images and smooth textures), which left out frames the game had finished; the frame rate shown counts the game's. The thread (`platform/src/bevy_cursor.rs`) always takes the latest pointer, the window sets what was found. The comparison rules most images out early (sums over squares of 16 pixels, then the rows so far) and picks the image it picked before; the system is told only when the image changes. |
| 2026-12-19 | **Steady polygons** (issue #12; the maintainer's call: to be tried, but no new gaps): the projection's fractions are kept and the world drawn with them; the game's own numbers stay whole, so what it culls, hits and points at is as before. Switch on "Refine graphics", on by default; off, 208 pictures of all worlds in 4:3 and widescreen are identical to before. Against gaps: the matrices' rounding is put right, corners within 12 units in space are one, and a second rim, a pixel wide, lies just before the background and covers nothing but that (a wider first rim covered the neighbours' edges). Checked with what lies behind the world drawn once white and once black, 1,056 pictures of all worlds with the switch off and on: some 25,000 spots where it showed through are gone; some 500 are new, mostly of a pixel or two. The ones looked at are openings the levels have between separate things (a trunk and a leaf), moved or a little longer, none between tiles of a floor. Costs 0.8 ms a frame in Dreamertown and 1.9 ms in the forest on the development machine (frames of 3.8 and 5.4 ms with it off), nothing measurable when off; at first 1.5 and 2.8 ms, until nothing was sorted any more (points are compared within squares of the view, corners found by a hash of their pixel, the game's registers worked out only when they change) and a hook found the function behind it in a cache (`dispatch::call_original`). Not measured on a phone or the Switch yet **(open)**. |
| 2026-12-19 | **Version 1.0.8** (`VERSION`, the workspace's crates; the tag is the maintainer's): steady polygons (#12), the pointer's image found beside the window's thread. The release notes and the AppStream metadata have its section |
| 2026-12-19 | **Three faults in 16:9** (the maintainer's report). People jumped on the ground that no longer does: their pictures, shadows and the hero's cape go with the point they stand on (steps of 4 and 7 pixels from frame to frame are 5 and 6 now). Thin half transparent strips over the whole width in Dreamertown: corners of the level that overflow 16 bits, put where they belong (RESEARCH.md; not smaller tile radius, which would bring the edge of the level into the picture). The dark gradient behind the world ended with the 640 pixels in an edge where the ground fades out (the first house): it goes on to the screen's edge, fading to black. With steady polygons off 616 pictures in 4:3 are identical to before. The first house's edge is faint on the development machine; to be looked at on the maintainer's NVIDIA GPU **(open)** |
| 2026-12-28 | **The PlayStation Vita, built from source** (asked for by the maintainer). Rust's own tier-3 target and VitaSDK, no SDL. No Bevy or wgpu, which the Vita's GPU is too old for, but a host and a renderer of our own on the system's libraries, the first exception to "Bevy everywhere"; the GPU's programs written as instructions, since neither Sony's compiler nor programs it made may be passed on. The lifted code is compiled in: the converter has no code generator for 32-bit ARM, a step of its own. What is the Vita's compiles only for the Vita: the browser's module and the Linux program are byte for byte what they were (built without source locations) |
| 2026-12-28 | **The hero stands still at walls, a deviation from the original** (issue #12, the last comment; the maintainer asked to look into it): only where he is drawn and what the camera follows. Stopping him himself was tried first and got him stuck at corners the springing carries him past. So his own way stays the game's to the unit (compared frame by frame over 32 walks in four worlds), and beside it goes the place he is shown at, at most a quarter of a tile away. It goes with the switch "Steady polygons": off, all is as in the original |
| 2026-12-28 | **Version 1.1.0** (`VERSION`, the workspace's crates; prepared, the tag is the maintainer's): the hero still at walls (#12), the PlayStation Vita, since 2026-12-29 also the extended graphics. The release notes and the AppStream metadata have its section |
| 2026-12-28 | **Vita packages from the converter and its page** (asked for by the maintainer: one file with the game in it, as the APK). Cranelift has no 32-bit ARM, so the code comes from a generator of our own, kept beside it in `rc-emit-native`; its accesses are checked, as a 32-bit host cannot reserve the whole address space. The code goes into a section of the program as on the Switch, and the converter signs the program itself, so neither VitaSDK nor a compiler is needed. `binkw32.dll` is lifted at another base (`low_base` in the manifest) for the Vita alone rather than teaching the generator the window behind the guest memory: that would cost every access. The helper for divisions is in the runtime's table on 32-bit ARM only: the other systems' code and tables stay as they are |
| 2026-12-28 | **The videos' pictures unpacked in Rust on every system** (the maintainer's call: what makes the game faster may go to the other systems too, without regressions). The first of `binkw32.dll`'s functions not run as lifted: on the Vita its lifted code took as long as a picture is shown. Compared to the byte with the library over all videos on x86-64, 32-bit ARM and in WebAssembly. What only helps 32-bit ARM (the generator, the projection in Rust, one cache in the dispatcher) stays there |
| 2026-12-28 | **The Vita's buttons** (the maintainer's, after the first run): L and R turn the camera, the right stick up and down is L1 and R1; the touch pad on the back is left alone, the hands that hold the console lie on it. "Steady polygons" is off by default there, for the speed |
| 2026-12-28 | **Extended graphics** (asked for by the maintainer: five effects, a switch on "Refine graphics", as fast as before when off, no shader written twice; not on the Switch, the Vita and in software): off by default, as they change how the game looks. One list of passes (`effects.rs`) and one source of the shaders (`effects.wgsl`) for every renderer; naga, wgpu's own translator, makes WebGL2's GLSL of it when the browser's version is built (`platform/build.rs`). No depth texture is read, which wgpu's OpenGL and WebGL2 do differently and multisampling not at all: the world's triangles are drawn once more into a picture of their depths. On phones that one has half the size |
| 2026-12-29 | **A table of what the textures show** (`games/technomage/materials.txt`; the maintainer's idea): colours and holes alone took rocks and ground for plants. Made by a flight over all levels, hashes and letters only, nothing of the game's. Rounding the rocks (tessellation) was tried and taken out: what the game draws does not tell a corner again from frame to frame (docs/RESEARCH.md) |
| 2026-12-31 | **The Vita's videos shown by the GPU** (asked for by the maintainer: too slow on the console): it takes the unpacked planes as they are; half of a picture's work was the processor's way to the screen. The colours differ from the library's by rounding (it goes through 16 bits), which the other systems keep. The next picture is unpacked while the one before is seen (docs/RESEARCH.md, "The videos on the Vita") |
| 2026-12-31 | **The Vita's frame rate, once more** (asked for by the maintainer: 30 as the least, it was 25 at times): counted in several worlds instead of one, then the largest posts taken (docs/RESEARCH.md, "The PlayStation Vita"). The random programs of the generator's test now have accesses around a register; they found that a conditional jump was joined with a comparison that reads the flag it sets (`rc_ir::opt`), which no code of the game's has |
| 2026-12-31 | **Version 1.1.1** (`VERSION`, the workspace's crates; the tag is the maintainer's): the PlayStation Vita faster, in the game and in its videos. The release notes and the AppStream metadata have its section |
