//! Remaining iconic Broforce campaign bosses:
//! - **`MammothKopterBoss`** (`Miniboss(3)` — Sky Fortress twin-rotor gunship)
//! - **`GoliathMechBoss`** (`Miniboss(4)` — Terrorbot / Goliath Mech)
//! - **`AlienQueenBoss`** (`DoodadType::AlienBoss` = `67` — `AlienSlugBoss`)
//! - **`MegaSatanBoss`** (`DoodadType::HellBoss(1)` = `73` — towering multi-part Final Boss)

mod ai;
mod spawn;
#[cfg(test)]
mod tests;
mod update;

use std::path::Path;

use bevy::prelude::*;

use crate::assets::{read_rgba_file, rgba_to_image};
use crate::doodads::Z_ENEMY;

pub use spawn::spawn_final_bosses;
pub use update::update_final_bosses;

pub const Z_FINAL_BOSS: f32 = Z_ENEMY + 4.8;
const _: () = assert!(Z_FINAL_BOSS < crate::player::Z_PLAYER - 0.5);
pub(super) const GRAVITY: f32 = 1100.0;

#[derive(Resource, Clone, Default)]
pub struct FinalBossSprites {
    pub goliath_mech: Handle<Image>,
    pub goliath_gun: Handle<Image>,
    pub alien_queen_pristine: Handle<Image>,
    pub alien_queen_damaged: Handle<Image>,
    pub alien_queen_arm: Handle<Image>,
    pub satan_stage1: Handle<Image>,
    pub satan_stage2: Handle<Image>,
    pub mega_satan_head: Handle<Image>,
    pub mega_satan_head_damaged: Handle<Image>,
    pub mega_satan_body: Handle<Image>,
    pub mega_satan_arms: Handle<Image>,
    pub satan_laser: Handle<Image>,
}

impl FinalBossSprites {
    /// Loads only the endgame boss sprite sheets actually spawned by `level`,
    /// keeping unused slots as `Handle::default()`.
    pub fn load_for_level(
        root: &Path,
        level: &crate::level::LevelData,
        images: &mut Assets<Image>,
    ) -> Self {
        let mut goliath = false;
        let mut alien_queen = false;
        let mut beefy_satan = false;
        let mut mega_satan = false;
        let mut spawned_any = false;
        for d in &level.doodads {
            match (d.dtype, d.variation) {
                (9, 3) => spawned_any = true,
                (9, 4) => {
                    spawned_any = true;
                    goliath = true;
                }
                (67, 0) => {
                    spawned_any = true;
                    alien_queen = true;
                }
                (73, 0) => beefy_satan = true,
                (73, _) => {
                    spawned_any = true;
                    mega_satan = true;
                }
                _ => {}
            }
        }
        if !spawned_any && level.width == 156 && level.height == 197 {
            goliath = true;
        }
        Self::load_filtered(
            root,
            images,
            (goliath, alien_queen, beefy_satan, mega_satan),
        )
    }

    fn load_filtered(
        root: &Path,
        images: &mut Assets<Image>,
        (goliath, alien_queen, beefy_satan, mega_satan): (bool, bool, bool, bool),
    ) -> Self {
        let opt = |cond: bool, rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            if !cond {
                return Handle::default();
            }
            match read_rgba_file(&root.join(rel)) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(_) => images.add(rgba_to_image(2, 2, [200, 60, 60, 255].repeat(4), false)),
            }
        };
        Self {
            goliath_mech: opt(goliath, "biomes/interactive/goliath_mech.rgba", images),
            goliath_gun: opt(goliath, "biomes/interactive/goliath_gun.rgba", images),
            alien_queen_pristine: opt(
                alien_queen,
                "biomes/interactive/alien_queen_pristine.rgba",
                images,
            ),
            alien_queen_damaged: opt(
                alien_queen,
                "biomes/interactive/alien_queen_damaged.rgba",
                images,
            ),
            alien_queen_arm: opt(
                alien_queen,
                "biomes/interactive/alien_queen_arm.rgba",
                images,
            ),
            satan_stage1: opt(beefy_satan, "biomes/interactive/satan_stage1.rgba", images),
            satan_stage2: opt(beefy_satan, "biomes/interactive/satan_stage2.rgba", images),
            mega_satan_head: opt(
                mega_satan,
                "biomes/interactive/mega_satan_head.rgba",
                images,
            ),
            mega_satan_head_damaged: opt(
                mega_satan,
                "biomes/interactive/mega_satan_head_damaged.rgba",
                images,
            ),
            mega_satan_body: opt(
                mega_satan,
                "biomes/interactive/mega_satan_body.rgba",
                images,
            ),
            mega_satan_arms: opt(
                mega_satan,
                "biomes/interactive/mega_satan_arms.rgba",
                images,
            ),
            satan_laser: opt(mega_satan, "biomes/interactive/satan_laser.rgba", images),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalBossKind {
    MammothKopter,
    GoliathMech,
    AlienQueen,
    MegaSatan,
}

impl FinalBossKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::MammothKopter => "MAMMOTH KOPTER",
            Self::GoliathMech => "GOLIATH MECH",
            Self::AlienQueen => "ALIEN QUEEN",
            Self::MegaSatan => "MEGA SATAN",
        }
    }

    pub fn hit_half(self) -> Vec2 {
        match self {
            Self::MammothKopter => Vec2::new(62.0, 36.0),
            Self::GoliathMech => Vec2::new(50.0, 38.0),
            Self::AlienQueen => Vec2::new(96.0, 36.0),
            Self::MegaSatan => Vec2::new(68.0, 74.0),
        }
    }

    /// Seconds from its death to `LevelFinish`.
    pub(super) fn end_delay(self) -> f32 {
        match self {
            // `deathRattleTime`, and the countdown of `BossSatanFloatingHead`.
            Self::MammothKopter | Self::MegaSatan => 5.0,
            Self::GoliathMech => 0.0,
            // `BossSlugHeart.levelFinishDelay`.
            Self::AlienQueen => 4.0,
        }
    }
}

/// Unified state component for the 5 endgame Broforce campaign bosses.
#[derive(Component, Debug, Clone)]
pub struct FinalBoss {
    pub kind: FinalBossKind,
    pub hp: i32,
    pub max_hp: i32,
    pub phase2: bool,
    pub dead: bool,
    pub alerted: bool,
    pub home: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    pub attack_timer: f32,
    pub attack_cycle: u8,
    pub anim_timer: f32,
    pub hp_bar_spawned: bool,
    pub death_blasts: u8,
    pub death_timer: f32,
    pub damage_cooldown: f32,
    pub damaged_this_frame: bool,
}

#[derive(Component)]
pub struct FinalBossRotor;

#[derive(Component)]
pub struct FinalBossArm {
    pub side: f32,
}

#[derive(Component)]
pub struct FinalBossJaw;

#[derive(Component)]
pub struct FinalBossHeadSprite;

/// Crimson sweeping Hell laser (`Laser Satan Ray`) fired by `MegaSatan`.
#[derive(Component, Debug, Clone)]
pub struct SatanLaserBeam {
    pub vel: Vec2,
    pub life: f32,
}
