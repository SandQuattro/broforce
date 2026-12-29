//! Shells and balls of fire that fall on a place of the level
//! (`TriggerManager.CreateScriptedBombardment`).

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::block_fires::Ignition;
use crate::doodads::{DoodadSprites, Z_ENEMY_BULLET};
use crate::enemies::{EnemyRocket, MISSILE_SIZE};
use crate::fireballs::{FireKind, Mark, mark_fall, throw};
use crate::parallax::VIEW_HALF_WIDTH;
use crate::player::{EnemyExplosion, Explosion, UnitBlast, raycast_solid_terrain};
use crate::terrain::TerrainGrid;
use crate::vehicles::{Engine, is_near};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

/// `lineGradient` near its end, `lineFadeTime * 3`, and `lineFadeSpeed`.
const MARK: Mark = Mark {
    color: Color::srgba(0.63, 0.0, 0.0, 0.93),
    left: 1.5,
    fade: 0.99,
    follows: false,
};
/// `range`, `damage`, and the part of the range that kills.
pub const RANGE: f32 = 60.0;
pub const DAMAGE: i32 = 10;
const KILLS: f32 = RANGE * 0.8;
pub const UNITS: UnitBlast = UnitBlast::new(RANGE * 1.5, KILLS, 20.0, 400.0);
/// `ShellBombardment.Start` and `Update`.
const PITCH: f32 = 2.0;
const PITCH_FALL: f32 = 0.5;
const VOICE: Engine = Engine {
    clip: bro_audio::WORLD_SHELL[0],
    volume: 0.484,
    pitch: PITCH,
    near: 1.0,
    far: 400.0,
    runs: true,
};
/// `SetResolutionCamera.IsItSortOfVisible`: 64 pixels of a screen 1920 wide.
const SIGHT_MARGIN: f32 = 64.0 * 2.0 * VIEW_HALF_WIDTH / 1920.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bomb {
    Shell,
    /// `fireBallDiagonal`.
    Fire,
    /// `fireBallVertical`.
    FireFromAbove,
}

impl Bomb {
    pub fn send(self, commands: &mut Commands, sprites: Option<&DoodadSprites>, target: Vec2) {
        let (way, vel) = if self == Self::FireFromAbove {
            (Vec2::new(0.0, 510.0), Vec2::new(0.0, -300.0))
        } else {
            (Vec2::new(300.0, 450.0), Vec2::new(-187.5, -281.25))
        };
        let from = target + way;
        if self != Self::Shell {
            throw(commands, sprites, FireKind::Bombardment, from, vel);
            return;
        }
        let image = sprites.map_or_else(default, |sprites| sprites.heavy_shell.clone());
        let at = from.extend(Z_ENEMY_BULLET + 0.1);
        let shell = EnemyRocket::shell(vel).launch(commands, image, at);
        commands.entity(shell).insert(VOICE);
        mark_fall(commands, shell, from, vel, MARK);
    }
}

/// The voice of a shell this old.
pub fn pitch(age: f32) -> f32 {
    PITCH - PITCH_FALL * age
}

/// `Projectile.HitWalls` and `Bounce`: a shell bursts at the ground before it, 3 px
/// away from it.
pub fn ground_ahead(grid: &TerrainGrid, at: Vec2, vel: Vec2, dt: f32) -> Option<Vec2> {
    let way = vel.normalize_or_zero();
    let reach = MISSILE_SIZE * 2.0 + vel.length() * dt;
    let hit = raycast_solid_terrain(grid, at - way * MISSILE_SIZE, way, reach);
    // The ray ends up to 2 px in the ground.
    hit.map(|(end, ..)| end - way * 5.0)
}

/// `ShellBombardment.MakeEffects`. It hurts the hero even if he has shot it down.
pub fn burst(
    commands: &mut Commands,
    booms: &mut Messages<Explosion>,
    enemy_booms: &mut MessageWriter<EnemyExplosion>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    pos: Vec2,
) {
    booms.write(Explosion {
        pos,
        radius: RANGE,
        damage: DAMAGE,
        units: UNITS,
        ..default()
    });
    enemy_booms.write(EnemyExplosion {
        pos,
        radius: KILLS,
        damage: DAMAGE,
    });
    emit_vfx(vfx, VfxEvent::HotFlash { pos, strength: 1.0 });
    commands.spawn(Ignition::Rays(RANGE * 0.7).at(pos));
    emit_vfx(vfx, VfxEvent::FlamePuff { pos });
}

/// `BombardmentRepeat`.
#[derive(Debug, Clone)]
pub struct Bombardment {
    pub target: Vec2,
    pub bomb: Bomb,
    /// `countDown`.
    left: f32,
}

impl Bombardment {
    pub fn new(target: Vec2, bomb: Bomb) -> Self {
        Self {
            target,
            bomb,
            left: 3.0,
        }
    }

    /// Where the next bomb falls if it is time: only a place that the player sees.
    pub fn run(&mut self, view: Option<&Transform>, rng: &mut u32, dt: f32) -> Option<Vec2> {
        self.left -= dt;
        if self.left > 0.0 {
            return None;
        }
        self.left += 3.0 + next_unit(rng) * 1.5;
        let is_seen =
            view.is_some_and(|view| is_near(view, self.target, Vec2::splat(SIGHT_MARGIN)));
        let aside = ((next_unit(rng) * 11.0).floor() - 5.0) * 16.0;
        is_seen.then_some(self.target + Vec2::new(aside, 0.0))
    }
}
