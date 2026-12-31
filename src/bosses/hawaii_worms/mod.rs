//! Hawaii giant sandworms:
//! - [`AlienGiantSandWorm`] (`DoodadType::AlienGiantSandWorm = 44`, `var 3` & `var 4`):
//!   the indestructible tunneling giant sandworm that erupts from underground along a
//!   semicircular arc (`curveRadius = 160`), carves tunnels through terrain, crushes units,
//!   and is repositioned/restarted by `CallSandworm` triggers (`CallSandwormDoodad`).
//! - [`AlienGiantBossSandworm`] (`DoodadType::AlienGiantSandWorm = 44`, `var 5`, `'WormBoss'`):
//!   the 600-HP giant alien sandworm boss of `Worm Boss Big` with animated 3-segment legs,
//!   secondary homing rocket battery (`BossBlockRocketBattery`), sweeping acid vomit,
//!   head bite/stun, parachute mook reinforcement calls, and segment-by-segment rupture death.

mod boss_update;
mod boss_worm;
mod giant_worm;

use bevy::prelude::*;

use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::player::PlayerFeedback;
use crate::player::bros::damage_single_cell;
use crate::terrain::TerrainGrid;
use crate::vfx::{SLIME, VfxEvent, emit_vfx};

pub use boss_update::{strike_giant_boss_worms, update_giant_boss_worms};
pub use boss_worm::AlienGiantBossSandworm;
pub(super) use boss_worm::spawn_giant_boss_worm;
pub(super) use giant_worm::spawn_giant_worm;
pub use giant_worm::{AlienGiantSandWorm, update_giant_sandworms};

/// Base z-depth for Hawaii giant worms (in front of terrain/doodads, behind hero/bullets).
pub(super) const Z_HAWAII_WORM: f32 = -98.0;

/// Total `wormBalls` count in both `AlienGiantSandWorm` and `AlienGiantBoss SandWorm`:
/// 16 alternating `(Ball, Shell)` pairs + 1 `SandWormBum` = 33 pieces.
pub(super) const WORM_BALLS: usize = 33;

/// `SandWormShell2..=6` indices inside `wormBalls` where the 5 legs attach.
pub(super) const LEG_SHELL_INDICES: [usize; 5] = [3, 5, 7, 9, 11];

// ---------------------------------------------------------------------------
// Sprite rects (`wurm_sheet` 512x512, `alien_wurmface_anim` 2048x256)
// ---------------------------------------------------------------------------

pub(super) const HEAD_CELL: f32 = 128.0;
pub(super) const BALL_RECT: Rect = Rect::new(0.0, 128.0, 96.0, 224.0);
pub(super) const SHELL_RECT: Rect = Rect::new(96.0, 128.0, 192.0, 224.0);
pub(super) const BUM_RECT: Rect = Rect::new(0.0, 224.0, 96.0, 320.0);
pub(super) const LEG_SEG1_RECT: Rect = Rect::new(0.0, 372.0, 32.0, 384.0);
pub(super) const LEG_SEG2_RECT: Rect = Rect::new(32.0, 372.0, 54.0, 384.0);
pub(super) const LEG_SEG3_RECT: Rect = Rect::new(64.0, 372.0, 86.0, 384.0);

/// `AlienGiantSandWorm` constants from `SharedObjects` prefab (`CAB-8d9a5403...`).
pub(super) const GIANT_CURVE_RADIUS: f32 = 160.0;
pub(super) const GIANT_CURVE_SPEED: f32 = 160.0;
pub(super) const GIANT_TUNNEL_SPEED: f32 = 100.0;
pub(super) const GIANT_BALL_DIST: f32 = 12.0;
pub(super) const GIANT_DAMAGE_RADIUS: f32 = 64.0;
pub(super) const GIANT_CRUSH_REACH: f32 = GIANT_DAMAGE_RADIUS * 0.45;
pub(super) const GIANT_ACTIVATION_OFFSET: f32 = 32.0;
pub(super) const GIANT_DELAY: f32 = 0.3;
pub(super) const GIANT_LEG_SIN_OFFSET: f32 = 2.0;
pub(super) const GIANT_LEG_REST_ANGLE: f32 = 0.0;
pub(super) const GIANT_LEG_WIGGLE_SPEED: f32 = 10.0;
pub(super) const GIANT_LEG_WIGGLE_AMOUNT: f32 = 33.0;
pub(super) const GIANT_LEG_ANGLE_OFFSET: f32 = 140.0;
pub(super) const GIANT_BODY_HIT_RADIUS: f32 = 32.0;
pub(super) const GIANT_SHAKE: f32 = 0.49;

/// `AlienGiantBossSandworm` constants from `SharedObjects` prefab (`AlienGiantBoss SandWorm`).
pub const GIANT_BOSS_MAX_HP: i32 = 600;
pub(super) const BOSS_DEPTH_Y: f32 = -64.0;
pub(super) const BOSS_HEIGHT_ABOVE_GROUND: f32 = 144.0;
pub(super) const BOSS_RISE_SPEED: f32 = 170.0;
pub(super) const BOSS_PLATE_DIST: f32 = 20.0;
pub(super) const BOSS_NECK_BALLS: usize = 7;
pub(super) const BOSS_ACTIVATION_OFFSET: f32 = 32.0;
pub(super) const BOSS_DELAY: f32 = 0.2;
pub(super) const BOSS_DAMAGE_RADIUS: f32 = 94.0;
pub(super) const BOSS_DAMAGE_AHEAD: f32 = 16.0;
pub(super) const BOSS_FIRING_ANGLE_OFFSET: f32 = -20.0;
pub(super) const BOSS_FIRE_SPEED: f32 = 260.0;
pub(super) const BOSS_FIRE_RATE: f32 = 2.25;
pub(super) const BOSS_FIRST_FIRE_DELAY: f32 = 3.0;
pub(super) const BOSS_MAX_RANGE: f32 = 520.0;
pub(super) const BOSS_MIN_ROT_SPEED: f32 = 50.0;
pub(super) const BOSS_MAX_ROT_SPEED: f32 = 200.0;
pub(super) const BOSS_SIN_MIN_ANGLE: f32 = 12.0;
pub(super) const BOSS_SIN_MAX_ANGLE: f32 = 20.0;
pub(super) const BOSS_SIN_MIN_SPEED: f32 = 2.0;
pub(super) const BOSS_SIN_MAX_SPEED: f32 = 7.0;
pub(super) const BOSS_HEAD_STUN_DAMAGE: i32 = 35;
pub(super) const BOSS_VOMIT_SETUP_TIME: f32 = 3.0;
pub(super) const BOSS_VOMIT_RATE: f32 = 0.0334;
pub(super) const BOSS_VOMIT_DURATION: f32 = 4.2;
pub(super) const BOSS_VOMIT_ANGLE_SPEED: f32 = -30.0;
pub(super) const BOSS_VOMIT_START_ANGLE: f32 = 190.0;
pub(super) const BOSS_VOMIT_BACK_START_ANGLE: f32 = -30.0;
pub(super) const BOSS_VOMIT_FREQUENCY: u32 = 3;
pub(super) const BOSS_SECONDARY_DELAY_EXTRA: f32 = 0.7;
pub(super) const BOSS_SECONDARY_DURATION: f32 = 3.0;
pub(super) const BOSS_ROCKET_BARRAGE: u32 = 6;
pub(super) const BOSS_ROCKET_DELAY: f32 = 0.166;
pub(super) const BOSS_ROCKET_SPEED: f32 = 90.0;
pub(super) const BOSS_HEAD_FIRE_OFFSET: Vec2 = Vec2::new(50.0, 0.0);
pub(super) const BOSS_BITE_AHEAD: f32 = 30.0;
pub(super) const BOSS_BITE_DAMAGE: i32 = 30;
pub(super) const BOSS_BITE_FORCE: f32 = 150.0;
pub(super) const BOSS_BITE_COOLDOWN: f32 = 2.0;
pub(super) const BOSS_NECK_RUPTURE_COUNT: usize = 7;
pub(super) const BOSS_DEATH_DELAY: f32 = 0.66;
pub(super) const BOSS_DEATH_DROP_DELAY: f32 = 1.7;
pub(super) const BOSS_DEATH_JUMP: f32 = 90.0;
pub(super) const BOSS_DEATH_GRAVITY: f32 = 700.0;
pub(super) const BOSS_LEG_SIN_OFFSET: f32 = 1.2;
pub(super) const BOSS_LEG_REST_ANGLE: f32 = 50.0;
pub(super) const BOSS_LEG_WIGGLE_SPEED: f32 = 9.0;
pub(super) const BOSS_LEG_WIGGLE_AMOUNT: f32 = 33.0;
pub(super) const BOSS_LEG_ATTACK_ANGLE: f32 = -30.0;
pub(super) const BOSS_LEG_PROXIMITY: f32 = 27.0;
pub(super) const BOSS_LEG_ANGLE_OFFSET: f32 = 90.0;
pub(super) const BOSS_SHAKE_TIME: f32 = 0.1;
pub(super) const BOSS_SHAKE: f32 = 0.57;

/// Visual marker for a segment or leg sprite belonging to a Hawaii giant worm.
#[derive(Component)]
pub struct HawaiiWormPart;

/// Marker for the boss's head-mounted `Rocket Battery` sprite.
#[derive(Component)]
pub struct WormBossRocketBattery;

/// 3-segment articulated leg (`AlienGiantSandwormLeg`).
#[derive(Clone, Copy)]
pub(super) struct WormLeg {
    pub(super) shell_idx: usize,
    pub(super) seg1: Entity,
    pub(super) seg2: Entity,
    pub(super) seg3: Entity,
    pub(super) angle: f32,
    pub(super) last_angle: f32,
}

impl WormLeg {
    /// Computes world `(pos, angle)` for the 3 chained leg segments given the parent
    /// shell's world `(pos, angle)`, `local_attach`, `flipped_m` (`+1` or `-1`),
    /// and `leg_angle_offset`.
    pub(super) fn poses(
        &self,
        shell_pos: Vec2,
        shell_angle: f32,
        local_attach: Vec2,
        flipped_m: f32,
        leg_angle_offset: f32,
    ) -> [(Vec2, f32); 3] {
        // `AlienGiantSandwormLeg.LateUpdate`
        let j1_deg = (leg_angle_offset + (self.angle * 0.4).clamp(-35.0, 80.0)) * flipped_m;
        let j2_deg = (self.angle * 0.7 + 45.0).clamp(0.0, 80.0) * flipped_m;
        let j3_deg = (self.angle + 60.0).clamp(0.0, 80.0) * flipped_m;

        let p1 = shell_pos + Vec2::from_angle(shell_angle).rotate(local_attach);
        let a1 = shell_angle + j1_deg.to_radians();
        let p2 = p1 + Vec2::from_angle(a1).rotate(Vec2::new(18.0, 0.0));
        let a2 = a1 + j2_deg.to_radians();
        let p3 = p2 + Vec2::from_angle(a2).rotate(Vec2::new(13.0, 0.0));
        let a3 = a2 + j3_deg.to_radians();
        [(p1, a1), (p2, a2), (p3, a3)]
    }
}

/// Exact `MapController.DamageGroundLocal`: `Physics.OverlapSphere(at, range * 0.5)`
/// against 16×16 terrain cells. Returns `true` if any solid block was struck.
pub(super) fn carve_ground(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    at: Vec2,
    range: f32,
    damage: i32,
) -> bool {
    let radius = range * 0.5;
    let reach = radius + TILE * 0.5;
    let mut hit = false;
    let min_x = cell_of(at.x - reach).max(0);
    let max_x = cell_of(at.x + reach).min(grid.width as i32 - 1);
    let min_y = cell_of(at.y - reach).max(0);
    let max_y = cell_of(at.y + reach).min(grid.height as i32 - 1);
    for row in min_y..=max_y {
        for col in min_x..=max_x {
            if !grid.is_solid(col, row) {
                continue;
            }
            let center = Vec2::new(col as f32 * TILE, row as f32 * TILE);
            let dx = ((at.x - center.x).abs() - TILE * 0.5).max(0.0);
            let dy = ((at.y - center.y).abs() - TILE * 0.5).max(0.0);
            if dx * dx + dy * dy <= radius * radius {
                hit |= damage_single_cell(grid, fb, col as usize, row as usize, center, damage);
            }
        }
    }
    hit
}

pub(super) fn emit_alien_slime(
    fb: &mut PlayerFeedback,
    pos: Vec2,
    count: u8,
    force: f32,
    vel: Vec2,
) {
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::Dots {
            color: SLIME,
            pos,
            spread: Vec2::splat(6.0),
            force,
            vel,
            count,
        },
    );
}
