# TechnoMageRecomp

<p align="center"><img src="tools/icons/technomage.svg" width="128" height="128" alt=""></p>

**Play *TechnoMage: Return of Eternity* (*TechnoMage – Die Rückkehr der Ewigkeit*) natively on Windows,
Linux (x86-64 and ARM64), macOS, Android, iOS, the Nintendo Switch and the PlayStation Vita (homebrew), or right in
your browser**. The game by Sunflowers is abandonware and archived on archive.org; the
converter downloads the release in the language you choose (German, English, French, Italian, Spanish, Czech, or Dutch
from the PlayStation version), or all of them for one game whose language you choose in the game, and builds the
game from it, on your machine.

**→ [Open the converter in your browser](https://gamerecomp.github.io/TechnoMageRecomp/)**: it builds the game for
your system, or lets you play it right there.

TechnoMageRecomp is an unofficial project that rebuilds the game as a native program for today's systems,
without Wine. The game's own code is translated ahead of time ("static recompilation") into Rust and runs on a
small replacement for the parts of Windows, DirectX (including Direct3D 7, drawn with Bevy and wgpu) and Miles it uses. It is the
fifth project on the toolchain of [TropicoRecomp](https://github.com/GameRecomp/TropicoRecomp),
[CulturesRecomp](https://github.com/GameRecomp/CulturesRecomp),
[HoMM4Recomp](https://github.com/GameRecomp/HoMM4Recomp) and
[SackedRecomp](https://github.com/GameRecomp/SackedRecomp), and the first written entirely in Rust.

> Unofficial fan project. Not affiliated with Sunflowers or the game's publishers.
> This repository contains **no game code and no game data**.

## Supported releases

| Game | Languages |
|------|-----------|
| TechnoMage | German (SCREENFUN 03/2004 full version), English (European release), French, Italian, Spanish; Dutch from the PlayStation version (its texts and speech, with the English release); Czech, an unofficial translation of the texts by Ondřej Regal (Corvus), with the English release |

Each is pinned by its checksum ([docs/TARGETS.md](docs/TARGETS.md)).

## State

**Version 1.0: the whole game is playable**, from the intro to the end, in German, English, French, Italian,
Spanish, Dutch and Czech (an unofficial translation), with saving and loading, sound, speech and the cut scenes; Direct3D on the GPU (WebGL2 in the browser).
Checked by hand on Windows, Linux and macOS (x86-64 and ARM64 where offered), on Android and iOS devices and in
the browser. See [docs/RELEASE-NOTES.md](docs/RELEASE-NOTES.md) and
[docs/PLAN.md](docs/PLAN.md).

## Playing

1. Download the converter for your system from the releases.
2. Run `recomp download --dest media technomage de` (or `en`, `fr`, `it`, `es`): it fetches the release from
   archive.org and checks it. Before it downloads it shows the notice on the game's copyright, to accept with `yes`.
3. Run `recomp convert media/2004-03.BIN --system linux` (English: `media/TECHNOMAGE.mdf`, French:
   `media/TECHNOMAGE.ISO`, Italian: `media/tecnomage.img`, Spanish: `media/TechnoMage_PC_CD_2000_ES.tar.001`): it
   writes the game ready to run: on Linux one `TechnoMage-linux.AppImage` holding everything (start it; without
   FUSE with `--appimage-extract-and-run`), on Windows a zip (unpack it and start `technomage.exe`). For an ARM64
   machine: `--system linux-arm64` or `windows-arm64`. On a Mac: `--system macos` writes `TechnoMage.app`
   (Apple silicon and Intel; not signed with a developer ID, so open it the first time with right-click → Open).

**Every language in one game:** `recomp download --dest media technomage all` fetches the releases (about
4.3 GB), and `recomp convert --system linux` with all of them (`media/TECHNOMAGE.mdf media/2004-03.BIN
media/TECHNOMAGE.ISO media/tecnomage.img media/TechnoMage_PC_CD_2000_ES.tar.001 "media/TechnoMage - De Terugkeer der
Eeuwigheid (Netherlands).chd"`) builds one game of them (about 1.6 GiB instead of 0.9 GiB for one language: what the
languages share is in it once, only their speech, texts and some graphics several times). It starts in the
system's language (English if it has not that one); "Options" in the pause menu has the language, kept for the next
start. On the converter page: "All
languages".

**Dutch** (Nederlands): no PC release has it; the PlayStation version does. `recomp convert --download technomage
--language nl --system linux` (or "Nederlands" on the converter page) fetches the English release and the Dutch
PlayStation disc, converts the disc's texts and speech into the PC game's and builds the English game with Dutch in
it, started in Dutch (the pictures and videos are the English release's).

**Czech** (Čeština, unofficial): Ondřej Regal (Corvus) translated the English release's texts and gave the
translation away for free in 2009. `recomp convert --download technomage --language cs --system linux` (or "Čeština"
on the converter page) fetches the English release and the translation from the web archive and builds the English
game with Czech in it, started in Czech; speech, pictures and videos stay English. The translation's files are used
as they are; the program puts right what is wrong with them while it reads them (the Volcano's stray signs, odd
gaps, a missing text). The rights stay with the translator: the translation may not be changed or sold, nor passed on
without the translator's knowledge.

Or play in the browser: on the [converter page](https://gamerecomp.github.io/TechnoMageRecomp/), choose
"Browser" and a language; the game is stored in the browser and runs on its page (a current Chrome, Edge or
Firefox).

On Android: choose "Android" on the converter page (or `--system android`), copy the APK to the phone or tablet
and install it. The first start unpacks the game's files once. In the game's menus a finger is the mouse (tap to
click, a second finger is the right button), Back opens the menu; a keyboard, mouse or gamepad work too. While playing, a finger
on the left is a directional pad and one on the right the action (see "Touch" below).

On the Nintendo Switch (homebrew): choose "Nintendo Switch" (or `--system switch`), copy `TechnoMage.nro` to
`/switch/` on the SD card and start it from the homebrew menu opened over a game (hold R while starting one):
the game needs the whole memory, which the homebrew menu from the album does not have. The Joy-Cons or a Pro
Controller play it (with rumble), the touch screen too; saves and settings are in `/switch/technomagerecomp/`.

On the PlayStation Vita (homebrew, **experimental**): choose "PlayStation Vita" (or
`--system vita`), copy `TechnoMage.vpk`, which holds the whole game, to the memory card and install it with VitaShell
(it needs as much free space again), then start it from the LiveArea. The buttons are the PlayStation pad's, but
L and R turn the camera (L2 and R2 there), as the right stick does to the left and right; pushed up it is L1 (the quest
log), down R1 (the map). The touch screen in front works as on a phone, the pad on the back does nothing. Saves and
settings are in `ux0:data/TechnoMageRecomp/`.

On iOS: choose "iOS" (or `--system ios`) and install the IPA with a sideloading tool (AltStore, Sideloadly), which
signs it when it installs it. Saved games are in the app's Documents (the Files app shows them).

## Improvements over the original

The game logic is the original's, a few of its bugs aside; around it, the program adds a few things. They are
changes to how the game is run and shown, made by the project's patches
([docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)), not edits to the game's files:

- **Pause menu:** "Configure graphics" holds the options below; "Show information" shows the program's
  version, build time and commit, the platform, the game's version and its language, and the render resolution. Both speak the game's
  language (German, English, French, Italian, Spanish, Dutch, Czech).
- **Language** (a game converted with every language: in "Options", kept once chosen; the system's language
  until then): German, English, French, Italian, Spanish, Dutch or Czech, changed at once in the menus, texts and dialogues, the speech from its next line, the
  levels' graphics and the cut scenes from the next world on.
- **Manual** (in the main menu): the manual that came with the game, shown over it. In German the one from the
  cover CD; in every other language the English one, which no archived CD has: the PlayStation version's, scanned,
  which the converter takes from archive.org (15 MB; the game works without it). It is scrolled with the wheel, the
  arrows, the left stick, a finger (the page runs on when let go) or the scroll bar at the right, moved by dragging,
  and zoomed with Ctrl and the wheel, +, -, L2 and R2, two fingers, a double tap or the buttons on the screen; Page Up
  and Page Down, L1 and R1 turn the page. Escape, circle or the × closes it.
- **Videos end with a click** of the left mouse button, however short (the game missed some), or with Escape.
- **Skip intro videos** (in "Options", kept): the logos at the start and the intro of a new game are not played.
- **Resolution** (in "Configure graphics", kept): original (640×480), 1.5×, 2×, 2.5×, 3× or native, the size of
  the window or of the screen in full screen; the 3D scene is drawn that large, keeping the game's 4:3 picture
  with black bars; menus, texts and the HUD stay as they were, only enlarged. Natively and in the browser.
- **Widescreen** (in "Configure graphics", kept): the picture is as wide as the window (up to 32:9), the
  world drawn over the whole width, so more of the level shows at the sides. Nothing is stretched: menus,
  dialogues, the HUD, the map and the quest log stay as they were, in the middle (black at the sides where the game
  covers the whole screen); the cut scenes, made nearly 16:9 with black bars above and below, fill the width.
  Natively and in the browser; with native resolution too.
- **Antialiasing**, **Show frame rate** and **Frame rate limit** (in "Configure graphics", kept): the 3D scene
  drawn with four samples per pixel on the GPU (natively); the frames per second in the top left corner, "extended"
  also with where a frame's time goes (the game, drawing, the GPU, waiting); the frame rate unlimited, held at
  30, 60, 90 or 120, or at the display's (vsync).
- **Refine graphics** (a page of its own, kept): **smooth textures**, every texture enlarged four times by an
  edge-directed scaler and sharpened, **smooth fonts**, the game's fonts redrawn from an outline font so text
  stays sharp at any resolution, and **steady polygons**, the world's corners drawn where they are rather than on
  whole pixels of the original's picture, so that floors and walls do not jitter. **Extended graphics** (off, subtle,
  full; off by default) adds effects of today to the world: lamps and spells glow, light what is around them and cast
  shadows, water has waves, mirrors and foams at the shore, shining floors mirror what stands on them, leaves sway in the
  wind, grass has blades, stones are round and rough, corners are shaded, and each world has a mood of its own; menus and
  texts stay as they are. Not on the
  Nintendo Switch, the PlayStation Vita and in software.
- **Gamepad** as the PlayStation version's pad: the same buttons do the same things (square the action, cross a
  jump, triangle a spell, circle a tool, L2 and R2 the camera, L1 the quest log, R1 the map, select the rucksack,
  start the menu), with its four controller set-ups. "Configure input devices" has three tabs: keyboard and mouse
  (the game's own page), gamepad (the set-up, kept) and touch; L1 and R1 (or Q and M) switch them. The game's
  force feedback makes the gamepad vibrate, as the DualShock did (natively, on Android and in the browser).
  While a gamepad is used, the key pictures in the game's texts show its buttons (PlayStation, Xbox or Nintendo
  style, as the gamepad is).
- **Touch:** while playing, a finger on the left half is a directional pad (where it is put down) and one on the
  right the action; buttons for the camera, the tool, the spell, the jump, the quest log, the map, the rucksack
  and the menu, beside the 4:3 picture or at the edges of a wide one. In dialogues and the game's menus the pad
  sits low on the left with an OK button; elsewhere a finger is the mouse. The earlier layout (fingers as the
  mouse, with the buttons) is a choice on the input page's touch tab. On Android, iOS and in the browser.
- **Hardware cursor:** the game's stone pointer is the system's mouse cursor, so it follows the mouse without
  delay, at the size it had in the picture. It keeps turning towards the hero as in the game, without the glow
  around it (a system cursor can cover, not add light). In the browser it is the page's cursor.
- **Updates in the browser:** a new version makes the stored game's code again from the files already in the
  browser when it starts; the CD is needed only once.
- **Window:** any size, the picture scaled with its proportions kept; Alt+Enter or F11 switches to full screen. Its size,
  maximized and full screen are kept for the next start.
  `renderer=opengl` in `TechnoMageRecomp.cfg` (in the user directory) for machines without Vulkan, Direct3D 12 or
  Metal.
- **Developer menu** (switched on from "Show information"; off by default): full equipment, the game's own cheat
  mode (mortal, invincible, god) and a start in any of its levels.

The original game's own bugs, real and supposed, are listed in [docs/ORIGINAL-BUGS.md](docs/ORIGINAL-BUGS.md), each
with whether it is fixed here.

## For developers

How it works and how to build it: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md),
[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## License

[MIT](LICENSE) applies to the code in this repository. The fonts in `assets/fonts/` (DejaVu Sans, for
the smooth fonts option) are under the Bitstream Vera license ([assets/fonts/LICENSE](assets/fonts/LICENSE)). The game is
the property of its rights holders.
