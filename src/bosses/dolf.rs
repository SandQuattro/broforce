//! `DolphLundrenSoldier` + `DolfLundgrenAI` (`DoodadType.Miniboss = 9`, variation 2).
//!
//! The Philippines boss: an invincible-reviving super-soldier who fires siege
//! rockets, tosses grenades, super-jumps with ground-slam shockwaves, calls
//! airstrike bombardments, and can only be permanently defeated by knocking him
//! off the cliff into the pit (triggering slow-motion fall and mission victory).

use std::collections::VecDeque;

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use super::{BossFightRes, BossIo, InteractiveSprites, Z_BOSS_BIG, ground_top_at};
use crate::audio::{Sfx, emit_sfx};
use crate::bombardment::Bomb;
use crate::doodads::{BlindPulse, MookKind, launch_medium_grenade};
use crate::enemies::EnemyRocket;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, StrikeBox,
    UnitBlast,
};
use crate::scenes::{Acting, Role, Stance};
use crate::terrain::{CellDamageResult, TerrainGrid, crush_terrain_cell, move_and_collide};
use crate::triggers::TriggerRuntime;
use crate::vfx::{CameraShake, VfxEvent, emit_vfx, next_unit};

/// `DolphLundrenSoldier` prefab initial health (`health = 110`).
pub const DOLF_INITIAL_HP: i32 = 110;
/// `90 + 30 * HeroController.GetPlayersPlayingCount()` (single-player = 120).
pub const DOLF_REVIVE_HP: i32 = 120;

const HALF_WIDTH: f32 = 12.0;
const BODY_HEIGHT: f32 = 18.0;
const HEAD_HEIGHT: f32 = 26.0;
const MOVE_SPEED: f32 = 95.0;
const JUMP_FORCE: f32 = 260.0;
const SUPER_JUMP_VY: f32 = 440.0;
const GRAVITY: f32 = 1100.0;
const MAX_FALL_SPEED: f32 = -660.0;
const FIRE_RATE: f32 = 0.33;
const ATTACK_TIME: f32 = 2.3;
const SPECIAL_ACTION_TIME: f32 = 1.0;
const GRENADE_SPEED_M: f32 = 0.007;
const BODY_CELL: f32 = 48.0;
const GUN_CELL: f32 = 64.0;
const BODY_OFFSET_Y: f32 = 24.0;
const GUN_LOCAL_X: f32 = -3.0;
const GUN_LOCAL_Y: f32 = 8.0;
const GLOW_LOCAL_X: f32 = 4.9;
const GLOW_LOCAL_Y: f32 = -5.2;
const PIT_KILL_Y: f32 = -48.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlowMoState {
    NotStarted,
    Slowing,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DolfAction {
    Wait(f32),
    GreetPlayer,
    FaceLeft(f32),
    FaceRight(f32),
    Move {
        target_col: i32,
        duration: f32,
    },
    Fire(f32),
    UseSpecial(f32),
    UseSpecial2 {
        target_col: i32,
        target_row: i32,
        duration: f32,
    },
    UseSpecial3(f32),
}

#[derive(Component, Debug)]
pub struct DolfBoss {
    pub feet: Vec2,
    pub vel: Vec2,
    pub x_blast: f32,
    pub facing: f32,
    pub grounded: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub bonus_health: f32,
    pub invulnerable: bool,
    pub alerted: bool,
    pub dead: bool,
    pub victory_triggered: bool,

    // Revive state (`DolphLundrenSoldier.Update`)
    pub death_down_time: f32,
    pub death_count: u32,
    pub revive_time: f32,
    revive_roar_frame: u32,
    get_up_quick: bool,
    has_laughed: bool,
    has_rumbled: bool,

    // Weapon / Siege state
    siege_frame: u32,
    siege_counter: f32,
    fire_delay: f32,
    fire_counter: f32,
    gun_frame: u32,
    gun_counter: f32,
    beep_counter: f32,
    beep_count: u32,
    glow_on: bool,
    has_announced_siege: bool,

    // Special / SuperJump / Airstrike state
    using_special: bool,
    using_special2: bool,
    using_special3: bool,
    is_holding_super_jump: bool,
    super_jumping: bool,
    super_jump_counter: f32,
    jump_charge_counter: f32,
    has_reached_apex: bool,
    crouch_time: f32,
    jump_held_time: f32,

    // AI state (`DolfLundgrenAI`)
    pub center_x: f32,
    pub damage_pressure: i32,
    move_count: u32,
    possible_move_back_count: u32,
    revive_count: u32,
    want_to_jump_to_safety: bool,
    blind_time: f32,
    action_queue: VecDeque<DolfAction>,
    bombardment_positions: VecDeque<Vec2>,
    bombardment_counter: f32,

    // Animation & effects
    frame: u32,
    anim_counter: f32,
    hurt_flash: f32,
    slow_state: SlowMoState,
    rng: u32,
}

impl DolfBoss {
    pub fn health_percentage(&self) -> f32 {
        if self.dead {
            0.0
        } else {
            (self.hp.max(0) as f32 / self.max_hp.max(1) as f32).clamp(0.0, 1.0)
        }
    }

    #[cfg(test)]
    pub fn is_downed(&self) -> bool {
        !self.dead && self.hp <= 0
    }

    #[cfg(test)]
    pub fn is_reviving(&self) -> bool {
        !self.dead && self.revive_time > 0.0
    }

    pub fn damage(&mut self, mut amount: i32, knock_x: f32, knock_y: f32) -> bool {
        if self.dead || self.invulnerable {
            return false;
        }
        if self.bonus_health > amount as f32 {
            self.bonus_health -= amount as f32;
            amount = 0;
        }
        self.damage_pressure += amount;
        self.hp -= amount;
        self.hurt_flash = 0.10;
        self.x_blast = (self.x_blast + knock_x * 0.5).clamp(-10.0, 10.0);
        if self.hp <= 0 {
            self.vel.y = (self.vel.y + knock_y * 0.2).clamp(-20_000.0, 300.0);
            self.glow_on = false;
        }
        if self.hp < -100 {
            self.invulnerable = true;
        }
        true
    }

    fn rand_unit(&mut self) -> f32 {
        next_unit(&mut self.rng)
    }

    fn body_rect(&self) -> Rect {
        Rect::from_center_half_size(
            self.feet + Vec2::new(0.0, BODY_HEIGHT * 0.7),
            Vec2::new(HALF_WIDTH, BODY_HEIGHT * 0.8),
        )
    }
}

#[derive(Component)]
pub struct DolfGun(pub Entity);

#[derive(Component)]
pub struct DolfGlow(pub Entity);

fn body_frame(col: u32, row_0: u32) -> Rect {
    let x = col as f32 * BODY_CELL;
    let y = row_0 as f32 * BODY_CELL;
    Rect::new(x, y, x + BODY_CELL, y + BODY_CELL)
}

fn gun_frame(col: u32) -> Rect {
    let x = col as f32 * GUN_CELL;
    Rect::new(x, 0.0, x + GUN_CELL, GUN_CELL)
}

/// Spawns `DolphLundrenSoldier` (`DoodadType.Miniboss = 9`, variation 2).
pub fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    cell: (i32, i32),
    pos: Vec2,
    z: f32,
) -> Entity {
    let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
    let boss = DolfBoss {
        feet,
        vel: Vec2::ZERO,
        x_blast: 0.0,
        facing: -1.0,
        grounded: true,
        hp: DOLF_INITIAL_HP,
        max_hp: DOLF_INITIAL_HP,
        bonus_health: 0.0,
        invulnerable: false,
        alerted: false,
        dead: false,
        victory_triggered: false,
        death_down_time: 0.0,
        death_count: 0,
        revive_time: 0.0,
        revive_roar_frame: 0,
        get_up_quick: false,
        has_laughed: false,
        has_rumbled: false,
        siege_frame: 0,
        siege_counter: 0.0,
        fire_delay: 0.0,
        fire_counter: 0.0,
        gun_frame: 0,
        gun_counter: 0.0,
        beep_counter: 0.0,
        beep_count: 0,
        glow_on: false,
        has_announced_siege: false,
        using_special: false,
        using_special2: false,
        using_special3: false,
        is_holding_super_jump: false,
        super_jumping: false,
        super_jump_counter: 0.0,
        jump_charge_counter: 0.4,
        has_reached_apex: false,
        crouch_time: 0.0,
        jump_held_time: 0.0,
        center_x: feet.x,
        damage_pressure: 0,
        move_count: 0,
        possible_move_back_count: 0,
        revive_count: 0,
        want_to_jump_to_safety: false,
        blind_time: 0.0,
        action_queue: VecDeque::new(),
        bombardment_positions: VecDeque::new(),
        bombardment_counter: 0.0,
        frame: 0,
        anim_counter: 0.0,
        hurt_flash: 0.0,
        slow_state: SlowMoState::NotStarted,
        rng: (cell.0 as u32).wrapping_mul(2654435761) ^ (cell.1 as u32).wrapping_mul(40503) | 1,
    };

    let entity = commands
        .spawn((
            Sprite {
                image: sprites.dolf_body.clone(),
                rect: Some(body_frame(0, 0)),
                custom_size: Some(Vec2::splat(BODY_CELL)),
                flip_x: true,
                ..default()
            },
            Transform::from_xyz(feet.x, feet.y + BODY_OFFSET_Y, z),
            Role(cell),
            boss,
        ))
        .id();

    commands.entity(entity).with_children(|p| {
        p.spawn((
            Sprite {
                image: sprites.dolf_gun.clone(),
                rect: Some(gun_frame(0)),
                custom_size: Some(Vec2::splat(GUN_CELL)),
                flip_x: true,
                ..default()
            },
            Transform::from_xyz(-GUN_LOCAL_X, GUN_LOCAL_Y, 0.02),
            DolfGun(entity),
        ));
        p.spawn((
            Sprite {
                image: sprites.dolf_glow.clone(),
                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            Transform::from_xyz(-GLOW_LOCAL_X, GLOW_LOCAL_Y, 0.04),
            Visibility::Hidden,
            DolfGlow(entity),
        ));
    });

    entity
}

fn ground_below(grid: &TerrainGrid, x: f32, y: f32) -> f32 {
    let tx_l = ((x - 4.5 + TILE * 0.5) / TILE).floor() as i32;
    let tx_r = ((x + 4.5 + TILE * 0.5) / TILE).floor() as i32;
    let start_row = ((y + 12.0 + TILE * 0.5) / TILE).floor() as i32;
    let mut best = -200.0f32;
    for tx in tx_l..=tx_r {
        for ty in (0..=start_row).rev() {
            if grid.is_solid(tx, ty) {
                let top = ty as f32 * TILE + TILE * 0.5;
                if top <= y + 14.0 && top > best {
                    best = top;
                }
                break;
            }
        }
    }
    best
}

fn has_ground_column(grid: &TerrainGrid, x: f32) -> bool {
    let col = ((x + TILE * 0.5) / TILE).floor() as i32;
    if col < 0 || col as usize >= grid.width {
        return false;
    }
    (0..grid.height as i32).any(|row| grid.is_solid(col, row))
}

fn is_visible(cam: Vec2, pos: Vec2, margin_x: f32, margin_y: f32) -> bool {
    (pos.x - cam.x).abs() <= 240.0 + margin_x && (pos.y - cam.y).abs() <= 135.0 + margin_y
}

fn crush_cell(io: &mut BossIo, col: i32, row: i32) {
    if col >= 0
        && row >= 0
        && io.grid.is_solid(col, row)
        && let Some(hp) = io.terrain_hp.as_deref_mut()
        && crush_terrain_cell(&mut io.grid, hp, col as usize, row as usize, 10)
            != CellDamageResult::None
        && let Some(d) = io.dirty.as_deref_mut()
    {
        d.0 = true;
    }
}

fn start_bombardment(boss: &mut DolfBoss, hero_feet: Option<Vec2>) {
    boss.bombardment_counter = 0.0;
    boss.bombardment_positions.clear();
    let Some(hero) = hero_feet else {
        return;
    };
    if (hero.x - boss.feet.x).abs() > 300.0 || (hero.y - boss.feet.y).abs() > 300.0 {
        return;
    }
    for i in -5..=5 {
        boss.bombardment_positions
            .push_back(hero + Vec2::new(i as f32 * 48.0, 0.0));
    }
}

fn make_land_blast(
    boss: &mut DolfBoss,
    io: &mut BossIo,
    shake: &mut Option<ResMut<CameraShake>>,
    hero_feet: Option<Vec2>,
) {
    let blast_pos = Vec2::new(boss.feet.x, boss.feet.y + 16.0);
    io.booms.write(Explosion {
        pos: blast_pos,
        radius: 32.0,
        damage: 25,
        units: UnitBlast::new(32.0, 20.0, 150.0, 90.0),
        ..default()
    });
    if let Some(eb) = io.enemy_booms.as_deref_mut() {
        eb.write(EnemyExplosion {
            pos: blast_pos,
            radius: 32.0,
            damage: 25,
        });
    }
    let base_col = ((blast_pos.x + TILE * 0.5) / TILE).floor() as i32;
    let base_row = ((blast_pos.y + TILE * 0.5) / TILE).floor() as i32;
    for dc in -3..=3 {
        for dr in -3..=3 {
            let cell_pos = Vec2::new((base_col + dc) as f32 * TILE, (base_row + dr) as f32 * TILE);
            if cell_pos.distance(blast_pos) <= 56.0 {
                crush_cell(io, base_col + dc, base_row + dr);
            }
        }
    }
    emit_vfx(
        &mut io.vfx,
        VfxEvent::Explosion {
            pos: boss.feet + Vec2::Y * 4.0,
            radius: 40.0,
        },
    );
    if let Some(s) = shake.as_deref_mut() {
        s.trauma = s.trauma.max(0.85);
    }
    emit_sfx(&mut io.sfx, Sfx::SatanStomp);
    if hero_feet
        .is_some_and(|h| (h.x - boss.feet.x).abs() < 48.0 && (h.y - boss.feet.y).abs() < 48.0)
    {
        emit_sfx(&mut io.sfx, Sfx::DolfLand);
    }
    boss.crouch_time = 0.33;
}

fn do_alerted_think(boss: &mut DolfBoss, grid: &TerrainGrid, hero_feet: Option<Vec2>, cam: Vec2) {
    if !is_visible(cam, boss.feet + Vec2::Y * 10.0, 36.0, 36.0) {
        boss.action_queue.push_back(DolfAction::Wait(0.3));
        return;
    }
    let col = ((boss.feet.x + TILE * 0.5) / TILE).floor() as i32;
    let row = ((boss.feet.y + TILE * 0.5) / TILE).floor() as i32;
    let too_close = hero_feet
        .is_some_and(|h| (h.x - boss.feet.x).abs() < 36.0 && (h.y - boss.feet.y).abs() < 36.0);
    if too_close && boss.rand_unit() < 0.55 {
        boss.super_jumping = true;
        boss.jump_charge_counter = 0.3;
        let r1 = boss.rand_unit();
        let target_col = if r1 < 0.8 {
            col
        } else if has_ground_column(grid, boss.feet.x - 32.0) && boss.rand_unit() < 0.8 {
            col - 1
        } else {
            col + 1
        };
        boss.action_queue.push_back(DolfAction::UseSpecial2 {
            target_col,
            target_row: row + 6,
            duration: 2.5,
        });
        return;
    }

    if let Some(hero) = hero_feet {
        let hero_on_facing = (hero.x - boss.feet.x) * boss.facing >= 0.0;
        if !hero_on_facing {
            if hero.x < boss.feet.x {
                boss.action_queue.push_back(DolfAction::FaceLeft(0.1));
            } else {
                boss.action_queue.push_back(DolfAction::FaceRight(0.1));
            }
            let wait = 0.5 + boss.rand_unit() * 0.5;
            boss.action_queue.push_back(DolfAction::Wait(wait));
            return;
        }
    }

    let dir = boss.facing.signum() as i32;
    let wall_ahead_low = grid.is_solid(col + dir, row) || grid.is_solid(col + dir * 2, row);
    let wall_ahead_hi = grid.is_solid(col + dir, row + 1) || grid.is_solid(col + dir * 2, row + 1);
    if !wall_ahead_low && !wall_ahead_hi && boss.rand_unit() < 0.5 {
        boss.action_queue
            .push_back(DolfAction::UseSpecial(SPECIAL_ACTION_TIME));
        let wait = 0.75 + boss.rand_unit() * 0.75;
        boss.action_queue.push_back(DolfAction::Wait(wait));
        return;
    }

    if boss.rand_unit() < 0.6 {
        boss.action_queue.push_back(DolfAction::Fire(ATTACK_TIME));
        let wait = 0.75 + boss.rand_unit() * 0.75;
        boss.action_queue.push_back(DolfAction::Wait(wait));
        return;
    }

    boss.possible_move_back_count += 1;
    let hero_near_150 = hero_feet
        .is_some_and(|h| (h.x - boss.feet.x).abs() < 150.0 && (h.y - boss.feet.y).abs() < 150.0);
    if (boss.possible_move_back_count % 2 == 1 && hero_near_150) || boss.damage_pressure > 32 {
        if boss.damage_pressure > 32 {
            boss.damage_pressure = 0;
        }
        if has_ground_column(grid, boss.center_x + 176.0)
            || has_ground_column(grid, boss.center_x + 192.0)
        {
            boss.center_x += 96.0;
        }
    }

    boss.move_count += 1;
    let target_x = match boss.move_count % 4 {
        0 => boss.center_x - 64.0,
        1 => {
            if has_ground_column(grid, boss.center_x + 64.0) {
                boss.center_x + 64.0
            } else {
                boss.center_x - 16.0
            }
        }
        2 => boss.center_x - 32.0,
        _ => {
            if has_ground_column(grid, boss.center_x + 32.0) {
                boss.center_x + 32.0
            } else {
                boss.center_x - 16.0
            }
        }
    };
    let target_col = ((target_x + TILE * 0.5) / TILE).floor() as i32;
    boss.action_queue.push_back(DolfAction::Move {
        target_col,
        duration: 3.0,
    });
}

fn on_revived(boss: &mut DolfBoss, grid: &TerrainGrid) {
    boss.revive_count += 1;
    boss.action_queue.clear();
    boss.action_queue.push_back(DolfAction::Wait(1.0));
    let shifted = (boss.feet.x / TILE).floor() * TILE + 92.0;
    if shifted > boss.center_x {
        if has_ground_column(grid, shifted) {
            boss.center_x = shifted;
        }
    } else if has_ground_column(grid, boss.center_x + 92.0) {
        boss.center_x += 92.0;
    }
    if boss.revive_count < 3 || boss.revive_count % 2 == 1 {
        boss.want_to_jump_to_safety = true;
    }
    let row = ((boss.feet.y + TILE * 0.5) / TILE).floor() as i32;
    if boss.want_to_jump_to_safety {
        let target_col = ((boss.center_x + TILE * 0.5) / TILE).floor() as i32;
        boss.action_queue.push_back(DolfAction::UseSpecial2 {
            target_col,
            target_row: row + 32,
            duration: 4.0,
        });
    } else {
        boss.action_queue.push_back(DolfAction::UseSpecial3(2.0));
    }
}

/// Player bullets, explosions, and flashbangs hitting Dolf.
#[allow(clippy::too_many_arguments)]
pub fn strike_dolf(
    mut commands: Commands,
    mut booms: Local<MessageCursor<Explosion>>,
    mut blinds: Local<MessageCursor<BlindPulse>>,
    all_booms: Option<Res<Messages<Explosion>>>,
    all_blinds: Option<Res<Messages<BlindPulse>>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    cam_q: Query<&Transform, With<ParallaxCamera>>,
    mut dolfs: Query<&mut DolfBoss>,
    shots: Query<(Entity, &Bullet, &Transform, Option<&StrikeBox>)>,
) {
    let explosions: Vec<Explosion> = all_booms
        .as_deref()
        .map_or(vec![], |m| booms.read(m).copied().collect());
    let blind_pulses: Vec<BlindPulse> = all_blinds
        .as_deref()
        .map_or(vec![], |m| blinds.read(m).copied().collect());
    let cam = cam_q.single().ok().map(|t| t.translation.truncate());

    for mut boss in &mut dolfs {
        if boss.dead {
            continue;
        }
        let body = boss.body_rect();
        let center = body.center();
        let visible = cam.is_none_or(|c| is_visible(c, boss.feet + Vec2::Y * 10.0, 24.0, 32.0));

        for pulse in &blind_pulses {
            if center.distance(pulse.pos) <= pulse.reach + HALF_WIDTH {
                boss.blind_time = 1.8;
                boss.action_queue.clear();
                let wait = 1.0 + boss.rand_unit();
                boss.action_queue.push_back(DolfAction::Wait(wait));
            }
        }

        if !visible {
            continue;
        }

        for boom in &explosions {
            let delta = center - boom.pos;
            let dist = delta.length();
            if dist <= boom.radius + HALF_WIDTH {
                let falloff = (1.0 - dist / (boom.radius + HALF_WIDTH + 8.0)).clamp(0.25, 1.0);
                let dmg = ((boom.damage as f32) * falloff).ceil() as i32;
                let dir_x = if delta.x.abs() > 1.0 {
                    delta.x.signum()
                } else {
                    1.0
                };
                if boss.damage(dmg, dir_x * boom.units.force * 0.5, boom.units.lift) {
                    emit_sfx(&mut sfx, Sfx::DolfHit);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::Blood {
                            kind: MookKind::BigGuy,
                            pos: center,
                            count: 6,
                            force: 80.0,
                            vel: Vec2::new(dir_x * 60.0, 40.0),
                        },
                    );
                }
            }
        }

        for (entity, bullet, tf, strike) in &shots {
            let pos = tf.translation.truncate();
            let hit = if let Some(s) = strike {
                let b_rect = Rect::from_center_half_size(pos, s.half);
                !body.intersect(b_rect).is_empty()
            } else {
                body.contains(pos)
            };
            if hit {
                let knock_x = bullet.vel.x.signum() * 30.0;
                if boss.damage(bullet.def.damage.max(1), knock_x, 80.0) {
                    emit_sfx(&mut sfx, Sfx::DolfHit);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::Blood {
                            kind: MookKind::BigGuy,
                            pos,
                            count: 4,
                            force: 60.0,
                            vel: bullet.vel * 0.2,
                        },
                    );
                }
                if strike.is_none() {
                    commands.entity(entity).despawn();
                }
            }
        }
    }
}

/// Drives Dolf's AI, scripted cutscene orders, weapons, revives, slow-mo pit fall,
/// animations, and victory trigger.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_dolf(
    mut commands: Commands,
    time: Res<Time>,
    _level: Res<LevelData>,
    mut io: BossIo,
    mut res: BossFightRes,
    mut triggers: Option<ResMut<TriggerRuntime>>,
    mut shake: Option<ResMut<CameraShake>>,
    cam_q: Query<
        &Transform,
        (
            With<ParallaxCamera>,
            Without<DolfBoss>,
            Without<DolfGun>,
            Without<DolfGlow>,
        ),
    >,
    hero_q: Query<
        (&Transform, Option<&PlayerIntro>, &PlayerLife),
        (
            With<Player>,
            Without<DolfBoss>,
            Without<DolfGun>,
            Without<DolfGlow>,
        ),
    >,
    mut dolfs: Query<
        (
            Entity,
            &mut DolfBoss,
            &mut Transform,
            &mut Sprite,
            Option<&mut Acting>,
        ),
        (Without<DolfGun>, Without<DolfGlow>),
    >,
    mut guns: Query<(&DolfGun, &mut Transform, &mut Sprite, &mut Visibility), Without<DolfGlow>>,
    mut glows: Query<(&DolfGlow, &mut Transform, &mut Visibility), Without<DolfGun>>,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let hero_feet = hero_q.single().ok().and_then(|(tf, intro, life)| {
        let waiting = intro.is_some_and(|i| i.pending);
        (!waiting && !life.dead)
            .then(|| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
    });
    let cam = cam_q
        .single()
        .ok()
        .map(|t| t.translation.truncate())
        .or(hero_feet)
        .unwrap_or(Vec2::ZERO);

    for (entity, mut boss, mut tf, mut sprite, mut acting) in &mut dolfs {
        if boss.dead {
            continue;
        }
        boss.hurt_flash = (boss.hurt_flash - dt).max(0.0);
        boss.bonus_health = (boss.bonus_health - dt * DOLF_REVIVE_HP as f32 * 0.25).max(0.0);
        boss.blind_time = (boss.blind_time - dt).max(0.0);

        // Run active airstrike bombardment queue (`DolfLundgrenAI.RunBombardment`).
        if !boss.bombardment_positions.is_empty() {
            boss.bombardment_counter -= dt;
            if boss.bombardment_counter <= 0.0 {
                boss.bombardment_counter += 1.0;
                if let Some(target) = boss.bombardment_positions.pop_front() {
                    Bomb::Shell.send(&mut commands, res.doodad_sprites.as_deref(), target);
                }
            }
        }

        // Revive animation & timer (`DolphLundrenSoldier.Update`).
        let ground_y = ground_below(&io.grid, boss.feet.x, boss.feet.y);
        if boss.revive_time > 0.0 {
            let speed_mul = if boss.get_up_quick { 2.5 } else { 1.0 };
            boss.revive_time -= dt * speed_mul;
            boss.hp = DOLF_REVIVE_HP;
            boss.max_hp = DOLF_REVIVE_HP;
            if boss.revive_time <= 0.0 {
                on_revived(&mut boss, &io.grid);
                if boss.death_count == 1
                    && let Some(rt) = triggers.as_deref_mut()
                {
                    rt.release_boss_view(cam);
                }
            }
        }

        // Knocked down -> revive after 2.0 s on solid ground.
        if boss.hp <= 0 {
            boss.death_down_time += dt;
            if boss.death_down_time > 2.0 && ground_y > boss.feet.y - 1.0 {
                boss.invulnerable = false;
                boss.death_count += 1;
                boss.death_down_time = 0.0;
                boss.hp = DOLF_REVIVE_HP;
                boss.max_hp = DOLF_REVIVE_HP;
                boss.bonus_health = DOLF_REVIVE_HP as f32 * 0.5;
                boss.revive_time = 1.7;
                boss.revive_roar_frame = 0;
                boss.has_laughed = false;
                boss.has_rumbled = false;
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::HotFlash {
                        pos: boss.feet + Vec2::Y * 12.0,
                        strength: 1.0,
                    },
                );
                boss.get_up_quick = boss.death_count > 1
                    && hero_feet.is_some_and(|h| {
                        (h.x - boss.feet.x).abs() < 64.0 && (h.y - boss.feet.y).abs() < 64.0
                    });
                if !boss.get_up_quick {
                    boss.has_rumbled = true;
                    emit_sfx(&mut io.sfx, Sfx::BassDrop);
                } else {
                    emit_sfx(&mut io.sfx, Sfx::DolfRise);
                }
                if boss.death_count == 1 {
                    if is_visible(cam, boss.feet, -32.0, -32.0) {
                        if let Some(rt) = triggers.as_deref_mut() {
                            rt.boss_view = Some(boss.feet + Vec2::Y * 24.0);
                            rt.view.ease_to(0.5, 2.0);
                        }
                    } else {
                        boss.death_count = boss.death_count.saturating_sub(1);
                    }
                }
            }
        }

        // Inputs for this frame.
        let mut move_dir = 0.0f32;
        let mut want_jump = false;
        let mut want_fire = false;
        let mut want_special1 = false;
        let mut want_special2 = false;
        let mut want_special3 = false;

        if boss.hp > 0 && boss.revive_time <= 0.0 {
            if let Some(act) = acting.as_deref_mut() {
                let stance = Stance {
                    feet: boss.feet,
                    facing: boss.facing,
                    grounded: boss.grounded,
                    half_width: Some(HALF_WIDTH),
                };
                if let Some(deed) = act.step(&io.grid, stance, dt) {
                    if deed.side != 0.0 {
                        boss.facing = deed.side.signum();
                    }
                    if act.is_alerted && !boss.alerted {
                        boss.alerted = true;
                        emit_sfx(&mut io.sfx, Sfx::DolfGreet);
                    }
                    if deed.fires {
                        want_fire = true;
                    }
                    if deed.greets {
                        emit_sfx(&mut io.sfx, Sfx::DolfGreet);
                    }
                    if deed.laughs {
                        emit_sfx(&mut io.sfx, Sfx::DolfLaugh);
                    }
                } else {
                    commands.entity(entity).remove::<Acting>();
                }
            } else {
                // Autonomous `DolfLundgrenAI`.
                if !boss.alerted {
                    if is_visible(cam, boss.feet, -64.0, -64.0) && hero_feet.is_some() {
                        boss.alerted = true;
                        boss.action_queue.clear();
                        boss.action_queue.push_back(DolfAction::GreetPlayer);
                        boss.action_queue.push_back(DolfAction::Wait(2.0));
                    }
                } else if boss.crouch_time > 0.0 {
                    boss.crouch_time -= dt;
                    want_special2 = true;
                } else {
                    if boss.action_queue.is_empty() {
                        do_alerted_think(&mut boss, &io.grid, hero_feet, cam);
                    }
                    let col = ((boss.feet.x + TILE * 0.5) / TILE).floor() as i32;
                    let row = ((boss.feet.y + TILE * 0.5) / TILE).floor() as i32;
                    let mut pop_action = false;
                    if let Some(mut front) = boss.action_queue.pop_front() {
                        match &mut front {
                            DolfAction::Wait(t) => {
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::GreetPlayer => {
                                emit_sfx(&mut io.sfx, Sfx::DolfGreet);
                                pop_action = true;
                            }
                            DolfAction::FaceLeft(t) => {
                                boss.facing = -1.0;
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::FaceRight(t) => {
                                boss.facing = 1.0;
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::Fire(t) => {
                                want_fire = true;
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::UseSpecial(t) => {
                                want_special1 = true;
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::UseSpecial3(t) => {
                                want_special3 = true;
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::Move {
                                target_col,
                                duration,
                            } => {
                                let tcol = *target_col;
                                *duration -= dt;
                                move_dir = if tcol < col {
                                    -1.0
                                } else if tcol > col {
                                    1.0
                                } else {
                                    boss.facing
                                };
                                boss.facing = move_dir;
                                let step_c = col + move_dir as i32;
                                let blocked = io.grid.is_solid(step_c, row)
                                    || io.grid.is_solid(step_c, row + 1);
                                if blocked {
                                    let tall = io.grid.is_solid(step_c, row + 2)
                                        || io.grid.is_solid(step_c, row + 3);
                                    if !tall {
                                        want_jump = true;
                                    } else if boss.grounded {
                                        boss.jump_charge_counter = 0.4;
                                        boss.super_jumping = true;
                                    }
                                } else if boss.grounded && !io.grid.is_solid(step_c, row - 1) {
                                    want_jump = true;
                                    boss.jump_held_time = 0.06;
                                }
                                if *duration <= 0.0 || col == tcol {
                                    pop_action = true;
                                }
                            }
                            DolfAction::UseSpecial2 {
                                target_col,
                                target_row,
                                duration,
                            } => {
                                let (tcol, trow) = (*target_col, *target_row);
                                *duration -= dt;
                                if boss.jump_charge_counter > 0.0 {
                                    want_special2 = true;
                                    boss.jump_charge_counter -= dt;
                                    if boss.jump_charge_counter <= 0.0 {
                                        boss.super_jumping = true;
                                        boss.super_jump_counter = 0.35;
                                        boss.has_reached_apex = false;
                                    }
                                } else {
                                    boss.super_jump_counter -= dt;
                                    if row < trow
                                        && !boss.has_reached_apex
                                        && boss.super_jump_counter > 0.0
                                    {
                                        want_jump = true;
                                        boss.vel.y = SUPER_JUMP_VY;
                                        if col < tcol {
                                            move_dir = 1.0;
                                        }
                                    } else {
                                        boss.super_jumping = false;
                                        boss.has_reached_apex = true;
                                        boss.want_to_jump_to_safety = false;
                                    }
                                }
                                if *duration <= 0.0 && boss.grounded {
                                    pop_action = true;
                                }
                            }
                        }
                        if !pop_action {
                            boss.action_queue.push_front(front);
                        }
                    }
                }
            }
        }

        if boss.jump_held_time > 0.0 {
            boss.jump_held_time -= dt;
            want_jump = true;
        }

        // Start specials.
        if want_special1 && !boss.using_special && boss.hp > 0 {
            boss.using_special = true;
            boss.frame = 0;
            boss.anim_counter = 0.0;
        }
        boss.using_special2 = want_special2 && boss.hp > 0;
        if want_special3 && !boss.using_special3 && boss.hp > 0 {
            boss.using_special3 = true;
            boss.frame = 0;
            boss.anim_counter = 0.0;
        }

        // Super jump takeoff VFX & SFX.
        if boss.is_holding_super_jump && boss.vel.y > 200.0 {
            boss.is_holding_super_jump = false;
            emit_vfx(
                &mut io.vfx,
                VfxEvent::Explosion {
                    pos: boss.feet + Vec2::Y * 4.0,
                    radius: 24.0,
                },
            );
            if let Some(s) = shake.as_deref_mut() {
                s.trauma = s.trauma.max(0.5);
            }
            emit_sfx(&mut io.sfx, Sfx::DolfDash);
            emit_sfx(&mut io.sfx, Sfx::DolfJump);
        }

        // Siege firing logic (`DolphLundrenSoldier.RunFiring`).
        boss.fire_delay = (boss.fire_delay - dt).max(0.0);
        if want_fire && boss.hp > 0 && boss.revive_time <= 0.0 {
            if !boss.has_announced_siege {
                boss.has_announced_siege = true;
                emit_sfx(&mut io.sfx, Sfx::DolfSiege);
            }
            if boss.siege_frame < 3 || boss.fire_delay > 0.0 {
                boss.beep_counter += dt;
                if boss.beep_counter > 0.067 {
                    boss.beep_counter -= 0.067;
                    boss.beep_count += 1;
                    boss.gun_frame = 6 + (boss.beep_count % 2);
                    boss.glow_on = boss.beep_count.is_multiple_of(2);
                    if boss.glow_on {
                        emit_sfx(&mut io.sfx, Sfx::TargetBeep);
                    }
                }
            }
            if boss.siege_frame < 3 {
                boss.siege_counter += dt;
                if boss.siege_counter > 0.0667 {
                    boss.siege_counter -= 0.0667;
                    boss.siege_frame += 1;
                    if boss.siege_frame == 3 {
                        boss.fire_delay = 0.5;
                    }
                }
            } else if boss.fire_delay <= 0.0 {
                boss.glow_on = false;
                boss.fire_counter += dt;
                if boss.fire_counter >= FIRE_RATE {
                    boss.fire_counter -= FIRE_RATE;
                    boss.gun_frame = 3;
                    let y_spd = boss.rand_unit() * 45.0 - 15.0;
                    let from = Vec3::new(
                        boss.feet.x + boss.facing * 17.0,
                        boss.feet.y + 18.0,
                        Z_BOSS_BIG + 0.1,
                    );
                    let vel = Vec2::new(boss.facing * 160.0, y_spd);
                    let rocket_img = res
                        .doodad_sprites
                        .as_deref()
                        .map_or_else(default, |s| s.enemy_rocket.clone());
                    EnemyRocket::new(vel, 1.3).launch(&mut commands, rocket_img, from);
                    emit_sfx(&mut io.sfx, Sfx::Rocket);
                }
            }
        } else {
            boss.beep_count = 0;
            boss.glow_on = false;
            if boss.siege_frame > 0 {
                boss.has_announced_siege = false;
                boss.siege_counter += dt;
                if boss.siege_counter > 0.0667 {
                    boss.siege_counter -= 0.0667;
                    boss.siege_frame -= 1;
                }
            }
        }

        // Gun recoil decay (`DolphLundrenSoldier.RunGun`).
        if boss.grounded && boss.gun_frame > 0 && boss.gun_frame <= 3 {
            boss.gun_counter += dt;
            if boss.gun_counter > 0.0334 {
                boss.gun_counter -= 0.0334;
                boss.gun_frame -= 1;
            }
        }

        // Physics & movement.
        if boss.using_special2 || boss.using_special3 {
            boss.vel.x = 0.0;
            boss.x_blast = 0.0;
        } else if boss.hp > 0 && boss.revive_time <= 0.0 && !want_fire {
            boss.vel.x = move_dir * MOVE_SPEED + boss.x_blast;
        } else {
            boss.vel.x = boss.x_blast;
        }
        boss.x_blast *= (1.0 - dt * 6.0).max(0.0);

        if want_jump && boss.grounded && boss.vel.y < JUMP_FORCE {
            boss.vel.y = JUMP_FORCE;
            boss.grounded = false;
        }
        boss.vel.y = (boss.vel.y - GRAVITY * dt).max(MAX_FALL_SPEED);

        // Crush terrain when pinched or jumping (`DolphLundrenSoldier.Update` & `DolfLundgrenAI.GetInput`).
        let col = ((boss.feet.x + TILE * 0.5) / TILE).floor() as i32;
        let row = ((boss.feet.y + 6.0 + TILE * 0.5) / TILE).floor() as i32;
        if io.grid.is_solid(col - 1, row) && io.grid.is_solid(col + 1, row) {
            crush_cell(&mut io, col - 1, row);
            crush_cell(&mut io, col + 1, row);
        }
        if want_jump || boss.super_jumping {
            crush_cell(&mut io, col, row + 1);
            crush_cell(&mut io, col - boss.facing.signum() as i32, row + 1);
            crush_cell(&mut io, col + boss.facing.signum() as i32, row + 1);
        }
        let head_row = ((boss.feet.y + HEAD_HEIGHT - 4.0 + TILE * 0.5) / TILE).floor() as i32;
        if !boss.grounded
            && io.grid.is_solid(col, row + 1)
            && !io
                .grid
                .is_solid(col + boss.facing.signum() as i32, head_row)
            && io.grid.is_solid(col + boss.facing.signum() as i32, row)
        {
            crush_cell(&mut io, col + boss.facing.signum() as i32, row);
        }

        let prev_vy = boss.vel.y;
        let was_grounded = boss.grounded;
        let (new_feet, hit_x, hit_y) = move_and_collide(
            &io.grid,
            boss.feet,
            Vec2::new(HALF_WIDTH * 0.75, BODY_HEIGHT * 0.5),
            boss.vel * dt,
        );
        boss.feet = new_feet;
        if hit_x {
            boss.vel.x = 0.0;
        }
        if hit_y {
            if boss.vel.y <= 0.0 {
                boss.grounded = true;
            }
            boss.vel.y = 0.0;
        } else {
            boss.grounded = false;
        }
        if boss.grounded && !was_grounded && prev_vy < -330.0 {
            make_land_blast(&mut boss, &mut io, &mut shake, hero_feet);
        }

        // Pit fall slow-motion (`DolphLundrenSoldier.Update`: `SlomMoState`).
        let ground_now = ground_below(&io.grid, boss.feet.x, boss.feet.y);
        match boss.slow_state {
            SlowMoState::NotStarted => {
                if boss.vel.y < -100.0
                    && boss.feet.y > ground_now
                    && ground_now <= 0.0
                    && boss.feet.y < 100.0
                {
                    boss.slow_state = SlowMoState::Slowing;
                    if let Some(rt) = triggers.as_deref_mut() {
                        rt.boss_view = Some(Vec2::new(boss.feet.x, 0.0));
                        rt.view.ease_to(0.667, 0.2);
                    }
                }
            }
            SlowMoState::Slowing => {
                if let Some(rt) = triggers.as_deref_mut() {
                    rt.time_scale += (0.1 - rt.time_scale) * (dt * 35.0).clamp(0.0, 1.0);
                    rt.boss_view = Some(Vec2::new(boss.feet.x, 0.0));
                }
                if boss.feet.y < 0.0 || (boss.feet.y - ground_now).abs() < 1.0 {
                    boss.slow_state = SlowMoState::Finished;
                    if let Some(rt) = triggers.as_deref_mut() {
                        rt.time_scale = 1.0;
                        rt.release_boss_view(cam);
                    }
                }
            }
            SlowMoState::Finished => {}
        }

        // Permanent death at bottom of pit (`DolphLundrenSoldier.Gib` -> `LevelFinish(Success)`).
        if boss.feet.y < PIT_KILL_Y {
            boss.dead = true;
            boss.glow_on = false;
            emit_sfx(&mut io.sfx, Sfx::DolfDeath);
            emit_vfx(
                &mut io.vfx,
                VfxEvent::Explosion {
                    pos: boss.feet + Vec2::Y * 16.0,
                    radius: 48.0,
                },
            );
            if let Some(rt) = triggers.as_deref_mut() {
                rt.time_scale = 1.0;
                rt.release_boss_view(cam);
            }
            if !boss.victory_triggered {
                boss.victory_triggered = true;
                if let Some(end) = res.extraction.as_deref_mut() {
                    end.finish_in(0.0);
                }
            }
            commands.entity(entity).despawn();
            continue;
        }

        // Animation frame selection (`DolphLundrenSoldier.Animate*`).
        let mut gun_visible = true;
        let mut gun_shift = Vec2::ZERO;
        let rect = if boss.hp <= 0 {
            gun_visible = false;
            boss.anim_counter += dt;
            if boss.anim_counter >= 0.08 {
                boss.anim_counter = 0.0;
                boss.frame = (boss.frame + 1).min(5);
            }
            body_frame(boss.frame.min(5), 2)
        } else if boss.revive_time > 0.0 {
            gun_visible = false;
            let rate = if boss.revive_time < 0.4 {
                if boss.revive_roar_frame > 4 {
                    0.033
                } else {
                    0.066
                }
            } else {
                0.066
            };
            boss.anim_counter += dt;
            if boss.anim_counter >= rate {
                boss.anim_counter -= rate;
                boss.frame = boss.frame.wrapping_add(1);
                if boss.revive_time < 0.4 {
                    boss.revive_roar_frame = (boss.revive_roar_frame + 1).min(5);
                    if !boss.has_laughed {
                        boss.has_laughed = true;
                        emit_sfx(&mut io.sfx, Sfx::DolfLaugh);
                        if let Some(s) = shake.as_deref_mut() {
                            s.trauma = s.trauma.max(0.3);
                        }
                    }
                }
            }
            if boss.revive_time < 0.4 {
                body_frame(17 + boss.revive_roar_frame.min(3), 3)
            } else if boss.revive_time < 1.0 {
                body_frame(13 + (boss.frame % 4), 3)
            } else {
                body_frame(11 + (boss.frame % 2), 3)
            }
        } else if boss.using_special {
            gun_visible = false;
            let rate = match boss.frame {
                3 | 4 => 0.025,
                5 => 0.12,
                _ => 0.0667,
            };
            boss.anim_counter += dt;
            if boss.anim_counter >= rate {
                boss.anim_counter -= rate;
                boss.frame += 1;
                if boss.frame == 5 {
                    // `DolphLundrenSoldier.UseSpecial`: toss `GrenadeEvilMedium`.
                    emit_sfx(&mut io.sfx, Sfx::DolfThrow);
                    let mut vx = 100.0 + boss.rand_unit() * 10.0;
                    let mut vy = 180.0;
                    if let Some(hero) = hero_feet {
                        let xr = (hero.x - boss.feet.x).abs();
                        let yr = (hero.y - boss.feet.y).max(0.0);
                        let mul = ((50.0 + xr * 0.7 + yr * 0.33) * GRENADE_SPEED_M).clamp(0.5, 1.5);
                        vx *= mul;
                        vy *= mul;
                    }
                    let at = boss.feet + Vec2::new(boss.facing * 18.0, 22.0);
                    launch_medium_grenade(&mut commands, at, Vec2::new(boss.facing * vx, vy));
                }
                if boss.frame >= 9 {
                    boss.frame = 0;
                    boss.using_special = false;
                }
            }
            body_frame(18 + boss.frame.min(8), 0)
        } else if boss.using_special2 {
            boss.is_holding_super_jump = true;
            boss.anim_counter += dt;
            if boss.anim_counter >= 0.0667 {
                boss.anim_counter -= 0.0667;
                boss.frame = (boss.frame + 1).min(4);
            }
            let f = boss.frame.min(4);
            gun_shift = Vec2::new(f as f32, (-(f as i32) + 1).clamp(-3, 0) as f32);
            body_frame(19 + f, 2)
        } else if boss.using_special3 {
            gun_visible = false;
            boss.anim_counter += dt;
            if boss.anim_counter >= 0.0445 {
                boss.anim_counter -= 0.0445;
                boss.frame += 1;
                if boss.frame == 11 {
                    start_bombardment(&mut boss, hero_feet);
                }
                if boss.frame >= 18 {
                    boss.frame = 0;
                    boss.using_special3 = false;
                }
            }
            if boss.frame <= 4 {
                body_frame(23 + boss.frame, 3)
            } else {
                body_frame(28 + ((boss.frame - 5) % 6), 3)
            }
        } else if !boss.grounded {
            if boss.vel.y > 0.0 {
                body_frame(0, 1)
            } else {
                body_frame(4, 1)
            }
        } else if want_fire || boss.siege_frame > 0 {
            let sf = boss.siege_frame.min(3);
            gun_shift = Vec2::new(0.0, -(sf as f32));
            body_frame(11 + sf, 1)
        } else if boss.vel.x.abs() > 8.0 {
            boss.anim_counter += dt;
            if boss.anim_counter >= 0.05 {
                boss.anim_counter -= 0.05;
                boss.frame = (boss.frame + 1) % 6;
            }
            body_frame(boss.frame, 0)
        } else {
            body_frame(0, 0)
        };

        // Update transforms & visuals.
        tf.translation.x = boss.feet.x;
        tf.translation.y = boss.feet.y + BODY_OFFSET_Y;
        sprite.rect = Some(rect);
        sprite.flip_x = boss.facing < 0.0;
        sprite.color = if boss.hurt_flash > 0.0 {
            Color::srgb(2.0, 0.7, 0.7)
        } else {
            Color::WHITE
        };

        for (gun, mut gtf, mut gsp, mut gvis) in &mut guns {
            if gun.0 != entity {
                continue;
            }
            *gvis = if gun_visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            gtf.translation.x = (GUN_LOCAL_X + gun_shift.x) * boss.facing;
            gtf.translation.y = GUN_LOCAL_Y + gun_shift.y;
            gsp.flip_x = boss.facing < 0.0;
            gsp.rect = Some(gun_frame(boss.gun_frame));
            gsp.color = sprite.color;
        }
        for (glow, mut ltf, mut lvis) in &mut glows {
            if glow.0 != entity {
                continue;
            }
            *lvis = if boss.glow_on && gun_visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            ltf.translation.x = GLOW_LOCAL_X * boss.facing;
            ltf.translation.y = GLOW_LOCAL_Y + gun_shift.y;
        }
    }
}
