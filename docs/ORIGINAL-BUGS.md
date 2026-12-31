# Bugs of the original game

What players reported about *TechnoMage* over the years, what the two official patches fixed, and what turned up in
this project: each looked at in the code and, where possible, in the running game (2026-12-12). This project runs
version **1.04**, the last patch. Faults of this port are not listed here; they are in the
[release notes](RELEASE-NOTES.md).

"Reproduced" and "tested" mean a scripted run of this port, which executes the original's code. "From the code" means
read there, not seen in the game.

## Overview

| # | Where | Report | A bug? | Fixed here? |
| --- | --- | --- | --- | --- |
| [1](#1-the-towers-keys-do-not-appear) | Tower, near the laboratory | The copper and silver key do not appear after the ghosts are dead | **Yes**, reproduced | **fixed** (v1.0.6) |
| [2](#2-sparkles-over-the-character-menus-bars) | Character menu | The sparkles for new items lie over the stat bars, not on their boxes | **Yes** | **fixed** (v1.0.0) |
| [3](#3-people-far-out-stand-on-their-heads) | Everywhere, widescreen only | People far out upside down and too large | **Yes**, not visible in the original's 4:3 | **fixed** (v1.0.6) |
| [4](#4-the-towers-torch-door-stays-shut-after-saving-and-loading) | Tower, Dreamertown | Found here: the door of the torch puzzle stays shut after saving and loading twice | **Yes**, reproduced | **fixed** (v1.0.6) |
| [19](#19-weapons-hit-nobody-after-a-charged-blow) | Everywhere, with mysticism 21 | Close combat weapons hit nobody any more, in the last fight above all | **Yes**, reproduced | **fixed** (v1.0.6) |
| [20](#20-the-mouses-buttons-do-nothing-before-the-mouse-has-moved) | Everywhere | Reported here: the mouse's buttons do nothing until the mouse has moved | **Yes**, reproduced | **fixed** (v1.0.6) |
| [22](#22-the-cameras-buttons-do-nothing-in-the-beetle-race) | Forest, the beetle race | Reported here: the camera's buttons do nothing | **Yes**, reproduced, once the mouse has moved | **fixed** (v1.0.6) |
| [23](#23-the-mines-fans-come-back) | Canyon, the mine | The fans that were blown up are back after loading | **Yes**, reproduced, also after leaving the level | **fixed** (v1.0.6) |
| [24](#24-the-beetle-race-does-not-steer-at-high-frame-rates) | Forest, the beetle race | Reported here: the buttons do not steer, the mouse only to the left | **Yes**, reproduced, at 140 to 149 and from 210 frames a second | **fixed** (v1.0.7) |
| [25](#25-the-hero-springs-back-from-walls) | Everywhere | Reported here: the hero and the camera jitter when he walks against a wall | **Yes**, reproduced | **fixed** (v1.1.0) |
| [5](#5-the-dragon-sets-all-of-the-towers-flags) | Tower, the dragon | Found here: all of the world's flags set at once | **Yes**, reproduced, without effect | not fixed |
| [6](#6-the-system-date) | Everywhere | Puzzles and fights depend on the computer's date | **True of 1.00 and 1.02**: their copy protection ([21](#21-the-hidden-copy-protection-of-100-and-102)) | not in 1.04 |
| [7](#7-fiona-cannot-be-beaten-at-dice) | Forest | Fiona always wins at dice | **No**, tested; in 1.00 and 1.02 the protection (21) | not in 1.04 |
| [8](#8-fiona-does-not-hand-over-the-wand) | Forest | Won, but no wand: a typing error in a text file | Not in our releases | – |
| [9](#9-the-hives-spider-cannot-be-killed) | Hive | The big spider cannot be killed | **No**, tested; in 1.00 and 1.02 the protection (21) | not in 1.04 |
| [10](#10-the-ruins-stone-monster-cannot-be-killed) | Ruins | The stone monster cannot be killed | **No**, from the code; in 1.00 and 1.02 the protection (21) | not in 1.04 |
| [11](#11-the-last-enemy-is-reborn-again-and-again) | Ruins, the end | The last enemy is reborn again and again | **No**, from the code | – |
| [12](#12-the-hives-last-bridge-retracts) | Hive | The last bridge retracts | **No**, tested | – |
| [13](#13-the-volcanos-pipe-cannot-be-repaired) | Volcano | The pipe cannot be repaired | **No**, tested; in 1.00 and 1.02 the protection (21) | not in 1.04 |
| [14](#14-the-power-plants-wheel-and-the-dragons-horn) | Steamertown, Canyon | The wheel and the horn are not accepted | **On purpose**: the protection of 1.00 and 1.02 (21) | not in 1.04 |
| [15](#15-six-more-reports) | several | Six more reports | **None found** in our version | – |
| [16](#16-fixed-by-the-official-patches) | several | What patches 1.02 and 1.04 fixed | **Yes** | **fixed** (the project runs 1.04) |
| [21](#21-the-hidden-copy-protection-of-100-and-102) | seven worlds | One puzzle or fight a world cannot be won | **No: a hidden copy protection**, from the code of 1.00 and 1.02 | not in 1.04, which the project runs |
| [17](#17-the-magic-trials-timers-multiply) | Ruins, the trial of magic | Found here: every loading adds a timer, until no other can start | **Yes**, reproduced, without effect | not fixed |
| [18](#18-more-from-the-makers-forum) | several | More reports from the maker's own forum and from players' sites, 2004 to 2007 | **One true**: the mine's fans, see [23](#23-the-mines-fans-come-back); some open | see there |

## Bugs

### 1. The Tower's keys do not appear

*Reported in issue #8, by a player who remembers it from the PlayStation version too.* In the Tower (level 6) two
doors need a copper and a silver key, which appear on the blue pedestals once the ghosts there are dead. Sometimes
they do not, and only an older saved game helps.

**A bug, reproduced.** Walking into the area starts the fight: the game notes "fight running" in the world's state
and starts a timer that looks once a second whether the ghosts of each part are gone, and then shows the keys.
Entering a level clears the timers, but nothing clears the note. So whoever **leaves the level during the fight and
comes back** has no timer, and a new one is not started because the fight is already noted as running. The keys then
never appear, however many ghosts die. The fight closes no door, so this can happen.

| | Keys after the ghosts are gone |
| --- | --- |
| Fought in one go | both appear |
| Left during the fight, came back | neither, also not later |

The note is kept in the saved game, so in the original saving and loading does not help either, only a saved game
from before the fight.

**Fixed here** (v1.0.6): walking into the area with a fight noted but no timer running starts the timer again. That
also helps a saved game where it has happened already: walk into the area once more. Ghosts killed and keys shown or
taken before stay so. Tested: the fight in one go, left and come back to with no key and with the first one taken, and
a state that was stuck.

The maker's forum knew the bug well: in January 2005 the copper or the silver key was missing after the ghosts
(there on the PlayStation), in a later thread the silver one also under 1.04, with an older saved game as the only
sure help.

Whether this is what happened to the reporter is not known; it is the one way found so far. In the code: event
`W_BATTLEENTER` (`0x4df260`), the timer's function `0x4def90`, the note bit 2 of `+0x60` in the Tower's state, the
timers cleared on entry in `0x4dde20`; the fix is `tower_event` in `games/technomage/src/patches.rs`.

### 2. Sparkles over the character menu's bars

When the boxes for weapon, spell, defence and tool get new items, they sparkle at the first opening of the character
menu. The game draws the sparkles where the boxes are while playing, although the menu has moved them, so they lie
over the stat bars. **A bug, in the original's 4:3 as well; fixed here** (v1.0.0): the sparkles follow the boxes.
Details in [RESEARCH.md](RESEARCH.md), "The boxes' sparkles in the character menu".

### 3. People far out stand on their heads

A character's size on the screen overflows a 16-bit number from a little over eleven tiles away, and it turns upside
down and grows. **A bug, but not visible in the original**, whose 4:3 picture does not reach that far. **Fixed
here** (v1.0.6), because widescreen does. Details in RESEARCH.md, "People far out".

### 4. The Tower's torch door stays shut after saving and loading

In the Tower's level 2 a door opens once the right torches on the walls are lit (the marks on the floor tell which).
After saving and loading twice in that level it does not open any more.

**A bug, reproduced.** The Tower and Dreamertown each have eight timers and a count of those in use. Short-lived
timers are left out of a saved game: the game writes a zero over them, which is not its mark for a free one, and
lowers the count. After loading it takes the zero for a timer that has run out, starts the function of the timer
before it, and lowers the count again. Level 2 looks at its torches with such a timer, once a second, so every saved
game made there is affected: after the first loading two of these timers run and one is counted, and the next saved
game has a count below zero, which reads as "all in use". From then on no timer starts, and nobody looks at the
torches.

| Level 2, the right torches lit | Original | Here |
| --- | --- | --- |
| Saved and loaded once | door opens | door opens |
| Saved and loaded twice | **door stays shut** | door opens |

In the original, leaving the level and coming back helps. In Dreamertown the same happens to a game saved within
nine seconds of one fight (its music's timer); only the bell's strokes are missing then, until the next level.

**Fixed here** (v1.0.6): when a saved game is loaded, timers left out of it are free and the count is that of the
timers there are. That also mends saved games whose count is wrong already.

The maker's forum knew the door: in 2005 and 2006 its regulars advised to save and load if it stays shut although the
torches are right ("the game likes to hang there"). That one loading helped is not explained: in our runs loading
is what breaks the door, and reading the rest of its code turned up no second cause. In the code: saving `0x4ddcc0` and
`0x47a190`, the timers each frame `0x4dd630`, the torches `0x4dee00`; the fix is `mend_timers` in
`games/technomage/src/patches.rs`.

### 5. The dragon sets all of the Tower's flags

When the quake after the fight with the dragon ends, one flag should be cleared; the code sets all the others
instead (an "or" where an "and" was meant, `0x4dace9` and `0x4dccb9`), among them "fight running" from bug 1. **A
bug, reproduced, but without effect**: the talk that follows leads straight to the Volcano, and the Tower's flags
are never asked again. Left as it is.

### 19. Weapons hit nobody after a charged blow

*The maker's forum, 2005, in the last fight: "I just don't hit the fellow any more, whatever I do"; "there is a bug
where the close combat weapons simply get stuck in the charged blow"; a charged blow helps, says another.* Holding the
action charges a blow, from a mysticism of 21 on.

**A bug, reproduced** with nothing but keys. The blow charges until the game sees the button let go, and it looks for
that only while the hero is played. Two ways to miss it:

- the action pressed shortly **after a charged blow** and let go at once: the new blow is kept for a moment and begins
  when the button is up already;
- the map or the quest log opened during a blow and the button let go there. (The rucksack and the pause menu do
  no harm.)

The hero then goes on charging by himself. The next press begins a new blow without clearing the charge, and from then
on the game takes every plain blow for a part of a charged one, which hits nobody:

| Five blows at the same enemy | Original | Here |
| --- | --- | --- |
| As usual | some hit | the same |
| After one of the two | **none hits** | some hit |

Only a new charged blow or starting the program again helps. A change of level does not, and neither does loading a
saved game, for the charge is not part of it: that is why one player found that an older saved game "doesn't help
either".

**Fixed here** (v1.0.6): a blow whose button is up is let go before anything is charged. Charging on purpose is as
before, also with the button held while the map is open. In the code: the charging `0x410360` to `0x41060d`, a blow's
start `0x411097`, the charge that stays `0x7fd668`, asked for each blow at `0x528442`; the fix is `blow_let_go` in
`games/technomage/src/patches.rs`.

### 20. The mouse's buttons do nothing before the mouse has moved

*Reported to this project: the left button held in a dialogue does not hurry the text while the pointer is not to be
seen.* The buttons count only while the game shows its pointer, and it shows it after some movements of the mouse and
hides it again at each step by the keyboard or the gamepad. **A bug, reproduced.** The same dialogue, 60 frames on:

| | Original | Here |
| --- | --- | --- |
| Left button held, the mouse moved before | fast | fast |
| Left button held, the mouse not moved, or a direction key used since | **as slow as without** | fast |

**Fixed here** (v1.0.6): a press brings the pointer back, and a button held keeps it. Details in
[RESEARCH.md](RESEARCH.md), "When they count"; the fix is `window_proc` in `games/technomage/src/patches.rs`.

### 22. The camera's buttons do nothing in the beetle race

*Reported to this project ([issue #10](https://github.com/GameRecomp/TechnoMageRecomp/issues/10)): L2 and R2 turn the
camera everywhere but in the race.* There they steer the beetle, as left and right do, and the camera stays behind it; Lisa
gives that as a tip before the race. But while the game shows its pointer, the beetle follows the mouse and these buttons
are not asked: after a few movements of the mouse they did nothing until a direction was pressed. **A bug, reproduced**,
with a gamepad and with Z and X. **Fixed here** (v1.0.6): in the race they put the pointer away, as the directions do.
Steering with the mouse is as it was. The fix is `race_camera` in `games/technomage/src/patches.rs`.

### 23. The mine's fans come back

*A report from the maker's forum (18): loading a saved game brings back the fans that were blown up.* The mine has twelve,
two at its entrance and ten on level 2; they spin until a bomb goes off near them. The game keeps no record of them,
so not only loading but leaving the level was enough: they hung there and span again. Nobody got stuck, for the bomb is
never used up, but each had to be blown up once more. **A bug, reproduced** with a bomb, saved, loaded and left.
**Fixed here** (v1.0.6): which ones were blown up is kept in two bytes of the Canyon's state that no code of the game uses, and
so in the saved game (`fans_blown_up`). On entering the level such a fan lies where it had flown to. Those of a game
saved before are there once more. The fix is `games/technomage/src/fans.rs`.

### 24. The beetle race does not steer at high frame rates

*Reported to this project ([issue #11](https://github.com/GameRecomp/TechnoMageRecomp/issues/11)): the buttons do not steer
the beetle, and the mouse only to the left.* Each frame the game takes 10 parts of the frame's time off the steering and
puts 14 on while the player steers, both cut to whole numbers. From about 210 frames a second on, and from 140 to 149 (a
screen of 144 Hz with vsync), the two are the same number, and nothing is left of the steering. The mouse's share is
rounded down with its sign: to the right it is lost the same way, to the left one more is put on. **A bug, reproduced**
in the race, with the direction keys, Z and X, a gamepad's L2 and R2, and the mouse; computers of 2001 did not draw that
many frames. **Fixed here** (v1.0.7): the steering keeps its fractions and goes in steps of a sixtieth of a second, so the beetle
turns at every frame rate as it did at 60. The fix is `games/technomage/src/race.rs`.

### 25. The hero springs back from walls

*Reported to this project ([issue #12](https://github.com/GameRecomp/TechnoMageRecomp/issues/12)): the hero and the camera
jitter a little when he bumps against walls and objects.* After each step the game looks at the tiles around him
(`0x401d89`). He may go in as far as a limit; past it he is put back by the middle of the cells of a coarse grid that are
in the way, up to a sixth of a tile more than needed. So he walks in for two or three frames, springs back and walks in
again, and the camera, smoothed but not enough, goes with him. **A bug, reproduced** in four worlds: pushing against a
wall for 300 frames he springs back up to 260 times.

**Fixed here** (v1.1.0; with "Steady polygons" on): he stands still at the wall, or goes along it, and so does the
camera. His own place, by which doors, people and scripts go, stays the original's, since the springing also carries him
past corners: a first try that stopped him got stuck at some. Only where he is drawn and what the camera follows is
steadied. Compared over 32 walks against walls in four worlds with and without: his own way is the same in every frame,
he springs back 22 times instead of 3360. The fix is `games/technomage/src/walls.rs`.

Since v1.1.1 also at jagged corners of the grid (reported again after v1.1.0): there the place worked out for him went to
and fro by one to three pixels each frame, 125 times in 270 frames at a tree in Dreamertown, and on uneven ground
his height sprang. He is drawn on a rope of two pixels behind it. Where the game's springing carries him along a wall he
still goes unevenly.

## Not bugs

### 6. The system date

*Russian FAQ: change the date to 5 March 1999 (or the 3rd, 6th, 9th) when the dice, the pipe or the Tower's gate do
not work.* **Right, for versions 1.00 and 1.02:** the day of the week chooses which of five checks their hidden copy
protection makes (21), and those are its places. Version 1.04, and so this project, never asks for the date.

### 7. Fiona cannot be beaten at dice

**Not a bug, tested.** The dice are not random: whoever has the good luck potion in the rucksack when talking to
Fiona wins, everybody else loses. The potion comes from Lonicera, for a full honeycomb. In 1.00 and 1.02 the potion
does not help once the protection (21) has struck.

### 8. Fiona does not hand over the wand

*Russian FAQ: the text file names `$Q_WALL` instead of `$Q_WAND`.* All releases this project uses have `$Q_WAND`.
It may be true of another release.

### 9. The Hive's spider cannot be killed

*Russian FAQ, DxWnd forum: change `F4 01 02` to `01 01 01` in `THEHIVE.RUL` at 0x620.* **Not a bug, tested.** The
value is right: a fixed 500 hit points. In a scripted fight with a well equipped hero (kept alive by the script)
each hit took 50 to 90 of them and the spider died after about eight. The change only leaves it a single hit point.
With a weak weapon the fight is long, which may be where the report comes from. Kerstin's walkthrough has it too: the
spider can be beaten like any enemy, but is now and then invulnerable; an older saved game helps. That is the
protection of 1.00 and 1.02 (21): it gives the spider its hit points back in every frame.

### 10. The Ruins' stone monster cannot be killed

*The same sources: `RUINS.RUL` at 0x880.* **Not a bug, from the code**: the same kind of value, a fixed 2700 hit
points, more than five times the spider's. The fight itself was not tested. In 1.00 and 1.02 the protection (21)
renews its hit points as it does the spider's.

### 11. The last enemy is reborn again and again

*Russian FAQ: "maybe insert the last key?"* **Not a bug, from the code.** The last fight has four waves, with a
line of Dagomar's between them, and goes on to the end after the fourth. No key is involved.

### 12. The Hive's last bridge retracts

*Russian FAQ: go back, extend it again, take another route.* **Not a bug, tested.** It is the puzzle: each control
moves up to three bridges at once, and one that is out goes in again. A bridge switched five times in a row went out
and back each time. The FAQ's advice is the solution. A second report is another place, the Hive's level 7: behind
the hidden door a bridge should come out when the hero jumps on the second pillar, and did so only after an older
saved game was loaded (18).

### 13. The Volcano's pipe cannot be repaired

*Russian FAQ: change the date; DxWnd forum: the lump of metal does nothing.* **Not a bug, tested.** The pipe needs
the **flattened** bucket in the rucksack, nothing else; the bucket is flattened in the stable. With it the pipe is
mended and the worker says his thanks, without it Melvin remarks on the broken pipe. In 1.00 and 1.02 he remarks on it
with the bucket too once the protection (21) has struck, and there the date does play a part (6).

## Not found in our version

### 14. The power plant's wheel and the dragon's horn

*DxWnd forum, German 1.04: Melvin says the steering wheel is missing; the dragon refuses Cohoch-Ran's horn.* The
forum gives the bytes of both saved games, and in both the item was there: in the rucksack, with a count of one, and
the quest at the right stage.

**Not in our version, tested** with those states, the hero standing before the pump and the dragon and using the
action key. The wheel is fitted (without it Melvin says that it is missing, as he should), and the quest's flags are
then the very ones the forum's user wrote into the saved game by hand. The dragon takes the horn and gives the blue
lens.

So the program of those who reported it did not see items that were there: this is the **copy protection of 1.00 and
1.02** (21). The maker knew the question: its own technical FAQ (January 2001) has "I cannot fit the steering wheel in
Steamertown, in Shachtown the pipe cannot be mended, and so on", and answers only that the installation should be
checked with the patch's diagnosis program. The forum's user names version 1.04, whose program has nothing of it; an
older program over 1.04's data would do exactly this, always (21), but which one they had is not known.

### 15. Six more reports

Reported without many details. Scripts went to each place or started its scene, the race aside, which
was only read in the code; none showed the fault.

| Where | Report | Tested here |
| --- | --- | --- |
| Tower, the way to the glasses | The green field in front of a door closes too fast, 7 strikes in the German version and 12 in another; also "always a few metres ahead of me", in spite of the fast shoes | From the code, not played: after the last of level 5's four beam switches the way is open for 6.5 seconds, about 12 strikes. The code also has 3.5 seconds, which are the **7**, for when a certain variable is set: the copy protection of 1.00 and 1.02 sets it (21), nothing in our program does. So it is the long time here. (The similar fields in Steamertown's crypt were tested: 5, 6 and 12 seconds) |
| Volcano, merchants' town | Crash after the bomb at the wall | The scene plays to its end, and the pipe behind the wall can be mended |
| Ruins | The golden doors do not open | Which doors is not said. The one that opens by six switches does, if each is reached in time after the one before (5 to 13 seconds); otherwise all go back |
| Canyon | The old man (Dagomar) does not appear after the rock is opened with the blue stone | He appears and hands over the red lens. He waits at a place up on the rocks, not at the opened one |
| Steamertown | The game freezes in one house | All streets and houses, by day and by night, the action key pressed before the figures there (up to 24 a level): no freeze. Probably one of 1.02's fixes |
| Forest | The beetle race's speed seems random | It partly is, from the code: the opponents get a random change of speed on their way |

### 16. Fixed by the official patches

As the patches' own pages list it, all of it contained in version 1.04:

- **1.02:** gaps between polygons; a second graphics card in the setup; less memory; reading the CD at a level
  change; the videos from the CD after a full installation; crashes with power saving; parts of the map uncovered
  wrongly; an important key missing in the Tower; timed events failing or not saved; the crypt's exit door; a crash
  when talking to Steamertown's guards at night; torches burning 5 instead of 2 minutes; the fairies' race easier.
- **1.04:** items vanishing from the rucksack, wrong dialogues and doors that did not open; faults in the levels'
  data. Saved games of older versions are converted.

The key 1.02 speaks of is not named. Bug 1 is still in the original's 1.04.

### 21. The hidden copy protection of 1.00 and 1.02

*Is the wheel that does not fit a protection against copies?* **Yes.** Versions 1.00 and 1.02 check themselves when a
world begins and say nothing if a check fails. They set a mark, and one thing in that world can no longer be done:

| World | What the mark does |
| --- | --- |
| Forest | Fiona wins at dice in spite of the good luck potion (7) |
| Hive | the big spider gets its hit points back in every frame (9) |
| Steamertown | the steering wheel is "missing", with the wheel in the rucksack (14) |
| Canyon | the dragon does not see Cohoch-Ran's horn (14) |
| Tower | the green field on the way to the glasses closes after 3.5 instead of 6.5 seconds (15) |
| Volcano | the pipe is not mended, with the flattened bucket (13) |
| Ruins | the stone monster gets its hit points back (10) |

Always checked are the checksums of ten small programs, which lie among the levels as `Lev/*.LVL`, and of a part of ten
level files. One of five further checks is **chosen by the day of the week**, from a different start in most worlds: the
size of a level file; a hidden copy of one of the `.LVL` programs in a level file; pieces of the videos and the speech, or
of the music and the speech, on the CD; and the game's program, byte by byte, against a disguised copy of the original one
(`DATA.OVL`). So a changed program (without its CD check, say) was found out on one or two days of the week only, and
setting the date helped (6). In the Forest, the Canyon and the Volcano that day is Thursday; none of the four dates the
Russian FAQ recommends is one.

**It could hit honest players too:** a damaged file fails the same checks. And 1.04's level files no longer contain the
hidden copies, so an older program over 1.04's data fails always.

**What the diagnosis program does** (`TM_Diagnostic.exe`, with patch 1.04): it compares 163 installed files and, if asked to,
82 on the CD with the sizes and checksums of the German 1.00, 1.02 and 1.04, and copies the CD's again if they are damaged.
It knows nothing of the protection and does not mention it. The FAQ's advice was right for a damaged installation, and
silent about the other cause.

**Version 1.04 has none of it** (the project runs that one for every language): the checks and the marks are gone from the
program, only some files are still installed and the Tower's short time is still in the code. Found by reading the
programs, not by playing 1.00 or 1.02; the lists were checked against the German 1.00's files, and all agree
(2026-12-12). Details in [RESEARCH.md](RESEARCH.md), "The hidden copy protection".

### 17. The magic trial's timers multiply

In the Ruins' trial of magic a timer looks at the twelve torches once a second and starts itself again. It is kept
in a saved game, but entering the level starts one as well, also when a saved game is loaded. So every loading adds
one. The Ruins have room for five timers. **A bug, reproduced:**

| Loaded in this room | Torch timers | Places left for others |
| --- | --- | --- |
| not yet | 1 | 4 |
| once | 2 | 3 |
| three times | 4 | 1 |
| four times or more | 5 | **none** |

**The player notices nothing of it**, so it is left as it is (examined 2026-12-12):

- Nothing else in this level could miss a place. The only other timer takes the hero's weapons, defence and tools away
  a moment after the trial is entered; it starts only when the level is entered through its door, and then all five
  places have just been cleared. The timers of the other trials do not occur here.
- The puzzle is solved all the same. With one timer and with all five the six right torches were lit in a scripted
  run: the same marks in the world's state, every object in the same place.
- Once it is solved, all of them end, loading starts no new one, and another level begins with five free places.

In the code: the check `0x4ae150`, entering `0x4ac1d0` (this level from `0x4ad2a4`), the other timer's `0x4ae400`, the
timers each frame from `0x4a9a67`.

### 18. More from the maker's forum

Sunflowers' own forum is gone; some of it is in the web archive. Some there played the cover CD's version, the same
program as here. Which version a report is from is mostly not said:

| Where | Report | Looked at here |
| --- | --- | --- |
| Everywhere | Close combat weapons get stuck in the charged blow | A bug, see [19](#19-weapons-hit-nobody-after-a-charged-blow) |
| Hive, level 7 | The bridge at the second pillar does not come out; an older saved game helps | **Not reproduced**: the level's two bridges come out when asked to and stay out, also saved half way out, loaded, or left and come back to. What asks them at the pillar was not tried |
| Forest | Fiona is not beaten in spite of the potion, and some days later she is. The player had played without the potion before | **Not a bug, from the code**: the potion is looked for anew at every talk with her, a game lost before is not remembered |
| Canyon, the mine (the Russian FAQ says "Volcano") | Loading a saved game brings back the fans that were blown up and puts the levers of the two machines back | **Tested: true for the fans**, see [23](#23-the-mines-fans-come-back). The levers and the machines stay as they were, saved, loaded or left. Only the second machine's levers go back, if both are pulled before the first machine is where it belongs |
| Ruins, the switch race | "I have the feeling that the clock runs even faster" after loading a game saved during the race | **Not a bug in practice**: loading keeps the time that was left. A new attempt is cut short (3 seconds instead of 12) if the one before is still running out, but nobody is back at the first switch that soon |
| Forest, the races | With a saved game of another version of the game the wrong fairy stands at the beetles' race, and old quests are in the log; in another one the switch race's first chamber could not be reached | Not examined; 1.04 says that it converts older saved games |
| several | Known by their titles only: potions that activate themselves; a game that cannot be saved; the game hanging in the Forest; dynamite that does not go off in Steamertown's mine; "Does the patch help against levers that no longer work, too?" | **Open** |

A report of the trial of magic's door, listed here before, was about the Tower's torch door (4): the answer about
saving and loading names the marks on that door's floor.

## Sources

[Patch 1.02](https://web.archive.org/web/20010128001100/http://www.technomage.de:80/german/downloads/patch.html) and
[patch 1.04](https://web.archive.org/web/20010406082413/http://www.technomage.de:80/german/downloads/patch2.html)
(the maker's pages), the
[DxWnd forum](https://sourceforge.net/p/dxwnd/discussion/general/thread/a0278bfe66/), the
[Russian FAQ](https://web.archive.org/web/20080315191503/http://www.ag.ru/cheats/technomage_return_of_eternity/14000)
by Leonid Shestakov with BEFAR's additions,
[My Abandonware](https://www.myabandonware.com/game/technomage-return-of-eternity-nbe), the maker's
[technical FAQ](https://web.archive.org/web/20010124044800/http://www.technomage.de:80/german/faq/index.html) and its
forum ([the keys](https://web.archive.org/web/20050802110422/http://forum.sunflowers.de:80/archive/index.php/t-3548.html),
[the weapons](https://web.archive.org/web/20051004043746/http://forum.sunflowers.de:80/archive/index.php/t-3792-p-4.html),
the torches [in 2005](https://web.archive.org/web/20050409002730/http://forum.sunflowers.de:80/showthread.php?t=3976&amp)
and [2006](https://web.archive.org/web/20060514065207/http://forum.sunflowers.de:80/showthread.php?t=6476),
[the races](https://web.archive.org/web/20070529144832/http://forum.sunflowers.de:80/showthread.php?s=251458c076f4280b026c59f0eda4d25a&t=17568)),
[Kerstin's walkthrough](https://www.kerstins-spieleloesungen.de/loesungen/techno/techno.htm),
[mogelpower.de](https://www.mogelpower.de/forum/thread.php?thread_id=261695),
[adventurespiele.net](https://www.adventurespiele.net/module-pnForum-viewtopic-topic-40-start-15.htm) and
[issue #8](https://github.com/GameRecomp/TechnoMageRecomp/issues/8).
