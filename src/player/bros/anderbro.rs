//! Mr. Anderbro (`id = 14`, `Nebro.cs` + `ProjectileReturnZone.cs`):
//! - Primary: alternating left/right 5-frame kung-fu punches (`14_gun.rgba`
//!   row 0 cols `1..=5` / `6..=10` standing, `11..=15` / `16..=20` ducking,
//!   `+4 px` gun offset), `damage = 9` wall-shattering strikes, `damage = 5`
//!   enemy punches, and recharging bullet deflection.
//! - Special: Matrix `ProjectileReturnZone` (`1.75 s` green phase holding Neo's
//!   open-palm `row 3 col 0` pose, freezing/catching incoming `EnemyBullet`s in
//!   mid-air and launching them back with a distortion shockwave ring on release).
//! - 4-Way Matrix Air-Dash (`Melee` or the dash button + direction, once per
//!   direction in the air): Superman flight Left/Right (`0.15 s` lean back, then
//!   `0.3 s` at `2.3x` speed), Up (`1.5x` jump force), and Down meteor slam that
//!   starts with a hop — crushing enemies in flight with afterimage trails and
//!   detonating `MakeDashBlast` (`damage = 25`, `25 px` terrain blast, superhero
//!   landing invulnerability `0.33 s` + `0.40 s` stamp pose) on wall/ceiling/floor
//!   impact!

use crate::assets::PlayerSprites;
use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, TerrainGrid, damage_terrain_cell, move_and_collide, schedule_bridge_crumble,
    schedule_collapse_above, standing_on_one_way_platform, standing_on_solid,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::{frame_rect, raycast_solid_terrain};
use super::super::*;
use super::{BodyLook, BroCtx};

pub(crate) const PUNCH_WALL_DAMAGE: i32 = 9;
pub(crate) const PUNCH_ENEMY_DAMAGE: i32 = 5;
pub(crate) const RETURN_ZONE_LIFE: f32 = 1.75;
pub(crate) const RETURN_ZONE_COOLDOWN: f32 = 0.33;
pub(crate) const AIRDASH_MAX_TIME: f32 = 0.3; // Nebro prefab
pub(crate) const AIRDASH_DELAY: f32 = 0.15; // defaultAirdashDelay
pub(crate) const AIRDASH_LEAN_BACK_SPEED: f32 = 50.0;
pub(crate) const AIRDASH_H_SPEED_MULT: f32 = 2.3;
pub(crate) const AIRDASH_UP_MULT: f32 = 1.5;
pub(crate) const AIRDASH_HOP_MULT: f32 = 0.8;
pub(crate) const DOWN_SLAM_INVULN: f32 = 0.33;
pub(crate) const STAMP_DELAY_TIME: f32 = 0.40;
pub(crate) const DASH_BLAST_GROUND_RADIUS: f32 = 25.0;
pub(crate) const DASH_BLAST_GROUND_DAMAGE: i32 = 15;
pub(crate) const DASH_BLAST_EXPLODE_RADIUS: f32 = 48.0;
pub(crate) const DASH_BLAST_EXPLODE_DAMAGE: i32 = 25;

/// Direction of Anderbro's 4-way Matrix air-dash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AirDashDir {
    #[default]
    None,
    Left,
    Right,
    Up,
    Down,
}

/// Directions of the air dash that wait for a landing or a wall
/// (`airdashLeftAvailable`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UsedAirDashes {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
}

/// Visual Matrix Return Zone orb following Anderbro while active.
#[derive(Component)]
pub struct ReturnZoneVisual {
    pub pulse: f32,
}

/// Apply kung-fu / dash-blast damage to one terrain cell.
fn damage_cell(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    tx: usize,
    ty: usize,
    hit_pos: Vec2,
    dmg: i32,
) -> bool {
    if grid.raw(tx as i32, ty as i32) == 16 {
        let variant = crate::terrain::barrel_variant_at(grid, fb.level.as_deref(), tx, ty);
        grid.cells[ty][tx] = 0;
        if let Some(hp) = fb.terrain_hp.as_deref_mut()
            && ty < hp.height
            && tx < hp.width
        {
            hp.hp[ty][tx] = 0;
        }
        if let Some(d) = fb.dirty.as_deref_mut() {
            d.0 = true;
        }
        let (radius, fire) = match variant {
            2 => (64.0, false),
            1 => (48.0, true),
            _ => (48.0, false),
        };
        commands.spawn((
            BarrelExplosion {
                timer: 0.24,
                radius,
                damage: 25,
                fire,
            },
            Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
        ));
        emit_vfx(
            &mut fb.vfx,
            VfxEvent::BarrelSparks {
                pos: Vec2::new(tx as f32 * TILE, ty as f32 * TILE),
            },
        );
        return true;
    }
    if let Some(hp) = fb.terrain_hp.as_deref_mut() {
        match damage_terrain_cell(grid, hp, tx, ty, dmg) {
            CellDamageResult::IgnitedBarrel => return true,
            CellDamageResult::Destroyed(raw) => {
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                if let Some(bp) = fb.bridges.as_deref_mut() {
                    schedule_bridge_crumble(grid, bp, tx, ty, raw == 4);
                }
                if let Some(cp) = fb.collapses.as_deref_mut() {
                    schedule_collapse_above(grid, cp, tx, ty, raw, 0.55);
                }
                let wood = matches!(raw, 4 | 18);
                emit_sfx(
                    &mut fb.sfx,
                    if wood {
                        Sfx::TileBreakWood
                    } else if matches!(raw, 2 | 8 | 21) {
                        Sfx::TileBreakStone
                    } else {
                        Sfx::TileBreakDirt
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood,
                        count: 5,
                    },
                );
                return true;
            }
            CellDamageResult::Chipped(raw) => {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood: matches!(raw, 4 | 18),
                        count: 3,
                    },
                );
                return true;
            }
            CellDamageResult::None => {}
        }
    }
    false
}

/// `Nebro.FireWeapon` (`Nebro.cs:76-127`): alternating left/right 5-frame
/// kung-fu punch (`damage = 9` wall-shattering dual raycast, `damage = 5`
/// enemy strike, plus bullet deflection window).
pub(crate) fn start_kungfu_punch(
    commands: &mut Commands,
    player: &mut Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    new_pos: Vec2,
) {
    let sign = player.facing.signum();
    let origin = new_pos + Vec2::new(sign * 10.0, if player.ducking { 5.0 } else { 6.5 });
    if let Some(b) = fb.buffs.as_deref_mut() {
        b.anderbro_punch_index = b.anderbro_punch_index.wrapping_add(1);
        b.anderbro_punch_frame = 1;
        b.anderbro_punch_counter = 0.0;
        b.deflect_timer = b.deflect_timer.max(0.22);
    }

    // Dual wall raycast (`Nebro.cs:96`): deals massive `damage = 9` to walls!
    let dir = Vec2::new(sign, 0.0);
    let mut hit_wall = false;
    for y_off in [5.5_f32, 10.5_f32] {
        let ro = Vec2::new(origin.x - sign * 12.0, origin.y + y_off);
        if let Some((hit, tx, ty)) = raycast_solid_terrain(grid, ro, dir, 19.0) {
            damage_cell(commands, grid, fb, tx, ty, hit, PUNCH_WALL_DAMAGE);
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::MuzzleFlash {
                    pos: hit + Vec2::new(sign * 2.0, 0.0),
                    facing: sign,
                },
            );
            if let Some(sh) = fb.shake.as_deref_mut() {
                sh.add(0.18);
            }
            hit_wall = true;
            break;
        }
    }

    // Enemy punch hitbox (`damage = 5`, heavy knockback).
    let radius = if hit_wall { 6.0 } else { 12.0 };
    let pdef = bro_defs::ProjectileDef {
        class: "None",
        sprite: None,
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 1,
        draw_w: radius * 2.0,
        draw_h: 18.0,
        damage: PUNCH_ENEMY_DAMAGE,
        life: 0.065,
        size: radius,
        affect_scenery: false,
        wide: true,
        horizontal: true,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 4,
    };
    commands.spawn((
        Bullet {
            vel: Vec2::new(sign * 90.0, 0.0),
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 4,
            hit_cooldown: 0.0,
        },
        Sprite {
            color: Color::NONE,
            ..default()
        },
        Transform::from_xyz(origin.x + sign * 4.0, origin.y + 2.0, Z_BULLET),
    ));
    emit_sfx(&mut fb.sfx, Sfx::Melee);
}

/// Advance Anderbro's 5-frame ascending punch counter (`1 -> 5 -> 0`), stamp
/// landing timer, and air-dash reset on landing.
pub(crate) fn tick_passive(player: &Player, b: &mut ActiveSpecialBuffs, t: f32) {
    if player.grounded && b.anderbro_airdash_dir == AirDashDir::None {
        b.anderbro_airdash_used = UsedAirDashes::default();
    }
    b.anderbro_stamp_timer = (b.anderbro_stamp_timer - t).max(0.0);
    b.anderbro_zone_cooldown = (b.anderbro_zone_cooldown - t).max(0.0);
    if b.anderbro_punch_frame > 0 {
        b.anderbro_punch_counter += t;
        while b.anderbro_punch_counter >= 0.0334 {
            b.anderbro_punch_counter -= 0.0334;
            b.anderbro_punch_frame += 1;
            if b.anderbro_punch_frame >= 6 {
                b.anderbro_punch_frame = 0;
                break;
            }
        }
    }
}

/// `Nebro.UseSpecial` (`Nebro.cs:155-169`) + `ProjectileReturnZone` (`life = 1.75 s`):
/// activates Neo's Matrix Bullet-Stop Return Zone (`0.2 s` invulnerability,
/// green aura orb, distortion shockwave, and open-palm `row 3 col 0` pose).
pub(crate) fn activate_return_zone(
    commands: &mut Commands,
    player: &mut Player,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    life: Option<&mut PlayerLife>,
    new_pos: Vec2,
) {
    let sign = player.facing.signum();
    let origin = new_pos + Vec2::new(sign * 10.0, 7.0);
    if let Some(l) = life {
        l.invuln = l.invuln.max(0.20);
    }
    if let Some(b) = fb.buffs.as_deref_mut() {
        b.return_zone_timer = RETURN_ZONE_LIFE;
        b.anderbro_zone_cooldown = RETURN_ZONE_COOLDOWN;
    }
    let img = sprites
        .alt_special
        .clone()
        .or_else(|| sprites.special.clone())
        .unwrap_or_default();
    commands.spawn((
        ReturnZoneVisual { pulse: 0.0 },
        Sprite {
            image: img,
            rect: Some(Rect::new(0.0, 0.0, 128.0, 128.0)),
            custom_size: Some(Vec2::splat(76.0)),
            color: Color::srgba(0.25, 1.0, 0.45, 0.65),
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_PLAYER + 0.06),
    ));
    emit_sfx(&mut fb.sfx, Sfx::Melee);
    emit_vfx(&mut fb.vfx, VfxEvent::DistortionRing { pos: origin });
    player.using_special = false;
}

/// `Nebro.PressHighFiveMelee` (`Nebro.cs:222-256`): dashes if a direction is
/// held. Returns `true` if the dash suppresses the knife.
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    start_airdash(ctx);
    ctx.fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.anderbro_airdash_dir != AirDashDir::None)
}

/// `TestVanDammeAnim.Airdash`: a side goes before Down, and Down before Up. In
/// the air every direction works once.
pub(crate) fn start_airdash(ctx: &mut BroCtx) {
    let platforms = ctx.fb.platforms.as_deref().map_or(&[][..], |p| &p.0);
    let on_ground = ctx.player.grounded
        || standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x)
        || standing_on_one_way_platform(platforms, ctx.pos, TERRAIN_HALF.x, false).is_some();
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    let (input, used) = (ctx.input, &mut b.anderbro_airdash_used);
    let dir = if input.move_x > 0.2 && (on_ground || !used.right) {
        AirDashDir::Right
    } else if input.move_x < -0.2 && (on_ground || !used.left) {
        AirDashDir::Left
    } else if input.move_y < -0.2 && !used.down {
        AirDashDir::Down
    } else if input.move_y > 0.2 && !used.up {
        AirDashDir::Up
    } else {
        return;
    };
    let dashing = b.anderbro_airdash_dir != AirDashDir::None;
    let leaning_back = b.anderbro_airdash_delay > 0.0;
    b.anderbro_airdash_dir = dir;
    let player = &mut *ctx.player;
    match dir {
        AirDashDir::Left | AirDashDir::Right => {
            used.left |= dir == AirDashDir::Left;
            used.right |= dir == AirDashDir::Right;
            used.down = false;
            if !dashing {
                b.anderbro_airdash_delay = AIRDASH_DELAY;
                b.anderbro_airdash_timer = AIRDASH_MAX_TIME + AIRDASH_DELAY;
                player.vel = Vec2::ZERO;
            } else if !leaning_back {
                b.anderbro_airdash_timer = AIRDASH_MAX_TIME;
            }
            if let Some(life) = ctx.life.as_deref_mut() {
                life.invuln = life.invuln.max(b.anderbro_airdash_delay + 0.02);
            }
        }
        AirDashDir::Up => {
            used.up = true;
            b.anderbro_airdash_timer = AIRDASH_MAX_TIME * 0.8;
            player.vel = Vec2::new(0.0, ctx.def.jump_force * AIRDASH_UP_MULT);
        }
        AirDashDir::Down | AirDashDir::None => {
            used.down = true;
            b.anderbro_airdash_timer = AIRDASH_MAX_TIME * 5.0;
            player.vel = Vec2::new(0.0, ctx.def.jump_force * AIRDASH_HOP_MULT);
        }
    }
    if !dashing {
        b.anderbro_airdash_tick = 0.0;
        b.anderbro_airdash_fade = 0.0;
    }
    player.grounded = false;
    player.wall_dir = 0;
    player.on_ladder = false;
    player.ducking = false;
    player.jump_hold = 0.0;
    match dir {
        AirDashDir::Down => emit_sfx(&mut ctx.fb.sfx, Sfx::DashChargeUp),
        AirDashDir::Left | AirDashDir::Right if !dashing => {
            emit_sfx(&mut ctx.fb.sfx, Sfx::DashChargeUp);
        }
        AirDashDir::Left | AirDashDir::Right if leaning_back => {}
        AirDashDir::Left => sonic_boom(ctx.fb, ctx.pos, Vec2::X),
        AirDashDir::Right => sonic_boom(ctx.fb, ctx.pos, Vec2::NEG_X),
        AirDashDir::Up | AirDashDir::None => sonic_boom(ctx.fb, ctx.pos, Vec2::NEG_Y),
    }
}

/// `PlayAidDashSound` and `CreateAirDashPoofEffect`.
fn sonic_boom(fb: &mut PlayerFeedback, feet: Vec2, drift: Vec2) {
    emit_sfx(&mut fb.sfx, Sfx::BroSpecial);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::AirDashPoof {
            pos: feet + Vec2::Y * 8.0,
            vel: drift * 100.0,
        },
    );
}

/// `Nebro.MakeDashBlast` (`Nebro.cs:500-512`): shockwave blast on wall,
/// ceiling, or floor impact — crushes enemies (`damage = 25`), blasts terrain
/// in a `25 px` radius (`damage = 15`), shakes camera, and emits distortion wave!
fn make_dash_blast(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    point: Vec2,
) {
    let min_cx = ((point.x - DASH_BLAST_GROUND_RADIUS) / TILE).floor() as i32;
    let max_cx = ((point.x + DASH_BLAST_GROUND_RADIUS) / TILE).ceil() as i32;
    let min_cy = ((point.y - DASH_BLAST_GROUND_RADIUS) / TILE).floor() as i32;
    let max_cy = ((point.y + DASH_BLAST_GROUND_RADIUS) / TILE).ceil() as i32;
    for cy in min_cy..=max_cy {
        for cx in min_cx..=max_cx {
            if !grid.is_solid(cx, cy) {
                continue;
            }
            let cpos = Vec2::new(cx as f32 * TILE, cy as f32 * TILE);
            if cpos.distance(point) <= DASH_BLAST_GROUND_RADIUS {
                damage_cell(
                    commands,
                    grid,
                    fb,
                    cx as usize,
                    cy as usize,
                    cpos,
                    DASH_BLAST_GROUND_DAMAGE,
                );
            }
        }
    }
    // Enemy crush shockwave hitbox (`damage = 25`, radius `48 px`).
    let bdef = bro_defs::ProjectileDef {
        class: "None",
        sprite: None,
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 1,
        draw_w: DASH_BLAST_EXPLODE_RADIUS * 2.0,
        draw_h: DASH_BLAST_EXPLODE_RADIUS * 2.0,
        damage: DASH_BLAST_EXPLODE_DAMAGE,
        life: 0.08,
        size: DASH_BLAST_EXPLODE_RADIUS,
        affect_scenery: false,
        wide: true,
        horizontal: true,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 12,
    };
    commands.spawn((
        Bullet {
            vel: Vec2::ZERO,
            life: bdef.life,
            anim_time: 0.0,
            def: bdef,
            pierce_left: 12,
            hit_cooldown: 0.0,
        },
        Sprite {
            color: Color::NONE,
            ..default()
        },
        Transform::from_xyz(point.x, point.y, Z_BULLET),
    ));
    if let Some(sh) = fb.shake.as_deref_mut() {
        sh.add(0.45);
    }
    emit_sfx(&mut fb.sfx, Sfx::Explosion);
    emit_vfx(&mut fb.vfx, VfxEvent::DistortionRing { pos: point });
}

/// Step Anderbro's 4-way Matrix air-dash (`RunLeftAirDash` / `RunRightAirDash` /
/// `RunUpwardDash` / `RunDownwardDash` + `HitLeftWall` / `HitRightWall` /
/// `HitCeiling` / `Land` -> `MakeDashBlast`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_airdash_movement(
    commands: &mut Commands,
    player: &mut Player,
    sprites: &PlayerSprites,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    mut life: Option<&mut PlayerLife>,
    new_pos: &mut Vec2,
    def: &bro_defs::BroDef,
    t: f32,
) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    let dir = b.anderbro_airdash_dir;
    let leaning_back = b.anderbro_airdash_delay > 0.0;
    let mut boom = false;
    let mut leaves_trail = true;
    match dir {
        AirDashDir::Left | AirDashDir::Right => {
            player.facing = if dir == AirDashDir::Left { -1.0 } else { 1.0 };
            player.vel = if leaning_back {
                b.anderbro_airdash_delay -= t;
                boom = b.anderbro_airdash_delay <= 0.0;
                leaves_trail = boom;
                Vec2::new(-player.facing * AIRDASH_LEAN_BACK_SPEED, 0.0)
            } else {
                Vec2::new(player.facing * def.speed * AIRDASH_H_SPEED_MULT, 0.0)
            };
        }
        AirDashDir::Up => {
            player.vel = Vec2::new(0.0, def.jump_force * AIRDASH_UP_MULT);
        }
        AirDashDir::Down => {
            // `RunDownwardDash`: the hop turns into a dive.
            let vy = player.vel.y;
            let pull = 1500.0 - vy.clamp(-1000.0, 18.0) * 20.0;
            player.vel = Vec2::new(0.0, (vy - pull * t).clamp(def.max_fall_speed * 1.25, 300.0));
            boom = vy > -50.0 && player.vel.y <= -50.0;
            leaves_trail = player.vel.y < -100.0;
            if leaves_trail
                && raycast_solid_terrain(grid, *new_pos, Vec2::NEG_Y, 30.0).is_some()
                && let Some(l) = life.as_deref_mut()
            {
                l.invuln = l.invuln.max(0.35);
            }
        }
        AirDashDir::None => return,
    }
    b.anderbro_airdash_timer -= t;
    let expired = b.anderbro_airdash_timer <= 0.0;
    if expired {
        player.vel.x = player.vel.x.clamp(-def.speed, def.speed);
        let rise = if dir == AirDashDir::Up {
            def.jump_force * AIRDASH_HOP_MULT
        } else {
            -def.max_fall_speed
        };
        player.vel.y = player.vel.y.clamp(def.max_fall_speed, rise);
    }
    let do_crush = every(&mut b.anderbro_airdash_tick, 0.0333, t);
    let do_fade = leaves_trail && every(&mut b.anderbro_airdash_fade, 0.05, t);
    let trail_cell = body_look(b, player).map_or((0, 0), |look| look.cell);
    if boom {
        // Both sides drift to the right in the original.
        let drift = if dir == AirDashDir::Down {
            Vec2::Y
        } else {
            Vec2::X
        };
        sonic_boom(fb, *new_pos, drift);
    }

    if do_crush {
        let dmg = if matches!(dir, AirDashDir::Up | AirDashDir::Down) {
            3
        } else {
            1
        };
        let cdef = bro_defs::ProjectileDef {
            class: "None",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 20.0,
            draw_h: 20.0,
            damage: dmg,
            life: 0.055,
            size: 11.0,
            affect_scenery: false,
            wide: true,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 8,
        };
        commands.spawn((
            Bullet {
                vel: player.vel * 0.2,
                life: cdef.life,
                anim_time: 0.0,
                def: cdef,
                pierce_left: 8,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(new_pos.x, new_pos.y + 8.0, Z_BULLET),
        ));
    }

    if do_fade {
        commands.spawn((
            BradeAfterimage {
                timer: 0.16,
                max_time: 0.16,
            },
            Sprite {
                image: sprites.body.clone(),
                rect: Some(frame_rect(trail_cell.0, trail_cell.1)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                color: Color::srgba(0.35, 1.0, 0.55, 0.50),
                flip_x: player.facing < 0.0,
                ..default()
            },
            Transform::from_xyz(new_pos.x, new_pos.y + SPRITE_OFFSET_Y, Z_PLAYER - 0.5),
        ));
    }

    let (moved, hit_x, hit_y) = move_and_collide(grid, *new_pos, TERRAIN_HALF, player.vel * t);
    *new_pos = moved;
    let landed = standing_on_solid(grid, *new_pos, TERRAIN_HALF.x) && player.vel.y <= 0.0;

    let mut end_dash = expired;
    match dir {
        _ if expired => {}
        AirDashDir::Right if hit_x && !leaning_back => {
            make_dash_blast(commands, grid, fb, *new_pos + Vec2::new(7.0, 5.0));
            player.vel = Vec2::new(-100.0, player.vel.y + 50.0);
            end_dash = true;
        }
        AirDashDir::Left if hit_x && !leaning_back => {
            make_dash_blast(commands, grid, fb, *new_pos + Vec2::new(-7.0, 5.0));
            player.vel = Vec2::new(100.0, player.vel.y + 50.0);
            end_dash = true;
        }
        AirDashDir::Up if hit_y => {
            make_dash_blast(commands, grid, fb, *new_pos + Vec2::new(0.0, 18.0));
            player.vel.y = 0.0;
            end_dash = true;
        }
        AirDashDir::Down if hit_y && player.vel.y > 0.0 => player.vel.y = 0.0,
        AirDashDir::Down if hit_y || landed => {
            make_dash_blast(commands, grid, fb, *new_pos);
            player.vel = Vec2::ZERO;
            player.grounded = true;
            if let Some(l) = life {
                l.invuln = l.invuln.max(DOWN_SLAM_INVULN);
            }
            if let Some(b) = fb.buffs.as_deref_mut() {
                b.anderbro_stamp_timer = STAMP_DELAY_TIME;
                b.anderbro_airdash_used = UsedAirDashes::default();
            }
            end_dash = true;
        }
        _ => {}
    }

    if end_dash && let Some(b) = fb.buffs.as_deref_mut() {
        b.anderbro_airdash_dir = AirDashDir::None;
        b.anderbro_airdash_timer = 0.0;
        b.anderbro_airdash_delay = 0.0;
    }
}

/// Advances `counter` and returns `true` once per `period`.
fn every(counter: &mut f32, period: f32, t: f32) -> bool {
    *counter += t;
    let due = *counter >= period;
    if due {
        *counter -= period;
    }
    due
}

/// `TestVanDammeAnim.AnimateAirdash` (row 7). The hop before the slam keeps the
/// jumping frames.
pub(crate) fn body_look(b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    let frame = (player.frame.max(0) % 3) as usize;
    let column = match b.anderbro_airdash_dir {
        AirDashDir::Left | AirDashDir::Right if b.anderbro_airdash_delay > 0.0 => 13,
        AirDashDir::Left | AirDashDir::Right => 0,
        AirDashDir::Up => 10,
        AirDashDir::Down if player.vel.y <= -50.0 => 3,
        AirDashDir::Down | AirDashDir::None => return None,
    };
    Some(BodyLook {
        sheet: None,
        cell: (column + frame, 7),
    })
}

/// `AnimateAirdash` puts the hands away for the dash up and for the dive only.
pub(crate) fn dash_shows_hands(b: &ActiveSpecialBuffs, player: &Player) -> bool {
    match b.anderbro_airdash_dir {
        AirDashDir::Up => false,
        AirDashDir::Down => player.vel.y > -50.0,
        AirDashDir::Left | AirDashDir::Right | AirDashDir::None => true,
    }
}

/// Exact `Nebro.SetGunFrame` (`Nebro.cs:419-449`) + open-palm bullet-stop pose
/// (`row 3 col 0`) while `ReturnZone` is active!
pub(crate) fn gun_frame(player: &Player, b: &ActiveSpecialBuffs) -> Option<(usize, usize)> {
    if b.anderbro_punch_frame > 0 {
        let f = b.anderbro_punch_frame.clamp(1, 5) as usize;
        let base = match (player.ducking, b.anderbro_punch_index % 2) {
            (false, 0) => 0,
            (false, _) => 5,
            (true, 0) => 10,
            (true, _) => 15,
        };
        Some((base + f, 0))
    } else if b.return_zone_timer > 0.0 {
        // `gunSprite.SetLowerLeftPixel(0f, 128f)` -> row 3 col 0 Neo open-palm stop pose!
        Some((0, 3))
    } else {
        None
    }
}

/// Exact superhero ground-slam landing pose (`Nebro.AnimateIdle`: `row 7 cols 6..=9`).
pub(crate) fn stamp_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    let progress = ((STAMP_DELAY_TIME - b.anderbro_stamp_timer) / STAMP_DELAY_TIME).clamp(0.0, 1.0);
    let col = 6 + ((progress * 4.0).floor() as usize).min(3);
    (col, 7)
}

/// Keep the Matrix Return Zone orb centered on Anderbro and fade/despawn it when ended.
pub(crate) fn update_return_zone_visual<F: bevy::ecs::query::QueryFilter>(
    commands: &mut Commands,
    q: &mut Query<(Entity, &mut ReturnZoneVisual, &mut Transform, &mut Sprite), F>,
    player_pos: Vec2,
    facing: f32,
    zone_timer: f32,
    dt: f32,
) {
    for (e, mut vis, mut tf, mut sp) in q.iter_mut() {
        if zone_timer <= 0.0 {
            commands.entity(e).try_despawn();
        } else {
            vis.pulse += dt;
            // Animate the 16-frame 128x128 `GreenBallSuckBigger BlackWhite` imploding ring (`0.033s`/frame).
            let frame = ((vis.pulse / 0.0333) as usize) % 16;
            sp.rect = Some(Rect::new(
                frame as f32 * 128.0,
                0.0,
                (frame + 1) as f32 * 128.0,
                128.0,
            ));
            sp.custom_size = Some(Vec2::splat(76.0));
            // Shift Matrix green -> warning red in final 0.35 s (`ProjectileReturnZone.cs:107`)!
            sp.color = if zone_timer < 0.35 {
                Color::srgba(1.0, 0.25, 0.25, 0.72)
            } else {
                Color::srgba(0.25, 1.0, 0.45, 0.65)
            };
            tf.translation.x = player_pos.x + facing * 10.0;
            tf.translation.y = player_pos.y + 7.0;
        }
    }
}
