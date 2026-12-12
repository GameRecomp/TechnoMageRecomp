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
| [5](#5-the-dragon-sets-all-of-the-towers-flags) | Tower, the dragon | Found here: all of the world's flags set at once | **Yes**, reproduced, without effect | not fixed |
| [6](#6-the-system-date) | Everywhere | Puzzles and fights depend on the computer's date | **No** | – |
| [7](#7-fiona-cannot-be-beaten-at-dice) | Forest | Fiona always wins at dice | **No**, tested | – |
| [8](#8-fiona-does-not-hand-over-the-wand) | Forest | Won, but no wand: a typing error in a text file | Not in our releases | – |
| [9](#9-the-hives-spider-cannot-be-killed) | Hive | The big spider cannot be killed | **No**, tested | – |
| [10](#10-the-ruins-stone-monster-cannot-be-killed) | Ruins | The stone monster cannot be killed | **No**, from the code | – |
| [11](#11-the-last-enemy-is-reborn-again-and-again) | Ruins, the end | The last enemy is reborn again and again | **No**, from the code | – |
| [12](#12-the-hives-last-bridge-retracts) | Hive | The last bridge retracts | **No**, tested | – |
| [13](#13-the-volcanos-pipe-cannot-be-repaired) | Volcano | The pipe cannot be repaired | **No**, tested | – |
| [14](#14-the-power-plants-wheel-and-the-dragons-horn) | Steamertown, Canyon | The wheel and the horn are not accepted | **Not in our version**, tested | – |
| [15](#15-six-more-reports) | several | Six more reports | **None found** in our version | – |
| [16](#16-fixed-by-the-official-patches) | several | What patches 1.02 and 1.04 fixed | **Yes** | **fixed** (the project runs 1.04) |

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
timers there are. That also mends saved games whose count is wrong already. In the code: saving `0x4ddcc0` and
`0x47a190`, the timers each frame `0x4dd630`, the torches `0x4dee00`; the fix is `mend_timers` in
`games/technomage/src/patches.rs`.

### 5. The dragon sets all of the Tower's flags

When the quake after the fight with the dragon ends, one flag should be cleared; the code sets all the others
instead (an "or" where an "and" was meant, `0x4dace9` and `0x4dccb9`), among them "fight running" from bug 1. **A
bug, reproduced, but without effect**: the talk that follows leads straight to the Volcano, and the Tower's flags
are never asked again. Left as it is.

## Not bugs

### 6. The system date

*Russian FAQ: change the date to 5 March 1999 (or the 3rd, 6th, 9th) when the dice, the pipe or the Tower's gate do
not work.* **Not so.** The game never asks for the date, and its random numbers always start from the same value.
That it seemed to help comes from trying again.

### 7. Fiona cannot be beaten at dice

**Not a bug, tested.** The dice are not random: whoever has the good luck potion in the rucksack when talking to
Fiona wins, everybody else loses. The potion comes from Lonicera, for a full honeycomb.

### 8. Fiona does not hand over the wand

*Russian FAQ: the text file names `$Q_WALL` instead of `$Q_WAND`.* All releases this project uses have `$Q_WAND`.
It may be true of another release.

### 9. The Hive's spider cannot be killed

*Russian FAQ, DxWnd forum: change `F4 01 02` to `01 01 01` in `THEHIVE.RUL` at 0x620.* **Not a bug, tested.** The
value is right: a fixed 500 hit points. In a scripted fight with a well equipped hero (kept alive by the script)
each hit took 50 to 90 of them and the spider died after about eight. The change only leaves it a single hit point.
With a weak weapon the fight is long, which may be where the report comes from.

### 10. The Ruins' stone monster cannot be killed

*The same sources: `RUINS.RUL` at 0x880.* **Not a bug, from the code**: the same kind of value, a fixed 2700 hit
points, more than five times the spider's. The fight itself was not tested.

### 11. The last enemy is reborn again and again

*Russian FAQ: "maybe insert the last key?"* **Not a bug, from the code.** The last fight has four waves, with a
line of Dagomar's between them, and goes on to the end after the fourth. No key is involved.

### 12. The Hive's last bridge retracts

*Russian FAQ: go back, extend it again, take another route.* **Not a bug, tested.** It is the puzzle: each control
moves up to three bridges at once, and one that is out goes in again. A bridge switched five times in a row went out
and back each time. The FAQ's advice is the solution. A second report, of a bridge that extended only after loading
an older saved game, gives no details; no cause was found.

### 13. The Volcano's pipe cannot be repaired

*Russian FAQ: change the date; DxWnd forum: the lump of metal does nothing.* **Not a bug, tested.** The pipe needs
the **flattened** bucket in the rucksack, nothing else; the bucket is flattened in the stable. With it the pipe is
mended and the worker says his thanks, without it Melvin remarks on the broken pipe. The date plays no part (6).

## Not found in our version

### 14. The power plant's wheel and the dragon's horn

*DxWnd forum, German 1.04: Melvin says the steering wheel is missing; the dragon refuses Cohoch-Ran's horn.* The
forum gives the bytes of both saved games, and in both the item was there: in the rucksack, with a count of one, and
the quest at the right stage.

**Not in our version, tested** with those states, the hero standing before the pump and the dragon and using the
action key. The wheel is fitted (without it Melvin says that it is missing, as he should), and the quest's flags are
then the very ones the forum's user wrote into the saved game by hand. The dragon takes the horn and gives the blue
lens.

So the program of those who reported it did not see items that were there. The good luck potion at Fiona's (7) is
the same case: there, too, the saved game had it. Other versions did not show it. Why is not known. The German
retail version has a copy protection, which the cover CD's version used here has not, and altered programs go
around; that one of the two is behind it is only a guess.

### 15. Six more reports

Reported without many details. Scripts went to each place or started its scene, the race aside, which
was only read in the code; none showed the fault.

| Where | Report | Tested here |
| --- | --- | --- |
| A tomb, after pulling a lever | The green force field closes too fast, 7 strikes in the German version and 12 in another | Such fields are in Steamertown's crypt, not in the Tower. The first stays open for six seconds, which are the **12** strikes; the others in the game for 5, 10 and 12 seconds. None has 7 |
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

## Sources

[Patch 1.02](https://web.archive.org/web/20010128001100/http://www.technomage.de:80/german/downloads/patch.html) and
[patch 1.04](https://web.archive.org/web/20010406082413/http://www.technomage.de:80/german/downloads/patch2.html)
(the maker's pages), the
[DxWnd forum](https://sourceforge.net/p/dxwnd/discussion/general/thread/a0278bfe66/), the
[Russian FAQ](https://web.archive.org/web/20080315191503/http://www.ag.ru/cheats/technomage_return_of_eternity/14000)
by Leonid Shestakov with BEFAR's additions,
[My Abandonware](https://www.myabandonware.com/game/technomage-return-of-eternity-nbe),
[adventurespiele.net](https://www.adventurespiele.net/module-pnForum-viewtopic-topic-40-start-15.htm) and
[issue #8](https://github.com/GameRecomp/TechnoMageRecomp/issues/8).
