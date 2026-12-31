//! Hell Mission 5 (`Temple`) interactive hazards and set-pieces:
//! - `HellCrushingWall` (`DoodadType.Trap = 21`, `variation = 6`, `CrushingWall.cs`)
//! - `Blood Altar` (`DoodadType.Switch = 24`, `variation = 1`, `AltarBase.cs`)
//! - `Brazier` (`DoodadType.HangingDoodads = 29`, `variation = 1`, `BrazierBlock.cs`)
//! - `Hell Chandelier 1` chain anchor (`DoodadType.Boulder = 63`, `variation = 4`, `ChainAnchor.cs`)

mod blood_altar;
mod brazier;
mod crushing_wall;
mod spawn;

use std::collections::HashSet;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::audio::Sfx;
use crate::blows::DoodadBlow;
use crate::doodads::Z_DOODAD;
use crate::level::{BiomeTheme, LevelData};
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Player, StrikeBox, TERRAIN_HALF, spares_doodads,
};
use crate::vfx::{CameraShake, VfxEvent};

#[cfg(test)]
pub use blood_altar::AltarBloodAnim;
pub use blood_altar::{BloodAltar, update_blood_altars};
#[cfg(test)]
pub use brazier::{Brazier, ChandelierChain};
pub use brazier::{update_braziers, update_chandelier_chains};
pub use crushing_wall::update_crushing_walls;
#[cfg(test)]
pub use crushing_wall::{CrushDir, CrushingWall};
pub use spawn::spawn_hell_temple_doodads;

pub const CRUSH_WALL_TRAP: u16 = 21;
pub const BLOOD_ALTAR_SWITCH: u16 = 24;
pub const BRAZIER_DOODAD: u16 = 29;
pub const CHANDELIER_BOULDER: u16 = 63;

pub(super) const Z_WALL: f32 = Z_DOODAD + 0.14;
pub(super) const Z_ALTAR: f32 = Z_DOODAD + 0.15;
pub(super) const Z_BRAZIER: f32 = Z_DOODAD + 0.21;

/// `CrushingWall.cs` constants.
pub(super) const WALL_SPEED: f32 = 40.0;
pub(super) const WALL_CRUSH_DELAY: f32 = 0.4;
pub(super) const WALL_RESET_DELAY: f32 = 3.0;
pub(super) const WALL_HP: i32 = 25;
pub(super) const WALL_SHAKE_INTERVAL: f32 = 0.05;
pub(super) const WALL_GRIND_INTERVAL: f32 = 0.55;

/// `AltarBase.cs` constants (`bloodAmountRequiredToTrigger = 30` on `Blood Altar` prefab).
pub const ALTAR_BLOOD_REQUIRED: u32 = 30;
pub(super) const ALTAR_HP: i32 = 40;
pub(super) const ALTAR_ANIM_STEP: f32 = 0.065;
pub(super) const ALTAR_BLOOD_FRAME_TIME: f32 = 0.05;
pub(super) const ALTAR_BLOOD_FRAMES: usize = 32;

/// `BrazierBlock.cs` constants (`Brazier` prefab).
pub(super) const BRAZIER_HP: i32 = 4;
pub(super) const BRAZIER_SHAKE_TIME: f32 = 0.5;
pub(super) const BRAZIER_GRAVITY: f32 = 1000.0;
pub(super) const BRAZIER_MAX_FALL: f32 = 1200.0;
pub(super) const BRAZIER_BURN_RADIUS: f32 = 40.0;
pub(super) const BRAZIER_FIRE_DAMAGE: i32 = 15;

pub(super) const SHOT_REACH: f32 = 8.0;
pub(super) const MELEE_DAMAGE: i32 = 3;

/// Cells occupied at level start by `HellCrushingWall`, `BloodAltar`, and `Brazier`
/// so `TerrainGrid::from_level` treats them as solid immediately.
pub fn covered_cells(level: &LevelData) -> HashSet<(i32, i32)> {
    let mut cells = HashSet::new();
    let theme = level.biome_theme();
    if !matches!(theme, BiomeTheme::Hell | BiomeTheme::Desert) {
        return cells;
    }
    for d in &level.doodads {
        match (theme, d.dtype, d.variation) {
            (BiomeTheme::Hell, CRUSH_WALL_TRAP, 6) | (BiomeTheme::Hell, BLOOD_ALTAR_SWITCH, 1) => {
                for dx in 0..=1 {
                    for dy in 0..=1 {
                        cells.insert((d.x + dx, d.y + dy));
                    }
                }
            }
            (BiomeTheme::Hell, BRAZIER_DOODAD, 1) | (BiomeTheme::Desert, BRAZIER_DOODAD, 6) => {
                cells.insert((d.x, d.y));
            }
            _ => {}
        }
    }
    cells
}

pub(super) fn strains_box(
    (center, half): (Vec2, Vec2),
    player: &Player,
    feet: Vec2,
    landed: bool,
    holds_up: bool,
) -> bool {
    let gap = (feet.x - center.x).abs() - half.x;
    let (top, bottom) = (center.y + half.y, center.y - half.y);
    let height = TERRAIN_HALF.y * 2.0;
    if landed {
        return gap < 6.0 && (feet.y - top).abs() < 3.0;
    }
    if player.wall_dir != 0 {
        let ahead = (center.x - feet.x) * player.wall_dir as f32 > 0.0;
        return ahead && gap < 10.0 && feet.y < top && feet.y + height > bottom;
    }
    let bumps = !player.grounded && player.vel.y == 0.0 && (feet.y + height - bottom).abs() < 1.0;
    holds_up && bumps && gap < 5.0
}

type MessageIo<'w, 's, T> =
    ParamSet<'w, 's, (MessageReader<'w, 's, T>, Option<ResMut<'w, Messages<T>>>)>;

/// Shared message/feedback resources for Hell Temple hazard systems.
#[derive(SystemParam)]
pub struct TempleFeedback<'w, 's> {
    pub enemy_booms: MessageIo<'w, 's, EnemyExplosion>,
    pub shake: Option<ResMut<'w, CameraShake>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: MessageIo<'w, 's, VfxEvent>,
}

/// Incoming damage events read by Hell Temple hazard systems.
#[derive(SystemParam)]
pub struct TempleHits<'w, 's> {
    pub booms: MessageReader<'w, 's, Explosion>,
    pub blows: MessageReader<'w, 's, DoodadBlow>,
}

impl TempleHits<'_, '_> {
    pub(super) fn collect(
        &mut self,
        fb: &mut TempleFeedback,
    ) -> (Vec<(Vec2, f32, i32)>, Vec<Vec2>) {
        let mut blasts: Vec<(Vec2, f32, i32)> = self
            .booms
            .read()
            .map(|b| (b.pos, b.radius, b.damage))
            .collect();
        blasts.extend(
            fb.enemy_booms
                .p0()
                .read()
                // Ignore synthetic 9 px `strike_hero` unit-crush carriers (`flame_worm.rs:283`).
                .filter(|b| b.radius > 10.0)
                .map(|b| (b.pos, b.radius, b.damage)),
        );
        let blows = self.blows.read().map(|b| b.0).collect();
        (blasts, blows)
    }
}
