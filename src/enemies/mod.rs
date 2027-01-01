//! Interactive world hazards, reinforcement bunkers, armored enemy
//! vehicles, and the Terrorcopter (`Mookopter`) miniboss.
//!
//! Ported from `Mookopter.cs`, `MookopterPolyAI.cs`, and `MinibossEndCheck.cs`.

mod kopter;
mod rockets;
mod spawn;
#[cfg(test)]
mod tests;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::HudSprites;
use crate::audio::Sfx;
use crate::doodads::{DoodadSprites, Z_DOODAD, Z_ENEMY};
use crate::extraction::ExtractionState;
use crate::parallax::TILE;
use crate::player::{EnemyExplosion, Explosion, MissileHit, UnitBlast, WreckBlast};
use crate::terrain::TerrainGrid;
use crate::vfx::VfxEvent;

pub use kopter::{sync_terrorcopter_visuals, update_vehicles_and_bosses};
pub(crate) use rockets::MISSILE_SIZE;
pub use rockets::{EnemyRocket, Seeking, hit_missiles, update_rockets};
pub use spawn::spawn_world_hazards_and_bosses;

pub(super) const Z_HAZARD: f32 = Z_DOODAD + 0.3;
pub(super) const Z_VEHICLE: f32 = Z_ENEMY - 1.5;
pub(super) const Z_BOSS: f32 = Z_ENEMY + 4.0;
pub(super) const GRAVITY: f32 = 1100.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KopterPhase {
    #[default]
    Hovering,
    MovingLeft,
    StrafingLeft,
    MovingRight,
    StrafingRight,
}

#[derive(Component, Debug, Clone)]
pub struct Terrorcopter {
    pub hp: i32,
    pub max_hp: i32,
    pub dead: bool,
    pub crashed: bool,
    pub alerted: bool,
    pub vel: Vec2,
    pub target: Vec2,
    pub home: Vec2,
    pub facing: f32,
    pub phase: KopterPhase,
    pub phase_timer: f32,
    pub fire_timer: f32,
    pub burst_left: u8,
    pub bomb_timer: f32,
    pub rotor_time: f32,
    pub smoke_timer: f32,
    pub death_blasts_left: u8,
    pub death_blast_timer: f32,
    pub hp_bar_spawned: bool,
    pub damage_cooldown: f32,
    pub coop_scaled: bool,
}

#[derive(Component)]
pub struct TerrorcopterMainRotor;

#[derive(Component)]
pub struct TerrorcopterTailRotor;

#[derive(Component)]
pub struct BossHpBarRoot;

#[derive(Component)]
pub struct BossHpBarFill {
    pub full_w: f32,
}

#[derive(Component, Debug, Clone)]
pub struct EnemyBomb {
    pub vel: Vec2,
    pub life: f32,
}

pub(crate) fn ground_top_at(grid: &TerrainGrid, pos: Vec2) -> f32 {
    let tx = ((pos.x + TILE * 0.5) / TILE).floor() as i32;
    let mut ty = ((pos.y + TILE * 0.5) / TILE).floor() as i32;
    while ty >= 0 {
        if grid.is_solid(tx, ty) {
            return ty as f32 * TILE + TILE * 0.5;
        }
        ty -= 1;
    }
    pos.y
}

#[derive(SystemParam)]
pub struct BossClock<'w> {
    pub cutscene: Option<Res<'w, crate::cutscene::CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub time_slow: Option<Res<'w, crate::player::TimeSlow>>,
    pub buffs: Option<Res<'w, crate::player::ActiveSpecialBuffs>>,
    pub settings: Option<Res<'w, crate::save::GameSettings>>,
    pub roster: Option<Res<'w, crate::coop::CoopRoster>>,
}

#[derive(SystemParam)]
pub struct BossIo<'w> {
    pub grid: Res<'w, TerrainGrid>,
    pub sprites: Option<Res<'w, DoodadSprites>>,
    pub hud: Option<Res<'w, HudSprites>>,
    pub extraction: Option<ResMut<'w, ExtractionState>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
    pub booms: ResMut<'w, Messages<Explosion>>,
    pub enemy_booms: MessageWriter<'w, EnemyExplosion>,
    pub wrecks: Option<ResMut<'w, Messages<WreckBlast>>>,
    pub missile_hits: Option<ResMut<'w, Messages<MissileHit>>>,
}
