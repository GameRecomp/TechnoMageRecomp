// SPDX-License-Identifier: MIT
//! The current world's script state (block offsets 0x73c4..0x74c4), one layout per world,
//! worked out from the world scripts (their entry, leave and save functions and the code that
//! writes and compares each value with the dialogues, quest log entries and objects it goes
//! with). Values the analysis could not settle say so; bytes no code reads are named unused.

use crate::schema::{Label, Ty};

/// Bytes of state each world keeps (index: world 1..=8); the rest of the 256 are zero.
pub const LEN: [usize; 9] = [0, 0x94, 0xbc, 0x17, 0x100, 0xbc, 0x88, 0xd8, 0xf8];

/// A field of a world's state: offset in it, type, name (below `world.`), label, meaning.
#[derive(Debug, Clone)]
pub struct WField {
    pub off: usize,
    pub ty: Ty,
    pub name: String,
    pub label: Label,
    pub doc: String,
}

struct L(Vec<WField>);

impl L {
    fn f(
        &mut self,
        off: usize,
        ty: Ty,
        name: impl Into<String>,
        doc: impl Into<String>,
    ) -> &mut Self {
        self.l(off, ty, name, Label::None, doc)
    }

    fn l(
        &mut self,
        off: usize,
        ty: Ty,
        name: impl Into<String>,
        label: Label,
        doc: impl Into<String>,
    ) -> &mut Self {
        let mut name: String = name.into();
        // `name?`: yes or no (0 or 1).
        let label = if name.ends_with('?') {
            name.pop();
            Label::YesNo
        } else {
            label
        };
        self.0.push(WField {
            off,
            ty,
            name,
            label,
            doc: doc.into(),
        });
        self
    }

    fn unused(&mut self, off: usize, n: usize) -> &mut Self {
        let ty = if n == 1 { Ty::U8 } else { Ty::Bytes(n) };
        self.l(
            off,
            ty,
            format!("unused_{off:02x}"),
            Label::Unused,
            "unused: no code reads or writes it",
        )
    }

    /// `n` timer slots from offset 0: an event id (`empty` when free), a countdown in 1/480 s
    /// (the event fires at <= 0) and the event's argument.
    fn timers(&mut self, n: usize, empty: &str, events: &str) -> &mut Self {
        for i in 0..n {
            let b = 12 * i;
            self.f(
                b,
                Ty::U32,
                format!("timers[{i}].event"),
                format!("timer slot {i}: event id ({empty} = free){events}"),
            );
            self.l(
                b + 4,
                Ty::I32,
                format!("timers[{i}].countdown"),
                Label::Time,
                format!("timer slot {i}: countdown in 1/480 s; the event fires at <= 0"),
            );
            self.f(
                b + 8,
                Ty::U32,
                format!("timers[{i}].arg"),
                format!("timer slot {i}: the event's argument"),
            );
        }
        self
    }

    /// A shop of `n` entries from offset 0.
    fn shop(&mut self, n: usize, name: &str) -> &mut Self {
        for i in 0..n {
            let b = 5 * i;
            self.l(b, Ty::I8, format!("shop[{i}].item"), Label::ShopItem, format!("{name} entry {i}: item type (the trade screen's own numbering; 127 ends the list, read up to 16 entries)"));
            self.f(b + 1, Ty::U8, format!("shop[{i}].stock"), format!("{name} entry {i}: units on offer (0 hides the entry); a purchase takes a pack: 10 for ammunition, 5 for chalk, else 1"));
            self.f(b + 2, Ty::U8, format!("shop[{i}].holds_at_most"), format!("{name} entry {i}: the most the merchant holds when buying back (selling needs stock < holds_at_most)"));
            self.f(
                b + 3,
                Ty::U8,
                format!("shop[{i}].price_in_5_gold"),
                format!("{name} entry {i}: price of a pack in 5 gold"),
            );
            self.f(
                b + 4,
                Ty::U8,
                format!("shop[{i}].pays_in_5_gold"),
                format!(
                    "{name} entry {i}: what he pays for a pack in 5 gold (255: he does not buy it)"
                ),
            );
        }
        self
    }

    /// Bytes each a flag or stage, named `name[i]`.
    fn bytes(&mut self, off: usize, names: &[(&str, &str)]) -> &mut Self {
        for (i, (n, d)) in names.iter().enumerate() {
            self.f(off + i, Ty::U8, *n, *d);
        }
        self
    }

    /// Sorted, checked to cover `len` bytes, the rest of the 256 as `beyond`.
    fn finish(mut self, world: &str, len: usize) -> Vec<WField> {
        self.0.sort_by_key(|f| f.off);
        let mut at = 0;
        for f in &self.0 {
            assert_eq!(
                f.off, at,
                "{world}: {} at {:#x}, expected {at:#x}",
                f.name, f.off
            );
            at += f.ty.size();
        }
        assert_eq!(at, len, "{world}: covers {at:#x} of {len:#x}");
        if len < 0x100 {
            self.0.push(WField {
                off: len,
                ty: Ty::Bytes(0x100 - len),
                name: "beyond".into(),
                label: Label::Unused,
                doc: format!("past the {world} state ({len:#x} bytes): always zero"),
            });
        }
        self.0
    }
}

/// The events of the world timers by world, stage (0: any) and id, from the functions each level
/// registers for them.
const EVENTS: &[(u8, u8, i64, &str)] = &[
    (1, 0, 0x00a, "mystic_music"),
    (1, 0, 0x100, "bell_strikes"),
    (6, 2, 0x001, "switches_are_checked"),
    (6, 4, 0x100, "library_door_shuts"),
    (6, 5, 0x101, "ritual_glow_ends"),
    (6, 5, 0x102, "beam_area_5_starts"),
    (6, 5, 0x103, "inner_doors_open"),
    (6, 5, 0x105, "bomb_ticks"),
    (6, 6, 0x101, "laboratory_fight_goes_on"),
    (8, 3, 0x001, "torches_are_checked"),
    (8, 4, 0x002, "test_takes_equipment"),
    (8, 5, 0x002, "test_takes_equipment"),
    (8, 5, 0x003, "mysticism_platforms_move"),
    (8, 5, 0x004, "bomb_ticks"),
    (8, 6, 0x001, "thrown_fish_is_gone"),
    (8, 7, 0x002, "test_takes_equipment"),
    (8, 9, 0x001, "parrot_is_quiet_again"),
    (8, 9, 0x002, "lever_goes_back"),
    (8, 10, 0x003, "dungeon_platforms_move"),
    (8, 10, 0x004, "bomb_ticks"),
    (8, 10, 0x005, "timed_switch_goes_back"),
];

/// The name of timer event `id` in `stage` of `world`.
pub fn event_name(world: u8, stage: u8, id: i64) -> Option<&'static str> {
    EVENTS
        .iter()
        .find(|e| e.0 == world && (e.1 == 0 || e.1 == stage) && e.2 == id)
        .map(|e| e.3)
}

/// The id of the timer event called `name` in `stage` of `world`.
pub fn event_id(world: u8, stage: u8, name: &str) -> Option<i64> {
    EVENTS
        .iter()
        .find(|e| e.0 == world && (e.1 == 0 || e.1 == stage) && e.3 == name)
        .map(|e| e.2)
}

/// The layout of `world`'s state (empty for a world outside 1..=8).
pub fn layout(world: u8) -> Vec<WField> {
    match world {
        1 => dreamer(),
        2 => steamer(),
        3 => thehive(),
        4 => forest(),
        5 => canyon(),
        6 => tower(),
        7 => vulcano(),
        8 => ruins(),
        _ => Vec::new(),
    }
}

const DAY_QUESTS: &[&str] = &["books", "rose", "balloon", "fern", "sandwich", "wine"];
const TOWN_INFO: &[&str] = &["earthquake", "shach", "danny", "races", "law"];

fn dreamer() -> Vec<WField> {
    let mut l = L(Vec::new());
    l.timers(8, "0xdeadbeef", "; 0x100 the bell (arg: strikes left), 0xa the mystic music (not kept in a save: the save drops ids 1..0xff)");
    l.f(0x60, Ty::U8, "is_night?", "0 day, 1 night (set in the tutorial room once the combat tutorial is beaten and the COMPASS held): the town's doors lead to the night town, the day quest log entries go, people say their night lines");
    l.f(
        0x61,
        Ty::U8,
        "clock_hour",
        "0..6: +1 a day quest finished; the clock's picture and the bell's strikes",
    );
    l.l(0x62, Ty::U8, "day_quests_done", Label::Flags(DAY_QUESTS), "day quests done (BOOKS: the book to Librarius, ROSE: Saris, BALLON: Danny, FERN: Salik, STULLE: Larisa, WINE: Hernt); all six (0x3f): the uncle's note goes, his door opens");
    l.l(0x63, Ty::U8, "town_news_heard", Label::Flags(TOWN_INFO), "the town's news heard (QUAKE: guards, Sandem, Firna; SHACH: guard 2, Listach, Glacnore; DANNY: Danny, Klarisa, the old man, Ansgar; RACES and LAW: the books, Sabrina, Salik); all five (0x1f): the messengers come");
    l.l(
        0x64,
        Ty::U8,
        "day_quests_rewarded",
        Label::Flags(DAY_QUESTS),
        "day_quests_done when last rewarded: each new bit gives 1000 experience",
    );
    l.l(
        0x65,
        Ty::U8,
        "town_news_rewarded",
        Label::Flags(TOWN_INFO),
        "town_info when last rewarded: each new bit gives 400 experience",
    );
    l.bytes(0x66, &[
        ("talked_to_drunkard?", "1 = the drunkard talked to (adds QUESTLOG_FINDKEY)"),
        ("talked_to_danny?", "1 = Danny talked to (QUESTLOG_BALLON); done is day_quests_done BALLON"),
        ("hernt_quest_stage", "0 not talked to, 1 wants wine (QUESTLOG_WINE), 2 wine brought (WINE done, clock + 1)"),
        ("salik_quest_stage", "0 not talked to, 1 wants a fern (QUESTLOG_FERN), 2 fern brought (FERN and LAW, clock + 1); the shadow fern gives Q_FARN below 2"),
        ("bacchus_quest_stage", "0 not met, 1 met (FINDKEY done), 2 wine bought (5 gold; needs hernt 1)"),
        ("talked_to_larisa?", "1 = Larisa talked to (QUESTLOG_STULLE)"),
        ("talked_to_talissa?", "0 = Talissa's first line, else her second (nothing in the world script sets it)"),
        ("talked_to_saris?", "1 = Saris talked to"),
        ("sabrina_talk_stage", "0 = Sabrina's first line (sets town_info RACES), 1 = her last"),
        ("vesnegg_rat_quest_stage", "the night's rats: 0 not talked to, 1 told, rats left, 2 all rats dead, 3 thanked (QUESTLOG_RATS done)"),
        ("sengarn_has_thanked?", "1 = Sengarn thanked the hero (needs BOOKS)"),
        ("talked_to_librarius?", "1 = Librarius talked to (QUESTLOG_BOOKS)"),
        ("talked_to_bellboy?", "1 = the bellboy talked to"),
        ("rissen_quest_stage", "0 not met, 1 met (GOUNCLE done), 2 sent to the cellar for the compass (needs messenger_came; QUESTLOG_COMPASS), 3 at night sent to his mother (COMPASS done)"),
        ("firna_quest_stage", "0 not met, 1 met by day (adds GOUNCLE, town_info QUAKE), 2 found at night (FINDMOTHER done, QUESTLOG_TRANQ added)"),
        ("syrandoron_quest_stage", "0 not met, 1 met, 2 Glacnore's news passed on (needs glacnore 2)"),
        ("weapon_hint_shown?", "1 = the weapon hint shown (WP_DAGGER held)"),
        ("silver_key_taken?", "1 = KEY_SILVER picked up (the key is gone on later visits)"),
        ("quest_item_hint_shown?", "1 = the quest item hint shown"),
        ("usable_item_hint_shown?", "1 = the usable item hint shown"),
        ("tutorial_hint_due?", "1 = the next tutorial hint shows (set on entering any DREAMER level but the first)"),
        ("tutorial_hint_step", "0..5: 0 the map, 2 the map's shortcut, 4 experience, 1 and 3 silent, 5 done"),
        ("glacnore_quest_stage", "0 not met (sets town_info SHACH), 1 wants 5 gold, 2 paid, news bought"),
        ("guard_3_asleep?", "1 = the tranquilliser given to Firna: guard 3 sleeps, the back door lets through"),
        ("messenger_has_come?", "1 = a messenger scene played (people say to go to the uncle; rissen can reach 2)"),
        ("combat_tutorial_stage", "0 not started, 1 running (its doors shut, enemies), 2 beaten (its door opens)"),
        ("idle_hint_stage", "level 5's idle hint: 0 off, 1 armed, 2 shown or cancelled"),
    ]);
    l.unused(0x81, 3);
    l.l(
        0x84,
        Ty::I32,
        "idle_hint_countdown",
        Label::Time,
        "1/480 s, from 7200 (15 s); the hint shows at <= 0 while the hero stands still",
    );
    l.f(
        0x88,
        Ty::I32,
        "idle_hint_hero_x",
        "the hero's x when the hint was armed (moving cancels it)",
    );
    l.f(
        0x8c,
        Ty::I32,
        "idle_hint_hero_z",
        "the hero's z when the hint was armed",
    );
    l.f(
        0x90,
        Ty::U8,
        "timers_in_use",
        "timer slots in use, 0..8 (no more are taken at 8)",
    );
    l.unused(0x91, 3);
    l.finish("DREAMER", 0x94)
}

/// Who has a first and a second line in Steamertown, in the state's order.
const TALKERS: [&str; 16] = [
    "townsman_1",
    "townsman_2",
    "townsman_3",
    "townsman_4",
    "townswoman_1",
    "townswoman_2",
    "townswoman_3",
    "townswoman_4",
    "inn_guest_2",
    "nurse_1",
    "nurse_2",
    "victim",
    "mostik",
    "rulof",
    "nanda",
    "grimhilde",
];

const STEAMER_FLAGS: &[&str] = &[
    "spooky_scene_played",
    "miners_overheard",
    "all_corks_in_place",
    "crypt_c_cleared",
    "asfulo_caught_hero",
    "control_wheel_fitted",
    "oil_applied",
    "tanks_balanced",
    "left_house_2_with_oil_can",
    "diary_read",
    "explosion_played",
    "fountain_running",
    "tumpo_talk_running",
    "crowbar_1_placed",
    "crowbar_2_placed",
    "arrived_in_steamertown",
    "lockmaster_door_open",
    "miner_rescue_started",
    "second_spooky_scene_played",
    "shop_open",
    "firewall_trap_running",
    "gold_key_dropped",
];

fn steamer() -> Vec<WField> {
    let mut l = L(Vec::new());
    l.shop(13, "MERCHANT_TRADE");
    l.unused(0x41, 3);
    l.l(0x44, Ty::U32, "events", Label::Flags(STEAMER_FLAGS), "STEAMER's events (tumpo_latch, shop_open, firewall_trap_running only while they last; bits 22..31 unused)");
    l.bytes(0x48, &[
        ("day_phase", "0 the first day, 1 night (the smith took the ore; the exits lead to the night levels 12..15), 2 the second day"),
        ("tumpo_stew_stage", "0 nothing, 1 Q_LEBERTRAN put in Tumpo's oven, 2 beans cooked into the stew (Q_SUPPE_LEER taken)"),
        ("baras_quest_stage", "0 not met, 1 guards the miners' door (QUESTLOG_BARAS), 2 given the tainted stew: gone, the miners' door leads to level 22"),
        ("raake_kitten_quest_stage", "0 not talked to, 1 find the cat (QUESTLOG_FINDCAT), 2 Q_KATZE handed over"),
        ("fathers_door_stage", "0 not reached, 1 found locked (FINDHOUSE done, GETKEY added), 2 opened with KEY_COPPER (leads to level 19)"),
        ("blacksmith_quest_stage", "0 not talked to, 1 talked to, 2 asked for ore (GETORE), 3 ore brought (night falls), 4 the second day, key given (GETKEY done), 5 sent to the power plant (needs flags explosion_played)"),
        ("engineer_quest_stage", "0 not met, 1 talked to (QUESTLOG_ENGINEER), 2 job taken (names the repair still missing), 3 done"),
        ("talked_to_sonta?", "1 = Sonta talked to (QUESTLOG_CORK)"),
        ("wall_1_blown_up?", "1 = BWALL (level 5) blown with Q_TNT (broken again on loading)"),
        ("wall_2_blown_up?", "1 = BWALL2 (level 7) blown"),
        ("wall_3_blown_up?", "1 = BWALL3 (level 5) blown"),
        ("hero_in_crypt_room_i?", "1 while the hero is in crypt A's room I (its plasma door opens while all four places are taken)"),
        ("crypt_room_h_fight_running?", "1 = room H's plasma door shut, its fight running; 0 once its enemies are dead"),
        ("crypt_room_f_fight_running?", "the same for crypt B's room F"),
        ("jumped_back_to_first_crypt?", "1 = took the jump to crypt A: its plasma door B stays open"),
    ]);
    for i in 0..6 {
        l.f(0x57 + i, Ty::U8, format!("corks_plugged[{i}]?"), format!("CORK{}: 0 open, 1 plugged with Q_KORK (1..4 in STEAMER_A, 5 and 6 in STEAMER_C); all six: flags corks_all_in", i + 1));
    }
    l.bytes(0x5d, &[
        ("hopscotch_stage", "hopscotch with KID1: 0 never started, 1 between rounds or failed, 2 a round running, 3 won (SCRAPYARD done, the yard's fence broken)"),
        ("hopscotch_round_length", "fields of the round: 3, then 5, then 7"),
        ("hopscotch_jumped?", "1 = jumped since the last field (while a round runs)"),
        ("hopscotch_next_field", "the next field (reset by a fault and each round)"),
        ("talked_to_hopscotch_kid?", "1 = KID1 talked to (QUESTLOG_SCRAPYARD)"),
    ]);
    for i in 0..3 {
        l.f(
            0x62 + i,
            Ty::U8,
            format!("tank_pressure[{i}]"),
            format!(
                "pressure in tank {}, 0..6 (6/0/0 when the fountain restarts; 2/2/2 balances them)",
                i + 1
            ),
        );
    }
    for i in 0..3 {
        l.f(
            0x65 + i,
            Ty::U8,
            format!("track_junction_direction[{i}]"),
            format!(
                "JUNCT{}'s direction 0..3 (its lever cycles 0, 2, 1, 3)",
                i + 1
            ),
        );
    }
    l.bytes(0x68, &[
        ("mine_lorry.track_node", "the mine lorry's track node 0..12 (7..9 junctions, 10 and 11 under the rock chute, 12 the dead end at BWALL4)"),
        ("mine_lorry.direction", "the lorry's direction 0..3"),
        ("mine_lorry.loaded?", "1 = rocks fell into the lorry"),
        ("mine_lorry.smashed_wall_4?", "1 = the loaded lorry smashed BWALL4: the track goes on, level 4's lift door opens"),
    ]);
    l.l(
        0x6c,
        Ty::U16,
        "mine_lorry.heading",
        Label::Angle,
        "the lorry's heading (restored on loading)",
    );
    l.bytes(
        0x6e,
        &[
            (
                "mine_lorry.moving?",
                "1 while the lorry is pushed (levers are ignored)",
            ),
            (
                "injured_miner_freed?",
                "1 = the injured miner rescued (FREEMINER done)",
            ),
            ("talked_to_jola?", "1 = Jola talked to"),
            (
                "crypt_room_i_scene_seen?",
                "1 = room I's camera scene played",
            ),
            (
                "switchman_scene_running?",
                "1 = the switchman's kick-out scene running (level 17)",
            ),
            (
                "switch_house_light_on?",
                "the switch house's light: 1 on (the switchman goes to turn it off), 0 off",
            ),
            (
                "mine_lorry.exploded?",
                "1 = the lorry exploded (level 7's crash wall is used again)",
            ),
            (
                "talked_to.soldier_1?",
                "0 = guard 1's first line next, 1 = his night or second line",
            ),
            ("talked_to.soldier_2?", "the same for guard 2"),
        ],
    );
    for (i, who) in [
        "STATISTM1",
        "STATISTM2",
        "STATISTM3",
        "STATISTM4 (adds SCRAPYARD)",
        "STATISTW1 (adds FREEMINER)",
        "STATISTW2",
        "STATISTW3 (adds ENGINEER)",
        "STATISTW4 (adds SCRAPYARD)",
        "INNGUEST2",
        "NURSE1",
        "NURSE2",
        "VICTIM",
        "MOSTIK",
        "RULOF",
        "NANDA (adds FREEMINER)",
        "GRIMHILDE",
    ]
    .iter()
    .enumerate()
    {
        l.f(
            0x77 + i,
            Ty::U8,
            format!("talked_to.{}?", TALKERS[i]),
            format!("{who}: the second line next, not the first"),
        );
    }
    l.bytes(0x87, &[
        ("save_hint_shown?", "1 = the scrapyard's save hint fired (its set-up is rebuilt on entry)"),
        ("trashy_killed?", "0 alive (the junk guard blocks the way), 1 killed (Q_PNEUL dropped again if never taken)"),
    ]);
    l.unused(0x89, 3);
    l.f(
        0x8c,
        Ty::I32,
        "switch_house_light_level",
        "the switch house's light blend 0..4096 (towards light_switch_on)",
    );
    l.l(
        0x90,
        Ty::U16,
        "switchman.position.x",
        Label::Times(256),
        "ST_SWITCHMAN: x >> 8 (restored on entering level 17 from a save)",
    );
    l.l(
        0x92,
        Ty::U16,
        "switchman.position.z",
        Label::Times(256),
        "ST_SWITCHMAN: z >> 8",
    );
    l.l(
        0x94,
        Ty::U16,
        "switchman.heading",
        Label::Angle,
        "ST_SWITCHMAN: heading",
    );
    l.f(
        0x96,
        Ty::U16,
        "switchman.path_node",
        "ST_SWITCHMAN: path node (0xffff = none)",
    );
    l.f(0x98, Ty::U8, "switchman.script_state", "ST_SWITCHMAN: 1 sent to the switch, 3 at it, 4 turned it off, 7 noticed the hero (0 walks his path)");
    l.f(
        0x99,
        Ty::U8,
        "switchman.walks_backwards?",
        "ST_SWITCHMAN: walking backwards along his path (as a person's)",
    );
    l.l(0x9a, Ty::U8, "corks_found", Label::Flags(&["house_1", "house_2", "house_3", "inn", "house_1_dropped", "house_2_dropped", "house_3_dropped", "inn_dropped"]), "Q_KORK's search spots: a cork collected there (bits 0..3), or dropped but not yet taken (4..7, dropped again on entry)");
    l.unused(0x9b, 1);
    for (n, base) in [(1, 0x9c), (2, 0xac)] {
        let p = format!("healing_fountain_{n}");
        l.l(
            base,
            Ty::I32,
            format!("{p}.hit_points"),
            Label::HitPoints,
            format!(
                "healing fountain {n} (crypt {}): its fill, HP << 12 (30 HP when full)",
                if n == 1 { "A" } else { "B" }
            ),
        );
        l.l(
            base + 4,
            Ty::I32,
            format!("{p}.full_hit_points"),
            Label::HitPoints,
            "its full level, HP << 12",
        );
        l.l(
            base + 8,
            Ty::I32,
            format!("{p}.hit_points_to_drain"),
            Label::HitPoints,
            "what is still to drain after a use",
        );
        l.f(
            base + 0xc,
            Ty::U8,
            format!("{p}.refilling?"),
            "1 = refilling",
        );
        l.f(
            base + 0xd,
            Ty::U8,
            format!("{p}.ready?"),
            "1 = usable (a use sets 0)",
        );
        l.unused(base + 0xe, 2);
    }
    l.finish("STEAMER", 0xbc)
}

fn thehive() -> Vec<WField> {
    let mut l = L(Vec::new());
    l.bytes(0, &[
        ("symbol_puzzle_running?", "level 8: 1 between its start and stop triggers (the symbols are checked only then)"),
        ("door_north_open?", "1 = DOORNORTH open (with SYMBOL_2, 4, 9 active; one door at a time: north, east, south)"),
        ("door_east_open?", "1 = DOOREAST open (SYMBOL_7, 3, 6); 1 at the world's start"),
        ("door_south_open?", "1 = DOORSOUTH open (SYMBOL_1, 5, 8)"),
        ("riddle_1_presses", "level 2: SWITCHRIDDLE1 pressed, counting to 2"),
        ("riddle_2_presses", "level 2: SWITCHRIDDLE2 pressed, counting to 2"),
        ("fredo_quest_stage", "Fredo: 0 not talked to, 1 the short pass (gives 2000 experience, then 2), 2 done"),
        ("fairy_exit_open?", "1 = the fairy exit opened after the big spider died (opened again on entering level 10)"),
        ("father_met?", "0: QUESTLOG_FATHER added on entry; 1 = the father's scene done (EXITHIVE added, 3000 experience)"),
        ("transfloater_a_active?", "level 6: 1 = plant A activated with TELEKEYBLK (its ring and fields on)"),
        ("transfloater_b_active?", "1 = plant B activated with TELEKEYRED"),
        ("transfloater_c_active?", "1 = plant C activated with TELEKEYBLU"),
        ("transfloater_d_active?", "1 = plant D activated with TELEKEYGRE"),
    ]);
    for (i, (lvl, n)) in [("fredo", 7), ("steep_tauron", 2), ("bridges", 2)]
        .iter()
        .enumerate()
    {
        l.l(0x0d + i, Ty::U8, format!("bridges_extended.{lvl}"), Label::Flags(BRIDGES), format!("BRIDGE1 to BRIDGE{n} of that level extended; recorded: taken when leaving the level"));
    }
    l.bytes(
        0x10,
        &[
            (
                "crystal_stage",
                "level 7: 0 the crystal on, 1 switched off, 2 the vision shown",
            ),
            ("spider_door_shown?", "1 = the spider door's opening shown"),
            (
                "spider_fight_started?",
                "1 = the spider's prelude done (with spider_dead 0 the boss comes back on entry)",
            ),
            ("big_spider_dead?", "1 = the big spider killed"),
            (
                "arrival_scene_played?",
                "1 = level 1's arrival done (Q_KORK taken)",
            ),
            (
                "first_stone_remark_made?",
                "1 = Melvin's line on the first stone found",
            ),
        ],
    );
    l.l(
        0x16,
        Ty::U8,
        "walls_broken",
        Label::Flags(&["labyrinth_wall_1", "labyrinth_wall_2", "godon_wall"]),
        "walls broken (BWALL1 and BWALL2 in level 5, BWALL_1 in level 2; broken again on entry)",
    );
    l.finish("THEHIVE", 0x17)
}

const BRIDGES: &[&str] = &[
    "bridge_1", "bridge_2", "bridge_3", "bridge_4", "bridge_5", "bridge_6", "bridge_7", "recorded",
];

const FOREST_FLAGS: &[&str] = &[
    "harp_strung",
    "lisa_talk_running",
    "fairy_gold_used",
    "near_radunzchen",
    "mantis_silk_found",
    "shrink_exit_pending",
    "basket_1_placed",
    "basket_2_placed",
    "mantis_scene_played",
    "maze_cleared",
    "",
    "heliana_smiled",
    "raga_defeated",
    "poppa_staked",
    "fiona_talk_running",
    "duel_light_1",
    "duel_light_2",
    "race_won",
    "after_race_scene_due",
    "gwen_out",
    "beam_effect_running",
    "target_shot",
    "horn_melody_solved",
    "shop_open",
    "right_formula_read",
    "wrong_formula_read",
    "race_quest_given",
    "start_intro_played",
    "mantises_killed",
    "raft_at_target",
];

/// A raft's record (0x2e bytes): snapshot when leaving the level and saving, restored on
/// entering its level from a save.
fn raft(l: &mut L, base: usize, name: &str) {
    let p = if name == "RAFT" { "raft_1" } else { "raft_2" };
    l.l(
        base,
        Ty::U32,
        format!("{p}.position"),
        Label::Packed,
        format!("{name}: position, bits 0..9 x / 512, 10..19 y / 512, 20..29 z / 512"),
    );
    l.f(
        base + 4,
        Ty::I32,
        format!("{p}.rocking_phase"),
        "rocking clock",
    );
    l.f(
        base + 8,
        Ty::I32,
        format!("{p}.leg_start_x"),
        "the current leg's start: x",
    );
    l.f(
        base + 0xc,
        Ty::I32,
        format!("{p}.leg_start_z"),
        "the current leg's start: z",
    );
    l.f(
        base + 0x10,
        Ty::I32,
        format!("{p}.leg_end_x"),
        "its destination: x",
    );
    l.f(
        base + 0x14,
        Ty::I32,
        format!("{p}.leg_end_z"),
        "its destination: z",
    );
    l.f(
        base + 0x18,
        Ty::I32,
        format!("{p}.leg_length"),
        "the leg's length",
    );
    l.f(
        base + 0x1c,
        Ty::I32,
        format!("{p}.distance_travelled"),
        "-1 idle, else the distance travelled",
    );
    l.f(
        base + 0x20,
        Ty::I16,
        format!("{p}.turn_state"),
        "-1 no, 0 turning to turn_heading",
    );
    l.f(
        base + 0x22,
        Ty::I16,
        format!("{p}.dip_phase"),
        "-1 none, 0..0x800 the dip when someone steps on",
    );
    l.l(
        base + 0x24,
        Ty::U16,
        format!("{p}.turn_heading"),
        Label::Angle,
        "the turn's target heading",
    );
    l.f(
        base + 0x26,
        Ty::U16,
        format!("{p}.easing_mode"),
        "0 or 1, set at each leg's start",
    );
    l.f(
        base + 0x28,
        Ty::U16,
        format!("{p}.rider_aboard?"),
        "1 while someone is aboard",
    );
    l.l(
        base + 0x2a,
        Ty::U16,
        format!("{p}.heading"),
        Label::Angle,
        "the raft's heading",
    );
    l.f(
        base + 0x2c,
        Ty::U16,
        format!("{p}.activated?"),
        "0 = does nothing until first boarded",
    );
}

fn forest() -> Vec<WField> {
    let mut l = L(Vec::new());
    l.shop(13, "LONICERA_TRADE");
    l.unused(0x41, 3);
    raft(&mut l, 0x44, "RAFT");
    l.unused(0x72, 2);
    raft(&mut l, 0x74, "RAFT2");
    l.unused(0xa2, 2);
    for k in 0..5 {
        let b = 0xa4 + 8 * k;
        l.l(
            b,
            Ty::U32,
            format!("cable_cars[{k}].position"),
            Label::Packed,
            format!("CABLE{}: position, packed as a raft's (level 2)", k + 1),
        );
        l.f(
            b + 4,
            Ty::U16,
            format!("cable_cars[{k}].boarding_timer"),
            "counts up to 0x200 while someone waits aboard, then it departs",
        );
        l.f(
            b + 6,
            Ty::U16,
            format!("cable_cars[{k}].state"),
            "0 to end B, 1 to end A, 2 parked, waiting, 3 arrived with the rider aboard",
        );
    }
    l.l(0xcc, Ty::U32, "events", Label::Flags(FOREST_FLAGS), "FOREST's events (the latches, near_radunzchen, poppa_staked, the duel lights, beam_effect, shop_open only while they last; bits 30, 31 unused)");
    l.bytes(0xd0, &[
        ("beetle_races_set_up?", "level 10's set-up ran (cleared on every entry)"),
        ("siniver_quest_stage", "0 not talked to, 1 talked to (QUESTLOG_FINDBUCKETF), 2 Merina got her water, 3 ticket given (QUESTLOG_FREEGWEN), 4 Gwen freed, done"),
        ("merina_quest_stage", "0 not talked to, 1 asked for water, 2 Q_BUCKET_F handed over"),
        ("myrka_quest_stage", "0 not talked to, 1 sent to the meadow (QUESTLOG_GOMEADOW), 2 fairy gold made"),
        ("elebeth_quest_stage", "0 not talked to, 1 wants Q_MANTISSILK and Q_BEESTING (QUESTLOG_REAGENTS), 2 both given"),
        ("duna_quest_stage", "0 not talked to, 1 seals quest given (FINDSEALS, FINDHERB), 2 the three hearts brought, 3 Q_WEED too, done"),
        ("talked_to_teli?", "1 = Teli talked to"),
        ("talked_to_fendia?", "1 = Fendia talked to"),
        ("jeck_riddle_stage", "0 not talked to, 1 passing, 2 riddle asked, 3 solved"),
        ("corina_quest_stage", "0 not talked to, 1 basket quest given (QUESTLOG_FINDBASKET), 2 both baskets placed"),
        ("irwen_quest_stage", "0 not talked to, 1 talked to, 2 wants Q_BUCKET_E, 3 bucket swapped for Q_FLOWER_WI and Q_BUCKET_F"),
        ("aruna_quest_stage", "0 not talked to, 1 wants fork and knife (QUESTLOG_FINDTOOLS), 2 both shown, Q_STRINGS given, 3 harp strung"),
        ("apydia_quest_stage", "0 not talked to, 1 Q_BEEGLASS given (QUESTLOG_GETBEES), 2 five bees brought"),
        ("lonicera_quest_stage", "0 not talked to, 1 wants honey, 2 Q_HONEY brought, 3 ray glass offered (needs horpach 5), 4 ray glass given (needs horpach 7); her shop opens from 2"),
        ("horpach_quest_stage", "0 not talked to, 1 wants the wand, 2 got Q_WAND, 3 asked for flowers, 4 all flowers but no formula, 5 antidote made, 6 duel ready, 7 lost the duel (Q_ZAHNRAD taken)"),
        ("talked_to_amber?", "1 = Amber talked to: the horn melody puzzle is armed"),
        ("ground_over_bird_seal_blown_up?", "1 = BOMBGROUND1 (level 6, heart C) blown"),
        ("ground_over_horse_seal_blown_up?", "1 = BOMBGROUND2 (level 4, heart B) blown"),
        ("ground_over_fish_seal_blown_up?", "1 = BOMBGROUND3 (level 3, heart A) blown"),
        ("heliana_quest_stage", "0 not healed, 1 her smile scene started, 2 talked to after it"),
    ]);
    l.f(
        0xe4,
        Ty::I8,
        "raft_route",
        "the level 0x1b raft's route (row of its route table)",
    );
    l.f(
        0xe5,
        Ty::I8,
        "raft_next_waypoint",
        "the next waypoint of the route",
    );
    l.f(
        0xe6,
        Ty::I8,
        "raft_chosen_route",
        "chosen route: 0 the start, 1..3 the switches, 4 the exit",
    );
    l.bytes(0xe7, &[
        ("tuning_fork_shown_to_aruna?", "not 0 = Q_TUNINGFORK shown to Aruna"),
        ("knife_shown_to_aruna?", "not 0 = Q_KNIFE shown to Aruna"),
        ("gwen_freed?", "1 = Raga's and Gwen's scene done"),
        ("fionas_game_won?", "1 = Fiona's game won"),
        ("sarina_quest_stage", "0 not talked to, 1 asked to clear the maze (QUESTLOG_HELPSARINA), 2 cleared"),
        ("leona_quest_stage", "0 not talked to, 1 the maze not done, 2 flower given"),
        ("meriven_quest_stage", "0 not talked to, 1 talked to, 2 wants Q_RAYGLASS_E, 3 told how to use it (QUESTLOG_USEVESSEL), 4 Q_RAYGLASS_F shown"),
    ]);
    for i in 0..5 {
        l.f(
            0xee + i,
            Ty::U8,
            format!("bees_caught[{i}]?"),
            format!("1 = BEE{} gone (level 2; hidden on entry)", i + 1),
        );
    }
    l.bytes(
        0xf3,
        &[
            (
                "tree_guardian_passed?",
                "1 = past the Guardian with Q_TICKET",
            ),
            (
                "silverweed_shown_to_duna?",
                "1 = Q_WEED shown to Duna before the seals",
            ),
            ("fiona_met?", "1 = Fiona talked to"),
            (
                "arrived_in_inner_forest?",
                "first arrival in level 0x1d done (it clears the quest log)",
            ),
            ("arrived_in_tsa_jelon?", "first arrival in level 1 done"),
            (
                "arrived_in_dark_forest_1?",
                "first arrival in level 0x1a done",
            ),
            ("save_hint_shown?", "1 = level 0x1c's save hint fired"),
            (
                "irwen_asked_for_bucket?",
                "1 = Irwen asked for a bucket (QUESTLOG_FINDBUCKET)",
            ),
            ("sarina_has_paid_reward?", "1 = Sarina's reward paid"),
            ("goblin_door_open?", "1 = the kobold door in level 5 opened"),
            (
                "raft_respawn_point_reached?",
                "1 = the raft's respawn point reached (stops its route's reset)",
            ),
        ],
    );
    l.l(
        0xfe,
        Ty::I16,
        "trap_rearm_time",
        Label::Time,
        "1/480 s until WD_TRAP is armed again (1440 when it fires)",
    );
    l.finish("FOREST", 0x100)
}

/// Where CANYON's state keeps the fans that were blown up, a bit each in the order of [`FANS`]:
/// two bytes no code of the game reads or writes.
pub const FANS_BLOWN_UP: usize = 0x3e;
/// The mine's fans: the stage and the map tile (x, z) each hangs at.
pub const FANS: [(u8, i32, i32); 12] = [
    (9, 20, 30),
    (9, 32, 25),
    (10, 24, 57),
    (10, 29, 64),
    (10, 35, 66),
    (10, 39, 59),
    (10, 42, 75),
    (10, 23, 100),
    (10, 34, 113),
    (10, 26, 93),
    (10, 22, 112),
    (10, 13, 102),
];
const FAN_NAMES: &[&str] = &[
    "mine_entrance_fan_1",
    "mine_entrance_fan_2",
    "mine_level_2_fan_1",
    "mine_level_2_fan_2",
    "mine_level_2_fan_3",
    "mine_level_2_fan_4",
    "mine_level_2_fan_5",
    "mine_level_2_fan_6",
    "mine_level_2_fan_7",
    "mine_level_2_fan_8",
    "mine_level_2_fan_9",
    "mine_level_2_fan_10",
];

const CANYON_FLAGS: &[&str] = &[
    "old_one_rescued",
    "raft_puzzle_solved",
    "all_statues_smashed",
    "lens_beam_running",
    "raft_1_at_far_side",
    "raft_2_at_far_side",
    "raft_3_at_far_side",
    "creatures_spawned",
    "creatures_dead",
    "drill_1_lever_a_pulled",
    "drill_1_lever_b_pulled",
    "drill_2_lever_a_pulled",
    "drill_2_lever_b_pulled",
    "drill_a_driving",
    "drill_b_driving",
    "pump_a_running",
    "pump_b_running",
    "mana_at_elevator",
    "pumps_synchronised",
    "crane_puzzle_solved",
    "force_field_destroyed",
    "first_talis_scene_played",
    "death_ball_defeated",
    "lever_fitted",
    "elevator_used",
    "shop_open",
    "wall_blown_up",
    "crane_experience_paid",
];

/// An object's 20-byte snapshot (CANYON's drills): position, movement target, its state.
fn snapshot20(l: &mut L, base: usize, name: &str) {
    l.l(
        base,
        Ty::U32,
        format!("{name}.position"),
        Label::Packed,
        "position: bits 0..9 x / 512, 10..19 y / 512, 20..29 z / 512 (y is not restored)",
    );
    l.l(
        base + 4,
        Ty::U32,
        format!("{name}.target"),
        Label::Packed,
        "movement target, packed the same way",
    );
    l.l(
        base + 8,
        Ty::U16,
        format!("{name}.target_heading"),
        Label::Angle,
        "the heading it turns to (towards its target)",
    );
    l.l(
        base + 0xa,
        Ty::U16,
        format!("{name}.shaking_phase_copy"),
        Label::Derived,
        "the same as shaking_phase, which loading takes",
    );
    l.f(
        base + 0xc,
        Ty::U16,
        format!("{name}.speed"),
        "its speed, up to 102; grows while it drives",
    );
    l.f(
        base + 0xe,
        Ty::U16,
        format!("{name}.distance_left"),
        "what is left to its target; below 0 it stands",
    );
    l.l(
        base + 0x10,
        Ty::U16,
        format!("{name}.shaking_phase"),
        Label::Angle,
        "its up and down while it drives, an angle that only grows",
    );
    l.l(
        base + 0x12,
        Ty::U8,
        format!("{name}.state"),
        Label::Enum(&[
            (0, "standing"),
            (1, "turning"),
            (2, "turned"),
            (3, "driving"),
        ]),
        "what it does",
    );
    l.unused(base + 0x13, 1);
}

fn canyon() -> Vec<WField> {
    let mut l = L(Vec::new());
    l.shop(12, "TORLORE_TRADE");
    l.l(
        0x3c,
        Ty::I8,
        "shop_end",
        Label::ShopItem,
        "the shop's end marker (127)",
    );
    l.unused(0x3d, 1);
    // Ours, in bytes the game leaves alone (games/technomage/src/fans.rs).
    l.l(FANS_BLOWN_UP, Ty::U16, "fans_blown_up", Label::Flags(FAN_NAMES), "not the game's own: the mine's fans that were blown up (the original forgets them when the level is left)");
    l.unused(0x40, 4);
    l.f(
        0x44,
        Ty::I32,
        "crane.x",
        "CMINE KRAN's position: x (saved leaving level 9, restored on entry when not 0)",
    );
    l.f(0x48, Ty::I32, "crane.y", "the crane's position: y");
    l.f(0x4c, Ty::I32, "crane.z", "the crane's position: z");
    l.l(
        0x50,
        Ty::U32,
        "events",
        Label::Flags(CANYON_FLAGS),
        "CANYON's events (lens_beam_running and shop_open while they last; bits 28..31 unused)",
    );
    l.l(
        0x54,
        Ty::U32,
        "crystal_containers_opened",
        Label::Flags(&[
            "",
            "red_crystal_6",
            "",
            "",
            "",
            "blue_crystal_2",
            "",
            "",
            "",
            "",
            "",
            "",
            "yellow_crystal_1",
        ]),
        "containers opened (restored opened): REDCRYSTAL6, CRYSTAL_BLUE_2, CRYSTAL_YELLOW_1",
    );
    l.f(
        0x58,
        Ty::U8,
        "crystals_fitted.red_1?",
        "1 = CNCRYSTAL_RED put in at E_RED1",
    );
    l.f(
        0x59,
        Ty::U8,
        "crystals_fitted.red_3?",
        "1 = CNCRYSTAL_RED put in at E_RED3",
    );
    l.f(
        0x5a,
        Ty::U8,
        "crystals_fitted.blue_1?",
        "1 = CNCRYSTAL_BLUE put in at E_BLUE1",
    );
    l.unused(0x5b, 2);
    l.f(
        0x5d,
        Ty::U8,
        "crystals_fitted.blue_4?",
        "1 = CNCRYSTAL_BLUE put in at E_BLUE4",
    );
    l.f(
        0x5e,
        Ty::U8,
        "crystals_fitted.green_1?",
        "1 = CNCRYSTAL_GREEN put in at E_GREEN1",
    );
    l.f(
        0x5f,
        Ty::U8,
        "crystals_fitted.green_2?",
        "1 = CNCRYSTAL_GREEN put in at E_AFTERBABE",
    );
    l.unused(0x60, 1);
    l.f(
        0x61,
        Ty::U8,
        "crystals_fitted.yellow_2?",
        "1 = CNCRYSTAL_YEL put in at E_YELLOW2",
    );
    l.f(
        0x62,
        Ty::U8,
        "crystals_fitted.yellow_3?",
        "1 = CNCRYSTAL_YEL put in at E_YELLOW3",
    );
    l.bytes(
        0x63,
        &[
            (
                "door_1_open?",
                "1 = the first door's trigger fired (SHUTDOOR, NOCOLOR_1 open)",
            ),
            (
                "door_2_open?",
                "1 = the second door's trigger fired (NOCOLOR_2 opens)",
            ),
            (
                "lever_2_stage",
                "0 no lever, 1 Q_LEVER fitted (3000 experience), 2 pulled, PLATFORM1 moved",
            ),
            (
                "dead_end_earthquake_played?",
                "1 = the dead end's earthquake played",
            ),
            (
                "torlore_met?",
                "0 = Torlore's first talk next; 1 = talks open his shop",
            ),
        ],
    );
    l.l(
        0x68,
        Ty::U8,
        "statues_smashed",
        Label::Flags(&["statue_1", "statue_2", "statue_3", "statue_4"]),
        "statues smashed (all four: QUESTLOG_MONSTERS done)",
    );
    l.l(
        0x69,
        Ty::U8,
        "lenses_placed",
        Label::Flags(&["red", "green", "blue"]),
        "lenses placed",
    );
    l.f(
        0x6a,
        Ty::U8,
        "lens_in_beam",
        "the lens in the beam: 1, 2 or 4 (each use halves it, 0 wraps to 4)",
    );
    l.l(
        0x6b,
        Ty::U8,
        "force_field_colours_destroyed",
        Label::Flags(&["red", "green", "blue"]),
        "force field colours destroyed (all three: QUESTLOG_MINE done, 10000 experience)",
    );
    l.f(
        0x6c,
        Ty::U8,
        "lens_keeper_quest_stage",
        "0 not talked to, 1 wants Q_HORN (QUESTLOG_LENS), 2 horn given, Q_LENS_BLUE received",
    );
    for i in 0..4 {
        l.f(
            0x6d + i,
            Ty::U8,
            format!("raft_stops[{i}]"),
            format!(
                "raft {}'s stop: 0 or 1 (its lever toggles it); 2 when all four are solved",
                i + 1
            ),
        );
    }
    l.bytes(0x71, &[
        ("talis_gave_mine_quest?", "1 = the mine task given"),
        ("talis_quest_stage", "0 not met, 1 met (the scorpions come), 2 scorpions dead, 3 rewarded (QUESTLOG_MINE added)"),
        ("cave_scene_played?", "1 = the cave scene played"),
        ("level_3_cleared?", "1 = level 3 cleared"),
        ("black_telefloater_stone_placed?", "1 = TELEKEYBLK placed: teleporters A1 and A2 on"),
    ]);
    l.f(
        0x76,
        Ty::I8,
        "drill_a.step",
        "drill A's step 0..5 (4 = at its end)",
    );
    l.f(
        0x77,
        Ty::I8,
        "drill_b.step",
        "drill B's step 0..4 (3 = BWALL blown)",
    );
    snapshot20(&mut l, 0x78, "drill_a");
    snapshot20(&mut l, 0x8c, "drill_b");
    l.f(
        0xa0,
        Ty::I8,
        "crane.direction_x",
        "the crane's direction along x: +1 or -1",
    );
    l.f(
        0xa1,
        Ty::I8,
        "crane.direction_z",
        "the crane's direction along z: +1 or -1",
    );
    for i in 0..20 {
        l.f(
            0xa2 + i,
            Ty::U8,
            format!("crane.crate_grid[{}][{}]", i / 4, i % 4),
            format!(
                "crane grid cell row {}, column {}: 0 empty, 1..3 CRATE1..3",
                i / 4,
                i % 4
            ),
        );
    }
    l.bytes(
        0xb6,
        &[
            (
                "crane.crate_on_hook",
                "the crate on the hook (0 none, 1..3)",
            ),
            ("hammer_quest_done?", "1 = QUESTLOG_HAMMER done"),
            (
                "statues_experience_paid?",
                "1 = the statues' experience paid",
            ),
            (
                "death_ball_save_hint_shown?",
                "1 = the save hint shown (the deathball waits at its stand)",
            ),
        ],
    );
    l.unused(0xba, 2);
    l.finish("CANYON", 0xbc)
}

fn tower() -> Vec<WField> {
    let mut l = L(Vec::new());
    l.timers(8, "0xdeadbeef", "; ids per level (1 level 2's switch check, 0x100 the library door, 0x101..0x103 level 5 and 6 events, 0x105 the bomb's ticking): the save drops ids 1..0xff");
    l.l(
        0x60,
        Ty::U32,
        "events",
        Label::Flags(&[
            "librarian_scene_played",
            "beam_area_5_powered",
            "battle_running",
            "talis_fallen",
            "dragon_shaking",
        ]),
        "TOWER's events (no other bits are read)",
    );
    l.f(
        0x64,
        Ty::U16,
        "healing_fountain_charge",
        "the healing fountain's charge, written leaving level 1 (never read back)",
    );
    l.f(
        0x66,
        Ty::U16,
        "mana_fountain_charge",
        "the mana fountain's charge (never read back)",
    );
    l.f(
        0x68,
        Ty::U16,
        "plasma_charge",
        "level 6's plasma charge 0..0x3ff (above 0 it shocks the hero)",
    );
    l.unused(0x6a, 2);
    for i in 0..4 {
        let d = if i < 3 {
            "2 strong, 1 weak, 0 off; each lever press steps 2, 1, 0"
        } else {
            "steps with every press; the crate KISTE2 blocks it"
        };
        l.f(
            0x6c + i,
            Ty::I8,
            format!("laser_strength[{i}]"),
            format!("laser {}: {d}", i + 1),
        );
    }
    for i in 0..5 {
        l.f(
            0x70 + i,
            Ty::U8,
            format!("block_was_low[{i}]?"),
            format!(
                "1 = block SCHIEBE_{} was low when the ghost scene began (never read)",
                i + 1
            ),
        );
    }
    l.bytes(
        0x75,
        &[
            (
                "bully_quest_stage",
                "0 not met, 1 crying (QUESTLOG_HELPBULLY), 2 helped",
            ),
            (
                "old_one_scene_stage",
                "0 the first Old One scene not seen, 1 seen, 2 the second seen (he fights)",
            ),
        ],
    );
    l.l(0x77, Ty::U8, "switches_on", Label::Flags(&["switch_1", "switch_2", "switch_3", "switch_4", "switch_5", "switch_6", "switch_7", "switch_8"]), "switches QT1..8 on (0x52 opens CONFIDOOR8); rebuilt every second, so writing it does nothing");
    l.f(
        0x78,
        Ty::U8,
        "block_puzzle_solved?",
        "1 = all five blocks up",
    );
    l.l(
        0x79,
        Ty::U8,
        "ritual",
        Label::Flags(&["ash", "belladonna", "black_pearl", "", "completed"]),
        "the ritual's ingredients placed; spellbook_used: the ritual done (QUESTLOG_GOTOLABOR)",
    );
    l.f(
        0x7a,
        Ty::I8,
        "glasses_quest_stage",
        "0 not started, 1 quest given (QUESTLOG_FINDGLASSES), 2 glasses returned",
    );
    l.f(0x7b, Ty::U8, "timers_in_use", "timer slots in use, 0..8");
    l.bytes(
        0x7c,
        &[
            (
                "beam_puzzle_stage",
                "0 level 5 never entered, 1 the beam puzzle open, 2 solved (10000 experience)",
            ),
            ("laboratory_set_up?", "1 = level 6 set up once"),
            ("entrance_visited?", "set on entering level 1 (never read)"),
            (
                "glasses_remark_made?",
                "1 = the hero's line on the glasses played",
            ),
        ],
    );
    l.unused(0x80, 1);
    l.bytes(
        0x81,
        &[
            (
                "shortcut_to_library_open?",
                "1 = the warps between levels 1 and 4 armed, FOYERDOOR2 open",
            ),
            (
                "shortcut_to_intra_muros_open?",
                "1 = the warps between levels 1 and 5 armed",
            ),
            (
                "shortcut_to_laboratory_open?",
                "1 = the warps between levels 1 and 6 armed",
            ),
            ("save_hint_shown?", "1 = the dragon's save hint shown"),
            (
                "block_puzzle_rewarded?",
                "1 = the block puzzle's 10000 experience paid",
            ),
        ],
    );
    l.unused(0x86, 2);
    l.finish("TOWER", 0x88)
}

fn vulcano() -> Vec<WField> {
    let mut l = L(Vec::new());
    l.shop(14, "SHACH_TRADERX_TRADE");
    l.l(
        0x46,
        Ty::I8,
        "shop_end",
        Label::ShopItem,
        "the shop's end marker (127)",
    );
    l.unused(0x47, 4);
    l.unused(0x4b, 0x3e);
    l.l(
        0x89,
        Ty::U8,
        "mirrors_turned",
        Label::Flags(&["mirror_a", "mirror_b", "mirror_c", "mirror_d"]),
        "mirrors turned",
    );
    l.f(
        0x8a,
        Ty::I8,
        "ball_riddle_stage",
        "0 not started, 1..3 ball goals reached (raising PLATFORM3, 2, 1); 3 the riddle done",
    );
    l.bytes(0x8b, &[
        ("shach_guard_quest_done?", "1 = seven Q_GAEN handed over (QUESTLOG_FIND7GAENS done)"),
        ("volcano_arrival_seen?", "1 = the arrival scene played"),
        ("volcano_old_one_scene_seen?", "1 = the Old One's scene played (Talis hidden after it)"),
        ("platform_4_stage", "0 idle, 1 switch pulled, 2 PLATFORM4 moving"),
        ("talked_to_master?", "1 = the master talked to (QUESTLOG_GET3COINS)"),
        ("prayer_quest_stage", "0 not talked to, 2 the coin quest given"),
        ("fredo_quest_stage", "0 none, 1 within a talk, 2 QUESTLOG_BRINGCRYSTAL, 3 Q_CRYST_BLUE delivered"),
        ("brother_quest_stage", "0 not talked to, 1 talked to before the master, 2 evidence quest, 3 Q_DOKU handed over, Q_COIN_C received"),
    ]);
    l.unused(0x93, 1);
    l.bytes(
        0x94,
        &[
            ("voting_coins_found", "0..3 coins brought to the master"),
            ("pinboard_next_note", "the pinboard's next note 0..3"),
            (
                "worker_quest_stage",
                "0 not met, 1 needs a bomb, 3 bomb done (QUESTLOG_FIXPIPE), 4 pipe fixed",
            ),
            ("dynamite_wall_blown_up?", "1 = the TNT wall blown"),
            (
                "talked_to_fork_boy?",
                "0 = the fork boy's first line next, 1 = his second",
            ),
            (
                "first_trader_scene_stage",
                "2 = the first trader's guard scene played",
            ),
            (
                "shovel_scene_played?",
                "1 = the worker's bomb and shovel scenes done",
            ),
            ("master_stage", "1 met, 2 the master replaced"),
        ],
    );
    l.l(
        0x9c,
        Ty::U8,
        "rules_read",
        Label::Flags(&[
            "rule_1", "rule_2", "rule_3", "rule_4", "rule_5", "rule_6", "rule_7", "rule_8",
        ]),
        "the rules read",
    );
    l.bytes(0x9d, &[
        ("rules_read_count", "rules read (5 or more with prayer_stage 2 starts the arrest)"),
        ("arrested?", "1 = the arrest scene started"),
        ("magnet_turned?", "0 the gambler cheats, 1 the magnet turned: he can be beaten"),
        ("gambler_beaten?", "1 = the gambler beaten, Q_COIN_B received"),
        ("gambling_woman_gone?", "1 = her scene played, she is hidden"),
        ("pipe_fixed?", "1 = the pipe fixed with Q_EIMERP"),
        ("steam_pipe_broken?", "1 = the wall's blast broke the pipe, its steam is gone and grandpa 1 asks for the repair; 0 again once it is repaired"),
        ("jail_guard_posted?", "1 = the guard at the jail door"),
        ("barter_stage", "the H_* barter chain: 0 start, 1 H_MET to H_BUCH, 2 or 3 the book traded on, 4/5 and 7/8 the next trades, 9 RING and PILZCHEN for Q_BALLBLUE (done)"),
        ("barter_trader", "the trader of the current barter talk 1..4 (scratch)"),
        ("magnetic_field_rearmed?", "1 = the magnetic field armed again once"),
        ("stamping_press_noise_on?", "the stamping press's noise on or off"),
        ("press_scene_seen?", "1 = the press scene with Q_EIMER played"),
        ("grandpa_1_has_thanked?", "1 = grandpa 1's thanks played"),
        ("code_light_shown?", "1 = the code shown"),
        ("lift_intro_seen?", "0 = entering adds QUESTLOG_FINDTALIS and RUINSLOC"),
        ("gear_scene_seen?", "1 = the gear's camera scene seen"),
        ("dungeon_level_1_visited?", "1 = restore manabrunnen1_charge on entry"),
    ]);
    l.unused(0xaf, 1);
    l.f(
        0xb0,
        Ty::U16,
        "mana_fountain_1_charge",
        "MANABRUNNEN_1's charge (saved leaving level 2, restored on entry)",
    );
    l.bytes(
        0xb2,
        &[
            ("switch_riddle_solved?", "1 = the switch riddle solved"),
            (
                "hero_in_riddle_area?",
                "1 while the hero is in the riddle's area",
            ),
            (
                "switches_1_to_3_set?",
                "1 = switches 1..3 set, DOOR2 and DOOR3 open",
            ),
        ],
    );
    l.unused(0xb5, 3);
    for i in 0..3 {
        l.l(
            0xb8 + 4 * i,
            Ty::I32,
            format!("wheel_turns[{i}]"),
            Label::Angle,
            format!("RAD{}'s turn (restored on entry)", i + 1),
        );
    }
    l.f(
        0xc4,
        Ty::I8,
        "moon_riddle_steps",
        "correct steps of the moon riddle's 16; 17 solved; a mistake resets it",
    );
    l.f(
        0xc5,
        Ty::U8,
        "wyrm_fight_stage",
        "0 not started, 2 in the arena, 1 left it, 99 dead",
    );
    l.bytes(
        0xc6,
        &[
            ("wyrm_dead?", "1 = the wyrm killed"),
            ("moving_platform_1_stage", "written, never read"),
            ("wyrm_emerged?", "1 = the wyrm's emergence played"),
        ],
    );
    l.f(
        0xc9,
        Ty::I8,
        "symbols_lit",
        "0..12 symbols stepped on in order",
    );
    l.f(
        0xca,
        Ty::I8,
        "wrong_symbol",
        "0 none, else the wrong symbol's number + 1",
    );
    l.bytes(0xcb, &[
        ("ruins_map_stage", "0 not met, 1 failed, 2 all correct, 3 entering symbols, 4 symbols correct, 5 the ruins' place known"),
        ("starter_scene_seen?", "1 = the starter scene played"),
        ("final_intro_seen?", "1 = the final sequence's intro seen"),
    ]);
    l.l(
        0xce,
        Ty::U8,
        "chains",
        Label::Flags(&[
            "",
            "switch_1_used",
            "chain_3_lowered",
            "chain_4_lowered",
            "chain_5_lowered",
        ]),
        "SCHALTER1 used (DOOR1 open), chains lowered",
    );
    l.f(0xcf, Ty::U8, "save_hint_shown?", "1 = the save hint shown");
    l.f(
        0xd0,
        Ty::U32,
        "trader_busy?",
        "bit 0: the trader's talk or shop open (while it lasts)",
    );
    l.f(
        0xd4,
        Ty::U8,
        "shach_guard_met?",
        "0 the first talk next (adds the quest), 1 met",
    );
    l.unused(0xd5, 3);
    l.finish("VULCANO", 0xd8)
}

const LOCKS: &[&str] = &["lock_1", "lock_2", "lock_3", "lock_4", "lock_5", "lock_6"];
const SWITCHES: &[&str] = &["switch_1", "switch_2", "switch_3", "switch_4", "switch_5"];
const TORCHES: &[&str] = &[
    "torch_1_1",
    "torch_1_2",
    "torch_1_3",
    "torch_1_4",
    "torch_2_1",
    "torch_2_2",
    "torch_2_3",
    "torch_2_4",
    "torch_3_1",
    "torch_3_2",
    "torch_3_3",
    "torch_3_4",
];

const RUINS_FLAGS: &[&str] = &[
    "symbols_1_aligned",
    "symbols_2_aligned",
    "symbols_3_aligned",
    "keylocks_a_done",
    "keylocks_b_done",
    "keylocks_c_done",
    "parrot_code_a",
    "parrot_code_b",
    "parrot_code_c",
    "parrot_code_d",
    "parrot_code_e",
    "",
    "big_ape_killed",
    "magic_box_broken",
    "magic_key_risen",
    "torches_solved",
    "magic_stones_destroyed",
    "combat_test_passed",
    "defence_test_passed",
    "mysticism_test_passed",
    "magic_test_passed",
    "seal_of_magic_placed",
    "seal_of_defence_placed",
    "seal_of_mysticism_placed",
    "seal_of_combat_placed",
    "intro_played",
    "berries_picked",
    "repair_clock_open",
    "wall_open_now",
    "wall_was_opened",
    "wall_closed_again",
    "boulder_destroyed",
];

fn ruins() -> Vec<WField> {
    let mut l = L(Vec::new());
    l.timers(5, "0", "; ids per level (trial strip, torch check, platform steps, the bomb's ticking, the fish, the parrot, the lever, the switches' expiry)");
    for (i, (n, first, len)) in [
        ("weapon", 0, 8),
        ("spell", 8, 7),
        ("tool", 23, 4),
        ("defence", 15, 8),
    ]
    .into_iter()
    .enumerate()
    {
        l.l(0x3c + i, Ty::U8, format!("equipment_before_test.{n}"), Label::Ring(first, len), format!("the hero's selected {n} while a test took the equipment (restored on the test's exit)"));
    }
    for i in 0..4 {
        l.l(
            0x40 + 4 * i,
            Ty::U32,
            format!("equipment_before_test.pointer[{i}]"),
            Label::Derived,
            "the game's pointers to those four items (copied along, never read)",
        );
    }
    l.l(
        0x50,
        Ty::I32,
        "healing_fountain.hit_points",
        Label::HitPoints,
        "the life pool's fill, HP << 12 (150 HP full)",
    );
    l.l(
        0x54,
        Ty::I32,
        "healing_fountain.full_hit_points",
        Label::HitPoints,
        "its full fill",
    );
    l.l(
        0x58,
        Ty::I32,
        "healing_fountain.hit_points_to_drain",
        Label::HitPoints,
        "healing still to drain",
    );
    l.f(0x5c, Ty::U8, "healing_fountain.refilling?", "1 = refilling");
    l.f(0x5d, Ty::U8, "healing_fountain.ready?", "1 = usable");
    l.unused(0x5e, 2);
    for t in 0..4 {
        let b = 0x60 + 24 * t;
        let p = format!("turtles[{t}]");
        l.l(b, Ty::U32, format!("{p}.position"), Label::Packed, format!("TURTLE{}: position, packed (10 bits each of x, y, z in 512 units); restored when turtle 1's is not 0", t + 1));
        l.l(
            b + 4,
            Ty::U32,
            format!("{p}.swims_to"),
            Label::Packed,
            "where it swims to now, packed",
        );
        l.l(
            b + 8,
            Ty::U32,
            format!("{p}.carries_to"),
            Label::Packed,
            "where it brings the hero once he is on it, packed",
        );
        l.l(
            b + 0xc,
            Ty::U16,
            format!("{p}.home_heading"),
            Label::Angle,
            "the direction its free swimming lies in (from its place's)",
        );
        l.l(
            b + 0xe,
            Ty::U16,
            format!("{p}.state"),
            Label::Enum(&[
                (0, "swims_freely"),
                (1, "called"),
                (2, "waits_for_hero"),
                (3, "carries_hero"),
                (4, "waits_for_hero_to_leave"),
            ]),
            "what it does",
        );
        l.f(
            b + 0x10,
            Ty::I32,
            format!("{p}.distance_swum"),
            "how far it swam towards swims_to",
        );
        l.f(
            b + 0x14,
            Ty::I32,
            format!("{p}.leg_length"),
            "how far it was when it set out (16 bits used)",
        );
    }
    l.f(
        0xc0,
        Ty::I32,
        "thrown_fish.x",
        "a thrown R_FISH: x (not 0: it is there again on entry)",
    );
    l.f(0xc4, Ty::I32, "thrown_fish.y", "the fish: y");
    l.f(0xc8, Ty::I32, "thrown_fish.z", "the fish: z");
    l.l(
        0xcc,
        Ty::U32,
        "events",
        Label::Flags(RUINS_FLAGS),
        "RUINS's events (one parrot code at a time)",
    );
    l.l(
        0xd0,
        Ty::U16,
        "combat_test_enemies_alive",
        Label::Bits(16),
        "the combat test's enemies that came and are alive, by number",
    );
    l.l(
        0xd2,
        Ty::U16,
        "combat_test_enemies_killed",
        Label::Bits(16),
        "those that were killed",
    );
    l.l(
        0xd4,
        Ty::U32,
        "mysticism_test_holes_filled",
        Label::Bits(16),
        "the mysticism test's holes filled (column + 4 (row - 1)); all 16 solve it",
    );
    l.f(0xd8, Ty::U8, "timers_in_use", "timer slots in use, 0..5");
    for (i, n) in ["1a", "1b", "2a", "2b", "3a", "3b"].iter().enumerate() {
        l.f(
            0xd9 + i,
            Ty::U8,
            format!("symbol_stone_rotation.stone_{n}"),
            "a stone's rotation 0..2 (solved: 1a 0 and 1b 0, 2a 0 and 2b 0, 3a 2 and 3b 0)",
        );
    }
    l.f(
        0xdf,
        Ty::I8,
        "stepping_platform_next",
        "the next of the platforms MPL_1A..1E to step on",
    );
    l.f(
        0xe0,
        Ty::U8,
        "stepping_platform_last",
        "the last correct platform (0xff none)",
    );
    l.l(
        0xe1,
        Ty::U8,
        "keylocks_filled.a",
        Label::Flags(LOCKS),
        "KEYLOCK_A1..6 filled",
    );
    l.l(
        0xe2,
        Ty::U8,
        "keylocks_filled.b",
        Label::Flags(LOCKS),
        "KEYLOCK_B1..4 filled",
    );
    l.l(
        0xe3,
        Ty::U8,
        "keylocks_filled.c",
        Label::Flags(LOCKS),
        "KEYLOCK_C1..2 filled",
    );
    l.f(
        0xe4,
        Ty::U8,
        "parrot_codes_taught",
        "codes C, D, E taught in order: 1, 2, 3 (3 opens DOOR3, QUESTLOG_MASTERDEFENCE)",
    );
    l.f(
        0xe5,
        Ty::U8,
        "old_one_fight_stage",
        "0 not started, 10/20/30/40 waves 1..4 beaten, 50 the finale done",
    );
    l.l(
        0xe6,
        Ty::U8,
        "crystals_in_machine",
        Label::Flags(CRYSTALS5),
        "crystals in the machine (0xff fired); reset on entering level 1",
    );
    l.unused(0xe7, 1);
    l.l(
        0xe8,
        Ty::U8,
        "timed_switches.pressed",
        Label::Flags(SWITCHES),
        "SWITCHD01..05 pressed in a timed run; reset on entry",
    );
    l.l(
        0xe9,
        Ty::U8,
        "timed_switches.time_over",
        Label::Flags(SWITCHES),
        "those whose time ran out after the next one was pressed",
    );
    l.l(
        0xea,
        Ty::U16,
        "torches_lit",
        Label::Flags(TORCHES),
        "torches lit (0x969 solved); rebuilt from the objects, so writing it does nothing",
    );
    l.bytes(
        0xec,
        &[
            (
                "combat_master_stage",
                "0 never, 1 trial started, 2 talked to after passing",
            ),
            (
                "magic_master_stage",
                "0 never, 1 trial started, 2 talked to after passing",
            ),
            (
                "mysticism_master_stage",
                "0 never, 1 trial started, 2 talked to after passing",
            ),
            (
                "defence_master_stage",
                "0 never, 1 trial started, 2 talked to after passing",
            ),
            (
                "boulder_chase_begun?",
                "1 = the boulder chase reached the first fight",
            ),
            ("talked_to_temple_chief?", "1 = the repair quest given"),
        ],
    );
    l.l(
        0xf2,
        Ty::U8,
        "fires_lit",
        Label::Flags(&["fire_1", "fire_2"]),
        "fires lit (both at the start)",
    );
    l.f(
        0xf3,
        Ty::U8,
        "final_dialogue_played?",
        "1 = the final dialogue played",
    );
    l.f(
        0xf4,
        Ty::U8,
        "energy_pearl_remark_made?",
        "1 = the hero's line about the power pearl said",
    );
    l.unused(0xf5, 3);
    l.finish("RUINS", 0xf8)
}

const CRYSTALS5: &[&str] = &["green", "yellow", "blue", "red", "white"];

#[cfg(test)]
mod tests {
    use super::*;

    /// The fans: each at a place of its own, a name and a bit for each, in bytes of their own.
    #[test]
    fn every_fan_has_its_bit() {
        assert_eq!(FANS.len(), FAN_NAMES.len());
        for (i, f) in FANS.iter().enumerate() {
            assert!(!FANS[..i].contains(f), "{f:?} twice");
            assert!(f.0 == 9 || f.0 == 10);
        }
        let layout = layout(5);
        let field = layout.iter().find(|f| f.name == "fans_blown_up").unwrap();
        assert_eq!((field.off, field.ty), (FANS_BLOWN_UP, Ty::U16));
        assert!(FANS.len() <= 16);
        // Not in what the game writes there at the start: the shop, 0x41 bytes of it.
        assert!(layout
            .iter()
            .any(|f| f.off == FANS_BLOWN_UP + 2 && f.label == Label::Unused));
    }

    #[test]
    fn events_go_back_and_forth() {
        for (world, stage, id, name) in EVENTS {
            let stage = (*stage).max(1);
            assert_eq!(event_name(*world, stage, *id), Some(*name));
            assert_eq!(event_id(*world, stage, name), Some(*id));
        }
    }
}
