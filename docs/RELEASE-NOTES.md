# Release notes

## v1.1.1 (2026-12-31)

The PlayStation Vita version is faster, in the game and in its videos, and the picture is calmer everywhere.
Convert your game again with the new converter (the converter page's player does so by itself); saved games and settings
stay where they are.

### Changed

- **PlayStation Vita, the game**: a frame takes the processor a fifth to a third less work, and there are more frames a
  second where there were some 25.
- **PlayStation Vita, the videos**: the console's GPU makes their colours and their size, half of the work the processor
  had with a picture, and the next picture is unpacked while the one before is seen. They keep up with their 15 pictures a
  second (25 in the first logo).
- **Every system**: handing the game's drawing to the GPU takes the processor less time. The pictures are the same.

### Fixed

- **The hero still trembled at some walls and things** (#12), at a tree in Dreamertown for one: at jagged corners he was
  drawn a pixel or three to one side and the other in turn, and on uneven ground up and down. He stands still there now,
  too.
- **Thin things flickered while the camera moved**, the lamps of twigs in Dreamertown for one: now their front was seen and
  now their back.

Both go with "Steady polygons" ("Refine graphics", on by default; off by default on the PlayStation Vita).

## v1.1.0 (2026-12-29)

The hero stands still at walls, the graphics can be extended with effects of today, and there is a first version for the
PlayStation Vita.
Convert your game again with the new converter (the converter page's player does so by itself); saved games and settings
stay where they are.

### New

- **PlayStation Vita** (homebrew, **experimental**): the whole game with its videos, music and saved games, drawn by a
  renderer of its own on the Vita's GPU, at the game's resolution or the screen's 960 × 544, in 4:3 or widescreen. Its
  buttons play it as the PlayStation pad's; L and R or the right stick turn the camera, and the touch screen works as on
  a phone. The converter and its page make one `.vpk` with the whole game in it, to install with VitaShell. It runs at
  about 30 frames a second on a console; "Steady polygons" is off by default there. Reports are welcome.

- **Extended graphics** ("Refine graphics": off, subtle, full; off by default), effects of today over the original's world:
  - **Light**: lamps, flames, lava, crystals, spells and beams glow, light the ground, the walls and the people around
    them, and cast shadows.
  - **Water** has waves, depth and foam at the shore, mirrors what is around it, and spreads rings where something touches
    it, raindrops too. Shining floors, as in the Hive, mirror what stands on them.
  - **Plants** sway in the wind, more so in the storm over Dreamertown at night; grass has blades, and leans over the
    paths' borders.
  - Stones have relief, corners are shaded, and each world has a mood of its own.

  Menus and texts stay as they are, and so does the whole picture while it is off. "Full" takes about a third of the frame
  rate. With Vulkan, DirectX 12, Metal, OpenGL and in the browser; not on the Nintendo Switch and the PlayStation Vita,
  whose time it would take.

### Changed

- **The videos take less of the processor**: their pictures are unpacked by a decoder of the program's own instead of the
  recompiled one of the original, on every system. The pictures are the same to the byte.

### Fixed

- **The hero and the camera jittered when he walked against a wall or a thing** (#12). The original lets him walk in a
  little and puts him back too far, again and again. He stands still there now, or goes along the wall, and the camera
  with him. Where he can go, and what he sets off there, is exactly as before. It goes with "Steady polygons" ("Refine
  graphics", on by default).

## v1.0.8 (2026-12-19)

Floors and walls stand still when the camera moves, and the game no longer feels jerky while it is played with the mouse.
Convert your game again with the new converter (the converter page's player does so by itself); saved games and settings
stay where they are.

### New

- **Steady polygons** (#12; "Refine graphics", on by default): floors, walls and things no longer jitter as the camera
  moves. The original puts every corner on a whole pixel of its 640 × 480 picture, each jumping at its own moment;
  they are drawn where they are now. Most of the thin gaps between a level's tiles are gone with it. People, their
  shadows and the hero's cape go with the ground they stand on; the interface stays on its pixels. It takes some of the
  processor's time in each frame: switch it off if a slower device loses frames.

### Fixed

- **Jerky with the mouse while the frame rate stayed high**: each new shape of the pointer was compared with all the
  ones before on the window's thread, longer and longer the more there were, above all with smooth textures, and the
  window left out frames the game had finished (the frame rate shown counts the game's). It is done beside it now, and
  much faster.
- **Widescreen, thin half transparent strips** over the whole width, in Dreamertown at some places for a moment while
  walking: pieces of the ground at the edge of what is drawn had a corner on the wrong side of the picture.
- **Widescreen, the dark background** where the ground fades out (the first house) ended in an edge at the original
  picture's width. It fades to the screen's edge now.

## v1.0.7 (2026-12-13)

The beetle race can be steered at every frame rate. Convert your game again with the new converter (the converter page's
player does so by itself); saved games and settings stay where they are.

### Fixed

- **Beetle race, steering at high frame rates** (a bug of the original game, #11): from about 210 frames a second on, and
  at 144, the keys and the gamepad did not steer the beetle, and the mouse only to the left. It steers alike at every
  frame rate now.

## v1.0.6 (2026-12-13)

The manual in the main menu. Czech, an unofficial translation, in the game, on the converter page and in its player.
Saved games in a form one can read. Fixes for more of the original's bugs (keys in the Tower that did not appear, a door
there that stayed shut, weapons that hit nobody, fans in the mine that came back), for people who came up inside the
picture in widescreen and for black dashes in the saved games' book. Convert your game again with the new converter (the
converter page's player does so by itself); saved games and settings stay where they are.

### New

- **The manual** in the main menu: in German the one from the cover CD, in every other language the English one (the
  PlayStation version's, scanned; the converter takes it from archive.org, 15 MB more). Scroll with the wheel, the
  arrows, the left stick, a finger or the scroll bar, zoom with Ctrl and the wheel, + and -, L2 and R2, two fingers or
  the buttons on the screen, turn pages with Page Up and Page Down or L1 and R1. Escape, circle or the × closes it.
  English, French, Italian, Spanish, Dutch and Czech games must be converted again for it.
- **Saved games are JSON** (`Saves/TMN_NN.json`): everything the game keeps, under readable names (the hero, the
  rucksack, the quest log, every level's doors, levers and creatures, the state of each quest), to look at or to change
  with a text editor; only the picture is not text. Saved games of earlier versions and of the original (`TMN_NN.TSG`) load
  as before and become JSON when they are saved again. Earlier versions of this project cannot read the JSON.
- **When a game was saved** stands under its time, HP and mana in the saved games' book, as the game's language writes a date.
- **"Save game"** in the pause menu opens the saved games' book at "Save" (F11 has always opened it).
- **The window is kept**: its size, maximized and full screen are the same at the next start.
- **Czech** (Čeština, **unofficial**): the translation of the texts by Ondřej Regal (Corvus), given away for free in
  2009. Convert with `--download technomage --language cs --system …` or "Čeština" on the converter page; it is part of
  "All languages" too. Speech, pictures and videos stay English, for nobody has made them in Czech. The stray
  signs in the Volcano and the odd gaps between letters, which the translation's notes mention, are gone, as are a missing
  text and texts that ran into each other. The program's own menus, the converter page, the player and the Linux
  desktop's entries speak Czech as well.

### Fixed

- **The Tower's copper and silver key** (a bug of the original game, #8): whoever left the level during the fight with
  the ghosts and came back never got them. The fight starts again now, also in a saved game where this has happened:
  walk into the area once more.
- **The Tower's door with the torches** (a bug of the original game): after saving and loading twice in its level it
  did not open any more, whatever torches were lit. Saved games where this has happened work again as well. The
  original's other bugs: [ORIGINAL-BUGS.md](ORIGINAL-BUGS.md).
- **The fans in the Canyon's mine** (a bug of the original game): one that was blown up with a bomb hung there again after
  the level was left or a saved game loaded. It stays down now.
- **Videos end with a click** of the left mouse button every time: a short click was often missed.
- **The mouse's buttons count at once**, also when the mouse has not moved yet or the keyboard walked the hero last:
  holding the left one hurries a dialogue's text every time.
- **Antialiasing, cut scenes**: no bright line along the left and the upper edge of the black bars, seen in native
  resolution on screens of 1200, 1440 and 2160 lines, say.
- **Changing the language while playing**: after several changes single texts stayed in the language before, and the
  next level came up empty (Dreamertown all green); the keys shown in dialogues were missing or showed pieces of other
  pictures, and the quest log lost its accented letters after German. Every screen is now as in a game started in that
  language, however often it is changed.
- **Widescreen, the first item found**: the glow over it lies on the rucksack again, not beside it in the landscape.
- **The saved games' book shows which place is chosen**: the thin, colourful frame the original draws around it (and around the
  chosen entry of its menu) was missing, as were all lines; its name has the colour of the chosen entry too now.
- **Saved games' book with a touch screen or a gamepad**: the × and Start go back a step (from the question, from choosing a
  place) and close the book; they did nothing there.
- **Nintendo Switch, the picture of a saved game** could be black with more than the original resolution.
- **Touch, the directional pad**: its knob lay in a square that cut a piece out of the half transparent ring.
- **Touch**: a finger whose lifting the system swallowed (a gesture) no longer leaves a mouse button held.
- **Beetle race**: the camera's buttons (L2 and R2, Z and X) steer also after the mouse has moved (#10).
- **Smooth fonts in the quest log and the saved games' book**: dark letters on the quest log's paper, heavy ones with a
  black outline in the book, as in the original; they were pale and thin.
- **Weapons that hit nobody any more** (a bug of the original game, known from the last fight): with a mysticism of
  21 the hero could go on charging a blow by himself, and from then on no plain blow of a sword, hammer or axe hit
  anybody, also after loading. It took no more than a quick click after a charged blow.
- **Widescreen, people at the far side** (seen in ultrawide): people and creatures came up only some way inside the
  picture's side, and the farthest ones stood on their heads and twice as large for a moment; they are there from
  the edge of what is drawn on, the right way up.
- **Black dashes in the saved games' book** with smooth fonts: the letters lie on the same texture as the book's
  page and took a line of it away. Fine seams in the book and lines under letters at some resolutions (1080p, 4K)
  are gone as well.

### Changed

- **"Back to Windows"** in the main menu is **"Quit"** in every language.
- **The browser's player** is half as large to download.
- **Downloading on the command line** (`recomp download`, `--download`): the converter shows the same notice as the
  page (the game is abandonware, but still under copyright) and downloads only once `yes` is typed.

## v1.0.5 (2026-12-12)

Every language in one game, now with Dutch, the language in the game's options and the system's at the start; the
Nintendo Switch; the converter page in six languages. Fixes for jumping with the middle mouse button, the
vibration, a level's fog colour in widescreen and the Switch's start. Convert your game again with the new converter
(the converter page's player does so by itself); saved games and settings stay where they are.

### Fixed

- **Widescreen, the title screen**: its animated background spans the whole width; it lay over the middle 4:3
  part only, black beside.
- **Widescreen, a teleport**: for a few frames after it the middle was black and the edges still showed the
  place left; now they are black as well.
- **Widescreen, a level's fog colour**: where the ground fades into a colour at the edge of what is drawn (the
  top of Dreamertown's outer town by day, green), that colour now spans the whole width; it lay over the middle
  4:3 part only, black beside.
- **Jumping with the middle mouse button** (#9): the middle button, the jump's second binding as in the original
  game, did nothing; it jumps.
- **Vibration for hits, none at every jump**: the game's force feedback pushed a joystick up at a jump and down
  at a landing, which a gamepad played as a jolt each time; now a gamepad vibrates when the hero is hit (as strong
  as the blow) and when the ground shakes (earthquakes, thunder), on every system. The input page's "Force
  feedback" switch turns both off.
- **Nintendo Switch**: the game's renderer waits for the window's GPU however long it takes to start (it waited
  five seconds; after a slow start the game could end in the main menu or show a wrong picture), and keeps the
  game's textures within a budget of the GPU's memory (it kept them all: after some worlds the GPU was lost and the
  game ended, after a teleport to Steamertown, say). The CPU runs at 1785 instead of 1020 MHz while the game runs,
  for a higher frame rate (more battery and heat; `RC_CPU_BOOST=0` in `env.txt` turns it off).

- **Nintendo Switch, more than twice the frame rate** in native resolution with widescreen (about 34 instead of 15
  frames a second on a console): the window is drawn only when the game has a new frame (it was drawn all the time,
  and the game waited for it), the graphics card computes for each pixel only what the game uses, and the finished
  picture is copied twice less (the latter two on every system but the browser, the picture the same).
- **Slower while a finger is on the screen** (Android, iOS; on the desktop while the mouse moves): each of the
  touch screen's reports, over a hundred a second, had the whole window drawn again, and the game waited for it.
  The game still gets the input at once; the window is drawn when there is a new frame.
- **Less work for the processor in each frame**, the picture the same to the pixel: drawing no longer makes new
  lists for every triangle and new buffers for every frame (about a sixth to a fifth of the processor's time on a
  desktop computer).

### New

- **Skip intro videos**: a line in the game's options; on, the logos at the start and the intro of a new game are
  not played (kept for the next start). The options panel holds it beside the language, its lines closer.
- **The converter page in six languages**: the converter page and the browser player speak the game's
  languages (German, English, French, Italian, Spanish, Dutch), the browser's, English where it is none of them
  (`?lang=` chooses one). Downloading from archive.org is accepted first, in a red banner, on every visit.
- **The language in "Options"**: a game of several languages has the language as the last line of the game's own
  options panel (no longer in "Show information"), and starts in the system's language (the computer's, the
  phone's, the Switch's, the browser's) until one is chosen there. Changing it now also changes what the game had
  looked up before: the item names, the map's legend, the character values, the input page and the quest log; the
  quest log and the load and save menu are no longer garbled after a change, and a game started in German no
  longer loses the accented letters (é, ç, ñ, …) when changed to another language (convert it again: German now
  uses the international graphics, whose fonts have every language's letters).
- **The converter page keeps its downloads**: the CD images it fetched from archive.org stay in the browser
  (checked by their SHA-256 as they arrive, not held in memory) and are used again for the next conversion instead
  of downloaded again; a line under the languages tells how much is kept and removes it.
- **Dutch** (Nederlands): no PC release had it; the PlayStation version's texts and speech are converted into the
  PC game's (with the English release's program, pictures and videos): `recomp convert --download technomage
  --language nl --system …`, or "Nederlands" on the converter page. Dutch is also part of "All languages".
- **Nintendo Switch** (homebrew): `recomp convert --system switch` (or "Nintendo Switch" on the converter
  page) writes `TechnoMage.nro`, the whole game in one program. Copy it to `/switch/` on the SD card and start
  it from the homebrew menu opened over a game (hold R while starting one; from the album there is too little
  memory). The Joy-Cons, attached or held apart, and a Pro Controller play it, with rumble; the touch screen
  works as on a phone.
- **Every language in one game.** The converter builds one game of all six languages (the five PC releases and
  Dutch from the PlayStation disc): `recomp download --dest media technomage all`, then `recomp convert --system …`
  with the six media (or `--download technomage --language all`), or "All languages" on the converter page. What
  the languages share is in it once, only their speech, texts and a few pictures several times: about 1.6 GiB
  instead of 0.9 GiB for one language. It starts in the system's language; "Options" in the pause menu has the
  language (below). The menus, texts and dialogues change at once, the speech with its next line, the levels'
  graphics and the cut scenes from the next world on.

## v1.0.4 (2026-12-10)

A fix for two more things out of place in widescreen: a teleporter's light and a merchant's wares. Convert your
game again with the new converter (the converter page's player does so by itself); saved games and settings stay
where they are.

### Fixed

- **Widescreen: a teleporter's light to the left of the hero** (#8): when the hero steps onto a teleporter pad
  in the Hive, the column of light he is beamed away in stood a margin to the left of him; it stands around him
  now.
- **Widescreen: a merchant's wares beside his window** (#8): at a merchant (Torlore in the canyon) the wares and
  prices stood at the screen's left edge, his window empty; they are in the window now, and the rucksack to
  sell from is at the right edge.

## v1.0.3 (2026-12-09)

A fix for the crashes at a change of worlds and after a crystal, and for effects out of place in widescreen.
Convert your game again with the new converter (the converter page's player does so by itself); saved games and
settings stay where they are.

### Fixed

- **Crashes at a change of worlds or after a crystal** (#8): after a long session the game's memory grew over
  the video player's data, and the next video (a change of worlds, a crystal's cutscene) stopped the game.
- **Widescreen: the light at the Magic Flower to the left of the hero** (#8): when the ray glass is filled in
  the fairy town, the beams, the glow and the streak of light met a margin to the left of his hand; they meet
  at it now.
- **Widescreen: small sparkles, numbers too high, dialogues right of the middle.** The green sparks over a
  teleporter were about half as large as in 4:3, a bomb's countdown and the damage done stood higher over the
  world, and a dialogue opened by the level (on arriving in a world) stood right of the middle. All three are
  as in 4:3 now.

## v1.0.2 (2026-12-06)

A fix for Steamertown, where the game could not go on. Convert your game again with the new converter (the
converter page's player does so by itself); saved games and settings stay where they are.

### Fixed

- **Steamertown: the game stopped at the first door, switch or person used** (#7; "The game stopped (3)" in the
  browser). The converter had left out a part of the game's code, what happens in Steamertown when something is
  used. Three more pieces were missing for the same kind of reason, among them the use of the antidote in the
  fairy forest; they are there now.
- **Sound effects heard twice** (#7): once a looping sound had played, others played after it started over
  before they ended.

### Improved

- **Linux: the AppImage describes itself.** It carries AppStream metadata and a full desktop entry, in
  German, English, French, Italian and Spanish: AppImageLauncher, appimaged and software centres show the
  game's name in your language, its description, icon, links and releases. The window tells the desktop who
  it is, so the task bar shows the game's icon and name (on Wayland too).

## v1.0.1 (2026-11-30)

A fix for Windows, and smoother videos. Convert your game again with the new converter (or on the converter
page); saved games and settings stay where they are.

### Fixed

- **Windows: the game stopped as it started** ("the GPU device instance has been suspended", an internal error
  in `ShaderStages`). It drew with Direct3D 12, whose shaders Windows can only compile with Microsoft's DXC,
  which Windows does not include. The game now draws with Vulkan on Windows, with Direct3D 12 only where DXC is
  installed, and with OpenGL where neither works. `WGPU_BACKEND=dx12` (or `vulkan`, `gl`) still picks one.
- **Windows: no console window.** `technomage.exe` opens only the game's window. Started from a command
  prompt, it writes its messages there.
- **Windows: the program has its icon** in Explorer, on the window and on the taskbar, and its version and
  description in the file's properties.

### Improved

- **Videos and the way into a new game**: Bink's video thread no longer holds up the game while it waits
  between frames; the intro's frames come about 15% sooner.

## v1.0.0 (2026-11-29)

The first release of TechnoMageRecomp: *TechnoMage: Return of Eternity* (*TechnoMage – Die Rückkehr der
Ewigkeit*) recompiled into Rust, without Wine, for Windows, Linux, macOS, Android, iOS and the
browser. The game can be played from the intro to the end, in German, English, French, Italian and Spanish.

### What you need

Nothing but the converter: it downloads the release in your language from archive.org (abandonware) and checks it
by its SHA-256. You can use copies you already have instead.

| Language | Medium | Also downloaded |
|----------|--------|-----------------|
| German | SCREENFUN 03/2004 cover CD (`2004-03.BIN`, 806 MiB), version 1.04 | 20 sound banks from the retail CD 1.00 (`data1.hdr`/`data1.cab`, 160 MiB): the archived cover CD has unreadable sectors in them |
| English | European release (`TECHNOMAGE.mdf`, 802 MiB) | the German cover CD (806 MiB): its executable runs the English data, as the English one is wrapped in SecuROM |
| French | `TECHNOMAGE.ISO` (698 MiB) | the German cover CD, as for English |
| Italian | `tecnomage.img` (796 MiB) | the German cover CD, as for English |
| Spanish | `TechnoMage_PC_CD_2000_ES.tar.001` and `.002` (623 MiB together, a 7z holding the CD) | the German cover CD, as for English |

### How to play

- **On the converter page** (<https://gamerecomp.github.io/TechnoMageRecomp/>): choose your system and a
  language; it builds the game in the browser and hands you the package, or (with "Browser") stores the game in
  the browser and plays it on its page. The browser needs WebAssembly stack switching (JSPI): a current Chrome,
  Edge or Firefox.
- **With the converter program** (attached below for Linux and Windows on x86-64 and ARM64, and macOS on Apple
  silicon): `recomp download --dest media technomage de` (or `en`, `fr`, `it`, `es`), then
  `recomp convert media/2004-03.BIN --system linux` (`windows`, `linux-arm64`, `windows-arm64`, `macos`,
  `android`, `ios`).
- **Linux**: one AppImage holding the whole game; start it (without FUSE: `--appimage-extract-and-run`).
- **Windows**: unzip it and start `technomage.exe`.
- **macOS**: `TechnoMage.app` (Apple silicon and Intel); not signed with a developer ID, so open it the first
  time with right-click → Open.
- **Android**: install the APK; the first start unpacks the game's files once.
- **iOS**: an IPA to sideload (AltStore, Sideloadly), which signs it with the game's code when it installs it.

Alt+Enter or F11 switches to full screen. Saved games and settings go to your user directory
(`~/.local/share/technomagerecomp`, `%APPDATA%\technomagerecomp`), the app's storage on Android, the app's
Documents on iOS (shown in the Files app), or stay in the browser.

### What works

- The whole game: the intro and cut scenes (Bink, through the game's own `binkw32.dll`, recompiled too), the
  menus, all eight worlds to the end, dialogue and speech, saving and loading. Every language runs on the same
  executable, with its own texts, speech and videos.
- Direct3D 7 on the GPU (wgpu natively: Vulkan, Direct3D 12, Metal or OpenGL; WebGL2 in the browser), with a
  software renderer as fallback (`RC_RENDERER=soft`).
- Miles sound (samples, 3D samples, music) and Bink's sound through one mixer; speech and music from the virtual
  CD drive. On Linux straight to PulseAudio (or PipeWire), else through ALSA.
- Keyboard and mouse, gamepads (as the PlayStation version's pad, with vibration), and touch.

New beside the original (options in the pause menu's "Configure graphics" and the input page, kept between
starts; README.md has the list):

- **Resolution**: original, 1.5×, 2×, 2.5×, 3× or native; **widescreen** up to 32:9 without stretching;
  **antialiasing**; a **frame rate limit** (unlimited, 30, 60, 90, 120, vsync); the **frame rate** shown, also
  with where a frame's time goes.
- **Refine graphics**: smooth textures (enlarged by an edge-directed scaler) and smooth fonts (the game's fonts
  redrawn sharp at any resolution).
- **Gamepad**: the PlayStation version's buttons and its four controller set-ups; the texts' key pictures show
  the gamepad's buttons (PlayStation, Xbox or Nintendo style).
- **Touch**: a directional pad on the left, the action on the right, buttons for the camera, tool, spell, jump,
  quest log, map, rucksack and menu; dialogues and menus get the pad and an OK or close button.
- **Hardware cursor**: the game's stone pointer as the system's cursor, without delay.
- **Show information**: the program's version, build and commit, the platform, the game's version and language.
- A **developer menu** (switched on from the information page; off by default): full equipment, the game's own
  cheat mode and a start in any level.

### Known issues

- The German build's sound bank of the Hive's boss (`HBoss.SBK`) is version 1.00's: the 1.04 one is only in the
  patch, a RAR archive the converter does not read.
- The browser player keeps the game in the browser's storage (about 900 MiB); a browser may clear it when space
  runs low unless the page was allowed to keep it.
- Should the game stop somewhere, the console (and `crash.log` in the user directory) shows where; please report
  it with that.

### Thanks

To the sister projects TropicoRecomp, CulturesRecomp, HoMM4Recomp and SackedRecomp, whose recompiler this one
builds on; and to archive.org for keeping the game.

The game is the property of its rights holders. This project contains no game code and no game data.
