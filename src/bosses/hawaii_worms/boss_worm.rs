//! `AlienGiantBossSandworm` (`DoodadType = 44`, `var 5`, `'WormBoss'`):
//! head animation states, rocket battery state machine, boss struct, kinematics,
//! hit testing, damage/stun, and entity spawner.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use super::super::InteractiveSprites;
use super::*;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::frame_rect;
use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::player::PlayerFeedback;
use crate::scenes::Role;
use crate::terrain::TerrainGrid;

// ===========================================================================
// 2. `AlienGiantBossSandworm` (`DoodadType = 44`, `var 5`, `'WormBoss'`)
// ===========================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BossHeadAnim {
    Idle,
    Bite,
    Spit,
    SpittingFull,
    SpittingLoop,
    Dead,
}

impl BossHeadAnim {
    /// Returns `(row, col, frame_duration)` for each frame and `(loops, loop_start_idx)`.
    pub(super) fn spec(self) -> (&'static [(usize, usize, f32)], bool, usize) {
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
pub(super) struct RocketBatteryState {
    pub(super) revealed: bool,
    pub(super) revealing: bool,
    pub(super) firing: bool,
    pub(super) frame: usize,
    pub(super) frame_counter: f32,
    pub(super) weapon_fire_count: u32,
}

impl RocketBatteryState {
    pub(super) fn new() -> Self {
        Self {
            revealed: false,
            revealing: false,
            firing: false,
            frame: 0,
            frame_counter: 0.0,
            weapon_fire_count: 0,
        }
    }

    pub(super) fn reveal(&mut self) {
        self.revealing = true;
        self.revealed = true;
        self.frame = 0;
        self.frame_counter = 0.0;
    }

    pub(super) fn force_start_firing(&mut self) {
        if !self.revealing && self.revealed && !self.firing {
            self.firing = true;
            self.frame = 0;
            self.frame_counter = 0.0;
            self.weapon_fire_count = 0;
        }
    }

    /// Steps the battery state machine; returns `Some(barrel_index)` on fire frames.
    pub(super) fn step(&mut self, dt: f32) -> Option<u32> {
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

    pub(super) fn sprite_col(&self) -> usize {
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
    pub coop_scaled: bool,
    pub activated: bool,
    pub enraged: bool,
    pub vomitting: bool,
    pub vomitting_setup: bool,
    pub x: f32,
    pub y: f32,
    pub highest_point: f32,
    pub(super) start_x: f32,
    pub(super) start_y: f32,
    pub(super) neck_balls_count: usize,
    pub(super) delay: f32,
    pub(super) has_reached_top: bool,
    // Aiming & wiggle
    pub(super) target_angle: f32,
    pub(super) current_angle: f32,
    pub(super) rotation_speed: f32,
    pub(super) max_rotation_speed: f32,
    pub(super) sin_counter: f32,
    pub(super) sin_current_wiggle_angle: f32,
    pub(super) sin_current_wiggle_speed: f32,
    pub(super) wiggle_counter: f32,
    // Attacks
    pub(super) fire_delay: f32,
    pub(super) firing_counter: f32,
    pub(super) fire_rate: f32,
    pub(super) fire_speed: f32,
    pub(super) current_fire_speed: f32,
    pub(super) vomit_time: f32,
    pub(super) vomit_counter: f32,
    pub(super) vomit_rate: f32,
    pub(super) vomit_angle_speed: f32,
    pub(super) vomit_frequency: u32,
    pub(super) vomitting_backwards: bool,
    pub(super) quick_spit: bool,
    pub(super) move_down_during_wait: bool,
    pub(super) waiting_for_anim_to_fire: bool,
    pub(super) fire_projectile_count: u32,
    pub(super) secondary_fire_delay: f32,
    pub(super) secondary_hold_time: f32,
    pub(super) secondary_fire_count: u32,
    pub(super) battery: RocketBatteryState,
    // Bite & stun
    pub(super) waiting_for_bite: bool,
    pub(super) bite_cooldown: f32,
    pub(super) stun_damage_absorbed: i32,
    pub(super) hurt_flash: f32,
    pub(super) spew_slime_time: f32,
    pub(super) spew_slime_counter: f32,
    // Terrain carving & shake
    pub(super) damage_ground_counter: f32,
    pub(super) shake_counter: f32,
    // Legs
    pub(super) leg_wiggle_counter: f32,
    pub(super) current_leg_angle: f32,
    pub(super) current_leg_wiggle: f32,
    // Head animation
    pub(super) anim: BossHeadAnim,
    pub(super) anim_frame: usize,
    pub(super) anim_timer: f32,
    pub(super) anim_playing: bool,
    // Death rupture
    pub(super) has_died: bool,
    pub(super) death_delay: f32,
    pub(super) death_counter: f32,
    pub(super) death_ball_count: usize,
    pub(super) death_drop_delay: f32,
    pub(super) y_vel: f32,
    pub(super) ruptured_mask: [bool; WORM_BALLS],
    // Visual entities
    pub(super) z: f32,
    pub(super) head: Entity,
    pub(super) battery_ent: Entity,
    pub(super) balls: Vec<Entity>,
    pub(super) legs: Vec<WormLeg>,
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

    pub(super) fn play_anim(&mut self, anim: BossHeadAnim) {
        self.anim = anim;
        self.anim_frame = 0;
        self.anim_timer = 0.0;
        self.anim_playing = true;
    }

    pub(super) fn step_anim(&mut self, dt: f32) {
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

    pub(super) fn head_rect(&self) -> Rect {
        let (frames, _, _) = self.anim.spec();
        let (row, col, _) = frames[self.anim_frame.min(frames.len() - 1)];
        frame_rect(col, row, HEAD_CELL)
    }

    pub(super) fn head_anim_frames_len(&self) -> usize {
        self.anim.spec().0.len()
    }

    /// Returns `Some(true)` if `at` hits the head collider, `Some(false)` if a body ball.
    pub(super) fn hit_test(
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

    pub(super) fn stun(&mut self, duration: f32, fb: &mut PlayerFeedback) {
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

    pub(super) fn die(&mut self, fb: &mut PlayerFeedback) {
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

    pub(super) fn start_spitting(&mut self) {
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

    pub(super) fn quick_spit(&mut self) {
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

    pub(super) fn set_current_angle(&mut self, dt: f32) {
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

    pub(super) fn step_angle_toward_target(&mut self, dt: f32) {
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
pub(super) fn boss_ground_setup(grid: &TerrainGrid, pos: Vec2) -> (f32, usize) {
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
pub(super) fn ground_height_in_front(grid: &TerrainGrid, x: f32, highest_point: f32) -> f32 {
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
pub(in crate::bosses) fn spawn_giant_boss_worm(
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
        coop_scaled: false,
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
