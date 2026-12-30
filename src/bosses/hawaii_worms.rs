//! Hawaii giant sandworms:
//! - [`AlienGiantSandWorm`] (`DoodadType::AlienGiantSandWorm = 44`, `var 3` & `var 4`):
//!   the indestructible tunneling giant sandworm that erupts from underground along a
//!   semicircular arc (`curveRadius = 160`), carves tunnels through terrain, crushes units,
//!   and is repositioned/restarted by `CallSandworm` triggers (`CallSandwormDoodad`).
//! - [`AlienGiantBossSandworm`] (`DoodadType::AlienGiantSandWorm = 44`, `var 5`, `'WormBoss'`):
//!   the 600-HP giant alien sandworm boss of `Worm Boss Big` with animated 3-segment legs,
//!   secondary homing rocket battery (`BossBlockRocketBattery`), sweeping acid vomit,
//!   head bite/stun, parachute mook reinforcement calls, and segment-by-segment rupture death.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use super::InteractiveSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::boomer::Vomit;
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, Z_ENEMY_BULLET, frame_rect,
    spawn_mook_entity, unit_in_reach,
};
use crate::enemies::EnemyRocket;
use crate::flame_worm::{CRUSH_DAMAGE, FRAME, enemy_step, strike_all};
use crate::hanging::{cell_of, chance};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::bros::damage_single_cell;
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Grenade, Player, PlayerFeedback, StrikeBox, end_shot,
};
use crate::scenes::Role;
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vfx::{SLIME, VfxEvent, emit_vfx};

/// Base z-depth for Hawaii giant worms (in front of terrain/doodads, behind hero/bullets).
const Z_HAWAII_WORM: f32 = -98.0;

/// Total `wormBalls` count in both `AlienGiantSandWorm` and `AlienGiantBoss SandWorm`:
/// 16 alternating `(Ball, Shell)` pairs + 1 `SandWormBum` = 33 pieces.
const WORM_BALLS: usize = 33;

/// `SandWormShell2..=6` indices inside `wormBalls` where the 5 legs attach.
const LEG_SHELL_INDICES: [usize; 5] = [3, 5, 7, 9, 11];

// ---------------------------------------------------------------------------
// Sprite rects (`wurm_sheet` 512x512, `alien_wurmface_anim` 2048x256)
// ---------------------------------------------------------------------------

const HEAD_CELL: f32 = 128.0;
const BALL_RECT: Rect = Rect::new(0.0, 128.0, 96.0, 224.0);
const SHELL_RECT: Rect = Rect::new(96.0, 128.0, 192.0, 224.0);
const BUM_RECT: Rect = Rect::new(0.0, 224.0, 96.0, 320.0);
const LEG_SEG1_RECT: Rect = Rect::new(0.0, 372.0, 32.0, 384.0);
const LEG_SEG2_RECT: Rect = Rect::new(32.0, 372.0, 54.0, 384.0);
const LEG_SEG3_RECT: Rect = Rect::new(64.0, 372.0, 86.0, 384.0);

/// `AlienGiantSandWorm` constants from `SharedObjects` prefab (`CAB-8d9a5403...`).
const GIANT_CURVE_RADIUS: f32 = 160.0;
const GIANT_CURVE_SPEED: f32 = 160.0;
const GIANT_TUNNEL_SPEED: f32 = 100.0;
const GIANT_BALL_DIST: f32 = 12.0;
const GIANT_DAMAGE_RADIUS: f32 = 64.0;
const GIANT_CRUSH_REACH: f32 = GIANT_DAMAGE_RADIUS * 0.45;
const GIANT_ACTIVATION_OFFSET: f32 = 32.0;
const GIANT_DELAY: f32 = 0.3;
const GIANT_LEG_SIN_OFFSET: f32 = 2.0;
const GIANT_LEG_REST_ANGLE: f32 = 0.0;
const GIANT_LEG_WIGGLE_SPEED: f32 = 10.0;
const GIANT_LEG_WIGGLE_AMOUNT: f32 = 33.0;
const GIANT_LEG_ANGLE_OFFSET: f32 = 140.0;
const GIANT_BODY_HIT_RADIUS: f32 = 32.0;
const GIANT_SHAKE: f32 = 0.49;

/// `AlienGiantBossSandworm` constants from `SharedObjects` prefab (`AlienGiantBoss SandWorm`).
pub const GIANT_BOSS_MAX_HP: i32 = 600;
const BOSS_DEPTH_Y: f32 = -64.0;
const BOSS_HEIGHT_ABOVE_GROUND: f32 = 144.0;
const BOSS_RISE_SPEED: f32 = 170.0;
const BOSS_PLATE_DIST: f32 = 20.0;
const BOSS_NECK_BALLS: usize = 7;
const BOSS_ACTIVATION_OFFSET: f32 = 32.0;
const BOSS_DELAY: f32 = 0.2;
const BOSS_DAMAGE_RADIUS: f32 = 94.0;
const BOSS_DAMAGE_AHEAD: f32 = 16.0;
const BOSS_FIRING_ANGLE_OFFSET: f32 = -20.0;
const BOSS_FIRE_SPEED: f32 = 260.0;
const BOSS_FIRE_RATE: f32 = 2.25;
const BOSS_FIRST_FIRE_DELAY: f32 = 3.0;
const BOSS_MAX_RANGE: f32 = 520.0;
const BOSS_MIN_ROT_SPEED: f32 = 50.0;
const BOSS_MAX_ROT_SPEED: f32 = 200.0;
const BOSS_SIN_MIN_ANGLE: f32 = 12.0;
const BOSS_SIN_MAX_ANGLE: f32 = 20.0;
const BOSS_SIN_MIN_SPEED: f32 = 2.0;
const BOSS_SIN_MAX_SPEED: f32 = 7.0;
const BOSS_HEAD_STUN_DAMAGE: i32 = 35;
const BOSS_VOMIT_SETUP_TIME: f32 = 3.0;
const BOSS_VOMIT_RATE: f32 = 0.0334;
const BOSS_VOMIT_DURATION: f32 = 4.2;
const BOSS_VOMIT_ANGLE_SPEED: f32 = -30.0;
const BOSS_VOMIT_START_ANGLE: f32 = 190.0;
const BOSS_VOMIT_BACK_START_ANGLE: f32 = -30.0;
const BOSS_VOMIT_FREQUENCY: u32 = 3;
const BOSS_SECONDARY_DELAY_EXTRA: f32 = 0.7;
const BOSS_SECONDARY_DURATION: f32 = 3.0;
const BOSS_ROCKET_BARRAGE: u32 = 6;
const BOSS_ROCKET_DELAY: f32 = 0.166;
const BOSS_ROCKET_SPEED: f32 = 90.0;
const BOSS_HEAD_FIRE_OFFSET: Vec2 = Vec2::new(50.0, 0.0);
const BOSS_BITE_AHEAD: f32 = 30.0;
const BOSS_BITE_DAMAGE: i32 = 30;
const BOSS_BITE_FORCE: f32 = 150.0;
const BOSS_BITE_COOLDOWN: f32 = 2.0;
const BOSS_NECK_RUPTURE_COUNT: usize = 7;
const BOSS_DEATH_DELAY: f32 = 0.66;
const BOSS_DEATH_DROP_DELAY: f32 = 1.7;
const BOSS_DEATH_JUMP: f32 = 90.0;
const BOSS_DEATH_GRAVITY: f32 = 700.0;
const BOSS_LEG_SIN_OFFSET: f32 = 1.2;
const BOSS_LEG_REST_ANGLE: f32 = 50.0;
const BOSS_LEG_WIGGLE_SPEED: f32 = 9.0;
const BOSS_LEG_WIGGLE_AMOUNT: f32 = 33.0;
const BOSS_LEG_ATTACK_ANGLE: f32 = -30.0;
const BOSS_LEG_PROXIMITY: f32 = 27.0;
const BOSS_LEG_ANGLE_OFFSET: f32 = 90.0;
const BOSS_SHAKE_TIME: f32 = 0.1;
const BOSS_SHAKE: f32 = 0.57;

/// Visual marker for a segment or leg sprite belonging to a Hawaii giant worm.
#[derive(Component)]
pub struct HawaiiWormPart;

/// Marker for the boss's head-mounted `Rocket Battery` sprite.
#[derive(Component)]
pub struct WormBossRocketBattery;

/// 3-segment articulated leg (`AlienGiantSandwormLeg`).
#[derive(Clone, Copy)]
struct WormLeg {
    shell_idx: usize,
    seg1: Entity,
    seg2: Entity,
    seg3: Entity,
    angle: f32,
    last_angle: f32,
}

impl WormLeg {
    /// Computes world `(pos, angle)` for the 3 chained leg segments given the parent
    /// shell's world `(pos, angle)`, `local_attach`, `flipped_m` (`+1` or `-1`),
    /// and `leg_angle_offset`.
    fn poses(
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
fn carve_ground(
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

fn emit_alien_slime(fb: &mut PlayerFeedback, pos: Vec2, count: u8, force: f32, vel: Vec2) {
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

// ===========================================================================
// 1. `AlienGiantSandWorm` (`DoodadType = 44`, `var 3` & `var 4`)
// ===========================================================================

/// `AlienGiantSandWorm`: giant indestructible tunneling sandworm that erupts
/// vertically, arcs over `curveRadius = 160`, and dives back underground, carving
/// tunnels and crushing anything in its path. Repositioned on demand by
/// `CallSandworm` triggers (`SandwormCallAction`).
#[derive(Component)]
pub struct AlienGiantSandWorm {
    /// Arc direction: `-1` for `var 3` (arcs right-to-left), `+1` for `var 4` (left-to-right).
    pub arc_direction: i32,
    pub activated: bool,
    pub worm_follow_counter: f32,
    pub arc_point_start: usize,
    pub arc_point_end: usize,
    pub worm_points: Vec<Vec2>,
    activation_point: Vec2,
    delay: f32,
    has_screamed: bool,
    chew_time: f32,
    damage_ground_counter: f32,
    leg_wiggle_counter: f32,
    head_pos: Vec2,
    z: f32,
    head: Entity,
    balls: Vec<Entity>,
    legs: Vec<WormLeg>,
}

impl AlienGiantSandWorm {
    /// Builds the exact `SetWormPoints(centerX, curveStartY, sandwormArcDirection)` polyline
    /// from `AlienGiantSandWorm.cs:297-327`.
    pub fn build_worm_points(
        center_x: f32,
        curve_start_y: f32,
        dir: i32,
    ) -> (Vec<Vec2>, usize, usize) {
        let mut pts = Vec::with_capacity(600);
        let dir_f = dir as f32;
        // 1) Vertical ascent tunnel from y = -80 up to curve_start_y - 1.
        let mut y = -80.0_f32;
        let x_up = center_x - GIANT_CURVE_RADIUS * dir_f;
        while y < curve_start_y - 1.0 {
            y += 1.0;
            pts.push(Vec2::new(x_up as i32 as f32, y as i32 as f32));
        }
        let arc_start = pts.len();
        // 2) Semicircular arc: angle from 2.5*PI down to 1.5*PI.
        // `Math.Point2OnCircle(angle, r) = (sin(angle) * r, cos(angle) * r)`.
        let mut angle = 7.853_982_f32;
        let step = 1.0 / (GIANT_CURVE_RADIUS * 0.7);
        while angle > 4.712_389_f32 {
            angle -= step;
            let (s, c) = angle.sin_cos();
            let px = (center_x - s * GIANT_CURVE_RADIUS * dir_f) as i32 as f32;
            let py = (curve_start_y + c * GIANT_CURVE_RADIUS) as i32 as f32;
            pts.push(Vec2::new(px, py));
        }
        let arc_end = pts.len();
        // 3) Vertical descent tunnel down to y = -64 (2 px per point).
        let mut y_down = curve_start_y;
        let x_down = center_x + GIANT_CURVE_RADIUS * dir_f;
        while y_down > -64.0 {
            y_down -= 2.0;
            pts.push(Vec2::new(x_down as i32 as f32, y_down as i32 as f32));
        }
        (pts, arc_start, arc_end)
    }

    pub fn get_worm_point(&self, index: f32) -> Vec2 {
        if self.worm_points.is_empty() {
            return self.head_pos;
        }
        if index <= 0.0 {
            return self.worm_points[0];
        }
        let last = self.worm_points.len() - 1;
        if index >= last as f32 {
            return self.worm_points[last];
        }
        self.worm_points[index as usize]
    }

    fn tangent_angle(&self, index: f32) -> f32 {
        let p0 = self.get_worm_point(index - 15.0);
        let p1 = self.get_worm_point(index + 15.0);
        let v = p1 - p0;
        if v.length_squared() > 1e-4 {
            v.y.atan2(v.x) - PI
        } else {
            -FRAC_PI_2
        }
    }

    pub fn is_resting(&self) -> bool {
        self.worm_follow_counter
            >= self.worm_points.len() as f32 + WORM_BALLS as f32 * GIANT_BALL_DIST
    }

    pub fn is_out_of_screen(&self, cam: Option<&Transform>) -> bool {
        if self.worm_follow_counter < self.worm_points.len() as f32 {
            return false;
        }
        let Some(cam) = cam else {
            return true;
        };
        let half = view_half(cam);
        let min_x = cam.translation.x - half.x;
        let max_x = cam.translation.x + half.x;
        if self.arc_direction > 0 && self.head_pos.x < min_x - 64.0 {
            return true;
        }
        if self.arc_direction < 0 && self.head_pos.x > max_x + 64.0 {
            return true;
        }
        false
    }

    /// `AlienSandWorm.CallToPosition` eligibility check (`IsResting || OutOfScreen || IsInactive`).
    pub fn is_available_for_call(&self, cam: Option<&Transform>) -> bool {
        !self.activated || self.is_resting() || self.is_out_of_screen(cam)
    }

    /// `AlienGiantSandWorm.RepositionAndRestartWorm(newX, newY, direction)`.
    pub fn reposition_and_restart(&mut self, new_x: f32, new_y: f32, direction: i32) {
        self.activated = true;
        self.worm_follow_counter = 0.0;
        if direction == 4 {
            // DirectionEnum.Left
            self.arc_direction = -1;
        } else if direction == 5 {
            // DirectionEnum.Right
            self.arc_direction = 1;
        }
        let snapped_x = (new_x / TILE).round() * TILE + 8.0;
        let start_curve_y = new_y - 144.0;
        let (pts, arc_start, arc_end) =
            Self::build_worm_points(snapped_x, start_curve_y, self.arc_direction);
        self.worm_points = pts;
        self.arc_point_start = arc_start;
        self.arc_point_end = arc_end;
        self.head_pos = self.get_worm_point(0.0);
        self.has_screamed = false;
        self.chew_time = 0.0;
    }
}

/// Spawns an `AlienGiantSandWorm` (`DoodadType = 44`, `var 3` -> `arc_direction = -1`,
/// `var 4` -> `arc_direction = +1`).
pub(super) fn spawn_giant_worm(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    pos: Vec2,
    variation: i32,
    z_offset: f32,
) -> Entity {
    let dir = if variation == 4 { 1 } else { -1 };
    let z = Z_HAWAII_WORM + z_offset;
    let start_curve_y = pos.y - 144.0;
    let (pts, arc_start, arc_end) =
        AlienGiantSandWorm::build_worm_points(pos.x, start_curve_y, dir);
    let initial_pos = pts.first().copied().unwrap_or(Vec2::new(pos.x, -128.0));
    let mut activation_point = Vec2::new(pos.x, pos.y - 96.0);
    if dir < 0 {
        activation_point.x = pos.x - GIANT_CURVE_RADIUS * (dir as f32);
    }

    let root = commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    let flip_y = dir > 0;

    let head = commands
        .spawn((
            HawaiiWormPart,
            Sprite {
                image: sprites.sandworm_face.clone(),
                rect: Some(frame_rect(0, 0, HEAD_CELL)),
                flip_x: true,
                flip_y,
                ..default()
            },
            Transform::from_xyz(initial_pos.x, initial_pos.y, z),
            ChildOf(root),
        ))
        .id();

    let mut balls = Vec::with_capacity(WORM_BALLS);
    for i in 0..WORM_BALLS {
        let is_bum = i == WORM_BALLS - 1;
        let is_ball = i % 2 == 0;
        let rect = if is_bum {
            BUM_RECT
        } else if is_ball {
            BALL_RECT
        } else {
            SHELL_RECT
        };
        // `SetupSandWorm`: balls sit behind shells, later segments sit behind earlier ones.
        let dz = 0.05 + 0.01 * (i as f32) + ((i + 1) % 2) as f32 * 0.1;
        let ent = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(rect),
                    flip_x: true,
                    flip_y,
                    ..default()
                },
                Transform::from_xyz(initial_pos.x, initial_pos.y, z - dz),
                ChildOf(root),
            ))
            .id();
        balls.push(ent);
    }

    let mut legs = Vec::with_capacity(LEG_SHELL_INDICES.len());
    for (li, &shell_idx) in LEG_SHELL_INDICES.iter().enumerate() {
        let base_z = z - (0.04 + 0.01 * (shell_idx as f32)) + 0.002 * (li as f32);
        let seg1 = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(LEG_SEG1_RECT),
                    flip_y,
                    ..default()
                },
                Transform::from_xyz(initial_pos.x, initial_pos.y, base_z),
                ChildOf(root),
            ))
            .id();
        let seg2 = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(LEG_SEG2_RECT),
                    flip_y,
                    ..default()
                },
                Transform::from_xyz(initial_pos.x, initial_pos.y, base_z + 0.0005),
                ChildOf(root),
            ))
            .id();
        let seg3 = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(LEG_SEG3_RECT),
                    flip_y,
                    ..default()
                },
                Transform::from_xyz(initial_pos.x, initial_pos.y, base_z + 0.001),
                ChildOf(root),
            ))
            .id();
        legs.push(WormLeg {
            shell_idx,
            seg1,
            seg2,
            seg3,
            angle: GIANT_LEG_REST_ANGLE,
            last_angle: GIANT_LEG_REST_ANGLE,
        });
    }

    commands.entity(root).insert(AlienGiantSandWorm {
        arc_direction: dir,
        activated: false,
        worm_follow_counter: 0.0,
        arc_point_start: arc_start,
        arc_point_end: arc_end,
        worm_points: pts,
        activation_point,
        delay: GIANT_DELAY,
        has_screamed: false,
        chew_time: 0.0,
        damage_ground_counter: 0.0,
        leg_wiggle_counter: 0.0,
        head_pos: initial_pos,
        z,
        head,
        balls,
        legs,
    });
    root
}

/// Updates all `AlienGiantSandWorm` entities (activation, tunnel/arc follow, chew animation,
/// terrain carving, unit crushing, articulated legs, and bullet absorption).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_giant_sandworms(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<HawaiiWormPart>)>,
    mut worms: Query<&mut AlienGiantSandWorm>,
    mut parts: Query<
        (&mut Transform, &mut Sprite),
        (
            With<HawaiiWormPart>,
            Without<ParallaxCamera>,
            Without<Player>,
            Without<Mook>,
            Without<Bullet>,
        ),
    >,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    shots: Query<(Entity, &Bullet, &Transform), Without<StrikeBox>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let cam = cameras.single().ok();
    let hero_feet = hero.feet();
    let mut active_centers: Vec<Vec2> = Vec::new();

    for mut worm in &mut worms {
        if !worm.activated {
            let visible = cam.is_none_or(|c| {
                let away = (worm.activation_point - c.translation.truncate()).abs();
                away.cmple(view_half(c) + Vec2::splat(GIANT_ACTIVATION_OFFSET))
                    .all()
            });
            if visible {
                worm.delay -= dt;
                if worm.delay <= 0.0 {
                    worm.activated = true;
                    emit_sfx(&mut fb.sfx, Sfx::WormGreet);
                }
            }
            continue;
        }

        if worm.is_resting() {
            continue;
        }

        // Advance chew animation (6 frames at 0.0334s).
        worm.chew_time += dt;
        let chew_frame = ((worm.chew_time / FRAME) as usize) % 6;

        // `RunWormActivated`: tunnel speed gets a chewing burst per frame, arc speed is constant.
        if worm.worm_follow_counter < worm.arc_point_start as f32
            || worm.worm_follow_counter > worm.arc_point_end as f32
        {
            let bonus = match chew_frame {
                0 => 0.8,
                1 => 1.2,
                2 => 1.6,
                _ => 0.0,
            } * GIANT_TUNNEL_SPEED;
            worm.worm_follow_counter += (GIANT_TUNNEL_SPEED + bonus) * dt;
        } else {
            worm.worm_follow_counter += GIANT_CURVE_SPEED * dt;
        }

        let counter = worm.worm_follow_counter;
        let head_pt = worm.get_worm_point(counter);
        worm.head_pos = head_pt;

        // `CheckScream`
        if !worm.has_screamed {
            if counter > worm.arc_point_start as f32 * 0.2 {
                worm.has_screamed = true;
                emit_sfx(&mut fb.sfx, Sfx::WormGreet);
            }
        } else if counter < worm.arc_point_end as f32 * 1.6
            && let Some(shake) = fb.shake.as_deref_mut()
        {
            shake.trauma = shake.trauma.max(GIANT_SHAKE);
        }

        // Pose head sprite (`SpriteSM.offset = (-20, 0)`).
        let flip_y = worm.arc_direction > 0;
        let head_angle = worm.tangent_angle(counter);
        let head_offset = Vec2::from_angle(head_angle).rotate(Vec2::new(-20.0, 0.0));
        if let Ok((mut tf, mut sp)) = parts.get_mut(worm.head) {
            tf.translation = (head_pt + head_offset).extend(worm.z);
            tf.rotation = Quat::from_rotation_z(head_angle);
            sp.flip_y = flip_y;
            sp.rect = Some(frame_rect(chew_frame, 0, HEAD_CELL));
        }
        active_centers.push(head_pt);

        // Pose 33 body segments (`wormBalls`).
        let mut shell_poses: [(Vec2, f32); WORM_BALLS] = [(head_pt, head_angle); WORM_BALLS];
        for i in 0..WORM_BALLS {
            let idx = (counter - GIANT_BALL_DIST * (1 + i) as f32).max(0.0);
            let pt = worm.get_worm_point(idx);
            let ang = worm.tangent_angle(idx);
            shell_poses[i] = (pt, ang);
            let dz = 0.05 + 0.01 * (i as f32) + ((i + 1) % 2) as f32 * 0.1;
            if let Ok((mut tf, mut sp)) = parts.get_mut(worm.balls[i]) {
                tf.translation = pt.extend(worm.z - dz);
                tf.rotation = Quat::from_rotation_z(ang);
                sp.flip_y = flip_y;
            }
            if i % 2 == 0 {
                active_centers.push(pt);
            }
        }

        // `RunLegs`: wiggle and pose 5 articulated 3-segment legs.
        worm.leg_wiggle_counter += GIANT_LEG_WIGGLE_SPEED * dt;
        let wiggle_c = worm.leg_wiggle_counter;
        let (local_attach, flipped_m) = if worm.arc_direction < 0 {
            (Vec2::new(8.0, -20.0), 1.0)
        } else {
            (Vec2::new(8.0, 20.0), -1.0)
        };
        let leg_flip_y = worm.arc_direction > 0;
        let z_base = worm.z;
        for (li, leg) in worm.legs.iter_mut().enumerate() {
            leg.last_angle = leg.angle;
            leg.angle = GIANT_LEG_REST_ANGLE
                + (wiggle_c + li as f32 * GIANT_LEG_SIN_OFFSET).sin() * GIANT_LEG_WIGGLE_AMOUNT;
            let (sp, sa) = shell_poses[leg.shell_idx];
            let segs = leg.poses(sp, sa, local_attach, flipped_m, GIANT_LEG_ANGLE_OFFSET);
            let seg_z = z_base - (0.04 + 0.01 * (leg.shell_idx as f32)) + 0.002 * (li as f32);
            let seg_offsets = [10.0_f32, 6.0, 6.0];
            let seg_ents = [leg.seg1, leg.seg2, leg.seg3];
            for k in 0..3 {
                if let Ok((mut tf, mut spr)) = parts.get_mut(seg_ents[k]) {
                    let off = Vec2::from_angle(segs[k].1).rotate(Vec2::new(seg_offsets[k], 0.0));
                    tf.translation = (segs[k].0 + off).extend(seg_z + k as f32 * 0.0005);
                    tf.rotation = Quat::from_rotation_z(segs[k].1);
                    spr.flip_y = !leg_flip_y;
                }
            }
        }

        // `RunDamageTerrain`: every 0.0334s carve terrain and crush units ahead of the head.
        worm.damage_ground_counter += dt;
        if worm.damage_ground_counter > 0.033 {
            worm.damage_ground_counter -= FRAME;
            let p1 = worm.get_worm_point(counter + 40.0);
            let p2 = worm.get_worm_point(counter + 50.0);
            let p3 = worm.get_worm_point(counter + 60.0);
            let force = (p3 - p1) * 3.0;
            carve_ground(&mut grid, &mut fb, p1, GIANT_DAMAGE_RADIUS, 10);
            strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                &mut mooks,
                hero_feet,
                (CRUSH_DAMAGE, force),
                |kind, feet| {
                    unit_in_reach(p2, Vec2::splat(GIANT_CRUSH_REACH), feet, kind.unit_size())
                },
            );
        }
    }

    // Indestructible worm absorbs bullets hitting its body.
    if !active_centers.is_empty() {
        for (shot, bullet, tf) in &shots {
            let pos = tf.translation.truncate();
            if active_centers
                .iter()
                .any(|c| c.distance_squared(pos) < GIANT_BODY_HIT_RADIUS * GIANT_BODY_HIT_RADIUS)
            {
                end_shot(&mut commands, &mut fb.sfx, &mut fb.vfx, shot, bullet, pos);
            }
        }
    }
}

// ===========================================================================
// 2. `AlienGiantBossSandworm` (`DoodadType = 44`, `var 5`, `'WormBoss'`)
// ===========================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BossHeadAnim {
    Idle,
    Bite,
    Spit,
    SpittingFull,
    SpittingLoop,
    Dead,
}

impl BossHeadAnim {
    /// Returns `(row, col, frame_duration)` for each frame and `(loops, loop_start_idx)`.
    fn spec(self) -> (&'static [(usize, usize, f32)], bool, usize) {
        const IDLE: &[(usize, usize, f32)] = &[(0, 0, 0.045)];
        const BITE: &[(usize, usize, f32)] = &[
            (0, 0, 0.0334),
            (0, 1, 0.0334),
            (0, 2, 0.0334),
            (0, 3, 0.0334),
            (0, 4, 0.0334),
            (0, 5, 0.0667),
            (0, 6, 0.0334),
            (0, 7, 0.0334),
        ];
        const SPIT: &[(usize, usize, f32)] = &[
            (1, 0, 0.2),
            (1, 1, 0.1),
            (1, 2, 0.1),
            (1, 3, 0.1),
            (1, 4, 0.0666),
            (1, 5, 0.0666),
        ];
        const SPITTING_FULL: &[(usize, usize, f32)] = &[
            (1, 0, 0.2),
            (1, 1, 0.1),
            (1, 2, 0.1),
            (1, 3, 0.1),
            (1, 4, 0.0666),
            (1, 5, 0.0666),
            (1, 6, 0.0333),
            (1, 7, 0.0333),
            (1, 8, 0.045),
        ];
        const SPITTING_LOOP: &[(usize, usize, f32)] =
            &[(1, 6, 0.0333), (1, 7, 0.033), (1, 8, 0.045)];
        const DEAD: &[(usize, usize, f32)] = &[(0, 8, 0.045)];
        match self {
            Self::Idle => (IDLE, false, 0),
            Self::Bite => (BITE, true, 0),
            Self::Spit => (SPIT, false, 0),
            Self::SpittingFull => (SPITTING_FULL, true, 7),
            Self::SpittingLoop => (SPITTING_LOOP, true, 1),
            Self::Dead => (DEAD, false, 0),
        }
    }
}

/// Secondary head-mounted `BossBlockRocketBattery` state.
struct RocketBatteryState {
    revealed: bool,
    revealing: bool,
    firing: bool,
    frame: usize,
    frame_counter: f32,
    weapon_fire_count: u32,
}

impl RocketBatteryState {
    fn new() -> Self {
        Self {
            revealed: false,
            revealing: false,
            firing: false,
            frame: 0,
            frame_counter: 0.0,
            weapon_fire_count: 0,
        }
    }

    fn reveal(&mut self) {
        self.revealing = true;
        self.revealed = true;
        self.frame = 0;
        self.frame_counter = 0.0;
    }

    fn force_start_firing(&mut self) {
        if !self.revealing && self.revealed && !self.firing {
            self.firing = true;
            self.frame = 0;
            self.frame_counter = 0.0;
            self.weapon_fire_count = 0;
        }
    }

    /// Steps the battery state machine; returns `Some(barrel_index)` on fire frames.
    fn step(&mut self, dt: f32) -> Option<u32> {
        if self.revealing {
            self.frame_counter += dt;
            if self.frame_counter >= 0.045 {
                self.frame_counter -= 0.045;
                self.frame += 1;
                if self.frame >= 8 {
                    self.revealing = false;
                }
            }
            return None;
        }
        if !self.firing {
            return None;
        }
        let mut fired_barrel = None;
        self.frame_counter += dt;
        if self.frame_counter >= 0.045 {
            self.frame_counter -= 0.045;
            self.frame += 1;
            if self.frame == 3 {
                fired_barrel = Some(self.weapon_fire_count % 3);
            }
            if self.frame >= 6 {
                self.weapon_fire_count += 1;
                if self.weapon_fire_count >= BOSS_ROCKET_BARRAGE {
                    self.firing = false;
                    self.weapon_fire_count = 0;
                    self.frame = 8;
                } else {
                    self.frame_counter -= BOSS_ROCKET_DELAY;
                    self.frame = 0;
                }
            }
        }
        fired_barrel
    }

    fn sprite_col(&self) -> usize {
        if self.revealing || !self.firing {
            self.frame.min(8)
        } else {
            8 + ((self.weapon_fire_count % 3) as usize) * 6 + self.frame
        }
    }
}

/// `AlienGiantBossSandworm` (`DoodadType = 44`, `var 5`, `'WormBoss'`).
#[derive(Component)]
pub struct AlienGiantBossSandworm {
    pub hp: i32,
    pub max_hp: i32,
    pub activated: bool,
    pub enraged: bool,
    pub vomitting: bool,
    pub vomitting_setup: bool,
    pub x: f32,
    pub y: f32,
    pub highest_point: f32,
    start_x: f32,
    start_y: f32,
    neck_balls_count: usize,
    delay: f32,
    has_reached_top: bool,
    // Aiming & wiggle
    target_angle: f32,
    current_angle: f32,
    rotation_speed: f32,
    max_rotation_speed: f32,
    sin_counter: f32,
    sin_current_wiggle_angle: f32,
    sin_current_wiggle_speed: f32,
    wiggle_counter: f32,
    // Attacks
    fire_delay: f32,
    firing_counter: f32,
    fire_rate: f32,
    fire_speed: f32,
    current_fire_speed: f32,
    vomit_time: f32,
    vomit_counter: f32,
    vomit_rate: f32,
    vomit_angle_speed: f32,
    vomit_frequency: u32,
    vomitting_backwards: bool,
    quick_spit: bool,
    move_down_during_wait: bool,
    waiting_for_anim_to_fire: bool,
    fire_projectile_count: u32,
    secondary_fire_delay: f32,
    secondary_hold_time: f32,
    secondary_fire_count: u32,
    battery: RocketBatteryState,
    // Bite & stun
    waiting_for_bite: bool,
    bite_cooldown: f32,
    stun_damage_absorbed: i32,
    hurt_flash: f32,
    spew_slime_time: f32,
    spew_slime_counter: f32,
    // Terrain carving & shake
    damage_ground_counter: f32,
    shake_counter: f32,
    // Legs
    leg_wiggle_counter: f32,
    current_leg_angle: f32,
    current_leg_wiggle: f32,
    // Head animation
    anim: BossHeadAnim,
    anim_frame: usize,
    anim_timer: f32,
    anim_playing: bool,
    // Death rupture
    has_died: bool,
    death_delay: f32,
    death_counter: f32,
    death_ball_count: usize,
    death_drop_delay: f32,
    y_vel: f32,
    ruptured_mask: [bool; WORM_BALLS],
    // Visual entities
    z: f32,
    head: Entity,
    battery_ent: Entity,
    balls: Vec<Entity>,
    legs: Vec<WormLeg>,
}

impl AlienGiantBossSandworm {
    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }

    pub fn health_percentage(&self) -> f32 {
        (self.hp as f32 / self.max_hp.max(1) as f32).clamp(0.0, 1.0)
    }

    /// Computes world `(pos, angle)` of `(head, balls[0..33])` matching
    /// `AlienMinibossSandWorm.SetWormPositions` + `SetNeckRotations`.
    pub fn pose(&self) -> ((Vec2, f32), [(Vec2, f32); WORM_BALLS]) {
        let mut balls = [(Vec2::ZERO, FRAC_PI_2); WORM_BALLS];
        for (i, slot) in balls.iter_mut().enumerate() {
            slot.0 = Vec2::new(self.x, self.y - BOSS_PLATE_DIST * i as f32);
        }
        let head = if self.y >= self.highest_point - 64.0 || self.hp <= 0 {
            let n = self.neck_balls_count.min(WORM_BALLS - 1);
            let bend = |idx: usize| -> f32 {
                let sway = (self.sin_counter + idx as f32).sin() * self.sin_current_wiggle_angle;
                ((self.current_angle + sway) / n as f32).to_radians()
            };
            let (mut at, mut angle) = balls[n];
            for i in (0..n).rev() {
                at += Vec2::from_angle(angle) * BOSS_PLATE_DIST;
                angle += bend(i + 1);
                balls[i] = (at, angle);
            }
            (at, angle + bend(0))
        } else {
            (balls[0].0, FRAC_PI_2)
        };
        (head, balls)
    }

    fn play_anim(&mut self, anim: BossHeadAnim) {
        self.anim = anim;
        self.anim_frame = 0;
        self.anim_timer = 0.0;
        self.anim_playing = true;
    }

    fn step_anim(&mut self, dt: f32) {
        if !self.anim_playing {
            return;
        }
        let (frames, loops, loop_start) = self.anim.spec();
        if frames.is_empty() {
            return;
        }
        let dur = frames[self.anim_frame.min(frames.len() - 1)].2;
        self.anim_timer += dt;
        if self.anim_timer >= dur {
            self.anim_timer -= dur;
            if self.anim_frame + 1 < frames.len() {
                self.anim_frame += 1;
            } else if loops {
                self.anim_frame = loop_start.min(frames.len() - 1);
            } else {
                self.anim_playing = false;
            }
        }
    }

    fn head_rect(&self) -> Rect {
        let (frames, _, _) = self.anim.spec();
        let (row, col, _) = frames[self.anim_frame.min(frames.len() - 1)];
        frame_rect(col, row, HEAD_CELL)
    }

    fn head_anim_frames_len(&self) -> usize {
        self.anim.spec().0.len()
    }

    /// Returns `Some(true)` if `at` hits the head collider, `Some(false)` if a body ball.
    fn hit_test(
        &self,
        head: (Vec2, f32),
        balls: &[(Vec2, f32); WORM_BALLS],
        at: Vec2,
        radius: f32,
    ) -> Option<bool> {
        let in_box = |(origin, angle): (Vec2, f32), center: Vec2, half: Vec2| {
            let local = Vec2::from_angle(-angle).rotate(at - origin);
            (local - center)
                .abs()
                .cmple(half + Vec2::splat(radius))
                .all()
        };
        // Head BoxCollider: center=(8, 0), size=(96, 80) -> half=(48, 40).
        if in_box(head, Vec2::new(8.0, 0.0), Vec2::new(48.0, 40.0)) {
            return Some(true);
        }
        // Body balls: BoxCollider size=(52, 72) -> half=(26, 36).
        for &(bp, ba) in balls.iter().take(18) {
            if in_box((bp, ba), Vec2::ZERO, Vec2::new(26.0, 36.0)) {
                return Some(false);
            }
        }
        None
    }

    fn stun(&mut self, duration: f32, fb: &mut PlayerFeedback) {
        self.secondary_hold_time = 0.0;
        self.wiggle_counter = -duration - 0.5;
        self.spew_slime_time = duration * 0.5 + 0.05;
        self.fire_delay = duration;
        emit_sfx(&mut fb.sfx, Sfx::WormPanic);
    }

    pub fn take_damage(
        &mut self,
        damage: i32,
        is_head: bool,
        hit_pos: Vec2,
        vel: Vec2,
        fb: &mut PlayerFeedback,
    ) {
        if self.hp <= 0 {
            return;
        }
        self.hp = (self.hp - damage).max(0);
        self.hurt_flash = 0.06;
        if is_head {
            self.stun_damage_absorbed += damage;
            if self.stun_damage_absorbed >= BOSS_HEAD_STUN_DAMAGE {
                self.stun_damage_absorbed = 0;
                self.stun(0.5, fb);
            }
        }
        let count = (5 + damage / 2).min(36) as u8;
        emit_alien_slime(fb, hit_pos, count, 80.0, vel * -0.2);
        if self.hp <= 0 && !self.has_died {
            self.die(fb);
        }
    }

    fn die(&mut self, fb: &mut PlayerFeedback) {
        self.has_died = true;
        self.hp = 0;
        self.vomitting = false;
        self.vomitting_setup = false;
        self.waiting_for_anim_to_fire = false;
        self.waiting_for_bite = false;
        self.battery.firing = false;
        self.wiggle_counter = -200.0;
        self.death_drop_delay = BOSS_DEATH_DROP_DELAY;
        self.y_vel = BOSS_DEATH_JUMP;
        self.spew_slime_time = 30.0;
        emit_sfx(&mut fb.sfx, Sfx::WormDeath);
    }

    fn start_spitting(&mut self) {
        self.waiting_for_anim_to_fire = true;
        self.play_anim(BossHeadAnim::SpittingLoop);
        self.vomit_time = BOSS_VOMIT_DURATION;
        self.vomitting = true;
        self.vomit_counter = 0.0;
        self.vomitting_setup = false;
        self.wiggle_counter = -1.0;
        self.fire_speed = BOSS_FIRE_SPEED;
        self.current_fire_speed = BOSS_FIRE_SPEED;
        self.highest_point -= 16.0;
        self.quick_spit = false;
        self.move_down_during_wait = false;
    }

    fn quick_spit(&mut self) {
        self.vomitting_backwards = false;
        self.waiting_for_anim_to_fire = true;
        self.play_anim(BossHeadAnim::SpittingFull);
        self.vomit_time = BOSS_VOMIT_DURATION * 0.5;
        self.vomitting = true;
        self.vomit_counter = 0.0;
        self.vomitting_setup = false;
        self.wiggle_counter = -1.0;
        self.fire_speed = BOSS_FIRE_SPEED;
        self.current_fire_speed = BOSS_FIRE_SPEED;
        self.quick_spit = true;
        self.move_down_during_wait = true;
    }

    fn set_current_angle(&mut self, dt: f32) {
        if self.hp <= 0 {
            self.max_rotation_speed +=
                (BOSS_MAX_ROT_SPEED * 2.0 - self.max_rotation_speed) * (dt * 4.0).min(1.0);
            self.rotation_speed = self.max_rotation_speed;
            self.step_angle_toward_target(dt);
        } else if self.secondary_hold_time > 0.0 {
            self.max_rotation_speed = self.vomit_angle_speed;
        } else if self.vomitting_setup {
            if !self.vomitting_backwards {
                if BOSS_VOMIT_START_ANGLE > self.current_angle {
                    self.current_angle += BOSS_MIN_ROT_SPEED * dt;
                } else {
                    self.start_spitting();
                }
            } else if BOSS_VOMIT_BACK_START_ANGLE < self.current_angle {
                self.current_angle -= BOSS_MIN_ROT_SPEED * dt;
            } else {
                self.start_spitting();
            }
        } else if self.vomitting {
            self.max_rotation_speed = self.vomit_angle_speed;
            if !self.vomitting_backwards {
                if self.waiting_for_anim_to_fire && self.move_down_during_wait {
                    self.current_angle -= self.vomit_angle_speed * dt;
                } else {
                    self.current_angle += self.vomit_angle_speed * dt;
                }
            } else {
                self.current_angle -= self.vomit_angle_speed * dt;
            }
        } else {
            self.step_angle_toward_target(dt);
        }
    }

    fn step_angle_toward_target(&mut self, dt: f32) {
        if self.target_angle > self.current_angle {
            self.current_angle =
                (self.current_angle + self.rotation_speed * dt).min(self.target_angle);
        } else if self.target_angle < self.current_angle {
            self.current_angle =
                (self.current_angle - self.rotation_speed * dt).max(self.target_angle);
        }
    }
}

/// Scans downward up to 100 px from `(pos.x, pos.y + 32)` for solid ground, matching
/// `AlienMinibossSandWorm.Start`. Returns `(highest_point, neck_balls_count)`.
fn boss_ground_setup(grid: &TerrainGrid, pos: Vec2) -> (f32, usize) {
    let col = cell_of(pos.x);
    let top_row = cell_of(pos.y + 32.0);
    let bot_row = cell_of(pos.y + 32.0 - 100.0).max(0);
    for row in (bot_row..=top_row).rev() {
        if grid.is_solid(col, row) {
            let ground_y = row as f32 * TILE + TILE * 0.5;
            return (ground_y + BOSS_HEIGHT_ABOVE_GROUND, BOSS_NECK_BALLS);
        }
    }
    (pos.y + BOSS_HEIGHT_ABOVE_GROUND, BOSS_NECK_BALLS + 3)
}

/// `AlienGiantBossSandworm.GetGroundHeightInFront`: scans 10 columns in front of the boss.
fn ground_height_in_front(grid: &TerrainGrid, x: f32, highest_point: f32) -> f32 {
    let mut best = 0.0_f32;
    let top_row = cell_of(highest_point).min(grid.height as i32 - 1);
    for i in 0..10 {
        let col = cell_of(x - BOSS_DAMAGE_RADIUS - (i as f32) * TILE);
        for row in (0..=top_row).rev() {
            if grid.is_solid(col, row) {
                let y = row as f32 * TILE + TILE * 0.5;
                if y > best {
                    best = y;
                }
                break;
            }
        }
    }
    best
}

/// Spawns `AlienGiantBossSandworm` (`DoodadType = 44`, `var 5`) tagged with `Role(cell)`
/// so `Entity` triggers fire upon its death!
pub(super) fn spawn_giant_boss_worm(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    cell: (i32, i32),
    pos: Vec2,
    z_offset: f32,
) -> Entity {
    let z = Z_HAWAII_WORM + z_offset;
    let (highest_point, neck_balls_count) = boss_ground_setup(grid, pos);
    let start_y = highest_point - BOSS_HEIGHT_ABOVE_GROUND;

    let root = commands
        .spawn((Role(cell), Transform::default(), Visibility::Inherited))
        .id();

    let head = commands
        .spawn((
            HawaiiWormPart,
            Sprite {
                image: sprites.sandworm_face.clone(),
                rect: Some(frame_rect(0, 0, HEAD_CELL)),
                flip_x: false,
                flip_y: true,
                ..default()
            },
            Transform::from_xyz(pos.x, BOSS_DEPTH_Y, z)
                .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
            ChildOf(root),
        ))
        .id();

    // Head-mounted `Rocket Battery` (`ExperimentalRocketCannonBattery`, 48x32 frames,
    // rotated 180° around Y in prefab so barrels point forward along `+head.right`).
    let battery_ent = commands
        .spawn((
            HawaiiWormPart,
            WormBossRocketBattery,
            Sprite {
                image: sprites.rail_boss_rocket_battery.clone(),
                rect: Some(Rect::new(0.0, 0.0, 48.0, 32.0)),
                flip_x: true,
                ..default()
            },
            Transform::from_xyz(pos.x, BOSS_DEPTH_Y, z + 0.5)
                .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
            ChildOf(root),
        ))
        .id();

    let mut balls = Vec::with_capacity(WORM_BALLS);
    for i in 0..WORM_BALLS {
        let is_bum = i == WORM_BALLS - 1;
        let is_ball = i % 2 == 0;
        let rect = if is_bum {
            BUM_RECT
        } else if is_ball {
            BALL_RECT
        } else {
            SHELL_RECT
        };
        let dz = 0.08 + 0.01 * (WORM_BALLS + 1 - i) as f32 + ((i + 1) % 2) as f32 * 0.25;
        let ent = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(rect),
                    flip_x: false,
                    flip_y: true,
                    ..default()
                },
                Transform::from_xyz(pos.x, BOSS_DEPTH_Y - BOSS_PLATE_DIST * i as f32, z - dz)
                    .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ChildOf(root),
            ))
            .id();
        balls.push(ent);
    }

    let mut legs = Vec::with_capacity(LEG_SHELL_INDICES.len());
    for (li, &shell_idx) in LEG_SHELL_INDICES.iter().enumerate() {
        let base_z = z - 0.04 + 0.002 * (li as f32);
        let seg1 = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(LEG_SEG1_RECT),
                    flip_y: true,
                    ..default()
                },
                Transform::from_xyz(pos.x, BOSS_DEPTH_Y, base_z),
                ChildOf(root),
            ))
            .id();
        let seg2 = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(LEG_SEG2_RECT),
                    flip_y: true,
                    ..default()
                },
                Transform::from_xyz(pos.x, BOSS_DEPTH_Y, base_z + 0.0005),
                ChildOf(root),
            ))
            .id();
        let seg3 = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(LEG_SEG3_RECT),
                    flip_y: true,
                    ..default()
                },
                Transform::from_xyz(pos.x, BOSS_DEPTH_Y, base_z + 0.001),
                ChildOf(root),
            ))
            .id();
        legs.push(WormLeg {
            shell_idx,
            seg1,
            seg2,
            seg3,
            angle: BOSS_LEG_REST_ANGLE,
            last_angle: BOSS_LEG_REST_ANGLE,
        });
    }

    commands.entity(root).insert(AlienGiantBossSandworm {
        hp: GIANT_BOSS_MAX_HP,
        max_hp: GIANT_BOSS_MAX_HP,
        activated: false,
        enraged: false,
        vomitting: false,
        vomitting_setup: false,
        x: pos.x,
        y: BOSS_DEPTH_Y,
        highest_point,
        start_x: pos.x,
        start_y,
        neck_balls_count,
        delay: BOSS_DELAY,
        has_reached_top: false,
        target_angle: 0.0,
        current_angle: 0.0,
        rotation_speed: 1.0,
        max_rotation_speed: BOSS_MAX_ROT_SPEED,
        sin_counter: TAU,
        sin_current_wiggle_angle: 4.0,
        sin_current_wiggle_speed: 12.0,
        wiggle_counter: 0.0,
        fire_delay: BOSS_FIRST_FIRE_DELAY,
        firing_counter: 0.0,
        fire_rate: BOSS_FIRE_RATE,
        fire_speed: BOSS_FIRE_SPEED,
        current_fire_speed: BOSS_FIRE_SPEED,
        vomit_time: 0.0,
        vomit_counter: 0.0,
        vomit_rate: BOSS_VOMIT_RATE,
        vomit_angle_speed: BOSS_VOMIT_ANGLE_SPEED,
        vomit_frequency: BOSS_VOMIT_FREQUENCY,
        vomitting_backwards: false,
        quick_spit: false,
        move_down_during_wait: false,
        waiting_for_anim_to_fire: false,
        fire_projectile_count: 0,
        secondary_fire_delay: 0.4,
        secondary_hold_time: 0.0,
        secondary_fire_count: 0,
        battery: RocketBatteryState::new(),
        waiting_for_bite: false,
        bite_cooldown: 0.0,
        stun_damage_absorbed: 0,
        hurt_flash: 0.0,
        spew_slime_time: 0.0,
        spew_slime_counter: 0.0,
        damage_ground_counter: 0.0,
        shake_counter: 0.0,
        leg_wiggle_counter: 0.0,
        current_leg_angle: BOSS_LEG_REST_ANGLE,
        current_leg_wiggle: 0.0,
        anim: BossHeadAnim::Idle,
        anim_frame: 0,
        anim_timer: 0.0,
        anim_playing: false,
        has_died: false,
        death_delay: BOSS_DEATH_DELAY,
        death_counter: 0.0,
        death_ball_count: 0,
        death_drop_delay: BOSS_DEATH_DROP_DELAY,
        y_vel: BOSS_DEATH_JUMP,
        ruptured_mask: [false; WORM_BALLS],
        z,
        head,
        battery_ent,
        balls,
        legs,
    });
    root
}

/// Applies player bullets, melee strikes, grenades, and explosions to `AlienGiantBossSandworm`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn strike_giant_boss_worms(
    mut commands: Commands,
    mut fb: PlayerFeedback,
    mut boom_cursor: Local<MessageCursor<Explosion>>,
    mut worms: Query<&mut AlienGiantBossSandworm>,
    mut bullets: Query<(Entity, &mut Bullet, &Transform), Without<StrikeBox>>,
    strikes: Query<(&Bullet, &Transform), With<StrikeBox>>,
    grenades: Query<(Entity, &Grenade, &Transform)>,
) {
    let blasts: Vec<Explosion> = fb
        .booms
        .as_deref()
        .map(|m| boom_cursor.read(m).copied().collect())
        .unwrap_or_default();

    for mut worm in &mut worms {
        if !worm.activated || worm.hp <= 0 {
            continue;
        }
        let (head, balls) = worm.pose();

        // Player projectiles.
        for (be, mut bullet, tf) in &mut bullets {
            let pos = tf.translation.truncate();
            if let Some(is_head) = worm.hit_test(head, &balls, pos, 4.0) {
                let dmg = bullet.def.damage.max(1);
                worm.take_damage(dmg, is_head, pos, bullet.vel, &mut fb);
                bullet.pierce_left -= 1;
                if bullet.pierce_left <= 0 {
                    end_shot(&mut commands, &mut fb.sfx, &mut fb.vfx, be, &bullet, pos);
                }
            }
        }

        // Melee strikes.
        for (strike, tf) in &strikes {
            let pos = tf.translation.truncate();
            if let Some(is_head) = worm.hit_test(head, &balls, pos, 10.0) {
                worm.take_damage(strike.def.damage.max(1), is_head, pos, strike.vel, &mut fb);
            }
        }

        // Grenades hitting head (`grenadeInstantDeath = false`: deals 2x grenade damage + stun).
        for (ge, gren, tf) in &grenades {
            let pos = tf.translation.truncate();
            if pos.distance(head.0) <= 28.0 {
                let dmg = (gren.def.damage.max(10)) * 2;
                worm.stun(0.3, &mut fb);
                worm.take_damage(dmg, true, pos, gren.vel, &mut fb);
                emit_sfx(&mut fb.sfx, Sfx::Explosion);
                emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos, radius: 40.0 });
                commands.entity(ge).try_despawn();
            }
        }

        // Explosions.
        for blast in &blasts {
            if let Some(is_head) = worm.hit_test(head, &balls, blast.pos, blast.radius) {
                worm.take_damage(
                    blast.damage.max(12),
                    is_head,
                    blast.pos,
                    Vec2::ZERO,
                    &mut fb,
                );
            }
        }
    }
}

/// Updates `AlienGiantBossSandworm` AI, rising, acid vomit, rocket battery, bite, legs,
/// rupture death, and sprite poses.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_giant_boss_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    doodad_sprites: Option<Res<DoodadSprites>>,
    inter_sprites: Option<Res<InteractiveSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<HawaiiWormPart>)>,
    mut worms: Query<&mut AlienGiantBossSandworm>,
    mut parts: Query<
        (&mut Transform, &mut Sprite),
        (
            With<HawaiiWormPart>,
            Without<ParallaxCamera>,
            Without<Player>,
            Without<Mook>,
            Without<Bullet>,
        ),
    >,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let cam = cameras.single().ok();
    let hero_feet = hero.feet();
    let prey_pos = hero_feet.map(|f| f + Vec2::new(0.0, 9.5));

    for mut worm in &mut worms {
        if !worm.activated {
            let act_pt = Vec2::new(worm.start_x, worm.start_y);
            let visible = cam.is_none_or(|c| {
                let away = (act_pt - c.translation.truncate()).abs();
                away.cmple(view_half(c) + Vec2::splat(BOSS_ACTIVATION_OFFSET))
                    .all()
            });
            if visible {
                worm.delay -= dt;
                if worm.delay <= 0.0 {
                    worm.activated = true;
                    emit_sfx(&mut fb.sfx, Sfx::WormGreet);
                    worm.play_anim(BossHeadAnim::Bite);
                }
            }
            continue;
        }

        worm.step_anim(dt);
        worm.hurt_flash = (worm.hurt_flash - dt).max(0.0);
        worm.fire_delay -= dt;
        worm.bite_cooldown = (worm.bite_cooldown - dt).max(0.0);
        worm.secondary_hold_time -= dt;
        worm.secondary_fire_delay -= dt;

        // 1) Rising phase (`Y < highestPoint && health > 0`).
        if worm.y < worm.highest_point && worm.hp > 0 {
            worm.y = (worm.y + BOSS_RISE_SPEED * dt).min(worm.highest_point);
            if worm.y >= worm.highest_point {
                worm.y = worm.highest_point;
                worm.battery.reveal();
                worm.anim_playing = false;
            }
            // Carve terrain while rising.
            worm.damage_ground_counter += dt;
            if worm.damage_ground_counter > 0.033 {
                worm.damage_ground_counter -= FRAME;
                let (head, _) = worm.pose();
                let ahead = Vec2::from_angle(head.1);
                let at = Vec2::new(worm.x, worm.y) + ahead * BOSS_DAMAGE_AHEAD;
                carve_ground(&mut grid, &mut fb, at, BOSS_DAMAGE_RADIUS, 10);
                strike_all(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    doodad_sprites.as_deref(),
                    &mut mooks,
                    hero_feet,
                    (CRUSH_DAMAGE, Vec2::new(0.0, 100.0)),
                    |kind, feet| {
                        unit_in_reach(
                            at,
                            Vec2::splat(BOSS_DAMAGE_RADIUS * 0.5),
                            feet,
                            kind.unit_size(),
                        )
                    },
                );
            }
            if worm.y >= worm.highest_point - 64.0 {
                worm.target_angle = 0.0;
                worm.sin_counter += worm.sin_current_wiggle_speed * dt;
                worm.set_current_angle(dt);
            }
            worm.shake_counter += dt;
            if worm.shake_counter > BOSS_SHAKE_TIME {
                worm.shake_counter -= BOSS_SHAKE_TIME;
                if let Some(shake) = fb.shake.as_deref_mut() {
                    shake.trauma = shake.trauma.max(BOSS_SHAKE);
                }
            }
            pose_boss_visuals(
                &mut worm,
                &mut parts,
                inter_sprites.as_deref(),
                dt,
                hero_feet,
                &mut enemy_booms,
            );
            continue;
        }

        worm.has_reached_top = true;

        // 2) Wiggle values (`RunWiggleValues`).
        worm.wiggle_counter += dt;
        if worm.hp < worm.max_hp {
            worm.rotation_speed +=
                (worm.max_rotation_speed * 1.5 - worm.rotation_speed) * (dt * 5.0).min(1.0);
        } else if worm.wiggle_counter >= 1.25 {
            worm.rotation_speed += (BOSS_MIN_ROT_SPEED - worm.rotation_speed) * (dt * 3.0).min(1.0);
        } else if worm.wiggle_counter >= 0.5 {
            worm.rotation_speed +=
                (worm.max_rotation_speed - worm.rotation_speed) * (dt * 2.0).min(1.0);
        }
        if worm.wiggle_counter < 1.0 {
            worm.sin_current_wiggle_angle +=
                (BOSS_SIN_MAX_ANGLE - worm.sin_current_wiggle_angle) * (dt * 4.0).min(1.0);
            worm.sin_current_wiggle_speed +=
                (BOSS_SIN_MAX_SPEED - worm.sin_current_wiggle_speed) * (dt * 4.0).min(1.0);
        } else {
            worm.sin_current_wiggle_angle +=
                (BOSS_SIN_MIN_ANGLE - worm.sin_current_wiggle_angle) * (dt * 2.0).min(1.0);
            worm.sin_current_wiggle_speed +=
                (BOSS_SIN_MIN_SPEED - worm.sin_current_wiggle_speed) * (dt * 2.0).min(1.0);
        }
        worm.sin_counter += worm.sin_current_wiggle_speed * dt;

        // 3) Spewing slime when stunned or dying (`RunSpewingSlime`).
        let (head, _) = worm.pose();
        let head_right = Vec2::from_angle(head.1);
        if worm.y > -50.0 && worm.spew_slime_time > 0.0 {
            worm.spew_slime_time -= dt;
            worm.spew_slime_counter += dt;
            if worm.spew_slime_counter >= 0.045 {
                worm.spew_slime_counter -= 0.045;
                let at = head.0 + head_right * 16.0;
                emit_alien_slime(&mut fb, at, 10, 90.0, head_right * 210.0);
            }
        }

        // 4) Dead vs Alive logic.
        if worm.hp <= 0 {
            if worm.death_delay > 0.0 {
                worm.death_delay -= dt;
                if worm.death_delay <= 0.0 {
                    worm.play_anim(BossHeadAnim::Dead);
                }
            } else {
                worm.death_counter += dt;
                if worm.death_counter > 0.1 {
                    let jitter = chance(time.elapsed_secs() + worm.death_ball_count as f32) * 0.045;
                    worm.death_counter -= 0.066 - jitter;
                    if worm.death_ball_count < BOSS_NECK_RUPTURE_COUNT.min(WORM_BALLS) {
                        let seg_idx = worm.death_ball_count;
                        worm.ruptured_mask[seg_idx] = true;
                        let (_, balls) = worm.pose();
                        let pos = balls[seg_idx].0;
                        emit_sfx(&mut fb.sfx, Sfx::GibSplat);
                        emit_alien_slime(&mut fb, pos, 20, 120.0, Vec2::ZERO);
                    }
                    worm.death_ball_count += 1;
                }
            }
            if worm.death_drop_delay < 1.0 {
                let target_wiggle =
                    (worm.sin_current_wiggle_angle * worm.death_drop_delay).max(0.0);
                worm.sin_current_wiggle_angle +=
                    (target_wiggle - worm.sin_current_wiggle_angle) * (dt * 16.0).min(1.0);
            }
            worm.target_angle = worm.sin_counter.sin() * worm.sin_current_wiggle_angle * 0.33;
            worm.set_current_angle(dt);
            worm.death_drop_delay -= dt;
            if worm.death_drop_delay <= 0.0 {
                worm.y_vel -= BOSS_DEATH_GRAVITY * dt;
                worm.y += worm.y_vel * dt;
            }
            pose_boss_visuals(
                &mut worm,
                &mut parts,
                inter_sprites.as_deref(),
                dt,
                hero_feet,
                &mut enemy_booms,
            );
            continue;
        }

        // 5) Alive: bite check, vomit update, secondary rocket battery, targeting.
        let bite_pt = head.0 + head_right * BOSS_BITE_AHEAD;
        if worm.waiting_for_bite && worm.anim_playing && worm.anim_frame >= 6 {
            worm.waiting_for_bite = false;
            let force = head_right * BOSS_BITE_FORCE;
            strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                doodad_sprites.as_deref(),
                &mut mooks,
                hero_feet,
                (BOSS_BITE_DAMAGE, force),
                |kind, feet| unit_in_reach(bite_pt, Vec2::splat(20.0), feet, kind.unit_size()),
            );
        } else if !worm.waiting_for_bite && worm.bite_cooldown <= 0.0 {
            let prey_near = hero_feet.is_some_and(|feet| {
                unit_in_reach(
                    bite_pt,
                    Vec2::splat(30.0),
                    feet,
                    MookKind::Regular.unit_size(),
                )
            });
            if prey_near {
                worm.bite_cooldown = BOSS_BITE_COOLDOWN;
                worm.waiting_for_bite = true;
                worm.play_anim(BossHeadAnim::Bite);
            }
        }

        // Step rocket battery (`BossBlockRocketBattery`, rotated 180° around Y on `Head`,
        // so `-transform.right == +head.right` fires rockets forward out of the pods).
        if let Some(barrel) = worm.battery.step(dt) {
            let head_up = Vec2::from_angle(head.1 + FRAC_PI_2);
            let local_fire = Vec2::new(13.0, 5.0 + 8.0 - (barrel as f32) * 10.0);
            let spawn_pos = head.0 + head_right * local_fire.x + head_up * local_fire.y;
            let vel = head_right * BOSS_ROCKET_SPEED;
            let img = doodad_sprites
                .as_deref()
                .map(|s| s.enemy_rocket.clone())
                .unwrap_or_default();
            let seed = chance(time.elapsed_secs() + barrel as f32 * 0.37);
            EnemyRocket::seeking(vel, seed).launch(
                &mut commands,
                img,
                spawn_pos.extend(Z_ENEMY_BULLET),
            );
            emit_sfx(&mut fb.sfx, Sfx::Rocket);
        }

        // Step active acid vomit (`RunVomitting`).
        if worm.vomitting {
            worm.vomit_time -= dt;
            if worm.vomit_time <= 0.0 {
                worm.vomitting = false;
                worm.firing_counter = worm.fire_rate;
                worm.play_anim(BossHeadAnim::Idle);
            } else if worm.vomit_time < 1.0 && worm.y > worm.highest_point && !worm.quick_spit {
                worm.y -= 24.0 * dt;
            }
            if worm.quick_spit {
                if worm.y > worm.highest_point {
                    worm.y -= 24.0 * dt;
                }
                worm.current_fire_speed = worm.fire_speed;
                let ramp = if worm.enraged { 0.5 } else { 1.0 };
                let max_spd = BOSS_FIRE_SPEED * if worm.enraged { 2.0 } else { 2.5 };
                worm.fire_speed =
                    (worm.fire_speed + BOSS_FIRE_SPEED * dt * ramp).clamp(BOSS_FIRE_SPEED, max_spd);
            }
            let anim_ready = !worm.waiting_for_anim_to_fire
                || (worm.anim_playing && worm.anim_frame + 2 >= worm.head_anim_frames_len());
            if anim_ready {
                worm.vomit_counter += dt;
                if worm.vomit_counter >= worm.vomit_rate {
                    if worm.vomit_counter > worm.vomit_rate * 3.0 {
                        worm.vomit_counter = worm.vomit_rate;
                    }
                    worm.vomit_counter -= worm.vomit_rate;
                    let head_up = Vec2::from_angle(head.1 + FRAC_PI_2);
                    let muzzle = head.0
                        + head_right * BOSS_HEAD_FIRE_OFFSET.x
                        + head_up * BOSS_HEAD_FIRE_OFFSET.y;
                    let vel = head_right * worm.current_fire_speed;
                    Vomit::spit(&mut commands, doodad_sprites.as_deref(), muzzle, vel);
                    emit_alien_slime(&mut fb, muzzle, 6, 100.0, vel * 0.7);
                    worm.waiting_for_anim_to_fire = false;
                    worm.fire_projectile_count += 1;
                    if worm.fire_projectile_count % 2 == 0
                        && let Some(shake) = fb.shake.as_deref_mut()
                    {
                        shake.trauma = shake.trauma.max(0.28);
                    }
                    if worm.fire_projectile_count % 6 == 1 {
                        emit_sfx(&mut fb.sfx, Sfx::WormVomit);
                    }
                }
            }
        } else if !worm.vomitting_setup {
            worm.max_rotation_speed +=
                (BOSS_MAX_ROT_SPEED - worm.max_rotation_speed) * (dt * 4.0).min(1.0);
        }

        // Aim & attack decision (`RunWormActivated` + `RunReadyToAttackLogic`).
        if worm.wiggle_counter < 0.0 {
            worm.target_angle = worm.sin_counter.sin() * worm.sin_current_wiggle_angle * 0.33;
            worm.set_current_angle(dt);
        } else if let Some(prey) = prey_pos {
            let mut diff = prey - head.0;
            let diff_centre = prey - Vec2::new(worm.x, worm.highest_point - 24.0);
            if diff.x.signum() != diff_centre.x.signum() {
                diff.x = diff_centre.x;
            }
            let dist = diff.length();
            let mut target = (-diff.x).atan2(diff.y).to_degrees() + BOSS_FIRING_ANGLE_OFFSET;
            if target > 180.0 {
                target -= 360.0;
            }
            if target < -180.0 {
                target += 360.0;
            }
            worm.target_angle = target;
            worm.current_fire_speed = worm.fire_speed;
            worm.set_current_angle(dt);

            // `RunReadyToAttackLogic`
            if worm.fire_delay < 0.0 && !worm.vomitting_setup && !worm.vomitting {
                worm.firing_counter -= dt;
                if worm.firing_counter <= 0.0 {
                    if !worm.enraged && worm.health_percentage() < 0.55 {
                        worm.enraged = true;
                        worm.vomit_frequency = worm.vomit_frequency.saturating_sub(1).clamp(2, 5);
                        worm.fire_rate *= 0.66;
                        emit_sfx(&mut fb.sfx, Sfx::WormGreet);
                        worm.firing_counter += 1.0;
                        worm.wiggle_counter = -0.5;
                        worm.vomit_angle_speed *= 1.333;
                        worm.vomit_rate *= 0.7;
                    } else if diff_centre.x.abs() < 128.0 && diff.y < 0.0 {
                        if diff_centre.x < 0.0 {
                            worm.play_anim(BossHeadAnim::Spit);
                            worm.vomitting_setup = true;
                            worm.vomitting_backwards = false;
                            worm.vomit_counter += BOSS_VOMIT_SETUP_TIME;
                        } else {
                            worm.vomitting_setup = true;
                            worm.vomitting_backwards = true;
                            worm.vomit_counter += BOSS_VOMIT_SETUP_TIME;
                        }
                    } else if worm.secondary_fire_delay <= 0.0
                        && (worm.target_angle - worm.current_angle).abs() < 5.0
                        && dist < BOSS_MAX_RANGE
                    {
                        let ground_h = ground_height_in_front(&grid, worm.x, worm.highest_point);
                        if ground_h < worm.highest_point - 224.0 {
                            worm.highest_point -= 16.0;
                        }
                        // Parachute mook calls (`MinibossParachuteCall`).
                        if let Some(ds) = doodad_sprites.as_deref() {
                            let sky_y = cam
                                .map(|c| c.translation.y + view_half(c).y + 64.0)
                                .unwrap_or(worm.highest_point + 160.0);
                            let seed =
                                chance(time.elapsed_secs() + worm.secondary_fire_count as f32);
                            let call_x = worm.x - 192.0 - (1.0 + (seed * 3.0).floor()) * TILE;
                            if worm.health_percentage() < 0.3 && worm.secondary_fire_count % 2 == 0
                            {
                                for i in 0..2 {
                                    spawn_mook_entity(
                                        &mut commands,
                                        ds,
                                        Vec2::new(call_x - 32.0 + 64.0 * i as f32, sky_y),
                                        MookKind::Regular,
                                        true,
                                        false,
                                    );
                                    spawn_mook_entity(
                                        &mut commands,
                                        ds,
                                        Vec2::new(call_x - 16.0 + 32.0 * i as f32, sky_y + 12.0),
                                        MookKind::Suicide,
                                        true,
                                        false,
                                    );
                                }
                            } else if worm.health_percentage() < 0.6
                                && worm.secondary_fire_count % 3 == 0
                            {
                                for i in 0..2 {
                                    spawn_mook_entity(
                                        &mut commands,
                                        ds,
                                        Vec2::new(call_x - 16.0 + 32.0 * i as f32, sky_y),
                                        MookKind::Regular,
                                        true,
                                        false,
                                    );
                                }
                            }
                        }
                        worm.secondary_fire_count += 1;
                        if worm.secondary_fire_count % worm.vomit_frequency != 0 {
                            worm.firing_counter += BOSS_SECONDARY_DURATION;
                            worm.secondary_fire_delay =
                                BOSS_SECONDARY_DURATION + BOSS_SECONDARY_DELAY_EXTRA;
                            worm.secondary_hold_time = BOSS_SECONDARY_DURATION;
                            worm.battery.force_start_firing();
                        } else {
                            worm.quick_spit();
                        }
                    } else {
                        worm.firing_counter += 0.5;
                    }
                }
            }
        }

        // Ongoing ground carve near head (`AlienGiantBossSandworm.RunDamageTerrain`).
        worm.damage_ground_counter += dt;
        if worm.damage_ground_counter > 0.033 {
            worm.damage_ground_counter -= FRAME;
            let at = Vec2::new(worm.x, worm.y) + head_right * BOSS_DAMAGE_AHEAD;
            carve_ground(&mut grid, &mut fb, at, BOSS_DAMAGE_RADIUS, 10);
        }

        pose_boss_visuals(
            &mut worm,
            &mut parts,
            inter_sprites.as_deref(),
            dt,
            hero_feet,
            &mut enemy_booms,
        );
    }
}

/// Poses head, rocket battery, 33 body balls/shells (with destroyed texture swap on rupture),
/// and 5 articulated legs for `AlienGiantBossSandworm`.
#[allow(clippy::type_complexity)]
fn pose_boss_visuals(
    worm: &mut AlienGiantBossSandworm,
    parts: &mut Query<
        (&mut Transform, &mut Sprite),
        (
            With<HawaiiWormPart>,
            Without<ParallaxCamera>,
            Without<Player>,
            Without<Mook>,
            Without<Bullet>,
        ),
    >,
    inter: Option<&InteractiveSprites>,
    dt: f32,
    hero_feet: Option<Vec2>,
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
) {
    let (head, balls) = worm.pose();
    let tint = if worm.hurt_flash > 0.0 {
        Color::srgb(2.0, 0.7, 0.7)
    } else {
        Color::WHITE
    };

    // Head sprite (`SpriteSM.offset = (20, 0, 1)`).
    let head_off = Vec2::from_angle(head.1).rotate(Vec2::new(20.0, 0.0));
    if let Ok((mut tf, mut sp)) = parts.get_mut(worm.head) {
        tf.translation = (head.0 + head_off).extend(worm.z);
        tf.rotation = Quat::from_rotation_z(head.1);
        sp.rect = Some(worm.head_rect());
        sp.color = tint;
    }

    // Rocket Battery sprite (`localPos = (5, 5)`, `localRot = 180° Y`, `SpriteSM.offset = (-8, 0)` -> `+13, +5`).
    let bat_off = Vec2::from_angle(head.1).rotate(Vec2::new(13.0, 5.0));
    let bat_col = worm.battery.sprite_col();
    if let Ok((mut tf, mut sp)) = parts.get_mut(worm.battery_ent) {
        tf.translation = (head.0 + bat_off).extend(worm.z + 0.5);
        tf.rotation = Quat::from_rotation_z(head.1);
        let x0 = bat_col as f32 * 48.0;
        sp.rect = Some(Rect::new(x0, 0.0, x0 + 48.0, 32.0));
        sp.color = tint;
    }

    // 33 body segments.
    for i in 0..WORM_BALLS {
        let dz = 0.08 + 0.01 * (WORM_BALLS + 1 - i) as f32 + ((i + 1) % 2) as f32 * 0.25;
        if let Ok((mut tf, mut sp)) = parts.get_mut(worm.balls[i]) {
            tf.translation = balls[i].0.extend(worm.z - dz);
            tf.rotation = Quat::from_rotation_z(balls[i].1);
            sp.color = tint;
            if worm.ruptured_mask[i]
                && let Some(sprites) = inter
            {
                sp.image = sprites.sandworm_body_destroyed.clone();
            }
        }
    }

    // 5 articulated legs (`AlienMinibossSandWorm.RunLegs`).
    worm.leg_wiggle_counter += BOSS_LEG_WIGGLE_SPEED * dt;
    let player_near_legs = hero_feet.is_some_and(|feet| {
        worm.legs.iter().any(|leg| {
            let (sp, sa) = balls[leg.shell_idx];
            let attach = sp + Vec2::from_angle(sa).rotate(Vec2::new(8.0, 20.0));
            (feet - attach)
                .abs()
                .cmple(Vec2::splat(BOSS_LEG_PROXIMITY))
                .all()
        })
    });
    if worm.y < worm.highest_point {
        worm.current_leg_wiggle += (0.0 - worm.current_leg_wiggle) * dt.min(1.0);
        worm.current_leg_angle += (BOSS_LEG_REST_ANGLE - worm.current_leg_angle) * dt.min(1.0);
    } else if player_near_legs {
        worm.leg_wiggle_counter += BOSS_LEG_WIGGLE_SPEED * dt;
        worm.current_leg_wiggle +=
            (BOSS_LEG_WIGGLE_AMOUNT * 1.33 - worm.current_leg_wiggle) * (dt * 5.0).min(1.0);
        worm.current_leg_angle +=
            (BOSS_LEG_ATTACK_ANGLE - worm.current_leg_angle) * (dt * 4.0).min(1.0);
    } else if worm.wiggle_counter < 0.5 {
        worm.current_leg_wiggle +=
            (BOSS_LEG_WIGGLE_AMOUNT - worm.current_leg_wiggle) * (dt * 3.0).min(1.0);
        let mid = (BOSS_LEG_REST_ANGLE + BOSS_LEG_ATTACK_ANGLE) * 0.5;
        worm.current_leg_angle += (mid - worm.current_leg_angle) * (dt * 4.0).min(1.0);
    } else {
        worm.current_leg_wiggle += (0.0 - worm.current_leg_wiggle) * dt.min(1.0);
        worm.current_leg_angle += (BOSS_LEG_REST_ANGLE - worm.current_leg_angle) * dt.min(1.0);
    }

    let z_base = worm.z;
    let cur_ang = worm.current_leg_angle;
    let cur_wig = worm.current_leg_wiggle;
    let wig_c = worm.leg_wiggle_counter;
    let mut knock_hero = false;
    for (li, leg) in worm.legs.iter_mut().enumerate() {
        leg.last_angle = leg.angle;
        leg.angle = cur_ang + (wig_c + li as f32 * BOSS_LEG_SIN_OFFSET).sin() * cur_wig;
        let (sp, sa) = balls[leg.shell_idx];
        let segs = leg.poses(sp, sa, Vec2::new(8.0, 20.0), -1.0, BOSS_LEG_ANGLE_OFFSET);
        let seg_z = z_base - 0.04 + 0.002 * (li as f32);
        let seg_offsets = [10.0_f32, 6.0, 6.0];
        let seg_ents = [leg.seg1, leg.seg2, leg.seg3];
        for k in 0..3 {
            if let Ok((mut tf, mut spr)) = parts.get_mut(seg_ents[k]) {
                let off = Vec2::from_angle(segs[k].1).rotate(Vec2::new(seg_offsets[k], 0.0));
                tf.translation = (segs[k].0 + off).extend(seg_z + k as f32 * 0.0005);
                tf.rotation = Quat::from_rotation_z(segs[k].1);
                spr.color = tint;
            }
        }
        if player_near_legs
            && cur_wig > BOSS_LEG_WIGGLE_AMOUNT * 0.5
            && leg.angle < BOSS_LEG_ATTACK_ANGLE
            && leg.last_angle < leg.angle
        {
            knock_hero = true;
        }
    }
    if knock_hero
        && let Some(feet) = hero_feet
        && let Some(booms) = enemy_booms.as_deref_mut()
    {
        booms.write(EnemyExplosion {
            pos: feet + Vec2::new(0.0, 8.0),
            radius: BOSS_LEG_PROXIMITY,
            damage: 0,
        });
    }
}
