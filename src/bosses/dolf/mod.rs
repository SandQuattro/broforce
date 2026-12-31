//! `DolphLundrenSoldier` + `DolfLundgrenAI` (`DoodadType.Miniboss = 9`, variation 2).
//!
//! The Philippines boss: an invincible-reviving super-soldier who fires siege
//! rockets, tosses grenades, super-jumps with ground-slam shockwaves, calls
//! airstrike bombardments, and can only be permanently defeated by knocking him
//! off the cliff into the pit (triggering slow-motion fall and mission victory).

mod ai;
mod combat;
mod update;

pub use combat::strike_dolf;
pub use update::update_dolf;

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::bosses::{InteractiveSprites, ground_top_at};
use crate::parallax::TILE;
use crate::scenes::Role;
use crate::terrain::TerrainGrid;
use crate::vfx::next_unit;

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
