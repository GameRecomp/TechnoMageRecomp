# Development

## Requirements

- Rust stable (`rust-toolchain.toml` installs `rustfmt`, `clippy` and the `wasm32-unknown-unknown` target).
- Nothing else: no C compiler, no SDL. CMake (3.25) and Ninja only for the optional IDE front end below. On Linux Bevy needs the usual system libraries (Vulkan or GL driver,
  X11 or Wayland, ALSA or PulseAudio/PipeWire, udev for gamepads) and their development packages to build.
- For the browser build: `wasm-bindgen-cli` matching the crate version (0.2.130), for the converter page's
  module; the player itself needs none.

## Inputs

Put the media into `orig/` (git-ignored), or let the recompiler download them:

```sh
cargo run -p rc-cli --release -- download --dest orig technomage de   # archive.org, checked by SHA-256
cargo run -p rc-cli --release -- extract orig/2004-03.BIN               # → orig/technomage/cd-de/
```

The other languages the same way (`en`, `fr`, `it`, `es`); `extract` takes their medium (`TECHNOMAGE.mdf`,
`TECHNOMAGE.ISO`, `tecnomage.img`, `TechnoMage_PC_CD_2000_ES.tar.001` with its `.002` beside it) and the cover CD
beside it for the executable. The Spanish CD is a 7z inside a tar in two parts: its image is unpacked into memory
first (about a minute).

## Build and run

```sh
cargo run -p rc-cli --release -- lift orig/technomage/cd-de   # → generated/technomage/ (16 shard crates)
cargo build --release -p technomage                      # about 7 minutes; dev builds about 5
target/release/technomage --game-dir orig/technomage/cd-de
```

The English variant runs the same way from `orig/technomage/cd-en` (`recomp extract` puts the German
executable and `TECHMAGE.CFG` with `LANGUAGE=1` there). A build without lifted code (`RC_NO_GENERATED=1`) is
the template the converter puts its Cranelift code beside; it runs a package's `data/code-<target>-….bin`.

### Options of the program (environment)

| Variable | Effect |
|---|---|
| `RC_GAME_DIR` | the installed game (same as `--game-dir`) |
| `RC_USER_DIR` | where saves and `TechnoMage.ini` go (default: the platform's data directory) |
| `RC_HEADLESS=1` | no window (same as `--headless`); frames only for screenshots |
| `RC_RENDERER=soft` | Direct3D in the software rasterizer instead of wgpu |
| `WGPU_BACKEND=vulkan` (or `gl`, `dx12`, `metal`) | the graphics backend, for the window and the headless renderer alike (headless otherwise takes any: OpenGL in a virtual machine with llvmpipe, which misses some copies, docs/RESEARCH.md); without it the window follows the settings' `renderer=auto` (the default: Vulkan, Direct3D 12, Metal; on Windows Vulkan, Direct3D 12 only with DXC's `dxcompiler.dll`, else OpenGL) or `renderer=opengl` in `TechnoMageRecomp.cfg` |
| `RC_FRAMES=n` | end after `n` presented frames |
| `RC_SCREENSHOT=file.ppm`, `RC_SCREENSHOT_FRAME=n` | write frame `n` (default: the first) |
| `RC_INPUT="frame:key …"` | scripted input (`a-b:lbutton`, `a-b:rbutton`, `a-b:mbutton`: a mouse button held from frame a to b, as the window's mouse reports it): `esc enter space ctrl alt c v z x m i s q tab f1 f2 f3 f4 f11 f12 up down left right click@x,y move@x,y`, a touch screen's finger `finger@id,x,y` (down), `fmove@id,x,y`, `fup@id,x,y` (`rc_platform::touch::finger`) (`a-b:key` holds a key from frame a to b, `a-b:key+` with the window's repeats each frame), the gamepad held four frames: `pad-square pad-triangle pad-cross pad-circle pad-l1 pad-l2 pad-r1 pad-r2 pad-select pad-start pad-left pad-right pad-up pad-down`, an on-screen button at `tap@x,y`; `fullscreen` switches between window and full screen as F11 does; `point@x,y` moves the pointer to a point of the screen with its margins (`move@` and `click@` take the game's coordinates) |
| `RC_LEVEL="frame:world,stage,entry …"` | scripted runs: from that frame on (the first one in a level) through a door into that level, as the game's own doors go (`1100:2,16,0`: a house in Steamertown; a change of worlds plays a video first, about 300 frames with `esc`; leave at least 60 frames between two) |
| `RC_CPU_BOOST=0` | Nintendo Switch: the CPU's clock left as the system gives it (by default raised from 1020 to 1785 MHz while the game runs, `platform/src/horizon/clock.rs`; the log says which) |
| `RC_TEXTURE_BUDGET=160` | the MiB the game's textures may take on the GPU (by default 160 on the Switch, 384 on phones, 1024 else); past it the ones used longest ago are dropped |
| `RC_GUEST_CHECKED=1` | guest memory checked up to `GUEST_TOP` (2 GiB on a desktop; the Switch has it so, up to 768 MiB): an access beyond it stops with its address and a backtrace naming the lifted function, instead of reading the rest of the 4 GiB reserved on 64-bit hosts |
| `RC_VIDEO=cpu` | PlayStation Vita: the videos' colours and size made by the processor, not the GPU |
| `RC_SYSTEM_LANGUAGE=de-DE` | the system's language as a language tag (a package of every language starts in it until one is chosen); in the browser the player sets it from `navigator.language` |
| `RC_PAD_STYLE=playstation\|xbox\|nintendo`, `RC_TOUCH=1` | scripted runs: the gamepad's buttons as that maker's; touch as the input in use (the on-screen buttons shown) |
| `RC_WINDOW_SIZE=WxH` | the window's size at the start (scripted runs: another window's proportions; otherwise as it was left, `window=` in the settings file, at first 1280 × 960) |
| `RC_RENDER_OUTPUT=WxH` | without a window: the window size native resolution and widescreen follow (scripted runs) |
| `RC_AUDIO=alsa` | Linux: the sound through Bevy's audio (ALSA) rather than straight to PulseAudio or PipeWire's server for its clients (`libpulse-simple`, loaded at run time; ALSA when it is missing) |
| `RC_CLOCK=virtual` | the guest's clock advances by frames (reproducible runs; smooth textures and fonts are enlarged at once, not in the background) |
| `RC_TRACE=imports,files,fps,debug,rumble` | trace import calls, file opens, frame rate and where its time goes, `OutputDebugString`, the force feedback's strength |
| `RC_TRACE=profile` (`RC_PROFILE=file.csv`) | a frame profiler: per frame the time of each section (game code, Direct3D recording, the GPU batch's read, upload, wait and write-back, the picture with native resolution, presenting, copies, sleeps), one CSV line a frame (`hle::profile`) |
| `RC_EXTENDED_ONLY=n` | of the extended graphics one effect alone: 1 glow, 2 shade, 3 mood, 4 light, 5 water, 6 grass; 9 none, the picture then as without them, to the byte (not in a browser) |
| `RC_GPU_RESIDENT=0` | every Direct3D batch read back into guest memory and the frame shown from there, as before the frame stayed on the GPU (to compare) |
| `RC_GPU_SYNC=1` | wait for the GPU at each frame's end (measuring its work with `RC_TRACE=profile`) |
| `RC_WINDOW_SHOT=frame:file.ppm` | the window's picture as Bevy rendered it, once that frame has been shown (under `xvfb-run` too, where a screen capture shows no Vulkan window) |
| `RC_FRAME_HASHES=file` | a line per frame shown: its size and a hash of its pixels; two scripted runs (virtual clock) before and after a change compared frame by frame show any change in the picture |

A scripted run to the first room of a new game:

```sh
RC_HEADLESS=1 RC_INPUT="20:esc 60:esc 100:esc 140:esc 180:esc 220:esc 300:enter 360:esc 420:esc 480:esc 540:esc 600:esc 900:ctrl 960:ctrl" \
  RC_FRAMES=1100 RC_SCREENSHOT=room.ppm RC_SCREENSHOT_FRAME=1090 RC_TRACE=fps target/release/technomage --game-dir orig/technomage/cd-de
```

## The project's changes to the game

`games/technomage/src/patches.rs` (also compiled into the browser player) wraps functions of the game that
`[binary.patch] hooks` in `game.toml` lists: the lifter routes calls to them through the dispatcher, where
`patches::register` installs the wrappers, and a wrapper runs the game's own function with
`dispatch::call_original`. Changing the list needs a new lift: the lift writes what it applied
(`lift-inputs.txt` beside the lifted code), a cargo build stops when that is not what `game.toml` has
(`rc_manifest::stale_lifts`), and the CMake build lifts again by itself. What the hooks touch is in RESEARCH.md ("The pause
menu, the options panel and the texts"). So far two entries in the pause menu (its box grows by their lines), each
opening the options panel with lines of its own: "Configure graphics" (the switches
"resolution" (original, 1.5, 2, 2.5 or 3 times the game's 640 × 480, native: as large as the window shows; `resolution=` in the settings file), "widescreen", "antialiasing", "frame rate limit" (unlimited, 30, 60, 90, 120 frames a second,
vsync; `rc_platform::pace` at the flip, the window's present mode) and "show frame rate" (off, on, extended: with where a frame's
time goes, in ms averaged over half a second: the frame, the game's code, Direct3D on the CPU and of that the submits to the GPU (SEND: a busy GPU
or the window's own work holding the device shows there), the GPU waited for,
showing the frame, the game's sleeps; `hle::profile`), kept in `TechnoMageRecomp.cfg` in the
user directory; `rc_platform::render`, the HLE's shadows of the screen's surfaces in `d3d.rs`, the margins of the
screen's surfaces in `ddraw.rs` with the patches' world on the wider screen, multisampling in the GPU renderer,
`rc_platform::fps`) and "Show information" (the render resolution, this program's version, build time and commit, the
platform, the game's version and language, and the switch
"developer menu": with it the pause menu gets an entry
"developer menu" of ours, its page "full equipment" and the game's own developer entries, the cheat mode (mortal,
invincible, god) and "start in level" with 37 levels of all worlds). Their texts are in a table in the game's seven languages (Czech without accents, which the game's fonts lack). The build time
and commit come from `games/technomage/build_info.rs`, which both build scripts include (`SOURCE_DATE_EPOCH` fixes
the time; `-dirty` marks uncommitted changes). With a window the mouse pointer is a hardware cursor (RESEARCH.md,
"The mouse pointer", "The ordering table"; `rc_platform::cursor`): `RC_TRACE=cursor` counts its images, and
`RC_SCREENSHOT` also writes the cursor shown then as `<file>.cursor.pam` (RGBA).

**The manual** is the main menu's third entry (`patches::menu_open`, `main_chosen`; `games/technomage/src/manual.rs`
picks `Handbuch.pdf` or `Manual.pdf`, the chosen language's folder first). `viewer/` (`rc-viewer`) shows it: a document
over the game as a video is, on the game's thread until it is closed. It knows no game: `view.rs` is what is shown and
how input moves it (tested without drawing), `pages.rs` the pages as pixels (the crate `hayro`, plain Rust, on a thread
of its own; in a browser between two frames), `draw.rs` the picture. Meanwhile `rc_platform::capture` takes the input,
the fingers as they are. Scripted runs reach it with the same `RC_INPUT`, and `scroll@1` (the wheel's notches down).

## Saved games: `tmsave`

The game's saved games are JSON (`Saves/TMN_NN.json`), so for most things a text editor does: names left out are 0, a name
that means nothing is told in the log. `games/technomage-save` holds the form (`src/json.rs`) and every byte of the original's
(`src/schema.rs`, `src/worlds.rs`; RESEARCH.md, "Saved games"). `tmsave` reads both, checks and changes them, for tests
that need a game in a given state:

```sh
cargo build --release -p technomage-save
target/release/tmsave show 1                     # slot 1 of the user directory (RC_USER_DIR), or a file
target/release/tmsave set 1 items.GOLDCOIN=5000 bag[0]=HEAL_POTION items.HEAL_POTION=5 character.level=5 character.xp=51000
target/release/tmsave check 1                    # the game's rules: errors (exit 1) and warnings, mistyped names
target/release/tmsave export 1                   # as JSON
target/release/tmsave convert 1 TMN_01.TSG       # into the original's form, or back (by the file's name)
target/release/tmsave diff 1 2                   # the fields that differ (also the level bitfields' bits)
target/release/tmsave schema character.          # offset, type, path, meaning
```

The editor's own item, world and level names come from the game's own `TechnoMage.exe` (`--exe`, `RC_GAME_DIR` or
`orig/technomage/cd-de`); nothing of the game is in the editor. Paths name the schema's fields (`items[51]` or
`items.GOLDCOIN`, `slots[4].door[1]`, `world.x66`); `set` takes numbers, the names a field knows and hex for byte
fields, writes in place (or `-o`) and warns of the rules the result breaks. A scripted run can load a slot
through the book: `… 300:down 330:enter 420:left 440:left 460:left 480:enter 520:enter 560:left 580:enter` after
the intro keys loads slot 1.

## Convert (what players run)

```sh
RC_NO_GENERATED=1 CARGO_TARGET_DIR=target/template cargo build --release -p technomage
curl -fsSL -o target/appimage-runtime \
  https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-$(uname -m)
cargo run -p rc-cli --release -- template --game technomage --system linux \
  --shell target/template/release/technomage --runtime target/appimage-runtime \
  --icon tools/icons/technomage.svg -o templates/TechnoMage-linux.zip
cargo run -p rc-cli --release -- convert orig/2004-03.BIN --templates templates --system linux
```

`convert` reads the medium (and its supplements beside it), lifts and compiles the code with Cranelift, and
writes a package that runs on its own: the program, `data/game/` (the installed files and the CD's folders) and
the code; a zip, for Android an APK, and for Linux one AppImage holding everything (the converter page makes
the same). The AppImage is the AppImage runtime (type2-runtime, static, MIT; the template carries the one for
its machine) followed by a SquashFS image that `rc_convert::squashfs` writes itself, uncompressed (the game's
files are mostly compressed already, and a browser needs no compressor): `AppRun` (the shell, which finds
`data/` beside it), the desktop entry, the icon and the AppStream metadata (below), `data/code-*.bin` and
`data/game/`. The image's tables are laid out from the file list first, so the files stream straight in. It
needs FUSE to start; without it `--appimage-extract-and-run`. A template made without `--runtime` gives a zip
as before.

**Every language in one package**: `convert` given the media of all seven languages (`recomp download … technomage
all` fetches them; `convert --download technomage --language all` does both) writes one package
(`rc_convert::install::Multi`, the manifest's `[multilang]`): the English install whole (with the cover CD's
executable and sound banks), and of the other six only the files `game.toml` lists for each, below
`data/game/lang/<language>/` (their CD folders in its `cd/`), and `recomp-languages.txt` naming the languages, English
first. Only the English medium takes its supplements; the others' other files are not read. The runtime's file
system (`rc_runtime::vfs::set_language`) looks in the chosen language's folder before the install's. The game
starts in the system's language if the package has it (`rc_platform::system_language`: the desktop's or the
phone's locale through sys-locale, the Switch's system language through libnx, the browser's `navigator.language`,
which `web/player.js` hands over as `RC_SYSTEM_LANGUAGE`; that setting also stands in for it in scripted runs), else
in the package's first (English), until the player chooses one: the game's own "Options" panel has a fifth line,
"Language" (`patches::change_language`: the game's own loaders run again for its texts and the pictures it loads at
the start, and the pointers the game keeps to texts it looked up once are moved to the new ones, RESEARCH.md "Every
language in one package"), kept in `TechnoMageRecomp.cfg` (`language=de`) only once chosen. The converter page's "All languages" does the same
(`rc-web`'s `convert_all`, `plan_web_all`, `convert_web_all`); `tools/web-test/flow.html?lang=all` runs it in the
browser. To try one without a shell template: a template from any file (`recomp template --game technomage
--system linux --shell FILE -o t.zip`), `convert --template t.zip --out all.zip` with the seven languages' media, and the game
from it with `target/release/technomage --game-dir <unpacked>/TechnoMage/data/game`.

**Dutch** comes from the PlayStation disc (variant `ps1-nl`, its base `cd-en`): `recomp download … technomage nl`
fetches the English release (with its supplement) and the disc's CHD, and `convert --language nl` with both makes a
package of English and Dutch started in Dutch (`--language` names the language a package of several starts in).
The CHD is read by `rc_media::chd` and converted when it is opened (`rc_convert::technomage_psx`, about 12 s): the
texts as they are into `lang/nl/Txt/NL/`, each world's speech from its XA stream into `lang/nl/cd/Spc/<world>.PCK`,
and `techmage.cfg` (`LANGUAGE = 5`). `RC_PSX_DISC=<disc> RC_PSX_OUT=<folder> cargo test -p rc-convert --release --
--ignored convert_a_disc` writes those files from a disc (a CHD or a raw `.bin`) for a look. The options panel's
language offers a package's own languages (`recomp-languages.txt`).

**Czech** comes from an unofficial translation (variant `fan-cs`, its base `cd-en`, its `translator` named in the
manifest; docs/TARGETS.md has the author's terms): `recomp download … technomage cs` fetches the English release
and the translation's zip from the web archive, `convert --language cs` makes a package of Czech and English.
`rc_convert::technomage_cs` takes the text files out of the installer as they are into `lang/cs/Txt/Eng/`. For the
game Czech is English (`patches::program_language`) with another folder, and the runtime passes the text files
through `czech::mend_file` while they are read (`rc_runtime::vfs::set_filter`). `recomp translation ZIP -o PACK.zip`
makes the pack the converter page downloads from its own site; `tools/build-web` does it (the zip from the web
archive, or `TRANSLATION_ZIP=<file>`) and checks both against the manifest. Without it the site has Czech off
(`language-cs` in its `platforms.json`), the rest works. `tools/web-test/flow.html?lang=cs` runs it in the browser.

### Linux: AppStream and the desktop entry

The game's desktop integration is in `games/technomage/linux/`, named by its application id
`io.github.gamerecomp.technomagerecomp` (reverse DNS, as AppStream wants it; Android's package has the same,
and the window gives it to the desktop as Wayland's app id and X11's `WM_CLASS`, `technomage::APP_ID`):

- `<id>.metainfo.xml`: the AppStream metadata, in English, German, French, Italian, Spanish, Dutch and Czech (`xml:lang`):
  name (each CD's own title), summary, description, keywords, the releases with their notes; the licences
  (metadata CC0-1.0, the project MIT), the developer, the links (homepage, issues, repository, help, FAQ,
  contributing), the launchable desktop entry, the categories, the game's languages, the controls
  (keyboard and pointer recommended, gamepad and touch supported), the smallest display, offline only, the
  memory, the OARS content rating (fantasy violence, moderate) and the branding colours. It has no screenshots
  (they would show the game's art, which the repository never holds) and no update contact (an e-mail address).
- `<id>.desktop`: the desktop entry, with the same names, a generic name, comment and keywords in the seven
  languages, `StartupWMClass` (the window's id), `SingleMainWindow` and `PrefersNonDefaultGPU` (the discrete GPU
  of a laptop with two).

`recomp template --runtime … --icon …` puts them into the AppImage template's AppDir, and with them the icon:

| In the AppDir | From |
|---|---|
| `<id>.desktop`, `usr/share/applications/<id>.desktop` | the desktop entry, with `X-AppImage-Version` the converter's version added |
| `usr/share/metainfo/<id>.metainfo.xml` | the AppStream metadata |
| `<id>.svg`, `usr/share/icons/hicolor/scalable/apps/<id>.svg` | `--icon` |
| `.DirIcon`, `usr/share/icons/hicolor/256x256/apps/<id>.png` | `--icon`, drawn at 256 pixels |

AppImageLauncher, appimaged and software centres take the name, icon and description from there. A game
without `linux/` gets a plain desktop entry named after it, as before.

**A new version**: add its `<release>` (version, date, notes in the seven languages, its GitHub release page) at
the top of `<releases>`; a test (`rc-cli`, `the_linux_files_name_this_version`) fails while the newest release
is not the workspace's version. Check both files after a change:

```sh
appstreamcli validate --pedantic games/technomage/linux/*.metainfo.xml
desktop-file-validate games/technomage/linux/*.desktop
```

The systems are `windows`, `linux` (x86-64), `windows-arm64`, `linux-arm64`, `macos`, `android` and `ios` (macOS: an
app bundle, `TechnoMage.app`, its shell universal and signed ad hoc on the macOS runner; iOS: an unsigned IPA, the
game's code written into the shell program's section `__TEXT,__rcode` (`rc_convert::macho`), for a sideloading
tool such as AltStore or Sideloadly to sign and install; the iOS shell is built with
`cargo build --profile dist -p technomage --target aarch64-apple-ios` on a Mac with Xcode, its template made with
`recomp template --system ios --icon tools/icons/technomage.svg`, which draws the app's icons from the SVG). A template is
the shell built on that machine (CI builds the ARM64 ones on GitHub's `ubuntu-22.04-arm` and `windows-11-arm`
runners); the converter itself compiles the code for any of them on any machine (Cranelift's targets
`x86_64-sysv`, `x86_64-windows`, `arm64-linux`, `arm64-windows`, `arm64-apple`).

**Linux builds on the oldest Ubuntu runner.** A Linux program needs the glibc it was linked against or a
newer one: built on `ubuntu-latest` it refuses older systems ("GLIBC_2.xx not found"). The Pages and release
workflows build the Linux shells and the converter on the oldest Ubuntu GitHub still offers (`ubuntu-22.04`,
`ubuntu-22.04-arm`, glibc 2.35); when GitHub retires it, move to the next oldest, never to `ubuntu-latest`.

**Caches.** Every Rust job restores `~/.cargo` and `target/` with `Swatinem/rust-cache` (keyed by the toolchain,
the host and `Cargo.lock`). Only runs on `main` save them, so branches and pull requests do not crowd out the
10 GB the repository gets. The Pages and release builds of the shells share a key (`dist`), as do their
Android jobs (`android`): a version tag restores what the last Pages run on `main` built and saves nothing.

**Superseded runs.** A new CI run cancels the one still running for the same branch or pull request
(`concurrency`, keyed by the workflow and the ref); a new Pages run cancels the one before. Release runs are
never cancelled.

### Windows under Wine

A Windows shell can be built and tried on Linux without Windows' SDK: the GNU target with MinGW, then a template
and a package as above, run with 64-bit Wine (`wine64`; Debian's packages can be unpacked with `dpkg-deb -x`
where there is no root, with `zlib1.dll` from `libz-mingw-w64` beside Wine's DLLs).

```sh
rustup target add x86_64-pc-windows-gnu
RC_NO_GENERATED=1 CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
  cargo build --release -p technomage --target x86_64-pc-windows-gnu
cargo run -p rc-cli --release -- template --game technomage --system windows \
  --shell target/x86_64-pc-windows-gnu/release/technomage.exe -o templates/TechnoMage-windows.zip
cargo run -p rc-cli --release -- convert orig/2004-03.BIN --templates templates --system windows
```

The releases are built with MSVC on GitHub's Windows runners; the program is the same apart from the C runtime.
`WGPU_BACKEND` picks the backend there too (under Wine, Direct3D 12 goes through vkd3d).

### Android

```sh
export ANDROID_HOME=~/Android/Sdk ANDROID_NDK_HOME=$ANDROID_HOME/ndk/<version>
tools/build-android build/TechnoMage-shell.apk          # arm64-v8a and x86_64, unsigned
cargo run -p rc-cli --release -- template --game technomage --system android \
  --shell build/TechnoMage-shell.apk -o templates/TechnoMage-android.zip
cargo run -p rc-cli --release -- convert orig/2004-03.BIN --templates templates --system android
```

The shell is the same program built as `libtechnomage.so` (`cargo rustc --crate-type cdylib`, without lifted
code) in Android's `NativeActivity`; `tools/build-android` needs the SDK's `platforms/android-*` and
`build-tools/*` (aapt2) and the NDK (its clang links), no JDK. `convert` writes `TechnoMage.apk`: the shell,
the code for arm64 and x86-64 and the game's files under `assets/data/`, signed with the converter's built-in
key. On its first start the app unpacks them into its storage (`rc_platform::android`), and again when an
update brings a different `files.txt`. The program's log (stderr) goes to `log.txt` in
`Android/data/io.github.gamerecomp.technomagerecomp/files/`; `adb logcat` has Bevy's. Settings and saves are
in the app's private storage.

### Nintendo Switch

```sh
docker run --rm -v "$PWD":/src -w /src -u "$(id -u):$(id -g)" -e HOME=/src/target/switch-home \
  devkitpro/devkita64@sha256:1fc388c3a0d34bd2045a6dadcb1020e069d5f876a187fd705de14b4440c00282 \
  tools/build-switch build/TechnoMage-shell.nro                # about 5 minutes once std is built
cargo run -p rc-cli --release -- template --game technomage --system switch \
  --shell build/TechnoMage-shell.nro -o templates/TechnoMage-switch.zip
cargo run -p rc-cli --release -- convert orig/2004-03.BIN --templates templates --system switch
```

The shell is the program without lifted code as a homebrew `.nro`, built in devkitPro's devkita64 image
(`tools/build-switch`; `tools/build-switch check` only checks): Rust's std built from source for
`switch/aarch64-nintendo-switch-newlib.json` (Horizon on libnx and newlib; the nightly of
`switch/rust-toolchain.toml`, libc patched by `switch/libc-horizon-aarch64.patch`, both as in
AsterixObelixRecomp), linked with Mesa's EGL and GLES, libnx and newlib. No SDL: the window, the drawing and
the input are Bevy's and wgpu's as on the other systems, with a Switch host of their own in
`platform/src/horizon/` (all that is Switch is there; the game crate adds `src/switch.rs`, its start and code
section): `bevy_app.rs` runs Bevy without winit on libnx's applet loop and gives it libnx's `NWindow`;
`egl.rs` lets wgpu's OpenGL ES backend find Mesa's EGL, which it opens with `dlopen`; `hid.rs` reads the
Joy-Cons and a Pro Controller (the game's pad, Nintendo's buttons on its pages), their rumble and the touch
screen; `audio.rs` plays the mixer through audout. Three crates are adjusted for the Switch build alone:
`switch/async-io` stands in for async-io (Bevy's asset timer; the real one needs rustix), and wgpu and
wgpu-core get `switch/wgpu-horizon.patch` (their OpenGL ES backend on Horizon too), fetched from crates.io and
checked against `Cargo.lock`. RESEARCH.md, "The Nintendo Switch", has the findings behind each.

`convert --system switch` writes `TechnoMage-switch.nro` (the converter page: `TechnoMage.nro`): the shell with the game's ARM64 code in its code section
(`rc_convert::nro`, the format iOS's section has; homebrew may not make memory executable) and a RomFS
holding `game/` and the licences of the system libraries linked in (`LICENSES/Switch.txt`), streamed as the
files come. It goes into `/switch/` on the SD card; the homebrew menu must be opened over a game (hold R
while starting one): the guest memory alone takes 768 MiB, more than the menu from the album gives. The
program's log (stdout and stderr) is `sdmc:/switch/technomagerecomp/log.txt`, beside the settings and saves;
an `env.txt` there gives it the `RC_` options (`RC_TRACE=fps,files`).

### PlayStation Vita

```sh
export VITASDK=/usr/local/vitasdk                             # https://vitasdk.org
tools/build-vita --shell build/TechnoMage-shell-vita.zip      # a few minutes, std built with it
cargo run -p rc-cli --release -- template --game technomage --system vita \
  --shell build/TechnoMage-shell-vita.zip -o templates/TechnoMage-vita.zip
cargo run -p rc-cli --release -- convert orig/2004-03.BIN --templates templates --system vita
```

`tools/build-vita` needs VitaSDK (its gcc links, its tools pack) and takes the rest itself: the nightly of
`vita/rust-toolchain.toml` and Rust's std built for `armv7-sony-vita-newlibeabihf`. `tools/build-vita check` only checks.
The shell is the program without lifted code as the Vita's ELF, with an empty code section of 16 MiB in its text
segment (`games/technomage/src/vita.rs`), its system file and its icon.

`convert --system vita` writes `TechnoMage-vita.vpk` (the converter page: `TechnoMage.vpk`), one file with everything:
the game's 32-bit ARM code in the shell's code section, the program signed as homebrew is (`rc_convert::vita`, as
`vita-make-fself -s` does it), and the game's files below `data/game/`. Cranelift has no 32-bit ARM: the code comes from
a generator of our own (`rc-emit-native`'s `arm32`), which leaves the check of every access out for the Vita (`Options::checked`);
`binkw32.dll` is lifted at the manifest's `low_base` for it, as its own base lies beyond. The generator's test compares
random programs with an interpreter of the IR; it needs something that runs 32-bit ARM Linux programs, named by
`RC_ARM_RUNNER` (left out without it).

With the game's code from rustc instead (the `.vpk` holds lifted code either way: never pass it on):

```sh
cargo run -p rc-cli --release -- lift orig/technomage/cd-de
tools/build-vita build/TechnoMage.vpk                         # about 5 minutes, 10 MB
tools/build-vita --game orig/technomage/cd-de build/TechnoMage-full.vpk   # with the game's files, some 700 MB
```

`tools/build-vita OUT.vpk release` keeps the symbols. Without `--game` the install as `recomp extract` makes it goes to
`ux0:data/TechnoMageRecomp/game/`; a `game/` with files there goes before the package's own. The memory card needs a
package's size again while it installs. `ux0:data/TechnoMageRecomp/` is the user directory: settings,
saves, `log.txt` (what the program prints), `crash.log`, and `env.txt`, which sets the options above, a `NAME=value` a
line (`#` comments), scripted runs among them.

No Bevy and no wgpu there: wgpu needs OpenGL ES 3 at least, the Vita's GPU has the features of OpenGL ES 2. All that is
the Vita's is in `platform/src/vita/` (the start, the picture, the buttons, the sound, condition variables, the
graphics library's calls and the GPU's programs) and its renderer in `platform/src/gpu/vita.rs`, with the same calls as
the browser's. RESEARCH.md, "The PlayStation Vita", has the findings behind each. `RC_RENDERER=soft` works too, at some
3 frames a second.

## The browser (converter page and player)

```sh
tools/build-web out/site templates            # rc-web and technomage-web for wasm32, the page; templates optional
python3 -m http.server -d out/site 8000       # then http://localhost:8000/
```

The page converts in a worker and stores the game in the browser (OPFS); `play.html` plays it. Before it starts,
`play.html` has the worker make the game's code again from the stored files when the site's converter makes
different code (`code_version`; a new version, new hooks). The game's mouse pointer is the canvas's cursor there
(`cursor_js`). Settings in the player's address are the runtime's (`?RC_TRACE=fps`, `?RC_RENDERER=soft`).

Without a browser, the player runs in Node (software rendering) or in headless Firefox (WebGL2) on a game
converted for the browser (a directory with `game/…` and `code.wasm`):

```sh
cargo build --release --target wasm32-unknown-unknown -p technomage-web
RC_FRAMES=1100 RC_INPUT="…" RC_SCREENSHOT=room.ppm RC_SCREENSHOT_FRAME=1090 \
  node --experimental-wasm-jspi tools/play-node.mjs \
  target/wasm32-unknown-unknown/release/technomage_web.wasm GAME_DIR
tools/web-test/run GAME_DIR out "RC_FRAMES=1100&RC_TRACE=fps&shots=1090&RC_INPUT=…"
```

With `cfg=smooth_fonts%3D1%3Bwidescreen%3D1` the test page starts with those lines in the project's settings file.
With `hashes=1` the test page writes a hash of every frame to `out/hashes` (a line a frame); a run with
`RC_GPU_RESIDENT=0&RC_CLOCK=virtual` beside one without compares the WebGL2 path kept on the GPU with the read-back one.

Node needs version 24 (JSPI behind `--experimental-wasm-jspi`), Firefox 139 or later. `tools/web-test/flow.html`
runs the page's own flow from a built site: the release from `orig/` converted by `worker.js` into the browser's
storage, then `play.html` started in a frame (serve the site with `tools/web-test/serve.py SITE GAME OUT PORT`).
The page keeps its downloads of the CD images in the origin's private storage (`web/cache.js`, folder `downloads`,
each file under its SHA-256, checked as it comes) and takes them from there the next time; "Remove them" empties it.
`tools/web-test/cache.html` tests that with files from `orig/` (served by `serve.py`).

## VS Code (CMake)

`CMakeLists.txt` is a front end over cargo for IDEs; it compiles nothing itself (`LANGUAGES NONE`) and the
commands above stay the reference. With the CMake Tools and C/C++ extensions (`.vscode/extensions.json`),
VS Code picks a preset from `CMakePresets.json`, and `.vscode/` has the tasks and debug configurations:

| Preset | Cargo profile | For |
|---|---|---|
| `release` | `release` (optimised, line tables) | playing, profiling, stepping by line |
| `dev` | `dev` (full debug information; the lifted shards unoptimised) | debugging the runtime and HLE |
| `release-en` | `release` | the English game (`orig/technomage/cd-en`) |
| `template` | `release`, `RC_NO_GENERATED=1`, `target/template/` | the converter's shell template |

| Target | Does |
|---|---|
| `technomage` (default) | `cargo build -p technomage`; lifts first when the executables, `game.toml` or the recompiler changed (only the changed files are written, so only those shards are compiled again) |
| `lift` | `recomp lift RC_GAME_DIR` again (writes only the files that changed) |
| `recomp` | the recompiler, always `--release` |
| `inputs` | `recomp download` (asks in the terminal to accept its notice) and `recomp extract` for `RC_LANGUAGE` into `orig/` |
| `inputs-all` | every language in one folder, `orig/technomage/all` (`recomp extract --download technomage --language all --dest orig`: the converter's package of every language unpacked, Dutch converted from its CHD, Czech from its installer; the media downloaded where missing) |
| `run`, `web` | play `RC_GAME_DIR`; `tools/build-web out/site` |
| `audit`, `fmt`, `clippy`, `cargo-test` | the checks, also CTest tests (`ctest --preset release`) |

The builds land in cargo's `target/` as usual and are linked (copied on Windows) into `build/<preset>/bin/`, which
the debug configurations start: the game in German, English or every language (`orig/technomage/all`, from the
task "download and extract every language"), the scripted run to the first room, `recomp
lift`, and attaching to a running game. They use gdb through rustup's `rust-gdb` on Linux, by its path
`~/.cargo/bin/rust-gdb` (VS Code started from the desktop often lacks `~/.cargo/bin` on its `PATH`, and a bare
`rust-gdb` then failed with "Unable to start debugging"), and the Visual Studio debugger on Windows. From a terminal:

```sh
cmake --preset release
cmake --build --preset release                 # lift if needed, build the game
cmake --build --preset release --target lift   # lift again
```

## Checks

```sh
tools/audit.sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```
