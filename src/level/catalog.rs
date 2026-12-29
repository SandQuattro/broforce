//! Campaign mission catalog, world-map territories, and biome themes.

use crate::weather::Sky;

#[derive(Debug, Clone, Copy)]
pub struct CampaignMission {
    pub id: &'static str,
    pub display_name: &'static str,
    pub file: &'static str,
    pub territory: Territory,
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
    America,
    Panama,
    Congo,
    Amazon,
    Ukraine,
}

impl Territory {
    /// `properties.theme`.
    pub fn theme(self) -> BiomeTheme {
        match self {
            Self::HongKong | Self::SouthKorea => BiomeTheme::City,
            Self::India => BiomeTheme::BurningJungle,
            Self::America => BiomeTheme::Hell,
            Self::Ukraine => BiomeTheme::Forest,
            _ => BiomeTheme::Jungle,
        }
    }

    /// `weatherType`.
    pub fn sky(self) -> Sky {
        match self {
            Self::India => Sky::Burning,
            Self::America => Sky::Overcast,
            _ => Sky::Day,
        }
    }
}

/// Ordered Jungle campaign missions (`WM_Intro(mouse)` + `WM_Mission1(mouse)`).
pub const CAMPAIGN_MISSIONS: &[CampaignMission] = &[
    CampaignMission {
        id: "level1a",
        display_name: "1. JUNGLE INSERTION",
        file: "levels/level1a.full",
        territory: Territory::Vietnam,
    },
    CampaignMission {
        id: "level1",
        display_name: "2. BURNING BRIDGE",
        file: "levels/level1.full",
        territory: Territory::Vietnam,
    },
    CampaignMission {
        id: "level2b",
        display_name: "3. HIGHLAND AMBUSH",
        file: "levels/level2b.full",
        territory: Territory::Vietnam,
    },
    CampaignMission {
        id: "level2",
        display_name: "4. FORTRESS SUMMIT",
        file: "levels/level2.full",
        territory: Territory::Vietnam,
    },
    CampaignMission {
        id: "level3b",
        display_name: "5. OUTPOST ASSAULT",
        file: "levels/level3b.full",
        territory: Territory::Cambodia,
    },
    CampaignMission {
        id: "level_suicide",
        display_name: "6. BOMBER VALLEY",
        file: "levels/level_suicide.full",
        territory: Territory::Cambodia,
    },
    CampaignMission {
        id: "level_trucks",
        display_name: "7. CONVOY RUN",
        file: "levels/level_trucks.full",
        territory: Territory::Cambodia,
    },
    CampaignMission {
        id: "level_kopterboss",
        display_name: "8. TERRORCOPTER BOSS",
        file: "levels/level_kopterboss.full",
        territory: Territory::Cambodia,
    },
    CampaignMission {
        id: "level_dogs",
        display_name: "9. DOG KENNELS",
        file: "levels/level_dogs.full",
        territory: Territory::Indonesia,
    },
    CampaignMission {
        id: "level_propane",
        display_name: "10. PROPANE GAUNTLET",
        file: "levels/level_propane.full",
        territory: Territory::Indonesia,
    },
    CampaignMission {
        id: "level_scout",
        display_name: "11. SCOUT & TANK",
        file: "levels/level_scout.full",
        territory: Territory::Indonesia,
    },
    CampaignMission {
        id: "level_mooklauncher",
        display_name: "12. MOOK LAUNCHER",
        file: "levels/level_mooklauncher.full",
        territory: Territory::Indonesia,
    },
    CampaignMission {
        id: "level_city1",
        display_name: "13. CITY ASSAULT",
        file: "levels/level_city1.full",
        territory: Territory::HongKong,
    },
    CampaignMission {
        id: "level_burning1",
        display_name: "14. BURNING JUNGLE",
        file: "levels/level_burning1.full",
        territory: Territory::India,
    },
    CampaignMission {
        id: "level_hell1",
        display_name: "15. GATES OF HELL",
        file: "levels/level_hell1.full",
        territory: Territory::America,
    },
    CampaignMission {
        id: "level_alien1",
        display_name: "16. ALIEN HIVE",
        file: "levels/level_alien1.full",
        territory: Territory::Amazon,
    },
    CampaignMission {
        id: "level_hell_portal",
        display_name: "17. HELL PORTAL",
        file: "levels/level_hell_portal.full",
        territory: Territory::America,
    },
    CampaignMission {
        id: "level_sandworm",
        display_name: "18. SANDWORM BOSS",
        file: "levels/level_sandworm.full",
        territory: Territory::Panama,
    },
    CampaignMission {
        id: "level_mammoth",
        display_name: "19. MECH & MAMMOTH",
        file: "levels/level_mammoth.full",
        territory: Territory::India,
    },
    CampaignMission {
        id: "level_turrets",
        display_name: "20. TURRET FORTRESS",
        file: "levels/level_turrets.full",
        territory: Territory::Ukraine,
    },
    CampaignMission {
        id: "level_skyfortress",
        display_name: "21. SKY FORTRESS BOSS",
        file: "levels/level_skyfortress.full",
        territory: Territory::SouthKorea,
    },
    CampaignMission {
        id: "level_alienqueen",
        display_name: "22. ALIEN QUEEN BOSS",
        file: "levels/level_alienqueen.full",
        territory: Territory::Congo,
    },
    CampaignMission {
        id: "level_beefysatan",
        display_name: "23. SATAN TRUE FORM",
        file: "levels/level_beefysatan.full",
        territory: Territory::America,
    },
    CampaignMission {
        id: "level_megasatan",
        display_name: "24. MEGA SATAN FINAL",
        file: "levels/level_megasatan.full",
        territory: Territory::America,
    },
    CampaignMission {
        id: "level_goliath",
        display_name: "25. GOLIATH TERRORBOT",
        file: "levels/level_goliath.full",
        territory: Territory::Ukraine,
    },
    CampaignMission {
        id: "level_grenadier",
        display_name: "26. GRENADIER INTRO",
        file: "levels/level_grenadier.full",
        territory: Territory::HongKong,
    },
    CampaignMission {
        id: "level_city_demo",
        display_name: "27. CITY DEMO",
        file: "levels/level_city_demo.full",
        territory: Territory::HongKong,
    },
    CampaignMission {
        id: "level_city_ziplines",
        display_name: "28. CITY ZIPLINES",
        file: "levels/level_city_ziplines.full",
        territory: Territory::HongKong,
    },
];

/// Original `LevelTheme` (`LevelTheme.cs`) biome palette selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BiomeTheme {
    #[default]
    Jungle,
    City,
    BurningJungle,
    Forest,
    Hell,
}

impl BiomeTheme {
    pub fn from_raw(theme: u8) -> Self {
        match theme {
            1 | 5 => Self::City,
            2 | 6 => Self::BurningJungle,
            3 => Self::Forest,
            4 => Self::Hell,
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
        }
    }
}
