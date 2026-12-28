// SPDX-License-Identifier: MIT
//! The game project's changes to TechnoMage (the `[binary.patch]` hooks in `game.toml`): two
//! entries in the pause menu, "Configure graphics" and "Show information", that open the
//! options panel with lines of their own (the render resolution; this build and the game). The
//! texts come from a table here in the game's language, served through the game's own string
//! lookup. Addresses are of version 1.04 (the only one lifted); docs/RESEARCH.md ("The pause
//! menu, the options panel and the texts") describes the structures.
//!
//! In a package of every language, the game's own options panel has a fifth entry, the language
//! (the system's at first): the game's texts and the pictures it loads at its start are loaded
//! again at once, the speech from the next line, the levels' graphics with the next world
//! (`change_language`).
//!
//! With a window, the game's mouse pointer becomes a hardware cursor: its draws are taken aside,
//! rendered into an image and handed to the platform instead of the frame.
//!
//! Used by the native shell and the browser player (`technomage-web` includes this file).

use crate::steady::With;
use rc_runtime::cpu::{EAX, ESP};
use rc_runtime::dispatch::{call_guest, call_original, hook};
use rc_runtime::imports::ret_cdecl;
use rc_runtime::mem::Mem;
use rc_runtime::Cpu;
use std::sync::Mutex;

// --- The game's functions and data -----------------------------------------------------------

/// `const char *text(const char *key)`: a text of the loaded string table by key. Functions
/// reached through the linker's jump thunks are known (lifted, hooked) by the thunk's address.
const TEXT: u32 = 0x0040_2252;
/// `draw_text(font, text, x, y, size, r, g, b, 2, flags)`, cdecl; the flags' low bits align
/// the text: 0 from `x` on, 1 ending at `x`.
pub(crate) const DRAW_TEXT: u32 = 0x0040_10d7;
const ALIGN_LEFT: u32 = 0;
const ALIGN_RIGHT: u32 = 1;
/// Opens a menu: `menu_open(table, …)`; a table of 16-byte entries ends with a NULL key.
const MENU_OPEN: u32 = 0x0040_1393;
/// The pause menu's callbacks: the value text of entry `i`, and entry `i` chosen.
const PAUSE_VALUE: u32 = 0x0045_0a60;
const PAUSE_CHOSEN: u32 = 0x0045_0b80;
/// The options panel: set up (once per level), each frame of the pause, one entry drawn.
const OPTIONS_SETUP: u32 = 0x0040_25f9;
const OPTIONS_FRAME: u32 = 0x0040_11b8;
const OPTIONS_ENTRY: u32 = 0x0046_0a30;

/// The pause menu: resume, options, input devices, video, back to the main menu.
const PAUSE_TABLE: u32 = 0x0056_3ee8;
/// The main menu: new game, load, back to Windows; its callbacks, and the entry chosen in the
/// open menu (none: it is closed).
const MAIN_TABLE: u32 = 0x0058_0680;
const MAIN_LEN: u32 = 3;
const MAIN_VALUE: u32 = 0x0052_4530;
const MAIN_CHOSEN: u32 = 0x0052_45b0;
const MENU_AT: u32 = 0x0059_e28c;
/// When the main menu starts a demo (counted down each frame), and what it starts from.
const DEMO_DUE: u32 = 0x007f_d564;
const DEMO_AFTER: u32 = 0x7260;
/// Where the manual goes in it: before the last one.
const MANUAL_INDEX: u32 = 2;
/// How far up the main menu goes with an entry more (of 480 lines).
const MAIN_UP: u32 = 16;
/// Where "Save game" goes in it: after "Resume".
const SAVE_INDEX: u32 = 1;
/// Where the pages of our own go: after "Configure input devices" (the game's entries before it
/// and ours to save).
const OUR_INDEX: u32 = 4;
const MENU_ENTRY: u32 = 16;
/// At most this many entries (the menu's arrays).
const MENU_MAX: u32 = 16;
/// The table of the open menu.
const MENU_TABLE: u32 = 0x0059_e290;
/// The open menu's box height (its list starts at a fixed point inside and grows downwards by
/// the font's line height, byte 0x13 of the font).
const MENU_BOX_HEIGHT: u32 = 0x0059_e23c;
const MENU_FONT: u32 = 0x0059_e2a0;
const FONT_LINE: u32 = 0x13;

/// The options panel's entries (0x24 bytes each, ended by a NULL key): the game's four and the
/// end, then zeros for one more, then the four entries' key strings, which only the entries point
/// to: moved (`move_keys`), they leave room for six entries and the end, up to the sliders'
/// sprite names at `0x564d94`, which the game's code names.
const OPTIONS_TABLE: u32 = 0x0056_4c80;
const OPTIONS_ENTRY_SIZE: u32 = 0x24;
const OPTIONS_BYTES: usize = 7 * OPTIONS_ENTRY_SIZE as usize;
/// The game's own entries (sound, music and speech volume, gamma).
const GAME_ENTRIES: u32 = 4;
/// Where the entries' key strings lie (`OPT_GAMMA` first), up to the sliders' sprite names.
const OPTIONS_KEYS: u32 = 0x0056_4d58;
const OPTIONS_KEYS_END: u32 = 0x0056_4d94;
/// The panel's title text, its fonts (entries; metrics), the selected entry, the slide position.
const OPTIONS_TITLE: u32 = 0x0059_fb80;
const OPTIONS_FONT: u32 = 0x0059_fb84;
const OPTIONS_METRICS: u32 = 0x0059_fb74;
const OPTIONS_SELECTED: u32 = 0x0081_0c74;
const OPTIONS_SLIDE: u32 = 0x0059_fb8c;

/// The pause state: bit 1 shows the options panel, bit 11 is cleared with it; the last state
/// seen and the menu's own flags.
const PAUSE_STATE: u32 = 0x0056_3c84;
const PAUSE_SEEN: u32 = 0x0056_3c88;
const MENU_FLAGS: u32 = 0x0059_de34;
/// The language: an index into GER, ENG, FRA, ITA, SPA, NL (`LANGUAGE=` of `TECHMAGE.CFG`).
const LANGUAGE: u32 = 0x0059_de18;
/// Loads what the game has in its language at its start (behind its thunk; called once, after
/// `TECHMAGE.CFG` set the language): the global texts (`TXT\<language>\GLOBALS.DLG`), the key
/// caps (`GFX\HI\KEY_<GERMAN or ENGLISH>.TPL`), the load and save menu's and the quest log's
/// pictures. It allocates new memory for the texts each time (the old is left).
const LOAD_LANGUAGE: u32 = 0x0040_1c44;
/// The languages' folder names (`GER`, `ENG`, …), pointers by the language.
const LANGUAGE_DIRS: u32 = 0x0056_217c;
/// The world loaded: a pointer to its name (`DREAMER`), also its texts' file name.
const WORLD_NAME: u32 = 0x0056_2158;
/// The world's texts: how many (0 while none are loaded); the lookup takes them before the
/// global ones.
const WORLD_TEXT_COUNT: u32 = 0x0059_c624;
/// Loads a world's texts from an open file (behind its thunk; the game frees them with the
/// world).
const LOAD_WORLD_TEXTS: u32 = 0x0040_1366;
/// The game's `fopen(path, mode)` (behind its thunk) and `fclose(file)`.
const FOPEN: u32 = 0x0040_24ff;
const FCLOSE: u32 = 0x0053_d345;
/// The world whose speech file's directory is loaded (its name): a line of speech opens the
/// world's `SPC\<world>.PCK` anew, its directory read again only for another world.
const SPEECH_WORLD: u32 = 0x0079_57f0;
/// Puts a 3D object at a screen point into the frame's ordering table; the mouse pointer is put
/// there from one place (returning to `POINTER_RETURN`), at the mouse position (the 3rd and 4th
/// argument).
const DRAW_OBJECT: u32 = 0x0040_1dc0;
const POINTER_RETURN: u32 = 0x0042_8191;
/// The ordering table: 0x400 buckets of 16-byte empty nodes per frame buffer (`0x4000` bytes
/// each, the buffer's index at `OT_BUFFER`), chained from the last to the first; a primitive is
/// chained in after the bucket of its depth (its first dword: the next node). Primitives come
/// from an arena whose free pointer is `PRIM_NEXT`.
const OT_LAST: u32 = 0x0079_9830;
const OT_BUFFER: u32 = 0x0059_cb1c;
const PRIM_NEXT: u32 = 0x0059_de10;
/// Draws an ordering table from its last node (once per frame, then the table is emptied).
const DRAW_OT: u32 = 0x0053_0e60;

/// The screen size the game lays its menus out on, and a 4096-step sine table (i16 every 4 bytes).
pub(crate) const SCREEN_W: u32 = 0x00f5_b320;
/// The projection's centre on the screen (x; y follows), set each frame by `CAMERA` from the
/// screen size and the camera's shake.
const CENTER_X: u32 = 0x014f_c7a0;
/// The clip rectangle's width (x, y, width, height from `0x14f6ce0`), set once with the display
/// mode (`0x40c0a0`, from `0x41b816`): the level's geometry (`0x4482e0`, a test on its packed
/// vertices), objects and effects skip what lies wholly outside it.
const CLIP_W: u32 = 0x014f_6ce8;
/// Each frame of a level the game's main loop calls the camera (it sets the projection's centre
/// from the screen size and the camera's shake), the functions that put the world's primitives
/// into the ordering table (the level's geometry first: projected, culled to the screen,
/// `SCREEN_W`), and functions that tell which objects are on the screen.
const CAMERA: u32 = 0x0040_10b9;
const GEOMETRY: u32 = 0x0040_148d;
/// The hero's cape, at whole pixels from him.
const CAPE: u32 = 0x0040_25ef;
const WORLD: [u32; 11] = [
    GEOMETRY,    // the level's geometry
    0x0040_1ff0, // objects, effects
    CAPE,
    0x0040_1721,
    0x0040_21da, // which objects are on the screen
    0x0040_1357,
    0x0040_201d,
    // Two more that project points of the world and chain primitives by depth (a water's
    // bubbles and ripples among them): on the narrower screen they lay a margin to the left.
    0x0040_1f6e,
    0x0040_22f2,
    // A light's beams and glow (the ray glass filled at the Magic Flower): quads and triangles
    // in the world's buckets, and a horizontal streak through the light in bucket 2 (at its
    // place as made, centred on the light); on the narrower screen they lay a margin to the left.
    0x0040_1fa0,
    // A teleporter's column of light (the Hive's pads, while the hero is beamed away): textured
    // quads in the world's buckets, projected with the 640 pixels; on the narrower screen it
    // stood a margin to the left of the hero. It also draws the hints' glow (`hint_glow`).
    TIMED_EFFECTS,
];
/// The main loop's effects for a while: a teleporter's column of light in the world, and the
/// glowing fields a hint lays over the interface (up to four; the rucksack's first item).
const TIMED_EFFECTS: u32 = 0x0040_1b22;
/// Sets how many tiles around the camera the level's geometry is drawn for (its argument, 12
/// in the rooms seen; the square's corner shows on a wider screen as floor cut off in steps).
const SET_TILE_RADIUS: u32 = 0x0040_25a4;
/// How far widescreen enlarges it at most (to 15): at 16 the last column of a layer of the
/// level's tiles reaches into the next row (its buffers hold 32 vertices a row, a radius of 16
/// needs 33), and a semi-transparent tile becomes a thin strip over the whole width; from 17
/// on the geometry falls apart.
const TILE_RADIUS_WIDER: u32 = 3;
/// Functions the widened world functions call that ask whether `SCREEN_W` is 640 (else the
/// 320-pixel mode: texture scrolling and sprite animation at half the steps, a cape wrong).
/// Also one that sizes a sprite by `320 / SCREEN_W` (the hero's body; on the wider screen he
/// shrank by its share, smaller than his cape).
/// And one that opens a dialogue's window, its place in thousandths of the screen (a trigger
/// in the world opens it from within a world function: on the wider screen it stood right of
/// the middle).
const ASKS_640: [u32; 4] = [0x0040_1654, 0x0040_2135, 0x0040_1910, 0x0040_1708];
/// World functions that use `SCREEN_W` only for sizes: on the wider screen (its projection's
/// centre and clip rectangle) with the game's own `SCREEN_W`. `0x401357` divides a sparkle's
/// size by it (a teleporter field's green sparks were half as large), `0x4021da` multiplies a
/// number's hop over the world by half of it (a bomb's countdown, the damage done, stood higher).
const SIZED_BY_W: [u32; 2] = [0x0040_1357, 0x0040_21da];
/// Reads the input; with the mouse it compares the pointer with the hero's place on the screen
/// (`HERO`'s +0x38, +0x3a), which the widened projection put a margin further right.
const READ_INPUT: u32 = 0x0040_2504;
const HERO: u32 = 0x0059_142c;
/// The game's window procedure.
const WINDOW_PROC: u32 = 0x0042_6cc0;
/// The mouse: bit 0 it is used at all, bit 1 the pointer is shown and its buttons count.
pub(crate) const MOUSE: u32 = 0x0055_b7b8;
pub(crate) const POINTER_ON: u32 = 2;
/// The pad's bits the mouse's buttons hold, now and as the game last read them (u16).
const MOUSE_HELD: u32 = 0x00f0_adfc;
const MOUSE_HELD_BEFORE: u32 = 0x00f0_adf4;
/// The mouse's bits the game read last: down (the directions) or just pressed, above them let go.
const MOUSE_BITS: u32 = 0x0059_cb10;
/// Not 0 in the beetle race.
pub(crate) const RACING: u32 = 0x0059_a514;
/// What is pressed on the keyboard, the gamepad and the mouse, as the pad's bits; camera left and
/// right among them.
pub(crate) const PAD_BITS: u32 = 0x00ee_93a4;
const CAMERA_BITS: u32 = 3;
/// Plays a video (Bink, into the primary surface, centred in 640 × 480); the handle of the one
/// playing (its width and height first).
const PLAY_VIDEO: u32 = 0x0053_c8d0;
const VIDEO: u32 = 0x0080_8ce8;
/// Asked after each of a video's frames whether it is to end: the buttons just pressed.
const VIDEO_SKIP: u32 = 0x0045_4cd0;
/// The ordering table's buckets the world's primitives go to start here (their depth); the
/// menus', texts' and panels' are below (0 to 0x1b seen, the world from 0xf8 on).
pub(crate) const WORLD_BUCKET: u32 = 0x80;
const SCREEN_H: u32 = 0x00f5_b324;
pub(crate) const SINE: u32 = 0x0058_6a30;

// --- Our texts ---------------------------------------------------------------------------------

// Our keys start with `RC_`, which none of the game's do.
const KEY_GRAPHICS: &str = "RC_GRAPHICS";
const KEY_INFO: &str = "RC_INFO";
const KEY_RESOLUTION: &str = "RC_RESOLUTION";
const KEY_SCALE: &str = "RC_SCALE";
/// The resolution's values (`rc_platform::render::RESOLUTIONS`).
const KEY_ORIGINAL: &str = "RC_ORIGINAL";
const KEY_X15: &str = "RC_X15";
const KEY_X2: &str = "RC_X2";
const KEY_X25: &str = "RC_X25";
const KEY_X3: &str = "RC_X3";
const KEY_NATIVE: &str = "RC_NATIVE";
const KEY_WIDESCREEN: &str = "RC_WIDESCREEN";
const KEY_ANTIALIAS: &str = "RC_ANTIALIAS";
const KEY_SHOW_FPS: &str = "RC_SHOW_FPS";
/// A switch's third value: the frame rate with where a frame's time goes.
const KEY_EXTENDED: &str = "RC_EXTENDED";
const KEY_FRAME_LIMIT: &str = "RC_FRAME_LIMIT";
/// The frame rate limit's values.
const KEY_UNLIMITED: &str = "RC_UNLIMITED";
const KEY_FPS30: &str = "RC_FPS30";
const KEY_FPS60: &str = "RC_FPS60";
const KEY_FPS90: &str = "RC_FPS90";
const KEY_FPS120: &str = "RC_FPS120";
const KEY_VSYNC: &str = "RC_VSYNC";
const KEY_DEV_MENU: &str = "RC_DEV_MENU";
const KEY_FULL_EQUIPMENT: &str = "RC_FULL_EQUIP";
const KEY_CHEAT: &str = "RC_CHEAT";
const KEY_ENTER_LEVEL: &str = "RC_ENTER_LEVEL";
const KEY_APPLY: &str = "RC_APPLY";
const KEY_REFINE: &str = "RC_REFINE";
const KEY_SMOOTH_TEXTURES: &str = "RC_SMOOTH_TEX";
const KEY_SMOOTH_FONTS: &str = "RC_SMOOTH_FONT";
const KEY_STEADY: &str = "RC_STEADY";
const KEY_MORE_GRAPHICS: &str = "RC_MORE_GRAPHICS";
const KEY_OFF: &str = "RC_OFF";
const KEY_SUBTLE: &str = "RC_SUBTLE";
const KEY_FULL: &str = "RC_FULL";
const KEY_VERSION: &str = "RC_VERSION";
const KEY_BUILT: &str = "RC_BUILT";
const KEY_COMMIT: &str = "RC_COMMIT";
const KEY_PLATFORM: &str = "RC_PLATFORM";
const KEY_GAME: &str = "RC_GAME";
const KEY_LANGUAGE: &str = "RC_LANGUAGE";
const KEY_SKIP_INTRO: &str = "RC_SKIP_INTRO";
const KEY_MANUAL: &str = "RC_MANUAL";
const KEY_SAVE: &str = "RC_SAVE";
/// The main menu's last entry, "Back to Windows" in the game's texts: wherever it runs.
const KEY_QUIT: &str = "OPT_QUIT_GAME";
/// The languages' names, the language switch's values (by the game's index).
const KEY_LANGUAGE_NAMES: [&str; 7] = [
    "RC_LANG_GER",
    "RC_LANG_ENG",
    "RC_LANG_FRA",
    "RC_LANG_ITA",
    "RC_LANG_SPA",
    "RC_LANG_NL",
    "RC_LANG_CS",
];

/// Our texts by key, in the game's languages (GER, ENG, FRA, ITA, SPA, NL) and Czech (without
/// its accents, which the game's fonts lack: so are the translation's own texts).
const TEXTS: &[(&str, [&str; 7])] = &[
    (
        KEY_SAVE,
        [
            "Spiel speichern",
            "Save game",
            "Sauvegarder la partie",
            "Salva partita",
            "Guardar partida",
            "Spel opslaan",
            "Ulozit hru",
        ],
    ),
    (
        KEY_GRAPHICS,
        [
            "Grafik konfigurieren",
            "Configure graphics",
            "Configurer les graphismes",
            "Configura la grafica",
            "Configurar gráficos",
            "Grafische instellingen",
            "Nastaveni grafiky",
        ],
    ),
    (
        KEY_INFO,
        [
            "Zeige Informationen",
            "Show information",
            "Afficher les informations",
            "Mostra informazioni",
            "Mostrar información",
            "Informatie tonen",
            "Zobrazit informace",
        ],
    ),
    (
        KEY_RESOLUTION,
        [
            "Renderauflösung",
            "Render resolution",
            "Résolution de rendu",
            "Risoluzione di rendering",
            "Resolución de renderizado",
            "Renderresolutie",
            "Rozliseni vykreslovani",
        ],
    ),
    (
        KEY_SCALE,
        [
            "Auflösung",
            "Resolution",
            "Résolution",
            "Risoluzione",
            "Resolución",
            "Resolutie",
            "Rozliseni",
        ],
    ),
    (
        KEY_ORIGINAL,
        [
            "Original",
            "Original",
            "Originale",
            "Originale",
            "Original",
            "Origineel",
            "Puvodni",
        ],
    ),
    (
        KEY_X15,
        ["1,5x", "1.5x", "1,5x", "1,5x", "1,5x", "1,5x", "1,5x"],
    ),
    (KEY_X2, ["2x"; 7]),
    (
        KEY_X25,
        ["2,5x", "2.5x", "2,5x", "2,5x", "2,5x", "2,5x", "2,5x"],
    ),
    (KEY_X3, ["3x"; 7]),
    (
        KEY_NATIVE,
        [
            "Nativ", "Native", "Native", "Nativa", "Nativa", "Native", "Nativni",
        ],
    ),
    (
        KEY_WIDESCREEN,
        [
            "Breitbild",
            "Widescreen",
            "Écran large",
            "Schermo panoramico",
            "Pantalla panorámica",
            "Breedbeeld",
            "Siroky obraz",
        ],
    ),
    (
        KEY_ANTIALIAS,
        [
            "Kantenglättung",
            "Antialiasing",
            "Anticrénelage",
            "Antialiasing",
            "Suavizado de bordes",
            "Anti-aliasing",
            "Vyhlazovani hran",
        ],
    ),
    (
        KEY_SHOW_FPS,
        [
            "Bildrate anzeigen",
            "Show frame rate",
            "Afficher les images par seconde",
            "Mostra fotogrammi al secondo",
            "Mostrar fotogramas por segundo",
            "Framerate tonen",
            "Zobrazit FPS",
        ],
    ),
    (
        KEY_EXTENDED,
        [
            "Erweitert",
            "Extended",
            "Détaillé",
            "Esteso",
            "Ampliado",
            "Uitgebreid",
            "Rozsirene",
        ],
    ),
    (
        KEY_FRAME_LIMIT,
        [
            "Bildrate begrenzen",
            "Frame rate limit",
            "Limite d'images par seconde",
            "Limite fotogrammi al secondo",
            "Límite de fotogramas por segundo",
            "Framerate beperken",
            "Omezeni FPS",
        ],
    ),
    (
        KEY_UNLIMITED,
        [
            "Unbegrenzt",
            "Unlimited",
            "Illimitée",
            "Illimitato",
            "Sin límite",
            "Onbeperkt",
            "Neomezene",
        ],
    ),
    (KEY_FPS30, ["30 FPS"; 7]),
    (KEY_FPS60, ["60 FPS"; 7]),
    (KEY_FPS90, ["90 FPS"; 7]),
    (KEY_FPS120, ["120 FPS"; 7]),
    (KEY_VSYNC, ["VSync"; 7]),
    (
        KEY_DEV_MENU,
        [
            "Entwicklermenü",
            "Developer menu",
            "Menu développeur",
            "Menu sviluppatore",
            "Menú de desarrollador",
            "Ontwikkelaarsmenu",
            "Vyvojarske menu",
        ],
    ),
    (
        KEY_FULL_EQUIPMENT,
        [
            "Volle Ausrüstung",
            "Full equipment",
            "Équipement complet",
            "Equipaggiamento completo",
            "Equipo completo",
            "Volledige uitrusting",
            "Plna vybava",
        ],
    ),
    (
        KEY_CHEAT,
        [
            "Spieler ist",
            "Player is",
            "Le joueur est",
            "Il giocatore è",
            "El jugador es",
            "Speler is",
            "Hrac je",
        ],
    ),
    (
        KEY_ENTER_LEVEL,
        [
            "Starte in Level",
            "Start in level",
            "Commencer au niveau",
            "Inizia nel livello",
            "Empezar en el nivel",
            "Start in level",
            "Zacit v levelu",
        ],
    ),
    (
        KEY_APPLY,
        [
            "Ausführen",
            "Apply",
            "Appliquer",
            "Applica",
            "Aplicar",
            "Toepassen",
            "Provest",
        ],
    ),
    (
        KEY_REFINE,
        [
            "Grafik verfeinern",
            "Refine graphics",
            "Affiner les graphismes",
            "Affina la grafica",
            "Refinar gráficos",
            "Graphics verfijnen",
            "Vylepseni grafiky",
        ],
    ),
    (
        KEY_SMOOTH_TEXTURES,
        [
            "Texturen glätten",
            "Smooth textures",
            "Lisser les textures",
            "Ammorbidisci le texture",
            "Suavizar texturas",
            "Texturen gladmaken",
            "Vyhladit textury",
        ],
    ),
    (
        KEY_SMOOTH_FONTS,
        [
            "Schrift glätten",
            "Smooth fonts",
            "Lisser les polices",
            "Ammorbidisci i caratteri",
            "Suavizar fuentes",
            "Lettertypen gladmaken",
            "Vyhladit pismo",
        ],
    ),
    (
        KEY_STEADY,
        [
            "Ruhige Polygone",
            "Steady polygons",
            "Polygones stables",
            "Poligoni stabili",
            "Polígonos estables",
            "Stabiele polygonen",
            "Stabilni polygony",
        ],
    ),
    (
        KEY_MORE_GRAPHICS,
        [
            "Erweiterte Grafik",
            "Extended graphics",
            "Graphismes étendus",
            "Grafica estesa",
            "Gráficos ampliados",
            "Uitgebreide graphics",
            "Rozsirena grafika",
        ],
    ),
    (KEY_OFF, ["Aus", "Off", "Non", "No", "No", "Uit", "Ne"]),
    (
        KEY_SUBTLE,
        [
            "Dezent", "Subtle", "Discrets", "Leggera", "Sutiles", "Subtiel", "Jemna",
        ],
    ),
    (
        KEY_FULL,
        [
            "Voll",
            "Full",
            "Complets",
            "Completa",
            "Completos",
            "Volledig",
            "Plna",
        ],
    ),
    (
        KEY_VERSION,
        [
            "Version", "Version", "Version", "Versione", "Versión", "Versie", "Verze",
        ],
    ),
    (
        KEY_BUILT,
        [
            "Erstellt",
            "Built",
            "Compilé",
            "Compilato",
            "Compilado",
            "Gebouwd",
            "Sestaveno",
        ],
    ),
    (
        KEY_COMMIT,
        [
            "Commit", "Commit", "Commit", "Commit", "Commit", "Commit", "Commit",
        ],
    ),
    (
        KEY_PLATFORM,
        [
            "Plattform",
            "Platform",
            "Plate-forme",
            "Piattaforma",
            "Plataforma",
            "Platform",
            "Platforma",
        ],
    ),
    (
        KEY_GAME,
        ["Spiel", "Game", "Jeu", "Gioco", "Juego", "Spel", "Hra"],
    ),
    (
        KEY_LANGUAGE,
        [
            "Sprache", "Language", "Langue", "Lingua", "Idioma", "Taal", "Jazyk",
        ],
    ),
    (
        KEY_SKIP_INTRO,
        [
            "Intro-Videos überspringen",
            "Skip intro videos",
            "Passer les vidéos d'intro",
            "Salta i video introduttivi",
            "Saltar los vídeos de inicio",
            "Introvideo's overslaan",
            "Preskocit uvodni videa",
        ],
    ),
    (
        KEY_MANUAL,
        [
            "Handbuch",
            "Manual",
            "Manuel",
            "Manuale",
            "Manual",
            "Handleiding",
            "Prirucka",
        ],
    ),
    (
        KEY_QUIT,
        [
            "Beenden",
            "Quit",
            "Quitter",
            "Esci",
            "Salir",
            "Afsluiten",
            "Konec",
        ],
    ),
    // Each language by its own name, in every language.
    (KEY_LANGUAGE_NAMES[0], [LANGUAGES[0]; 7]),
    (KEY_LANGUAGE_NAMES[1], [LANGUAGES[1]; 7]),
    (KEY_LANGUAGE_NAMES[2], [LANGUAGES[2]; 7]),
    (KEY_LANGUAGE_NAMES[3], [LANGUAGES[3]; 7]),
    (KEY_LANGUAGE_NAMES[4], [LANGUAGES[4]; 7]),
    (KEY_LANGUAGE_NAMES[5], [LANGUAGES[5]; 7]),
    (KEY_LANGUAGE_NAMES[6], [LANGUAGES[6]; 7]),
];

/// The game's languages by their own names.
const LANGUAGES: [&str; 7] = [
    "Deutsch",
    "English",
    "Français",
    "Italiano",
    "Español",
    "Nederlands",
    "Cestina",
];

/// The game's version: the only executable lifted (German cover CD, also run with the English
/// data).
const GAME_VERSION: &str = "TechnoMage 1.04";

/// What this program runs on.
fn platform() -> String {
    if cfg!(target_family = "wasm") {
        return "Browser (WebAssembly)".into();
    }
    let os = match std::env::consts::OS {
        "linux" => "Linux",
        "windows" => "Windows",
        "macos" => "macOS",
        "android" => "Android",
        "ios" => "iOS",
        "horizon" => "Nintendo Switch",
        "vita" => "PlayStation Vita",
        other => other,
    };
    format!("{os} {}", std::env::consts::ARCH)
}

/// A page of ours in the options panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Graphics,
    Refine,
    Info,
    Dev,
}

/// Our pause-menu entries from `OUR_INDEX` on: their text and the page they open. The last, the
/// developer menu, only with the information page's switch on (`our_count`).
const OURS: [(&str, Page); 4] = [
    (KEY_GRAPHICS, Page::Graphics),
    (KEY_REFINE, Page::Refine),
    (KEY_INFO, Page::Info),
    (KEY_DEV_MENU, Page::Dev),
];

/// How many of `OURS` the pause menu has.
fn our_count() -> u32 {
    if DEV_MENU.load(std::sync::atomic::Ordering::Relaxed) {
        OURS.len() as u32
    } else {
        OURS.len() as u32 - 1
    }
}

/// The lines of a page: the key of the label and the value.
fn rows(m: Mem, page: Page) -> Vec<(&'static str, String)> {
    match page {
        // Its five entries are switches (the render resolution is among the information).
        Page::Graphics | Page::Refine | Page::Dev => Vec::new(),
        Page::Info => {
            let lang = language(m);
            let (w, h) = rc_hle::d3d::screen_render_size();
            vec![
                (KEY_RESOLUTION, format!("{w} x {h}")),
                (KEY_VERSION, env!("CARGO_PKG_VERSION").to_string()),
                (
                    KEY_BUILT,
                    option_env!("RC_BUILD_TIME").unwrap_or("?").to_string(),
                ),
                (
                    KEY_COMMIT,
                    option_env!("RC_COMMIT").unwrap_or("?").to_string(),
                ),
                (KEY_PLATFORM, platform()),
                (KEY_GAME, GAME_VERSION.to_string()),
            ]
            .into_iter()
            .chain([(
                KEY_LANGUAGE,
                LANGUAGES.get(lang).unwrap_or(&"?").to_string(),
            )])
            .collect()
        }
    }
}

/// Our text for `key` in language `lang` (English for a language we do not know).
fn text_for(key: &[u8], lang: u32) -> Option<&'static str> {
    let (_, t) = TEXTS.iter().find(|(k, _)| k.as_bytes() == key)?;
    Some(t.get(lang as usize).unwrap_or(&t[1]))
}

/// `s` in the game's code page (Windows-1252); `?` for what it lacks.
fn ansi(s: &str) -> Vec<u8> {
    s.chars()
        .map(|ch| {
            u16::try_from(u32::from(ch))
                .ok()
                .and_then(rc_hle::codepage::from_unicode)
        })
        .map(|b| b.unwrap_or(b'?'))
        .collect()
}

// --- State ---------------------------------------------------------------------------------------

/// Guest memory of ours, made on first use.
#[derive(Clone, Copy)]
struct Blocks {
    /// The pause menu with our entries.
    menu: u32,
    /// The main menu with ours.
    main: u32,
    /// Our keys, then a text buffer per key, then a buffer per value of a page's lines.
    strings: u32,
}

const STR_KEYS: u32 = 0;
const STR_KEYS_SIZE: u32 = 1024;
const STR_TEXTS: u32 = STR_KEYS + STR_KEYS_SIZE;
const STR_TEXT_SIZE: u32 = 64;
const STR_VALUES: u32 = STR_TEXTS + STR_TEXT_SIZE * TEXTS.len() as u32;
const STR_VALUE_SIZE: u32 = 64;
const ROWS_MAX: u32 = 8;
/// A file name for the game's `fopen` (`change_language`).
const STR_PATH: u32 = STR_VALUES + STR_VALUE_SIZE * ROWS_MAX;
const STR_PATH_SIZE: u32 = 64;
/// A key no text has (`text`).
const STR_NO_KEY: u32 = STR_PATH + STR_PATH_SIZE;
const STR_NO_KEY_SIZE: u32 = 16;
const STR_BYTES: u32 = STR_NO_KEY + STR_NO_KEY_SIZE;

struct State {
    blocks: Option<Blocks>,
    /// The options panel's entries, title and selection while ours are in their place.
    saved: Option<(Vec<u8>, u32, u32)>,
    /// Our page in the options panel, while it is shown.
    page: Option<Page>,
}

static STATE: Mutex<State> = Mutex::new(State {
    blocks: None,
    saved: None,
    page: None,
});

fn blocks(m: Mem) -> Blocks {
    let mut s = STATE.lock().expect("patch state");
    *s.blocks.get_or_insert_with(|| {
        let menu = rc_runtime::vm::heap_alloc(m, MENU_ENTRY * (MENU_MAX + 1), true);
        let main = rc_runtime::vm::heap_alloc(m, MENU_ENTRY * (MAIN_LEN + 2), true);
        let strings = rc_runtime::vm::heap_alloc(m, STR_BYTES, true);
        let mut at = strings + STR_KEYS;
        for (k, _) in TEXTS {
            m.write(at, k.as_bytes());
            m.st8(at + k.len() as u32, 0);
            at += k.len() as u32 + 1;
        }
        Blocks {
            menu,
            main,
            strings,
        }
    })
}

/// The guest address of our key `key`.
fn key_addr(b: Blocks, key: &str) -> u32 {
    let mut at = b.strings + STR_KEYS;
    for (k, _) in TEXTS {
        if *k == key {
            return at;
        }
        at += k.len() as u32 + 1;
    }
    unreachable!("{key} is one of ours")
}

fn put_str(m: Mem, at: u32, cap: u32, s: &[u8]) -> u32 {
    let n = s.len().min(cap as usize - 1);
    m.write(at, &s[..n]);
    m.st8(at + n as u32, 0);
    at
}

fn arg(c: &Cpu, i: u32) -> u32 {
    c.mem().ld32(c.r[ESP] + 4 + 4 * i)
}

// --- The string lookup: our keys first -----------------------------------------------------------

/// Our text for `key` in the game's language, as a guest string (None: not ours).
fn our_text(m: Mem, key: &[u8]) -> Option<u32> {
    let t = text_for(key, language(m) as u32)?;
    let i = TEXTS.iter().position(|(n, _)| n.as_bytes() == key)? as u32;
    let at = blocks(m).strings + STR_TEXTS + STR_TEXT_SIZE * i;
    Some(put_str(m, at, STR_TEXT_SIZE, &ansi(t)))
}

/// The input page's buttons "Ok", "Cancel" and "Default": the German cover CD's texts have none
/// of them, so its page draws none, and the page's tabs (`controls`) are where they would be. The
/// later CDs' texts have them, drawn over the tabs: looked up as missing there too (Escape leaves
/// the page, as in German).
const UNSHOWN_KEYS: [&[u8]; 3] = [b"KFG_OK", b"KFG_CANCEL", b"KFG_DEFAULT"];
/// A key no text has, for them.
const NO_KEY: &[u8] = b"RC_NO_TEXT";

fn text(c: &mut Cpu) {
    let m = c.mem();
    let key = arg(c, 0);
    if key != 0 {
        let k = m.cstr(key, 32);
        if let Some(at) = our_text(m, &k) {
            ret_cdecl(c, at);
            return;
        }
        if UNSHOWN_KEYS.contains(&k.as_slice()) {
            let at = blocks(m).strings + STR_NO_KEY;
            m.st32(c.r[ESP] + 4, put_str(m, at, STR_NO_KEY_SIZE, NO_KEY));
        }
    }
    call_original(c, TEXT);
}

// --- The pause menu with our entry ---------------------------------------------------------------

/// The pause menu's entries up to and with the end, as the menu reads them.
fn pause_len(m: Mem) -> u32 {
    let mut n = 0;
    while n < MENU_MAX - 1 && m.ld32(PAUSE_TABLE + MENU_ENTRY * n) != 0 {
        n += 1;
    }
    n
}

/// An entry of our pause menu: the game's (by its index there) or ours.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Game(u32),
    Save,
    Ours(Page),
}

/// Our menu's entry `i`.
fn entry(i: u32) -> Entry {
    match i {
        _ if i < SAVE_INDEX => Entry::Game(i),
        SAVE_INDEX => Entry::Save,
        _ if i < OUR_INDEX => Entry::Game(i - 1),
        _ if i < OUR_INDEX + our_count() => Entry::Ours(OURS[(i - OUR_INDEX) as usize].1),
        _ => Entry::Game(i - 1 - our_count()),
    }
}

/// The pause menu's entry `i` in ours.
fn our_index(i: u32) -> u32 {
    if i < SAVE_INDEX {
        i
    } else if i + 1 < OUR_INDEX {
        i + 1
    } else {
        i + 1 + our_count()
    }
}

/// Copy the entries' state (all but the key) between the pause menu and ours.
fn sync(m: Mem, to_original: bool) {
    let Some(b) = STATE.lock().expect("patch state").blocks else {
        return;
    };
    for i in 0..=pause_len(m) {
        let ours = b.menu + MENU_ENTRY * our_index(i);
        let orig = PAUSE_TABLE + MENU_ENTRY * i;
        for w in 1..4 {
            let (from, to) = if to_original {
                (ours, orig)
            } else {
                (orig, ours)
            };
            m.st32(to + 4 * w, m.ld32(from + 4 * w));
        }
    }
}

fn menu_open(c: &mut Cpu) {
    let m = c.mem();
    if arg(c, 0) == PAUSE_TABLE {
        let b = blocks(m);
        let n = pause_len(m);
        for i in 0..=n {
            let from = PAUSE_TABLE + MENU_ENTRY * i;
            for w in 0..4 {
                m.st32(
                    b.menu + MENU_ENTRY * our_index(i) + 4 * w,
                    m.ld32(from + 4 * w),
                );
            }
        }
        let ours = OURS.iter().take(our_count() as usize).map(|(key, _)| *key);
        // "Save game" goes on with the game as "Resume" does (`pause_chosen`); the others are like
        // "Configure input devices", actions that close the menu.
        let resume = [1, 2, 3].map(|w| m.ld32(PAUSE_TABLE + 4 * w));
        let action = [m.ld32(PAUSE_TABLE + MENU_ENTRY * 2 + 4), 0, 1];
        let entries = std::iter::once((SAVE_INDEX, KEY_SAVE, resume))
            .chain((OUR_INDEX..).zip(ours).map(|(i, key)| (i, key, action)));
        for (i, key, words) in entries {
            let to = b.menu + MENU_ENTRY * i;
            m.st32(to, key_addr(b, key));
            for (w, v) in (1..).zip(words) {
                m.st32(to + 4 * w, v);
            }
        }
        m.st32(c.r[ESP] + 4, b.menu);
        call_original(c, MENU_OPEN);
        // Its box was sized for the game's entries: a line more for each of ours.
        let line = u32::from(m.ld8(m.ld32(MENU_FONT) + FONT_LINE));
        m.st32(
            MENU_BOX_HEIGHT,
            m.ld32(MENU_BOX_HEIGHT) + (1 + our_count()) * line,
        );
        return;
    }
    if arg(c, 0) == MAIN_TABLE && crate::manual::file(language(m) as u32).is_some() {
        let b = blocks(m);
        for i in 0..=MAIN_LEN {
            let from = MAIN_TABLE + MENU_ENTRY * i;
            let to = b.main + MENU_ENTRY * (i + u32::from(i >= MANUAL_INDEX));
            for w in 0..4 {
                m.st32(to + 4 * w, m.ld32(from + 4 * w));
            }
        }
        // Like the last entry: an action that closes the menu.
        let ours = b.main + MENU_ENTRY * MANUAL_INDEX;
        for w in 1..4 {
            m.st32(
                ours + 4 * w,
                m.ld32(MAIN_TABLE + MENU_ENTRY * MANUAL_INDEX + 4 * w),
            );
        }
        m.st32(ours, key_addr(b, KEY_MANUAL));
        m.st32(c.r[ESP] + 4, b.main);
        let top = c.r[ESP] + 4 + 4 * 3;
        m.st32(top, m.ld32(top) - MAIN_UP * m.ld32(SCREEN_H) / 480);
    }
    call_original(c, MENU_OPEN);
}

/// A main menu callback with an entry's index first: the manual, or the original's with its
/// index.
fn main_callback(c: &mut Cpu, f: u32, ours: fn(&mut Cpu)) {
    let m = c.mem();
    let open = STATE.lock().expect("patch state").blocks.map(|b| b.main);
    if open == Some(m.ld32(MENU_TABLE)) {
        let i = arg(c, 0);
        if i == MANUAL_INDEX {
            ours(c);
            return;
        }
        m.st32(c.r[ESP] + 4, i - u32::from(i > MANUAL_INDEX));
    }
    call_original(c, f);
}

fn main_value(c: &mut Cpu) {
    main_callback(c, MAIN_VALUE, |c| ret_cdecl(c, 0));
}

fn main_chosen(c: &mut Cpu) {
    main_callback(c, MAIN_CHOSEN, |c| {
        let m = c.mem();
        crate::manual::show(c, language(m) as u32, FACE);
        // The menu closed itself for it: there again, at this entry, its demo not due soon.
        m.st32(MENU_AT, m.ld32(MENU_TABLE) + MENU_ENTRY * MANUAL_INDEX);
        m.st32(DEMO_DUE, DEMO_AFTER);
        ret_cdecl(c, 0);
    });
}

/// A pause-menu callback with an entry index first: ours, or the original's with its index.
fn pause_callback(c: &mut Cpu, f: u32, ours: fn(&mut Cpu, Page)) {
    let open = STATE.lock().expect("patch state").blocks.map(|b| b.menu);
    if open.is_none() || c.mem().ld32(MENU_TABLE) != open.unwrap_or(0) {
        call_original(c, f); // not our menu (a build lifted without the hooks)
        return;
    }
    let i = arg(c, 0);
    let m = c.mem();
    match entry(i) {
        Entry::Ours(page) => ours(c, page),
        Entry::Save => {
            // The game goes on, then the book opens.
            m.st32(c.r[ESP] + 4, 0);
            call_original(c, f);
            if f == PAUSE_CHOSEN {
                BOOK.store(BOOK_DUE, std::sync::atomic::Ordering::Relaxed);
            }
        }
        Entry::Game(j) => {
            if f == PAUSE_CHOSEN && j == 1 {
                // The real options, after ours; the press that chose them turns no language.
                restore_options(m);
                CHECKBOX_QUIET.store(
                    rc_platform::frame_number() + 15,
                    std::sync::atomic::Ordering::Relaxed,
                );
            }
            m.st32(c.r[ESP] + 4, j);
            sync(m, true);
            call_original(c, f);
            sync(m, false);
        }
    }
}

// --- "Save game": the book, as F11 opens it ------------------------------------------------------

/// What "Save game" still has to do: nothing, to open the book once the game goes on, or to go to
/// "Save" in it once it is open.
static BOOK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
const BOOK_DUE: u8 = 1;
const BOOK_OPENS: u8 = 2;
/// The state in which the game is played, and the one with the book open over it.
const PLAYS: u32 = 0x800;
const BOOK_STATE: u32 = 0xa00;
/// Frames until the picture for the saved game is taken (before the book shows).
const PICTURE_DUE: u32 = 0x0059_de14;
/// The book's menu: load, save, delete, end; the bit of an entry that cannot be chosen.
const BOOK_TABLE: u32 = 0x0056_3960;
const BOOK_SAVE: u32 = 1;
const BOOK_END: u32 = 3;
const ENTRY_FLAGS: u32 = 6;
const ENTRY_OFF: u16 = 0x8000;

/// Each frame: the book opened for "Save game" once the game is played again.
fn open_book(m: Mem) {
    use std::sync::atomic::Ordering::Relaxed;
    let up = ENTER_UP.load(Relaxed);
    if up != 0 && rc_platform::frame_number() >= up {
        ENTER_UP.store(0, Relaxed);
        enter(false);
    }
    if BOOK.load(Relaxed) == BOOK_DUE && m.ld32(PAUSE_STATE) == PLAYS && m.ld32(MENU_FLAGS) == 0 {
        m.st32(PAUSE_STATE, BOOK_STATE);
        m.st32(PICTURE_DUE, 3);
        BOOK.store(BOOK_OPENS, Relaxed);
    }
}

/// The book shows its pages: opened with "Save game" it stands at "Save", not at "End".
pub(crate) fn book_is_open(m: Mem) {
    use std::sync::atomic::Ordering::Relaxed;
    if m.ld32(MENU_TABLE) != BOOK_TABLE || BOOK.swap(0, Relaxed) != BOOK_OPENS {
        return;
    }
    let save = BOOK_TABLE + MENU_ENTRY * BOOK_SAVE;
    if m.ld16(save + ENTRY_FLAGS) & ENTRY_OFF == 0 {
        m.st32(MENU_AT, save);
    }
}

/// The book closes: its menu's last entry, "End", chosen with Enter (the menu has read this frame's
/// keys already), which `open_book` lets go.
pub(crate) fn end_book(m: Mem) {
    if m.ld32(MENU_TABLE) == BOOK_TABLE {
        m.st32(MENU_AT, BOOK_TABLE + MENU_ENTRY * BOOK_END);
        enter(true);
        ENTER_UP.store(
            rc_platform::frame_number() + 4,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}

/// The frame Enter is let go in (0: it is not held).
static ENTER_UP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn enter(down: bool) {
    rc_platform::input(rc_platform::Input::Key {
        scan: 0x1c,
        vk: 0x0d,
        down,
    });
}

/// The pointer is not shown, as after a direction was pressed.
pub(crate) fn put_pointer_away(m: Mem) {
    m.st32(MOUSE, m.ld32(MOUSE) & !POINTER_ON);
}

fn pause_value(c: &mut Cpu) {
    pause_callback(c, PAUSE_VALUE, |c, _| ret_cdecl(c, 0));
}

fn pause_chosen(c: &mut Cpu) {
    pause_callback(c, PAUSE_CHOSEN, |c, page| {
        show_page(c, page);
        let m = c.mem();
        *MENU_STATE.lock().expect("menu state") = (m.ld32(PAUSE_STATE), m.ld32(MENU_FLAGS));
        // As "Options" does: the panel slides in, the menu waits for it.
        m.st32(PAUSE_SEEN, u32::MAX);
        m.st32(PAUSE_STATE, (m.ld32(PAUSE_STATE) & !0x800) | 2);
        m.st32(MENU_FLAGS, m.ld32(MENU_FLAGS) | 2);
        ret_cdecl(c, 0);
    });
}

// --- The options panel with our pages -------------------------------------------------------------

/// Put our page into the options panel: one entry that draws its lines, and its title (the
/// panel's own are kept until it is hidden).
fn show_page(c: &mut Cpu, page: Page) {
    let m = c.mem();
    let b = blocks(m);
    {
        let mut s = STATE.lock().expect("patch state");
        if s.saved.is_none() {
            let mut entries = vec![0u8; OPTIONS_BYTES];
            m.read(OPTIONS_TABLE, &mut entries);
            s.saved = Some((entries, m.ld32(OPTIONS_TITLE), m.ld32(OPTIONS_SELECTED)));
        }
        s.page = Some(page);
    }
    // Laid out as the first volume line; not selectable, no slider (drawn in options_entry).
    let e = OPTIONS_TABLE;
    let like = m.ld32(e + 4);
    let top = i32::from(m.ld16(e + 6) as i16);
    m.write(e, &[0u8; OPTIONS_BYTES - OPTIONS_ENTRY_SIZE as usize]);
    if let Some((key, _)) = rows(m, page).first() {
        m.st32(e, key_addr(b, key));
        m.st32(e + 4, like);
        m.st16(e + 8, (-60i16) as u16);
        m.st16(e + 0xc, 2);
        m.st16(e + 0x20, 0xffff);
    }
    let mut selected = e;
    CHECKBOX_QUIET.store(
        rc_platform::frame_number() + 15,
        std::sync::atomic::Ordering::Relaxed,
    );
    if !switches(page).is_empty() {
        // The switches (below the line): selectable, a value of 0 or 1 that the panel's own left
        // and right keys change.
        for (i, sw) in switches(page).iter().enumerate() {
            let k = switch_entry(page, i);
            m.st32(k, key_addr(b, sw.key));
            m.st32(k + 4, like);
            if page == Page::Dev {
                // Its level names are long: everything a fifth of the panel's frame (about 800
                // thousandths of the screen's width) further left.
                m.st16(k + 4, (i32::from(like as u16 as i16) - DEV_LEFT) as u16);
            }
            // Below the page's lines, at their distance.
            let row = if has_lines(page) {
                rows(m, page).len() as i32 + i as i32
            } else {
                i as i32
            };
            m.st16(k + 6, (top + line_step(m, page) * row) as u16);
            m.st16(k + 8, (-60i16) as u16);
            m.st16(k + 0xc, 2);
            m.st16(k + 0xe, 1);
            m.st16(k + 0x10, u16::from((sw.get)()));
            m.st16(k + 0x12, u16::from(sw.levels() - 1));
            m.st16(k + 0x20, 0xffff);
        }
        selected = switch_entry(page, 0);
    }
    set_page_title(c, page);
    m.st32(OPTIONS_SELECTED, selected);
}

/// The options panel's title: our page's name (in the game's language).
fn set_page_title(c: &mut Cpu, page: Page) {
    let m = c.mem();
    let title_key = OURS
        .iter()
        .find(|o| o.1 == page)
        .map_or(KEY_GRAPHICS, |o| o.0);
    let title = call_guest(c, TEXT, &[key_addr(blocks(m), title_key)]);
    m.st32(OPTIONS_TITLE, title);
}

/// Set when the language changed: the panel's own entries are set up again (their labels and its
/// title are texts it looked up), at once when they are shown, else once our page has slid out.
static OPTIONS_STALE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The options panel's own entries again.
fn restore_options(m: Mem) {
    let saved = {
        let mut s = STATE.lock().expect("patch state");
        s.page = None;
        s.saved.take()
    };
    if let Some((entries, title, selected)) = saved {
        m.write(OPTIONS_TABLE, &entries);
        m.st32(OPTIONS_TITLE, title);
        m.st32(OPTIONS_SELECTED, selected);
    }
}

fn showing() -> Option<Page> {
    STATE.lock().expect("patch state").page
}

fn options_setup(c: &mut Cpu) {
    restore_options(c.mem()); // a level loads: the panel is set up from its own entries
    call_original(c, OPTIONS_SETUP);
    add_extra_entries(c.mem());
}

fn options_frame(c: &mut Cpu) {
    use std::sync::atomic::Ordering;
    call_original(c, OPTIONS_FRAME);
    let m = c.mem();
    if showing().is_some() {
        if m.ld32(PAUSE_STATE) & 2 == 0 && m.ld32(OPTIONS_SLIDE) == 0 {
            restore_options(m); // slid out
            if OPTIONS_STALE.swap(false, Ordering::Relaxed) {
                call_guest(c, OPTIONS_SETUP, &[]);
            }
        }
    } else if OPTIONS_STALE.swap(false, Ordering::Relaxed) {
        // The panel's own entries in the new language where they are, as they were.
        let (selected, slide) = (m.ld32(OPTIONS_SELECTED), m.ld32(OPTIONS_SLIDE));
        call_guest(c, OPTIONS_SETUP, &[]);
        m.st32(OPTIONS_SELECTED, selected);
        m.st32(OPTIONS_SLIDE, slide);
    }
}

/// The options panel's entries of ours after the game's four: the language (in a package of
/// several) and the intro videos; selectable, drawn by us (`options_entry`).
fn extra_switches() -> Vec<&'static Switch> {
    let mut v = Vec::new();
    if multilingual() {
        v.push(&LANGUAGE_SWITCH);
    }
    v.push(&SKIP_INTRO_SWITCH);
    v
}

/// The options entry of our extra entry `i`.
fn extra_entry(i: usize) -> u32 {
    OPTIONS_TABLE + (GAME_ENTRIES + i as u32) * OPTIONS_ENTRY_SIZE
}

/// Which of our extra entries an options entry is, if it is one (with the game's own entries
/// shown).
fn extra_at(e: u32) -> Option<(usize, &'static Switch)> {
    extra_switches()
        .into_iter()
        .enumerate()
        .find(|&(i, _)| extra_entry(i) == e)
}

/// The four entries' key strings moved into our memory, out of the room after the table (once:
/// the table is the game's data, its entries keep the new pointers).
fn move_keys(m: Mem) {
    for i in 0..GAME_ENTRIES {
        let e = OPTIONS_TABLE + i * OPTIONS_ENTRY_SIZE;
        let key = m.ld32(e);
        if (OPTIONS_KEYS..OPTIONS_KEYS_END).contains(&key) {
            let text = m.cstr(key, 16);
            let at = rc_runtime::vm::heap_alloc(m, 16, true);
            m.write(at, &text);
            m.st32(e, at);
        }
    }
}

/// The game's four entries' lines and slide offsets as the game has them: the first volume's and
/// gamma's (which lies a gap below the volumes), taken before they are moved.
static PLACES: std::sync::OnceLock<(i32, i32, i32, i32)> = std::sync::OnceLock::new();

/// Our extra entries put in after the game's four, and the end after them. The panel's frame
/// holds the lines from the first volume's to gamma's: all of them evenly between (with two of
/// ours at the distance of our pages' lines). Done at each set-up (the places from the game's
/// first, the values from the settings).
fn add_extra_entries(m: Mem) {
    let entry = |i: u32| OPTIONS_TABLE + i * OPTIONS_ENTRY_SIZE;
    if m.ld32(entry(GAME_ENTRIES - 1)) == 0 {
        return;
    }
    move_keys(m);
    let i16_at = |a: u32| i32::from(m.ld16(a) as i16);
    let (y0, y1, s0, s1) = *PLACES.get_or_init(|| {
        let last = entry(GAME_ENTRIES - 1);
        (
            i16_at(entry(0) + 6),
            i16_at(last + 6),
            i16_at(entry(0) + 0xa),
            i16_at(last + 0xa),
        )
    });
    let extras = extra_switches();
    let rows = GAME_ENTRIES as i32 + extras.len() as i32;
    let at = |r: i32, a: i32, b: i32| (a + (b - a) * r / (rows - 1)) as i16 as u16;
    for r in 0..GAME_ENTRIES {
        let e = entry(r);
        m.st16(e + 6, at(r as i32, y0, y1));
        m.st16(e + 0xa, at(r as i32, s0, s1));
    }
    let like = entry(GAME_ENTRIES - 1);
    let key = |sw: &Switch| key_addr(blocks(m), sw.key);
    for (i, sw) in extras.iter().enumerate() {
        let (e, r) = (extra_entry(i), GAME_ENTRIES as i32 + i as i32);
        m.write(e, &[0u8; OPTIONS_ENTRY_SIZE as usize]);
        m.st32(e, key(sw));
        m.st16(e + 4, m.ld16(like + 4));
        m.st16(e + 6, at(r, y0, y1));
        m.st16(e + 8, m.ld16(like + 8));
        m.st16(e + 0xa, at(r, s0, s1));
        m.st16(e + 0xc, 2);
        m.st16(e + 0xe, 1);
        m.st16(e + 0x10, u16::from((sw.get)()));
        m.st16(e + 0x12, u16::from(sw.levels() - 1));
        m.st16(e + 0x20, 0xffff);
    }
    m.write(
        extra_entry(extras.len()),
        &[0u8; OPTIONS_ENTRY_SIZE as usize],
    );
}

/// The distance of our lines (thousandths of the screen height; the volumes' is 70).
const ROW_STEP: i32 = 55;

/// The lines the options panel's frame holds at `ROW_STEP`.
const ROWS_FIT: i32 = 6;

/// The distance of a page's lines and switches: closer when there are more than the frame
/// holds.
fn line_step(m: Mem, page: Page) -> i32 {
    let lines = if has_lines(page) {
        rows(m, page).len()
    } else {
        0
    };
    match (lines + switches(page).len()) as i32 {
        n if n > ROWS_FIT => ROW_STEP * (ROWS_FIT - 1) / (n - 1),
        _ => ROW_STEP,
    }
}

/// A switch of the graphics page: its label, and the setting it turns on and off.
struct Switch {
    key: &'static str,
    /// Its name in the settings file.
    name: &'static str,
    /// Its value, 0 to `levels - 1` (off and on for most).
    get: fn() -> u8,
    set: fn(u8),
    levels: u8,
    /// How many values it has now, if not always `levels` (at most that many): the language's,
    /// the package's languages.
    count: Option<fn() -> u8>,
    /// Its values' texts (none: off, on, extended).
    values: &'static [&'static str],
    /// Done when chosen (Enter, a click) with its value, instead of turning it (the panel's
    /// left and right keys still do): an action, or a choice to act on.
    act: Option<fn(&mut Cpu, u8)>,
    /// Done when its value changes, instead of keeping it in the settings.
    changed: Option<fn(&mut Cpu, u8)>,
    /// Its value's text, if not one of `values` (the text's address).
    text: Option<fn(Mem, u8) -> u32>,
}

impl Switch {
    /// How many values it has now.
    fn levels(&self) -> u8 {
        self.count
            .map_or(self.levels, |f| f().clamp(1, self.levels))
    }
}

/// The graphics page's switches, the options panel's entries (the table has room for five
/// entries and the end).
const GRAPHICS: [Switch; 5] = [
    Switch {
        key: KEY_SCALE,
        name: "resolution",
        get: rc_platform::render::resolution,
        set: rc_platform::render::set_resolution,
        levels: rc_platform::render::RESOLUTIONS,
        count: None,
        values: &[KEY_ORIGINAL, KEY_X15, KEY_X2, KEY_X25, KEY_X3, KEY_NATIVE],
        act: None,
        changed: None,
        text: None,
    },
    Switch {
        key: KEY_WIDESCREEN,
        name: "widescreen",
        get: || u8::from(rc_platform::render::widescreen()),
        set: |v| rc_platform::render::set_widescreen(v != 0),
        levels: 2,
        count: None,
        values: &[],
        act: None,
        changed: None,
        text: None,
    },
    Switch {
        key: KEY_ANTIALIAS,
        name: "antialiasing",
        get: || u8::from(rc_platform::render::antialias()),
        set: |v| rc_platform::render::set_antialias(v != 0),
        levels: 2,
        count: None,
        values: &[],
        act: None,
        changed: None,
        text: None,
    },
    Switch {
        key: KEY_SHOW_FPS,
        name: "show_fps",
        get: rc_platform::render::show_fps,
        set: rc_platform::render::set_show_fps,
        // Off, the frame rate, and with where a frame's time goes.
        levels: 3,
        count: None,
        values: &[],
        act: None,
        changed: None,
        text: None,
    },
    Switch {
        key: KEY_FRAME_LIMIT,
        name: "frame_limit",
        get: rc_platform::render::frame_limit,
        set: rc_platform::render::set_frame_limit,
        levels: 6,
        count: None,
        values: &[
            KEY_UNLIMITED,
            KEY_FPS30,
            KEY_FPS60,
            KEY_FPS90,
            KEY_FPS120,
            KEY_VSYNC,
        ],
        act: None,
        changed: None,
        text: None,
    },
];

/// The refining page's switches (no line above them); the last one not where there are no extended
/// graphics.
const REFINE: &[Switch] = if rc_platform::render::HAS_EXTENDED {
    &REFINING
} else {
    REFINING.split_at(REFINING.len() - 1).0
};
const REFINING: [Switch; 4] = [
    Switch {
        key: KEY_SMOOTH_TEXTURES,
        name: "smooth_textures",
        get: || u8::from(rc_platform::render::smooth_textures()),
        set: |v| rc_platform::render::set_smooth_textures(v != 0),
        levels: 2,
        count: None,
        values: &[],
        act: None,
        changed: None,
        text: None,
    },
    Switch {
        key: KEY_SMOOTH_FONTS,
        name: "smooth_fonts",
        get: || u8::from(rc_platform::render::smooth_fonts()),
        set: |v| rc_platform::render::set_smooth_fonts(v != 0),
        levels: 2,
        count: None,
        values: &[],
        act: None,
        changed: None,
        text: None,
    },
    Switch {
        key: KEY_STEADY,
        name: "steady_polygons",
        get: || u8::from(rc_platform::render::steady()),
        set: |v| rc_platform::render::set_steady(v != 0),
        levels: 2,
        count: None,
        values: &[],
        act: None,
        changed: None,
        text: None,
    },
    Switch {
        key: KEY_MORE_GRAPHICS,
        name: "extended_graphics",
        get: rc_platform::render::extended,
        set: rc_platform::render::set_extended,
        levels: 3,
        count: None,
        values: &[KEY_OFF, KEY_SUBTLE, KEY_FULL],
        act: None,
        changed: None,
        text: None,
    },
];

// Our pages' entries and the end fit the table.
const _: () = assert!((1 + GRAPHICS.len()) * OPTIONS_ENTRY_SIZE as usize <= OPTIONS_BYTES);
const _: () = assert!(GRAPHICS.len() <= SWITCHES_MAX && REFINE.len() <= SWITCHES_MAX);
const _: () = assert!((1 + REFINE.len()) * OPTIONS_ENTRY_SIZE as usize <= OPTIONS_BYTES);
const _: () = assert!((2 + INFO.len()) * OPTIONS_ENTRY_SIZE as usize <= OPTIONS_BYTES);

/// The information page's switch, below its lines: the game's developer entries at the end of
/// the pause menu (`dev_menu`).
const INFO: [Switch; 1] = [DEV_MENU_SWITCH];

const DEV_MENU_SWITCH: Switch = Switch {
    key: KEY_DEV_MENU,
    name: "dev_menu",
    get: || u8::from(DEV_MENU.load(std::sync::atomic::Ordering::Relaxed)),
    set: |v| DEV_MENU.store(v != 0, std::sync::atomic::Ordering::Relaxed),
    levels: 2,
    count: None,
    values: &[],
    act: None,
    changed: None,
    text: None,
};

/// The language, in a package of several (the options panel's fifth entry): German, English,
/// French, Italian, Spanish, Dutch, Czech (the game's order; kept in the settings as `language` once
/// chosen, `change_language`).
const LANGUAGE_SWITCH: Switch = Switch {
    key: KEY_LANGUAGE,
    name: "",
    // The chosen one's place among the package's languages.
    get: || {
        let l = CHOSEN_LANGUAGE.load(std::sync::atomic::Ordering::Relaxed);
        package_languages()
            .iter()
            .position(|&p| p == l)
            .unwrap_or(0) as u8
    },
    set: |_| {},
    levels: KEY_LANGUAGE_NAMES.len() as u8,
    count: Some(|| package_languages().len() as u8),
    values: &[],
    act: None,
    changed: Some(|c, v| {
        if let Some(&l) = package_languages().get(usize::from(v)) {
            change_language(c, l);
        }
    }),
    text: Some(|m, v| {
        let l = package_languages()
            .get(usize::from(v))
            .copied()
            .unwrap_or(0);
        our_text(m, KEY_LANGUAGE_NAMES[usize::from(l)].as_bytes()).unwrap_or(0)
    }),
};

/// Whether the pause menu has our developer menu.
static DEV_MENU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The selected entry's highlight (a dark grey rectangle the entry's drawing made from `from`
/// on) over the panel's frame's whole width: the developer page's lines begin further left
/// (`DEV_LEFT`) than it does. On the 640 pixels it lies from 104 to 548, the frame inside from
/// 68 to 572; moved and widened in proportion to its own width (the panel slides in), as
/// measured to fill the frame.
fn widen_highlight(m: Mem, from: u32) {
    let to = m.ld32(PRIM_NEXT);
    let mut p = from;
    while p + 0x18 <= to {
        if m.ld8(p + 0xf) & 0xfc == 0x60 && m.ld32(p + 0xc) & 0xff_ffff == 0x40_4040 {
            let x = i32::from(m.ld16(p + 0x10) as i16);
            let w = i32::from(m.ld16(p + 0x14) as i16);
            let wide = w * 516 / 444;
            m.st16(p + 0x10, (x - w * 46 / 444) as u16);
            m.st16(p + 0x14, wide as u16);
            return;
        }
        p += 4;
    }
}

/// How much further left the developer page's lines are (thousandths of the screen's width).
const DEV_LEFT: i32 = 160;

/// The game's developer entries in its pause menu (after its end, shown with its developer flag
/// `0x59cc24`, which we leave off): the cheat mode and the level to start in, by their index
/// for its callbacks.
const PAUSE_CHEAT: u32 = 6;
const PAUSE_LEVEL: u32 = 7;
/// The cheat mode (0 mortal, 1 invincible, 2 god), as the game has it.
const CHEAT_MODE: u32 = 0x0059_cb00;
static CHEAT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// The levels to start in: (name, world | stage << 8) each, the names the game's own (English).
const LEVEL_NAMES: u32 = 0x0056_3c90;
const LEVELS: u8 = 37;
static LEVEL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The pause state and the menu's flags when the menu chose one of our pages (`pause_chosen`).
static MENU_STATE: Mutex<(u32, u32)> = Mutex::new((0, 0));

/// Start in level `v` as the game's developer entry does: its value, then its callback (the
/// panel's entries back first: the level sets the panel up again).
fn start_level(c: &mut Cpu, v: u8) {
    let m = c.mem();
    m.st32(PAUSE_TABLE + MENU_ENTRY * PAUSE_LEVEL + 8, u32::from(v));
    restore_options(m);
    // The pause state and the menu's flags as the menu chose our page (before the panel opened):
    // as when the game's entry is chosen from the menu. From the panel's state the callback
    // started the level, but the game stayed paused after its video.
    let (state, flags) = *MENU_STATE.lock().expect("menu state");
    m.st32(PAUSE_STATE, state);
    m.st32(MENU_FLAGS, flags);
    call_unhooked(c, PAUSE_CHOSEN, &[PAUSE_LEVEL]);
}

/// Call the game's function at `addr` past a hook of ours (cdecl, `args` pushed).
fn call_unhooked(c: &mut Cpu, addr: u32, args: &[u32]) -> u32 {
    let saved = c.r;
    for &a in args.iter().rev() {
        c.push32(a);
    }
    c.push32(rc_runtime::dispatch::CALLBACK_RETURN);
    call_original(c, addr);
    let eax = c.r[EAX];
    c.r = saved;
    c.r[EAX] = eax;
    eax
}

/// The developer page: full equipment, the game's own cheat mode (mortal, invincible, god) and
/// its start in any of 37 levels, which its pause menu shows with its developer flag.
const DEV: [Switch; 3] = [
    Switch {
        key: KEY_FULL_EQUIPMENT,
        name: "",
        get: || 0,
        set: |_| {},
        // Two values of one text: the panel's own keys move past an entry without a range.
        levels: 2,
        count: None,
        values: &[KEY_APPLY, KEY_APPLY],
        act: Some(full_equipment),
        changed: None,
        text: None,
    },
    Switch {
        key: KEY_CHEAT,
        name: "",
        get: || CHEAT.load(std::sync::atomic::Ordering::Relaxed),
        set: |v| CHEAT.store(v, std::sync::atomic::Ordering::Relaxed),
        levels: 3,
        count: None,
        values: &["OPT_CHEAT_NONE", "OPT_CHEAT_INV", "OPT_CHEAT_GOD"],
        act: None,
        changed: Some(|c, v| {
            // The game's own: its value text callback sets the mode as the menu turns it.
            call_unhooked(c, PAUSE_VALUE, &[PAUSE_CHEAT, u32::from(v)]);
        }),
        text: None,
    },
    Switch {
        key: KEY_ENTER_LEVEL,
        name: "",
        get: || LEVEL.load(std::sync::atomic::Ordering::Relaxed),
        set: |v| LEVEL.store(v, std::sync::atomic::Ordering::Relaxed),
        levels: LEVELS,
        count: None,
        values: &[],
        act: Some(start_level),
        changed: Some(|_, _| {}),
        text: Some(|m, v| m.ld32(LEVEL_NAMES + 8 * u32::from(v))),
    },
];
const _: () = assert!((1 + DEV.len()) * OPTIONS_ENTRY_SIZE as usize <= OPTIONS_BYTES);

/// The game's item table: 12 bytes an entry (its name, …, the count at +8), in the order of a
/// saved game's counts (RESEARCH.md, "Saved games").
const ITEMS: u32 = 0x0055_8f30;
/// Adds an item the way loading a saved game does (the entry, the count): into its ring or the
/// rucksack.
const ADD_ITEM: u32 = 0x0040_130c;

/// Every weapon, spell, defence item and tool, the ammunition, potions, torches and chalk full,
/// a compass and gold; no keys, crystals or quest items (they steer the story).
fn full_equipment(c: &mut Cpu, _: u8) {
    let m = c.mem();
    // (first index, last index, count): weapons, spells, defence, tools; ammunition, potions
    // and antidotes; unlit torches; the compass; chalk.
    const WANT: [(u32, u32, u32); 5] = [
        (0, 26, 1),
        (27, 37, 99),
        (47, 47, 99),
        (49, 49, 1),
        (50, 50, 99),
    ];
    const GOLD: u32 = 51;
    for (first, last, want) in WANT {
        for i in first..=last {
            let entry = ITEMS + 12 * i;
            let have = m.ld32(entry + 8);
            if have < want {
                call_guest(c, ADD_ITEM, &[entry, want - have]);
                m.st32(entry + 8, want);
            }
        }
    }
    let gold = ITEMS + 12 * GOLD + 8;
    m.st32(gold, m.ld32(gold).max(50_000));
}

/// The most switches a page has.
const SWITCHES_MAX: usize = 5;

/// A page's switches.
fn switches(page: Page) -> &'static [Switch] {
    match page {
        Page::Graphics => &GRAPHICS,
        Page::Refine => REFINE,
        Page::Info => &INFO,
        Page::Dev => &DEV,
    }
}

/// Every switch, for the settings file.
fn all_switches() -> impl Iterator<Item = &'static Switch> {
    GRAPHICS
        .iter()
        .chain(REFINE.iter())
        .chain(INFO.iter())
        .chain(std::iter::once(&SKIP_INTRO_SWITCH))
}

/// The options panel's "Skip intro videos": the logos at the start (`SFLOGO`, `LOGO`) and the
/// intro of a new game (`INTRO`) are not played (`play_video`); kept in the settings.
const SKIP_INTRO_SWITCH: Switch = Switch {
    key: KEY_SKIP_INTRO,
    name: "skip_intro",
    get: || u8::from(SKIP_INTRO.load(std::sync::atomic::Ordering::Relaxed)),
    set: |v| SKIP_INTRO.store(v != 0, std::sync::atomic::Ordering::Relaxed),
    levels: 2,
    count: None,
    values: &[],
    act: None,
    changed: None,
    text: None,
};

static SKIP_INTRO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The videos "Skip intro videos" leaves out (by file name).
const INTRO_VIDEOS: [&[u8]; 3] = [b"SFLOGO.BIK", b"LOGO.BIK", b"INTRO.BIK"];

/// Whether a page has lines of text (`rows`; the first entry draws them).
fn has_lines(page: Page) -> bool {
    page == Page::Info
}

/// The entry a page's switches begin at (after its lines, if it has them).
fn first_switch(page: Page) -> u32 {
    u32::from(has_lines(page))
}

/// The options entry of switch `i` of `page`.
fn switch_entry(page: Page, i: usize) -> u32 {
    OPTIONS_TABLE + OPTIONS_ENTRY_SIZE * (first_switch(page) + i as u32)
}

/// The switch an options entry is, if it is one.
fn switch_at(page: Page, e: u32) -> Option<usize> {
    (0..switches(page).len()).find(|&i| switch_entry(page, i) == e)
}

/// The first frame the switch takes input again (a moment after each turn and after the page
/// opened: the press that chose the page is still down).
static CHECKBOX_QUIET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Where an options entry's text goes: the label's right end, the value's start (where a
/// slider is), its top, as the game places its entries (sliding in from the side).
fn entry_place(m: Mem, e: u32) -> (i32, i32, i32) {
    let i16_at = |a: u32| i32::from(m.ld16(a) as i16);
    let w = m.ld32(SCREEN_W) as i32;
    let h = m.ld32(SCREEN_H) as i32;
    let (x, y) = (i16_at(e + 4), i16_at(e + 6));
    let slide = m.ld32(OPTIONS_SLIDE) as i32 + i16_at(e + 0xa);
    let x = if slide < 0 {
        -500
    } else if slide > 0x400 {
        x
    } else {
        ((i16_at(SINE + 4 * (slide & 0xfff) as u32) * (x + 500)) >> 12) - 500
    };
    let metrics = m.ld32(OPTIONS_METRICS);
    let number_x = w * x / 1000 - i32::from(m.ld8(metrics + 9));
    let label_x = i16_at(e + 8) * w / 1000 + number_x;
    // The game aligns both to the right: the label before the number, the number where its
    // slider begins. Our values are longer than a number: they go where the slider is.
    (label_x, number_x + w / 50, y * h / 1000)
}

/// A line of the panel: `label` ending at `label_x`, `value` from `value_x` on (guest strings).
fn draw_line(c: &mut Cpu, label: u32, value: u32, (label_x, value_x, y): (i32, i32, i32)) {
    let (font, colour) = (c.mem().ld32(OPTIONS_FONT), 0x80);
    for (t, at, align) in [(label, label_x, ALIGN_RIGHT), (value, value_x, ALIGN_LEFT)] {
        call_guest(
            c,
            DRAW_TEXT,
            &[
                font, t, at as u32, y as u32, 0x12, colour, colour, colour, 2, align,
            ],
        );
    }
}

/// One entry of the options panel; ours draws its page's lines (the label, and the value where
/// a slider would be), and the graphics page's box.
fn options_entry(c: &mut Cpu) {
    let e = arg(c, 0);
    let page = showing();
    match page {
        Some(page) if e == OPTIONS_TABLE && has_lines(page) => {
            let m = c.mem();
            let (label_x, value_x, top) = entry_place(m, e);
            let h = m.ld32(SCREEN_H) as i32;
            let b = blocks(m);
            let rows = rows(m, page);
            let step = line_step(m, page);
            for (r, (key, value)) in rows.into_iter().take(ROWS_MAX as usize).enumerate() {
                let label = our_text(m, key.as_bytes()).unwrap_or(0);
                let at = b.strings + STR_VALUES + STR_VALUE_SIZE * r as u32;
                let value = put_str(m, at, STR_VALUE_SIZE, &ansi(&value));
                let y = top + step * r as i32 * h / 1000;
                draw_line(c, label, value, (label_x, value_x, y));
            }
            ret_cdecl(c, c.r[EAX]);
        }
        Some(page) if switch_at(page, e).is_some() => {
            // The game's own drawing of a non-slider entry: the highlight when selected, the
            // selection by the mouse.
            let from = c.mem().ld32(PRIM_NEXT);
            call_original(c, OPTIONS_ENTRY);
            if page == Page::Dev {
                widen_highlight(c.mem(), from);
            }
            let i = switch_at(page, e).expect("a switch");
            checkbox(c, &switches(page)[i], e, i);
        }
        None if extra_at(e).is_some() => {
            call_original(c, OPTIONS_ENTRY);
            let (i, sw) = extra_at(e).expect("an extra entry");
            checkbox(c, sw, e, SWITCHES_MAX + i);
        }
        _ => call_original(c, OPTIONS_ENTRY),
    }
}

/// Switch `sw` at options entry `k` (`i`: a page's switch `i`, or from `SWITCHES_MAX` on for the
/// options panel's extra entries): its value from the panel's left and right keys, Enter or Space while it is
/// selected, or a click on its line; the setting kept. Shown with the game's own words for on
/// and off (its font has no box or brackets).
fn checkbox(c: &mut Cpu, sw: &Switch, k: u32, i: usize) {
    use std::sync::atomic::{AtomicU8, Ordering};
    /// Per switch, the left button, Enter, Space and the gamepad's confirming button (cross,
    /// Xbox's A) as last seen (bits 0 to 3), to act on presses only.
    static HELD: [AtomicU8; SWITCHES_MAX + 2] = [const { AtomicU8::new(0) }; SWITCHES_MAX + 2];
    const DIK_RETURN: u8 = 0x1c;
    const DIK_SPACE: u8 = 0x39;
    let m = c.mem();
    let place = entry_place(m, k);
    let h = m.ld32(SCREEN_H) as i32;
    // The mouse position as the platform has it (the game's own follows a frame later).
    let (mx, my) = rc_hle::user32::cursor();
    let on_line = my >= place.2 && my < place.2 + 40 * h / 1000 && mx < place.1 + 60;
    let now = u8::from(rc_hle::dinput::mouse_button_down(0))
        | u8::from(rc_hle::dinput::key_down(DIK_RETURN)) << 1
        | u8::from(rc_hle::dinput::key_down(DIK_SPACE)) << 2
        | u8::from(rc_hle::dinput::pad_buttons() & rc_platform::pad::CROSS != 0) << 3;
    let pressed = now & !HELD[i].swap(now, Ordering::Relaxed);
    let selected = m.ld32(OPTIONS_SELECTED) == k;
    // One turn per press (the keys' state can flicker within one), and none from the press
    // that opened the page.
    let frame = rc_platform::frame_number();
    if ((pressed & 1 != 0 && on_line) || (pressed & 0xe != 0 && selected))
        && frame >= CHECKBOX_QUIET.load(Ordering::Relaxed)
    {
        CHECKBOX_QUIET.store(frame + 8, Ordering::Relaxed);
        if let Some(act) = sw.act {
            let v = (m.ld16(k + 0x10) as u8).min(sw.levels() - 1);
            act(c, v);
        } else {
            let next = (m.ld16(k + 0x10) + 1) % u16::from(sw.levels());
            m.st16(k + 0x10, next);
        }
    }
    let value = (m.ld16(k + 0x10) as u8).min(sw.levels() - 1);
    if value != (sw.get)() {
        (sw.set)(value);
        match sw.changed {
            Some(f) => f(c, value),
            None => save_settings(),
        }
    }
    let b = blocks(m);
    let label = our_text(m, sw.key.as_bytes()).unwrap_or(0);
    let key = put_str(
        m,
        b.strings + STR_VALUES + STR_VALUE_SIZE * (ROWS_MAX - 1),
        STR_VALUE_SIZE,
        match (sw.values.get(usize::from(value)), value) {
            (Some(k), _) => k.as_bytes(),
            (None, 0) => b"OPT_OFF".as_slice(),
            (None, 1) => b"OPT_ON",
            (None, _) => KEY_EXTENDED.as_bytes(),
        },
    );
    let value = match sw.text {
        Some(t) => t(m, value),
        None => call_guest(c, TEXT, &[key]),
    };
    draw_line(c, label, value, place);
}

// --- Smooth fonts -----------------------------------------------------------------------------------

/// The outline fonts the game's are redrawn with (DejaVu, Bitstream Vera's license: see
/// `assets/fonts/LICENSE`), cut to Windows-1252: the dialogue font is a Verdana-like sans, the
/// status font its bold.
const FACE: &[u8] = include_bytes!("../../../assets/fonts/DejaVuSans.ttf");
const FACE_BOLD: &[u8] = include_bytes!("../../../assets/fonts/DejaVuSans-Bold.ttf");

/// Text drawn: with smooth fonts its font's glyphs told to the renderer (`rc_hle::glyphs`) first.
fn draw_text(c: &mut Cpu) {
    if rc_platform::render::smooth_fonts() {
        register_font(c.mem(), arg(c, 0));
    }
    crate::saves::colour_row(c.mem(), c.r[ESP] + 4);
    call_original(c, DRAW_TEXT);
}

/// The fonts told to the renderer so far, by address, with what was read of them; none after a
/// change of language, whose pictures bring other fonts to the same places.
static FONTS_TOLD: Mutex<Option<std::collections::HashMap<u32, u32>>> = Mutex::new(None);

/// A font as the game keeps it: its name (16 bytes), at 0x13 its line height, at 0x14 its
/// glyph count, then pointers to its table from character to glyph (256 bytes) and to the
/// glyphs' x, y, width and height on the texture page (a byte each per glyph).
fn register_font(m: Mem, font: u32) {
    if font == 0 {
        return;
    }
    let count = m.ld32(font + 0x14);
    let tables = [0x18, 0x1c, 0x20, 0x24, 0x28].map(|o| m.ld32(font + o));
    if count == 0 || count > 256 || tables.contains(&0) {
        return;
    }
    // What identifies it as read: its count and tables (a font loaded anew elsewhere differs).
    let stamp = tables
        .iter()
        .fold(count, |a, &t| a.wrapping_mul(31).wrapping_add(t));
    let mut told = FONTS_TOLD.lock().expect("fonts");
    let told = told.get_or_insert_with(Default::default);
    if told.get(&font) == Some(&stamp) {
        return;
    }
    told.insert(font, stamp);
    let [map, xs, ys, ws, hs] = tables;
    // The first character of each glyph (a glyph without one, or the space's, is left).
    let mut chars = vec![None; count as usize];
    for b in (0x21..=0xffu32).rev() {
        let g = m.ld8(map + b) as usize;
        if g < chars.len() && b != 0x20 && g != usize::from(m.ld8(map + 0x20)) {
            let ch = char::from_u32(u32::from(rc_hle::codepage::to_unicode(b as u8)));
            chars[g] = ch.or(chars[g]);
        }
    }
    let cells = chars
        .iter()
        .enumerate()
        .filter_map(|(g, ch)| {
            let g = g as u32;
            Some(rc_hle::glyphs::Cell {
                rect: [xs, ys, ws, hs].map(|t| u16::from(m.ld8(t + g))),
                ch: (*ch)?,
            })
        })
        .collect();
    let name = m.cstr(font, 16);
    use rc_hle::glyphs::Style;
    let (face, style) = match name.as_slice() {
        b"STATUS" => (FACE_BOLD, Style::Light),
        // The load and save menu's, and the quest log's on its paper.
        b"LSM" => (FACE_BOLD, Style::Outlined),
        b"QUESTLOG" => (FACE, Style::Dark),
        _ => (FACE, Style::Light),
    };
    rc_hle::glyphs::register(font, rc_hle::glyphs::GlyphSet { cells, face, style });
}

// --- Settings ------------------------------------------------------------------------------------

/// The project's settings, in the user directory beside the game's own `TechnoMage.ini`.
pub(crate) const SETTINGS: &str = "TechnoMageRecomp.cfg";

/// The settings' line for the window's graphics: `auto` (the system's primary ones: Vulkan,
/// Direct3D 12, Metal; the default) or `opengl`. Only in the file (the window opens with it, before
/// the game runs: `crate::window_settings`).
pub(crate) const RENDERER: &str = "renderer";

/// The settings' line for the window as it was left (`rc_platform::window::Kept`): read before
/// the window opens (`crate::window_settings`), written when the player changes it.
pub(crate) const WINDOW: &str = "window";

fn settings_path() -> Option<std::path::PathBuf> {
    rc_runtime::vfs::get().user_dir.map(|d| d.join(SETTINGS))
}

/// Whether the settings have been read: before, what is kept of the window waits (written, the
/// rest would be lost).
static SETTINGS_READ: Mutex<bool> = Mutex::new(false);

/// The window was changed (on the window's thread).
fn window_changed() {
    if *SETTINGS_READ.lock().expect("settings") {
        save_settings();
    }
}

fn load_settings() {
    let opened = rc_platform::window::kept();
    rc_platform::window::on_change(window_changed);
    read_settings();
    *SETTINGS_READ.lock().expect("settings") = true;
    if rc_platform::window::kept() != opened {
        save_settings();
    }
}

fn read_settings() {
    read_package_languages();
    let text = settings_path().and_then(|p| rc_runtime::host::read_to_string(&p));
    for line in text.unwrap_or_default().lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == LANGUAGE_SETTING {
                if choose_language(v.trim()) {
                    LANGUAGE_KEPT.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            } else if let Some(sw) = all_switches().find(|sw| sw.name == k.trim()) {
                let v = v.trim().parse::<u8>().unwrap_or(0);
                (sw.set)(v.min(sw.levels() - 1));
            } else if k.trim() == crate::controls::SETTING {
                crate::controls::set_setting(v.trim());
            } else if k.trim() == crate::controls::TOUCH_SETTING {
                crate::controls::set_touch_setting(v.trim());
            } else if k.trim() == RENDERER {
                rc_platform::render::set_opengl(v.trim() == "opengl");
            }
        }
    }
}

pub(crate) fn save_settings() {
    // The game's thread and the window's write it.
    static WRITING: Mutex<()> = Mutex::new(());
    let _one = WRITING.lock().expect("settings");
    let Some(p) = settings_path() else {
        return;
    };
    if let Some(dir) = p.parent() {
        rc_runtime::host::create_dir_all(dir);
    }
    let mut text: String = all_switches()
        .map(|sw| format!("{}={}\n", sw.name, (sw.get)()))
        .collect();
    text += &format!(
        "{}={}\n",
        crate::controls::SETTING,
        crate::controls::setting()
    );
    text += &format!(
        "{}={}\n",
        crate::controls::TOUCH_SETTING,
        crate::controls::touch_setting()
    );
    if multilingual() && LANGUAGE_KEPT.load(std::sync::atomic::Ordering::Relaxed) {
        let l = CHOSEN_LANGUAGE.load(std::sync::atomic::Ordering::Relaxed);
        text += &format!("{LANGUAGE_SETTING}={}\n", LANGUAGE_CODES[usize::from(l)]);
    }
    text += &format!(
        "{RENDERER}={}\n",
        if rc_platform::render::opengl() {
            "opengl"
        } else {
            "auto"
        }
    );
    if let Some(w) = rc_platform::window::kept() {
        text += &format!("{WINDOW}={w}\n");
    }
    let how = rc_runtime::host::Open {
        write: true,
        create: true,
        truncate: true,
        ..Default::default()
    };
    if let Err(e) =
        rc_runtime::host::File::open(&p, how).and_then(|mut f| f.write_all(text.as_bytes()))
    {
        rc_runtime::log!("technomage: {}: {e}", p.display());
    }
}

// --- Every language in one package ------------------------------------------------------------

/// The languages by the game's index (`LANGUAGE`) as a package of every language names them
/// (Dutch, `NL`, from the PlayStation disc). Czech, the last, is ours: the game knows no such
/// language ([`program_language`]).
const LANGUAGE_CODES: [&str; 7] = ["de", "en", "fr", "it", "es", "nl", "cs"];

/// Czech's place among the languages.
const CZECH: u8 = 6;

/// The game's index for a language of ours: Czech's texts take the place of the English ones
/// (`TXT\ENG`), and with them its speech and pictures are the English release's.
fn program_language(l: u8) -> u8 {
    if l == CZECH {
        1
    } else {
        l
    }
}

/// The language the player reads: the one chosen in a package of several, else the game's.
pub(crate) fn language(m: Mem) -> usize {
    if multilingual() {
        usize::from(CHOSEN_LANGUAGE.load(std::sync::atomic::Ordering::Relaxed))
    } else {
        m.ld32(LANGUAGE) as usize
    }
}

/// The settings' line for the language chosen in a package of every language.
const LANGUAGE_SETTING: &str = "language";

/// Whether the player chose the language (it is kept in the settings then); until they do, the
/// system's is taken at each start.
static LANGUAGE_KEPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// In a package of every language: the language chosen (the game's index); `u8::MAX` in a
/// package of one.
static CHOSEN_LANGUAGE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(u8::MAX);

/// Whether this is a package of every language (`recomp-languages.txt` in the game's folder).
fn multilingual() -> bool {
    CHOSEN_LANGUAGE.load(std::sync::atomic::Ordering::Relaxed) != u8::MAX
}

/// A package of every language names them in `recomp-languages.txt`, the one to start in without
/// the system's first (English): the system's language is chosen if the package has it, else
/// that one, until the settings name another.
fn read_package_languages() {
    let vfs = rc_runtime::vfs::get();
    let Some(text) = rc_runtime::host::read_to_string(&vfs.game_dir.join("recomp-languages.txt"))
    else {
        return;
    };
    let codes: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let mut have: Vec<u8> = codes
        .iter()
        .filter_map(|c| LANGUAGE_CODES.iter().position(|l| l == c).map(|i| i as u8))
        .collect();
    have.sort_unstable();
    have.dedup();
    *PACKAGE_LANGUAGES.lock().expect("languages") = have;
    let system = system_language();
    if !system.as_deref().is_some_and(choose_language) {
        if let Some(first) = codes.first() {
            choose_language(first);
        }
    }
}

/// The system's language as the game's code (`de`): the setting `RC_SYSTEM_LANGUAGE` (a
/// browser's player sets it from the browser's), else the system's (`de-AT` is `de`).
fn system_language() -> Option<String> {
    let tag = rc_runtime::host::env("RC_SYSTEM_LANGUAGE").or_else(rc_platform::system_language)?;
    let code = tag
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect::<String>()
        .to_ascii_lowercase();
    rc_runtime::log!("technomage: the system's language: {tag}");
    Some(code)
}

/// The package's languages (the game's indices, in its order); empty in a package of one.
static PACKAGE_LANGUAGES: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn package_languages() -> Vec<u8> {
    PACKAGE_LANGUAGES.lock().expect("languages").clone()
}

/// Choose the language with the code `code` (`de`): the game's index, and its files read
/// first; whether it was. Nothing in a package of one language, or for a code the package does
/// not have.
fn choose_language(code: &str) -> bool {
    let have = package_languages();
    let Some(i) = LANGUAGE_CODES
        .iter()
        .position(|c| *c == code)
        .filter(|&i| have.contains(&(i as u8)))
    else {
        return false;
    };
    CHOSEN_LANGUAGE.store(i as u8, std::sync::atomic::Ordering::Relaxed);
    rc_runtime::vfs::set_language(Some(code));
    rc_runtime::vfs::set_filter((i as u8 == CZECH).then_some(crate::czech::mend_file));
    true
}

/// The game's start loads its language's texts and pictures: in the language chosen.
fn load_language(c: &mut Cpu) {
    if multilingual() {
        let l = CHOSEN_LANGUAGE.load(std::sync::atomic::Ordering::Relaxed);
        c.mem().st32(LANGUAGE, u32::from(program_language(l)));
    }
    call_original(c, LOAD_LANGUAGE);
}

/// The texts' tables (the world's, then the global ones, as the lookup takes them): each key's
/// text by its address.
const GLOBAL_TEXT_KEYS: u32 = 0x0059_c628;
/// The global texts' memory, of the game's pool.
const GLOBAL_TEXTS: u32 = 0x0059_c62c;
const GLOBAL_TEXT_COUNT: u32 = 0x0059_c630;
const WORLD_TEXT_KEYS: u32 = 0x0059_c61c;

/// Makes the textures of all loaded pictures' pages anew, as a level does once it has loaded them.
const UPLOAD_PAGES: u32 = 0x0040_19dd;

/// Gives memory of the game's pool back (`free(block, name)`, cdecl). The pool has a megabyte for
/// the levels and the texts of the world and the game.
const POOL_FREE: u32 = 0x0053_c320;
/// Gives the world's texts back (if its argument is not 0), as the game does when a world ends.
const FREE_WORLD_TEXTS: u32 = 0x0040_1d61;

/// Where the game keeps pointers to texts: its variables before the pool and after the buffers of
/// its pictures, whose pixels can look like one.
const TEXT_POINTERS: [std::ops::Range<u32>; 2] =
    [0x0055_6000..0x0098_4360, 0x014d_0000..0x014f_a780];

/// The loaded texts: each key and the address of its text (the key's string, its NUL, the
/// text); the world's first, then the global ones (a key in both is the world's).
fn text_addresses(m: Mem) -> Vec<(Vec<u8>, u32)> {
    let mut texts = Vec::new();
    for (keys, count) in [
        (WORLD_TEXT_KEYS, WORLD_TEXT_COUNT),
        (GLOBAL_TEXT_KEYS, GLOBAL_TEXT_COUNT),
    ] {
        let (at, n) = (m.ld32(keys), m.ld32(count));
        if at == 0 {
            continue;
        }
        for i in 0..n.min(0x10000) {
            let k = m.ld32(at + 4 * i);
            let key = m.cstr(k, 64);
            let text = k + key.len() as u32 + 1;
            texts.push((key, text));
        }
    }
    texts
}

/// After the texts were loaded again: the pointers the game keeps to texts it looked up once
/// (the items' names in the quick slots, the input page's and the options panel's labels, the
/// character values' names, the map's legend, the quest log's title, the dialogue's speaker,
/// the pause menu's lines) point to the same key's text in the new tables, or to none if the
/// new language lacks the key, as when the game looks it up. The old tables are gone, and the new
/// ones may lie in their place. Only the executable's variables hold such pointers
/// (`TEXT_POINTERS`; a scan of all memory found no others), and only aligned dwords equal to a
/// text's start are taken. A dialogue points into its text, but no menu opens over one.
fn repoint_texts(m: Mem, old: &[(Vec<u8>, u32)]) {
    use std::collections::HashMap;
    let mut new: HashMap<&[u8], u32> = HashMap::new();
    let now = text_addresses(m);
    for (key, at) in &now {
        new.entry(key.as_slice()).or_insert(*at);
    }
    let mut moved: HashMap<u32, u32> = HashMap::new();
    for (key, at) in old {
        moved
            .entry(*at)
            .or_insert(new.get(key.as_slice()).copied().unwrap_or(0));
    }
    let (lo, hi) = (
        moved.keys().copied().min().unwrap_or(0),
        moved.keys().copied().max().unwrap_or(0),
    );
    let mut n = 0;
    for a in TEXT_POINTERS.into_iter().flat_map(|r| r.step_by(4)) {
        let v = m.ld32(a);
        if (lo..=hi).contains(&v) {
            if let Some(&to) = moved.get(&v) {
                m.st32(a, to);
                n += 1;
            }
        }
    }
    if rc_runtime::host::env("RC_TRACE").is_some_and(|t| t.contains("files")) {
        rc_runtime::log!("technomage: {n} pointers to texts moved to the new language");
    }
}

/// The language switch turned to `v`: the language's files read first, and what the game holds
/// in memory in its language loaded again with the game's own functions. The global texts, the
/// key caps and the load and save menu's and quest log's pictures as at the start, the world's
/// texts as the world loads them (texts are looked up by key wherever they are shown, so the
/// menus change at once). The old texts are given back first: kept, they filled the game's pool
/// after a few changes, and then nothing found room there: no texts (the pointers stayed in
/// the language before) and no next level (Dreamertown without its ground and houses). The speech follows with its next line (the world's speech directory
/// is read again); the level's pictures and the videos with the next world.
fn change_language(c: &mut Cpu, v: u8) {
    let Some(code) = LANGUAGE_CODES.get(usize::from(v)) else {
        return;
    };
    choose_language(code);
    LANGUAGE_KEPT.store(true, std::sync::atomic::Ordering::Relaxed);
    save_settings();
    let m = c.mem();
    let old = text_addresses(m);
    let program = program_language(v);
    m.st32(LANGUAGE, u32::from(program));
    let world_texts = m.ld32(WORLD_TEXT_COUNT) != 0;
    call_guest(c, FREE_WORLD_TEXTS, &[1]);
    if m.ld32(GLOBAL_TEXTS) != 0 {
        let name = put_str(m, blocks(m).strings + STR_PATH, STR_PATH_SIZE, b"texts");
        call_guest(c, POOL_FREE, &[m.ld32(GLOBAL_TEXTS), name]);
        m.st32(GLOBAL_TEXTS, 0);
        m.st32(GLOBAL_TEXT_COUNT, 0);
    }
    call_guest(c, LOAD_LANGUAGE, &[]);
    // The pictures read again, not only where their sprites and letters are in them: those of
    // one language in the other's picture were missing, or a piece of something else.
    call_guest(c, UPLOAD_PAGES, &[]);
    *FONTS_TOLD.lock().expect("fonts") = None;
    if world_texts {
        let dir = m.cstr(m.ld32(LANGUAGE_DIRS + 4 * u32::from(program)), 8);
        let world = m.cstr(m.ld32(WORLD_NAME), 16);
        let mut path = b"TXT\\".to_vec();
        path.extend_from_slice(&dir);
        path.push(b'\\');
        path.extend_from_slice(&world);
        path.extend_from_slice(b".DLG");
        let at = put_str(m, blocks(m).strings + STR_PATH, STR_PATH_SIZE, &path);
        let f = call_guest(c, FOPEN, &[at, 0]);
        if f != 0 {
            call_guest(c, LOAD_WORLD_TEXTS, &[f]);
            call_guest(c, FCLOSE, &[f]);
        }
    }
    m.st8(SPEECH_WORLD, 0);
    repoint_texts(m, &old);
    if let Some(page) = showing() {
        set_page_title(c, page);
    }
    OPTIONS_STALE.store(true, std::sync::atomic::Ordering::Relaxed);
}

// --- Force feedback ------------------------------------------------------------------------------

/// The game's forces for a force-feedback joystick (definitions named at `0x580440`: JUMP,
/// LAND, QUAKE, THUNDER), each with a curve of x and y forces (signed bytes). A jump pushes the
/// stick up once (`0x5803a0`, its curve `0x580380`), a landing down once (`0x5803c0`,
/// `0x580384`); an earthquake and thunder shake it (their curve `0x580388`). The HLE hands the
/// force's strength to the gamepads as vibration, which a push is not: the jump and the landing
/// get a curve of no force, so only shaking forces vibrate.
const PUSH_FORCES: [u32; 2] = [0x0058_03a0, 0x0058_03c0];

fn quiet_pushes(m: Mem) {
    static NONE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let none = match NONE.load(std::sync::atomic::Ordering::Relaxed) {
        0 => {
            let at = rc_runtime::vm::heap_alloc(m, 16, true);
            NONE.store(at, std::sync::atomic::Ordering::Relaxed);
            at
        }
        at => at,
    };
    for def in PUSH_FORCES {
        m.st32(def, none);
    }
}

/// The hero's character, live (the saved game's at `0x738c` is packed from it before saving):
/// its hit points (`i16` at +0xe), maximum (+0x10), poison still to drain (+0x12).
const CHARACTER: u32 = 0x0059_8814;
/// The input page's "Force Feedback" switch (non-zero: on).
const FORCE_FEEDBACK: u32 = 0x0055_b828;

/// A hit the hero takes vibrates (the game has no force for it): once a frame, when the hit
/// points fall by more than the poison drains, a pulse as strong as the blow is against the
/// maximum (from 0.4 to 1, 200 ms). Not when the maximum changes (a level up, a saved game
/// loaded) or with the game's force feedback switched off.
fn hits(m: Mem) {
    static LAST: Mutex<Option<(i16, i16, i16)>> = Mutex::new(None);
    let now = (
        m.ld16(CHARACTER + 0xe) as i16,
        m.ld16(CHARACTER + 0x10) as i16,
        m.ld16(CHARACTER + 0x12) as i16,
    );
    let mut last = LAST.lock().expect("hit points");
    if let Some((hp, max, poison)) = *last {
        let lost = i32::from(hp) - i32::from(now.0);
        let drained = (i32::from(poison) - i32::from(now.2)).max(0);
        if now.1 == max && max > 0 && lost > drained && m.ld32(FORCE_FEEDBACK) != 0 {
            let blow = (lost - drained) as f32 / f32::from(max);
            rc_platform::rumble::pulse(0.4 + 0.6 * blow.min(1.0), 200);
            if rc_runtime::host::env("RC_TRACE").is_some_and(|t| t.contains("rumble")) {
                rc_runtime::log!("[rumble] hit: {} of {max} hit points", lost - drained);
            }
        }
    }
    *last = Some(now);
}

// --- The mouse pointer as a hardware cursor --------------------------------------------------------

/// The part of the screen around the mouse position the pointer is looked for in (it is about
/// 30 pixels long, its glow about 50 wide).
const POINTER_BOX: i32 = 128;

/// Guest buffers the pointer is rendered into: colour and depth (32-bit each, the depth with 24
/// bits as the game's: the glow lies just behind the stone), screen-sized.
static POINTER_BUFFERS: Mutex<Option<(u32, u32, [u32; 4])>> = Mutex::new(None);

/// The pointer's primitives of this frame, taken out of the ordering table, and the mouse
/// position; drawn on their own after the frame's table (see `draw_ot`).
static POINTER: Mutex<Option<(Vec<u32>, i32, i32)>> = Mutex::new(None);
/// The primitives the pointer the game draws itself was made of this frame (no system cursor).
static POINTER_SPAN: Mutex<Option<(u32, u32)>> = Mutex::new(None);
/// Set while `draw_ot` draws the pointer's primitives through the game's own table drawing.
static DRAWING_POINTER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn draw_object(c: &mut Cpu) {
    let m = c.mem();
    if m.ld32(c.r[ESP]) != POINTER_RETURN {
        call_original(c, DRAW_OBJECT);
        return;
    }
    if !rc_platform::cursor::enabled() {
        // Drawn in the frame (in the interface's buckets, 4 to 6), at the point of the wider
        // screen it was pointed at; `draw_split` leaves its primitives where they are.
        let at = c.r[ESP] + 4 + 4 * 2;
        let x = m.ld32(at) as i32;
        m.st32(at, pointer_screen_x(x) as u32);
        // It turns from the hero's place on the screen: drawn from the input (`read_input`),
        // which has the hero in the game's pixels, while the pointer is given in the screen's;
        // the hero as the screen has it meanwhile, or it turned about a point a margin left of
        // the hero.
        let hero = m.ld32(HERO);
        let ox = wide_margin() as i16;
        let hx = (hero != 0).then(|| m.ld16(hero + 0x38));
        if let Some(hx) = hx {
            m.st16(hero + 0x38, (hx as i16).wrapping_add(ox) as u16);
        }
        let from = m.ld32(PRIM_NEXT);
        wide_screen(c, |c| call_original(c, DRAW_OBJECT));
        if let Some(hx) = hx {
            m.st16(hero + 0x38, hx);
        }
        *POINTER_SPAN.lock().expect("pointer span") = Some((from, m.ld32(PRIM_NEXT)));
        return;
    }
    let (x, y) = (arg(c, 2) as i32, arg(c, 3) as i32);
    let from = m.ld32(PRIM_NEXT);
    call_original(c, DRAW_OBJECT);
    let to = m.ld32(PRIM_NEXT);
    // Unchain the primitives just made, keeping their order.
    let mut taken = Vec::new();
    let mut node = OT_LAST + (m.ld32(OT_BUFFER) << 14);
    let mut guard = 0;
    while node != 0 && guard < 1 << 20 {
        let next = m.ld32(node);
        if (from..to).contains(&next) {
            taken.push(next);
            m.st32(node, m.ld32(next));
        } else {
            node = next;
        }
        guard += 1;
    }
    *POINTER.lock().expect("pointer") = Some((taken, x, y));
}

/// The frame's table drawn; then the pointer's primitives on their own, taken aside as a cursor.
fn draw_ot(c: &mut Cpu) {
    use std::sync::atomic::Ordering;
    if DRAWING_POINTER.load(Ordering::Relaxed) {
        call_original(c, DRAW_OT);
        return;
    }
    quiet_pushes(c.mem());
    hits(c.mem());
    let open = character_menu(c.mem().ld32(PAUSE_STATE));
    SPLIT.store(open, Ordering::Relaxed);
    TRADE.store(trade_screen(c.mem().ld32(PAUSE_STATE)), Ordering::Relaxed);
    let since = if open {
        0
    } else {
        MENU_SINCE.load(Ordering::Relaxed).saturating_add(1)
    };
    MENU_SINCE.store(since, Ordering::Relaxed);
    crate::controls::touch_bar(c);
    // Playing with the mouse, its pointer stays while the keyboard walks the hero (the game
    // hides its own then); with the touch screen's pad it goes.
    let playing = c.mem().ld32(PAUSE_STATE) == 0x800;
    rc_platform::cursor::set_hold(playing && !rc_platform::touch::in_use());
    let m = c.mem();
    crate::controls::note_key_pictures(m, arg(c, 0), rc_hle::ddraw::margin() as i32);
    let last = arg(c, 0);
    crate::steady::tell_scene(m);
    crate::steady::draw(m, |spans| corners_in(m, last, spans), || draw_split(c));
    let Some((prims, x, y)) = POINTER.lock().expect("pointer").take() else {
        return;
    };
    if prims.is_empty() {
        return;
    }
    // In the table's order, in chains of their own (an empty node, them, an empty node): drawn
    // all together, the game's renderer would group them by kind and put the glow over the
    // stone, which the frame's other primitives keep it from. A run of primitives of one kind
    // (the same command byte) it does not regroup, and draws a chain from its far end, so a run
    // is chained backwards: the pointer, some 600 primitives in a few such runs, takes one call
    // a run, not one a primitive (that took 15 to 25 ms a frame), and looks the same.
    let m = c.mem();
    // Drawn in the middle of the screen, the cursor's picture whole: the game keeps its pointer
    // within its 640 pixels, at the edge while the mouse is in a widescreen margin, and there the
    // box around it (`render_pointer`) was cut at the screen's edge (its shape, turned from the
    // hero, is made already).
    let (dx, dy) = (GAME_W / 2 - x, GAME_H / 2 - y);
    let shift = |by: i32| {
        for &p in &prims {
            for o in vertex_offsets(m.ld8(p + 0xf)) {
                for (at, d) in [(p + o, dx), (p + o + 2, dy)] {
                    m.st16(at, (i32::from(m.ld16(at) as i16) + by * d) as u16);
                }
            }
        }
    };
    shift(1);
    let ends = pointer_chain(m);
    let (head, tail) = (ends, ends + 16);
    DRAWING_POINTER.store(true, Ordering::Relaxed);
    let draws = rc_hle::d3d::capture(|| {
        for run in prims.chunk_by(|&a, &b| m.ld8(a + 0xf) == m.ld8(b + 0xf)) {
            m.write(head, &[0u8; 32]);
            m.st32(head, run[run.len() - 1]);
            for pair in run.windows(2) {
                m.st32(pair[1], pair[0]);
            }
            m.st32(run[0], tail);
            call_guest(c, DRAW_OT, &[head]);
        }
    });
    DRAWING_POINTER.store(false, Ordering::Relaxed);
    shift(-1);
    // The same draws as the frame before (the pointer not moved or turned): the same picture,
    // not made again (it took a millisecond or more of the game's frame). Smoothed by the
    // backend when it takes it (`cursor::set_finish`).
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let look = pointer_look(&draws);
    if LAST.swap(look, Ordering::Relaxed) == look {
        rc_platform::cursor::still();
    } else if let Some(image) = render_pointer(m, &draws, GAME_W / 2, GAME_H / 2) {
        rc_platform::cursor::show(image);
    }
}

// --- Widescreen ------------------------------------------------------------------------------------

/// Widescreen (`rc_platform::render::widescreen`): the HLE makes the screen wider than the
/// game's 640 × 480 by a margin on each side and moves what the game draws into the middle
/// (`rc_hle::ddraw::margin`), so menus, panels, maps and videos stay as they are, in the middle.
/// The world is drawn over the whole width: the camera and the functions that put the world's
/// primitives into the ordering table see the wider screen (its size, the projection's centre
/// moved by the margin, the clip rectangle's width), so they cull to it and place the world on its pixels; the ordering
/// table's world buckets are then drawn on the whole width, the rest moved into the middle.
/// The tile radius, larger by the wider screen's share (at the level's start: a window
/// resized later keeps it until the next level).
fn set_tile_radius(c: &mut Cpu) {
    let r = arg(c, 0);
    let ox = wide_margin();
    if ox > 0 && (1..=24).contains(&r) {
        let wide = (r * (640 + 2 * ox))
            .div_ceil(640)
            .min(r + TILE_RADIUS_WIDER);
        c.mem().st32(c.r[ESP] + 4, wide);
    }
    call_original(c, SET_TILE_RADIUS);
}

/// Whether a world function ran since the last ordering table was drawn, and whether one did
/// for the table being drawn.
static WORLD_DRAWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WORLD_SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// `SCREEN_W` as the game set it while a world function sees the wider screen (0: none does).
static NARROW_W: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A function of `ASKS_640` with the game's own `SCREEN_W`.
fn narrow(c: &mut Cpu, f: u32) {
    let w = NARROW_W.load(std::sync::atomic::Ordering::Relaxed);
    if w == 0 {
        return call_original(c, f);
    }
    let m = c.mem();
    let wide = m.ld32(SCREEN_W);
    m.st32(SCREEN_W, w);
    call_original(c, f);
    m.st32(SCREEN_W, wide);
}

fn asks_640_0(c: &mut Cpu) {
    narrow(c, ASKS_640[0]);
}

fn asks_640_1(c: &mut Cpu) {
    narrow(c, ASKS_640[1]);
}

/// A character's sprite (`ASKS_640[2]`), also far out on a wider screen.
fn asks_640_2(c: &mut Cpu) {
    let m = c.mem();
    let hero = arg(c, 0) == m.ld32(HERO);
    flat(c, With::Own { hero }, |c| {
        crate::walls::shown(c, |c| far_out(c, |c| narrow(c, ASKS_640[2])))
    });
}

/// `f`, which draws a character's flat picture or what goes with it (`steady::character`).
fn flat(c: &mut Cpu, with: With, f: impl FnOnce(&mut Cpu)) {
    let m = c.mem();
    let from = m.ld32(PRIM_NEXT);
    crate::steady::character(with, || {
        f(c);
        (from, m.ld32(PRIM_NEXT))
    });
}

/// The corners of the primitives in the ordering table (from its last node, `last`) that lie in
/// one of `spans` of the arena (in their order there), each with the span's number.
fn corners_in(m: Mem, last: u32, spans: &[(u32, u32)]) -> Vec<(usize, [i16; 2])> {
    let mut corners = Vec::new();
    let mut node = m.ld32(last);
    let mut guard = 0;
    while !spans.is_empty() && node != 0 && guard < 1 << 20 {
        let i = spans.partition_point(|s| s.1 <= node);
        if spans.get(i).is_some_and(|s| s.0 <= node) {
            for o in vertex_offsets(m.ld8(node + 0xf)) {
                let at = [0, 2].map(|k| m.ld16(node + o + k) as i16);
                corners.push((i, at));
            }
        }
        node = m.ld32(node);
        guard += 1;
    }
    corners
}

/// The round shadow under a character.
const SHADOW: u32 = 0x0040_24c8;

fn shadow(c: &mut Cpu) {
    flat(c, With::Last, |c| {
        crate::walls::shown(c, |c| far_out(c, |c| call_original(c, SHADOW)))
    });
}

/// `f`, which draws the character that is its argument, with the camera moved towards one far
/// out (`camera_shift`) and the projection's translation making up for it.
fn far_out(c: &mut Cpu, f: impl FnOnce(&mut Cpu)) {
    let m = c.mem();
    let who = arg(c, 0);
    let from = |axis: u32| {
        m.ld32(who + OBJECT_X + axis)
            .wrapping_sub(m.ld32(CAMERA_X + axis)) as i32
    };
    let (sx, sz) = (camera_shift(from(0)), camera_shift(from(8)));
    if wide_margin() == 0 || (sx, sz) == (0, 0) {
        return f(c);
    }
    let camera = [0, 8].map(|axis| m.ld32(CAMERA_X + axis));
    let translation = TRANSLATION.map(|t| m.ld32(t));
    m.st32(CAMERA_X, camera[0].wrapping_add(sx as u32));
    m.st32(CAMERA_X + 8, camera[1].wrapping_add(sz as u32));
    let matrix = m.ld32(MATRIX);
    for (row, (at, t)) in TRANSLATION.iter().zip(translation).enumerate() {
        let of = |column: u32| i32::from(m.ld16(matrix + 6 * row as u32 + 2 * column) as i16);
        let by = of(0) * (sx / FIXED_ONE) + of(2) * (sz / FIXED_ONE);
        m.st32(*at, t.wrapping_add(by as u32));
    }
    *CAMERA_MOVED.lock().expect("camera") = Some(camera);
    f(c);
    *CAMERA_MOVED.lock().expect("camera") = None;
    m.st32(CAMERA_X, camera[0]);
    m.st32(CAMERA_X + 8, camera[1]);
    for (at, t) in TRANSLATION.iter().zip(translation) {
        m.st32(*at, t);
    }
}

/// An object's place (x, y, z: 2048 to a tile) and the camera's.
const OBJECT_X: u32 = 0x20;
const CAMERA_X: u32 = 0x014f_6c80;
/// The projection: a pointer to its matrix (3 × 3 `i16`, 4096 is one) and its translation.
const MATRIX: u32 = 0x014f_c67c;
const TRANSLATION: [u32; 3] = [0x014f_c754, 0x014f_c758, 0x014f_c75c];
const FIXED_ONE: i32 = 4096;

/// How far the camera goes towards a character `from` it along an axis while its sprite is
/// drawn: the game finds the sprite's size from two points 9698 units to its left and right, as
/// `i16` from the camera, and from eleven tiles on one of them overflowed (the sprite stood on
/// its head and more than twice as large; on 4:3 nobody is seen that far out). Whole multiples
/// of the matrix's one, which the translation takes back exactly.
fn camera_shift(from: i32) -> i32 {
    const REACH: i32 = 9698 + 1;
    if from.abs() + REACH <= i32::from(i16::MAX) {
        0
    } else {
        from.signum() * 3 * FIXED_ONE
    }
}

/// The camera's own x and z while it is moved for a sprite.
static CAMERA_MOVED: Mutex<Option<[u32; 2]>> = Mutex::new(None);

/// How much a point fades into the distance, by how far it is from the camera: from where the
/// camera really is.
const FADE: u32 = 0x0040_15d2;

fn fade(c: &mut Cpu) {
    let own = *CAMERA_MOVED.lock().expect("camera");
    let Some(own) = own else {
        return call_original(c, FADE);
    };
    let m = c.mem();
    let moved = [0, 8].map(|axis| m.ld32(CAMERA_X + axis));
    m.st32(CAMERA_X, own[0]);
    m.st32(CAMERA_X + 8, own[1]);
    call_original(c, FADE);
    m.st32(CAMERA_X, moved[0]);
    m.st32(CAMERA_X + 8, moved[1]);
}

/// The characters (people, creatures): a list of pointers and its length; how far from the
/// camera each is at most to live and be drawn (0: anywhere).
const CHARACTERS: u32 = 0x0081_0c80;
const CHARACTER_COUNT: u32 = 0x0081_69c0;
const CHARACTER_RADIUS: u32 = 0xd8;
/// As far as the corners of the square of tiles the level is drawn for (15 tiles around).
const RADIUS_MOST: u32 = 21 * 2048 + 1024;

/// `f` with the characters' radius (13 tiles as most are made) larger by the wider screen's
/// share, as the level's (`set_tile_radius`): they came up in the middle of the picture's side.
/// Their own again afterwards (a saved game asks for it).
fn characters_wider(c: &mut Cpu, f: impl FnOnce(&mut Cpu)) {
    let ox = wide_margin();
    if ox == 0 {
        return f(c);
    }
    let m = c.mem();
    let list = m.ld32(CHARACTERS);
    let mut wider = Vec::new();
    for i in 0..m.ld32(CHARACTER_COUNT).min(4096) {
        let who = m.ld32(list + 4 * i);
        if who == 0 {
            continue;
        }
        let r = m.ld32(who + CHARACTER_RADIUS);
        let wide =
            (u64::from(r) * u64::from(640 + 2 * ox) / 640).min(u64::from(RADIUS_MOST)) as u32;
        if r > 0 && wide > r {
            m.st32(who + CHARACTER_RADIUS, wide);
            wider.push((who, r, wide));
        }
    }
    f(c);
    for (who, r, wide) in wider {
        // Not one the game changed meanwhile.
        if m.ld32(who + CHARACTER_RADIUS) == wide {
            m.st32(who + CHARACTER_RADIUS, r);
        }
    }
}

fn asks_640_3(c: &mut Cpu) {
    narrow(c, ASKS_640[3]);
}

/// A deviation from the original game: in the beetle race the camera's buttons steer as left and
/// right do (Lisa says so before it), but not while the pointer is shown, where the beetle follows
/// the mouse only: after the mouse had moved, a gamepad's L2 and R2 (and Z and X) did nothing
/// (issue #10). They put the pointer away now, as the directions always have.
fn race_camera(m: Mem) {
    if m.ld32(RACING) != 0 && m.ld32(PAD_BITS) & CAMERA_BITS != 0 {
        m.st32(MOUSE, m.ld32(MOUSE) & !POINTER_ON);
    }
}

/// The pointer is there, as after some movements of the mouse.
fn wake_pointer(m: Mem) {
    let mouse = m.ld32(MOUSE);
    if mouse & 1 != 0 {
        m.st32(MOUSE, mouse | POINTER_ON);
    }
}

/// A mouse button counts at once: the game ignored them all until the mouse had moved a few times,
/// and again after each step by the keyboard or the gamepad, so a button held in a dialogue did not
/// hurry its text.
fn window_proc(c: &mut Cpu) {
    use rc_hle::user32::{WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN};
    // A finger's tap too, which chooses in the menus; not while the hero is played with the touch
    // screen's pad and buttons: the pointer stood there after a tapped dialogue, and he walked to
    // it (a second finger is the right button).
    if !(rc_platform::touch::in_use() && crate::controls::touch_plays(c.mem()))
        && [WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN].contains(&c.arg(1))
    {
        wake_pointer(c.mem());
    }
    call_original(c, WINDOW_PROC);
}

fn read_input(c: &mut Cpu) {
    let m = c.mem();
    // A button held goes on counting while a key walks the hero, and its release is seen.
    let touch_plays = rc_platform::touch::in_use() && crate::controls::touch_plays(m);
    if touch_plays {
        no_finger_mouse(m);
    } else if m.ld16(MOUSE_HELD) | m.ld16(MOUSE_HELD_BEFORE) != 0 {
        wake_pointer(m);
    }
    race_camera(m);
    open_book(m);
    CHEAT.store(
        (m.ld32(CHEAT_MODE) as u8).min(2),
        std::sync::atomic::Ordering::Relaxed,
    );
    if blow_let_go(m) {
        call_guest(c, SHOW_CHARGE, &[0]);
    }
    read_input_wide(c);
    if touch_plays {
        no_finger_mouse(m);
    }
}

/// Played with the touch screen's pad and buttons no finger is the mouse, whatever one held or moved
/// in the dialogue before: no pointer, no button down.
fn no_finger_mouse(m: Mem) {
    m.st32(MOUSE, m.ld32(MOUSE) & !POINTER_ON);
    m.st16(MOUSE_HELD, 0);
    m.st16(MOUSE_HELD_BEFORE, 0);
    m.st32(MOUSE_BITS, 0);
}

/// The input read with the hero's place on the screen in the game's pixels, as the pointer is.
fn read_input_wide(c: &mut Cpu) {
    let m = c.mem();
    let ox = wide_margin() as i16;
    let hero = m.ld32(HERO);
    if ox == 0 || hero == 0 {
        return call_original(c, READ_INPUT);
    }
    let x = m.ld16(hero + 0x38);
    m.st16(hero + 0x38, (x as i16).wrapping_sub(ox) as u16);
    call_original(c, READ_INPUT);
    // Put back unless the function placed the hero anew.
    if m.ld16(hero + 0x38) == (x as i16).wrapping_sub(ox) as u16 {
        m.st16(hero + 0x38, x);
    }
}

/// The margin the game's world and interface are widened to (`ddraw::margin` with widescreen
/// on); 0 without widescreen, where a margin only puts the touch screen's buttons beside the 4:3
/// picture (`rc_platform::render::margin_for`) and the HLE draws the game in the middle.
fn wide_margin() -> u32 {
    if rc_platform::render::widescreen() {
        rc_hle::ddraw::margin()
    } else {
        0
    }
}

fn wide_screen<R>(c: &mut Cpu, f: impl FnOnce(&mut Cpu) -> R) -> R {
    let m = c.mem();
    let ox = wide_margin();
    if ox == 0 {
        return f(c);
    }
    let (w, cx, clip) = (m.ld32(SCREEN_W), m.ld32(CENTER_X), m.ld32(CLIP_W));
    m.st32(SCREEN_W, w + 2 * ox);
    m.st32(CENTER_X, cx.wrapping_add(ox));
    m.st32(CLIP_W, clip + 2 * ox);
    let outer = NARROW_W.swap(w, std::sync::atomic::Ordering::Relaxed);
    let r = f(c);
    NARROW_W.store(outer, std::sync::atomic::Ordering::Relaxed);
    m.st32(SCREEN_W, w);
    m.st32(CENTER_X, m.ld32(CENTER_X).wrapping_sub(ox));
    m.st32(CLIP_W, clip);
    r
}

static PLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a video plays (the touch screen's buttons go meanwhile).
pub(crate) fn video_playing() -> bool {
    PLAYING.load(std::sync::atomic::Ordering::Relaxed)
}

fn play_video(c: &mut Cpu) {
    use std::sync::atomic::Ordering;
    // "Skip intro videos": the logos and the intro not played (the game goes on as after them).
    if SKIP_INTRO.load(Ordering::Relaxed) {
        let m = c.mem();
        let path = m.cstr(arg(c, 0), 64).to_ascii_uppercase();
        let name = path
            .rsplit(|&b| b == b'\\' || b == b'/')
            .next()
            .unwrap_or(&[]);
        if INTRO_VIDEOS.contains(&name) {
            ret_cdecl(c, 0);
            return;
        }
    }
    VIDEO_CLICKS.store(rc_hle::dinput::clicks(), Ordering::Relaxed);
    PLAYING.store(true, Ordering::Relaxed);
    call_original(c, PLAY_VIDEO);
    PLAYING.store(false, Ordering::Relaxed);
}

/// The clicks there were when the video last asked.
static VIDEO_CLICKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A video ends with a click of the left button, however short: the game looks only once a
/// video's frame (there are fifteen a second) whether the button is down, and missed one that was
/// over by then. Escape comes through DirectInput's buffer and was never missed.
fn video_skip(c: &mut Cpu) {
    use std::sync::atomic::Ordering;
    call_original(c, VIDEO_SKIP);
    let clicks = rc_hle::dinput::clicks();
    if VIDEO_CLICKS.swap(clicks, Ordering::Relaxed) != clicks && c.r[EAX] & 0xffff == 0 {
        // As the action's button, which the left one is unless it was given another.
        c.r[EAX] = 0x80;
    }
}

/// Where the video playing is on the screen (the game centres it): widescreen shows only it,
/// enlarged. The videos are of two kinds (RESEARCH.md, the videos in "The pause menu, …"): the
/// intro, the outro and the cut scenes are 640 × 368, nearly 16:9, and letterboxed by the game
/// on its 640 × 480 screen, so they may lose a little of their picture to fill the window; the
/// logos and the visions are 640 × 480, full frame, and are shown whole.
fn video_picture(m: Mem) -> Option<rc_hle::ddraw::Picture> {
    if !PLAYING.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let h = m.ld32(VIDEO);
    if h == 0 {
        return None;
    }
    let (w, ht) = (m.ld32(h), m.ld32(h + 4));
    let (gw, gh, _) = rc_hle::ddraw::display_mode();
    (w <= gw && ht <= gh).then(|| rc_hle::ddraw::Picture {
        x: (gw - w) / 2,
        y: (gh - ht) / 2,
        w,
        h: ht,
        letterboxed: ht < gh,
    })
}

fn camera(c: &mut Cpu) {
    scripted_level(c);
    wide_screen(c, |c| call_original(c, CAMERA));
}

/// `change_level(world, stage, entry, variant)`, cdecl: what the game's doors call.
const CHANGE_LEVEL: u32 = 0x0040_257c;

/// `RC_LEVEL="1100:2,16,0 1500:2,8,3"` (scripted runs): at the given frames through a door into
/// world, stage and entry, as the game's own doors go.
fn scripted_level(c: &mut Cpu) {
    static DONE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let Some(script) = rc_runtime::host::env("RC_LEVEL") else {
        return;
    };
    let now = rc_platform::frame_number();
    for item in script.split_whitespace() {
        let Some((frame, to)) = item.split_once(':') else {
            continue;
        };
        let frame = frame.parse::<u64>().unwrap_or(u64::MAX);
        let to: Vec<u32> = to.split(',').filter_map(|v| v.parse().ok()).collect();
        let [world, stage, entry] = to[..] else {
            continue;
        };
        // The first frame of a level at or after the one given (a video may be playing then).
        if frame <= now && frame > DONE.load(std::sync::atomic::Ordering::Relaxed) {
            DONE.store(frame, std::sync::atomic::Ordering::Relaxed);
            rc_runtime::log!("[level] frame {now}: world {world} stage {stage} entry {entry}");
            rc_runtime::dispatch::call_guest(c, CHANGE_LEVEL, &[world, stage, entry, 0]);
            return;
        }
    }
}

/// The world's objects and effects (`WORLD[1]`).
const EFFECTS: u32 = 0x0040_1ff0;

/// The primitives the world's functions made since the last table was drawn: which function,
/// from, to (in the arena, `PRIM_NEXT`). Those in the interface's buckets (a bomb's countdown,
/// the damage done, over who took it) are at their place on the wider screen already: the
/// widened projection put them there (`draw_split`).
static WORLD_PRIMS: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());

/// Whether an interface bucket's primitive with the command `code` that `TIMED_EFFECTS` made is a
/// hint's glow: plain quads with a colour at each corner (`0x3a`) at a place on the 640 pixels,
/// which goes with what it lies on (the character menu's rucksack, its bars). The column of light
/// is textured and in the world's buckets.
fn hint_glow(by: u32, code: u8) -> bool {
    by == TIMED_EFFECTS && code & 0xfc == 0x38
}

/// A light's lens flare (quads in bucket 2, made by `EFFECTS`): the game puts its pieces on the
/// line from the light, at its place on the wider screen, through (320, 240), the middle of the
/// 640 pixels, at fixed fractions `t` of the way (C + t·(L − C)); the line belongs through the
/// wider screen's middle, a margin further right. The light itself is drawn in the world as a
/// star of triangles (`stars`: their common corner): the one on a piece's line is its L, and the
/// piece goes right by the margin times 1 − t. Without such a star, by the margin (as t = 0).
fn lens_flare_shift(centre: (i32, i32), stars: &[(i32, i32)], ox: i32) -> i32 {
    let c = (GAME_W / 2, GAME_H / 2);
    let f = ((centre.0 - c.0) as f32, (centre.1 - c.1) as f32);
    let len = (f.0 * f.0 + f.1 * f.1).sqrt();
    if len < 1.0 {
        return ox;
    }
    // The star nearest the piece's line (within a few pixels).
    let best = stars
        .iter()
        .map(|&(x, y)| {
            let v = ((x - c.0) as f32, (y - c.1) as f32);
            ((f.0 * v.1 - f.1 * v.0).abs() / len, v)
        })
        .filter(|(d, v)| *d < 4.0 && v.0 * v.0 + v.1 * v.1 > 1.0)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    match best {
        Some((_, v)) => {
            let t = (f.0 * v.0 + f.1 * v.1) / (v.0 * v.0 + v.1 * v.1);
            (ox as f32 * (1.0 - t)).round() as i32
        }
        None => ox,
    }
}

/// The world's functions (`WORLD`), each on the wider screen.
macro_rules! world_fns {
    ($($name:ident = $i:expr),*) => {
        $(fn $name(c: &mut Cpu) {
            WORLD_DRAWN.store(true, std::sync::atomic::Ordering::Relaxed);
            let from = c.mem().ld32(PRIM_NEXT);
            wide_screen(c, |c| {
                if SIZED_BY_W.contains(&WORLD[$i]) {
                    narrow(c, WORLD[$i]);
                } else if WORLD[$i] == EFFECTS {
                    characters_wider(c, |c| call_original(c, EFFECTS));
                } else if WORLD[$i] == CAPE {
                    flat(c, With::Hero, |c| {
                        crate::walls::shown(c, |c| call_original(c, CAPE))
                    });
                } else if WORLD[$i] == GEOMETRY {
                    crate::steady::level(|| call_original(c, GEOMETRY));
                    crate::steady::note_lens(c.mem());
                } else {
                    call_original(c, WORLD[$i]);
                }
            });
            // The primitives it made (`draw_split`).
            let to = c.mem().ld32(PRIM_NEXT);
            if to > from {
                WORLD_PRIMS.lock().expect("world primitives").push((WORLD[$i], from, to));
            }
        })*
        const WORLD_FNS: [fn(&mut Cpu); WORLD.len()] = [$($name),*];
    };
}
world_fns!(
    w0 = 0,
    w1 = 1,
    w2 = 2,
    w3 = 3,
    w4 = 4,
    w5 = 5,
    w6 = 6,
    w7 = 7,
    w8 = 8,
    w9 = 9,
    w10 = 10
);

/// The offsets of a primitive's screen positions (x, then y: two i16), by its command byte
/// (`+0xf`). The primitives are PlayStation GPU packets after an 8-byte link: a colour and the
/// command, then the vertices, each with its texture coordinates (textured) and the next
/// vertex's colour before it (Gouraud).
fn vertex_offsets(code: u8) -> Vec<u32> {
    match code & 0xe0 {
        0x20 => {
            let n = if code & 0x08 != 0 { 4 } else { 3 };
            let stride = 4 + 4 * u32::from(code & 0x04 != 0) + 4 * u32::from(code & 0x10 != 0);
            (0..n).map(|i| 0x10 + i * stride).collect()
        }
        // Lines (not poly-lines, whose length the packet does not say).
        0x40 if code & 0x08 == 0 => {
            let stride = 4 + 4 * u32::from(code & 0x10 != 0);
            vec![0x10, 0x10 + stride]
        }
        0x60 => vec![0x10],
        _ => Vec::new(),
    }
}

/// Draw the frame's ordering table (from its last node, the argument) on the whole width: the
/// world as it was put there (on the wider screen), the other buckets' primitives moved into
/// the middle for the draw and back after it.
fn draw_split(c: &mut Cpu) {
    let m = c.mem();
    let last = arg(c, 0);
    let ox = wide_margin();
    let sparkles = box_sparkles(m, last);
    if ox == 0 {
        let undo = cover_background(m, last);
        call_original(c, DRAW_OT);
        for (at, link) in undo {
            m.st32(at, link);
        }
        for (a, v) in sparkles.into_iter().rev() {
            m.st8(a, v);
        }
        return;
    }
    rc_hle::profile::begin(rc_hle::profile::Section::OtWalk);
    let first = last - 0x3ff * 16;
    let gw = m.ld32(SCREEN_W);
    let title = title_tiles(m, last);
    // Whether the world is drawn this frame (not in the load and save book): `ui_shift`.
    WORLD_SHOWN.store(
        WORLD_DRAWN.swap(false, std::sync::atomic::Ordering::Relaxed),
        std::sync::atomic::Ordering::Relaxed,
    );
    // What changes for the draw (an address and its value before), put back after it.
    let mut changed: Vec<(u32, u8)> = Vec::new();
    let mut set = |a: u32, v: u8| {
        changed.push((a, m.ld8(a)));
        m.st8(a, v);
    };
    let span = POINTER_SPAN.lock().expect("pointer span").take();
    // Copies of the background's primitives in their own colours over the middle 640 pixels
    // (see below), in a buffer of ours.
    let copies = background_copies(m);
    let mut copied = 0;
    // The background's first primitive and the node before it: the copies go between them.
    let mut first_background: Option<(u32, u32)> = None;
    let mut node = m.ld32(last);
    // The node before (its link is the one to `node`).
    let mut prev = last;
    let mut bucket = 0x3ff;
    let mut guard = 0;
    // The world's stars of triangles (a light's glow): the common corner of three or more
    // (`lens_flare_shift`), and the effects' primitives (the flare's among them).
    let mut corners: std::collections::HashMap<(i32, i32), u32> = std::collections::HashMap::new();
    let mut stars: Option<Vec<(i32, i32)>> = None;
    let world_prims = std::mem::take(&mut *WORLD_PRIMS.lock().expect("world primitives"));
    let key_sprites = crate::controls::key_sprites(m);
    let made_by = |node: u32| {
        world_prims
            .iter()
            .find(|(_, from, to)| (*from..*to).contains(&node))
            .map(|w| w.0)
    };
    while node != 0 && guard < 1 << 20 {
        if (first..=last).contains(&node) {
            bucket = (node - first) / 16;
        } else if (copies..copies + BACKGROUND_COPIES * PRIM_SIZE).contains(&node) {
            // One of our copies (below): as it is.
        } else if bucket == 0x3ff {
            // The background: quads of a gradient over the 640 pixels, drawn first and setting
            // the depth (the game clears it no other way). Over the whole width. The usual dark
            // gradient black: beyond the 640 pixels it would show where the game never shows
            // anything (beside a room's black surroundings). Over the middle 640 pixels a copy
            // in its own colours after it: through holes in the world (under a crystal's
            // pedestal, which it adds light to) the game shows the gradient, and black there
            // changed what such things look like. A level's fog colour (Dreamertown by day
            // green, the canyon blue) in its own colours: there the ground fades into it at the
            // tile radius's edge, and the top of the wider picture showed it over the middle
            // 640 pixels only, black beside (`fog_colour`).
            let code = m.ld8(node + 0xf);
            let offsets = vertex_offsets(code);
            let xs: Vec<i16> = offsets.iter().map(|&o| m.ld16(node + o) as i16).collect();
            let fog = fog_colour(m, node, &offsets);
            // The title screen's animated tiles stretched over the whole width in their own
            // colours, without a copy over the middle (`title_tiles`).
            let picture = title;
            if xs.iter().all(|x| (0..=gw as i16).contains(x)) {
                let mut made = Vec::new();
                if !picture {
                    let mut bytes = vec![0u8; PRIM_SIZE as usize];
                    m.read(node, &mut bytes);
                    for (&o, &x) in offsets.iter().zip(&xs) {
                        let x = (i32::from(x) + ox as i32) as u16;
                        bytes[o as usize..][..2].copy_from_slice(&x.to_le_bytes());
                    }
                    if !fog && code & 0x10 != 0 {
                        made.extend(fading_sides(&bytes, &offsets, ox as i16, gw as i16));
                    }
                    made.push(bytes);
                }
                for bytes in made {
                    if copied >= BACKGROUND_COPIES {
                        break;
                    }
                    let copy = copies + copied * PRIM_SIZE;
                    copied += 1;
                    m.write(copy, &bytes);
                    // All before the background's first (the renderer draws a run from its far
                    // end, so they come after every black one, which a copy beside it would
                    // overlap: the main menu's twenty tiles).
                    let (before, head) = *first_background.get_or_insert((prev, node));
                    m.st32(copy, head);
                    if copied == 1 {
                        for (b, v) in copy.to_le_bytes().into_iter().enumerate() {
                            set(before + b as u32, v);
                        }
                    } else {
                        m.st32(copy - PRIM_SIZE, copy);
                    }
                }
                // A rectangle (the input page's dark tile) by its width too: otherwise what
                // lies beyond it is never cleared and keeps old pictures.
                if let Some((at, w)) = rect_width(m, node, code) {
                    let wide = (w * (gw + 2 * ox) as i32 / gw as i32) as u16;
                    set(node + at, wide as u8);
                    set(node + at + 1, (wide >> 8) as u8);
                }
                for (o, x) in offsets.into_iter().zip(xs) {
                    let wide = (i32::from(x) * (gw + 2 * ox) as i32 / gw as i32) as i16;
                    let wide = beyond(x, gw, wide) as u16;
                    set(node + o, wide as u8);
                    set(node + o + 1, (wide >> 8) as u8);
                    let y = m.ld16(node + o + 2) as i16;
                    let y = beyond(y, m.ld32(SCREEN_H), y) as u16;
                    set(node + o + 2, y as u8);
                    set(node + o + 3, (y >> 8) as u8);
                    // The vertex's colour before it (the first one's is the command's word).
                    if !fog && !picture && (code & 0x10 != 0 || o == 0x10) {
                        for b in 0..3 {
                            set(node + o - 4 + b, 0);
                        }
                    }
                }
            }
        } else if bucket < WORLD_BUCKET {
            // A hint's glow is the interface's, though a world function makes it.
            let by = made_by(node).filter(|&f| !hint_glow(f, m.ld8(node + 0xf)));
            if bucket == 2
                && by == Some(EFFECTS)
                && m.ld8(node + 0xf) & 0xfc == 0x2c
                && WORLD_SHOWN.load(std::sync::atomic::Ordering::Relaxed)
            {
                // A piece of a lens flare: see `lens_flare_shift`.
                let stars = stars.get_or_insert_with(|| {
                    corners
                        .iter()
                        .filter(|(_, &n)| n >= 3)
                        .map(|(&at, _)| at)
                        .collect()
                });
                let offsets = vertex_offsets(m.ld8(node + 0xf));
                let xs: Vec<i32> = offsets
                    .iter()
                    .map(|&o| i32::from(m.ld16(node + o) as i16))
                    .collect();
                let ys: Vec<i32> = offsets
                    .iter()
                    .map(|&o| i32::from(m.ld16(node + o + 2) as i16))
                    .collect();
                let centre = (
                    xs.iter().sum::<i32>() / xs.len() as i32,
                    ys.iter().sum::<i32>() / ys.len() as i32,
                );
                let shift = lens_flare_shift(centre, stars, ox as i32);
                for (&o, &x) in offsets.iter().zip(&xs) {
                    let v = (x + shift) as u16;
                    set(node + o, v as u8);
                    set(node + o + 1, (v >> 8) as u8);
                }
                prev = node;
                node = m.ld32(node);
                guard += 1;
                continue;
            }
            // Made by a world function: at its place on the wider screen already
            // (`WORLD_PRIMS`).
            if by.is_some() {
                prev = node;
                node = m.ld32(node);
                guard += 1;
                continue;
            }
            // The pointer the game draws itself (buckets 4 to 6) is where the finger or mouse
            // is already (`draw_object`): moved as the interface, it lay a margin off, or two
            // in the split character menu.
            if span.is_some_and(|(a, b)| (a..b).contains(&node)) {
                prev = node;
                node = m.ld32(node);
                guard += 1;
                continue;
            }
            let code = m.ld8(node + 0xf);
            let offsets = vertex_offsets(code);
            if offsets.is_empty() {
                prev = node;
                node = m.ld32(node);
                guard += 1;
                continue;
            }
            let xs: Vec<i32> = offsets
                .iter()
                .map(|&o| i32::from(m.ld16(node + o) as i16))
                .collect();
            let width = rect_width(m, node, code);
            let (lo, hi) = (
                *xs.iter().min().expect("a vertex"),
                *xs.iter().max().expect("a vertex") + width.map_or(0, |(_, w)| w),
            );
            let gw = gw as i32;
            let ox = ox as i32;
            if lo <= 0 && hi >= gw {
                // Over the whole 640 pixels (a cut scene's black bars, a fade): over the whole
                // width.
                let wide = |v: i32| v * (gw + 2 * ox) / gw;
                for (&o, &x) in offsets.iter().zip(&xs) {
                    let v = wide(x) as u16;
                    set(node + o, v as u8);
                    set(node + o + 1, (v >> 8) as u8);
                }
                if let Some((at, w)) = width {
                    let v = (wide(xs[0] + w) - wide(xs[0])) as u16;
                    set(node + at, v as u8);
                    set(node + at + 1, (v >> 8) as u8);
                }
            } else if let Some((at, w)) = width.filter(|_| {
                // The fade from black when a level opens (an iris): black rectangles in bucket
                // 0 around the opening; those at the 640 pixels' left or right edge reach the
                // screen's edge, or the margins show the world beside a black 4:3 box.
                bucket == 0
                    && code & 0xfc == 0x60
                    && m.ld32(node + 0xc) & 0xff_ffff == 0
                    && (lo <= 0 || hi >= gw)
            }) {
                let x = if lo <= 0 { xs[0] } else { xs[0] + ox };
                let v = (w + ox) as u16;
                set(node + at, v as u8);
                set(node + at + 1, (v >> 8) as u8);
                set(node + offsets[0], x as u8);
                set(node + offsets[0] + 1, (x >> 8) as u8);
            } else {
                let top = offsets
                    .iter()
                    .map(|&o| i32::from(m.ld16(node + o + 2) as i16))
                    .min()
                    .unwrap_or(0);
                let key = crate::controls::key_sprite_action(m, node, &key_sprites).is_some();
                let shift = ui_shift(m, bucket, (lo + hi) / 2, top, gw, ox, key);
                for (&o, &x) in offsets.iter().zip(&xs) {
                    let v = (x + shift) as u16;
                    set(node + o, v as u8);
                    set(node + o + 1, (v >> 8) as u8);
                }
            }
        } else {
            // A star of triangles in the world (a light's glow): its corner (`lens_flare_shift`).
            let code = m.ld8(node + 0xf);
            if code & 0xfc == 0x30 {
                let at = (
                    i32::from(m.ld16(node + 0x10) as i16),
                    i32::from(m.ld16(node + 0x12) as i16),
                );
                *corners.entry(at).or_insert(0) += 1;
            }
        }
        if (WORLD_BUCKET..=RADAR_LAST_BUCKET).contains(&bucket) && !(first..=last).contains(&node) {
            // The compass (with the item, in the top right corner) and the radar (bottom right):
            // models drawn so near that they have the world's first buckets to themselves, at
            // their places on the 640 pixels (the widened projection does not move them): to the
            // right edge, as the interface's corners.
            let code = m.ld8(node + 0xf);
            let offsets = vertex_offsets(code);
            let at = |o: u32| {
                (
                    i32::from(m.ld16(node + o) as i16),
                    i32::from(m.ld16(node + o + 2) as i16),
                )
            };
            if !offsets.is_empty()
                && offsets.iter().all(|&o| {
                    let (x, y) = at(o);
                    let compass = bucket < COMPASS_BUCKETS && y < COMPASS_BOTTOM;
                    let radar = (RADAR_TOP..=GAME_H).contains(&y);
                    (GAME_W * 3 / 4..=GAME_W).contains(&x) && (compass || radar)
                })
            {
                for &o in &offsets {
                    let v = (at(o).0 + 2 * ox as i32) as u16;
                    set(node + o, v as u8);
                    set(node + o + 1, (v >> 8) as u8);
                }
            }
        }
        prev = node;
        node = m.ld32(node);
        guard += 1;
    }
    rc_hle::profile::end();
    // The renderer drops a primitive wholly beyond the screen's size: the wider screen's.
    wide_screen(c, |c| {
        rc_hle::d3d::on_whole_width(|| call_original(c, DRAW_OT))
    });
    for (a, v) in changed.into_iter().rev() {
        m.st8(a, v);
    }
    for (a, v) in sparkles.into_iter().rev() {
        m.st8(a, v);
    }
}

/// The dark gradient beside the middle `gw` pixels (`ox` on each side): from a background quad's
/// copy in the middle (`bytes`, a Gouraud primitive with its corners at `offsets`) that reaches
/// their edge, one on that side going from its colours there to black at the screen's edge. Where
/// the ground fades into the background (at the tile radius) the gradient ended with the 640
/// pixels in a hard edge (the first house, seen on a bright screen).
fn fading_sides(bytes: &[u8], offsets: &[u32], ox: i16, gw: i16) -> Vec<Vec<u8>> {
    let i16_at = |b: &[u8], o: usize| i16::from_le_bytes([b[o], b[o + 1]]);
    let corners: Vec<(usize, i16, i16)> = offsets
        .iter()
        .map(|&o| o as usize)
        .map(|o| (o, i16_at(bytes, o), i16_at(bytes, o + 2)))
        .collect();
    let side = |edge: i16, outer: i16| {
        if ox <= 0 || !corners.iter().any(|c| c.1 == edge) {
            return None;
        }
        let mut side = bytes.to_vec();
        for &(o, x, y) in &corners {
            // Its corners in the same order: left stays left. The inner ones have the colours
            // the quad has at the edge, at the same height.
            let left = corners.iter().all(|c| x <= c.1);
            let at = if left {
                edge.min(outer)
            } else {
                edge.max(outer)
            };
            let colour = if at == edge {
                let c = corners.iter().find(|c| c.1 == edge && c.2 == y)?;
                [bytes[c.0 - 4], bytes[c.0 - 3], bytes[c.0 - 2]]
            } else {
                [0; 3]
            };
            side[o..o + 2].copy_from_slice(&at.to_le_bytes());
            side[o - 4..o - 1].copy_from_slice(&colour);
        }
        Some(side)
    };
    [side(ox, 0), side(ox + gw, 2 * ox + gw)]
        .into_iter()
        .flatten()
        .collect()
}

/// Whether a background quad (bucket `0x3ff`) has a level's fog colour rather than the usual
/// dark gradient (`101c18` to `080a08`) or black: a channel of a vertex above `0x20`. Dreamertown
/// by day is green (`206828`), the fairy forest dark green, the canyon blue, the ruins olive.
fn fog_colour(m: Mem, node: u32, offsets: &[u32]) -> bool {
    // Each vertex's colour is the word before it (the first one's the command's word); a flat
    // primitive has only the first.
    let gouraud = m.ld8(node + 0xf) & 0x10 != 0;
    let colours = if gouraud { offsets } else { &offsets[..1] };
    colours.iter().any(|&o| {
        m.ld32(node + o - 4).to_le_bytes()[..3]
            .iter()
            .any(|&c| c > FOG_DARK)
    })
}

/// The brightest channel the usual dark background gradient has (`0x1c`), with room.
const FOG_DARK: u8 = 0x20;

/// The four boxes of the selected weapon, spell, defence item and tool as the game shows them
/// while playing: their left edge, the first one's top, the step down, their size.
const HUD_BOX_X: i32 = 32;
const HUD_BOX_Y: i32 = 142;
const HUD_BOX_STEP: i32 = 48;
const HUD_BOX_SIZE: i32 = 32;

/// A deviation from the original game (in 4:3 too): the sparkles over the boxes when their
/// items are new (bucket 2, textured quads; at the first opening of the character menu after
/// the items came, as after the developer menu's full equipment) are drawn where the boxes are
/// while playing, also when the character menu has moved them right beside the stat bars, so
/// they sparkled over the bars' ends. Each sparkle over a box's place is moved by as much as
/// that box's item picture (a sprite in bucket 9 at the box's top left) lies from it: nothing
/// while playing, as far as the menu's boxes are (and with them as they slide in). Returns the
/// bytes changed (address, value before), to put back after the draw.
fn box_sparkles(m: Mem, last: u32) -> Vec<(u32, u8)> {
    let mut changed = Vec::new();
    if !character_menu(m.ld32(PAUSE_STATE)) {
        return changed;
    }
    let first = last - 0x3ff * 16;
    let row_of = |y: i32| {
        let r = (y - HUD_BOX_Y).div_euclid(HUD_BOX_STEP);
        ((0..4).contains(&r) && y - HUD_BOX_Y - r * HUD_BOX_STEP < HUD_BOX_SIZE + 4).then_some(r)
    };
    // The item pictures (bucket 9, sprites): where each box's is now.
    let mut moved: [Option<(i32, i32)>; 4] = [None; 4];
    let mut sparkles = Vec::new();
    let mut node = m.ld32(last);
    let mut bucket = 0x3ff;
    let mut guard = 0;
    while node != 0 && guard < 1 << 20 {
        if (first..=last).contains(&node) {
            bucket = (node - first) / 16;
            if bucket < 2 {
                break;
            }
        } else if bucket == 9 && m.ld8(node + 0xf) & 0xfc == 0x64 {
            let (x, y) = (
                i32::from(m.ld16(node + 0x10) as i16),
                i32::from(m.ld16(node + 0x12) as i16),
            );
            // The picture lies a pixel below the box's top while the menu shows it.
            if let Some(r) = row_of(y - 1).or(row_of(y)) {
                let y0 = HUD_BOX_Y + r * HUD_BOX_STEP;
                moved[r as usize].get_or_insert((x - HUD_BOX_X, y - y0));
            }
        } else if bucket == 2 && m.ld8(node + 0xf) & 0xfc == 0x2c {
            sparkles.push(node);
        }
        node = m.ld32(node);
        guard += 1;
    }
    for node in sparkles {
        let offsets = vertex_offsets(m.ld8(node + 0xf));
        let at = |o: u32| {
            (
                i32::from(m.ld16(node + o) as i16),
                i32::from(m.ld16(node + o + 2) as i16),
            )
        };
        let n = offsets.len() as i32;
        let (cx, cy) = offsets
            .iter()
            .map(|&o| at(o))
            .fold((0, 0), |(a, b), (x, y)| (a + x, b + y));
        let (cx, cy) = (cx / n, cy / n);
        if !(HUD_BOX_X - 8..HUD_BOX_X + HUD_BOX_SIZE + 8).contains(&cx) {
            continue;
        }
        let Some((dx, dy)) = row_of(cy).and_then(|r| moved[r as usize]) else {
            continue;
        };
        if dx == 0 {
            continue;
        }
        for &o in &offsets {
            let (x, y) = at(o);
            for (a, v) in [(node + o, x + dx), (node + o + 2, y + dy)] {
                let v = v as u16;
                changed.push((a, m.ld8(a)));
                changed.push((a + 1, m.ld8(a + 1)));
                m.st16(a, v);
            }
        }
    }
    changed
}

/// A rectangle primitive's width: where it is (offset) and how much (none for other kinds).
fn rect_width(m: Mem, node: u32, code: u8) -> Option<(u32, i32)> {
    match code & 0xfc {
        0x60 => Some((0x14, i32::from(m.ld16(node + 0x14)))),
        0x64 => Some((0x18, i32::from(m.ld16(node + 0x18)))),
        _ => None,
    }
}

/// How far an interface primitive of `bucket` (its middle at `centre`, its top at `top`)
/// moves on the wider screen: into the middle (`ox`), or to an edge. The life and mana tubes
/// (buckets 12 to 15, in the bottom left corner) and the coins (the same buckets, in the top
/// left corner, shown in the menus) keep to the left edge while the world is drawn (a menu, a
/// dialogue over it); the pause menu's title shares the buckets, the load and save
/// book draws its question there. The character
/// menu's buckets (2 to 11, 16 to 24) above its description (y 340) go to the edge they are
/// nearer to, while it is open (state 0x40) and while it slides out (the game is played again
/// then): left of the middle to the left edge, right of it to the right one. Its description
/// (with the key pictures in its text), a dialogue, the pause menu, the map stay in the middle
/// (RESEARCH.md, "Widescreen").
pub(crate) fn ui_shift(
    m: Mem,
    bucket: u32,
    centre: i32,
    top: i32,
    gw: i32,
    ox: i32,
    key_picture: bool,
) -> i32 {
    // Without widescreen (a margin for the touch screen's buttons) the interface stays whole.
    if !rc_platform::render::widescreen() {
        return ox;
    }
    // The trade screen's wares and prices, in the merchant's window (`trade_screen`): with the
    // window, before the corners' and boxes' rules take its left column.
    if trade_screen(m.ld32(PAUSE_STATE)) && (TRADE_WINDOW_LEFT..gw / 2).contains(&centre) {
        return ox;
    }
    // The tubes and the coins: their buckets' bottom and top left corners (the pause menu's
    // title shares them).
    if (12..=15).contains(&bucket)
        && centre < 140
        && !(60..=300).contains(&top)
        && WORLD_SHOWN.load(std::sync::atomic::Ordering::Relaxed)
    {
        return 0;
    }
    // A boss's life tube down the right side (buckets 20 to 23, the character menu's): to the
    // right edge, where the menu's right half goes too. Only it: not with the options panel shown
    // (pause state bit 1) or in the character menu, whose texts share the buckets (the end of a
    // long line went to the edge: the information page's build time, a key's picture in a hint),
    // nor a key's picture in a dialogue's text (`key_picture`: the first door's Ctrl).
    if (16..=24).contains(&bucket)
        && !key_picture
        && centre >= gw - 140
        && m.ld32(PAUSE_STATE) & 2 == 0
        && !character_menu(m.ld32(PAUSE_STATE))
        && WORLD_SHOWN.load(std::sync::atomic::Ordering::Relaxed)
    {
        return 2 * ox;
    }
    // The selected weapon, spell, defence item and tool (four boxes down the left side, buckets
    // 9 and 10), the sparkles over them (bucket 2) and the tool's stopwatch while it cannot be
    // used again (bucket 8, not in the character menu) keep to the left edge as well. Only those
    // buckets: a level up shows the stat bars as the character menu does, their labels
    // (bucket 7) and ends in the same corner, and they stay with their bars.
    let boxes =
        matches!(bucket, 2 | 9 | 10) || (bucket == 8 && !character_menu(m.ld32(PAUSE_STATE)));
    if boxes
        && centre < 140
        && (120..=340).contains(&top)
        && WORLD_SHOWN.load(std::sync::atomic::Ordering::Relaxed)
    {
        return 0;
    }
    let state = m.ld32(PAUSE_STATE);
    let flags = m.ld32(MENU_FLAGS);
    let closing = MENU_SINCE.load(std::sync::atomic::Ordering::Relaxed) < MENU_CLOSING;
    let menu = character_menu(state) || (closing && state == 0x800 && flags == 0);
    // The wheel to change a box's item (buckets 2 to 5, about the box, reaching past the middle)
    // and the sparkles over the boxes: on the left with the boxes, in one piece. What those
    // buckets show in the book on the right (from x 438: the rucksack's picture at a hint) goes
    // with the book.
    // Its right half, the rucksack, to the right edge as the menu's (the book's rule would take
    // what lies left of the book to the left edge).
    if trade_screen(state) && (2..=5).contains(&bucket) && centre >= gw / 2 {
        return 2 * ox;
    }
    if menu && (2..=5).contains(&bucket) {
        return if centre < BOOK_LEFT { 0 } else { 2 * ox };
    }
    let split = matches!(bucket, 2..=11 | 16..=24) && top < 340;
    if menu && split {
        return if centre < gw / 2 { 0 } else { 2 * ox };
    }
    ox
}

/// The left edge of the character menu's book on the right (its frame from x 438).
const BOOK_LEFT: i32 = 438;

/// Whether the interface is split to the edges now (the character menu, `ui_shift`): kept per
/// frame for the pointer, which input moves between frames.
/// Whether the pause state is the character menu's: bit 0x40, as the game tests it. 0x40 opened
/// with S or I, 0x1040 at a level up (which shows it with the stat bars to raise; their ends are
/// models at their place on the 640 pixels, which only the split brings the bars to), 0x870 when
/// the game opens it itself for a hint (the rucksack's at the start).
fn character_menu(state: u32) -> bool {
    state & 0x40 != 0
}

/// Whether the character menu is a merchant's trade screen (pause state 0x2840: bit 0x2000 with
/// the menu's): its left half is the merchant's window with his wares, in the middle of the
/// 640 pixels' left half (its frame is no part of the split's buckets), the right half the
/// rucksack to sell from. Split as the menu, the wares went to the left edge and left the
/// window empty; they stay with the window, the rucksack goes to the right edge.
fn trade_screen(state: u32) -> bool {
    character_menu(state) && state & 0x2000 != 0
}

/// The left edge of the trade screen's window (its frame from x 102; the life tubes left of it
/// end at x 92).
const TRADE_WINDOW_LEFT: i32 = 100;

/// How far the split interface's left half is moved: the trade screen's stays in the middle.
fn split_left(ox: i32) -> i32 {
    if TRADE.load(std::sync::atomic::Ordering::Relaxed) {
        ox
    } else {
        0
    }
}

static TRADE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Frames since the character menu was last open (its state 0x40), and how long it slides
/// out after it is closed (the game played again meanwhile): its parts keep to the edges.
static MENU_SINCE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);
const MENU_CLOSING: u32 = 40;

static SPLIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How far a point of the interface at the game's `x` is moved on the wider screen.
fn game_to_screen_shift(x: i32) -> i32 {
    let ox = wide_margin() as i32;
    if !SPLIT.load(std::sync::atomic::Ordering::Relaxed) {
        return ox;
    }
    if x < GAME_W / 2 {
        split_left(ox)
    } else {
        2 * ox
    }
}

/// The game's x of a point of the screen (margins included): the inverse of
/// `game_to_screen_shift`. In the split interface's gap (the world between the halves) the
/// game's middle, which is the world there too: one margin off it would be over a half's panel
/// (its slots answer) while the pointer is over the world.
fn screen_to_game(x: i32) -> i32 {
    let ox = wide_margin() as i32;
    if ox == 0 {
        // Without widescreen the game in the middle of any margin.
        return x - rc_hle::ddraw::margin() as i32;
    }
    let game = if !SPLIT.load(std::sync::atomic::Ordering::Relaxed) {
        x - ox
    } else if x < GAME_W / 2 + split_left(ox) {
        x - split_left(ox)
    } else if x >= GAME_W / 2 + 2 * ox {
        x - 2 * ox
    } else {
        GAME_W / 2
    };
    LAST_MAPPED.store(
        u64::from(x as u32) << 32 | u64::from(game as u32),
        std::sync::atomic::Ordering::Relaxed,
    );
    game
}

/// The last point of the screen `screen_to_game` took and the game's x it gave (screen in the
/// upper half): the pointer the game draws itself goes back there. In the split interface's gap
/// `game_to_screen_shift` would put it a margin to the left or right of where it was pointed.
static LAST_MAPPED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);

/// Where on the screen the pointer at the game's `x` goes: where it was pointed, else as the
/// interface around it. The game keeps its mouse within its 640 pixels: a point in a margin
/// comes to it as the edge, and the pointer stopped there, a margin short of the finger.
fn pointer_screen_x(x: i32) -> i32 {
    if wide_margin() == 0 {
        // Drawn in the game's pixels; the HLE puts the game in the middle.
        return x;
    }
    let v = LAST_MAPPED.load(std::sync::atomic::Ordering::Relaxed);
    if v != u64::MAX && ((v as u32) as i32).clamp(0, GAME_W - 1) == x {
        return (v >> 32) as u32 as i32;
    }
    x + game_to_screen_shift(x)
}

/// The interface's width in the game's pixels.
const GAME_W: i32 = 640;

/// The interface's height in the game's pixels.
const GAME_H: i32 = 480;

/// The world's buckets the compass's model falls in (it is drawn right before the camera) and
/// the bottom of its corner (`draw_split`).
const COMPASS_BUCKETS: u32 = 0x90;
const COMPASS_BOTTOM: i32 = 130;

/// The radar's (a tool, in the bottom right corner): a model as the compass, in the world's
/// first buckets and the one after the compass's (its disc), and the top of its corner.
pub(crate) const RADAR_LAST_BUCKET: u32 = 0x90;
const RADAR_TOP: i32 = 330;

/// Whether the background (bucket 0x3ff, from the ordering table's last node) is the title
/// screen's: twenty Gouraud tiles of 128 × 128 over 640 × 512, their colours changing (its
/// animation), where a room's gradient is four quads. In widescreen they are stretched over the
/// whole width, not blacked out beside the middle.
fn title_tiles(m: Mem, last: u32) -> bool {
    let first = last - 0x3ff * 16;
    let mut node = m.ld32(last);
    let mut n = 0;
    while node != 0 && !(first..=last).contains(&node) && n < 64 {
        n += 1;
        node = m.ld32(node);
    }
    n > 4
}

/// A primitive's room in the game's arena (`PRIM_NEXT`).
const PRIM_SIZE: u32 = 0x3c;

/// How many of the background's primitives `draw_split` copies at most: a room's gradient is
/// four quads, the main menu's twenty tiles (left black beyond the limit).
const BACKGROUND_COPIES: u32 = 256;

/// A vertex coordinate `v` on the screen's edge (0 or `size`) a pixel past it (`to` otherwise):
/// the background then covers every pixel and every sample of the edge pixels too, which lets
/// the renderer start from nothing (`rc_platform::gpu::covers`) instead of bringing in the
/// picture before.
/// Only drawn larger than the screen: at its size the edge pixels' samples that lie before
/// their centres kept what was there (with antialiasing), and the picture stays as it was.
fn beyond(v: i16, size: u32, to: i16) -> i16 {
    if !drawn_larger() {
        to
    } else if v == 0 {
        -1
    } else if i32::from(v) == size as i32 {
        to + 1
    } else {
        to
    }
}

/// Whether the screen is drawn larger than the game's (native resolution).
fn drawn_larger() -> bool {
    rc_hle::d3d::screen_render_size() != rc_hle::ddraw::screen_size()
}

/// Without widescreen, drawn larger: before each of the background's quads (bucket 0x3ff, from the ordering
/// table's last node) a black copy of it a pixel past the screen's edges (`beyond`), drawn
/// first, so that the frame's draws cover the whole picture; the links changed, to put back
/// after the draw.
fn cover_background(m: Mem, last: u32) -> Vec<(u32, u32)> {
    if !drawn_larger() {
        return Vec::new();
    }
    let first = last - 0x3ff * 16;
    let (gw, gh) = (m.ld32(SCREEN_W), m.ld32(SCREEN_H));
    let copies = background_copies(m);
    let mut undo = Vec::new();
    let mut node = m.ld32(last);
    let mut guard = 0;
    while node != 0 && !(first..=last).contains(&node) && guard < 64 {
        let next = m.ld32(node);
        let code = m.ld8(node + 0xf);
        let offsets = vertex_offsets(code);
        let inside = |o: &u32| {
            (0..=gw as i16).contains(&(m.ld16(node + o) as i16))
                && (0..=gh as i16).contains(&(m.ld16(node + o + 2) as i16))
        };
        if !offsets.is_empty()
            && offsets.iter().all(inside)
            && (undo.len() as u32) < BACKGROUND_COPIES
        {
            let copy = copies + undo.len() as u32 * PRIM_SIZE;
            let mut bytes = vec![0u8; PRIM_SIZE as usize];
            m.read(node, &mut bytes);
            m.write(copy, &bytes);
            for &o in &offsets {
                let x = m.ld16(node + o) as i16;
                let y = m.ld16(node + o + 2) as i16;
                m.st16(copy + o, beyond(x, gw, x) as u16);
                m.st16(copy + o + 2, beyond(y, gh, y) as u16);
                if code & 0x10 != 0 || o == 0x10 {
                    for b in 0..3 {
                        m.st8(copy + o - 4 + b, 0);
                    }
                }
            }
            // Chained after it: the renderer draws a run from its far end, so it comes first.
            m.st32(copy, next);
            undo.push((node, next));
            m.st32(node, copy);
        }
        node = next;
        guard += 1;
    }
    undo
}

/// Our buffer for the background's copies.
fn background_copies(m: Mem) -> u32 {
    static AT: Mutex<u32> = Mutex::new(0);
    let mut at = AT.lock().expect("background copies");
    if *at == 0 {
        *at = rc_runtime::vm::heap_alloc(m, BACKGROUND_COPIES * PRIM_SIZE, true);
    }
    *at
}

/// Two empty nodes of ours for the pointer's chain.
fn pointer_chain(m: Mem) -> u32 {
    static NODES: Mutex<u32> = Mutex::new(0);
    let mut n = NODES.lock().expect("nodes");
    if *n == 0 {
        *n = rc_runtime::vm::heap_alloc(m, 32, true);
    }
    *n
}

/// Whether a draw adds light (blending on, source and destination factor one): the pointer's
/// glow, which a system cursor cannot show (it can only cover what is below it).
fn adds_light(d: &rc_hle::d3d::Draw) -> bool {
    let rs = |k: u32| d.state.render.get(&k).copied().unwrap_or(0);
    const ALPHABLENDENABLE: u32 = 27;
    const SRCBLEND: u32 = 19;
    const DESTBLEND: u32 = 20;
    const ONE: u32 = 2;
    rs(ALPHABLENDENABLE) != 0 && rs(SRCBLEND) == ONE && rs(DESTBLEND) == ONE
}

/// The pointer's draws as a cursor image with straight alpha, without its glow. Rendered
/// twice, over black and over white: how much of the background still shows is the alpha, the
/// colour over black divided by it the colour.
fn render_pointer(
    m: Mem,
    draws: &[rc_hle::d3d::Draw],
    x: i32,
    y: i32,
) -> Option<rc_platform::cursor::Image> {
    let draws: Vec<_> = draws.iter().filter(|d| !adds_light(d)).collect();
    if draws.is_empty() {
        return None;
    }
    let (sw, sh, _) = rc_hle::ddraw::display_mode();
    // A colour and a depth buffer for each of the two passes (drawn at once, `pass`).
    let bufs = {
        let mut b = POINTER_BUFFERS.lock().expect("pointer buffers");
        if b.is_none_or(|b| (b.0, b.1) != (sw, sh)) {
            let bufs = [0; 4].map(|_| rc_runtime::vm::heap_alloc(m, sw * sh * 4, true));
            *b = Some((sw, sh, bufs));
        }
        b.expect("made above").2
    };
    let surfaces = |color: u32, depth: u32| {
        let info = rc_hle::ddraw::SurfaceInfo {
            buf: color,
            width: sw,
            height: sh,
            pitch: sw * 4,
            bpp: 32,
            masks: [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0],
            src_key: None,
        };
        let z = rc_hle::ddraw::SurfaceInfo {
            buf: depth,
            pitch: sw * 4,
            bpp: 32,
            masks: [0; 4],
            ..info
        };
        (info, z)
    };
    // The box around the mouse position, on the screen.
    let half = POINTER_BOX / 2;
    let x0 = (x - half).clamp(0, sw as i32) as u32;
    let y0 = (y - half).clamp(0, sh as i32) as u32;
    let x1 = (x + half).clamp(0, sw as i32) as u32;
    let y1 = (y + half).clamp(0, sh as i32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (bw, bh) = (x1 - x0, y1 - y0);
    let pass = |background: u32, color: u32, depth: u32| -> Vec<u8> {
        let (info, z) = surfaces(color, depth);
        let row: Vec<u8> = background.to_le_bytes().repeat(bw as usize);
        let zrow = vec![0xffu8; 4 * bw as usize];
        for r in y0..y1 {
            m.write(color + (r * sw + x0) * 4, &row);
            m.write(depth + (r * sw + x0) * 4, &zrow);
        }
        for d in &draws {
            rc_hle::raster::draw_into(
                m,
                &d.state,
                info,
                Some(z),
                d.primitive,
                d.fvf,
                &d.vertices,
                &d.indices,
            );
        }
        let mut out = vec![0u8; (bw * bh * 4) as usize];
        for r in 0..bh {
            let at = ((r * bw) * 4) as usize;
            m.read(
                color + ((y0 + r) * sw + x0) * 4,
                &mut out[at..at + 4 * bw as usize],
            );
        }
        out
    };
    // Over black and over white at once, each in its own buffers.
    let (black, white) = rc_hle::raster::join(
        || pass(0, bufs[0], bufs[1]),
        || pass(0x00ff_ffff, bufs[2], bufs[3]),
    );

    // BGRA in memory (masks above) → straight-alpha RGBA, and the bounds of what is visible.
    let mut rgba = vec![0u8; (bw * bh * 4) as usize];
    let (mut lx, mut ly, mut hx, mut hy) = (bw, bh, 0, 0);
    for i in 0..(bw * bh) as usize {
        let b = [black[4 * i + 2], black[4 * i + 1], black[4 * i]];
        let w = [white[4 * i + 2], white[4 * i + 1], white[4 * i]];
        let a = (0..3)
            .map(|k| 255 - i32::from(w[k]) + i32::from(b[k]))
            .max()
            .unwrap_or(0)
            .clamp(0, 255);
        if a == 0 {
            continue;
        }
        for k in 0..3 {
            rgba[4 * i + k] = (i32::from(b[k]) * 255 / a).min(255) as u8;
        }
        rgba[4 * i + 3] = a as u8;
        let (px, py) = ((i as u32) % bw, (i as u32) / bw);
        (lx, ly, hx, hy) = (lx.min(px), ly.min(py), hx.max(px), hy.max(py));
    }
    // The mouse position inside the image too: it is the hotspot.
    let (hot_x, hot_y) = ((x - x0 as i32).max(0) as u32, (y - y0 as i32).max(0) as u32);
    let (lx, ly) = (lx.min(hot_x), ly.min(hot_y));
    let (hx, hy) = (hx.max(hot_x).min(bw - 1), hy.max(hot_y).min(bh - 1));
    let (w, h) = (hx - lx + 1, hy - ly + 1);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for r in ly..=hy {
        let at = 4 * (r * bw + lx) as usize;
        out.extend_from_slice(&rgba[at..at + 4 * w as usize]);
    }
    Some(rc_platform::cursor::Image {
        width: w,
        height: h,
        hotspot: (hot_x - lx, hot_y - ly),
        rgba: out,
        scale: 1,
    })
}

/// With "smooth textures" the pointer as the textures: enlarged four times by the same scaler
/// and sharpened (`rc_hle::upscale`). Its sway repeats, so the images made are kept (by their
/// look) and seldom made again.
/// A hash of the pointer's draws: their vertices, indices and the textures bound.
fn pointer_look(draws: &[rc_hle::d3d::Draw]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for d in draws {
        (
            d.primitive,
            d.fvf,
            &d.vertices,
            &d.indices,
            d.state.textures,
        )
            .hash(&mut h);
    }
    h.finish()
}

fn smooth_pointer(image: rc_platform::cursor::Image) -> rc_platform::cursor::Image {
    use std::collections::HashMap;
    use std::hash::{Hash, Hasher};
    static MADE: Mutex<Option<HashMap<u64, rc_platform::cursor::Image>>> = Mutex::new(None);
    if !rc_platform::render::smooth_textures() || image.width > 128 || image.height > 128 {
        return image;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    image.hash(&mut h);
    let key = h.finish();
    let mut made = MADE.lock().expect("pointers");
    let map = made.get_or_insert_with(HashMap::new);
    if let Some(i) = map.get(&key) {
        return i.clone();
    }
    let (w, h) = (image.width as usize, image.height as usize);
    let texels: Vec<[u8; 4]> = image.rgba.as_chunks::<4>().0.to_vec();
    let big = rc_hle::upscale::scale4x(&texels, w, h);
    let smooth = rc_platform::cursor::Image {
        width: 4 * image.width,
        height: 4 * image.height,
        // The middle of the hotspot's pixel.
        hotspot: (4 * image.hotspot.0 + 2, 4 * image.hotspot.1 + 2),
        rgba: big.into_iter().flatten().collect(),
        scale: 4,
    };
    if map.len() >= 256 {
        map.clear();
    }
    map.insert(key, smooth.clone());
    smooth
}

// --- The Tower's keys (docs/ORIGINAL-BUGS.md, 1) ---------------------------------------------

/// The Tower's events: `event(name)` when the hero walks into a named area (cdecl).
const TOWER_EVENT: u32 = 0x0040_16c7;
/// The level (stage) of the world, and the pointer to the Tower's state.
const STAGE: u32 = 0x0056_3c70;
const TOWER_STATE: u32 = 0x0057_9248;
/// In the state: eight timers of 12 bytes from its start (first the timer's id), the flags.
const TIMERS: u32 = 8;
const TOWER_FLAGS: u32 = 0x60;
const BATTLE_RUNNING: u32 = 4;
/// The fight for the laboratory's two keys: its level, its area and its timer's id.
const BATTLE_STAGE: u32 = 6;
const BATTLE_AREA: &[u8] = b"W_BATTLEENTER";
const BATTLE_TIMER: u32 = 0x101;

/// A deviation from the original game: the fight whose timer shows the two keys once the ghosts
/// are dead is noted as running in the world's state, but entering a level clears the timers
/// only. Whoever left during the fight and came back could not start it again and never got the
/// keys. A fight noted as running without its timer is forgotten here, so that this event starts
/// it again (also in a saved game where that has happened already). The ghosts killed and the
/// keys shown or taken before stay so; the level keeps them.
fn tower_event(c: &mut Cpu) {
    let m = c.mem();
    let state = m.ld32(TOWER_STATE);
    if m.ld32(STAGE) == BATTLE_STAGE && m.cstr(arg(c, 0), 16) == BATTLE_AREA {
        let flags = m.ld32(state + TOWER_FLAGS);
        if flags & BATTLE_RUNNING != 0
            && (0..TIMERS).all(|i| m.ld32(state + 12 * i) != BATTLE_TIMER)
        {
            m.st32(state + TOWER_FLAGS, flags & !BATTLE_RUNNING);
        }
    }
    call_original(c, TOWER_EVENT);
}

// --- Timers after loading (docs/ORIGINAL-BUGS.md, 4) -------------------------------------------

/// A level of Dreamertown and of the Tower entered, also by loading a saved game.
const DREAMER_ENTER: u32 = 0x0040_19fb;
const TOWER_ENTER: u32 = 0x0040_1587;
/// The game's flags: a saved game is being loaded.
const GAME_FLAGS: u32 = 0x0056_3c84;
const LOADING: u32 = 0x1_0000;
/// The pointer to Dreamertown's state; where the two states count their timers in use.
const DREAMER_STATE: u32 = 0x0056_7fd8;
const DREAMER_TIMERS_USED: u32 = 0x90;
const TOWER_TIMERS_USED: u32 = 0x7b;
/// What a free timer's three words hold.
const TIMER_FREE: u32 = 0xdead_beef;

/// A deviation from the original game: saving leaves out a world's short timers by writing 0
/// over them (not the mark of a free one) and lowers the count of those in use; after loading
/// the game takes the 0 for a timer that has run out, starts whatever belongs to the timer before
/// it and lowers the count again. Once below zero the count reads as full, and the world starts
/// no timer until a level is entered another way (the Tower's level 2 no longer looked at its
/// torches, so their door stayed shut). Here what saving left out is free and the count is that
/// of the timers there are, before the level starts its own; that also mends a saved game whose
/// count is wrong already.
fn mend_timers(m: Mem, state: u32, used: u32) {
    if m.ld32(GAME_FLAGS) & LOADING == 0 {
        return; // the game clears them itself
    }
    let mut n = 0;
    for t in (0..TIMERS).map(|i| state + 12 * i) {
        match m.ld32(t) {
            0 => (0..3).for_each(|w| m.st32(t + 4 * w, TIMER_FREE)),
            TIMER_FREE => {}
            _ => n += 1,
        }
    }
    m.st8(state + used, n);
}

fn dreamer_enter(c: &mut Cpu) {
    let m = c.mem();
    mend_timers(m, m.ld32(DREAMER_STATE), DREAMER_TIMERS_USED);
    call_original(c, DREAMER_ENTER);
}

fn tower_enter(c: &mut Cpu) {
    let m = c.mem();
    mend_timers(m, m.ld32(TOWER_STATE), TOWER_TIMERS_USED);
    call_original(c, TOWER_ENTER);
}

// --- The charged blow (docs/ORIGINAL-BUGS.md, 19) -----------------------------------------------

/// The game's flags while the hero is played, with no menu, map or talk open.
const HERO_PLAYED: u32 = 0x800;
/// 0 from a blow's start until the game has seen its button let go, then 1.
const BLOW_LET_GO: u32 = 0x0055_9880;
/// How long the button is held, and the charge gathered after that.
const BLOW_HELD: u32 = 0x0059_a464;
const BLOW_CHARGE: u32 = 0x0059_13cc;
/// The buttons down at the last look at the devices (`u16`), and the action's.
const BUTTONS_DOWN: u32 = 0x0080_88c0;
const ACTION: u16 = 0x80;
/// Not 0 while a demo plays, whose buttons do not come from the devices.
const DEMO: u32 = 0x0059_c374;
/// Shows the charge on the weapon (its argument; 0 ends it).
const SHOW_CHARGE: u32 = 0x0040_146a;

/// A deviation from the original game: a blow charges until the game sees its button let go,
/// which it looks for only in the frames the hero is played. Let go while the map or the quest log
/// is open, or before a blow that was asked for a moment too early begins (after a charged one), it
/// is never seen: the hero goes on charging by himself, and the next press starts a new blow
/// without clearing the charge. From then on every plain blow counts as part of a charged one and
/// hits nobody, in every level and after loading as well, until a blow is charged anew. Here a
/// blow whose button is up is let go, before anything is charged. True if a charge must be ended,
/// too (not seen so far).
fn blow_let_go(m: Mem) -> bool {
    if m.ld32(BLOW_LET_GO) != 0
        || m.ld32(GAME_FLAGS) != HERO_PLAYED
        || m.ld16(BUTTONS_DOWN) & ACTION != 0
        || m.ld32(DEMO) != 0
    {
        return false;
    }
    m.st32(BLOW_LET_GO, 1);
    m.st32(BLOW_HELD, 0);
    let charge = m.ld32(BLOW_CHARGE);
    m.st32(BLOW_CHARGE, 0);
    charge != 0
}

/// Install the hooks (the addresses `game.toml` routes through the dispatcher).
pub fn register() {
    load_settings();
    hook(TEXT, text);
    hook(LOAD_LANGUAGE, load_language);
    hook(MENU_OPEN, menu_open);
    hook(PAUSE_VALUE, pause_value);
    hook(PAUSE_CHOSEN, pause_chosen);
    hook(MAIN_VALUE, main_value);
    hook(MAIN_CHOSEN, main_chosen);
    hook(OPTIONS_SETUP, options_setup);
    hook(OPTIONS_FRAME, options_frame);
    hook(OPTIONS_ENTRY, options_entry);
    hook(DRAW_OBJECT, draw_object);
    rc_platform::cursor::set_finish(smooth_pointer);
    hook(DRAW_OT, draw_ot);
    hook(CAMERA, camera);
    hook(SET_TILE_RADIUS, set_tile_radius);
    hook(ASKS_640[0], asks_640_0);
    hook(ASKS_640[1], asks_640_1);
    hook(ASKS_640[2], asks_640_2);
    hook(SHADOW, shadow);
    hook(FADE, fade);
    hook(ASKS_640[3], asks_640_3);
    hook(READ_INPUT, read_input);
    hook(WINDOW_PROC, window_proc);
    hook(PLAY_VIDEO, play_video);
    hook(VIDEO_SKIP, video_skip);
    hook(DRAW_TEXT, draw_text);
    hook(TOWER_EVENT, tower_event);
    hook(DREAMER_ENTER, dreamer_enter);
    hook(TOWER_ENTER, tower_enter);
    hook(crate::controls::CONFIG_PAGE, crate::controls::config_page);
    hook(
        crate::controls::SET_PAD_TABLE,
        crate::controls::set_pad_table,
    );
    hook(crate::fans::FAN, crate::fans::fan);
    hook(crate::race::HERO_TURN, crate::race::hero_turn);
    hook(crate::walls::KEEP_OUT, crate::walls::keep_out);
    hook(crate::walls::FOLLOW, crate::walls::follow);
    hook(crate::steady::PROJECT_ONE, crate::steady::project_one);
    hook(crate::steady::PROJECT_THREE, crate::steady::project_three);
    hook(crate::saves::SAVE_GAME, crate::saves::save_game);
    hook(crate::saves::BOOK_PAGES, crate::saves::book_pages);
    crate::saves::register();
    rc_hle::ddraw::set_picture_fn(video_picture);
    rc_hle::ddraw::set_overlay_fn(crate::controls::overlay);
    rc_hle::set_cursor_map(screen_to_game);
    for (f, w) in WORLD.iter().zip(WORLD_FNS) {
        hook(*f, w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gradient_fades_to_the_sides() {
        // A Gouraud quad over the left part of the middle 640 pixels, a margin of 106.
        let offsets = [0x10u32, 0x18, 0x20, 0x28];
        let quad = |corners: [(i16, i16, u8); 4]| {
            let mut b = vec![0u8; PRIM_SIZE as usize];
            b[0xf] = 0x38;
            for (&o, (x, y, c)) in offsets.iter().zip(corners) {
                let o = o as usize;
                b[o - 4..o - 1].copy_from_slice(&[c; 3]);
                b[o..o + 2].copy_from_slice(&x.to_le_bytes());
                b[o + 2..o + 4].copy_from_slice(&y.to_le_bytes());
            }
            b
        };
        let middle = quad([(106, 0, 28), (676, 0, 27), (106, 240, 16), (676, 240, 15)]);
        let left = quad([(0, 0, 0), (106, 0, 28), (0, 240, 0), (106, 240, 16)]);
        assert_eq!(fading_sides(&middle, &offsets, 106, 640), [left]);
        let middle = quad([(676, 0, 27), (746, 0, 28), (676, 240, 15), (746, 240, 16)]);
        let right = quad([(746, 0, 28), (852, 0, 0), (746, 240, 16), (852, 240, 0)]);
        assert_eq!(fading_sides(&middle, &offsets, 106, 640), [right]);
        assert!(fading_sides(&middle, &offsets, 0, 640).is_empty());
    }

    #[test]
    fn texts_in_every_language() {
        for (k, t) in TEXTS {
            for (lang, s) in t.iter().enumerate() {
                assert_eq!(text_for(k.as_bytes(), lang as u32), Some(*s));
                assert!(!ansi(s).contains(&b'?'), "{s} in Windows-1252");
                assert!(ansi(s).len() < STR_TEXT_SIZE as usize, "{s} fits");
            }
        }
        for l in LANGUAGES {
            assert!(!ansi(l).contains(&b'?'), "{l} in Windows-1252");
        }
        let keys: usize = TEXTS.iter().map(|(k, _)| k.len() + 1).sum();
        assert!(keys <= STR_KEYS_SIZE as usize);
        assert_eq!(text_for(b"RC_GRAPHICS", 9), Some("Configure graphics"));
        assert_eq!(text_for(b"OPT_OPTIONS", 0), None);
    }

    #[test]
    fn packet_vertices() {
        // Gouraud line, textured quad, Gouraud textured quad and triangle, Gouraud quad.
        assert_eq!(vertex_offsets(0x52), [0x10, 0x18]);
        assert_eq!(vertex_offsets(0x2f), [0x10, 0x18, 0x20, 0x28]);
        assert_eq!(vertex_offsets(0x3c), [0x10, 0x1c, 0x28, 0x34]);
        assert_eq!(vertex_offsets(0x34), [0x10, 0x1c, 0x28]);
        assert_eq!(vertex_offsets(0x38), [0x10, 0x18, 0x20, 0x28]);
        assert_eq!(vertex_offsets(0x20), [0x10, 0x14, 0x18]);
        // Rectangles: their corner; the game's own packets (0x80): none.
        assert_eq!(vertex_offsets(0x65), [0x10]);
        assert!(vertex_offsets(0x80).is_empty());
        assert!(vertex_offsets(0x4a).is_empty());
    }

    #[test]
    fn entries_around_ours() {
        // Resume, ours to save, the options, the input devices, our pages, the rest.
        assert_eq!(entry(0), Entry::Game(0));
        assert_eq!(entry(2), Entry::Game(1));
        assert_eq!(entry(OUR_INDEX), Entry::Ours(Page::Graphics));
        assert_eq!(entry(OUR_INDEX + 1), Entry::Ours(Page::Refine));
        assert_eq!(entry(OUR_INDEX + 2), Entry::Ours(Page::Info));
        assert_eq!(entry(OUR_INDEX + 3), Entry::Game(3));
        assert_eq!(our_index(3), OUR_INDEX + 3);
        assert_eq!(our_index(2), 3);
        assert_eq!(entry(SAVE_INDEX), Entry::Save);
        for i in 0..5 {
            assert_eq!(entry(our_index(i)), Entry::Game(i));
        }
    }
}
