//! Campaign mission catalog, world-map territories, and biome themes.

use crate::weather::Sky;

#[derive(Debug, Clone, Copy)]
pub struct CampaignMission {
    pub id: &'static str,
    pub display_name: &'static str,
    pub file: &'static str,
    pub territory: Territory,
    /// Zero-based index inside the original territory campaign TextAsset so
    /// World Map progression always plays missions in original order regardless
    /// of array position in [`CAMPAIGN_MISSIONS`].
    pub stage: u8,
}

/// `WorldTerritory3D`: a campaign on the map of the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Territory {
    Vietnam,
    Cambodia,
    Indonesia,
    HongKong,
    SouthKorea,
    India,
    Philippines,
    NewGuinea,
    Kazakhstan,
    America,
    Panama,
    Congo,
    Hawaii,
    Amazon,
    Ukraine,
    WhiteHouse,
    CovertAmmo,
    CovertDash,
    CovertMacBrover,
    CovertMech,
    CovertTimeBro,
    CovertAlien,
    MuscleTemple1,
    MuscleTemple2,
    MuscleTemple3,
    MuscleTemple4,
}

impl Territory {
    /// `properties.theme`.
    pub fn theme(self) -> BiomeTheme {
        match self {
            Self::HongKong
            | Self::SouthKorea
            | Self::CovertMacBrover
            | Self::CovertMech
            | Self::CovertTimeBro => BiomeTheme::City,
            Self::India | Self::NewGuinea => BiomeTheme::BurningJungle,
            Self::America => BiomeTheme::Hell,
            Self::Ukraine | Self::Kazakhstan => BiomeTheme::Forest,
            Self::WhiteHouse => BiomeTheme::America,
            Self::MuscleTemple1
            | Self::MuscleTemple2
            | Self::MuscleTemple3
            | Self::MuscleTemple4 => BiomeTheme::Desert,
            _ => BiomeTheme::Jungle,
        }
    }

    /// `weatherType`.
    pub fn sky(self) -> Sky {
        match self {
            Self::India | Self::NewGuinea | Self::Kazakhstan => Sky::Burning,
            Self::CovertMacBrover | Self::CovertMech | Self::CovertTimeBro => Sky::Night,
            Self::America | Self::CovertAmmo => Sky::Overcast,
            _ => Sky::Day,
        }
    }
}

/// Campaign missions (`CAMPAIGN_MISSIONS` indices are persisted in `progress.json`;
/// append new missions at the end and set `stage` to their original campaign index).
pub const CAMPAIGN_MISSIONS: &[CampaignMission] = &[
    CampaignMission {
        id: "level1a",
        display_name: "1. JUNGLE INSERTION",
        file: "levels/level1a.full",
        territory: Territory::Vietnam,
        stage: 0,
    },
    CampaignMission {
        id: "level1",
        display_name: "2. BURNING BRIDGE",
        file: "levels/level1.full",
        territory: Territory::Vietnam,
        stage: 1,
    },
    CampaignMission {
        id: "level2b",
        display_name: "3. HIGHLAND AMBUSH",
        file: "levels/level2b.full",
        territory: Territory::Vietnam,
        stage: 2,
    },
    CampaignMission {
        id: "level2",
        display_name: "4. FORTRESS SUMMIT",
        file: "levels/level2.full",
        territory: Territory::Vietnam,
        stage: 3,
    },
    CampaignMission {
        id: "level3b",
        display_name: "5. OUTPOST ASSAULT",
        file: "levels/level3b.full",
        territory: Territory::Cambodia,
        stage: 0,
    },
    CampaignMission {
        id: "level_suicide",
        display_name: "6. BOMBER VALLEY",
        file: "levels/level_suicide.full",
        territory: Territory::Cambodia,
        stage: 1,
    },
    CampaignMission {
        id: "level_trucks",
        display_name: "7. CONVOY RUN",
        file: "levels/level_trucks.full",
        territory: Territory::Cambodia,
        stage: 2,
    },
    CampaignMission {
        id: "level_kopterboss",
        display_name: "8. TERRORCOPTER BOSS",
        file: "levels/level_kopterboss.full",
        territory: Territory::Cambodia,
        stage: 3,
    },
    CampaignMission {
        id: "level_dogs",
        display_name: "9. DOG KENNELS",
        file: "levels/level_dogs.full",
        territory: Territory::Indonesia,
        stage: 0,
    },
    CampaignMission {
        id: "level_propane",
        display_name: "10. PROPANE GAUNTLET",
        file: "levels/level_propane.full",
        territory: Territory::Indonesia,
        stage: 1,
    },
    CampaignMission {
        id: "level_scout",
        display_name: "11. SCOUT & TANK",
        file: "levels/level_scout.full",
        territory: Territory::Indonesia,
        stage: 2,
    },
    CampaignMission {
        id: "level_mooklauncher",
        display_name: "12. MOOK LAUNCHER",
        file: "levels/level_mooklauncher.full",
        territory: Territory::Indonesia,
        stage: 3,
    },
    CampaignMission {
        id: "level_city1",
        display_name: "13. CITY ASSAULT",
        file: "levels/level_city1.full",
        territory: Territory::HongKong,
        stage: 0,
    },
    CampaignMission {
        id: "level_burning1",
        display_name: "14. BURNING JUNGLE",
        file: "levels/level_burning1.full",
        territory: Territory::India,
        stage: 0,
    },
    CampaignMission {
        id: "level_hell1",
        display_name: "15. GATES OF HELL",
        file: "levels/level_hell1.full",
        territory: Territory::America,
        stage: 2,
    },
    CampaignMission {
        id: "level_alien1",
        display_name: "16. ALIEN HIVE",
        file: "levels/level_alien1.full",
        territory: Territory::Amazon,
        stage: 1,
    },
    CampaignMission {
        id: "level_hell_portal",
        display_name: "17. HELL PORTAL",
        file: "levels/level_hell_portal.full",
        territory: Territory::America,
        stage: 7,
    },
    CampaignMission {
        id: "level_sandworm",
        display_name: "18. SANDWORM BOSS",
        file: "levels/level_sandworm.full",
        territory: Territory::Panama,
        stage: 5,
    },
    CampaignMission {
        id: "level_mammoth",
        display_name: "19. MECH & MAMMOTH",
        file: "levels/level_mammoth.full",
        territory: Territory::India,
        stage: 2,
    },
    CampaignMission {
        id: "level_turrets",
        display_name: "20. TURRET FORTRESS",
        file: "levels/level_turrets.full",
        territory: Territory::Ukraine,
        stage: 2,
    },
    CampaignMission {
        id: "level_skyfortress",
        display_name: "21. SKY FORTRESS BOSS",
        file: "levels/level_skyfortress.full",
        territory: Territory::SouthKorea,
        stage: 4,
    },
    CampaignMission {
        id: "level_alienqueen",
        display_name: "22. ALIEN QUEEN BOSS",
        file: "levels/level_alienqueen.full",
        territory: Territory::Congo,
        stage: 4,
    },
    CampaignMission {
        id: "level_beefysatan",
        display_name: "23. SATAN TRUE FORM",
        file: "levels/level_beefysatan.full",
        territory: Territory::America,
        stage: 11,
    },
    CampaignMission {
        id: "level_megasatan",
        display_name: "24. MEGA SATAN FINAL",
        file: "levels/level_megasatan.full",
        territory: Territory::America,
        stage: 13,
    },
    CampaignMission {
        id: "level_goliath",
        display_name: "25. GOLIATH TERRORBOT",
        file: "levels/level_goliath.full",
        territory: Territory::Ukraine,
        stage: 3,
    },
    CampaignMission {
        id: "level_grenadier",
        display_name: "26. GRENADIER INTRO",
        file: "levels/level_grenadier.full",
        territory: Territory::HongKong,
        stage: 1,
    },
    CampaignMission {
        id: "level_city_demo",
        display_name: "27. CITY DEMO",
        file: "levels/level_city_demo.full",
        territory: Territory::HongKong,
        stage: 2,
    },
    CampaignMission {
        id: "level_city_ziplines",
        display_name: "28. CITY ZIPLINES",
        file: "levels/level_city_ziplines.full",
        territory: Territory::HongKong,
        stage: 3,
    },
    CampaignMission {
        id: "level_drills_bombardment",
        display_name: "29. DRILL BOMBARDMENT",
        file: "levels/level_drills_bombardment.full",
        territory: Territory::India,
        stage: 1,
    },
    CampaignMission {
        id: "level_korea_ziplines",
        display_name: "30. SEOUL ZIPLINES",
        file: "levels/level_korea_ziplines.full",
        territory: Territory::SouthKorea,
        stage: 0,
    },
    CampaignMission {
        id: "level_big_suicide",
        display_name: "31. BIG SUICIDE INTRO",
        file: "levels/level_big_suicide.full",
        territory: Territory::SouthKorea,
        stage: 1,
    },
    CampaignMission {
        id: "level_grenadier_pit",
        display_name: "32. GRENADIER PIT",
        file: "levels/level_grenadier_pit.full",
        territory: Territory::SouthKorea,
        stage: 2,
    },
    CampaignMission {
        id: "level_quiet_city",
        display_name: "33. QUIET CITY",
        file: "levels/level_quiet_city.full",
        territory: Territory::SouthKorea,
        stage: 3,
    },
    CampaignMission {
        id: "level_short_bunker",
        display_name: "34. SHORT BUNKER",
        file: "levels/level_short_bunker.full",
        territory: Territory::Ukraine,
        stage: 0,
    },
    CampaignMission {
        id: "level_bunker_islands",
        display_name: "35. BUNKER ISLANDS",
        file: "levels/level_bunker_islands.full",
        territory: Territory::Ukraine,
        stage: 1,
    },
    CampaignMission {
        id: "level_panama_start",
        display_name: "36. PANAMA START",
        file: "levels/level_panama_start.full",
        territory: Territory::Panama,
        stage: 0,
    },
    CampaignMission {
        id: "level_panama_prelude",
        display_name: "37. PANAMA PRELUDE",
        file: "levels/level_panama_prelude.full",
        territory: Territory::Panama,
        stage: 1,
    },
    CampaignMission {
        id: "level_panama_aliens",
        display_name: "38. PANAMA ALIENS AT END",
        file: "levels/level_panama_aliens.full",
        territory: Territory::Panama,
        stage: 2,
    },
    CampaignMission {
        id: "level_panama_facehuggers",
        display_name: "39. PANAMA FACEHUGGERS",
        file: "levels/level_panama_facehuggers.full",
        territory: Territory::Panama,
        stage: 3,
    },
    CampaignMission {
        id: "level_panama_cliff",
        display_name: "40. PANAMA CLIFF CHASE",
        file: "levels/level_panama_cliff.full",
        territory: Territory::Panama,
        stage: 4,
    },
    CampaignMission {
        id: "level_congo_elevator",
        display_name: "41. CONGO CAVE ELEVATOR",
        file: "levels/level_congo_elevator.full",
        territory: Territory::Congo,
        stage: 0,
    },
    CampaignMission {
        id: "level_congo_deeper",
        display_name: "42. CONGO CAVE DEEPER",
        file: "levels/level_congo_deeper.full",
        territory: Territory::Congo,
        stage: 1,
    },
    CampaignMission {
        id: "level_congo_backtoback",
        display_name: "43. CONGO BACK TO BACK",
        file: "levels/level_congo_backtoback.full",
        territory: Territory::Congo,
        stage: 2,
    },
    CampaignMission {
        id: "level_congo_brute",
        display_name: "44. CONGO BRUTE & SPIKES",
        file: "levels/level_congo_brute.full",
        territory: Territory::Congo,
        stage: 3,
    },
    CampaignMission {
        id: "level_amazon_alien0",
        display_name: "45. AMAZON ALIEN INVASION",
        file: "levels/level_amazon_alien0.full",
        territory: Territory::Amazon,
        stage: 0,
    },
    CampaignMission {
        id: "level_amazon_mosquitoes",
        display_name: "46. AMAZON MOSQUITOES",
        file: "levels/level_amazon_mosquitoes.full",
        territory: Territory::Amazon,
        stage: 2,
    },
    CampaignMission {
        id: "level_amazon_survival",
        display_name: "47. AMAZON HOLDOUT",
        file: "levels/level_amazon_survival.full",
        territory: Territory::Amazon,
        stage: 3,
    },
    CampaignMission {
        id: "level_amazon_boss",
        display_name: "48. HEART OF THE HIVE",
        file: "levels/level_amazon_boss.full",
        territory: Territory::Amazon,
        stage: 4,
    },
    CampaignMission {
        id: "level_hell_portal_intro",
        display_name: "49. PORTAL INTRO",
        file: "levels/level_hell_portal_intro.full",
        territory: Territory::America,
        stage: 0,
    },
    CampaignMission {
        id: "level_hell_intro_zip",
        display_name: "50. HELL ZIPLINES",
        file: "levels/level_hell_intro_zip.full",
        territory: Territory::America,
        stage: 1,
    },
    CampaignMission {
        id: "level_hell_tomb",
        display_name: "51. TOMB OF UNF ZIP",
        file: "levels/level_hell_tomb.full",
        territory: Territory::America,
        stage: 3,
    },
    CampaignMission {
        id: "level_hell_temple",
        display_name: "52. HELL TEMPLE",
        file: "levels/level_hell_temple.full",
        territory: Territory::America,
        stage: 4,
    },
    CampaignMission {
        id: "level_hell_trench",
        display_name: "53. TRENCH OF SOULS",
        file: "levels/level_hell_trench.full",
        territory: Territory::America,
        stage: 5,
    },
    CampaignMission {
        id: "level_hell_satan_taunt",
        display_name: "54. SATAN TAUNT",
        file: "levels/level_hell_satan_taunt.full",
        territory: Territory::America,
        stage: 6,
    },
    CampaignMission {
        id: "level_hell_deep_throat",
        display_name: "55. DEEP THROAT",
        file: "levels/level_hell_deep_throat.full",
        territory: Territory::America,
        stage: 8,
    },
    CampaignMission {
        id: "level_hell_gates",
        display_name: "56. GATES OF SOULS",
        file: "levels/level_hell_gates.full",
        territory: Territory::America,
        stage: 9,
    },
    CampaignMission {
        id: "level_hell_worm_trap",
        display_name: "57. WORM TRAP",
        file: "levels/level_hell_worm_trap.full",
        territory: Territory::America,
        stage: 10,
    },
    CampaignMission {
        id: "level_hell_satan_run",
        display_name: "58. SATAN RUN",
        file: "levels/level_hell_satan_run.full",
        territory: Territory::America,
        stage: 12,
    },
    CampaignMission {
        id: "level_ng_bombardment",
        display_name: "59. BOMBARDMENT RUN",
        file: "levels/level_ng_bombardment.full",
        territory: Territory::NewGuinea,
        stage: 0,
    },
    CampaignMission {
        id: "level_ng_scout",
        display_name: "60. BURNING SCOUTS",
        file: "levels/level_ng_scout.full",
        territory: Territory::NewGuinea,
        stage: 1,
    },
    CampaignMission {
        id: "level_ng_tanks",
        display_name: "61. TANK ASSAULT",
        file: "levels/level_ng_tanks.full",
        territory: Territory::NewGuinea,
        stage: 2,
    },
    CampaignMission {
        id: "level_ng_boss",
        display_name: "62. GR666 SWISS ARMY",
        file: "levels/level_ng_boss.full",
        territory: Territory::NewGuinea,
        stage: 3,
    },
    CampaignMission {
        id: "level_kz_sawmill",
        display_name: "63. SAW MILL",
        file: "levels/level_kz_sawmill.full",
        territory: Territory::Kazakhstan,
        stage: 0,
    },
    CampaignMission {
        id: "level_kz_base1",
        display_name: "64. BASE 1",
        file: "levels/level_kz_base1.full",
        territory: Territory::Kazakhstan,
        stage: 1,
    },
    CampaignMission {
        id: "level_kz_industrial",
        display_name: "65. INDUSTRIAL YARD",
        file: "levels/level_kz_industrial.full",
        territory: Territory::Kazakhstan,
        stage: 2,
    },
    CampaignMission {
        id: "level_kz_boss",
        display_name: "66. RAIL FORTRESS BOSS",
        file: "levels/level_kz_boss.full",
        territory: Territory::Kazakhstan,
        stage: 3,
    },
    CampaignMission {
        id: "level_hi_sawblades",
        display_name: "67. SAWBLADES AND ALIENS",
        file: "levels/level_hi_sawblades.full",
        territory: Territory::Hawaii,
        stage: 0,
    },
    CampaignMission {
        id: "level_hi_melters",
        display_name: "68. MELTERS INTRO",
        file: "levels/level_hi_melters.full",
        territory: Territory::Hawaii,
        stage: 1,
    },
    CampaignMission {
        id: "level_hi_broodworms",
        display_name: "69. BROOD WORMS 2.0",
        file: "levels/level_hi_broodworms.full",
        territory: Territory::Hawaii,
        stage: 2,
    },
    CampaignMission {
        id: "level_hi_worm_diving",
        display_name: "70. WORM DIVING",
        file: "levels/level_hi_worm_diving.full",
        territory: Territory::Hawaii,
        stage: 3,
    },
    CampaignMission {
        id: "level_hi_worm_boss",
        display_name: "71. WORM BOSS BIG",
        file: "levels/level_hi_worm_boss.full",
        territory: Territory::Hawaii,
        stage: 4,
    },
    CampaignMission {
        id: "level_ph_village",
        display_name: "72. JUNGLE VILLAGE",
        file: "levels/level_ph_village.full",
        territory: Territory::Philippines,
        stage: 0,
    },
    CampaignMission {
        id: "level_ph_mookdoor",
        display_name: "73. MOOK FORTRESS",
        file: "levels/level_ph_mookdoor.full",
        territory: Territory::Philippines,
        stage: 1,
    },
    CampaignMission {
        id: "level_ph_knife_suicide",
        display_name: "74. SUICIDE FLASHBACK",
        file: "levels/level_ph_knife_suicide.full",
        territory: Territory::Philippines,
        stage: 2,
    },
    CampaignMission {
        id: "level_ph_dolph_boss",
        display_name: "75. DOLF LASERHAWK",
        file: "levels/level_ph_dolph_boss.full",
        territory: Territory::Philippines,
        stage: 3,
    },
    CampaignMission {
        id: "level_whitehouse",
        display_name: "76. THE WHITE HOUSE",
        file: "levels/level_whitehouse.full",
        territory: Territory::WhiteHouse,
        stage: 0,
    },
    CampaignMission {
        id: "level_covert_ammo",
        display_name: "77. COVERT: AMMO",
        file: "levels/level_covert_ammo.full",
        territory: Territory::CovertAmmo,
        stage: 0,
    },
    CampaignMission {
        id: "level_covert_dash",
        display_name: "78. COVERT: DASH",
        file: "levels/level_covert_dash.full",
        territory: Territory::CovertDash,
        stage: 0,
    },
    CampaignMission {
        id: "level_covert_macbrover",
        display_name: "79. COVERT: MACBROVER",
        file: "levels/level_covert_macbrover.full",
        territory: Territory::CovertMacBrover,
        stage: 0,
    },
    CampaignMission {
        id: "level_covert_mech",
        display_name: "80. COVERT: MECH DROP",
        file: "levels/level_covert_mech.full",
        territory: Territory::CovertMech,
        stage: 0,
    },
    CampaignMission {
        id: "level_covert_timebro",
        display_name: "81. COVERT: TIME BRO",
        file: "levels/level_covert_timebro.full",
        territory: Territory::CovertTimeBro,
        stage: 0,
    },
    CampaignMission {
        id: "level_covert_alien",
        display_name: "82. COVERT: ALIEN HIVE",
        file: "levels/level_covert_alien.full",
        territory: Territory::CovertAlien,
        stage: 0,
    },
    CampaignMission {
        id: "level_temple1",
        display_name: "83. MUSCLE TEMPLE 1",
        file: "levels/level_temple1.full",
        territory: Territory::MuscleTemple1,
        stage: 0,
    },
    CampaignMission {
        id: "level_temple2_oasis",
        display_name: "84. MUSCLE TEMPLE 2: OASIS",
        file: "levels/level_temple2_oasis.full",
        territory: Territory::MuscleTemple2,
        stage: 0,
    },
    CampaignMission {
        id: "level_temple2_flex",
        display_name: "85. MUSCLE TEMPLE 2: INVINCIBLE FLEX",
        file: "levels/level_temple2_flex.full",
        territory: Territory::MuscleTemple2,
        stage: 1,
    },
    CampaignMission {
        id: "level_temple3_approach",
        display_name: "86. MUSCLE TEMPLE 3: DESERT APPROACH",
        file: "levels/level_temple3_approach.full",
        territory: Territory::MuscleTemple3,
        stage: 0,
    },
    CampaignMission {
        id: "level_temple3_caves",
        display_name: "87. MUSCLE TEMPLE 3: CAVES ESCAPE",
        file: "levels/level_temple3_caves.full",
        territory: Territory::MuscleTemple3,
        stage: 1,
    },
    CampaignMission {
        id: "level_temple4_dig",
        display_name: "88. MUSCLE TEMPLE 4: DESERT DIG",
        file: "levels/level_temple4_dig.full",
        territory: Territory::MuscleTemple4,
        stage: 0,
    },
    CampaignMission {
        id: "level_temple4_caves",
        display_name: "89. MUSCLE TEMPLE 4: TEMPLE CAVES",
        file: "levels/level_temple4_caves.full",
        territory: Territory::MuscleTemple4,
        stage: 1,
    },
];

/// Entry for a Versus Deathmatch / BroDown arena extracted from
/// `DefaultDeathmatch` or `DefaultBrodown` in `levels.assetbundle`.
#[derive(Debug, Clone, Copy)]
pub struct VersusArena {
    pub id: &'static str,
    pub display_name: &'static str,
    pub file: &'static str,
}

/// All 15 official `DefaultDeathmatch` PvP arenas from `/Applications/Broforce.app`.
pub const VERSUS_ARENAS: &[VersusArena] = &[
    VersusArena {
        id: "dm_00",
        display_name: "MELEE JUNGLE",
        file: "levels/dm_00.full",
    },
    VersusArena {
        id: "dm_01",
        display_name: "BURNING JUNGLE",
        file: "levels/dm_01.full",
    },
    VersusArena {
        id: "dm_02",
        display_name: "CRATES FOREST",
        file: "levels/dm_02.full",
    },
    VersusArena {
        id: "dm_03",
        display_name: "MELEE AMERICA",
        file: "levels/dm_03.full",
    },
    VersusArena {
        id: "dm_04",
        display_name: "FLAT JUNGLE",
        file: "levels/dm_04.full",
    },
    VersusArena {
        id: "dm_05",
        display_name: "FLAT FOREST NIGHT",
        file: "levels/dm_05.full",
    },
    VersusArena {
        id: "dm_06",
        display_name: "MELEE CITY 4",
        file: "levels/dm_06.full",
    },
    VersusArena {
        id: "dm_07",
        display_name: "CRATES CAVE",
        file: "levels/dm_07.full",
    },
    VersusArena {
        id: "dm_08",
        display_name: "MELEE FOREST",
        file: "levels/dm_08.full",
    },
    VersusArena {
        id: "dm_09",
        display_name: "MELEE JUNGLE 2",
        file: "levels/dm_09.full",
    },
    VersusArena {
        id: "dm_10",
        display_name: "MELEE CITY 8",
        file: "levels/dm_10.full",
    },
    VersusArena {
        id: "dm_11",
        display_name: "ALIEN CAVE",
        file: "levels/dm_11.full",
    },
    VersusArena {
        id: "dm_12",
        display_name: "MELEE FOREST NIGHT",
        file: "levels/dm_12.full",
    },
    VersusArena {
        id: "dm_13",
        display_name: "BURNING BOMBARDMENT",
        file: "levels/dm_13.full",
    },
    VersusArena {
        id: "dm_14",
        display_name: "ALIEN CAVE CHIMNEY",
        file: "levels/dm_14.full",
    },
];

/// Sudden-death tie-breaker arena from `DefaultBrodown` (`GameMode.BroDown`).
pub const BRODOWN_ARENA: VersusArena = VersusArena {
    id: "brodown_0",
    display_name: "BRODOWN: BURNING ARENA",
    file: "levels/brodown_0.full",
};

/// All 5 official Race courses from `DefaultRace` (`GameMode.Race`).
pub const RACE_COURSES: &[VersusArena] = &[
    VersusArena {
        id: "race_00",
        display_name: "BOMBARDMENT RUN 1",
        file: "levels/race_00.full",
    },
    VersusArena {
        id: "race_01",
        display_name: "FIRST RUN",
        file: "levels/race_01.full",
    },
    VersusArena {
        id: "race_02",
        display_name: "HORIZONTAL SHORT 4",
        file: "levels/race_02.full",
    },
    VersusArena {
        id: "race_03",
        display_name: "SECOND RUN",
        file: "levels/race_03.full",
    },
    VersusArena {
        id: "race_04",
        display_name: "BOMBARDMENT RUN 2",
        file: "levels/race_04.full",
    },
];

/// All 11 boss stages from `BossRushCampaign` (`LevelSelectionController.BossRushCampaign`).
pub const BOSS_RUSH_MISSIONS: &[VersusArena] = &[
    VersusArena {
        id: "boss_00",
        display_name: "1. TERRORCOPTER",
        file: "levels/boss_00.full",
    },
    VersusArena {
        id: "boss_01",
        display_name: "2. GR666",
        file: "levels/boss_01.full",
    },
    VersusArena {
        id: "boss_02",
        display_name: "3. MAMMOTH KOPTER",
        file: "levels/boss_02.full",
    },
    VersusArena {
        id: "boss_03",
        display_name: "4. TERROR TANK",
        file: "levels/boss_03.full",
    },
    VersusArena {
        id: "boss_04",
        display_name: "5. MAMMOTH TANK",
        file: "levels/boss_04.full",
    },
    VersusArena {
        id: "boss_05",
        display_name: "6. WALL OF GUNS",
        file: "levels/boss_05.full",
    },
    VersusArena {
        id: "boss_06",
        display_name: "7. GOLIATH MECH",
        file: "levels/boss_06.full",
    },
    VersusArena {
        id: "boss_07",
        display_name: "8. ALIEN SANDWORM",
        file: "levels/boss_07.full",
    },
    VersusArena {
        id: "boss_08",
        display_name: "9. ALIEN QUEEN",
        file: "levels/boss_08.full",
    },
    VersusArena {
        id: "boss_09",
        display_name: "10. WORM DIVING",
        file: "levels/boss_09.full",
    },
    VersusArena {
        id: "boss_10",
        display_name: "11. GIANT SANDWORM",
        file: "levels/boss_10.full",
    },
];

/// Total stages in the classic linear Arcade campaign (`VIETNAM`, `0..=63`).
pub const ARCADE_LEVEL_COUNT: usize = 64;

/// Relative path under `assets/local/` for an Arcade (`VIETNAM`) stage.
pub fn arcade_level_file(index: usize) -> String {
    format!(
        "levels/arcade/arcade_{:02}.full",
        index % ARCADE_LEVEL_COUNT
    )
}

/// Authentic helicopter biome-transition flights in Arcade mode
/// (`GameModeController.cs:903-938`: `11 -> City`, `16 -> BurningJungle`,
/// `19 -> Vietnam`, `23 -> Forest`, `30 -> Vietnam`, `50 -> Hell`).
pub fn arcade_has_flight_before(next_index: usize) -> bool {
    matches!(next_index, 11 | 16 | 19 | 23 | 30 | 50)
}

/// Maps an Arcade (`VIETNAM`) stage index to the matching biome/sky [`Territory`]
/// for helicopter flights (`GameModeController.cs:903-938`).
pub fn arcade_territory(index: usize) -> Territory {
    match index % ARCADE_LEVEL_COUNT {
        0..=10 => Territory::Vietnam,
        11..=15 => Territory::HongKong,
        16..=18 => Territory::India,
        19..=22 => Territory::Vietnam,
        23..=29 => Territory::Kazakhstan,
        30..=49 => Territory::Vietnam,
        _ => Territory::America,
    }
}

/// Original `LevelTheme` (`LevelTheme.cs`) biome palette selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BiomeTheme {
    #[default]
    Jungle,
    City,
    BurningJungle,
    Forest,
    Hell,
    America,
    Desert,
}

impl BiomeTheme {
    pub fn from_raw(theme: u8) -> Self {
        match theme {
            1 => Self::City,
            2 => Self::BurningJungle,
            3 => Self::Forest,
            4 => Self::Hell,
            5 => Self::America,
            6 => Self::Desert,
            _ => Self::Jungle,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Jungle => "jungle",
            Self::City => "city",
            Self::BurningJungle => "burning_jungle",
            Self::Forest => "forest",
            Self::Hell => "hell",
            Self::America => "america",
            Self::Desert => "desert",
        }
    }
}
