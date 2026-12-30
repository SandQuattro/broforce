//! `Boss/Boss_Tank` (`BossTank.cs`): GR666 / Swiss Army Tank boss of New Guinea
//! Mission 4 (`LevelBossTest` -> `level_ng_boss`).
//!
//! Ported 1-to-1 from `BossTank.cs`, `Boss.cs`, `BossPiece.cs`, `RocketSeeking.cs`,
//! and `RocketLaunch.cs`:
//! - 5 independently damageable `BossPiece` clusters: `left_side` (120 HP),
//!   `right_side` (120 HP), `center` (140 HP, immortal until both sides drop),
//!   `tread_left` (40 HP), and `tread_right` (40 HP).
//! - Total health bar ratio = `(left + right + center) / 380` (`GetHealthPercentage`).
//! - Patterns: `ComingDown` -> `Standing` (seeking rockets, mook hatches,
//!   upward airstrike rockets spawning falling bombardment shells) <-> `Flying`
//!   (28 stepped landing pads spaced 82 px apart, crushing terrain & units) ->
//!   `DropSides` (Phase 2 hovering core launching tumbling mooks) -> `Dying`
//!   (7 s explosion chain + 2 s upward camera pan -> `LevelFinish(Success)`).

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use super::{BossFightRes, BossIo, InteractiveSprites, Z_BOSS_BIG};
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{HeroPlace, Mook, MookExtra, MookKind, Z_ENEMY_BULLET, spawn_mook_with_vel};
use crate::enemies::EnemyRocket;
use crate::fireballs::{Mark, mark_fall};
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::player::{
    EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, UnitBlast,
    raycast_solid_terrain,
};
use crate::terrain::{
    CellDamageResult, TerrainDirty, TerrainGrid, TerrainHealth, crush_terrain_cell,
};
use crate::triggers::TriggerRuntime;
use crate::vfx::{CameraShake, VfxEvent, emit_vfx, next_unit};

pub const LEFT_SIDE_MAX_HP: i32 = 120;
pub const RIGHT_SIDE_MAX_HP: i32 = 120;
pub const CENTER_MAX_HP: i32 = 140;
pub const TREAD_MAX_HP: i32 = 40;
pub const TOTAL_BAR_HP: f32 = (LEFT_SIDE_MAX_HP + RIGHT_SIDE_MAX_HP + CENTER_MAX_HP) as f32;

/// `Boss_Tank` prefab overrides `BossTank.minYValue` from `200f` to `160f`.
const MIN_Y_VALUE: f32 = 160.0;
const HURT_FLASH_TIME: f32 = 0.0334;
const DAMAGED_RATIO: f32 = 0.667;
const LAND_POS_COUNT: usize = 28;
const LAND_POS_STEP: f32 = 82.0;
const GRAVITY: f32 = 800.0;

/// Exact frame sizes and centers relative to `Boss_Tank` root, extracted from
/// `/Applications/Broforce.app` by `scripts/extract_biome_assets.py`.
const CENTER_SIZE: Vec2 = Vec2::new(76.0, 106.0);
const CENTER_POS: Vec2 = Vec2::new(0.0, 58.0);
const LEFT_SIDE_SIZE: Vec2 = Vec2::new(73.0, 73.0);
const LEFT_SIDE_POS: Vec2 = Vec2::new(-27.5, 68.5);
const RIGHT_SIDE_SIZE: Vec2 = Vec2::new(73.0, 73.0);
const RIGHT_SIDE_POS: Vec2 = Vec2::new(27.5, 68.5);
const CANNON_SIZE: Vec2 = Vec2::new(70.0, 46.0);
const LEFT_CANNON_REST: Vec2 = Vec2::new(-4.0, 61.0);
const RIGHT_CANNON_REST: Vec2 = Vec2::new(4.0, 61.0);
const TREAD_LEFT_SIZE: Vec2 = Vec2::new(63.0, 41.0);
const TREAD_LEFT_OPEN: Vec2 = Vec2::new(-49.5, 18.5);
const TREAD_RIGHT_SIZE: Vec2 = Vec2::new(61.0, 39.0);
const TREAD_RIGHT_OPEN: Vec2 = Vec2::new(49.5, 18.5);
const TREAD_CLOSE_DELTA: f32 = 20.0;

const THRUSTER_LEFT_OFFSET: Vec2 = Vec2::new(-31.0, 17.2);
const THRUSTER_RIGHT_OFFSET: Vec2 = Vec2::new(30.0, 17.2);
const LEFT_SIDE_SMOKE_OFFSET: Vec2 = Vec2::new(-41.1, 71.5);
const RIGHT_SIDE_SMOKE_OFFSET: Vec2 = Vec2::new(40.5, 71.5);
const CENTER_SMOKE_OFFSET: Vec2 = Vec2::new(0.3, 69.9);
const MOOK_LAUNCH_OFFSET: Vec2 = Vec2::new(1.8, 86.9);

/// Red targeting line for `RocketBombardment` (`RocketBombardment.cs`).
const AIRSTRIKE_MARK: Mark = Mark {
    color: Color::srgba(0.82, 0.08, 0.05, 0.9),
    left: 1.0,
    fade: 3.0,
    follows: false,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossTankPattern {
    ComingDown,
    Standing,
    Flying,
    Dying,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CannonPose {
    Closed,
    Horizontal,
    Upward,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossTankPartKind {
    Center,
    LeftSide,
    RightSide,
    LeftCannon,
    RightCannon,
    TreadLeft,
    TreadRight,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct BossTankPart {
    pub owner: Entity,
    pub kind: BossTankPartKind,
    pub frame_w: f32,
    pub frame_h: f32,
}

/// Upward-flying `Rocket Launch Airstrike` (`RocketLaunch.cs`) that spawns a
/// downward `RocketBombardment` shell targeting the hero after `life` expires.
#[derive(Component, Debug, Clone)]
pub struct BossAirstrikeRocket {
    pub vel: Vec2,
    pub life: f32,
    pub smoke_tick: f32,
    pub offset_side: i32,
    pub offset_slot: i32,
}

#[derive(Debug, Clone, Copy)]
enum HitPart {
    LeftSide,
    RightSide,
    TreadLeft,
    TreadRight,
    Center,
}

/// Runtime state of `Boss/Boss_Tank` (GR666 / Swiss Army Tank).
#[derive(Component, Debug, Clone)]
pub struct BossTankBoss {
    pub pattern: BossTankPattern,
    pub pos: Vec2,
    pub vel: Vec2,
    pub start_pos: Vec2,
    pub target_pos: Vec2,
    pub ground_height: f32,
    pub settled: bool,
    pub shake_counter: f32,
    pub shake_x: f32,

    pub think_state: i32,
    pub think_counter: f32,

    pub left_hp: i32,
    pub right_hp: i32,
    pub center_hp: i32,
    pub tread_left_hp: i32,
    pub tread_right_hp: i32,
    pub center_immortal: bool,

    pub left_hurt: f32,
    pub right_hurt: f32,
    pub center_hurt: f32,
    pub tread_left_hurt: f32,
    pub tread_right_hurt: f32,

    pub drop_sides_pending: bool,
    pub has_sides: bool,
    pub no_sides_y_offset: f32,
    pub no_sides_yi: f32,

    pub rocket_fire_dir: i32,
    pub rocket_fire_counter: f32,
    pub rocket_fire_index: i32,
    pub airstrike_offset_side: i32,
    pub airstrike_offset_amount: i32,

    pub spawning_mooks: bool,
    pub spawn_mook_counter: f32,
    pub mook_spawn_index: i32,

    pub thruster_counter: f32,
    pub burn_counter: f32,
    pub flying_check_count: u8,

    pub x_pos_index: usize,
    pub current_land_idx: usize,
    pub min_land_idx: usize,

    pub exploding_time: f32,
    pub camera_exploding_time: f32,
    pub exploding_counter: f32,
    pub finished: bool,
    pub finished_counter: f32,
    pub victory_triggered: bool,

    // Smooth visual pose states matching `BossAnimationEngine` clips.
    pub treads_open: f32,
    pub left_cannon_open: f32,
    pub right_cannon_open: f32,
    pub left_cannon_up: f32,
    pub right_cannon_up: f32,
    pub left_recoil: f32,
    pub right_recoil: f32,
    left_cannon_pose: CannonPose,
    right_cannon_pose: CannonPose,
    treads_want_open: bool,

    pub rng: u32,
}

impl BossTankBoss {
    /// `BossTank.GetHealthPercentage`: `(center + left + right) / 380`.
    pub fn health_percentage(&self) -> f32 {
        let sum = self.center_hp.clamp(0, CENTER_MAX_HP)
            + self.left_hp.clamp(0, LEFT_SIDE_MAX_HP)
            + self.right_hp.clamp(0, RIGHT_SIDE_MAX_HP);
        (sum as f32 / TOTAL_BAR_HP).clamp(0.0, 1.0)
    }

    fn land_pos_x(&self, idx: usize) -> f32 {
        let clamped = idx.min(LAND_POS_COUNT - 1);
        self.start_pos.x + LAND_POS_STEP * clamped as f32
    }

    fn set_pattern(&mut self, next: BossTankPattern) {
        if next == BossTankPattern::Flying && self.pattern != BossTankPattern::Flying {
            self.treads_want_open = true;
            self.left_cannon_pose = CannonPose::Closed;
            self.right_cannon_pose = CannonPose::Closed;
        }
        if next == BossTankPattern::Standing && self.pattern != BossTankPattern::Standing {
            self.treads_want_open = false;
            self.shake_counter = 0.3;
        }
        self.pattern = next;
        self.think_state = -1;
        self.think_counter = 0.01;
    }

    fn drop_sides(&mut self) {
        if self.drop_sides_pending || !self.has_sides {
            return;
        }
        self.think_state = -1;
        self.drop_sides_pending = true;
        self.center_immortal = false;
        self.treads_want_open = true;
        self.left_cannon_pose = CannonPose::Closed;
        self.right_cannon_pose = CannonPose::Closed;
        self.set_pattern(BossTankPattern::Flying);
    }

    fn active_shells(&self) -> Vec<(HitPart, i32, Shell)> {
        if self.finished {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(5);
        let root = Vec2::new(self.pos.x + self.shake_x, self.pos.y);
        if self.has_sides {
            let tread_shift = (1.0 - self.treads_open) * TREAD_CLOSE_DELTA;
            if self.left_hp > 0 {
                out.push((
                    HitPart::LeftSide,
                    self.left_hp,
                    Shell {
                        center: root + Vec2::new(-41.0, 58.0),
                        half: Vec2::new(16.0, 24.0),
                        round: 0.0,
                    },
                ));
            }
            if self.right_hp > 0 {
                out.push((
                    HitPart::RightSide,
                    self.right_hp,
                    Shell {
                        center: root + Vec2::new(41.0, 58.0),
                        half: Vec2::new(16.0, 24.0),
                        round: 0.0,
                    },
                ));
            }
            if self.tread_left_hp > 0 {
                out.push((
                    HitPart::TreadLeft,
                    self.tread_left_hp,
                    Shell {
                        center: root + Vec2::new(-59.3 + tread_shift, 25.7),
                        half: Vec2::new(18.5, 8.0),
                        round: 0.0,
                    },
                ));
            }
            if self.tread_right_hp > 0 {
                out.push((
                    HitPart::TreadRight,
                    self.tread_right_hp,
                    Shell {
                        center: root + Vec2::new(59.5 - tread_shift, 26.0),
                        half: Vec2::new(18.5, 8.0),
                        round: 0.0,
                    },
                ));
            }
        }
        out.push((
            HitPart::Center,
            self.center_hp.max(1),
            Shell {
                center: root + Vec2::new(0.0, 50.0 + self.no_sides_y_offset),
                half: Vec2::new(25.0, 32.0),
                round: 0.0,
            },
        ));
        out
    }

    fn apply_damage(&mut self, part: HitPart, dmg: i32) -> bool {
        let dmg = dmg.max(1);
        match part {
            HitPart::LeftSide if self.has_sides && self.left_hp > 0 => {
                self.left_hp = (self.left_hp - dmg).max(0);
                self.left_hurt = HURT_FLASH_TIME;
                true
            }
            HitPart::RightSide if self.has_sides && self.right_hp > 0 => {
                self.right_hp = (self.right_hp - dmg).max(0);
                self.right_hurt = HURT_FLASH_TIME;
                true
            }
            HitPart::TreadLeft if self.has_sides && self.tread_left_hp > 0 => {
                self.tread_left_hp = (self.tread_left_hp - dmg).max(0);
                self.tread_left_hurt = HURT_FLASH_TIME;
                true
            }
            HitPart::TreadRight if self.has_sides && self.tread_right_hp > 0 => {
                self.tread_right_hp = (self.tread_right_hp - dmg).max(0);
                self.tread_right_hurt = HURT_FLASH_TIME;
                true
            }
            HitPart::Center if !self.finished => {
                if !self.center_immortal && self.center_hp > 0 {
                    self.center_hp = (self.center_hp - dmg).max(0);
                }
                self.center_hurt = HURT_FLASH_TIME;
                true
            }
            _ => false,
        }
    }
}

/// Spawns `Boss/Boss_Tank` at world tile `(col, row)` (`SpawnResource('Boss/Boss_Tank')`).
pub fn spawn_boss_tank(
    commands: &mut Commands,
    sprites: Option<&InteractiveSprites>,
    grid: &TerrainGrid,
    col: i32,
    row: i32,
) -> Entity {
    let pos = Vec2::new(col as f32 * TILE, row as f32 * TILE);
    let ground_h = raycast_ground_y(grid, pos.x, pos.y, 500.0).unwrap_or(-200.0);
    let coming_down = pos.y > ground_h + 48.0;
    let start_y = if coming_down && ground_h > -199.0 {
        ground_h
    } else {
        pos.y
    };

    let boss = BossTankBoss {
        pattern: if coming_down {
            BossTankPattern::ComingDown
        } else {
            BossTankPattern::Standing
        },
        pos,
        vel: Vec2::ZERO,
        start_pos: Vec2::new(pos.x, start_y),
        target_pos: pos,
        ground_height: ground_h,
        settled: !coming_down,
        shake_counter: 0.0,
        shake_x: 0.0,
        think_state: -1,
        think_counter: if coming_down { 18.0 } else { 2.0 },
        left_hp: LEFT_SIDE_MAX_HP,
        right_hp: RIGHT_SIDE_MAX_HP,
        center_hp: CENTER_MAX_HP,
        tread_left_hp: TREAD_MAX_HP,
        tread_right_hp: TREAD_MAX_HP,
        center_immortal: true,
        left_hurt: 0.0,
        right_hurt: 0.0,
        center_hurt: 0.0,
        tread_left_hurt: 0.0,
        tread_right_hurt: 0.0,
        drop_sides_pending: false,
        has_sides: true,
        no_sides_y_offset: 0.0,
        no_sides_yi: 0.0,
        rocket_fire_dir: 0,
        rocket_fire_counter: 0.0,
        rocket_fire_index: 0,
        airstrike_offset_side: 1,
        airstrike_offset_amount: 0,
        spawning_mooks: false,
        spawn_mook_counter: 0.0,
        mook_spawn_index: 0,
        thruster_counter: 0.0,
        burn_counter: 0.0,
        flying_check_count: 0,
        x_pos_index: 0,
        current_land_idx: 0,
        min_land_idx: 0,
        exploding_time: 7.0,
        camera_exploding_time: 3.0,
        exploding_counter: 0.0,
        finished: false,
        finished_counter: 2.0,
        victory_triggered: false,
        treads_open: 1.0,
        left_cannon_open: 0.0,
        right_cannon_open: 0.0,
        left_cannon_up: 0.0,
        right_cannon_up: 0.0,
        left_recoil: 0.0,
        right_recoil: 0.0,
        left_cannon_pose: CannonPose::Closed,
        right_cannon_pose: CannonPose::Closed,
        treads_want_open: true,
        rng: 0x666_CAFE,
    };

    let root = commands
        .spawn((
            boss,
            Transform::from_xyz(pos.x, pos.y, Z_BOSS_BIG),
            Visibility::Inherited,
        ))
        .id();

    let img =
        |pick: fn(&InteractiveSprites) -> Handle<Image>| sprites.map(pick).unwrap_or_default();
    let parts = [
        (
            BossTankPartKind::LeftCannon,
            img(|s| s.boss_tank_left_cannon.clone()),
            CANNON_SIZE,
            LEFT_CANNON_REST,
            0.00,
        ),
        (
            BossTankPartKind::RightCannon,
            img(|s| s.boss_tank_right_cannon.clone()),
            CANNON_SIZE,
            RIGHT_CANNON_REST,
            0.01,
        ),
        (
            BossTankPartKind::TreadLeft,
            img(|s| s.boss_tank_tread_left.clone()),
            TREAD_LEFT_SIZE,
            TREAD_LEFT_OPEN,
            0.02,
        ),
        (
            BossTankPartKind::TreadRight,
            img(|s| s.boss_tank_tread_right.clone()),
            TREAD_RIGHT_SIZE,
            TREAD_RIGHT_OPEN,
            0.03,
        ),
        (
            BossTankPartKind::LeftSide,
            img(|s| s.boss_tank_left_side.clone()),
            LEFT_SIDE_SIZE,
            LEFT_SIDE_POS,
            0.04,
        ),
        (
            BossTankPartKind::RightSide,
            img(|s| s.boss_tank_right_side.clone()),
            RIGHT_SIDE_SIZE,
            RIGHT_SIDE_POS,
            0.05,
        ),
        (
            BossTankPartKind::Center,
            img(|s| s.boss_tank_center.clone()),
            CENTER_SIZE,
            CENTER_POS,
            0.06,
        ),
    ];
    for (kind, image, size, local, z_off) in parts {
        commands.spawn((
            BossTankPart {
                owner: root,
                kind,
                frame_w: size.x,
                frame_h: size.y,
            },
            Sprite {
                image,
                rect: Some(Rect::new(0.0, 0.0, size.x, size.y)),
                custom_size: Some(size),
                ..default()
            },
            Transform::from_xyz(local.x, local.y, z_off),
            Visibility::Inherited,
            ChildOf(root),
        ));
    }
    root
}

/// Applies bullets, melee `StrikeBox`es, and explosions (`Blows`) to every
/// intact piece of `BossTankBoss`.
pub fn strike_boss_tank(mut blows: Blows, mut bosses: Query<(Entity, &mut BossTankBoss)>) {
    let mut boss_list: Vec<_> = bosses.iter_mut().collect();
    let mut targets = Vec::new();
    let mut bodies = Vec::new();
    for (bi, (entity, boss)) in boss_list.iter().enumerate() {
        for (part, hp, shell) in boss.active_shells() {
            targets.push((bi, part));
            bodies.push((*entity, hp, shell));
        }
    }
    if bodies.is_empty() {
        return;
    }
    for (idx, dmg, at) in blows.at_bodies(&bodies) {
        let (bi, part) = targets[idx];
        let boss = &mut *boss_list[bi].1;
        if boss.apply_damage(part, dmg) {
            emit_sfx(&mut blows.fb.sfx, Sfx::TileBreakStone);
            emit_vfx(&mut blows.fb.vfx, VfxEvent::BarrelSparks { pos: at });
        }
    }
}

/// Updates `BossTankBoss` AI, movement, weapons, terrain crushing, visual part
/// animations, and death/victory sequence.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_boss_tank(
    mut commands: Commands,
    time: Res<Time>,
    mut io: BossIo,
    mut res: BossFightRes,
    mut triggers: Option<ResMut<TriggerRuntime>>,
    mut shake: Option<ResMut<CameraShake>>,
    cam_q: Query<
        &Transform,
        (
            With<ParallaxCamera>,
            Without<BossTankBoss>,
            Without<BossTankPart>,
        ),
    >,
    mut hero_lives: Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
    mut mooks: Query<(&Transform, &mut Mook, Option<&mut MookExtra>), Without<Player>>,
    mut bosses: Query<
        (Entity, &mut BossTankBoss, &mut Transform),
        (
            Without<BossTankPart>,
            Without<Player>,
            Without<Mook>,
            Without<ParallaxCamera>,
        ),
    >,
    mut parts: Query<
        (&BossTankPart, &mut Sprite, &mut Transform, &mut Visibility),
        (
            Without<BossTankBoss>,
            Without<Player>,
            Without<Mook>,
            Without<ParallaxCamera>,
        ),
    >,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let hero_feet = hero_lives.single().ok().and_then(|(tf, intro, life)| {
        let waiting = intro.is_some_and(|i| i.pending);
        (!waiting && !life.dead)
            .then(|| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
    });
    let cam_pos = cam_q
        .single()
        .ok()
        .map(|t| t.translation.truncate())
        .or(hero_feet)
        .unwrap_or(Vec2::ZERO);

    for (entity, mut boss, mut tf) in &mut bosses {
        // Finished sequence: pan camera upward for 2.0 s, then trigger LevelFinish(Success).
        if boss.finished {
            if let Some(rt) = triggers.as_deref_mut() {
                let base = rt.boss_view.unwrap_or(boss.pos + Vec2::Y * 24.0);
                rt.boss_view = Some(base + Vec2::Y * 60.0 * dt);
            }
            if boss.finished_counter > 0.0 {
                boss.finished_counter -= dt;
                if boss.finished_counter <= 0.0 && !boss.victory_triggered {
                    boss.victory_triggered = true;
                    if let Some(end) = res.extraction.as_deref_mut() {
                        end.finish_in(0.0);
                    }
                }
            }
            sync_parts(entity, &boss, &mut parts);
            continue;
        }

        // Decay hurt flashes.
        boss.left_hurt = (boss.left_hurt - dt).max(0.0);
        boss.right_hurt = (boss.right_hurt - dt).max(0.0);
        boss.center_hurt = (boss.center_hurt - dt).max(0.0);
        boss.tread_left_hurt = (boss.tread_left_hurt - dt).max(0.0);
        boss.tread_right_hurt = (boss.tread_right_hurt - dt).max(0.0);

        // Think timer (`Boss.Update`).
        boss.think_counter -= dt;
        if boss.think_counter <= 0.0 {
            think(&mut boss, &io.grid, hero_feet, cam_pos);
        }

        // `MakeDropSidesEffects` when `drop_sides` was queued.
        if boss.has_sides && boss.drop_sides_pending {
            boss.has_sides = false;
            boss.left_hp = 0;
            boss.right_hp = 0;
            boss.tread_left_hp = 0;
            boss.tread_right_hp = 0;
            let lp = boss.pos + LEFT_SIDE_SMOKE_OFFSET;
            let rp = boss.pos + RIGHT_SIDE_SMOKE_OFFSET;
            for p in [lp, rp, lp - Vec2::Y * 32.0, rp - Vec2::Y * 32.0] {
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::Explosion {
                        pos: p,
                        radius: 24.0,
                    },
                );
                emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos: p });
            }
            emit_sfx(&mut io.sfx, Sfx::Explosion);
            if let Some(s) = shake.as_deref_mut() {
                s.trauma = s.trauma.max(0.7);
            }
        }

        // Center destroyed -> `BossTankPattern::Dying` explosion chain.
        if boss.center_hp <= 0 {
            for (_, _, mut life) in &mut hero_lives {
                life.invuln = life.invuln.max(30.0);
            }
            if boss.pattern != BossTankPattern::Dying {
                boss.set_pattern(BossTankPattern::Dying);
            }
            if boss.camera_exploding_time > 0.0 {
                boss.camera_exploding_time -= dt;
            } else if let Some(rt) = triggers.as_deref_mut() {
                let cur = rt.boss_view.unwrap_or(cam_pos);
                let goal = boss.pos + Vec2::Y * 24.0;
                rt.boss_view = Some(cur.lerp(goal, (dt * 7.0).min(1.0)));
            }
            boss.exploding_time -= dt;
            if boss.exploding_time <= 0.0 {
                let center_blast = boss.pos + Vec2::Y * 32.0;
                for radius in [32.0, 48.0, 48.0] {
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::Explosion {
                            pos: center_blast,
                            radius,
                        },
                    );
                }
                for _ in 0..4 {
                    emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos: center_blast });
                }
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::HotFlash {
                        pos: center_blast,
                        strength: 1.0,
                    },
                );
                emit_sfx(&mut io.sfx, Sfx::Explosion);
                if let Some(s) = shake.as_deref_mut() {
                    s.trauma = s.trauma.max(1.2);
                }
                boss.finished = true;
                sync_parts(entity, &boss, &mut parts);
                continue;
            }
            boss.exploding_counter += dt;
            if boss.exploding_counter > 0.0 {
                let r1 = next_unit(&mut boss.rng);
                boss.exploding_counter -= 0.2 - r1 * 0.2;
                for _ in 0..2 {
                    let rx = next_unit(&mut boss.rng);
                    let ry = next_unit(&mut boss.rng);
                    let pos = Vec2::new(boss.pos.x - 32.0 + rx * 64.0, boss.pos.y + ry * 64.0);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 22.0 });
                }
                if next_unit(&mut boss.rng) > 0.6 {
                    let rx = next_unit(&mut boss.rng);
                    let ry = next_unit(&mut boss.rng);
                    let pos = Vec2::new(boss.pos.x - 32.0 + rx * 64.0, boss.pos.y + ry * 64.0);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 22.0 });
                }
                emit_sfx(&mut io.sfx, Sfx::Explosion);
            }
        }

        // `RunBurning`: black smoke from dead hull pieces.
        boss.burn_counter += dt;
        if boss.burn_counter > 0.067 {
            boss.burn_counter -= 0.067;
            if boss.center_hp <= 0 {
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::RocketSmoke {
                        pos: boss.pos + CENTER_SMOKE_OFFSET,
                    },
                );
            }
            if boss.has_sides && boss.right_hp <= 0 {
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::RocketSmoke {
                        pos: boss.pos + RIGHT_SIDE_SMOKE_OFFSET,
                    },
                );
            }
            if boss.has_sides && boss.left_hp <= 0 {
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::RocketSmoke {
                        pos: boss.pos + LEFT_SIDE_SMOKE_OFFSET,
                    },
                );
            }
        }

        // `RunCrushingTerrainToSides`.
        if boss.has_sides {
            let lpos = boss.pos + LEFT_SIDE_SMOKE_OFFSET - Vec2::Y * 8.0;
            let rpos = boss.pos + RIGHT_SIDE_SMOKE_OFFSET - Vec2::Y * 8.0;
            crush_blocks_at(
                &mut io.grid,
                io.terrain_hp.as_deref_mut(),
                io.dirty.as_deref_mut(),
                lpos,
            );
            crush_blocks_at(
                &mut io.grid,
                io.terrain_hp.as_deref_mut(),
                io.dirty.as_deref_mut(),
                rpos,
            );
        }

        // `RunHasNoSidesYOffset`.
        if !boss.has_sides && boss.no_sides_y_offset > -16.0 {
            boss.no_sides_yi -= GRAVITY * dt;
            boss.no_sides_y_offset += boss.no_sides_yi * dt;
            if boss.no_sides_y_offset <= -16.0 {
                boss.no_sides_y_offset = -16.0;
                if let Some(s) = shake.as_deref_mut() {
                    s.trauma = s.trauma.max(0.7);
                }
                crush_ground(&mut boss, &mut io);
            }
        }

        // Main pattern state machine (`BossTank.Update`).
        match boss.pattern {
            BossTankPattern::Dying => {
                run_thrusters(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                let target_y = (boss.start_pos.y + 48.0).max(boss.pos.y);
                let target_x = boss.pos.x;
                run_flying(&mut boss, target_y, target_x, dt);
                run_spawning_mooks(&mut commands, &mut boss, dt, res.doodad_sprites.as_deref());
            }
            BossTankPattern::ComingDown => {
                run_thrusters(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                boss.vel.y = -40.0;
                get_ground_height(&mut boss, &mut io);
                let dy = boss.vel.y * dt;
                if boss.pos.y + dy < boss.ground_height {
                    boss.vel.y = 0.0;
                    boss.pos.y = boss.ground_height;
                    boss.settled = true;
                    crush_ground(&mut boss, &mut io);
                    emit_sfx(&mut io.sfx, Sfx::CarLand);
                    boss.set_pattern(BossTankPattern::Standing);
                    boss.think_counter = 1.8;
                } else {
                    boss.pos.y += dy;
                }
                boss.shake_counter += dt * 3.0;
                boss.shake_x = boss.shake_counter.sin() * 4.0;
            }
            BossTankPattern::Flying => {
                let state = boss.think_state;
                match state {
                    1 => {
                        run_thrusters(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                    }
                    2 => {
                        run_thrusters(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        let ty = boss.target_pos.y;
                        let tx = boss.pos.x;
                        run_flying(&mut boss, ty, tx, dt);
                    }
                    3 => {
                        if !boss.has_sides && boss.spawning_mooks {
                            run_spawning_mooks(
                                &mut commands,
                                &mut boss,
                                dt,
                                res.doodad_sprites.as_deref(),
                            );
                        }
                        run_thrusters(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        let ty = boss.target_pos.y;
                        let tx = boss.target_pos.x;
                        run_flying(&mut boss, ty, tx, dt);
                    }
                    _ => {
                        let cap = if boss.has_sides { 0.5 } else { 1.0 };
                        if boss.ground_height > boss.pos.y - 8.0 && boss.think_counter > cap {
                            boss.think_counter = cap;
                        }
                        run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                    }
                }
            }
            BossTankPattern::Standing => {
                if !boss.has_sides {
                    if boss.spawning_mooks {
                        run_spawning_mooks(
                            &mut commands,
                            &mut boss,
                            dt,
                            res.doodad_sprites.as_deref(),
                        );
                    }
                } else {
                    match boss.think_state {
                        1 => {
                            boss.rocket_fire_counter -= dt;
                            if boss.rocket_fire_counter < 0.0 {
                                boss.rocket_fire_counter = 0.75;
                                if boss.rocket_fire_index <= 3 {
                                    fire_seeking_rocket(
                                        &mut commands,
                                        &mut boss,
                                        res.doodad_sprites.as_deref(),
                                        &mut io,
                                    );
                                }
                            }
                            run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        }
                        3 => {
                            run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                            if boss.spawning_mooks {
                                run_spawning_mooks(
                                    &mut commands,
                                    &mut boss,
                                    dt,
                                    res.doodad_sprites.as_deref(),
                                );
                            }
                        }
                        5 => {
                            boss.rocket_fire_counter -= dt;
                            if boss.rocket_fire_counter < 0.0 {
                                boss.rocket_fire_counter = 0.32;
                                launch_airstrike_rocket(
                                    &mut commands,
                                    &mut boss,
                                    res.doodad_sprites.as_deref(),
                                    &mut io,
                                );
                            }
                            run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        }
                        _ => {
                            run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        }
                    }
                }
            }
        }

        // Advance smooth visual poses (`TreadsOpen`/`Close`, cannons, recoil).
        let move_toward = |cur: f32, goal: f32, rate: f32| {
            if cur < goal {
                (cur + rate * dt).min(goal)
            } else {
                (cur - rate * dt).max(goal)
            }
        };
        boss.treads_open = move_toward(
            boss.treads_open,
            if boss.treads_want_open { 1.0 } else { 0.0 },
            if boss.treads_want_open { 1.0 } else { 2.0 },
        );
        boss.left_cannon_open = move_toward(
            boss.left_cannon_open,
            if boss.left_cannon_pose != CannonPose::Closed {
                1.0
            } else {
                0.0
            },
            1.4,
        );
        boss.right_cannon_open = move_toward(
            boss.right_cannon_open,
            if boss.right_cannon_pose != CannonPose::Closed {
                1.0
            } else {
                0.0
            },
            1.4,
        );
        boss.left_cannon_up = move_toward(
            boss.left_cannon_up,
            if boss.left_cannon_pose == CannonPose::Upward {
                1.0
            } else {
                0.0
            },
            1.6,
        );
        boss.right_cannon_up = move_toward(
            boss.right_cannon_up,
            if boss.right_cannon_pose == CannonPose::Upward {
                1.0
            } else {
                0.0
            },
            1.6,
        );
        boss.left_recoil = (boss.left_recoil - dt * 5.0).max(0.0);
        boss.right_recoil = (boss.right_recoil - dt * 5.0).max(0.0);

        tf.translation.x = boss.pos.x + boss.shake_x;
        tf.translation.y = boss.pos.y;
        sync_parts(entity, &boss, &mut parts);
    }
}

/// Updates upward `Rocket Launch Airstrike` rockets, spawning falling
/// `RocketBombardment` shells above the hero once they reach altitude.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_boss_airstrike_rockets(
    mut commands: Commands,
    time: Res<Time>,
    mut io: BossIo,
    res: BossFightRes,
    hero: HeroPlace,
    cam_q: Query<&Transform, (With<ParallaxCamera>, Without<BossAirstrikeRocket>)>,
    mut rockets: Query<
        (Entity, &mut BossAirstrikeRocket, &mut Transform),
        (Without<Player>, Without<ParallaxCamera>),
    >,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let hero_feet = hero.feet();
    let view_half_height = VIEW_HALF_WIDTH * 9.0 / 16.0;
    let screen_top = cam_q
        .single()
        .ok()
        .map(|t| t.translation.y + view_half_height)
        .unwrap_or_else(|| hero_feet.map_or(240.0, |h| h.y + view_half_height));

    for (entity, mut rocket, mut tf) in &mut rockets {
        rocket.life -= dt;
        tf.translation.x += rocket.vel.x * dt;
        tf.translation.y += rocket.vel.y * dt;
        let pos = tf.translation.truncate();

        rocket.smoke_tick += dt;
        if rocket.smoke_tick >= 0.035 {
            rocket.smoke_tick = 0.0;
            emit_vfx(&mut io.vfx, VfxEvent::RocketSmoke { pos });
        }

        let hit_ceiling = raycast_solid_terrain(&io.grid, pos, Vec2::Y, 10.0).is_some();
        if rocket.life <= 0.0 || hit_ceiling {
            if hit_ceiling {
                io.booms.write(Explosion {
                    pos,
                    radius: 28.0,
                    damage: 10,
                    units: UnitBlast::new(42.0, 22.0, 20.0, 300.0),
                    ..default()
                });
                emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 28.0 });
                emit_sfx(&mut io.sfx, Sfx::Explosion);
            }
            // `RocketLaunch.MakeEffects` (`seekPlayer == true`): spawn downward
            // `RocketBombardment` at `(round(hero_x/16)*16 + 16*slot*side, screen_top + 500)`.
            if let Some(hf) = hero_feet {
                let raw_x = hf.x + (16 * rocket.offset_slot * rocket.offset_side) as f32;
                let drop_x = (raw_x / TILE).round() * TILE;
                let drop_y = screen_top + 500.0;
                let from = Vec2::new(drop_x, drop_y);
                let vel = Vec2::new(0.0, -300.0);
                let img = res
                    .doodad_sprites
                    .as_deref()
                    .map(|s| s.enemy_rocket.clone())
                    .unwrap_or_default();
                let shell = EnemyRocket::shell(vel).launch(
                    &mut commands,
                    img,
                    from.extend(Z_ENEMY_BULLET + 0.12),
                );
                mark_fall(&mut commands, shell, from, vel, AIRSTRIKE_MARK);
            }
            commands.entity(entity).try_despawn();
        }
    }
}

fn think(boss: &mut BossTankBoss, grid: &TerrainGrid, hero_feet: Option<Vec2>, cam_pos: Vec2) {
    boss.think_counter = 1.0;
    boss.think_state += 1;
    match boss.pattern {
        BossTankPattern::Flying => match boss.think_state {
            0 => boss.think_counter = 1.6,
            1 => boss.think_counter = 0.4,
            2 => {
                boss.target_pos.y = boss.start_pos.y + 96.0;
                boss.x_pos_index += 1;
                get_land_position(boss, grid);
                boss.target_pos.x = boss.land_pos_x(boss.current_land_idx);
                boss.think_counter = 6.2;
            }
            3 => {
                if !boss.has_sides {
                    boss.spawning_mooks = true;
                }
                boss.think_counter = 12.0;
            }
            4 => {
                boss.think_counter = 8.0;
                boss.treads_want_open = false;
            }
            5 => boss.set_pattern(BossTankPattern::Standing),
            _ => {}
        },
        BossTankPattern::Standing => {
            if !boss.has_sides {
                if check_flying(boss, hero_feet) || next_unit(&mut boss.rng) > 0.3 {
                    boss.treads_want_open = true;
                    boss.set_pattern(BossTankPattern::Flying);
                }
                return;
            }
            match boss.think_state {
                0 => {
                    if !check_flying(boss, hero_feet) {
                        let dx = boss.pos.x - cam_pos.x;
                        boss.rocket_fire_dir = 0;
                        if dx > 0.0 {
                            if boss.left_hp > 0 {
                                boss.left_cannon_pose = CannonPose::Horizontal;
                                boss.rocket_fire_dir = -1;
                            } else if boss.right_hp > 0 {
                                boss.right_cannon_pose = CannonPose::Horizontal;
                                boss.rocket_fire_dir = 1;
                            }
                        } else if boss.right_hp > 0 {
                            boss.right_cannon_pose = CannonPose::Horizontal;
                            boss.rocket_fire_dir = 1;
                        } else if boss.left_hp > 0 {
                            boss.left_cannon_pose = CannonPose::Horizontal;
                            boss.rocket_fire_dir = -1;
                        }
                        if boss.rocket_fire_dir == 0 {
                            boss.drop_sides();
                        }
                        boss.think_counter = 1.0;
                    } else {
                        boss.treads_want_open = true;
                        boss.set_pattern(BossTankPattern::Flying);
                    }
                }
                1 => {
                    boss.rocket_fire_index = 0;
                    boss.rocket_fire_counter = 0.0;
                    boss.think_counter = 3.0;
                }
                2 => {
                    boss.left_cannon_pose = CannonPose::Closed;
                    boss.right_cannon_pose = CannonPose::Closed;
                }
                3 => {
                    if hero_nearby(hero_feet, boss.pos + Vec2::Y * 128.0, 64.0, 64.0) {
                        boss.spawning_mooks = true;
                        boss.think_counter = 4.4;
                    } else if hero_nearby(hero_feet, boss.pos + Vec2::Y * 80.0, 256.0, 80.0) {
                        boss.spawning_mooks = true;
                        boss.think_counter = 2.4;
                    } else {
                        boss.spawning_mooks = false;
                        boss.think_counter = 0.2;
                    }
                }
                4 => {
                    if !check_flying(boss, hero_feet) {
                        boss.think_counter = 2.0;
                        if boss.left_hp > 0 && boss.right_hp > 0 {
                            boss.left_cannon_pose = CannonPose::Upward;
                            boss.right_cannon_pose = CannonPose::Upward;
                        } else if boss.left_hp > 0 {
                            boss.left_cannon_pose = CannonPose::Upward;
                        } else if boss.right_hp > 0 {
                            boss.right_cannon_pose = CannonPose::Upward;
                        } else {
                            boss.drop_sides();
                        }
                    } else {
                        boss.treads_want_open = true;
                        boss.set_pattern(BossTankPattern::Flying);
                    }
                }
                5 => boss.think_counter = 2.0,
                6 => {
                    boss.left_cannon_pose = CannonPose::Closed;
                    boss.right_cannon_pose = CannonPose::Closed;
                    if boss.left_hp <= 0 && boss.right_hp <= 0 {
                        boss.drop_sides();
                    }
                }
                _ => {
                    let near_right = hero_nearby_dir(
                        hero_feet,
                        boss.pos + Vec2::new(-1.0, 16.0),
                        1,
                        170.0,
                        240.0,
                    );
                    let near_left = hero_nearby_dir(
                        hero_feet,
                        boss.pos + Vec2::new(1.0, 16.0),
                        -1,
                        170.0,
                        240.0,
                    );
                    if near_right || near_left {
                        boss.treads_want_open = true;
                        boss.set_pattern(BossTankPattern::Flying);
                    } else {
                        boss.think_counter = 0.1;
                        boss.think_state = -1;
                    }
                }
            }
        }
        BossTankPattern::ComingDown | BossTankPattern::Dying => {}
    }
}

fn check_flying(boss: &mut BossTankBoss, hero_feet: Option<Vec2>) -> bool {
    if hero_nearby(hero_feet, boss.pos + Vec2::Y * 16.0, 70.0, 48.0) {
        return true;
    }
    if hero_nearby(hero_feet, boss.pos - Vec2::Y * 140.0, 80.0, 128.0) {
        boss.flying_check_count += 1;
        if boss.flying_check_count >= 3 {
            boss.flying_check_count = 0;
            return true;
        }
    }
    false
}

fn hero_nearby(hero_feet: Option<Vec2>, origin: Vec2, x_range: f32, y_range: f32) -> bool {
    hero_feet
        .is_some_and(|h| (h.x - origin.x).abs() <= x_range && (h.y - origin.y).abs() <= y_range)
}

fn hero_nearby_dir(
    hero_feet: Option<Vec2>,
    origin: Vec2,
    dir: i32,
    x_range: f32,
    y_range: f32,
) -> bool {
    hero_feet.is_some_and(|h| {
        let dx = (h.x - origin.x) * dir as f32;
        dx >= 0.0 && dx <= x_range && (h.y - origin.y).abs() <= y_range
    })
}

fn get_land_position(boss: &mut BossTankBoss, grid: &TerrainGrid) {
    boss.current_land_idx = boss.min_land_idx;
    let mut tries = 9;
    let mut ok = false;
    while tries > 0 && !ok {
        tries -= 1;
        boss.current_land_idx =
            (boss.min_land_idx + (boss.x_pos_index % 2)).min(LAND_POS_COUNT - 1);
        let lx = boss.land_pos_x(boss.current_land_idx);
        let ceiling_blocked = raycast_ground_y(grid, lx - 24.0, boss.start_pos.y + 80.0, 48.0)
            .is_some()
            || raycast_ground_y(grid, lx + 24.0, boss.start_pos.y + 80.0, 48.0).is_some();
        let floor_missing = raycast_ground_y(grid, lx - 24.0, boss.start_pos.y + 48.0, 80.0)
            .is_none()
            || raycast_ground_y(grid, lx + 24.0, boss.start_pos.y + 48.0, 80.0).is_none();
        if ceiling_blocked || floor_missing {
            boss.min_land_idx = (boss.min_land_idx + 1).min(LAND_POS_COUNT - 1);
        } else {
            ok = true;
        }
    }
    if !ok {
        let back = (next_unit(&mut boss.rng) * 4.0) as usize;
        boss.current_land_idx = boss.min_land_idx.saturating_sub(back);
    }
}

fn run_standing(
    boss: &mut BossTankBoss,
    dt: f32,
    io: &mut BossIo,
    hero_lives: &mut Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
    mooks: &mut Query<(&Transform, &mut Mook, Option<&mut MookExtra>), Without<Player>>,
) {
    get_ground_height(boss, io);
    if boss.pos.y > boss.ground_height + 1.0 && boss.settled {
        boss.settled = false;
        boss.shake_counter = 0.3;
    }
    if !boss.settled {
        if boss.shake_counter > 0.0 {
            boss.shake_counter -= dt;
            boss.shake_x = (boss.shake_counter * 60.0).sin() * 2.0;
            return;
        }
        boss.vel.y -= GRAVITY * dt;
        let dy = boss.vel.y * dt;
        if boss.pos.y + dy < boss.ground_height {
            if boss.vel.y < -200.0 {
                boss.vel.y = 0.0;
                crush_ground(boss, io);
                emit_sfx(&mut io.sfx, Sfx::CarLand);
            } else {
                boss.pos.y = boss.ground_height;
                boss.settled = true;
                boss.vel.y = 0.0;
            }
        } else {
            boss.pos.y += dy;
        }
        boss.shake_x = 0.0;
        squash_units(boss, io, hero_lives, mooks);
    } else {
        boss.shake_x = 0.0;
    }
    if boss.pattern == BossTankPattern::Standing && boss.pos.y < MIN_Y_VALUE {
        boss.set_pattern(BossTankPattern::Flying);
    }
}

fn run_flying(boss: &mut BossTankBoss, target_y: f32, target_x: f32, dt: f32) {
    let dx = target_x - boss.pos.x;
    let dy = target_y - boss.pos.y;
    if dy > 128.0 && boss.vel.y.abs() < 80.0 {
        boss.vel.y += dy * dt * 3.0;
    }
    if boss.vel.y.abs() < 50.0 {
        boss.vel.y += dy * dt * 8.0;
    } else {
        boss.vel.y += dy * dt * 3.0;
    }
    boss.vel.y *= 1.0 - dt * 4.0;

    if dx.abs() > 128.0 && boss.vel.x.abs() < 120.0 {
        boss.vel.x += dx * dt * 3.0;
    }
    if boss.vel.x.abs() < 60.0 {
        boss.vel.x += dx * dt * 4.0;
    } else {
        boss.vel.x += dx * dt * 2.0;
    }
    boss.vel.x *= 1.0 - dt * 3.0;

    boss.pos += boss.vel * dt;
    boss.shake_counter -= dt;
    boss.shake_x = (boss.shake_counter * 20.0).sin() * 2.0;
    if dx.abs() < 25.0 && dy.abs() < 25.0 && boss.think_counter > 0.6 {
        boss.think_counter = 0.6;
    }
}

fn run_thrusters(
    boss: &mut BossTankBoss,
    dt: f32,
    io: &mut BossIo,
    hero_lives: &mut Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
    mooks: &mut Query<(&Transform, &mut Mook, Option<&mut MookExtra>), Without<Player>>,
) {
    if boss.vel.y < -40.0 {
        boss.vel.y = -40.0;
    }
    boss.thruster_counter += dt;
    if boss.thruster_counter < 0.0334 {
        return;
    }
    boss.thruster_counter = 0.0;
    let y_off = boss.no_sides_y_offset;
    let lp = boss.pos + THRUSTER_LEFT_OFFSET + Vec2::Y * y_off;
    let rp = boss.pos + THRUSTER_RIGHT_OFFSET + Vec2::Y * y_off;
    for dx in [0.0, 4.0, 8.0] {
        emit_vfx(
            &mut io.vfx,
            VfxEvent::FlamePuff {
                pos: lp + Vec2::X * dx,
            },
        );
        emit_vfx(
            &mut io.vfx,
            VfxEvent::FlamePuff {
                pos: rp - Vec2::X * dx,
            },
        );
    }
    let (center, half) = if boss.has_sides {
        (boss.pos + Vec2::Y * 8.0, Vec2::new(24.0, 24.0))
    } else {
        (
            boss.pos - Vec2::Y * (boss.no_sides_y_offset + 8.0),
            Vec2::new(18.0, 16.0),
        )
    };
    crush_units_in_box(center, half, io, hero_lives, mooks);
}

fn squash_units(
    boss: &BossTankBoss,
    io: &mut BossIo,
    hero_lives: &mut Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
    mooks: &mut Query<(&Transform, &mut Mook, Option<&mut MookExtra>), Without<Player>>,
) {
    if boss.has_sides {
        let tread_shift = (1.0 - boss.treads_open) * TREAD_CLOSE_DELTA;
        let lx = boss.pos.x - 58.8 + tread_shift;
        let rx = boss.pos.x + 59.0 - tread_shift;
        crush_units_in_box(
            Vec2::new(lx, boss.pos.y - 8.0),
            Vec2::new(24.0, 8.0),
            io,
            hero_lives,
            mooks,
        );
        crush_units_in_box(
            Vec2::new(rx, boss.pos.y - 8.0),
            Vec2::new(24.0, 8.0),
            io,
            hero_lives,
            mooks,
        );
    } else {
        let y = boss.pos.y - boss.no_sides_y_offset - 8.0;
        crush_units_in_box(
            Vec2::new(boss.pos.x + THRUSTER_LEFT_OFFSET.x, y),
            Vec2::new(12.0, 8.0),
            io,
            hero_lives,
            mooks,
        );
        crush_units_in_box(
            Vec2::new(boss.pos.x + THRUSTER_RIGHT_OFFSET.x, y),
            Vec2::new(12.0, 8.0),
            io,
            hero_lives,
            mooks,
        );
    }
}

fn crush_units_in_box(
    center: Vec2,
    half: Vec2,
    io: &mut BossIo,
    hero_lives: &mut Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
    mooks: &mut Query<(&Transform, &mut Mook, Option<&mut MookExtra>), Without<Player>>,
) {
    for (ptf, _, life) in hero_lives.iter_mut() {
        if !life.dead && life.invuln <= 0.0 {
            let d = (ptf.translation.truncate() - center).abs();
            if d.x <= half.x + 8.0
                && d.y <= half.y + 12.0
                && let Some(eb) = io.enemy_booms.as_deref_mut()
            {
                eb.write(EnemyExplosion {
                    pos: center,
                    radius: half.x.max(half.y) + 12.0,
                    damage: 20,
                });
            }
        }
    }
    for (mtf, mut mook, mut extra) in mooks.iter_mut() {
        if !mook.alive {
            continue;
        }
        let d = (mtf.translation.truncate() - center).abs();
        if d.x <= half.x + 8.0 && d.y <= half.y + 12.0 {
            mook.alive = false;
            if let Some(ex) = extra.as_deref_mut() {
                ex.hp = 0;
            }
        }
    }
}

fn fire_seeking_rocket(
    commands: &mut Commands,
    boss: &mut BossTankBoss,
    doodad_sprites: Option<&crate::doodads::DoodadSprites>,
    io: &mut BossIo,
) {
    let muzzle = if boss.rocket_fire_dir < 0 {
        if boss.left_hp > 0 {
            Some(boss.pos + Vec2::new(-63.0, 57.0))
        } else {
            None
        }
    } else if boss.rocket_fire_dir > 0 {
        if boss.right_hp > 0 {
            Some(boss.pos + Vec2::new(65.0, 57.0))
        } else {
            None
        }
    } else {
        boss.think_counter = 0.0;
        None
    };
    if let Some(pos) = muzzle {
        let img = doodad_sprites
            .map(|s| s.enemy_rocket.clone())
            .unwrap_or_default();
        let vel = Vec2::new(boss.rocket_fire_dir as f32 * 100.0, 0.0);
        let wobble = next_unit(&mut boss.rng);
        let mut rocket = EnemyRocket::seeking(vel, wobble);
        rocket.life = 6.0;
        rocket.health = 9;
        rocket.launch(commands, img, pos.extend(Z_ENEMY_BULLET + 0.1));
        emit_sfx(&mut io.sfx, Sfx::Rocket);
        emit_vfx(
            &mut io.vfx,
            VfxEvent::MuzzleFlash {
                pos,
                facing: boss.rocket_fire_dir as f32,
            },
        );
    }
    boss.rocket_fire_index += 1;
}

fn launch_airstrike_rocket(
    commands: &mut Commands,
    boss: &mut BossTankBoss,
    doodad_sprites: Option<&crate::doodads::DoodadSprites>,
    io: &mut BossIo,
) {
    let left_muzzle = boss.pos + Vec2::new(-40.0, 89.0);
    let right_muzzle = boss.pos + Vec2::new(40.0, 89.0);
    let chosen = if boss.rocket_fire_index % 2 == 0 {
        if boss.left_hp > 0 {
            boss.left_recoil = 1.0;
            Some(left_muzzle)
        } else if boss.right_hp > 0 {
            boss.right_recoil = 1.0;
            Some(right_muzzle)
        } else {
            None
        }
    } else if boss.right_hp > 0 {
        boss.right_recoil = 1.0;
        Some(right_muzzle)
    } else if boss.left_hp > 0 {
        boss.left_recoil = 1.0;
        Some(left_muzzle)
    } else {
        None
    };

    if let Some(pos) = chosen {
        let img = doodad_sprites
            .map(|s| s.enemy_rocket.clone())
            .unwrap_or_default();
        let slot = boss.airstrike_offset_amount % 7;
        let side = boss.airstrike_offset_side;
        boss.airstrike_offset_amount += 1 + (next_unit(&mut boss.rng) * 2.0) as i32;
        boss.airstrike_offset_side *= -1;
        commands.spawn((
            BossAirstrikeRocket {
                vel: Vec2::new(0.0, 200.0),
                life: 0.8,
                smoke_tick: 0.0,
                offset_side: side,
                offset_slot: slot,
            },
            Sprite {
                image: img,
                rect: Some(Rect::new(0.0, 0.0, 32.0, 16.0)),
                custom_size: Some(Vec2::new(32.0, 16.0)),
                ..default()
            },
            Transform::from_translation(pos.extend(Z_ENEMY_BULLET + 0.11))
                .with_rotation(Quat::from_rotation_z(-FRAC_PI_2)),
        ));
        emit_sfx(&mut io.sfx, Sfx::Rocket);
        emit_vfx(&mut io.vfx, VfxEvent::FlamePuff { pos });
    }
    boss.rocket_fire_index += 1;
}

fn run_spawning_mooks(
    commands: &mut Commands,
    boss: &mut BossTankBoss,
    dt: f32,
    doodad_sprites: Option<&crate::doodads::DoodadSprites>,
) {
    boss.spawn_mook_counter += dt;
    if boss.spawn_mook_counter > 0.2 {
        if let Some(sprites) = doodad_sprites {
            let kind = if next_unit(&mut boss.rng) >= 0.66 {
                MookKind::Suicide
            } else {
                MookKind::Regular
            };
            if boss.has_sides {
                spawn_mook_with_vel(
                    commands,
                    sprites,
                    boss.pos + MOOK_LAUNCH_OFFSET,
                    Vec2::ZERO,
                    kind,
                    false,
                    true,
                );
            } else {
                boss.mook_spawn_index += 1;
                let dir = if boss.mook_spawn_index % 2 == 0 {
                    -1.0
                } else {
                    1.0
                };
                let parachute = boss.center_hp > 0 && next_unit(&mut boss.rng) > 0.05;
                spawn_mook_with_vel(
                    commands,
                    sprites,
                    boss.pos + Vec2::Y * 48.0,
                    Vec2::new(dir * 180.0, 400.0),
                    kind,
                    parachute,
                    false,
                );
            }
        }
        boss.spawn_mook_counter -= if boss.has_sides { 0.4 } else { 0.16 };
    }
    if boss.think_counter < 1.8 {
        boss.spawning_mooks = false;
    }
}

fn raycast_ground_y(grid: &TerrainGrid, x: f32, y: f32, max_dist: f32) -> Option<f32> {
    raycast_solid_terrain(grid, Vec2::new(x, y), -Vec2::Y, max_dist).map(|(hit, ..)| hit.y)
}

fn get_ground_height(boss: &mut BossTankBoss, io: &mut BossIo) {
    boss.ground_height = -200.0;
    let tread_shift = (1.0 - boss.treads_open) * TREAD_CLOSE_DELTA;
    let offsets: Vec<f32> = if boss.has_sides {
        let lx = -58.8 + tread_shift;
        let rx = 59.0 - tread_shift;
        vec![lx - 8.0, lx + 8.0, rx - 8.0, rx + 8.0]
    } else {
        vec![-32.0, -16.0, 0.0, 16.0, 32.0]
    };
    let mut checks = Vec::with_capacity(offsets.len());
    for ox in offsets {
        if let Some(hy) = raycast_ground_y(&io.grid, boss.pos.x + ox, boss.pos.y + 6.0, 64.0) {
            if hy > boss.ground_height {
                boss.ground_height = hy;
            }
            checks.push(hy > boss.pos.y - 9.0);
        } else {
            checks.push(false);
        }
    }
    let left_ok =
        checks.first().copied().unwrap_or(false) || checks.get(1).copied().unwrap_or(false);
    let right_ok =
        checks.get(2).copied().unwrap_or(false) || checks.get(3).copied().unwrap_or(false);
    let any_ok = checks.iter().copied().any(|b| b);
    let acceptable = !((!left_ok || !right_ok) && any_ok);
    if !acceptable {
        crush_ground(boss, io);
    }
}

fn crush_ground(boss: &mut BossTankBoss, io: &mut BossIo) {
    let count = if boss.has_sides { 10 } else { 5 };
    for i in 0..count {
        let ox = (count as f32 - 1.0) * 0.5 * -TILE + i as f32 * TILE;
        if let Some((hit, col, row)) = raycast_solid_terrain(
            &io.grid,
            Vec2::new(boss.pos.x + ox, boss.pos.y + 6.0),
            -Vec2::Y,
            48.0,
        ) && hit.y > boss.pos.y - 12.0
        {
            if let Some(hp) = io.terrain_hp.as_deref_mut()
                && crush_terrain_cell(&mut io.grid, hp, col, row, 5) != CellDamageResult::None
                && let Some(dirty) = io.dirty.as_deref_mut()
            {
                dirty.0 = true;
            }
            boss.vel.y = 0.0;
        }
    }
}

fn crush_blocks_at(
    grid: &mut TerrainGrid,
    mut terrain_hp: Option<&mut TerrainHealth>,
    mut dirty: Option<&mut TerrainDirty>,
    pos: Vec2,
) {
    for (dx, dy) in [(-8.0, 8.0), (8.0, 8.0), (-8.0, -8.0), (8.0, -8.0)] {
        let col = ((pos.x + dx + TILE * 0.5) / TILE).floor() as i32;
        let row = ((pos.y + dy + TILE * 0.5) / TILE).floor() as i32;
        if col >= 0
            && row >= 0
            && grid.is_solid(col, row)
            && let Some(hp) = terrain_hp.as_deref_mut()
            && crush_terrain_cell(grid, hp, col as usize, row as usize, 5) != CellDamageResult::None
            && let Some(d) = dirty.as_deref_mut()
        {
            d.0 = true;
        }
    }
}

fn state_frame(hp: i32, max_hp: i32) -> f32 {
    if hp <= 0 {
        2.0
    } else if (hp as f32) < (max_hp as f32) * DAMAGED_RATIO {
        1.0
    } else {
        0.0
    }
}

#[allow(clippy::type_complexity)]
fn sync_parts(
    owner: Entity,
    boss: &BossTankBoss,
    parts: &mut Query<
        (&BossTankPart, &mut Sprite, &mut Transform, &mut Visibility),
        (
            Without<BossTankBoss>,
            Without<Player>,
            Without<Mook>,
            Without<ParallaxCamera>,
        ),
    >,
) {
    let tread_shift = (1.0 - boss.treads_open) * TREAD_CLOSE_DELTA;
    for (part, mut sprite, mut tf, mut vis) in parts.iter_mut() {
        if part.owner != owner {
            continue;
        }
        let (shown, frame, hurt, pos, rot) = match part.kind {
            BossTankPartKind::Center => (
                !boss.finished,
                state_frame(boss.center_hp, CENTER_MAX_HP),
                boss.center_hurt > 0.0,
                CENTER_POS + Vec2::Y * boss.no_sides_y_offset,
                0.0,
            ),
            BossTankPartKind::LeftSide => (
                !boss.finished && boss.has_sides,
                state_frame(boss.left_hp, LEFT_SIDE_MAX_HP),
                boss.left_hurt > 0.0,
                LEFT_SIDE_POS,
                0.0,
            ),
            BossTankPartKind::RightSide => (
                !boss.finished && boss.has_sides,
                state_frame(boss.right_hp, RIGHT_SIDE_MAX_HP),
                boss.right_hurt > 0.0,
                RIGHT_SIDE_POS,
                0.0,
            ),
            BossTankPartKind::LeftCannon => {
                let slide = -31.0 * boss.left_cannon_open;
                let rot = -FRAC_PI_2 * boss.left_cannon_up;
                let recoil = Vec2::new(0.0, -5.0 * boss.left_recoil);
                (
                    !boss.finished && boss.has_sides && boss.left_cannon_open > 0.01,
                    state_frame(boss.left_hp, LEFT_SIDE_MAX_HP),
                    boss.left_hurt > 0.0,
                    LEFT_CANNON_REST + Vec2::X * slide + recoil,
                    rot,
                )
            }
            BossTankPartKind::RightCannon => {
                let slide = 31.0 * boss.right_cannon_open;
                let rot = FRAC_PI_2 * boss.right_cannon_up;
                let recoil = Vec2::new(0.0, -5.0 * boss.right_recoil);
                (
                    !boss.finished && boss.has_sides && boss.right_cannon_open > 0.01,
                    state_frame(boss.right_hp, RIGHT_SIDE_MAX_HP),
                    boss.right_hurt > 0.0,
                    RIGHT_CANNON_REST + Vec2::X * slide + recoil,
                    rot,
                )
            }
            BossTankPartKind::TreadLeft => (
                !boss.finished && boss.has_sides,
                state_frame(boss.tread_left_hp, TREAD_MAX_HP),
                boss.tread_left_hurt > 0.0,
                TREAD_LEFT_OPEN + Vec2::X * tread_shift,
                0.0,
            ),
            BossTankPartKind::TreadRight => (
                !boss.finished && boss.has_sides,
                state_frame(boss.tread_right_hp, TREAD_MAX_HP),
                boss.tread_right_hurt > 0.0,
                TREAD_RIGHT_OPEN - Vec2::X * tread_shift,
                0.0,
            ),
        };
        vis.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let x0 = frame * part.frame_w;
        sprite.rect = Some(Rect::new(x0, 0.0, x0 + part.frame_w, part.frame_h));
        sprite.color = if hurt {
            Color::srgb(2.2, 2.2, 2.2)
        } else {
            Color::WHITE
        };
        tf.translation.x = pos.x;
        tf.translation.y = pos.y;
        tf.rotation = Quat::from_rotation_z(rot);
    }
}
