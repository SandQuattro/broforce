//! **Tank Bro's Pilotable Tank (`TankBroTank.cs` + `TankBroTankTurret.cs` +
//! `GrenadeAirstrike.SpawnTank`)** — call-in landing search, piloting enter /
//! leave, driving & jumping, 3-charge boost wind-up/ram, driving & boosting
//! unit/terrain crush, dual-weapon turret (`TankShell` + `RocketMassive`),
//! tank damage/destruction, and `BazookaBlast` stepper.
//!
//! Sources:
//! - `GrenadeAirstrike.cs:65-125` (`SpawnTank`: 16 px snap, 5-column equal-pair
//!   lowest spot, `screenMaxY + 200` drop or side entry at `Y + 48` when blocked)
//! - `TankBroTank.cs:52-748` + `TankBroTank.prefab` (`48×48`, `offset.y = 20`,
//!   `health = 150`, `maxDamageBeforeExploding = 25`, `speed = 60`,
//!   `_jumpForce = 290`, `maxFallSpeed = -600`, `originalSpecialAmmo = 3`)
//! - `TankBroTankTurret.cs:57-360` + `TankBroTankTurret.prefab` (`48×48`,
//!   `cannonFireSpeed = 44`, Shell `(135*dir, 135)` at FL6 from `(X+17*dir, Y+33)`,
//!   Cannon `44*dir` at FL7 from `(X+24*dir, Y+22)`, switch frames `0..=20`)
//! - `HeavyShell.prefab` (`life = 6`, `damage = 10`, `range = 36`, gravity `600`)
//! - `RocketMassive.prefab` (`life = 1`, `damage = 15`, `range = 56`,
//!   `horizontalAcceleration = 120`, `crushWallLayers = 3`)

mod spawn;
mod turret;
mod update;

pub(crate) use spawn::spawn_call_in_tank;
pub use update::update_tankbro_tank;

use bevy::prelude::*;

use crate::player::Z_PLAYER;

pub(crate) const TANK_CELL_SIZE: f32 = 48.0;
pub(crate) const TANK_OFFSET_Y: f32 = 20.0;
pub(crate) const Z_TANK: f32 = Z_PLAYER - 0.3;
pub(crate) const Z_TURRET_LOCAL: f32 = 0.15;

const TANK_HALF: Vec2 = Vec2::new(11.0, 14.0);
const TANK_HEALTH: i32 = 150;
const TANK_HURT_THRESHOLD: i32 = 25;
const TANK_CRUSH_EJECT_THRESHOLD: i32 = 50;
const TANK_SPEED: f32 = 60.0;
const TANK_JUMP_FORCE: f32 = 290.0;
const TANK_MAX_FALL: f32 = -600.0;
const TANK_BOOST_CHARGES: u8 = 3;
const TANK_RUN_FRAME_RATE: f32 = 0.0334;
const TANK_TURRET_FRAME_RATE: f32 = 0.0334;
const TANK_PILOT_LEAVE_DELAY: f32 = 0.2;
const TANK_DASH_TAP_WINDOW: f32 = 0.28;
const BOOST_WINDUP_RATES: [f32; 5] = [0.0334, 0.0667, 0.133, 0.133, 0.25];
const BOOST_WINDUP_TURRET_OFF: [Vec2; 5] = [
    Vec2::new(0.0, 1.0),
    Vec2::new(0.0, 2.0),
    Vec2::new(-1.0, 3.0),
    Vec2::new(-2.0, 4.0),
    Vec2::new(-3.0, 5.0),
];

const SHELL_SPEED_X: f32 = 135.0;
const SHELL_SPEED_Y: f32 = 135.0;
const SHELL_LIFE: f32 = 6.0;
const SHELL_DAMAGE: i32 = 10;
const SHELL_RANGE: f32 = 36.0;
const SHELL_GRAVITY: f32 = 600.0;

pub(crate) const CANNON_FIRE_SPEED: f32 = 44.0;
pub(crate) const CANNON_ACCEL: f32 = 120.0;
const CANNON_LIFE: f32 = 1.0;
const CANNON_DAMAGE: i32 = 15;
const CANNON_RANGE: f32 = 56.0;
const CANNON_CRUSH_CELLS: i32 = 3;

/// Active turret weapon mode (`TankBroTankTurret.currentGunIndex`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TankGun {
    #[default]
    Shell,
    Cannon,
}

/// Tank boost state machine (`TankBroTank.cs:67-89, 277-325, 422-485`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoostPhase {
    #[default]
    None,
    WindUp,
    Boost,
}

/// Pilotable tank entity summoned by Tank Bro's beacon (`TankBroTank.cs`).
#[derive(Component, Debug, Clone)]
pub struct TankBroTank {
    pub vel: Vec2,
    pub facing: f32,
    pub hp: i32,
    pub shield_damage: i32,
    pub boost: BoostPhase,
    pub boost_hold: f32,
    pub fuel: f32,
    pub charges: u8,
    pub frame: i32,
    pub counter: f32,
    pub grounded: bool,
    pub(crate) facing_time: f32,
    pub(crate) boost_dir: f32,
    pub(crate) cur_speed: f32,
    pub(crate) lifting_off: bool,
    pub(crate) lift_frames: i32,
    pub(crate) landing: bool,
    pub(crate) land_frames: i32,
    pub(crate) bob_frame: i32,
    pub(crate) hatch_open: bool,
    pub(crate) was_move_dir: i8,
    pub(crate) tap_dir: i8,
    pub(crate) tap_timer: f32,
}

impl Default for TankBroTank {
    fn default() -> Self {
        Self {
            vel: Vec2::ZERO,
            facing: 1.0,
            hp: TANK_HEALTH,
            shield_damage: 0,
            boost: BoostPhase::None,
            boost_hold: 0.0,
            fuel: 0.0,
            charges: TANK_BOOST_CHARGES,
            frame: 0,
            counter: 0.0,
            grounded: false,
            facing_time: 0.5,
            boost_dir: 1.0,
            cur_speed: TANK_SPEED,
            lifting_off: false,
            lift_frames: 0,
            landing: false,
            land_frames: 0,
            bob_frame: 0,
            hatch_open: false,
            was_move_dir: 0,
            tap_dir: 0,
            tap_timer: 0.0,
        }
    }
}

/// Child turret sprite & dual-weapon state machine (`TankBroTankTurret.cs`).
#[derive(Component, Debug, Clone, Default)]
pub struct TankTurret {
    pub gun: TankGun,
    pub frame: i32,
    pub counter: f32,
    pub firing: bool,
    pub queued: bool,
    pub switching: bool,
}

/// Marker component on the tank's lobbed `HeavyShell` projectile (`BroShotQuery`).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct TankShell;

fn cell_rect(col: usize, row: usize) -> Rect {
    Rect::new(
        col as f32 * TANK_CELL_SIZE,
        row as f32 * TANK_CELL_SIZE,
        (col + 1) as f32 * TANK_CELL_SIZE,
        (row + 1) as f32 * TANK_CELL_SIZE,
    )
}

/// Applies damage to a [`TankBroTank`] (`TankBroTank.Damage`, `:108-131`).
/// Immune while boosting; returns `true` when the tank is destroyed.
pub(crate) fn damage_tank(
    tank: &mut TankBroTank,
    damage: i32,
    is_crush: bool,
    is_piloted: bool,
) -> bool {
    if tank.boost == BoostPhase::Boost || damage <= 0 {
        return false;
    }
    tank.shield_damage += damage;
    if is_crush && tank.shield_damage > TANK_CRUSH_EJECT_THRESHOLD && is_piloted {
        tank.hp = 0;
        return true;
    }
    tank.hp = (tank.hp - damage).max(0);
    tank.hp <= 0
}
