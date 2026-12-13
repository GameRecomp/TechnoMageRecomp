// SPDX-License-Identifier: MIT
//! Readable names for what a saved game counts and for where it is, after what the game calls
//! them in English: the items by group, the levels, the worlds.

/// Every item of the game's table, in its order: the group it is listed in and its name.
pub const ITEMS: [(&str, &str); 163] = [
    ("weapons", "dagger"),
    ("weapons", "longsword"),
    ("weapons", "war_mace"),
    ("weapons", "war_hammer"),
    ("weapons", "axe"),
    ("weapons", "bow"),
    ("weapons", "fire_bow"),
    ("weapons", "water_bow"),
    ("spells", "fireball"),
    ("spells", "ice_claw"),
    ("spells", "vortex"),
    ("spells", "meteor"),
    ("spells", "lightning"),
    ("spells", "magic_shield"),
    ("spells", "earthquake"),
    ("defence", "ankh_amulet"),
    ("defence", "ring_of_life"),
    ("defence", "amulet_of_sorcery"),
    ("defence", "chain_mail"),
    ("defence", "stoneskin_belt"),
    ("defence", "magical_cape"),
    ("defence", "amulet_of_experience"),
    ("defence", "gloves_of_dexterity"),
    ("tools", "bomb"),
    ("tools", "radar"),
    ("tools", "accelerator"),
    ("tools", "grappling_hook"),
    ("ammunition", "arrows"),
    ("ammunition", "fire_arrows"),
    ("ammunition", "water_arrows"),
    ("potions", "small_healing_potion"),
    ("potions", "large_healing_potion"),
    ("potions", "small_combined_potion"),
    ("potions", "large_combined_potion"),
    ("potions", "small_mana_potion"),
    ("potions", "large_mana_potion"),
    ("potions", "anti_venom_herb"),
    ("potions", "anti_venom_potion"),
    ("magic_cubes", "strength_cube"),
    ("magic_cubes", "intelligence_cube"),
    ("magic_cubes", "constitution_cube"),
    ("magic_cubes", "mysticism_cube"),
    ("keys", "copper_key"),
    ("keys", "silver_key"),
    ("keys", "gold_key"),
    ("keys", "steel_key"),
    ("keys", "riddle_key"),
    ("equipment", "torch"),
    ("equipment", "burning_torch"),
    ("equipment", "compass"),
    ("equipment", "chalk"),
    ("equipment", "gold_coins"),
    ("crystals_of_eternity", "green_crystal_of_eternity"),
    ("crystals_of_eternity", "yellow_crystal_of_eternity"),
    ("crystals_of_eternity", "blue_crystal_of_eternity"),
    ("crystals_of_eternity", "red_crystal_of_eternity"),
    ("crystals_of_eternity", "white_crystal_of_eternity"),
    ("quest_items", "rose"),
    ("quest_items", "mrs_sengarns_books"),
    ("quest_items", "balloon"),
    ("quest_items", "shade_fern"),
    ("quest_items", "bread_and_butter"),
    ("quest_items", "wine_bottle"),
    ("quest_items", "sleeping_draught"),
    ("quest_items", "crowbar"),
    ("quest_items", "zantium_ore"),
    ("quest_items", "ol_raakes_kitten"),
    ("quest_items", "cork"),
    ("quest_items", "castor_oil"),
    ("quest_items", "empty_soup_plate"),
    ("quest_items", "tumpos_stew"),
    ("quest_items", "stew_with_castor_oil"),
    ("quest_items", "dynamite"),
    ("quest_items", "control_wheel"),
    ("quest_items", "oil_can"),
    ("quest_items", "black_telefloater_stone"),
    ("quest_items", "blue_telefloater_stone"),
    ("quest_items", "green_telefloater_stone"),
    ("quest_items", "red_telefloater_stone"),
    ("quest_items", "silverweed"),
    ("quest_items", "ice_flower"),
    ("quest_items", "sunflower"),
    ("quest_items", "autumn_flower"),
    ("quest_items", "spring_flower"),
    ("quest_items", "honeycomb"),
    ("quest_items", "oak_branch"),
    ("quest_items", "horpachs_magic_wand"),
    ("quest_items", "good_luck_potion"),
    ("quest_items", "yellow_crystal"),
    ("quest_items", "second_honeycomb"),
    ("quest_items", "empty_bucket"),
    ("quest_items", "bucket_of_fresh_water"),
    ("quest_items", "bee"),
    ("quest_items", "fish_seal"),
    ("quest_items", "horse_seal"),
    ("quest_items", "bird_seal"),
    ("quest_items", "shrinking_potion"),
    ("quest_items", "harp_strings"),
    ("quest_items", "knife"),
    ("quest_items", "mantis_silk"),
    ("quest_items", "bee_sting"),
    ("quest_items", "fairy_gold"),
    ("quest_items", "beehive"),
    ("quest_items", "wooden_mask"),
    ("quest_items", "empty_ray_glass"),
    ("quest_items", "ray_glass_with_moonbeams"),
    ("quest_items", "untested_antidote"),
    ("quest_items", "blessed_antidote"),
    ("quest_items", "tuning_fork"),
    ("quest_items", "honey_glass"),
    ("quest_items", "gear_wheel"),
    ("quest_items", "red_eye_stone"),
    ("quest_items", "green_eye_stone"),
    ("quest_items", "blue_eye_stone"),
    ("quest_items", "yellow_eye_stone"),
    ("quest_items", "canyon_lever"),
    ("quest_items", "red_lens"),
    ("quest_items", "green_lens"),
    ("quest_items", "blue_lens"),
    ("quest_items", "dragon_horn"),
    ("quest_items", "lever"),
    ("quest_items", "spectacles"),
    ("quest_items", "ash"),
    ("quest_items", "black_pearl"),
    ("quest_items", "belladonna"),
    ("quest_items", "empty_urn"),
    ("quest_items", "urn_with_ashes"),
    ("quest_items", "spell_book"),
    ("quest_items", "blue_iron_ball"),
    ("quest_items", "bucket"),
    ("quest_items", "pressed_bucket"),
    ("quest_items", "ruisornes_voting_coin"),
    ("quest_items", "gamblers_voting_coin"),
    ("quest_items", "cistornes_voting_coin"),
    ("quest_items", "evidence"),
    ("quest_items", "shovel"),
    ("quest_items", "blue_crystal"),
    ("quest_items", "stardust"),
    ("quest_items", "geode"),
    ("barter_goods", "book"),
    ("barter_goods", "amulet"),
    ("barter_goods", "crystal"),
    ("barter_goods", "dragon_tooth"),
    ("barter_goods", "egg_from_the_hive"),
    ("barter_goods", "goblet_of_mead"),
    ("barter_goods", "nut"),
    ("barter_goods", "mushroom"),
    ("barter_goods", "ring"),
    ("barter_goods", "skull"),
    ("quest_items", "mana_crystal_shard"),
    ("quest_items", "fish"),
    ("quest_items", "berries"),
    ("quest_items", "black_keystone"),
    ("quest_items", "white_keystone"),
    ("quest_items", "red_keystone"),
    ("quest_items", "blue_keystone"),
    ("quest_items", "green_keystone"),
    ("quest_items", "yellow_keystone"),
    ("quest_items", "energy_pearl"),
    ("quest_items", "seal_of_mysticism"),
    ("quest_items", "seal_of_combat"),
    ("quest_items", "seal_of_defence"),
    ("quest_items", "seal_of_magic"),
];

/// The item behind each item type of the shops, from type -33 on (the trade screen's table).
const SHOP: [u8; 105] = [
    8, 9, 10, 11, 12, 13, 14, 0, 1, 2, 3, 4, 5, 6, 7, 23, 24, 25, 26, 15, 16, 17, 18, 19, 20, 21,
    22, 49, 52, 53, 54, 55, 56, 27, 28, 29, 30, 31, 34, 35, 32, 33, 36, 37, 38, 39, 40, 41, 43, 42,
    44, 45, 50, 47, 48, 67, 60, 104, 105, 107, 51, 101, 72, 73, 65, 93, 94, 95, 98, 102, 110, 92,
    122, 123, 124, 125, 127, 126, 121, 74, 135, 88, 129, 138, 137, 158, 150, 151, 119, 120, 113,
    111, 114, 112, 136, 75, 76, 77, 78, 152, 153, 154, 155, 156, 157,
];

/// An item's name by its place in the game's table.
pub fn item(i: i64) -> Option<&'static str> {
    ITEMS.get(usize::try_from(i).ok()?).map(|x| x.1)
}

/// The place of the item called `name`.
pub fn item_index(name: &str) -> Option<i64> {
    ITEMS.iter().position(|x| x.1 == name).map(|i| i as i64)
}

/// The item a shop's item type stands for.
pub fn shop_item(t: i64) -> Option<&'static str> {
    let i = usize::try_from(t - crate::names::SHOP_FIRST).ok()?;
    item(i64::from(*SHOP.get(i)?))
}

/// A shop's item type for the item called `name`.
pub fn shop_index(name: &str) -> Option<i64> {
    let i = item_index(name)?;
    SHOP.iter()
        .position(|&x| i64::from(x) == i)
        .map(|t| t as i64 + crate::names::SHOP_FIRST)
}

/// The worlds' names by number.
pub const WORLDS: [&str; 9] = [
    "",
    "dreamertown",
    "steamertown",
    "hive",
    "fairy_forest",
    "canyon",
    "tower",
    "volcano",
    "ruins",
];

/// Each world's levels by the place they keep their state in (empty: no level keeps one there).
const LEVELS: [&[&str]; 9] = [
    &[],
    &[
        "dreamertown_by_day",
        "vesneggs_house",
        "sengarns_house",
        "encendes_house",
        "firnas_house",
        "school",
        "wine_trader",
        "inn",
        "library",
        "high_council",
        "rissens_house",
        "dreamertown_by_night",
        "dannys_house",
    ],
    &[
        "crypt_start",
        "crypt",
        "crypt_finale",
        "mine_entrance",
        "mine_rescue",
        "mine_passage",
        "mine_tipper_wagons",
        "living_quarters",
        "cemetery",
        "steamer_park",
        "scrapyard",
        "ol_raakes_house",
        "fulos_house",
        "hospital",
        "godons_house",
        "blacksmith",
        "inn",
        "shed",
        "trader",
    ],
    &[
        "entrance",
        "godon",
        "passage",
        "fredo",
        "labyrinth",
        "transfloater",
        "steep_tauron",
        "bridges",
        "graves",
        "finale",
    ],
    &[
        "tsa_jelon",
        "jelon",
        "start",
        "meadow",
        "goblin_camp",
        "jakhul",
        "jelon_house_1",
        "jelon_house_2",
        "irwen",
        "beetle_races",
        "dahlia",
        "tsa_jelon_house_1",
        "tsa_jelon_house_2",
        "cellar",
        "aruna",
        "siniver",
        "woodcarver",
        "stonehenge",
        "frozen_pool",
        "dark_forest_1",
        "dark_forest_2",
        "inner_forest",
    ],
    &[
        "shach_camp",
        "passage",
        "canyon_level_3",
        "canyon_level_4",
        "mine_shaft",
        "mine_finale",
        "mine_entrance",
        "mine_level_2",
        "talis_at_home",
        "caves",
        "caves_1",
        "caves_2",
        "caves_3",
    ],
    &[
        "entrance",
        "conference_rooms",
        "tower_level_3",
        "library",
        "intra_muros",
        "laboratory",
        "outside_a",
        "outside_b",
        "outside_c",
        "tower_trial_level",
        "village_trial_level",
        "outside_trial_level",
        "snow_world",
        "inside_a",
        "inside_b",
        "inside_c",
        "finale",
        "outside_d",
        "outside_e",
        "inside_d",
    ],
    &[
        "shachtown",
        "dungeon_level_1",
        "dungeon_level_2",
        "dungeon_level_3",
        "volcano_exterior_1",
        "volcano_exterior_2",
        "dungeon_level_4",
    ],
    &[
        "final_fight",
        "interior",
        "test_of_magic",
        "test_of_combat",
        "test_of_mysticism",
        "beach",
        "test_of_defence",
        "",
        "exterior_1",
        "interior_dungeon",
        "exterior_2",
    ],
];

/// Where each stage of a world (from 1 on) keeps its state (-1: nowhere).
const SLOTS: [&[i8]; 9] = [
    &[],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
    &[
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18,
    ],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
    &[
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, -1, -1, -1, -1, 11, 12, -1, -1, 13, 14, 15, 16, 17, 18,
        19, 20, -1, 21,
    ],
    &[
        0, 1, 2, 3, -1, 4, 5, -1, 6, 7, -1, -1, -1, -1, -1, 8, 9, 10, 11, 12,
    ],
    &[
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19,
    ],
    &[0, 1, 2, 3, 4, 5, -1, 6],
    &[0, 1, 2, 3, 4, 5, 6, -1, 8, 9, 10],
];

/// The name of the level whose state `world` keeps at `slot`: one for each, also where no level
/// is known.
pub fn level(world: u8, slot: usize) -> String {
    LEVELS
        .get(usize::from(world))
        .and_then(|l| l.get(slot))
        .filter(|n| !n.is_empty())
        .map_or_else(|| format!("level_kept_at_{slot}"), |n| (*n).to_owned())
}

/// The name of `stage` (from 1 on) of `world`.
pub fn stage(world: u8, stage: i64) -> Option<String> {
    let i = usize::try_from(stage).ok()?.checked_sub(1)?;
    let slot = *SLOTS.get(usize::from(world))?.get(i)?;
    Some(level(world, usize::try_from(slot).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_readable_and_tell_apart() {
        let readable = |n: &str| {
            !n.is_empty()
                && n.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        };
        let mut all: Vec<&str> = ITEMS.iter().map(|x| x.1).collect();
        assert!(all.iter().all(|n| readable(n)));
        all.sort_unstable();
        let n = all.len();
        all.dedup();
        assert_eq!(all.len(), n, "two items of one name");
        for (w, l) in LEVELS.iter().enumerate() {
            let mut l: Vec<&str> = l.iter().copied().filter(|n| !n.is_empty()).collect();
            assert!(l.iter().all(|n| readable(n)));
            let n = l.len();
            l.sort_unstable();
            l.dedup();
            assert_eq!(l.len(), n, "world {w}: two levels of one name");
        }
    }

    /// The tables here are the executable's (where it is at hand).
    #[cfg(feature = "exe")]
    #[test]
    fn the_tables_are_the_games() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let exe = root.join("orig/technomage/cd-de/TechnoMage.exe");
        let Ok(game) = crate::names::load(&exe) else {
            return;
        };
        assert_eq!(game.items.len(), ITEMS.len());
        assert_eq!(game.shop.len(), SHOP.len());
        for (name, &i) in game.shop.iter().zip(&SHOP) {
            assert_eq!(*name, game.items[usize::from(i)]);
        }
        for world in 1..=8u8 {
            let w = usize::from(world);
            let slots: Vec<i8> = game.stages[w].iter().map(|s| s.1).collect();
            assert_eq!(slots, SLOTS[w], "world {world}");
            for (_, slot) in game.stages[w].iter().filter(|s| s.0.is_some() && s.1 >= 0) {
                let name = LEVELS[w].get(*slot as usize).copied().unwrap_or("");
                assert!(!name.is_empty(), "world {world}, state {slot}");
            }
        }
    }

    #[test]
    fn items_and_shops_go_back_and_forth() {
        for (i, (_, n)) in ITEMS.iter().enumerate() {
            assert_eq!(item_index(n), Some(i as i64));
        }
        for t in -33..72 {
            assert_eq!(shop_index(shop_item(t).unwrap()), Some(t));
        }
        assert_eq!(shop_item(72), None);
    }
}
