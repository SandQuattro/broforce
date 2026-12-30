//! `AlienWormFacehuggerLauncher` (`DoodadType::AlienGiantSandWorm = 44`,
//! variations `1` and `2`): Brood Worms that erupt from underground, wiggle
//! their segmented necks, and launch leaping facehuggers at the hero.
//!
//! - Variation `1` (`alienSandWormFacehuggerSpitter`): activates ahead of the
//!   hero (`activationOffset = (0, -48)`, `activationScreenOffset = -64`) with
//!   vertically flipped sprites (`h = -32`) so it faces left upright.
//! - Variation `2` (`alienSandWormFacehuggerSpitterBehind`): activates once the
//!   hero passes 250 px beyond it (`activationOffset = (250, -32)`,
//!   `activationScreenOffset = -32`) with unflipped sprites (`h = +32`) so it
//!   ambushes from behind facing right upright.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use super::InteractiveSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    BlindPulse, DoodadSprites, HeroPlace, Mook, MookCorpse, MookExtra, MookKind, feet_of,
    frame_rect, spawn_mook_with_vel, unit_in_reach,
};
use crate::face_hugger::Leap;
use crate::flame_worm::{CRUSH_DAMAGE, FRAME, Z_WORM, enemy_step, strike_all};
use crate::hanging::{cell_of, chance};
use crate::parallax::{ParallaxCamera, TILE};
use crate::pathing::Cell;
use crate::player::bros::damage_single_cell;
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Grenade, PlayerFeedback, StrikeBox, end_shot, units_of,
};
use crate::scenes::Role;
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx};

/// Exact prefab constants from `alienSandWormFacehuggerSpitter` and
/// `alienSandWormFacehuggerSpitterBehind`.
pub const BROOD_WORM_HEALTH: i32 = 15;
const RISE_SPEED: f32 = 200.0;
const GAP: f32 = 6.0;
const DEFAULT_NECK: usize = 8;
const WORM_BALLS: usize = 55;
const HEIGHT_ABOVE_GROUND: f32 = 24.0;
const DEPTH: f32 = -64.0;
const DELAY: f32 = 0.2;

const FRONT_ACTIVATION_OFFSET: Vec2 = Vec2::new(0.0, -48.0);
const BEHIND_ACTIVATION_OFFSET: Vec2 = Vec2::new(250.0, -32.0);
const FRONT_SCREEN_OFFSET: f32 = -64.0;
const BEHIND_SCREEN_OFFSET: f32 = -32.0;

/// `damageGroundRadius = 11`, `damageGroundAheadDistance = 17`.
const DIG_RADIUS: f32 = 11.0;
const DIG_AHEAD: f32 = 17.0;
const DIG_DAMAGE: i32 = 10;
const CRUSH_REACH: f32 = DIG_RADIUS * 0.5;
const SHAKE_TIME: f32 = 0.1;
const SHAKE: f32 = 0.18;

/// Sprite & collider geometry from `alienSandWormFacehuggerSpitter`.
const HEAD_CELL: f32 = 32.0;
const BODY_SIZE: f32 = 24.0;
const HEAD_OFFSET: Vec2 = Vec2::new(10.0, 2.0);
const HEAD_BOX_CENTER: Vec2 = Vec2::new(4.0, 0.0);
const HEAD_BOX_HALF: Vec2 = Vec2::new(12.0, 10.0);
const BODY_BOX_HALF: Vec2 = Vec2::new(8.0, 9.0);
const SWALLOW_REACH: f32 = 14.0;

/// `AlienMinibossSandWorm` wiggle / aiming / firing parameters.
const MAX_WIGGLE_ANGLE: f32 = 120.0;
const MIN_WIGGLE_ANGLE: f32 = 45.0;
const MAX_WIGGLE_SPEED: f32 = 7.0;
const MIN_WIGGLE_SPEED: f32 = 2.0;
const MAX_ROT_SPEED: f32 = 140.0;
const MIN_ROT_SPEED: f32 = 60.0;
const AIM_BY_DIST_SQRT: f32 = -0.2;
const AIM_BY_X_SQRT: f32 = -3.5;

const FIRST_FIRE_DELAY: f32 = 3.0;
const FIRE_RATE: f32 = 2.0;
const BASE_FIRE_SPEED: f32 = 75.0;
const FIRE_SPEED_PER_X: f32 = 1.15;
const MAX_RANGE: f32 = 250.0;
const THROAT_BULGE_SPEED: f32 = 1.5;

const BITE_DAMAGE: i32 = 30;
const BITE_FORCE: f32 = 150.0;
const BITE_AT: f32 = 30.0;

const HEAD_STUN_DAMAGE: i32 = 8;
const DEATH_DELAY: f32 = 0.66;
const NECK_RUPTURES: usize = 20;
const HANG_TIME: f32 = 1.7;
const DEATH_JUMP: f32 = 90.0;
const GRAVITY: f32 = 700.0;

/// Green alien blood color (`BloodColor.Green`).
const ALIEN_BLOOD: MookKind = MookKind::AlienFaceHugger;

/// Top-down pixel rects inside `alien_Wurm_Facehugger_sheet` (`128x128`).
const RECT_BALL: Rect = Rect {
    min: Vec2::new(0.0, 32.0),
    max: Vec2::new(24.0, 56.0),
};
const RECT_SHELL: Rect = Rect {
    min: Vec2::new(25.0, 32.0),
    max: Vec2::new(49.0, 56.0),
};
const RECT_BUM: Rect = Rect {
    min: Vec2::new(0.0, 56.0),
    max: Vec2::new(24.0, 80.0),
};

/// Animations on `alien_Wurm_Facehugger_face_anim` (`512x128`, 32x32 cells).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Clip {
    Idle,
    Bite,
    Spit,
    Dead,
    Swallow,
}

impl Clip {
    /// `(row, first_col, frame_count, loop_clip, first_frame_times)`.
    fn spec(self) -> (usize, usize, usize, bool, &'static [f32]) {
        match self {
            Self::Idle => (1, 0, 1, false, &[]),
            Self::Bite => (1, 0, 7, true, &[]),
            Self::Spit => (0, 0, 10, false, &[0.045, 0.045, 0.045]),
            Self::Dead => (1, 10, 2, false, &[0.045, 0.045]),
            Self::Swallow => (2, 0, 4, false, &[0.045; 4]),
        }
    }
}

struct Meal {
    class: &'static str,
    damage: i32,
    range: f32,
    life: f32,
}

struct Blow {
    at: Vec2,
    damage: i32,
    force: Vec2,
    is_head: bool,
}

#[derive(Component)]
pub struct BroodWorm {
    hp: i32,
    max_hp: i32,
    behind: bool,
    enabled: bool,
    x: f32,
    y: f32,
    start_y: f32,
    top: f32,
    neck_balls: usize,
    delay: f32,
    is_awake: bool,
    dig: f32,
    shake: f32,
    mood: f32,
    sway: f32,
    sway_speed: f32,
    phase: f32,
    angle: f32,
    turn: f32,
    fire_delay: f32,
    fire_counter: f32,
    current_fire_speed: f32,
    clip: Clip,
    clip_time: f32,
    spits: bool,
    spits_count: u32,
    bites: bool,
    bite_delay: f32,
    bulge: f32,
    swells: bool,
    stun_damage: i32,
    pain: f32,
    blind_time: f32,
    gore: f32,
    gush: f32,
    meal: Option<Meal>,
    death_delay: f32,
    rot: f32,
    ruptured: usize,
    hang: f32,
    fall: f32,
    is_headless: bool,
    /// Head (`[0]`) followed by `WORM_BALLS` body parts (`[1..=55]`).
    parts: Vec<Entity>,
}

#[derive(Component)]
pub struct BroodWormPart;

fn ease(from: f32, to: f32, step: f32) -> f32 {
    from + (to - from) * step.min(1.0)
}

fn local((at, angle): (Vec2, f32), offset: Vec2) -> Vec2 {
    at + Vec2::from_angle(angle).rotate(offset)
}

fn is_alien_kind(kind: MookKind) -> bool {
    matches!(
        kind,
        MookKind::AlienFaceHugger
            | MookKind::AlienXenomorph
            | MookKind::AlienBrute
            | MookKind::AlienMelter
            | MookKind::AlienMosquito
    )
}

/// Raycast down from `pos + (0, 32)` up to `100 px` matching
/// `AlienMinibossSandWorm.Start`.
fn find_ground_below(grid: &TerrainGrid, pos: Vec2) -> Option<f32> {
    let col = ((pos.x + TILE * 0.5) / TILE).floor() as i32;
    let start_y = pos.y + 32.0;
    let end_y = start_y - 100.0;
    let top_row = ((start_y + TILE * 0.5) / TILE).floor() as i32;
    let bot_row = ((end_y + TILE * 0.5) / TILE).floor() as i32;
    for row in (bot_row..=top_row).rev() {
        if grid.is_solid(col, row) {
            let block_top = row as f32 * TILE + TILE * 0.5;
            if block_top <= start_y && block_top >= end_y {
                return Some(block_top);
            }
        }
    }
    None
}

impl BroodWorm {
    fn new(grid: &TerrainGrid, pos: Vec2, behind: bool) -> Self {
        let (top, neck_balls) = match find_ground_below(grid, pos) {
            Some(ground_y) => (ground_y + HEIGHT_ABOVE_GROUND, DEFAULT_NECK),
            None => (pos.y + HEIGHT_ABOVE_GROUND, DEFAULT_NECK + 3),
        };
        let start_y = top - HEIGHT_ABOVE_GROUND;
        Self {
            hp: BROOD_WORM_HEALTH,
            max_hp: BROOD_WORM_HEALTH,
            behind,
            enabled: true,
            x: pos.x,
            y: DEPTH,
            start_y,
            top,
            neck_balls,
            delay: DELAY,
            is_awake: false,
            dig: 0.0,
            shake: 0.0,
            mood: 0.0,
            sway: 4.0,
            sway_speed: 12.0,
            phase: TAU,
            angle: 0.0,
            turn: 1.0,
            fire_delay: FIRST_FIRE_DELAY,
            fire_counter: 0.0,
            current_fire_speed: BASE_FIRE_SPEED,
            clip: Clip::Idle,
            clip_time: 0.0,
            spits: false,
            spits_count: 0,
            bites: false,
            bite_delay: 0.0,
            bulge: 0.0,
            swells: false,
            stun_damage: 0,
            pain: 0.0,
            blind_time: 0.0,
            gore: 0.0,
            gush: 0.0,
            meal: None,
            death_delay: DEATH_DELAY,
            rot: 0.0,
            ruptured: 0,
            hang: HANG_TIME,
            fall: DEATH_JUMP,
            is_headless: false,
            parts: Vec::with_capacity(WORM_BALLS + 1),
        }
    }

    /// World-space `(joint_pos, angle_rad)` for the head (`[0]`) and all 55
    /// body segments (`[1..=55]`).
    pub fn pose(&self) -> [(Vec2, f32); WORM_BALLS + 1] {
        let mut pose = [(Vec2::ZERO, FRAC_PI_2); WORM_BALLS + 1];
        for (ball, place) in pose[1..].iter_mut().enumerate() {
            place.0 = Vec2::new(self.x, self.y - GAP * ball as f32);
        }
        let neck = self.neck_balls.min(WORM_BALLS - 1);
        if self.y >= self.top - 64.0 || self.hp <= 0 {
            let bend = |ball: usize| {
                let sway = (self.phase + ball as f32).sin() * self.sway;
                ((self.angle + sway) / neck as f32).to_radians()
            };
            let (mut at, mut angle) = pose[neck + 1];
            for ball in (1..=neck).rev() {
                at += Vec2::from_angle(angle) * GAP;
                angle += bend(ball);
                pose[ball] = (at, angle);
            }
            pose[0] = (at, angle + bend(0));
        } else {
            pose[0].0 = pose[1].0;
        }
        pose
    }

    fn y_sign(&self) -> f32 {
        if self.behind { -1.0 } else { 1.0 }
    }

    fn head_offset(&self) -> Vec2 {
        Vec2::new(HEAD_OFFSET.x, HEAD_OFFSET.y * self.y_sign())
    }

    fn muzzle_offset(&self) -> Vec2 {
        // `AlienWormFacehuggerLauncher.FireProjectile`:
        // `headTransform.position + right * 14 - up * -10` => `+ right * 14 + up * 10`
        Vec2::new(14.0, 10.0 * self.y_sign())
    }

    fn throat_offset(&self) -> Vec2 {
        Vec2::new(15.2, if self.behind { -1.6 } else { 1.1 })
    }

    fn activation_point(&self) -> Vec2 {
        let off = if self.behind {
            BEHIND_ACTIVATION_OFFSET
        } else {
            FRONT_ACTIVATION_OFFSET
        };
        Vec2::new(self.x + off.x, self.start_y + off.y)
    }

    fn screen_offset(&self) -> f32 {
        if self.behind {
            BEHIND_SCREEN_OFFSET
        } else {
            FRONT_SCREEN_OFFSET
        }
    }

    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }

    /// `AlienMinibossSandWorm.Activate`.
    pub fn activate(&mut self, sfx: &mut Option<ResMut<Messages<Sfx>>>) {
        self.enabled = true;
        if !self.is_awake {
            self.is_awake = true;
            emit_sfx(sfx, Sfx::WormGreet);
            self.play(Clip::Bite);
        }
    }

    /// `AlienMinibossSandWorm.Deactivate`.
    #[allow(dead_code)]
    pub fn deactivate(&mut self) {
        self.enabled = false;
        self.is_awake = false;
        self.y = DEPTH;
    }

    pub fn blind(&mut self, seconds: f32) {
        self.blind_time = self.blind_time.max(seconds);
    }

    #[cfg(test)]
    pub fn hp(&self) -> i32 {
        self.hp
    }

    #[cfg(test)]
    pub fn is_awake(&self) -> bool {
        self.is_awake
    }

    #[cfg(test)]
    pub fn is_behind(&self) -> bool {
        self.behind
    }

    #[cfg(test)]
    pub fn is_stunned(&self) -> bool {
        self.mood < 0.0
    }

    #[cfg(test)]
    pub fn spits_count(&self) -> u32 {
        self.spits_count
    }

    #[cfg(test)]
    pub fn head_pos(&self) -> Vec2 {
        self.pose()[0].0
    }

    #[cfg(test)]
    pub fn y(&self) -> f32 {
        self.y
    }

    #[cfg(test)]
    pub fn top(&self) -> f32 {
        self.top
    }

    fn play(&mut self, clip: Clip) {
        (self.clip, self.clip_time) = (clip, 0.0);
    }

    fn frame(&self) -> Option<usize> {
        let (_, _, count, looping, times) = self.clip.spec();
        let mut t = self.clip_time;
        for (i, &step) in times.iter().enumerate() {
            if t < step {
                return Some(i);
            }
            t -= step;
        }
        let idx = times.len().saturating_add((t / FRAME) as usize);
        if looping {
            Some(idx % count.max(1))
        } else {
            Some(idx).filter(|&i| i < count)
        }
    }

    fn head_cell(&self) -> (usize, usize) {
        let (row, first, count, _, _) = self.clip.spec();
        let last = count.saturating_sub(1);
        let f = self.frame().map_or(last, |i| i.min(last));
        (first + f, row)
    }

    fn wiggle(&mut self, dt: f32) {
        self.mood += dt;
        if self.hp < self.max_hp {
            self.turn = ease(self.turn, MAX_ROT_SPEED * 1.5, 5.0 * dt);
        } else if self.mood >= 1.25 {
            self.turn = ease(self.turn, MIN_ROT_SPEED, 3.0 * dt);
        } else if self.mood >= 0.5 {
            self.turn = ease(self.turn, MAX_ROT_SPEED, 2.0 * dt);
        }
        let (sway, speed, step) = if self.mood < 1.0 {
            (MAX_WIGGLE_ANGLE, MAX_WIGGLE_SPEED, 4.0 * dt)
        } else {
            (MIN_WIGGLE_ANGLE, MIN_WIGGLE_SPEED, 2.0 * dt)
        };
        self.sway = ease(self.sway, sway, step);
        self.sway_speed = ease(self.sway_speed, speed, step);
        self.phase += self.sway_speed * dt;
    }

    fn droop(&self) -> f32 {
        self.phase.sin() * self.sway * 0.33
    }

    fn turn_to(&mut self, mut goal: f32, dt: f32, elapsed: f32) {
        if self.blind_time > 0.0 {
            goal += elapsed.sin() * 90.0;
        }
        if goal > self.angle {
            self.angle = (self.angle + self.turn * dt).min(goal);
        } else if goal < self.angle {
            self.angle = (self.angle - self.turn * dt).max(goal);
        }
    }

    fn hunt(&mut self, head: Vec2, hero: Vec2, dt: f32, elapsed: f32) {
        let from_neck = hero - Vec2::new(self.x, self.top - 24.0);
        let mut diff = hero - head;
        if diff.x.signum() != from_neck.x.signum() {
            diff.x = from_neck.x;
        }
        let dist = diff.length();
        let mut goal = (-diff.x).atan2(diff.y).to_degrees();
        if goal > 180.0 {
            goal -= 360.0;
        }
        if goal < -180.0 {
            goal += 360.0;
        }
        let adjust = AIM_BY_DIST_SQRT * dist.sqrt() + AIM_BY_X_SQRT * diff.x.abs().sqrt();
        let share = (from_neck.x.abs() / 64.0).clamp(0.0, 1.0);
        goal += adjust * (-diff.x.signum()) * share * share;
        self.current_fire_speed = BASE_FIRE_SPEED + diff.x.abs() * FIRE_SPEED_PER_X;
        self.turn_to(goal, dt, elapsed);

        if self.fire_delay < 0.0
            && self.meal.is_none()
            && (goal - self.angle).abs() < 5.0
            && dist < MAX_RANGE
        {
            self.fire_counter -= dt;
            if self.fire_counter <= 0.0 {
                self.fire_counter += FIRE_RATE;
                self.swells = true;
                self.bulge = 0.0;
            }
        }
    }

    fn advance_bulge(&mut self, dt: f32) {
        if !self.swells {
            return;
        }
        let was_below = self.bulge < 0.8;
        self.bulge += THROAT_BULGE_SPEED * dt;
        if was_below && self.bulge >= 0.8 {
            self.play(Clip::Spit);
            self.spits = true;
        }
        if self.bulge >= 1.1 {
            self.swells = false;
        }
    }

    fn swelling(&self, part: usize) -> f32 {
        if part == 0 || !self.swells {
            return 0.0;
        }
        let place = (WORM_BALLS - part) as f32 / WORM_BALLS as f32;
        (1.0 - (self.bulge - place).abs() * 13.0).max(0.0)
    }

    fn touch(&self, pose: &[(Vec2, f32)], at: Vec2, reach: f32) -> Option<bool> {
        let is_in = |(joint, angle): (Vec2, f32), center: Vec2, half: Vec2| {
            let rel = Vec2::from_angle(-angle).rotate(at - joint);
            (rel - center).abs().cmple(half + reach).all()
        };
        if !self.is_headless && is_in(pose[0], HEAD_BOX_CENTER, HEAD_BOX_HALF) {
            return Some(true);
        }
        pose[1..=self.neck_balls.min(WORM_BALLS)]
            .iter()
            .any(|&p| is_in(p, Vec2::ZERO, BODY_BOX_HALF))
            .then_some(false)
    }

    fn stun(&mut self, fb: &mut PlayerFeedback, seconds: f32) {
        self.mood = -seconds - 0.5;
        self.gore = seconds * 0.5 + 0.05;
        self.fire_delay = seconds;
        emit_sfx(&mut fb.sfx, Sfx::WormPanic);
    }

    fn take(&mut self, fb: &mut PlayerFeedback, blow: Blow) {
        if self.hp <= 0 {
            return;
        }
        self.hp = (self.hp - blow.damage).max(0);
        self.pain = FRAME;
        if blow.is_head {
            self.stun_damage += blow.damage;
            if self.stun_damage >= HEAD_STUN_DAMAGE {
                self.stun_damage = 0;
                self.stun(fb, 0.5);
            }
        }
        let vel = blow.force * -0.2;
        let count = (5 + blow.damage / 2).min(60) as u8;
        bleed_slime(fb, blow.at, count, 80.0, vel);
        emit_vfx(
            &mut fb.vfx,
            VfxEvent::BloodGush {
                kind: ALIEN_BLOOD,
                pos: blow.at,
                vel,
                is_wound: false,
            },
        );
        if self.hp == 0 {
            self.mood = -200.0;
            self.gore = 30.0;
            self.spits = false;
            self.bites = false;
            self.swells = false;
            emit_sfx(&mut fb.sfx, Sfx::WormDeath);
        }
    }
}

fn bleed_slime(fb: &mut PlayerFeedback, pos: Vec2, count: u8, force: f32, vel: Vec2) {
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::Blood {
            kind: ALIEN_BLOOD,
            pos,
            count,
            force,
            vel,
        },
    );
}

fn dig_brood(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, at: Vec2) {
    let cells = |v: f32| cell_of(v - DIG_RADIUS).max(0)..=cell_of(v + DIG_RADIUS);
    for row in cells(at.y) {
        for col in cells(at.x) {
            let block = Vec2::new(col as f32, row as f32) * TILE;
            if block.distance(at) <= DIG_RADIUS && grid.is_solid(col, row) {
                damage_single_cell(grid, fb, col as usize, row as usize, block, DIG_DAMAGE);
            }
        }
    }
}

/// Spawns a buried Brood Worm (`var 1` front or `var 2` behind) with
/// `Role(cell)` so `ExecuteFunction("Activate")` can force-awaken it.
pub(super) fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    cell: Cell,
    pos: Vec2,
    behind: bool,
    order: u32,
) -> Entity {
    let mut worm = BroodWorm::new(grid, pos, behind);
    let z_base = Z_WORM - 0.8 - (order as f32) * 0.08;
    let root = commands
        .spawn((Role(cell), Transform::default(), Visibility::default()))
        .id();
    for (part, &(at, angle)) in worm.pose().iter().enumerate() {
        // Shells (`part` even > 0) draw in front of balls (`part` odd), matching
        // `offz = 2` vs `offz = 3` in the Unity prefab.
        let is_ball = part % 2 == 1;
        let depth = match part {
            0 => 0.0,
            _ => 0.005 + 0.0005 * part as f32 + if is_ball { 0.035 } else { 0.0 },
        };
        let (image, rect, size) = match part {
            0 => (
                sprites.brood_worm_head.clone(),
                frame_rect(0, 1, HEAD_CELL),
                Vec2::splat(HEAD_CELL),
            ),
            WORM_BALLS => (
                sprites.brood_worm_body.clone(),
                RECT_BUM,
                Vec2::splat(BODY_SIZE),
            ),
            _ if is_ball => (
                sprites.brood_worm_body.clone(),
                RECT_BALL,
                Vec2::splat(BODY_SIZE),
            ),
            _ => (
                sprites.brood_worm_body.clone(),
                RECT_SHELL,
                Vec2::splat(BODY_SIZE),
            ),
        };
        let sprite = Sprite {
            image,
            rect: Some(rect),
            custom_size: Some(size),
            flip_y: !behind,
            ..default()
        };
        let tf = Transform::from_translation(at.extend(z_base - depth))
            .with_rotation(Quat::from_rotation_z(angle));
        let id = commands
            .spawn((BroodWormPart, sprite, tf, ChildOf(root)))
            .id();
        worm.parts.push(id);
    }
    commands.entity(root).insert(worm);
    root
}

/// `AlienWormFacehuggerLauncher.Update` & `AlienMinibossSandWorm.RunWormActivated`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_brood_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut worms: Query<(Entity, &mut BroodWorm)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut bodies: Query<(&mut MookCorpse, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let elapsed = time.elapsed_secs();
    let sprites = sprites.as_deref();
    let hero = hero.feet();

    for (entity, mut worm) in &mut worms {
        if !worm.enabled {
            continue;
        }
        if !worm.is_awake {
            let place = worm.activation_point();
            let off = worm.screen_offset();
            let is_in_sight = cameras.single().ok().is_none_or(|cam| {
                let away = (place - cam.translation.truncate()).abs();
                let limit = (view_half(cam) + Vec2::splat(off)).max(Vec2::ZERO);
                away.cmple(limit).all()
            });
            if is_in_sight {
                worm.delay -= dt;
            }
            if worm.delay > 0.0 {
                continue;
            }
            worm.activate(&mut fb.sfx);
        }

        worm.clip_time += dt;
        worm.pain = (worm.pain - dt).max(0.0);
        worm.fire_delay -= dt;
        worm.bite_delay -= dt;
        if worm.hp > 0 && worm.blind_time > 0.0 {
            worm.blind_time = (worm.blind_time - dt).max(0.0);
        }

        let mouth = worm.pose()[0];
        let ahead = Vec2::from_angle(mouth.1);

        if worm.y < worm.top && worm.hp > 0 {
            worm.y = (worm.y + RISE_SPEED * dt).min(worm.top);
            if worm.y == worm.top {
                worm.play(Clip::Idle);
            }
            if worm.y >= worm.top - 64.0 {
                worm.phase += worm.sway_speed * dt;
                worm.turn_to(0.0, dt, elapsed);
            }
            worm.dig += dt;
            if worm.dig > FRAME {
                worm.dig -= FRAME;
                let at = worm.pose()[0].0 + ahead * DIG_AHEAD;
                dig_brood(&mut grid, &mut fb, at);
                strike_all(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites,
                    &mut mooks,
                    hero,
                    (CRUSH_DAMAGE, Vec2::new(0.0, 100.0)),
                    |kind, feet| {
                        unit_in_reach(at, Vec2::splat(CRUSH_REACH), feet, kind.unit_size())
                    },
                );
            }
            worm.shake += dt;
            if worm.shake > SHAKE_TIME {
                worm.shake -= SHAKE_TIME;
                if let Some(shake) = fb.shake.as_deref_mut() {
                    shake.trauma = shake.trauma.max(SHAKE);
                }
            }
            continue;
        }

        worm.wiggle(dt);

        if worm.gore > 0.0 && worm.y > -50.0 && !worm.is_headless {
            worm.gore -= dt;
            worm.gush += dt;
            if worm.gush >= 0.045 {
                worm.gush -= 0.045;
                let at = mouth.0 + ahead * 16.0;
                bleed_slime(&mut fb, at, 12, 90.0, ahead * 210.0);
            }
        }

        if worm.hp <= 0 {
            if worm.death_delay > 0.0 {
                worm.death_delay -= dt;
                if worm.death_delay <= 0.0 && !worm.is_headless {
                    worm.play(Clip::Dead);
                }
            } else {
                worm.rot += dt;
                if worm.rot > 0.1 {
                    worm.rot -= 0.066 - chance(elapsed) * 0.045;
                    if worm.ruptured < NECK_RUPTURES.min(WORM_BALLS) {
                        worm.ruptured += 1;
                        let at = worm.pose()[worm.ruptured].0;
                        emit_sfx(&mut fb.sfx, Sfx::WormCrack);
                        bleed_slime(&mut fb, at, 24, 120.0, Vec2::ZERO);
                    }
                }
            }
            if worm.hang < 1.0 {
                worm.sway = ease(worm.sway, worm.sway * worm.hang, 16.0 * dt).max(0.0);
            }
            let goal = worm.droop();
            worm.turn_to(goal, dt, elapsed);
            worm.hang -= dt;
            if worm.hang <= 0.0 {
                worm.fall -= GRAVITY * dt;
                worm.y += worm.fall * dt;
            }
            if worm.y < DEPTH - 64.0 {
                commands.entity(entity).try_despawn();
            }
            continue;
        }

        if worm.meal.is_none() {
            worm.advance_bulge(dt);
            if worm.spits && worm.frame().is_some_and(|f| f >= 6) {
                worm.spits = false;
                worm.spits_count += 1;
                let at = local(mouth, worm.muzzle_offset());
                let rand_x = 0.85 + chance(elapsed + worm.x + worm.spits_count as f32) * 0.3;
                let vel = Vec2::new(
                    ahead.x * worm.current_fire_speed * rand_x,
                    ahead.y * worm.current_fire_speed,
                );
                if let Some(sprites) = sprites {
                    let hugger = spawn_mook_with_vel(
                        &mut commands,
                        sprites,
                        at,
                        vel,
                        MookKind::AlienFaceHugger,
                        false,
                        false,
                    );
                    commands.entity(hugger).insert(Leap::launched());
                    if worm.blind_time > 0.0 {
                        commands
                            .entity(hugger)
                            .entry::<MookExtra>()
                            .and_modify(|mut ex| ex.blind = ex.blind.max(5.0));
                    }
                }
                bleed_slime(
                    &mut fb,
                    at,
                    24,
                    120.0,
                    ahead * worm.current_fire_speed * 0.7,
                );
                emit_sfx(&mut fb.sfx, Sfx::WormSpit);
            }

            let teeth = mouth.0 + ahead * BITE_AT;
            let is_near = |kind: MookKind, feet: Vec2, reach: f32| {
                let mid = feet + Vec2::new(0.0, kind.unit_size().y * 0.5);
                !is_alien_kind(kind) && mid.distance(teeth) <= reach
            };
            if worm.bites && worm.frame().is_some_and(|f| f >= 6) {
                worm.bites = false;
                let blow = (BITE_DAMAGE, ahead * BITE_FORCE);
                strike_all(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites,
                    &mut mooks,
                    hero,
                    blow,
                    |kind, feet| is_near(kind, feet, 20.0),
                );
                for (mut body, tf) in &mut bodies {
                    if is_near(body.kind, body.feet(tf), 20.0) {
                        body.hp -= BITE_DAMAGE;
                        body.blow = blow.1;
                    }
                }
            }
            if !worm.bites && worm.bite_delay <= 0.0 {
                let hero_unit = hero.map(|feet| (MookKind::Regular, feet));
                let mook_units = mooks
                    .iter()
                    .map(|(_, _, ex, tf)| (ex.kind, feet_of(tf, ex.kind.frame_dims().2)));
                let body_units = bodies.iter().map(|(body, tf)| (body.kind, body.feet(tf)));
                if hero_unit
                    .into_iter()
                    .chain(mook_units)
                    .chain(body_units)
                    .any(|(kind, feet)| is_near(kind, feet, 30.0))
                {
                    worm.bite_delay = 2.0;
                    worm.bites = true;
                    worm.play(Clip::Bite);
                }
            }
        }

        if worm.mood < 0.0 {
            let goal = worm.droop();
            worm.turn_to(goal, dt, elapsed);
        } else if let Some(hero_feet) = hero {
            worm.hunt(mouth.0, hero_feet, dt, elapsed);
        }
    }
}

/// Bullet / explosion / melee / grenade-swallow / flashbang handling for Brood Worms.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn strike_brood_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut seen_booms: Local<MessageCursor<Explosion>>,
    mut seen_blinds: Local<MessageCursor<BlindPulse>>,
    blinds: Option<Res<Messages<BlindPulse>>>,
    mut worms: Query<(Entity, &mut BroodWorm)>,
    shots: Query<(Entity, &Bullet, &Transform, Option<&StrikeBox>)>,
    grenades: Query<(Entity, &Grenade, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let blasts: Vec<Explosion> = fb
        .booms
        .as_deref()
        .map_or(vec![], |b| seen_booms.read(b).copied().collect());
    let blind_pulses: Vec<BlindPulse> = blinds
        .as_deref()
        .map_or(vec![], |b| seen_blinds.read(b).copied().collect());

    for (target, mut worm) in &mut worms {
        if !worm.is_awake {
            continue;
        }
        let pose = worm.pose();
        let throat = local(pose[0], worm.throat_offset());
        let is_eaten = |tf: &Transform| tf.translation.truncate().distance(throat) < SWALLOW_REACH;
        let can_eat = worm.meal.is_none() && worm.hp > 0;
        let mut meal = None;
        let mut blow = None;

        for pulse in &blind_pulses {
            if worm.touch(&pose, pulse.pos, pulse.reach).is_some() {
                worm.blind(5.0);
            }
        }

        for (entity, shot, tf, strike) in &shots {
            let at = tf.translation.truncate();
            let is_satchel = shot.def.class.starts_with("SachelPack");
            if is_satchel && can_eat && is_eaten(tf) {
                meal = Some((
                    entity,
                    Meal {
                        class: shot.def.class,
                        damage: shot.def.damage,
                        range: shot.def.explode_range,
                        life: shot.life,
                    },
                ));
                continue;
            }
            let reach = strike.map_or(0.0, |s| s.half.min_element());
            let Some(is_head) = worm.touch(&pose, at, reach) else {
                continue;
            };
            blow.get_or_insert(Blow {
                at,
                damage: shot.def.damage.max(1),
                force: strike.map_or(shot.vel, |s| s.force),
                is_head,
            });
            if let Some(strike) = strike {
                if let Some(strikes) = fb.strikes.as_deref_mut() {
                    strikes.hits.push(strike.hit(target, at, worm.hp));
                }
            } else {
                let (sfx, vfx) = (&mut fb.sfx, &mut fb.vfx);
                end_shot(&mut commands, sfx, vfx, entity, shot, at);
            }
        }

        for blast in &blasts {
            if let Some(is_head) = worm.touch(&pose, blast.pos, blast.radius) {
                blow.get_or_insert(Blow {
                    at: blast.pos,
                    damage: blast.damage,
                    force: Vec2::ZERO,
                    is_head,
                });
            }
        }

        if let Some(blow) = blow {
            worm.take(&mut fb, blow);
        }

        for (entity, grenade, tf) in &grenades {
            if grenade.def.class != "GrenadeAirstrike" && can_eat && is_eaten(tf) {
                meal = Some((
                    entity,
                    Meal {
                        class: grenade.def.class,
                        damage: grenade.def.damage,
                        range: grenade.def.range,
                        life: grenade.life,
                    },
                ));
            }
        }

        if let Some((entity, food)) = meal {
            commands.entity(entity).try_despawn();
            worm.meal = Some(food);
            worm.play(Clip::Swallow);
            worm.swells = false;
            worm.spits = false;
            worm.bites = false;
        }

        let Some(meal) = &mut worm.meal else {
            continue;
        };
        meal.life -= dt;
        if meal.life > 0.0 {
            continue;
        }
        let Some(meal) = worm.meal.take() else {
            continue;
        };

        let at = pose[0].0;
        worm.play(Clip::Idle);
        let damage = match meal.class {
            "FlashBang" => {
                worm.stun(&mut fb, 2.0);
                worm.blind(5.0);
                emit_vfx(&mut fb.vfx, VfxEvent::FlashBangPuff { pos: at });
                continue;
            }
            "SachelPack" => {
                worm.stun(&mut fb, 0.5);
                meal.damage * 3
            }
            "GrenadePrimaryFire" => {
                worm.stun(&mut fb, 0.3);
                meal.damage * 3
            }
            _ => worm.hp,
        };
        let was_alive = worm.hp > 0;
        worm.take(
            &mut fb,
            Blow {
                at,
                damage,
                force: Vec2::ZERO,
                is_head: false,
            },
        );
        if was_alive && worm.hp == 0 {
            worm.is_headless = true;
            worm.death_delay = 0.0;
        }
        if let Some(booms) = fb.booms.as_deref_mut() {
            booms.write(Explosion {
                pos: at,
                radius: meal.range,
                damage: meal.damage,
                units: units_of(meal.class, meal.range, 0.0),
                ..default()
            });
        }
    }
}

/// Syncs head and body segment sprites to the worm's articulated pose.
pub fn draw_brood_worms(
    mut commands: Commands,
    sprites: Option<Res<InteractiveSprites>>,
    worms: Query<&BroodWorm>,
    mut parts: Query<(&mut Transform, &mut Sprite), With<BroodWormPart>>,
) {
    let Some(sprites) = sprites else {
        return;
    };
    for worm in &worms {
        let pose = worm.pose();
        for (part, &entity) in worm.parts.iter().enumerate() {
            let Ok((mut tf, mut sprite)) = parts.get_mut(entity) else {
                continue;
            };
            if part == 0 && worm.is_headless {
                commands.entity(entity).try_despawn();
                continue;
            }
            let (mut at, angle) = pose[part];
            if part == 0 {
                at = local(pose[0], worm.head_offset());
                let (col, row) = worm.head_cell();
                sprite.rect = Some(frame_rect(col, row, HEAD_CELL));
            } else {
                let is_ruptured = part <= worm.ruptured;
                sprite.image = if is_ruptured {
                    sprites.brood_worm_destroyed.clone()
                } else {
                    sprites.brood_worm_body.clone()
                };
                let height = BODY_SIZE * (1.0 + 0.33 * worm.swelling(part));
                sprite.custom_size = Some(Vec2::new(BODY_SIZE, height));
            }
            sprite.color = if worm.pain > 0.0 {
                Color::srgb(1.0, 0.0, 0.0)
            } else {
                Color::WHITE
            };
            tf.translation.x = at.x;
            tf.translation.y = at.y;
            tf.rotation = Quat::from_rotation_z(angle);
        }
    }
}
