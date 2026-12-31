# Research

Findings with their sources. Open questions are marked **(open)**.

## The game

*TechnoMage – Die Rückkehr der Ewigkeit* (English: *TechnoMage: Return of Eternity*), action role-playing game by
Sunflowers, released in Germany on 2000-11-24, in PAL regions only (no North American release found). Eight
worlds: Dreamertown, Steamertown, The Hive, the fairy forest, the Canyon, the Tower, the Volcano, the Ruins.

## Versions and patches

- German retail CD: `DATA.TAG` `Version=1.00.000`, mastered 2000-11-07, SecuROM 4.10.00.0054
  ([redump 7367](http://redump.org/disc/7367/)).
- Patch **1.02** (German), on the official site by 2001-01-28
  ([page](https://web.archive.org/web/20010128001100/http://www.technomage.de:80/german/downloads/patch.html)):
  smaller polygon gaps, secondary graphics cards in the setup tool, 7 MB less memory, no needless CD access on
  level change, movies from the hard disk on a full install, quest and crash fixes. Not archived.
- Patch **1.04** (German), 2001-03-23
  ([page](https://web.archive.org/web/20010406082413/http://www.technomage.de:80/german/downloads/patch2.html)):
  a state bug (vanishing items, wrong dialogue, doors), many level data fixes, the checker `TM_Diagnostic.exe`;
  old saves are converted (back to the start of the current world). On archive.org: item `TechnoMageRoE`.
  The patch is a RAR SFX (RAR 2.0 method, solid) with an InstallShield 5 setup and the changed files:
  `TechnoMage.exe`, `TM_Diagnostic.exe`, `TM_Setup.exe`, `DATA.OVL`, `resource.cmp`, 23 `Lev/*.cmp`,
  `Sfx/HBoss.SBK`, `History.txt`.
- **The hidden copy protection** of 1.00 and 1.02 (2026-12-12; what it does in the game: ORIGINAL-BUGS.md, 21). 1.04 has
  no trace of its code. `DATA.OVL` is the version's own wrapped executable, XORed with a 32-bit word that turns by a bit a
  byte: decoded, the German file (1.02's, 1.04 left it) and the English one (1.00's) have exactly the checksums the
  diagnosis program lists for those executables. Read was what SecuROM leaves plain in them (UPX's data but for its end).
  `resource.cmp` is an archive as the levels' (a directory of 32-byte entries, the data from `0x800`) of eleven `.DAT`,
  encrypted alike, each with a key of its own: the lists of files, sizes and checksums. The `Lev/*.LVL` are five small
  Windows programs, each there twice. A world's start (in 1.02 Steamertown's, `0x499c3d`) calls the checksums (`0x40f790`),
  then one of five checks by `(day of the week + a number of the world's + 3) mod 5` (`0x40f9d0`): the game hands a list
  to the `.LVL` through shared memory, starts it and expects an answer made from a random number. A failure is a byte
  of the world's (Steamertown `0x545a50`), asked where the puzzle is (the wheel at `0x49f312`). Checked with the German
  1.00's cabinet: `DATA.OVL` decoded is its `Technomage.EXE` to the byte, the ten `.LVL`, ten sizes and ten `HEADER.LEV`
  (a `.LVL` inside a level's `.cmp`) are as listed. 1.04's `.cmp` have no `HEADER.LEV`; the English CD has neither
  `.LVL` nor `resource.cmp`, only `DATA.OVL`.
- **`TM_Diagnostic.exe`**: three lists (1.00, 1.02, 1.04) of 163 files with size and CRC-32, one of 82 on the CD. Our
  German files match 1.04's but for the executable (the list has the wrapped one) and `HBoss.SBK` (known, "Media").
- No English patch: the English download page (2001-04-27) offered only the German 1.02.
- **The SCREENFUN 03/2004 cover CD is version 1.04.** Its `TechnoMage.exe` has the same link time as the patch's
  (2001-03-19 18:43:50), and every level and data file the patch carries is byte-identical to the cover CD's
  (patch 1.04's `Sfx/HBoss.SBK` matches the MD5 the cover CD's cabinet records: see "Media" below). The patch's executable is the same
  build wrapped in SecuROM (sections `.cms_t`, `.cms_d` after UPX's); the cover CD's has no SecuROM. So no patch is
  applied for German, and the copy protection is gone.
- English CD (`TECHNOMAGE.mdf` SHA-256 `178a16bf…`): `Technomage.EXE` 885 379 bytes, linked 2001-04-25, a later
  build than the German 1.04. Like patch 1.04's executable it is **UPX inside SecuROM**: sections `UPX0`, `UPX1`,
  `UPX2`, then `.cms_t` and `.cms_d`, the entry point in `.cms_t`. Comparing patch 1.04's wrapped executable with
  the cover CD's plain one (the same build) shows what SecuROM changes: the UPX pack header is gone and the last
  12 KiB of `UPX1` (file offsets `0x89400`–`0x8c3fe`, the end of the compressed data and UPX's loader) differ, so
  they are encrypted. For German this does not matter (the cover CD's executable is plain); the English one
  cannot be restored without undoing SecuROM's encryption, which this project does not do (decision log).
- **The English data run on the German cover CD's executable.** The 1.04 executable reads `TECHMAGE.CFG`;
  `LANGUAGE = 1` (the English CD ships that file) selects English (`ENG`, `GER` and the texts of `Txt/Eng`). Run
  with the English CD's files and the cover CD's `TechnoMage.exe`, a new game starts in English with English
  dialogue (checked 2026-11-23). So the English variant takes its executable from the cover CD (a supplement).
- **French, Italian and Spanish run the same way** (checked 2026-11-27): their CDs were mastered like the English
  one (InstallShield 5, `DATA.TAG`, `Txt/<lang>`, `Spc/` in the language; French and Italian 2001-05-02), each
  `Technomage.EXE` is 885 379 bytes of UPX inside SecuROM, and each ships `TECHMAGE.CFG` with `LANGUAGE = 2`
  (`FRA`), `3` (`ITA`) or `4` (`SPA`). With the cover CD's executable a new game starts in the language with its
  dialogue. Their `TM_Setup.exe` and `TM_Diagnostic.exe` differ per language, which is how the converter tells
  them apart (their `binkw32.dll` and `Mss32.dll` are the German ones).
- **The Spanish CD is packed**: a tar split into two parts holding a single 7z (LZMA2 with a 16 MiB dictionary,
  one solid folder of five files, the header LZMA-compressed), which holds the ISO. archive.org's "view contents"
  does not open the tar parts, so the image cannot be fetched on its own; the 7z must be decoded from its start
  up to the end of the ISO (731 MB of output, about 40 s natively). `rc-media`'s `packed` reader joins the
  parts, finds the 7z in the tar and the largest CD image in the 7z, and keeps that window of the output.
- Other settings `TECHMAGE.CFG` knows: `SCREENSHOTS`, `HIGH-PRIORITY`, `GSM-SCALE`, `ZBUFFER`, `WINDOWED`,
  `RECORD-PATH`, `LO-RES`, `MOVIE-PATH`, `GORE`, `MOVIES`, `PROFILER`, `STAGE`, `LEVEL`, `SOUND`.

### Every language in one package (2026-12-11)

- **What the five releases share.** Compared file by file (MD5) after unpacking, 178 files are the same in all
  five: the executable they run (the cover CD's), the levels (`Lev/`, `Rul/`), the sound banks, the music, the
  low-resolution graphics and 15 of the 16 videos. Per language differ: the speech (`Spc/*.PCK`, all eight), the
  texts (`Txt/<GER|ENG|FRA|ITA|SPA>/`, each in its own folder), `TECHMAGE.CFG` (none on the cover CD), and the load
  and save menu's picture `Gfx/Hi/LSM.TPL` (English and French alike; Italian, Spanish and German each their own).
  The German cover CD's 33 other `Gfx/Hi` pictures (the levels', the key caps, the main menu's, the quest log's)
  differ from the international releases', which are identical among themselves, and so does its `Mov/Cut1.BIK`:
  not only another sound track but another cut (855 of 869 video frames differ), so its picture cannot be shared.
  The cover CD alone has three more level files (`Ruins_IB`, `Ruins_InB`) and 11 `Lev/*.lvl` that no level uses
  (the English data run without them on the same executable), and its `HBoss.SBK` is the retail CD 1.00's (taken
  for the damaged one, above); the English CD's is the one the cover CD's cabinet records.
- **So a package of every language** is the English release whole and, per other language, its speech, texts and
  differing pictures (and German's `Cut1.BIK`): about 1.4 GiB instead of 0.9 GiB for one language and 4.3 GiB for
  five (German 160 MiB more, with only four of its pictures, below; French, Italian and Spanish 140 MiB each). `game.toml`'s `[multilang]` lists those
  files; the media are pinned by their SHA-256, so the list holds for every copy.
- **Where the language is used.** `TECHMAGE.CFG` sets the language (the index at `0x59de18`), then one function
  (`0x44c6c0`, behind the thunk `0x401c44`, called once from `0x44fdc8`) loads what the game keeps of it: the global
  texts (`TXT\<GER…>\GLOBALS.DLG`; the folder names are pointers at `0x56217c` by the language), the key caps
  (`GFX\HI\KEY_<name>.TPL`, the names at `0x5621b4`: `GERMAN` for German, `ENGLISH` for all others), the load and
  save menu's and the quest log's pictures; the pictures go into fixed buffers and can be loaded again. The texts:
  the global ones at `0x59c62c` (memory), `0x59c628` (pointers to the keys, the text after each), `0x59c630` (count),
  loaded by `0x417ad0` (behind `0x402216`) from an open file, never freed; the world's at `0x59c620`, `0x59c61c`,
  `0x59c624`, loaded by `0x417bc0` (behind `0x401366`) as a world loads (`0x44c8e0`: `TXT\<lang>\<world>.DLG`,
  the world's name a pointer at `0x562158`) and freed with the world (`0x417740` behind `0x401d61`). The lookup
  (`0x418210`) takes the world's first, then the global ones; menus and dialogues look their keys up when shown, so
  new tables show at once. The options panel's set-up (`0x460480`) looks its labels and title up once per level; it
  only looks up (fonts, texts) and may run again. The speech: a line opens the world's `SPC\<world>.PCK` anew
  (`0x51b970`), its directory read again only when the world's name differs from the one kept at `0x7957f0`. The
  game's `fopen` is behind `0x4024ff`, `fclose` at `0x53d345`.
- **Changing the language while playing** (the options panel's language): the language set, `0x401c44` called
  again, the world's texts loaded again with the game's own functions (the old memory is left: a dialogue open
  meanwhile may still point into it), the kept speech world cleared.
- **Texts the game keeps** (2026-12-11; after a change only some strings had followed). A scan of all guest memory
  after a change for dwords equal to an old text's address found 97, all in the executable's data but two: the
  quick slots' item names (`QUICK_*`, from `0x55bd34`, 12 bytes apart), the input page's labels (`KFG_*` in its
  entries, `KFG_MWHEEL`, `KFG_FORCE_FEEDBACK`), the options panel's (`OPT_*VOL`, `OPT_GAMMA`) and title, the
  character values (`STAT_*`), the map's legend (`DT_MAPICON_*` from `0x59e068`), the quest log's title and its
  empty line (`0x5a8234`), the speaker's name (`GL_MELVIN`), the pause menu's open lines (`0x59e1f4`), `OPT_PAUSE`;
  in the heap only the gold's name of a message (`KEY_GOLD`). After a change every aligned dword of the data
  (`0x556000` to the image's end) equal to an old text's start is set to the same key's new text.
- **The fonts** (2026-12-11; started in German and changed to French, the accented letters were missing). The
  start menu's font (`STARTMENU`) comes from `GFX\HI\TM_SM.TPL`, read once at the start, the dialogue font
  (`DIALOGFONT`, also the menus') from the world's picture (`GFX\HI\<world>.TPL`), which stays loaded until the
  next world. The German cover CD's have 70 and 84 glyphs, of the accented letters only `ÄÖÜßäöü`; the
  international CDs' 114 and 128, `¡¿` and every accented letter of the five languages, the German ones too. So
  the package of every language takes the international pictures for German as well (German keeps its key caps,
  load and save menu and quest log): German looks the same with them (the main menu, dialogues, the character
  menu, the map, both with and without smooth fonts), and a change of language keeps every letter.
- **The pictures' descriptions and their textures** (2026-12-12; the first account, of 2026-12-11, was wrong). The
  loaders of the key caps, the load and save menu and the quest log read two things: the pictures (into fixed buffers)
  and, into `0x14fa780` to `0x14fc550`, where each sprite and letter lies in them. A level changes nothing of the second.
  But the textures are made from the buffers only once a level has loaded (`0x4019dd`, called at `0x45106a`: frees all
  pages and makes them anew). Loaded again while playing without that, one language's places were drawn from the other's
  picture. Keeping the old descriptions instead, as first done, mixed them the other way round: the quest log lacked
  `ê` and `à` after German, dialogues the key caps, or showed a piece of a level's picture there. Now the textures are
  made anew after a change of language.
- **The game's pool** (2026-12-12). Texts, level geometry and some pictures get their memory from a pool of 1,075,200
  bytes at `0x984360` (`0x53c130` takes, `0x53c320` gives back, the header at `0x598b20`). The largest levels leave about
  300 KB. A change of language took 60 to 75 KB and gave nothing back: after about four in the largest level, nine in the
  first room, nothing found room any more, neither texts (pointers kept the language before) nor the next level
  (Dreamertown all green, its fog's colour). The old texts are given back first now; 140 changes leave the pool as it was.
- **Where pointers to texts are** (2026-12-12): only in the variables up to `0x5a8238` and at `0x14df9c0`. What a scan
  found in the buffers of pictures were pixels that look like one, and they were changed along; they are left out now. A
  dialogue points into the middle of its text, but no menu opens over one.

## Media

- `2004-03.BIN`: raw MODE2/2352 (user data at offset 24), ISO 9660, volume `TECHNOMAGE`, created 2004-01-29.
  archive.org md5 `d14c2fbcb016725ac17ad7e45f05b06b`. Redump 38144 lists a different md5 (likely another write
  offset; not relevant, the archive.org file is pinned).
- Its setup: InstallShield 7 (`data1.hdr` version field `0x01007000`: major 7), `setup.inx`, `engine32.cab`,
  `data1.cab` 267 674, `data2.cab` 173 003 611. Version 7 keeps version 6's layout: the reader extracts every file
  and checks its MD5, except 20 `Sfx/*.SBK`.
- **The archived image is damaged there.** The EDC of every sector was checked: 1 608 of the 359 361 sectors fail
  (sectors 332 689–346 317, all inside `DATA2.CAB`, mostly in pairs every 22 sectors; some have a damaged
  subheader that marks them Form 2). Each has 30–76 bad P and 39–48 bad Q codewords, far beyond what the
  sector's ECC can correct. The damaged range holds exactly the 20 sound banks `CMine.SBK` … `Steamer.SBK`
  (file indices 154–173). Everything else on the disc (the other cabinet files, `Mov/`, `Mus/`, `Spc/`) is
  intact.
- **Where the 20 sound banks come from instead.** Sound banks are language-neutral: all 29 `Sfx/*.SBK` of the
  English CD match the MD5s the German cabinet records. The German retail CD 1.00 (archive.org item
  `technomage-die-rueckkehr-der-ewigkeit-sunflowers-2000`, `TechnoMage.bin` 819 039 312 bytes and a cooked
  `TechnoMage.iso` 713 177 088 bytes) holds 28 of them byte-identical; only `HBoss.SBK` differs, which patch 1.04
  changed. archive.org's "view contents" serves the ISO's files one by one, also through `/cors/` with CORS
  headers (checked 2026-11-23): `…/TechnoMage.iso/data1.hdr` (25 875 bytes) and `…/TechnoMage.iso/data1.cab`
  (167 969 179 bytes, InstallShield 5, `DATA.TAG` `Version=1.00.000`) are all that is needed, 167 MB instead of
  two more CD images. Patch 1.04's `HBoss.SBK` matches the German cabinet's MD5, but the patch is a RAR SFX (RAR
  2.0 method, solid), from which archive.org serves no single files: **decided** to take `HBoss.SBK` from 1.00
  (decision log). The sound bank of the Hive's boss is therefore 1.00's in the German build.
- Other TechnoMage items on archive.org (search 2026-11-23, again 2026-11-27): `technomage` (German,
  `TECHNOMAGE.zip` holding the same 1.00 image as a `.bin`), `tecnomage` (Italian), `technomage_pc-fr` (French),
  `Videogame_hgftssa` (Spanish) — the three now variants (TARGETS.md) —, `TechnoMageRoE` (an English repack `Technomage_Setup.exe`, 520 MB, packed with Petite: contents
  **(open)**, and the German patch 1.04), `isbn_9785699398751` (Russian), `24_20240222` (soundtrack MP3s), the
  PlayStation version, magazine CDs with demos (PC Action 03, 05, 06/2001, Game On! 06/2001), and the scene
  and patch collections.
- **Dutch** (checked 2026-12-11): the Dutch release is the PlayStation version only (SLES-03245; raw
  MODE2/2352). The PlayStation versions keep the PC's texts: the Italian one's (SLES-03243, archive.org)
  `TXT/ITA/*.DLG` are byte-identical to the Italian PC CD's, and the Dutch disc's `TXT/NL/*.DLG` (Windows-1252)
  have exactly the English PC files' keys, in the PC's format. `NL` is the PC executable's sixth language
  (`0x56217c`, index 5; its key caps `KEY_ENGLISH`): they run as `Txt/NL/` with `LANGUAGE = 5` (checked: the first
  room's dialogue in Dutch, with the PC's key caps). Its pictures are the PlayStation's own (`GFX/*.TPL`, a tenth of
  the PC's high-resolution ones): the Dutch package keeps the English release's.
- **Czech** (checked 2026-12-12): an unofficial translation (TARGETS.md, `fan-cs`) of `Txt/Eng/*.DLG`, in an
  installer of bzip2 streams (a picture, then the nine files in alphabetical order without regard to case; notes and
  terms in a zlib stream). Its author names two faults in the notes: letters oddly far apart in places, and in the
  Volcano "signs that have nothing to do with the text". Both are reproduced and explained:
  - `Vulcano.dlg` was saved as UTF-8, the others as Windows-1252. The game reads bytes: each no-break space (88 of
    them) is drawn as "Â" and a gap, each dash (2) as three signs.
  - The other files have no-break spaces (0xA0, and 0xFF, MS-DOS's), typographic dashes and quotes, which the
    game's fonts lack or draw at another width.
  - The head of a text file (the size of what follows, then the number of keys) was never updated: they are the
    English files'. The game reads by them; `globals.dlg` is 3 bytes longer than its head says, so its last text
    lost its end.
  - `Canyon.dlg` lacks `TM_BROKENDOOR`; `OPT_OFF` reads "VypnutoOff"; the labels of walking with the mouse and of
    the wheel run into their neighbours. Two texts of the Canyon are still English.
  Speakers, keys and control signs (`§`, `%GL_…`) are the English files' otherwise. `games/technomage/src/czech.rs`
  puts this right in memory (`rc_runtime::vfs::set_filter`, for files opened to read while Czech is chosen).
- **The speech, PlayStation and PC.** The PC's `Spc/<world>.PCK`: a count (u32), per line 40 bytes (the name, NUL,
  `WAV`; its offset from the end of this directory and its length), then the lines, each a WAV file (IMA ADPCM,
  22 050 Hz mono, blocks of 512 bytes) with every byte XORed with `0xAA` plus its position, which the game undoes
  before it hands the file to Miles (`0x51b970`, the loop after reading a line). The PlayStation's
  `XA/<world>.CUE` has the same lines by the same names (`<key>`, NUL, `XA`), each with its channel (byte 31),
  first sector and span in `XA/<world>.XA`: 32 channels interleaved sector by sector, Form 2, XA ADPCM of 4 bits at
  18 900 Hz mono; a line is its channel's sectors in its span up to the one marking the record's end. The Dutch
  lines are a little shorter than the English ones (54 s against 63 s for Glacnore's first). Converted, they are
  IMA ADPCM at 18 900 Hz: Dreamer's file 16.0 MB against the English 19.2 MB.
- **The CHD** archive.org serves with CORS (item `twisted-metal-4-usa`, "PSX CHD ROMS T"; its other copies, in the
  redump collections, need a login): MAME's version 5, hunks of 8 frames (2 448 bytes: sector and subcode),
  compressed with `cdlz` (LZMA, lc 3 lp 0 pb 2, no header, no end marker), `cdzl` (deflate) or `cdfl` (FLAC, none
  in this disc), the map Huffman-coded (`rc_media::chd`).
- The CD folders `Mov/` (17 Bink files), `Mus/` (≈70 WAV), `Spc/` (8 `.PCK`, one per world) are not installed;
  the game reads them from the CD (`MOV\%s.BIK`, `MUS\%s.WAV`, `SPC\%s.PCK`).
- `Disc.rar` (English): RAR 4 format, not solid, holds an Alcohol image (`TECHNOMAGE.mdf` raw MODE1/2352,
  `TECHNOMAGE.mds`, `CHECKSUM.md5`). archive.org serves each member on its own ("view contents"):
  `https://archive.org/download/TechnoMage_Return_of_Eternity_Europe/Disc.rar/TECHNOMAGE.mdf` redirects to
  `view_archive.php?archive=…&file=TECHNOMAGE.mdf`; through `/cors/` the answer carries
  `Access-Control-Allow-Origin` (checked 2026-11-22). The body is unpacked on the fly (no `Content-Length`, no
  Range), so the page streams it. No RAR reader is needed.
  The disc inside: InstallShield 5 (`DATA1.HDR`, `DATA1.CAB` 167 505 706; already read by `rc-media`), `DIRECTX\`,
  `MOV\`, `MUS\`, `SPC\` (English speech).
- archive.org CORS: `/download/` redirects to a data node without CORS headers; `/cors/<item>/<file>` answers
  200 with `Access-Control-Allow-Origin`, preflight allows `Range`, but the response ignores it (full body).

## The executable

- UPX 1.07 (`$Id: UPX 1.07` string, `UPX!` block: version 12, format 9 = win32/pe, method 5 = NRV2D_LE32
  **(to confirm)**). `upx -d` 4.2.4 restores it.
- Restored: linker 6.0 (MSVC 6), static CRT, sections `.text` (0x152998), `_GMCODE` (0x1abf), `.rdata`, `.data`
  (0x3a000 in the file, a virtual extent to `0x014fe000`), `.idata`, `_GMDATA` (0xb08e), `.reloc` (0x26778).
- `_GMCODE`/`_GMDATA`: a library linked into its own sections **(open)**.
- Imports: kernel32 81, user32 32, gdi32 2 (`GetDeviceGammaRamp`, `SetDeviceGammaRamp`), ole32 3
  (`CoInitialize`, `CoCreateInstance`, `CoUninitialize`), winmm 1 (`timeGetTime`), mss32 45, binkw32 10.
- DirectX: `ddraw.dll` and `dinput.dll` by `LoadLibraryA`; error strings for DirectDraw and Direct3D (immediate
  mode, execute buffers included: the D3DERR table of the SDK), "You need DirectX Version >= 7.0". The GUIDs of
  every DirectX 7 interface are present (the SDK's GUID library). The interface level is Direct3D 7: the HLE
  answers only `IDirect3D7` from DirectDraw 7 and gives `IDirect3DDevice7`, and the game plays through on them
  (2026-11-30).
- Fog: strings `F_FOGPATCH`, `F_FOGPATCH2`, `F_FOGPATCH_N`, `FFOGPATCH` (level data names) **(open)**.
- CD check: `GetLogicalDrives`, `GetDriveTypeA`, `GetVolumeInformationA` are imported; the readme's FAQ has
  "Die TechnoMage CD-ROM befindet sich nicht im Laufwerk". The volume label is `TECHNOMAGE` on both CDs.
  Exact check **(open)**.
- Settings: `TechnoMage.ini` (binary, magic `M.K.`, holds the Miles provider name "DirectSound3D 7+ Software -
  Pan and Volume"), written by `TM_Setup.exe`. `TECHMAGE.CFG`, `MUSIC.CFG`. Debug paths `C:\TM_RECORD\TM`,
  `C:\TECHMAGE.REC`, `c:\error.log`.
- Threads: `CreateSemaphoreA`, `CreateMutexA`, `SetThreadPriority`, but no `CreateThread` import: threads may come
  from the CRT's `_beginthread` (static) or from Miles/Bink **(open)**.

- The restored image's `.reloc` section is empty (zeros), so discovery has no list of pointers and takes every
  aligned dword of the data that points into code as a candidate (text too: "MAH" is `0x48414d`).
- **The worlds' script handlers**: a table of three functions a world at `0x558d34 + 12 * world` (worlds from 1),
  called with an object's or a trigger's name; the second is called for what the hero uses (doors, switches,
  people; from `0x4086da` and `0x4090b2`), the third from `0x409134`. Steamertown's second (`0x4cd590`, behind the
  thunk `0x4019b5`) was missing from the lifted code until 2026-12-06 (decision log, #7).
- **Changing levels**: `0x450da0` (world, stage, entry, variant; behind the thunk `0x40257c`; -1 keeps a value).
- **Sounds**: the game keeps the time of its one-shot sounds itself (a length in the bank's entry, rounded up) and
  ends them when it is over; it sets a 3D sample's loop count only for sounds that loop, so
  `AIL_set_3D_sample_info` must set it back to one.

## Data formats (only as far as the HLE needs them)

`.TPL` graphics, `.cmp` levels/maps, `.LVL`, `.RUL`, `.SBK` sound banks, `.PCK` speech, `.dlg` dialogue text,
`default.pal`: all read by the game's own code (`.LVL`, `DATA.OVL` and `resource.cmp` by no code of 1.04's: what is
left of the older versions' copy protection); nothing to implement unless a
format needs a host service **(open)**.

## The pause menu, the options panel and the texts (for the project's patches)

- **Menus.** One menu engine draws the pause menu, the main menu and the load/save book. A menu is a table of
  16-byte entries (key of the text, type and flags, value, maximum) that ends with a NULL key, at most 16 entries;
  opening it (the function behind the thunk at `0x401393`, table first) looks every key up in the string table and
  asks an optional value-text callback for each entry. When an entry is chosen the engine calls the menu's second
  callback with the entry's index; an action entry closes the menu first. Both callbacks work by index.
- **The pause menu** is the table at `0x563ee8`: resume, options, input devices, the logo animation and back to
  the main menu; its callbacks are `0x450a60` (the animation's name as value text) and `0x450b80` (options sets
  bit 1 of the pause state `0x563c84`, input devices bit 2, the animation plays, back ends the level). After the
  end entry follow a debug line and two cheat entries (invulnerability, start in level) that a developer flag puts
  in by writing the end entry's key. The game reads some of the table's values by absolute address (the
  animation's choice), so entries cannot be moved in place. The developer flag is the dword at `0x59cc24`, read
  only by the pause menu's setup: set, the end entry's key becomes the debug line's (`0x59de40`) and the entries
  follow (entry 6: the cheat mode, `OPT_CHEAT_NONE`/`INV`/`GOD`, mortal, invincible, god, kept at `0x59cb00`
  and set by the value callback `0x450a60` (index, value); entry 7: a start in one of 37 levels of all worlds,
  each at its start, their names and world/stage at `0x563c90`, 8 bytes each, started by the chosen callback
  `0x450b80` with the entry's value). We leave the flag off and show both on our developer page, calling those
  callbacks.
- **Items at run time**: the item table `0x558f30` has 12 bytes an entry, its name first and the count at +8, in
  the order of a saved game's counts; the rucksack grid is at `0x97f7a0` (27 × i16). Loading adds each item
  through `0x40130c` (cdecl: the entry, the count; it puts the item into its ring or the rucksack and shows the
  hints) and then sets the count; the developer page's "full equipment" does the same.
- **The main menu** is the table at `0x580680` (new game, load, `OPT_QUIT_GAME` "back to Windows"), its callbacks
  `0x524530` and `0x5245b0` (the entry's index); opened by `0x401393` with its top at 775 thousandths of the screen. The
  flags at `0x59de34` are 0 in it. Left alone it starts a demo when the counter `0x7fd564` runs out (from `0x7260`).
- **The end of a video**: `0x53c8d0` plays one and asks a callback (`0x454cd0`) after each of its frames, fifteen a
  second: the buttons pressed, the keyboard's and gamepad's from DirectInput (buffered), the mouse's from the window's
  messages, which only set and clear "down" (`0xf0adfc`): a click over between two frames was never seen. Now the
  clicks are counted (`patches::video_skip`).
- **The options panel** is not a menu of that engine but its own panel with 36-byte entries at `0x564c80` (sound,
  music and speech volume, gamma): position, label offset, a type (1: label, number and slider; other types draw
  nothing), flags (+0xe; bit 0: the up and down keys stop at it), value (+0x10) and maximum (+0x12, which the left
  and right keys keep to), a callback on change, the label text and a 4-byte number buffer. It is
  set up once per level (behind the thunk at `0x4025f9`) and drawn in every frame of the pause (`0x4011b8`),
  sliding in while bit 1 of the pause state is set; entries are drawn by `0x460a30`. Its title is the text of
  `OPT_OPTIONS` (pointer at `0x59fb80`). Escape in the panel resumes the game.
- **Texts** come from `Txt/<language>/GLOBALS.DLG` (and one file per world): a header (size, count) and pairs of
  NUL-terminated key and text in Windows-1252. The lookup by key is behind the thunk at `0x402252`. The language
  is the index at `0x59de18` into `GER`, `ENG`, `FRA`, `ITA`, `SPA`, `NL`. Text is drawn by `0x4010d7` (font,
  text, x, y, size, colour, …, flags whose low bits align it: 0 from x on, 1 ending at x).
- **Fonts.** A font (the dialogue font `DIALOGFONT`, the status font `STATUS`; the menus and the options panel
  use the dialogue font, pointer at `0x59e2a0`) is a name (16 bytes), the line height at `+0x13`, the glyph count
  at `+0x14`, then pointers to a table from character (Windows-1252) to glyph (256 bytes; glyph 0 is the space
  and every character the font lacks) and to five byte arrays per glyph: x, y, width, height on its texture page
  and a vertical offset. The fonts follow one another in memory. The glyphs lie packed on 256×256 pages shared
  with other sprites, cut to their ink: grey levels smoothed against black, alpha only 0 or 255 (a narrow glyph's
  rectangle is ink all over). The dialogue font looks like Verdana, the status font like its bold with a black
  rim. Text is drawn glyph by glyph as 2D quads, one texel a pixel; at native resolution such a quad's last
  pixels reach up to a pixel past its rectangle (below, also into an opaque band under the glyphs), harmless only
  while each game pixel is sampled at its texel's centre. The menus' font shares its page with the saved games'
  book: a strip of the paper lies right under its lowest letters (V, T, 4), which the smooth fonts' clearing of a
  texel around each glyph cut (2026-12-12: black dashes in the book, at each of the strip's copies); only what is
  transparent or another glyph's is cleared now. Such a quad's rectangle on its page ends a fifth of a texel past
  its piece (224.2 for 224): rounded to whole texels for what is drawn texel for pixel (`mark_texel_for_pixel`).
- **Thunks.** The executable was linked incrementally: most calls go to a jump thunk near `0x401000`, and the code
  map merges a thunk with its target into one function entered at the thunk. Hooks therefore name the thunk's
  address (`[binary.patch]` refuses an address that is not a function entry).

- **Resolution.** The game's screen size is data (`0x55b7bc`/`0x55b7c0`, 640×480; 320×240 with a developer flag);
  the graphics start (`0x52e0f0`) takes it with the depth, and the device's viewport is copied to `0xf5b318`
  (width and height at `0xf5b320`/`0xf5b324`, which the menus lay out on in thousandths). The projection's centre
  is half of it, its scale fixed in pixels (`0x14fc7a8` and on); Bink videos are centred in 640×480 (`0x53c9e3`).
  Run at 1024×768 (set before the start), the camera shows more of the level, the videos sit top left and the
  fonts and HUD keep their pixel size. The HLE offers 640×480, 800×600 and 1024×768; another size ends the start
  with a DirectX error.
- **2D with Direct3D.** The dialog windows (frames, text, portraits) and other panels are Direct3D triangles drawn
  pre-transformed, axis-aligned, one texel to one screen pixel (some 1.005 to 1.013); the game locks the whole
  back buffer several times a frame for its other 2D work, never `Blt`s to it. At native resolution such triangles
  are sampled at the centre of the screen pixel each drawn pixel belongs to (`Vertex::exact`), else texel edges
  show as lines and the colour key (cyan) bleeds in.
- **Whole-pixel vertices.** The 3D renderer's batches (flushed at `0x531851`/`0x531ef5` from a buffer at
  `0x8055a0`, FVF `0x144`) take their screen positions from 16-bit integers (`0x5320f0` and on): every vertex
  lies on a whole pixel. Meshes that meet do not quite (a wall's black base and the floor's, a pixel apart): at
  640×480 the gap hits a pixel centre now and then, at native resolution it is a line through which what lies
  behind shows. The renderer then draws a rim half a screen pixel wide around every opaque triangle that writes
  depth, its depth pushed back, so it only fills such gaps. And with pixel centres on whole coordinates, what is
  drawn from 0 on starts half a screen pixel into the larger picture: its first column and row are copied from
  the next.
- **Where the fractions go** (2026-12-19, issue #12). Everything in 3D is projected by two functions, the PlayStation's
  `RTPS` and `RTPT` in C: `0x53bb70` (one point) and `0x53bcf0` (three). The points (pointers at `0x14fc688`, `0x14fc690`,
  `0x14fc68c`) times the matrix (`0x14fc67c`, 4096 is one) plus the translation (`0x14fc754` and on), times twice the
  scale (`0x14fc7a8`) by the distance, plus the centre; the division cuts the fraction off and the result is stored
  as 16 bits (pointers at `0x14fc660`, `0x14fc658`, `0x14fc65c`). Every corner of a level's polygons is one of these
  results, unchanged (counted: all of some 20,000 in three worlds); people's sprites, their shadows and the hero's cape are made
  of offsets from one: the first point projected in `0x45a820` (kept at the object's `+0x38`), for a character's first
  part; the further ones (body, head) are put at offsets from that, the shadow (`0x45c500`) is drawn after the first
  part, the cape (`0x412e40`) after all characters. They are moved by that point's fraction (`steady::character`). "Steady polygons" (`games/technomage/src/steady.rs`) keeps the places with their fractions and puts
  them back when the renderer's vertices are drawn (`rc_hle::d3d::placed`), found by pixel and distance. Texture
  coordinates are still drawn without perspective (every vertex's `rhw` is 1) **(open)**.
- **The same corner in two tiles is not the same point.** A level's tiles are turned in steps of a quarter circle, each
  step with a matrix of its own, whose entries the game rounds down: -365 in one is 364 in the one turned by half a
  circle. At the screen's sides that puts a common corner up to some 20 units apart (a tile is 2048 wide), a pixel or
  two. Half a unit added to each entry brings them within 8; different corners are 16 and more apart.
- **Thin things flickered as the camera moved** (2026-12-31; the lamp of twigs at the flower bed in Dreamertown). Two causes.
  The game draws a face if its corners' *pixels* go round the right way, in 44 places of its code right after the
  projection: of a twig a pixel wide now the front was drawn and now the back. And it has distances in steps of four
  units: two sides nearer to each other than that showed through each other in turn. With "Steady polygons" a corner is put
  on another pixel for the game's test where the pixels say otherwise than the places (`steady::face`; it is drawn at its
  place anyway), and corners are drawn at their own distance, not only at their own place.
- **Walls** (2026-12-28, issue #12). `0x401d89` (a character, the longest step) keeps a character out of walls after it
  has moved: its place is `+0x20` (x, height, z), the one before `+0x2c`. It goes from the one before to the new one in
  steps of 512, adds up at each what the grid's cells in the way put it back by, and moves it by a sixteenth of that: so a
  place is free when standing there (both places the same) moves it nowhere. `walls.rs` asks that for the place the hero
  is shown at. `0x40193d` sets what the camera looks at (`0x591478`), which a level's script goes by, too: it has to stay
  the hero's own place. `0x401adc` moves the camera (`0x598ac0`) towards its second argument (`0x59a490`, the hero's place
  in 256ths), looking at it every few frames only: there the place shown is handed in.
  At jagged corners no place is at rest: what is left of a step along the wall leads to one side and back in turn (2026-12-31;
  the first check counted only springs at four levels' walls). A rope of 28 units, 16 in height, takes that away.
- **Widescreen.** Every frame of a level the main loop (in `WinMain`, `0x44fc50`) calls, among others, the
  functions that put the world's primitives into the ordering table: the level's geometry (`0x40148d`, most of
  them), objects and effects (`0x401ff0`, `0x4025ef`, `0x401721`); then the camera (`0x4010b9`: the projection's
  centre `0x14fc7a0`/`0x14fc7a4` is half the screen size less the camera's shake); `0x4021da`, `0x401357`,
  `0x40201d` tell which objects are on it (`0x401357` against the clip rectangle `0x14f6ce0`); `0x401357` also
  makes sparkles (quads sized by a value divided by the screen width) and `0x4021da` the numbers over the world
  (a hop of a sine times half the screen width), and those two use the screen width for nothing else. Two more,
  called between them without the screen size (`0x401f6e` before the camera, `0x4022f2` after it), project points of the world
  with the projection's centre and chain primitives by depth (a water's bubbles and ripples seen a margin to the
  left until they were widened too; which effects exactly is **(open)**); `0x4022b6` after them draws texts into
  the interface's buckets and stays as it is. They cull against the
  screen size `0xf5b320`; the camera's distance is 416 at a width of 640 and 512 at any other (`0x40fac0`, into
  `0x5913b4`), which is why a larger display mode zooms out. The ordering table's draw (`0x530e60`) drops a
  primitive wholly beyond the screen size as well. The primitives are PlayStation GPU packets after an 8-byte
  link: the command byte at `+0xf` (`0x20`–`0x3f` polygons: bit 3 a quad, bit 2 textured, bit 4 Gouraud, the next
  vertex's colour before it; `0x40` lines; `0x60` rectangles), the first vertex at `+0x10` as two `i16`. Menus,
  texts and panels go to buckets 0 to `0x1b`, the world from `0xf8` on (seen in Dreamertown's first rooms,
  menus, inventory, map). The game never clears the depth buffer while playing: the frame's first primitives,
  four Gouraud quads of a dark gradient over 0 to 640 in bucket `0x3ff`, set it, so a wider picture needs them
  wider, or what lies beyond 640 keeps old depth and stays hidden. Widened, their gradient would show beside
  rooms whose black surroundings end before the wider picture's edge, so widescreen draws them black. The title
  screen's animated background is that bucket too (2026-12-12): twenty Gouraud tiles of 128 × 128 over 640 × 512,
  their dark red colours changing, where a room has four quads; with more than four there, widescreen stretches
  them over the whole width in their own colours. Not so a level's fog colour (2026-12-11): where the background is no dark gradient (`101c18` to `080a08`, every channel at most `0x20`) but a colour (Dreamertown by day green `206828`, the fairy forest dark green, the canyon blue `4a68b7`, the ruins olive), the ground fades into it at the tile radius's edge; in black beside the middle the top of the wider picture showed it over the 640 pixels only (Dreamertown's outer town by day), so such a background keeps its colours on the whole width. Over the middle 640
  pixels a copy in their own colours follows (all copies chained before the first of them: the renderer draws a run from its far
  end, and a widened black tile drawn after a copy beside it would cover part of it, as in the main menu's twenty): the
  world has holes the gradient shows through (under the crystal's pedestal in Dreamertown, which adds light to it),
  and black there made the crystal blue rather than green. The options panel's table has room for a
  fifth entry: the 36 bytes after its end (`0x564d34`) are zeros up to the next data, the four entries' key
  strings (`OPT_GAMMA` at `0x564d58`, …, `OPT_SFXVOL` at `0x564d84`), to which only the entries point; the
  sliders' sprite names from `0x564d94` on are named by the code. The table itself must stay: the set-up and the
  volumes' callbacks read and write its entries' fields at fixed addresses (`0x564c90`, `0x564cb4`, …). With the
  key strings moved into the patches' memory it holds six entries and the end. Videos: the handle of the
  one playing is at `0x808ce8` (width and height first), centred in 640×480 by `0x53c8d0`, which takes the
  video's path first (`D:\MOV\SFLOGO.BIK` and `LOGO.BIK` at the start, `INTRO.BIK` for a new game); the cut scenes are
  640×368, the logos and visions 640×480. The videos (German CD, all 16 measured over every frame) are of two
  kinds: `Intro`, `Outro` and `Cut1` to `Cut7` are 640×368 and the game letterboxes them on its 640×480 screen,
  with no black bars in their own frames (at most 2 to 8 dark rows); `SFLOGO`, `LOGO` and `Vision1` to `Vision5`
  are 640×480, full frame (`LOGO` black only in a strip 22 pixels wide on its left). So widescreen cuts only a
  letterboxed one (lower than the screen) to fill the window, by at most an eighth; a full-frame one is shown
  whole. Whether the other languages' videos are the same sizes is **(open)**. Whether every world keeps its primitives in those buckets is **(open)**.
  The interface's buckets: the life and mana tubes 12 to 15 (bottom left; in a dialogue they slide out below),
  a dialogue 24 to 27 (its text 25, its box 26 and 27, key pictures 24). In the character menu (state `0x40`)
  the attributes, the coins and the weapon slots are left of the middle (buckets 7, 23, 24, …), the rucksack's
  frame right of it (10, 11), the description below in 25 to 27; nothing crosses the middle. A camera move with
  a cut scene's black bars draws them over 0 to 640 like the depth background. Widescreen keeps the tubes at
  the left edge in every state (the pause menu too), splits the character menu to both edges while it is open
  and for 40 frames after it closes (it slides out while the game is played again; its description, with the
  key pictures in its text, stays in the middle), maps the pointer back (`screen_to_game`; the gap between the
  halves, which shows the world, to the game's middle, which is the world there too: one margin off it was over a
  half's slots), puts the pointer the game draws itself (no system cursor: touch; its primitives go to the interface's buckets 4 to 6, which are left where they are) back where it was pointed, in the margins too (the game keeps its mouse within 0 to 639), turning it about the hero as the screen has him (it is drawn from the input, `0x402504`, which has the hero in the game's pixels), and
  widens what
  covers the whole 640 pixels (bars, fades). The level's geometry is drawn for a square of tiles around the
  camera, its radius set per level (`0x4025a4`, argument 12 in the house, doubled into `0x55f420`, also
  `(r-3)<<11` into `0x97e18c`, the Chebyshev distance from which a tile's corners fade to black over two
  tiles, `0x4490f5`). Widescreen enlarges the argument by the screen's share, at most by 3 (to 15). The
  corners of the geometry are `i16` around the camera, and 16 tiles of 2048 are 32,768: a piece that reaches past
  the last tile has a corner that comes out on the other side of the camera, and it is a thin strip over the whole
  width (half transparent pieces of the ground; in Dreamertown at many places for a few frames each, at 16 at
  more; never with the 12 of 4:3). First taken for a row of a buffer running into the next one; since 2026-12-19
  such a corner is projected where it belongs (`steady::level`: a triangle 32,768 wide or more is none of a level's;
  the quads' fourth corners are told by where their projection returns to, `0x44962b`, for the same function
  projects lights one by one, too); from 17 on the level's geometry falls
  apart (from 19 on `(r-3)<<11` also overflows its 16 bits). The hard edge on the right in steps (about x 650 to 700 of a 16:9 screen, at every camera angle,
  nothing beyond it in the ordering table) was the clip rectangle instead: set once with the display mode
  (`0x40c0a0` from `0x41b816`: x, y, width, height at `0x14f6ce0`..`0x14f6cec`, 0, 0, 640, 480), the level's
  geometry (`0x4482e0`, a PlayStation-style test of the packed vertices against the packed width and height)
  and objects and effects (`0x45a820`, `0x45cbe0`, `0x50d9c0`, `0x51bd80`, `0x52b8f0`) skip what lies wholly
  outside it; the world functions see its width widened too. Seen in Dreamertown (a save moved there with
  `tmsave`): complete at 16:9 and 21:9, at 21:9 the square's fade shows in a far corner. The tubes' buckets 12 to 15 also hold the pause menu's title and the load and save book's
  question (the book draws no world): only what lies in the bottom left corner keeps to the edge, and only
  while the world is drawn. The coins (their icon and digits, shown in the menus and when gold changes) lie in
  the same buckets in the top left corner (top above y 60) and keep to that edge too. So do the four boxes of
  the selected weapon, spell, defence item and tool down the left side (buckets 9 and 10) and the sparkles over
  them (bucket 2). In the character menu the wheel to change a box's item (buckets 2 to 5, about the box, reaching
  past the middle) stays in one piece on the left with the boxes, which the split by halves tore apart. A level
  up shows the character menu with the stat bars to raise (pause state 0x1040: the menu's 0x40 and 0x1000) and is
  split as the menu: the bars' ends are models at their place on the 640 pixels (as the compass), which only the
  split brings the bars to. A boss's life tube down the right side (seen at the last boss,
  Dagomar in the ruins' arena) lies in buckets 20 to 23, the character menu's: outside the menu they went to the
  middle, one margin short of the edge; what lies there at the right goes to the right edge while the world is
  drawn. The compass (shown with
  the item, top right) is a model drawn right before the camera: it has the world's first buckets (`0x80` to
  `0x8f`) to itself and stays at its place on the 640 pixels whatever the projection, so `draw_split` moves it two
  margins right, into the corner. A rectangle in the
  background bucket (the input page's dark tile over the 640 pixels) is widened by its width as well: beyond
  it nothing clears the screen, and the keyboard tab's long names stayed beside the gamepad tab's. A level opens with
  a fade from black, an iris in bucket 0: a textured opening in the middle and four black rectangles around it
  (above and below over the 640 pixels, left and right of the opening up to their edge); those at the left or
  right edge reach the screen's edge, or the margins showed the world beside a black 4:3 box. Three functions the widened world functions call ask the width: texture
  scrolling (`0x401654`) and an object's sprite animation (`0x402135`) whether it is 640 (else the 320-pixel
  mode's half steps), and the sprite of the hero's body (`0x401910`) is sized by `320 / SCREEN_W`, so on the
  wider screen he shrank by its share, smaller than his cape; they run with the game's width. The input
  (`0x402504`) compares the pointer (the game's pixels) with the hero's place on the screen (`[0x59142c]` +0x38,
  +0x3a), which the widened projection puts a margin further right: the pointer's centre was right of the
  hero; the input sees his place a margin to the left. Many functions also branch on
  `SCREEN_W == 640` (else the 320-pixel mode's halved steps, e.g. texture scrolling at `0x405f69`); inside the
  widened world functions they take the 320 path: harmless so far **(open)**. The hero off the middle could not
  be reproduced (in the middle at 16:9 and 16:10, standing, after walks); settled (the maintainer, 2026-11-30).
- **Where a frame's time goes** (`RC_TRACE=profile`, Full HD output, widescreen, in a virtual machine whose GPU is
  Mesa's llvmpipe, so the GPU's share is far too high there). The game's own code takes about 2 ms a frame;
  the rest is the picture. Every frame the batch of draws is rendered on the GPU and waited for, read back
  whole and written into guest memory (and, with native resolution, scaled down for it); the picture shown
  is composed again on the CPU. Without native resolution a frame took 13 ms (GPU 8, conversions about 3);
  with it 50 ms, of which 15 ms went to composing the large picture pixel by pixel (comparing each pixel of
  the surface with what was written from the shadow) and 6 ms to the background and the scaling down. Composing
  row by row (whole rows as written copied from the shadow, a surface row converted and enlarged once for all
  the large rows that show it) and scaling down by rows brought it to 33 ms, the picture to 1.3 ms; every
  frame of seven scripted runs (4:3, widescreen, native resolution; playing, menus, saving) stays identical
  (`RC_FRAME_HASHES`). Of the GPU's wait, drawing is about two thirds and the copy back a third.
  Then the frame stayed on the GPU (`rc_platform::gpu::Renderer` on the window's device; HLE `d3d::batch`): a batch
  is drawn over what the target holds, nothing is read back unless the CPU touches the surface (`Lock`, `Blt`,
  a colour `Clear`: at loading and for a saved game's picture, never while playing), and at `Flip` the frame
  shown is made on the GPU (the gamma ramp, a 16-bit surface's RGB565 expanded, the overlays) and copied into
  the window's image there. What guest memory would hold is kept exactly by passes over the target: rounded to
  the surface's 16 bits after each batch, the edge strips filled, the margins black after a flip, with native
  resolution the picture brought down to the surface's pixels and up again before the next frame; the front
  surface's picture is kept for the game to read. Every frame of the seven runs stays identical to the read-back
  path (`RC_GPU_RESIDENT=0`), and so does the window's picture (`RC_WINDOW_SHOT`, under Xvfb). With native
  resolution a frame took 19 ms with the GPU waited for (`RC_GPU_SYNC`), 9 ms of the CPU's with the GPU working
  alongside (the next frame waits for the last); without it 15 and 5 ms.
  In a browser the same is done on WebGL2 (`web/gl.js`, the passes as GLSL): the frame is drawn on the renderer's
  canvas and the page copies it from there (`drawImage`). A scripted run of 1950 frames in headless Firefox
  (`tools/web-test`, `hashes=1`) stays identical to the read-back path frame by frame.
  Spikes: loading a level (100 to 130 ms in the game's code) and the first frames (shaders, textures), none
  while playing.
- **The options panel's keys.** Up and down choose among the selectable entries (`0x810c74`), left and right
  change the selected one's value between 0 and its maximum. Enter and Space do nothing there; the press that
  chose the panel in the pause menu is still down for a few frames when it opens. The pause menu's mouse click
  arrives (DirectInput) a frame before the game's own mouse position (`0x59cb14`/`0x59cb16`, from `WM_MOUSEMOVE`).
- **The mouse pointer** is a small 3D object (`MOUSEPOINTER`, with the glow `FX_SHOCKWAVE_02`), put into the frame
  once per frame at the mouse position (`0x401dc0` called at `0x42818c`) while bit 1 of `0x55b7b8` is set and bit
  31 is not: the game sets bit 1 after more than five mouse moves when the mouse is in use (bit 0); what sets bit
  31 is **(open)**. In the menus it sways (a sine of a time at `0x5a8268`) and has its tip at the mouse; in a
  level it turns towards the hero and is centred on the mouse. The game's mouse position (`0x59cb14`/`0x59cb16`)
  comes from `WM_MOUSEMOVE`, absolute, so a system cursor and the game agree.
- **The main loop's frame limiter.** Each frame it takes a value from `0x53db20` (kept at `0xde8b40`) and, when it is
  below 1024, sleeps `1024 / value` ms (`Sleep` from `0x42842b`): a fast frame (some 5 ms) sleeps 1 or 2 ms, a slow
  one not at all. What the value measures is **(open)**. It is the game's own pacing, left as it is.
- **The ordering table.** 3D objects are not drawn when they are placed: their screen-space primitives (0x3c
  bytes, from an arena whose free pointer is `0x59de10`) are chained into an ordering table of 0x400 buckets by
  depth (`0x795840`, 0x4000 bytes per frame buffer, the buffer at `0x59cb1c`; each bucket a 16-byte empty node,
  chained from the last to the first). `0x530e60` draws the table from its last node once per frame and `0x530d10`
  empties it. The renderer groups the primitives of a run by kind (untextured, textured, additive) before it draws
  them. The pointer is three groups: a black outline (the silhouette moved by a pixel), the textured stone at the
  same depth, the additive glow just behind it.
- **Software rasterizer, fixed with the pointer:** a pixel on the edge two triangles share was drawn by both (no
  top-left rule; a seam in additive quads), and depth was stored truncated and compared unquantised, so a second
  pass at the same depth (outline, then stone) failed the less-or-equal test.
- **(open)** Once in a scripted run in a window on the VMware VM, the guest thread panicked inside `khronos-egl`
  (an `unwrap` on `None`), i.e. in the Direct3D renderer's OpenGL path; not seen again in four runs of the same
  script. The renderer picks its adapter as the window did before (all backends, SVGA3D's OpenGL here).

## The controls

- **The PC version reads everything into a PlayStation pad.** `0x537df0` (once per frame, from the main loop at
  `0x44ff7d`; its result goes to `0xee93a4`, the buttons pressed with the game's repeat) turns the keyboard (by a
  table of DirectInput scan code and pad bits, `[0x8088dc]`), the mouse and a DirectInput joystick (`[0x8088cc]`,
  read as `DIJOYSTATE2`) into the PlayStation pad's bits: L2 `0x01`, R2 `0x02`, L1 `0x04`, R1 `0x08`, triangle
  `0x10`, circle `0x20`, cross `0x40`, square `0x80`, select `0x100`, L3 `0x200`, R3 `0x400`, start `0x800`, up
  `0x1000`, right `0x2000`, down `0x4000`, left `0x8000` (as PsyQ's `PADL2` … `PADLleft`). The actions are these
  bits: the input page's entries (`0x55e8f8`, 0x50 bytes: key, text, bits at `+8`, two bindings of device and code
  at `+0x2a` and `+0x4c`, their names at `+0xa` and `+0x2c`) are action `0x80`, jump `0x40`, spell `0x10`, tool
  `0x20`, camera left `0x01` and right `0x02`, rucksack `0x100`, map `0x08`, quest log `0x04`, the directions, and
  "walk to the pointer" `0x5000` (up and down at once, a value no pad gives). The keyboard's default table
  (`0x581908`) also has Escape for start, `^` and A for L3 and R3. Choosing an entry or a menu line takes square
  (`0x80`); Enter is bound to square and cross together (`0xc0`).
- **The mouse's buttons** (2026-12-11, issue #9: jumping with the middle button did nothing) come from the window
  messages, not from DirectInput (whose buffered mouse data the game reads for the movement): the window procedure
  (`0x426cc0`) takes `WM_LBUTTONDOWN` … `WM_MBUTTONUP` through a jump table (`0x427738`, by the message less
  `0x201`) and looks the button's code up in the mouse's binding table (its pointer at `0x59c8a4`; entries of a code
  and the pad bits, up to `0xff`; by default left `8` → action, middle `0x10` → jump, right `4` → mouse walk),
  holding its bits at `0xf0adfc`. The HLE sent the left and the right button's messages only; it sends the
  middle's too.
- **Fingers are no mouse while the hero is played** (2026-12-12; a fault of ours, in no release: on Android Melvin walked
  off after the first dialogue). A finger the touch layout does not take is the left button, a second one the right, "walk to
  the pointer". Once a press woke the pointer, a tapped dialogue left it standing in the game; and the bits at `0x59cb10`
  move the hero in one place without asking for the pointer at all. With the on-screen pad they are cleared around the
  reading (`no_finger_mouse`). A finger put down twice without being lifted (its lifting lost to a system's gesture) was
  taken for the second one and held the right button for good; it is let go first (`Fingers::lost`).
- **The beetle race** (world 4, stage 10; `0x59a514` not 0; 2026-12-12, issue #10): the camera's bits steer like left
  and right (`0x4107d2`: `0x8001` and `0x2002`), the camera is behind the beetle always. With the pointer shown it follows
  the mouse instead (`0x41073b`) and asks neither; the directions put the pointer away, the camera's bits did not. Now
  they do, in the race (`patches::race_camera`).
- **The race's steering and the frame rate** (2026-12-13, issue #11): the steering `0x59a4d4` (-112 to 112, left above 0)
  loses `dt * 10 >> 12` towards 0 each frame in the hero's turn (thunk `0x401172`) and gets `dt * 14 >> 12` by keys or pad,
  or `dt * k >> 12` by the mouse (k up to 14, from the sine of the pointer's direction `0x14db400`, signed, so rounded
  down); the direction `0x598ab0` then turns by two thirds of it times `dt >> 12`. `dt` (`0xde8f60`) is 4096 at 30 frames a
  second and at least 512. With `dt` 820 to 877 and below 586 both shares are equal (2 and 2, 1 and 1). Elsewhere
  the camera's buttons put on 20, which leaves something at every rate. `race.rs` works the steering out with fractions
  and sets the two values so that the game's sums come to it.
- **When they count** (2026-12-12): each frame (`0x4500a6`) the mouse's bits join the keyboard's and the pad's only
  while bits 0 and 1 of `0x55b7b8` are set, the pointer shown: after more than five movements (counter `0x59cc58`),
  until a direction of the keyboard or the pad clears bit 1. So a button pressed before the mouse had moved did
  nothing: held in a dialogue it did not hurry the text as Ctrl does. Now a press sets bit 1
  (`patches::window_proc`), and a button held keeps it (`patches::read_input`).
- **The joystick**: the game opens the first DirectInput joystick at its start (`0x538480` from `0x426a5e`): data
  format `c_dfDIJoystick2`, capabilities (with force feedback it makes an effect), `DIPROP_RANGE` of the X and Y
  axes, then `Acquire`, `Poll` and `GetDeviceState` each frame. The axes are the directions (beyond a third of the
  range from the centre); the POV is not read. Its buttons go through a table (`[0x8088e0]`, set by `0x538790`;
  entries of button, a byte, the pad bits) that `0x401195` builds when the input page's bindings are applied from
  those on device 3 ("Joy N", `KFG_JOY_BUTTON`): none by default, so a joystick gave only directions. The table
  the game had before that (`0x58194c`) numbers the buttons as square, triangle, cross, circle, L2, L1, R2, R1;
  the HLE's joystick reports the gamepads in that order, with select, start, L3 and R3 after them.
- **Force feedback**: with a joystick that has it (`DIDC_FORCEFEEDBACK`), the game sets `DIPROP_AUTOCENTER` and
  makes one effect, a constant force (`GUID_ConstantForce`), kept at `0x8088d0`. Each frame `0x518c8b` sums the
  forces of the moment (each axis clamped to -127 … 127, scaled by `[0x58046c]`) and `0x5387b0` sets the effect's
  direction and magnitude (their length, up to 10 000) with `DIEP_START` (`SetParameters`, flags `0x20000140`):
  zero in a quiet room (seen in a scripted run), more when the hero is hit or the ground shakes. The page's
  "Force Feedback" switch (`0x55b828`) turns it off. A gamepad vibrates with that magnitude.
- **The forces** (2026-12-11; a gamepad vibrated at every jump). Up to five run at once in slots at `0x5a8280`
  (16 bytes: active, the definition, the time; `0x5a82d0` counts them), started by `0x401bea`; the definitions are
  named at `0x580440`: JUMP (`0x5803a0`), LAND (`0x5803c0`), QUAKE (`0x5803e0`) and THUNDER (`0x580420`), each
  with a curve of x and y forces (signed bytes, the pointer first). A jump's curve (`0x580380`) is one push up
  (-127), a landing's (`0x580384`) one down: for a joystick that pushes back, three frames each; the earthquake's
  and the thunder's (`0x580388`) go round in a circle, a shaking. As vibration a push is a jolt at each jump and
  landing (0.5 for about 150 ms): the patches give the jump and the landing a curve of no force, so a gamepad
  vibrates only when the ground shakes. Called with a definition and two 16-bit values (`0x1000` each for a jump),
  `0x401bea` starts a force: the thunder's gives 0.7 to 1.0, the earthquake's a strength rising from 0.13.
- **Hits** have no force. The hero's character lives at `0x598814` (the saved game's block at `0x738c` is packed
  from it): hit points `i16` at +0xe, the maximum at +0x10, poison still to drain at +0x12. The patches give a
  hit a vibration of their own (`rc_platform::rumble::pulse`, 0.4 to 1 by the blow against the maximum, 200 ms)
  when the hit points fall by more than the poison drains, the maximum unchanged and the force feedback switch on.
- **Gamepads on Android** reach a NativeActivity only as input events on its one queue (there is no API to ask
  a pad's state, `/dev/input` is closed to apps, Google's GameController library is C++). Bevy's window (winit
  0.30 through android-activity 0.6) reads that queue: it passes the buttons on as keys without a code of its
  own (`AKEYCODE_BUTTON_*`) and turns every motion event into touches, the axes lost, and reports all of them
  handled, so Android does not make directional keys of the sticks either. android-activity takes each event
  with the NDK's `AInputQueue_getEvent` (through the `ndk` crate); the shell's library defines that function
  itself, which the call binds to when the library is linked `-Bsymbolic-functions` (otherwise a `JUMP_SLOT`
  the dynamic linker might resolve to libandroid's), takes the events whose source is a gamepad or joystick
  (`AINPUT_SOURCE_GAMEPAD`, `_JOYSTICK`: the buttons, `AXIS_X`/`_Y`, `AXIS_HAT_X`/`_Y`, the triggers
  `AXIS_LTRIGGER`/`_RTRIGGER` or `_BRAKE`/`_GAS`), finishes them as handled and gives winit the next one. Not
  tried on a device yet.
- **The PlayStation version** (SLES-03243, Italian, archive.org) offers four controller set-ups in its options; the
  manual (English, SLES-03241, `all-ps1-rpg-manuals`) shows A: triangle spell, circle tool, cross jump, square action, L2 and
  R2 the camera, L1 the quest log, R1 the map, select the character menu, start the game menu, the analog stick as
  the directional buttons. Its executable's table at `0x80097a70` has the four, by the button's bit: B swaps
  triangle with circle and cross with square, C swaps L2 with R2, D does both.
- **Key pictures in texts.** Dialogue and menu texts name keys with characters the text renderer (`0x4010d7`)
  draws as pictures: `§` the action, `=` the jump, `~` the rucksack, `_` the map, `>` the quest log, and more.
  `0x40105f` makes their ten sprites (`0x14dfa60`: action, spell, tool, jump, camera left and right, quest log,
  map, `CHECKBOARD`, rucksack, in the order of `0x55eefc`) from each action's first binding: a key as `BT_<name>`
  of `GFX\HI\KEY_<language>.TPL` (a key cap per key), a mouse button `MOUSE_L`/`_M`/`_R`, a joystick button
  `PADDLE_<n>`. The key sheets of the later CDs (English, French, Italian, Spanish) have `PADDLE_01` … `_16`, a
  generic pad with a number; the German cover CD's has none. The PlayStation's `GFX/KEY_PSX.TPL` holds its own.
- **Sprites.** `0x401465(name)` finds a loaded sprite: 12 bytes, four `0xff`, its texture page and mode (two
  bytes), its palette slot (after loading; in the file a page), u, v, width, height. The game draws one
  (`0x445830`, the input page's switches) as two primitives in a bucket: a mode primitive (`0x80`, the word
  `((mode & 0xfff8) | page) << 9 | 0xa0` at `+0x10`), then a sprite (`0x65`: x, y, u, v, palette `slot << 6`,
  width, height), from the arena at `[0x59de10]`; the tables are at `0x795840 + ([0x59cb1c] << 14)`. The level
  pictures (`GFX\HI\<level>.TPL`) hold the character menu's icons (`ICON_MAP`, `ICON_QUESTLOG`, `ICON_LSM`, the
  spells, tools and weapons); their `BT_ACTION` … `BT_INV` are key caps again. A `.TPL`: a page count, one
  palette (768 bytes), the 8-bit pages (256×256), the same pages again in 16 bits, then name tables (count,
  size, names each with a length byte before it) each followed by its records; the records' page numbers are not
  simply the file's pages (not needed: the game's own lookup and drawing are used).
- **The game's state** at `0x563c84` is `0x800` with `[0x59de34]` 0 while it is played; a dialogue adds `0x10`,
  the map is `0x880`, the rucksack `0x40` (both with flags 2), the pause menu flags 1.
- **The input page** (`0x401140`, called each frame while bit 2 of `0x563c84` is set) draws its entries in three
  columns (50, 300 and 630 thousandths of the width; lines `[0x59d6dc]` apart from 30 thousandths), two switches
  below, and has click regions named `OK`, `CANCEL`, `DEFAULT`, `WHEEL`, `FORCE`. Their buttons' words are the
  texts `KFG_OK`, `KFG_CANCEL`, `KFG_DEFAULT`, which the later CDs have ("Ok", "Cancel", "Default", bottom right)
  and the German cover CD lacks (its page shows none); the patches look them up as missing in every language, as
  the page's tabs are where they would be. `0x59d72c` is non-zero while it
  waits for a key to bind; it is left by the pressed button `0x100` (Escape and start reach it so) and applies the
  bindings (`0x401195`). Its font has no `/`, `&`, `<`, `>`, `[`, `]`, `=` or `*` (it has `+`, `(`, `)`, `:`,
  `#`, `-`). `0x59cb10` holds the buttons held. Its background, put first at the next free primitive
  (`0x59de10`): a dark tile over the screen (0x18 bytes, the background bucket) and two Gouraud quads (0x34
  bytes each) of a white-to-cyan and a white-to-yellow gradient behind the bindings' columns; the patches make
  the two quads cover no area (the maintainer's call: the page without them).

## Saved games

**The files here are JSON** since 2026-12-13 (`Saves/TMN_NN.json`; `technomage_save::json`): every field below under a
readable name, made from the game's bytes when it closes its file and turned into them when it opens one
(`vfs::Keeper`, `games/technomage/src/saves.rs`), so the game itself is unchanged, its book, the quick save (F9) and the
quick load (F12) included. A `.TSG` is read where there is no JSON, and goes when the place is saved again. The JSON leaves out
what tells nothing: padding and bytes no code uses (0 in every game looked at), the header's copies, the quest log's text
pointers, the state of levels not in the mask, and the positions left over in free creature records, which the loader never
reads (it looks for the creature's number). Checked with ten games, all eight worlds among
them: loaded from the `.TSG` by the version before and from the JSON made of it by this one, the pictures are the same to
the pixel, and so is what both save after that.

A saved game of the original (`Saves\TMN_NN.TSG`, slots 1 to 10) **is** the game's persistent state block, 30,232 bytes
(`0x7618`) at the pointer in `0x558da0`: before saving, `0x451930` packs the live state into it; loading reads
the file whole (it only checks the length) and the game applies the block on entering the level (`0x451bb0`,
`0x4511xx`–`0x451709`). No checksum, no magic. The `tmsave` editor (`games/technomage-save`, DEVELOPMENT.md)
describes every byte; its schema (`src/schema.rs`, `src/worlds.rs`) holds the details, its checks (`src/check.rs`)
the rules below. Layout:

| Offset | Contents |
|---|---|
| `0x0000` | Header, only for the load/save book: picture width/height (160, 120: the book shows the picture only if they are the screen's quarter), world, stage, HP, max HP, mana, max mana, crystal bits (items 52..56 owned), play time; copies of the fields below |
| `0x0014` | The picture, 160 × 120, RGB 3-3-2 |
| `0x4b14` | 256 × u32: the count of each entry of the item table (`0x558f30`, 163 named entries: weapons, spells, defence, tools owned when not 0; ammunition, potions, keys, chalk 0..99; `GOLDCOIN` the gold; quest items). Loading adds each through the game's add function (so the rucksack hint shows), then sets the saved count unclamped |
| `0x4f14` | 27 × i16: the rucksack grid (3 × 9), item indices, −1 empty |
| `0x4f4a` | Heading, camera yaw (12-bit angles), position x/y/z (2048 units a tile), the `SPAWN` point, the torch (bit 31 lit, burn time in 1/480 s), the magic shield |
| `0x4f70` | A bit per level slot of the current world that holds state; 22 slot records of `0x18c` bytes: moving platforms, automap sections and markers, nine group counts and a 256-bit field (triggers fired, doors open, creatures alive, pickups present, levers, magic torches, stars, traps, webs; the counts are the level's), 64 crates, the return position, 20 chalk marks. The slot is byte 5 of the level table entry; changing worlds clears them all |
| `0x717c` | 16 creature records and 40 person records of the current level (applied only when loading) |
| `0x738c` | The character: experience (level L needs the table's L-th value: 10,000 for 2 … 1,000,000 for 20), pending experience, HP, max HP (= 5 CON + 6 level + 4), poison, mana, max mana (= 10 INT + 5), timers, level 1..20, STR/INT/CON/MYS 0..40 |
| `0x73b4` | The selected weapon, spell, tool and defence item (1-based in their ring, 0 none), the rucksack cursor, world 1..8, stage, entry point, map variant, the furthest story video seen, play time (1/3840 s) |
| `0x73c4` | The current world's script state, up to 256 bytes, its layout the world's own (DREAMER `0x94`, STEAMER `0xbc`, THEHIVE `0x17`, FOREST `0x100`, CANYON `0xbc`, TOWER `0x88`, VULCANO `0xd8`, RUINS `0xf8`): timer slots, shop stock, object snapshots, quest stages |
| `0x74c4` | The quest log: 16 × {key without `QUESTLOG_`, 15 bytes; done bit; a text pointer the game renews}, the count at `0x7604` |
| `0x7608` | 4 × u32 cheat markers (a bit per cheat used; never read in 1.04, the copy protection's results in 1.00 and 1.02) |

What breaks the game (the checks' errors): a world outside 1..8 or a stage without a level; level 0 (a division
by zero in the stats screen) or above 20 (past the experience table); max HP below 2 (divisions by zero); a
rucksack entry past the item table; a selected weapon, spell, tool or defence item that is not owned (the
loader looks it up without a bound). Checked in the game (2026-11-27): a saved game changed with `tmsave` (gold,
potions in the rucksack, a sword selected, level 5 with its attributes, HP and mana, a crystal) shows the new
values in the book, loads, and plays with them.

Worked out since (the schema's docs hold the details): a moving platform's four bytes are its flags (0x40
moving), the waypoint it came from and the one it heads to, and its path with the stop code reached; a lever's
bit is "pulled", a magic torch's "lit", a pickup's second bit "hidden, not yet revealed"; a trigger's bit
"used up" (any trigger); a creature record is written for one alive within its activation radius (13 tiles by
default), the others come back whole; a person's last two bytes are its script state (0 walking the paths, 100
frozen) and its walking direction. A mask of 0 makes loading start the world fresh. An item count of 255 (but
gold) never changes: adding and removing leave it. The shops number their items by the trade screen's name
table (`0x55bba0`, from entry 33), the third byte is the most the merchant buys back to, prices are per pack (10
ammunition, 5 chalk, else 1) in 5 gold. The world script states are described byte for byte, values and bits
included (`src/worlds.rs`); CANYON's `+0x78..0x9f` are the two drills' snapshots and RUINS's `+0x60..0xbf` four
turtles', reached by pointer arithmetic; VULCANO's `+0x4b..0x88` are never touched. The quest log has 77 keys
(`QUESTLOG_*`; UNCLE17 is never added), which `tmsave` reads from the executable.

The last unknowns (2026-12-13), each from the code that uses it:

- **Positions in 32 bits** (a level's SPAWN point, the creatures near): the upper ten bits are the **height** in 64 units, not
  an angle, as was written here (`0x40790f`, `0x406d3f`).
- **A platform's flags** (its object's `+0x96`, `0x43d080`): 1 the hero cannot walk on it while it moves, 2 he is carried
  along, 4 he must get off before it goes on with him, 8 he has been on it since it last moved, 0x10 the next waypoint's stop code
  is skipped, 0x20 it runs through stop code 2 (a script starts it with 0x60 and halts it by taking 0x20 away), 0x40 moving,
  0x80 it never changes its path.
- **The drills' words** (`0x475150`, `0x475860`): the heading they turn to, the phase of their shaking (written twice), their
  speed (up to 102) and what is left to the target. **The turtles'** (`0x4c06e0`, `0x4c0d60`): where one swims to, where it carries
  the hero, its home heading, its state (0 swims freely, 1 called, 2 waits for the hero, 3 carries him, 4 waits for him to get
  off), how far it swam and how far it had to.
- **The ruins' tests**: `+0xd0` the combat test's enemies alive, `+0xd2` those killed; `+0xe9` the timed switches whose time
  ran out (`+0xe8` those pressed); the four words after the equipment kept during a test are the game's pointers to it.
- **Cheat markers**: four words, one of them chosen at random each time; bit 30 `apocalyptica`, 29 `bughouse`, 28 `cult`, 27
  `cooper`. No other bit is ever set.
- **Bits nothing uses**: FOREST's event 10, RUINS's 11, all but 1, 5 and 12 of CANYON's containers, VULCANO's chain 0, TOWER's
  ritual 3. VULCANO's `+0xa3` is the steam pipe broken by the wall's blast, until grandpa 1's repair.
- **The world timers' events** by level: `worlds::EVENTS`.
- **The mine's fans** (class `CM_FAN`, init `0x474e50`, each frame `0x474fc0`): `+0x8c` 0 hangs and spins, 1 flies off (an explosion,
  `0x59d460`, nearer than 0xc00), 2 lies on the ground; `+0x74` where it hung. Nothing of it was kept. With a direction below 0 the flight's
  shift without a sign throws it out of the map (three of the twelve), where it never lands. Which ones were blown up is now in
  CANYON's `+0x3e` (docs/ORIGINAL-BUGS.md, 23).

The people's script states beyond 0 and 100 are each character's own.

## Behaviour seen in scripted runs

- After a new game the first room opens with tutorial dialogues that `Strg` (Ctrl) scrolls and closes; the
  first ones teach `Z`/`X` to turn the view.
- `Esc` in the game opens a pause menu (resume, options, input devices, the logo animation, back to the main
  menu) without saving. The main menu offers a new game, loading and the way back to Windows.
- Loading and saving share one book: nine slots and a quick-save slot (`SCHNELLSPEICHERN`), with load, save,
  delete and back. A saved game is `Saves\TMN_NN.TSG` (30,232 bytes): a 20-byte header, then its picture (160 ×
  120, one byte a pixel, RGB 3-3-2, 19,200 bytes), taken a few frames after the book opens (`0x44fbe0`, counter
  `0x59de14`) by locking the *front* surface and taking every fourth pixel (`0x537390`). The HLE's `Flip` therefore
  copies the frame shown into the front surface, as a real flip leaves it there; before, the picture was black.
  Its margins are black there (2026-12-12): while a world loads after a teleport the game locks the front and
  draws into its own 640 pixels (about 150 times, without a flip), and the margins of the frame before stayed
  beside a black middle; through a door the scene has faded to black first, so it did not show.
  With widescreen it is taken from the surface's left 640 pixels, so it sits a margin to the left **(open)**. In the game it is reached through the HUD's load/save entry (the control card,
  `Steuerung.pdf`, shows it beside the quest log). Which key opens it, and whether saving is free or tied to
  places, is **(open)**: the card's key legend is a picture.
- **The book's steps** (2026-12-13; `0x40222a`): `0x59dc40` what a place is being chosen for (1 load, 2 save, 3 delete; 0 its menu),
  `0x59dc44` the question asked (1 yes, 2 no), `0x59dc50` a message, `0x59dc3c` the place. A step back is the triangle's bit only
  (Escape on the keyboard there); Start's bits are dropped while the book is open (`0x4501d2`), so the touch screen's × and a
  gamepad's Start are read past the game (`saves::book_pages`, at `0x44f320`, which draws the pages). The chosen place gets a frame
  of eight Gouraud lines (`0x51e6c0`, colours that change), as the chosen entry of a menu does: the HLE drew no lines until then.
  The right page's lines are right-aligned at 830 thousandths of the width, at 470, 500 and 530 (time, HP, mana); the date is
  at 560.
- "Zurück zu Windows" ends the process through `ExitProcess(0)` and writes `TechnoMage.ini` (378 bytes) into the
  user directory; the next start reads it.
- Files on the CD: videos from `D:\MOV\`, music from `D:\MUS\` (by `Music.cfg`), speech as `SPC\<WORLD>.PCK`
  in the install directory first and then `D:\SPC\<WORLD>.PCK` (one archive per world), which the virtual
  drive answers; so the speech question is settled. `TECHMAGE.CFG` is optional (the German release has none),
  `C:\TECHMAGE.REC` and `MATRIX.TGA` are looked for and not needed.
- A soak of 20,000 frames (clicks and keys every 15 to 40 frames in the first room) ran without a trap or an
  unimplemented call, natively at about 65 frames a second.
- The window's backend: Bevy 0.20 by default tries every wgpu backend at high performance. In a virtual machine
  with VMware's SVGA3D OpenGL driver and Mesa's lavapipe (software Vulkan) it chose OpenGL, whose surface for the
  X11 window offered no present modes, and Bevy panicked creating it ("Fallback system failed to choose present
  mode"); lavapipe works. The platform layer therefore takes the primary backends (Vulkan, Direct3D 12, Metal)
  when one of them has an adapter, OpenGL only otherwise, and `WGPU_BACKEND` overrides it. The cause (2026-11-29):
  Bevy makes wgpu's instance without the window system's display, and OpenGL (EGL) needs it for a window's
  surface. On OpenGL the platform now makes the renderer itself with winit's display (`GlRender`, Bevy's
  `RenderCreation::Manual`), and the window draws there too (with `WGPU_BACKEND=gl` in that virtual machine). The Direct3D renderer (`rc_platform::gpu`) had a wgpu
  instance of its own, on all backends and deliberately deaf to `WGPU_BACKEND`: in that virtual machine it took
  OpenGL, about three times as fast as lavapipe there (60 against 20 frames a second in the first room), also when
  the window needs `WGPU_BACKEND=vulkan`. With a window it now draws on the window's device (the frame shown
  without leaving the GPU), so on the window's backend; without one (scripted runs) on its own, which follows
  `WGPU_BACKEND` too since 2026-11-28 (unset: any backend, as before).
- Sleeping guest threads (2026-11-30, from TheStingRecomp): binkw32 plays a video on a thread of its own, which
  calls `Sleep(5)` between its turns (about 1,070 times in the two intro videos). `Sleep` slept on the host while
  holding the baton, so the main thread waited too: 2.6 of the first 100 frames' 4.5 seconds, and as much again
  for the new game's video. `rc_runtime::threads::sleep_ms` passes the baton on until the wake-up time and sleeps
  the process only when every guest thread sleeps: the sleeps held 0.25 s instead, the videos' frames came about
  15% sooner and the scripted run to the first room took 28.6 s instead of 30.4. Play itself has no guest thread
  besides the main one and did not change. TheStingRecomp's other two gains of that day are not needed here: the
  game sets no Direct3D lights, and play reads nothing back from the GPU (no `flush_read`/`flush_write` in the
  profile after the first room's start).
- Windows, Direct3D 12 (2026-11-30): the v1.0.0 program stopped as it started on Windows ("the GPU device instance
  has been suspended", an internal error in `ShaderStages`; under Wine `RequestDeviceError { Device(Lost) }` in
  Bevy's renderer). wgpu compiles Direct3D 12's shaders with Microsoft's DXC when `dxcompiler.dll` is there
  (Windows has none of its own, the program brings none), else with the old FXC (`d3dcompiler_47`), which fails on
  the compute shaders wgpu makes with the device (its indirect-call validation: "firstbithigh" undefined) and Bevy's
  ("shader model 5.1+ resource array", `RWTexture2D` loads). On Windows the window therefore takes Vulkan when it
  has an adapter, Direct3D 12 only with DXC there, else OpenGL (WGL), else Direct3D 12 all the same
  (`bevy_app::windows_backends`); all three seen under Wine 10 (Vulkan on lavapipe, OpenGL on virgl).
- wgpu's OpenGL backend (in that virtual machine, Mesa's llvmpipe) drops copies into a texture that a render pass
  sampled before: after the first present, the edge strips of a target drawn larger (copies from the column and
  row after them) stayed as drawn, while lavapipe (Vulkan) fills them. The reduce pass hid it before, as it went
  over the whole target each frame. Whether it happens on real OpenGL drivers is **(open)**; the window takes
  OpenGL only without a primary backend. Since 2026-12-12 the target changes its texture at each frame that draws
  over all of it (`Renderer::settle`), and the strips are filled there too: in native resolution and widescreen
  without antialiasing the first row and column changed on llvmpipe, to what Vulkan draws before and after.
- Where a frame's time goes (2026-11-26, first room, the virtual machine above, gdb stack samples): at `Flip` the
  collected draws render on the GPU over the back buffer and come back, so each frame converts the 16-bit back
  buffer to RGBA8, uploads it, reads the result back (synchronously), packs it to 16 bits again and converts it once
  more to show it. The conversions were four divisions per channel and pixel and about half the frame; lookup
  tables (a 64 Ki-entry table per set of 16-bit masks, 256 entries per channel back) and sharing decoded textures
  instead of copying them every draw took the run from 35 to 63 frames a second (CPU time −56 %, frames
  byte-identical). What remains is mostly the submit and the read back (half the samples) and the game's own code.

### Footprints in the snow (2026-11-29)

Walking through snow (the ice world) the game leaves footprints: small quads, drawn after the scene,
blended with `SRCBLEND = ZERO`, `DESTBLEND = INVSRCCOLOR` (the picture darkened by a soft white blob
times the colour 64,64,32: at most a quarter darker, a bluish print), alpha test on, no depth write.
The characters' round shadows use the same blend with the colour 192,192,192. With native resolution
they showed as black rectangles: the blend's factors applied to the target's alpha as well (0 there),
and the window shows the target's alpha; see the decision log (2026-11-29).

### A light's lens flare (2026-11-29)

Lights such as the lantern in the first rooms have a lens flare: twelve small quads (code 0x2e) in the
ordering table's bucket 2, made by the objects' and effects' function (`0x401ff0` → `0x457e10`), at C +
t·(L − C) with C = (320, 240) and fixed fractions t (from about −1 to 0.9). L is the light's place on the
screen, also drawn in the world as a star of triangles (code 0x32, a common corner). In widescreen L is on
the wider screen (the projection is) while C stays at 320: the game takes its centre from somewhere other
than `SCREEN_W` or `CENTER_X`, which are the wider screen's in that function. Where **(open)**: none of the
code linking into bucket 2 (`0x795860`) nor the constants 320 and 240 near each other lead to it.

### A light's beams at the Magic Flower (2026-12-09)

Filling the empty ray glass at the Magic Flower in Jelon (world 4, stage 2) shows beams, a glow and a
horizontal streak meeting at the hero's hand. In widescreen they met a margin to the left of it (GitHub issue #8).
They are made by `0x401fa0`, which the main loop calls right after the level's geometry (`0x40148d`) and
which projects with the 640 pixels: textured quads (code 0x3e) and stars of triangles (0x32) in the world's
buckets, and the streak, one long quad (0x2e) in bucket 2 centred on its light's star. It is a world
function now (`WORLD`): on the wider screen everything lies at its place, the streak included (it is
centred on the light, not on the screen's middle, unlike `0x401ff0`'s flare). Seen only in that scene so
far: the Hive's teleporters and the seven spells do not draw through it.

### Widescreen against 4:3, scene by scene (2026-12-09)

Scripted runs of the same scenes at 1280 × 960 and at 2560 × 1080, the middle 640 pixels of the wider picture
beside the 4:3 one: the Magic Flower's beams, a teleporter in the Hive (HIVE_4_B, world 3 stage 6: walking onto a
field whose plant is on, `world.teleporter_a`), all seven spells, the sword, a bomb, a jump, the hero's death, and
the first level of every world. The world lies at the same pixels in all of them; three things did not, each
from a function that took the wider `SCREEN_W` for a size or a place rather than for the screen's extent:

- sparkles (the green sparks over a teleporter field, `0x401357`): their size divided by the width, so a little
  over half as large;
- numbers over the world (a bomb's countdown, the damage done, `0x4021da`): their hop times half the width,
  about 10 pixels higher;
- a dialogue's window (`0x401708`, called from within a world function when a trigger in the level opens it): its
  place in thousandths of the width (175 of 640 is 112, of 1136 it was 198), right of the middle.

All three now see the game's own width; the first two run on the wider screen otherwise (its projection's centre
and clip rectangle). Left as they are: where the wider screen draws more of a level (the tile radius), a tile
beyond the 4:3 picture's top edge shows within the middle 640 pixels too (the Ruins' first level).

A teleporter's column of light (2026-12-10, GitHub issue #8 again): stepping into the Hive's teleporter pad
(`OLD_TELE`, the box with the green light at the room's edge; world 3 stage 6 with `world.teleporter_a`) beams
the hero away in a column of light, with a horizontal streak through it. In widescreen the column stood a
margin to the left. It is made by `0x401b22`, which the main loop calls between the world's functions and
which draws only while a teleport runs (about 70 frames): textured quads (0x3e) in the world's buckets,
projected with the 640 pixels. It is a world function now (`WORLD`); found by listing the world buckets'
primitives that no world function made, in that scene the only ones. **It draws something else too** (2026-12-12: taken
for the world's, it stood a margin left of the rucksack): up to four glowing fields a hint lays over the interface
(`0x7fd3b0`, set by `0x51ee10` in thousandths of the screen, drawn by `0x51eac0` as plain quads `0x3a` into bucket 4),
seen when the first item, potion or quest item opens the character menu. They go with the menu (`hint_glow`).

People far out (2026-12-12; Dreamertown's outer town in 21:9 and 32:9): a woman doing a handstand beside a house
came up well inside the picture, at first on her head (upright, that is) and more than twice as large. Two causes.
The characters (people and creatures: pointers at `0x810c80`, their number at `0x8169c0`) are gone through each
frame by `0x457e10` (`0x401ff0`): one farther from the camera (`+0xd4`, the larger of the two axes' distances and
about three eighths of the smaller) than its radius (`+0xd8`, 13 tiles as most are made, 0 for any) neither lives
nor is drawn, while the level's square of tiles, which also bounds them (`0x97d174`, `0x97d0a0`, `0x97bd60`,
`0x97be80`), is widened to 15. Widescreen enlarges the radius by the screen's share during that function, at most
to the square's corners, and puts the game's own back (the saved game asks for it); creatures wake that much
farther away too. And a character is a flat sprite (`0x45a820`) whose size (`+0x102`) comes from two points 9698
units to its left and right, projected as `i16` from the camera: from 23,070 units on (a little over 11 tiles) one
overflows and the size turns negative. The round shadow (`0x45c500`) has the same two points. For a character that
far out the camera is moved 12,288 units towards it while they are drawn, and the projection's translation
(`0x14fc754`, …) makes up for it exactly (the matrix's one is 4096); only the fade by distance (`0x511d20`) is
given the camera's own place. 4:3 shows nobody that far out and is unchanged.

A merchant's trade screen (2026-12-10, issue #8): talking to Torlore in the canyon's camp (world 5 stage 1;
walk at him with Ctrl after his first talk) opens his window with the wares, and selling opens the rucksack on
the right. The pause state is then 0x2840: the character menu's bit 0x40 with 0x2000. Split as the character
menu, the wares and their prices (the split's buckets above y 340, and the left column to the corners' and
boxes' rules) went to the left edge, the window's frame and the merchant's picture stayed in the middle, so the
window stood empty beside them. In the trade screen what lies from x 100 (the window's frame from 102, the life
tubes end at 92) to the middle stays with the window, the rucksack goes to the right edge as the menu's, and
the pointer maps the left half by one margin.

### Heap growth over `binkw32.dll` (2026-12-08)

The guest's dynamic memory starts at `0x02000000` and `binkw32.dll` is mapped at `0x10000000`, 224 MiB above it.
Until `process::map` reserved the images, the heap's address search did not know the DLL, and a long session (about
fifteen level changes with the 37 levels' loads, scripted) let a block overlap the DLL's data: its import for
`QueryPerformanceFrequency` read as `0x442109aa`, and the next `BinkOpen` (any video: a change of worlds, a
crystal's vision) stopped with "not a lifted function". Reproduced and fixed; the same check holds for the web player,
whose guest top is lower. A level change leaves blocks behind, ours: the textures
released ("The PlayStation Vita"); the heap needs about 224 MiB after fifteen levels.

### The boxes' sparkles in the character menu: an original bug, fixed (2026-11-29)

When the four boxes (weapon, spell, defence item, tool) get new items, the game makes them sparkle at the
first opening of the character menu (seen after the developer menu's full equipment, with a new game, then
a level start: the game opens the menu itself for the rucksack's hint). The sparkles (textured quads,
bucket 2) are drawn at the boxes' places while playing (x 32, y 142, 190, 238, 286), also when the menu
has moved the boxes right beside the stat bars (their item pictures, sprites in bucket 9, at x 223), so
they sparkled over the bars' left ends. The same in the original game's 4:3. **Deviation from the
original**, in 4:3 and widescreen alike: with the character menu open (`box_sparkles`), each sparkle over
a box's place while playing moves by as far as that box's item picture lies from it this frame; while
playing that is nothing, so only the menu's sparkles change.

## The Nintendo Switch (2026-12-11)

The port keeps Bevy and wgpu (the sister projects' Switch builds draw with SDL3 and OpenGL ES): Bevy's
renderer on wgpu's OpenGL ES backend over Mesa's EGL and GLES (switch-mesa, nouveau), the shell built as
AsterixObelixRecomp's is (DEVELOPMENT.md, "Nintendo Switch"). What it took:

- **std and its crates.** The getrandom crates (0.3, 0.4) know no Horizon: `--cfg getrandom_backend="custom"`
  and `__getrandom_v03_custom` from libnx's `randomGet`. async-io waits through rustix, whose clock ids are
  4 bytes while devkitA64's newlib has 8 (`clockid_t` an unsigned long; libc is right): Bevy uses only its
  timer, so a stand-in replaces it for the Switch build (`switch/async-io`). memmap2 is not needed there (the
  code runs in place). Bevy's asset reader asks for the program's folder (`current_exe`, unsupported):
  `BEVY_ASSET_ROOT` points it at the RomFS.
- **Thread-local storage.** With the target's `has-thread-local: false` (as in AsterixObelixRecomp) every
  `thread_local!` is a pthread key, and libnx gives a thread twelve (`USER_TLS_BEGIN` 0x180 to its thread
  variables at 0x1E0). Bevy's crates have more: std's key creation then wrote past them into libnx's thread
  variables (its handle at +0x1E4), and the first print of that thread stopped in `mutexUnlock`, read at
  0x20. Native thread-locals with LLVM's emulated TLS (`"tls-model": "emulated"`, as Android and OpenBSD
  have) put them all behind one key (libgcc's `__emutls`).
- **wgpu on Mesa.** wgpu opens `libEGL.so` with `dlopen`: the program answers `dlopen` and `dlsym` itself
  with Mesa's linked EGL (`rc_platform::horizon::egl`). wgpu and wgpu-core build their OpenGL ES backend only
  on the systems they name (`switch/wgpu-horizon.patch` adds Horizon; wgpu-hal's `gles` feature through a
  dependency of rc-platform's). The window: libnx's `NWindow` handed over as an OpenHarmony window handle,
  the one kind whose pointer wgpu's EGL backend passes to `eglCreateWindowSurface` unchanged on every system.
  The default display (Mesa's surfaceless platform hidden from wgpu); a double-buffered window surface
  (wgpu asks for a single buffer where it does not know the platform, which the Switch never shows). Mesa's
  Switch EGL is 1.4 without `EGL_KHR_gl_colorspace`, so wgpu offered no sRGB window format and Bevy wanted an
  sRGB view of a linear one, which OpenGL ES cannot give: the extension is reported and its attribute left
  out, which changes no byte (wgpu copies its own renderbuffer into the window with sRGB conversion off). The
  adapter: "NV120" (the Tegra X1's Maxwell GPU).
- **Shaders not every translator knows.** Mesa's nouveau compiles OpenGL storage buffers to the GPU's
  generic loads (`LD`) and an integer division by a variable to a call of a routine of its own (`JCAL`);
  Nintendo's compiler emits neither (global and constant-buffer loads, inline division), and where a shader
  translator knows neither, the picture stayed black, then the composed frame's colours went wrong. The
  device is made without storage buffers (Bevy batches through uniform buffers), and the resident frame's
  variable divisions are a float quotient corrected to the exact one (`udiv`, bit-identical frames on the
  desktop over 1 100 frames compared). Both run on the console as before. One division was overlooked until
  2026-12-13, in the pass that makes the picture the game reads from a larger one: the saved games' pictures were black there.
- **Memory.** The guest region is 768 MiB on the Switch, allocated at the start and checked (the console
  commits memory as it is allocated; the game's heap grows past 256 MiB over many levels): the program needs
  the whole memory (the homebrew menu over a game), not the album's applet.
- **Input timing.** The touch screen's tap presses the left button once the game has made a frame since the
  pointer moved (it takes the position from window messages, the button from DirectInput): by the game's
  frames, as Bevy on the Switch draws at the display's rate while the game ran at 20 to 35 frames a second
  there. The game's main menu answers no mouse click (on the desktop either): with touch it is the on-screen
  buttons' (✓).
- **The GPU's memory** (2026-12-11; on a console, after a teleport to Steamertown: "DeviceLost", Bevy ended the
  program, and its last words crashed the exit, `_write_r` on a closed file system). The renderer kept the game's
  textures by their count (dropping old ones only past 2048), and a game's pages come again and again as levels
  load them, larger with smooth textures: Dreamertown and Steamertown alone hold more than 160 MiB, and the
  Switch's GPU shares the memory with the guest's 768 MiB and everything else. The textures are kept within a
  budget of bytes now (160 MiB on the Switch, 384 MiB on phones, 1 GiB else; `RC_TEXTURE_BUDGET` in MiB), the
  ones used longest ago dropped first, with the bind groups that hold them. With 8 MiB a run to Steamertown made
  the same picture, pixel for pixel, as without a limit.
- **The window's GPU, waited for** (2026-12-11). The game's renderer draws on Bevy's device (`gpu::share`) and
  waited five seconds for it; then it made a device of its own. When Bevy took longer than that to start, the
  frames' textures, of the renderer's wgpu instance, were handed to Bevy's: their ids name other textures
  there, and wgpu refused the copy of the frame ("Copy of X 0..640 would end up overrunning the bounds of the Source
  texture of X size 1", a 1 × 1 texture of Bevy's), which ended the program in the main menu. A texture of the same
  size in that place would have been copied instead: a wrong picture. The renderer now waits up to a minute (and
  says so after five seconds).

## The PlayStation Vita (2026-12-28)

Rust's own tier-3 target builds std from a nightly without patches (`-Zbuild-std`), VitaSDK's gcc links it. newlib has
no `dup2` there: `log.txt` takes stderr by pointing descriptor 2's entry of its table (`__vita_fdmap`) at the file's.
The game polls its clock in loops that never wait, and the Vita leaves a core to the thread of the highest priority
until it waits: the game's thread runs below the picture's, the buttons' and the sound's. What it took besides:

- **Graphics.** wgpu's least is OpenGL ES 3, so there is a renderer of our own on SceGxm (`platform/src/gpu/vita.rs`).
  The batches, the target kept on the GPU, the front surface's picture read only when the game asks for it (a saved
  game's) and the overlays are as in the browser. The game draws with a colour alone or a texture times a colour, with
  an alpha test "at least" or without (PLAN.md, 2026-12-12), so three programs for fragments and one for vertices do.
  What a stage leaves out is a vertex colour of 1 or a texture read without its alpha; the rims' polygon offset is
  worked out in their vertices. Left out: a second stage, fog, and the 16-bit surface's rounding between two frames
  (what guest memory gets is rounded). The gamma ramp is a brightness, not a curve **(open)**.
- **Programs for the GPU without a compiler.** Homebrew compiles shaders with `libshacccg.suprx`, a file of Sony's that
  each user has to get. The four programs are written as instructions instead (`platform/src/vita/shaders.rs`) and put
  into the library's file format at the start. The encodings and the header's fields were read off compiled programs
  with a disassembler (gxputils). A program without a second part has that end where it begins: four bytes off, its
  length was -1.
- **The first run on a console** (2026-12-28, the maintainer's): both intro videos, which the processor draws, then the
  whole system went off at the first picture of the GPU's. The program that leaves out fragments lacked two things that
  a console needs: the word before a program's code that says where its second phase begins (without it that is the
  first instruction again), and the register `KILL` names, which has to hold a control word of the depth test (`0xe000`,
  a constant behind the uniforms, in a buffer of its own, 19). Both are as Sony's compiler has them now, compared field
  by field with programs known to run on consoles; so is the texture's and the colour's common input. The console
  runs since. The log names the GPU's first work of each kind before it is handed over and is put onto
  the memory card for good each time.
- **Condition variables lose wake-ups.** Two threads handing a turn to each other with VitaSDK's `pthread_cond_*` stood
  still after 420 to 2500 turns; the game's logo video did not get past its first picture, as the game's threads run by
  such turns. The program has these functions itself, on the kernel's semaphores, one for each waiting thread
  (`platform/src/vita/condition.rs`): 20,000 turns each way. The linker takes them for std's `Condvar`, parking and
  rayon alike.
- **Memory.** A program gets 365 MiB at most (`ATTRIBUTE2=12`) and the GPU's own memory beside it. newlib's heap is 288
  MiB, 128 of them the guest's. `binkw32.dll` is lifted for `0x10000000`, beyond them: it has a window of its own
  behind the region (`mem::FAR`). In the converter's packages it is lifted for `0x01c00000` instead (its relocations
  allow it), between the executable's image and the heaps.
- **Released textures stayed** (the question left open under "Heap growth over `binkw32.dll`"): our `Release` only
  counts, and a level's 120 or so textures, 14 to 15 MiB, stayed with each change of level, besides one of
  DirectSound's buffers of 128 KiB. The game itself gives its memory back. On the Vita a texture's pixels go with its
  last reference (`ddraw.rs`, `s_Release`): through all eight worlds the guest's heap stays at 10 MiB in use, 42
  reserved. The other systems, with their larger regions, are as before.
- **Music** is decoded whole, up to 34 MB a track: with its room taken at once, not doubled as it grows.
- **The end.** `exit` takes the C library's memory from the threads that still run: the game ends the process with the
  kernel's call.
- **The converter's code** (`rc-emit-native`'s `arm32`) is 9.0 MiB for the 3,615 functions, rustc's about 11 with the
  program around it.
- **Compared** with the desktop's software renderer at the same frame of a scripted run (virtual clock): worlds 2, 4
  and 7 differ by 0.4 to 0.8 % of the brightness on average (PSNR 34 to 42 dB), nowhere in shape.
- **Decoded textures filled the memory** (the maintainer's console: textures gone after some seconds in Dreamertown, then
  the end): the renderer kept every version of a texture. Old versions go now, and the store has a limit of 40 MiB.
- **Speed** (measured on the maintainer's console, 2026-12-28: 10 frames a second in the game at first, 30 since). The
  processor takes some 2.2 cycles for an instruction. Counted per frame in the game, widescreen: 27.9 million
  instructions at first, 6.5 now. What brought it: the generated code (no checks of accesses, addresses kept, a
  comparison joined with its jump, x87 and divisions without helpers), the game's two functions that project corners in
  Rust (`project.rs`, 14 million calls compared), the drawing and the videos' colours on threads of their own, copies in
  one piece, and "Steady polygons" off by default.
- **From 25 frames a second to 30** (2026-12-31). The count above was one place in Dreamertown; others took 7.6 to 8.1
  million instructions a frame, 37 to 40 ms. Counted from frame 1750 to 1950 of a scripted run, before and after:

  | World, stage | before | after | at 2.2 cycles each |
  |---|---|---|---|
  | 2, 1 | 7.87 million | 5.68 | 28 ms |
  | 1, 12 | 8.10 | 5.82 | 29 ms |
  | 4, 4 | 7.58 | 4.78 | 24 ms |
  | 7, 5 | 7.74 | 6.16 | 31 ms |

  - Direct3D's state was copied for each of some 130 draws as nine trees: flat now (`d3d::Params`), and kept while the game
    sets states to what they are. With fewer lookups of surfaces some 1.3 million, on every system.
  - The game makes Direct3D's vertices of its PlayStation primitives (the table at `0x5816e8`, a function for each kind)
    with a division for each coordinate, 1,650 instructions a quad. The four commonest kinds are done in Rust
    (`primitives.rs`, on 32-bit ARM): 6.5 million primitives compared, the same to the bit.
  - The generator keeps the host address of what a register points at for the accesses around it (`[esp+24]` was two
    instructions each time), and masks no value that only its low bits are taken of: a seventh of the game's own code.
  - The projection divides once a point, not twice (407 million quotients compared).
- **Videos** ran at 10 pictures a second where they have 15 (25 in the first logo), the sound breaking off with them, as
  the same thread makes it. The cost was `ExpandBink` first, then the way to the screen; see "The videos' pictures" and
  "The videos on the Vita". The log says for each 100 pictures what one took (`vita: videos`).
- **(open)** `tools/build-vita` without `--shell` (the lifted code from rustc) fails in `vita-elf-create`: the code reaches too near to the data.

## The videos' pictures (2026-12-28)

`binkw32.dll`'s `ExpandBink` (base + 0x2610) unpacks one picture and gets everything it needs as arguments, so it can be
replaced as a whole: `games/technomage/src/bink_video.rs`, hooked by the manifest (`hooks`, and `low_hooks` for the Vita's
base). All 16 videos are revision `i`, without transparency; anything else goes to the library's own code. The
data begins with the length of the brightness's part, so that and the two colours are unpacked at once on two threads.
The library's tables (factors, orders, Huffman codes) are read in its memory.

- In a block of differences the bit's worth is a byte with a sign: begun at 128 it is negative and stays so as it is
  halved. Six pictures of 22,000 showed it.
- Compared with the library's own code, picture by picture, over all 16 videos (22,000 pictures): identical to the byte
  in x86-64, 32-bit ARM and WebAssembly; the finished frames of four videos likewise.

## The videos on the Vita (2026-12-31)

With `ExpandBink` replaced the videos were still slow on the console. All but the first logo (25) have 15 pictures a second.
Counted with qemu (the ARM program, instructions a picture; 2.2 cycles each at 444 MHz):

| Work | first logo | intro |
|---|---|---|
| the planes to 16 bits, those to 32 | 8.4 million, 41 ms | 5.7 million, 28 ms |
| enlarged to 960 × 544 | 3.5 million, 17 ms | 3.5 million, 17 ms |
| unpacked | 3.8 million, 19 ms | 5.9 million, 29 ms |
| the sound and the library's rest | 4.6 million, 23 ms | 4.6 million, 23 ms |

So half of it was the way to the screen. Now (`games/technomage/src/bink/vita.rs`):

- **The GPU takes the planes** as a texture of three (`YUV420P3`) and makes the colours and the size. The library's tables are
  BT.601's with the brightness from 16 to 235, which the GPU has. The picture never gets into the game's memory: the game
  makes the screen black before and after a video (`0x53cb30`). `BinkCopyToBuffer` still runs, without writing: it
  looks after the sound and leaves pictures out that come late.
- **Unpacked from `BinkNextFrame` on**, on two threads, while the picture before is still to be seen. `BinkDoFrame` makes the
  sound *before* it calls `ExpandBink`, so beginning there would gain nothing. What `ExpandBink` will be given is worked
  out from the library's record of the video and compared when it is called.
- **VitaSDK's `sched_yield` sleeps a millisecond**, and rayon's threads call it whenever they look for work or wait: 1 to 2 ms
  for each `join`. The two threads are our own.
- `RC_VIDEO=cpu` has the processor do it all as before.

## The extended graphics (2026-12-28)

What a frame gives them, counted in dumps of its draws (`platform/src/gpu/effects.rs`):

- **The interface lies nearer than the world.** A vertex's depth is its distance / 4 by a scale, plus an offset (the
  floats at `0x5816a4`, `0x805590`), the interface's that of its bucket: menus below 0.03, the world 0.2 to 0.7, the
  background 0.989. The game draws opaque things first, the interface's among the world's, but these win by their depth
  wherever they come. So the world can be drawn first, the effects over it, then the interface: with every effect at
  nothing the picture is the same to the byte.
- **Lights** are what is drawn adding (blend one, one). No normals and no lamps reach the renderer: a light is a cluster of
  such triangles, a surface's direction comes from its neighbours' depths. A level's tile is 256 units wide as the camera
  sees it. The ground's tiles do not meet quite even, so a direction is taken on the side that goes on in a line.
- **Water** is a half transparent tile over another one that moves; the upper one keeps its place on its texture. It is told by that and by its colour (92 % of its texels blue-green). Where the
  upper one is missing (far out at sea) the lower one is the surface. At the end of what
  is drawn the sea's ground fades out: no ground known is deep water. Seen in Dreamertown and in world 8; the canyon's was not looked at **(open)**.
- **The camera**: the matrix the level's corners are projected with (`0x14fc67c`) is its turn alone, by some 0.1; its place is
  at `0x598ac0` (three `i32`, the world's units by 256; a tile is 2048 wide, y up). With both a place on the screen is one in
  the world: the water's waves, the grass's blades and the lamps stay where they are as the camera moves.
- **Not every adding triangle is a light.** The rings the hero leaves in water and the dust where he lands lie flat on the
  ground without a colour. On shining floors (the Hive's) the game puts a mirror picture of a person: the lowest line of
  the person's texture drawn out long, adding. It is left out, and the floor's texture noted as one that mirrors.
- **A lamp's light on the ground** is in the corners' colours, so it is a square of three tiles by three. The ground around
  a lamp that stands still is dimmed to the colour farther off, and the lamp lights it instead, as much brighter for each
  colour as the game had it.
- **What a texture shows** is in a table, `games/technomage/materials.txt` (`platform/src/gpu/materials.rs`): for each of the
  1018 texture pages of all levels (256 by 256; known by the hash of their texels) a letter for each cell of 8 by 8:
  `G` ground with grass, `S` stone, `P` plant, `W` water, `L` a lamp, `o` anything else. It was made on 2026-12-29 by a
  flight over every level (118 stages; four of the tower's, 8, 9, 11 and 12,
  end the game as they are loaded, a division by zero at `0x41b724` or a call of nothing; they load the files of stage 7 and
  of Shachtown, so no texture is missing; whether the game itself ever goes there is **(open)**) that noted for each
  piece its colours and holes, whether it lies on the ground's grid (corners 2048 / 5 apart, the first at half of that)
  and whether it hangs together with leaves; the lamps were picked by eye. A page that is not in it (another edition's)
  is judged by its colours and holes as before.
- **Stones are not divided** (tried and taken out on 2026-12-29): the game draws only what is turned toward the camera, with
  distances in steps of some 40 units, so a rock's corners can not be known again from frame to frame, and rounded rocks
  leapt as the camera turned. They have a relief from their own pattern instead.
- The game rounds its camera matrix (to 1/400 or so): the way back to the world is that matrix' inverse, not its
  transpose, or grass and waves slide as the camera turns.
- Grass has blades some 118 units wide: narrower ones are less than a pixel and make a moire.
- **A lamp lights a surface's own colour**, not the picture's: the game's light (the corners' colour) is kept beside the
  depth and taken out first, or nothing would be lit where it is dark.
- **People** are flat pictures of one depth, upright: they cast no shade in corners and get none, but a lamp's shadow.
- **Compared**: off, the picture and the speed are those of the version before (OpenGL, 1080p: 134.8 and 135.0 frames a
  second on average of two runs each, which differ by up to 15); on, a third less (134 and 92 in Dreamertown at night). Vulkan (in software), OpenGL and
  Firefox's WebGL2 show the same.
