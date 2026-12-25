//! **Bro Hard (`id = 4`, `BroHard.cs` + `PistolWhipBro.cs` + `FlashBang.cs` +
//! `FlashBangExplosion.cs`)** — exact 1-to-1 parity module.
//!
//! Extracted from `BroHard.cs`, `PistolWhipBro.cs`, `FlashBang.cs`,
//! `FlashBangExplosion.cs`, and serialized `BROCEWILLIS_anim` /
//! `Bullet BroHard` / `FlashBang` / `FlashBangExplosion` / `ExplosionPuffWhite`:
//! - **Primary (Dual SMGs — `BroHard.UseFire` / `FireWeapon` / `RunGun`):**
//!   - Rapid `0.05 s` fire rate (`20 rounds/s`), `Bullet BroHard` (`damage = 1`,
//!     `life = 0.22 s`).
//!   - Alternates front/back SMGs every shot (`frontgun` toggle):
//!     - Front gun: muzzle `(X + 12.5*dir, Y + 8.5)`, `gunFrame = 3` (`3 -> 2 -> 1 -> 0`).
//!     - Back gun: muzzle `(X + 4.5*dir, Y + 8.5)`, `gunFrame = 6` (`6 -> 5 -> 4 -> 0`,
//!       with `BroHard.RunGun` skipping `3 -> 0`).
//!   - Exact upward-biased circular spray (`Math.Point3OnCircle(rand * 0.2 - 0.05, 450)`).
//! - **Special (FlashBang — `FlashBang.cs` + `FlashBangExplosion.cs`):**
//!   - `3` grenades (`originalSpecialAmmo = 3`), `life = 2.5 s` (`lifeM = 1.0`),
//!     `500 px/s²` `Shrapnel` gravity, `frictionM = 0.7`, `bounceOffEnemies = 1`,
//!     `FlashBangGlow` + `puff_WarningRed Bigger` red warning pulse.
//!   - Detonation does **not** damage terrain: it spawns a BFS-flooding
//!     `FlashBangCloud` (`totalExplosions = 40`, `explosionRate = 0.04 s`,
//!     `blindUnits = true`, `blindTime = 9.0 s`) that pours around corners and
//!     through tunnels, emitting dazzling `WhiteBallsExplosion` (`40×64×21`)
//!     puffs and blinding every Mook in its path for `9.0 s`!
//! - **Custom Melee (`meleeType = 12` — `PistolWhipBro.cs`):**
//!   - `row 8 cols 27..=31`, `frameRate = 0.025 s` with `-0.0334 s` anticipation
//!     on frame 1 and `-0.0334 s` heavy follow-through on frames `2..=4`.
//!   - `RunKnifeMeleeMovement` (forward lunge when dashing), `PerformPistolWhip`
//!     on frame 3 (`damage = 4`, knockback `(150*dir, 0)` at `(X + 11*dir, Y + 8)`
//!     with `TryMeleeTerrain` `damage = 2`), combo follow-up (`frame <= 4`), Fire
//!     cancel, and live grenade throwback.

use std::collections::HashSet;

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef, SpecialDef};
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{Mook, MookExtra};
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, TerrainGrid, collides_solid_centered, damage_terrain_cell,
    schedule_bridge_crumble, schedule_collapse_above, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, VfxSprites, emit_vfx};

use super::super::specials::{BarrelExplosion, FlashStun, Grenade};
use super::super::weapons::spawn_primary_shot;
use super::super::*;

/// `BroHard.UseFire` & `FireWeapon` constants.
pub(crate) const FRONT_MUZZLE_X: f32 = 12.5;
pub(crate) const BACK_MUZZLE_X: f32 = 4.5;
pub(crate) const SMG_MUZZLE_Y: f32 = 8.5;
pub(crate) const SMG_SPEED: f32 = 450.0;

/// Serialized `FlashBang.prefab` & `FlashBangExplosion.prefab` constants.
pub(crate) const FLASHBANG_FUSE: f32 = 2.5; // Shrapnel.Launch: 2.5 * lifeM (1.0)
pub(crate) const FLASHBANG_GRAVITY: f32 = 500.0;
pub(crate) const FLASHBANG_FRICTION_M: f32 = 0.7;
pub(crate) const FLASH_WAVE_TOTAL_CELLS: usize = 40;
pub(crate) const FLASH_WAVE_RATE: f32 = 0.04;
pub(crate) const FLASH_BLIND_TIME: f32 = 9.0;
pub(crate) const FLASH_WAVE_MAX_TIME: f32 = 2.0;

/// `PistolWhipBro.cs` (`meleeType = 12`) constants.
pub(crate) const WHIP_FRAME_RATE: f32 = 0.025;
pub(crate) const WHIP_DAMAGE: i32 = 4;
pub(crate) const WHIP_TERRAIN_DAMAGE: i32 = 2;
pub(crate) const WHIP_KNOCK_X: f32 = 150.0;

/// Marker on Bro Hard's `FlashBang` grenade (`FlashBang.cs`).
#[derive(Component, Debug, Default)]
pub struct FlashBangGrenade {
    pub flicker_counter: f32,
    pub panic_counter: f32,
    pub pulse_count: u32,
    pub glow_showing: bool,
    pub bounced_enemies: Vec<Entity>,
}

/// Active BFS-flooding white flash wave (`FlashBangExplosion.cs`).
#[derive(Component, Debug)]
pub struct FlashBangCloud {
    pub visited: HashSet<(usize, usize)>,
    pub frontier: Vec<(usize, usize, i32, i32)>,
    pub remaining: usize,
    pub counter: f32,
    pub elapsed: f32,
    pub cells_flashed: usize,
}

impl FlashBangCloud {
    pub fn new(pos: Vec2, grid: &TerrainGrid) -> Self {
        let col = ((pos.x + TILE * 0.5) / TILE)
            .floor()
            .clamp(0.0, grid.width.saturating_sub(1) as f32) as usize;
        let row = ((pos.y + TILE * 0.5) / TILE)
            .floor()
            .clamp(0.0, grid.height.saturating_sub(1) as f32) as usize;
        let mut visited = HashSet::with_capacity(FLASH_WAVE_TOTAL_CELLS);
        visited.insert((col, row));
        Self {
            visited,
            frontier: vec![(col, row, 0, 0)],
            remaining: FLASH_WAVE_TOTAL_CELLS,
            counter: FLASH_WAVE_RATE,
            elapsed: 0.0,
            cells_flashed: 0,
        }
    }
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xB404_A4D1;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

/// Spawns one circular-spray dual-SMG round (`450 px/s` at `-0.05..+0.15` rad),
/// rifle SFX, and muzzle flash (`BroHard.FireWeapon` / `BroneyRoss.FireWeapon`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_dual_smg_shot(
    commands: &mut Commands,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    rng: &mut u32,
    muzzle: Vec2,
    dir: f32,
) {
    // `Math.Point3OnCircle(Random.value * 0.2f - 0.05f, 450f)`:
    // angle in [-0.05, +0.15] rad, `x` oriented along facing, `y = sin(angle) * 450`.
    let angle = next_unit(rng) * 0.20 - 0.05;
    let vx = dir * (angle.cos().abs() * SMG_SPEED);
    let vy = angle.sin() * SMG_SPEED;

    spawn_primary_shot(
        commands,
        muzzle,
        Vec2::new(vx, vy),
        def.projectile,
        1,
        sprites.projectile.clone(),
        Color::WHITE,
        dir < 0.0,
    );

    emit_sfx(&mut fb.sfx, Sfx::BroPrimary);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing: dir,
        },
    );
}

/// `BroHard.UseFire` + `FireWeapon`: alternating front/back dual SMGs with
/// exact `gunFrame` (`3` vs `6`) and upward-biased `450 px/s` circular spray.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_dual_smg(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    rng: &mut u32,
    pos: Vec2,
) {
    let dir = player.facing;
    let frontgun = fb
        .buffs
        .as_deref_mut()
        .map(|b| {
            let cur = b.dual_muzzle_alt;
            b.dual_muzzle_alt = !cur;
            cur
        })
        .unwrap_or(false);

    // Exact `BroHard.FireWeapon`: frontgun -> gunFrame 3 (3..0), backgun -> gunFrame 6 (6..4..0).
    player.gun_frame = if frontgun { 3 } else { 6 };
    player.gun_counter = 0.0;

    let muzzle_x = if frontgun {
        FRONT_MUZZLE_X
    } else {
        BACK_MUZZLE_X
    };
    let muzzle = Vec2::new(pos.x + dir * muzzle_x, pos.y + SMG_MUZZLE_Y);

    spawn_dual_smg_shot(commands, def, sprites, fb, rng, muzzle, dir);
}

/// Spawns Bro Hard's `FlashBang` grenade (`life = 2.5 s`, `500 px/s²` gravity).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_flashbang_grenade(
    commands: &mut Commands,
    player: &Player,
    sdef: SpecialDef,
    simage: Handle<Image>,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    dir: f32,
) {
    emit_sfx(&mut fb.sfx, Sfx::Melee);
    let (gx, gy, vx, vy) = if player.ducking && player.grounded {
        (pos.x + dir * 6.0, pos.y + 3.0, dir * 30.0, 70.0)
    } else {
        (pos.x + dir * 8.0, pos.y + 8.0, dir * 200.0, 150.0)
    };
    commands.spawn((
        Grenade {
            vel: Vec2::new(vx, vy),
            life: FLASHBANG_FUSE,
            spin: (-dir * 260.0_f32).to_radians(),
            def: sdef,
            stuck: false,
        },
        FlashBangGrenade::default(),
        Sprite {
            image: simage,
            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
            ..default()
        },
        Transform::from_xyz(gx, gy, Z_BULLET - 0.2),
    ));
}

/// Steps Bro Hard's `FlashBang` grenade and spawns a BFS-flooding
/// `FlashBangCloud` on detonation (zero terrain destruction).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn step_flashbang_grenade(
    commands: &mut Commands,
    entity: Entity,
    g: &mut Grenade,
    fb_gren: &mut FlashBangGrenade,
    tf: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    sprites: Option<&PlayerSprites>,
    vfx_sprites: Option<&VfxSprites>,
    mooks: &mut Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (Without<Grenade>, Without<super::broracus::FlameWaveCloud>),
    >,
    flash: &mut Option<ResMut<crate::flow::ScreenFlash>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    let prev = tf.translation.truncate();
    g.vel.y -= FLASHBANG_GRAVITY * dt;
    let mut next = prev + g.vel * dt;

    // `Grenade.BounceOffEnemies`: falling FlashBang bonks living Mooks.
    if g.vel.y < -120.0 {
        let probe = Vec2::new(next.x, next.y + 2.0);
        for (me, mut mook, _extra, mtf) in mooks.iter_mut() {
            if !mook.alive || fb_gren.bounced_enemies.contains(&me) {
                continue;
            }
            let mcenter = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
            if (mcenter.x - probe.x).abs() <= 10.0 && (mcenter.y - probe.y).abs() <= 12.0 {
                fb_gren.bounced_enemies.push(me);
                g.vel.y = 140.0;
                g.vel.x = (g.vel.x * 0.25).clamp(-100.0, 100.0);
                mook.stun = mook.stun.max(0.25);
                emit_sfx(sfx, Sfx::Melee);
                break;
            }
        }
    }

    let hit_x = collides_solid_centered(grid, Vec2::new(next.x, prev.y), GRENADE_HALF);
    if hit_x {
        g.vel.y *= 0.8;
        g.vel.x *= -0.6;
        next.x = prev.x;
    }
    let hit_y = collides_solid_centered(grid, Vec2::new(next.x, next.y), GRENADE_HALF);
    if hit_y {
        if g.vel.y < 0.0 {
            g.vel.x *= 0.8 * FLASHBANG_FRICTION_M;
        } else {
            g.vel.x *= 0.8;
        }
        g.vel.y *= -0.4;
        if g.vel.y.abs() < 12.0 {
            g.vel.y = 0.0;
        }
        if g.vel.x.abs() < 6.0 && g.vel.y == 0.0 {
            g.vel.x = 0.0;
            g.spin = 0.0;
        }
        next.y = prev.y;
    }

    g.life -= dt;
    let world = grid.world_size();
    let out =
        next.x < -32.0 || next.y < -64.0 || next.x > world.x + 32.0 || next.y > world.y + 64.0;
    if g.life <= 0.0 || out {
        if g.life <= 0.0 {
            if let Some(fl) = flash.as_deref_mut() {
                fl.timer = fl.timer.max(0.14);
            }
            emit_sfx(sfx, Sfx::Explosion);
            emit_vfx(vfx, VfxEvent::FlashBangPuff { pos: next });
            commands.spawn((
                FlashBangCloud::new(next, grid),
                Transform::from_xyz(next.x, next.y, 0.0),
            ));
        }
        commands.entity(entity).try_despawn();
        return;
    }

    // `Grenade.RunWarnings`: flickers with `FlashBangGlow` + `puff_WarningRed Bigger`.
    if g.life < 1.0 {
        let fast = g.life < 0.5;
        if fast {
            fb_gren.panic_counter -= dt;
            if fb_gren.panic_counter <= 0.0 {
                fb_gren.panic_counter += 0.045;
                for (_, mook, extra, mtf) in mooks.iter_mut() {
                    if !mook.alive {
                        continue;
                    }
                    let mpos = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
                    if mpos.distance(next) <= 28.0
                        && let Some(mut ex) = extra
                    {
                        ex.panic = ex.panic.max(0.9);
                        ex.panic_dir = if mpos.x >= next.x { 1.0 } else { -1.0 };
                    }
                }
            }
        }
        let interval = if fast { 0.0667 } else { 0.133 };
        fb_gren.flicker_counter += dt;
        if fb_gren.flicker_counter > interval {
            fb_gren.flicker_counter -= interval;
            fb_gren.glow_showing = !fb_gren.glow_showing;
            if fb_gren.glow_showing {
                fb_gren.pulse_count += 1;
                if let Some(vs) = vfx_sprites {
                    sprite.image = vs.flashbang_glow.clone();
                    sprite.color = Color::WHITE;
                } else {
                    sprite.color = Color::srgb(2.2, 2.2, 2.2);
                }
                if fb_gren.pulse_count % 2 == 1 {
                    emit_vfx(vfx, VfxEvent::RedWarningPulse { pos: next });
                }
            } else {
                if let Some(base) = sprites.and_then(|s| s.special.clone()) {
                    sprite.image = base;
                }
                sprite.color = Color::WHITE;
            }
        }
    }

    tf.translation.x = next.x;
    tf.translation.y = next.y;
    tf.rotate_z(g.spin * dt);
}

/// Steps one BFS-flooding `FlashBangCloud`: expands through open non-solid air
/// cells at `0.04 s` intervals (40 cells total), emitting `WhiteBallsExplosion`
/// puffs and blinding every Mook in the flooded cells for `9.0 s`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn step_flashbang_cloud(
    commands: &mut Commands,
    entity: Entity,
    cloud: &mut FlashBangCloud,
    grid: &TerrainGrid,
    mooks: &mut Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (Without<Grenade>, Without<super::broracus::FlameWaveCloud>),
    >,
    stuns: &mut MessageWriter<FlashStun>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    cloud.elapsed += dt;
    cloud.counter += dt;
    if cloud.elapsed >= FLASH_WAVE_MAX_TIME || cloud.frontier.is_empty() || cloud.remaining == 0 {
        commands.entity(entity).try_despawn();
        return;
    }
    if cloud.counter < FLASH_WAVE_RATE {
        return;
    }
    cloud.counter -= FLASH_WAVE_RATE;

    let current = std::mem::take(&mut cloud.frontier);
    let mut next_frontier: Vec<(usize, usize, i32, i32)> = Vec::new();
    let max_c = grid.width as i32;
    let max_r = grid.height as i32;

    for (col, row, dc_prev, dr_prev) in current {
        if cloud.remaining == 0 {
            break;
        }
        cloud.remaining -= 1;
        cloud.cells_flashed += 1;
        let center = Vec2::new(col as f32 * TILE, row as f32 * TILE + 4.0);
        emit_vfx(vfx, VfxEvent::FlashBangPuff { pos: center });
        stuns.write(FlashStun {
            pos: center,
            radius: 22.0,
        });
        for (_, mut mook, _extra, mtf) in mooks.iter_mut() {
            if !mook.alive {
                continue;
            }
            let mpos = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
            if mpos.distance(center) <= 22.0 {
                let newly_blinded = mook.stun < FLASH_BLIND_TIME * 0.5;
                mook.stun = mook.stun.max(FLASH_BLIND_TIME);
                if newly_blinded {
                    emit_vfx(
                        vfx,
                        VfxEvent::AlertBubble {
                            pos: mtf.translation.truncate() + Vec2::new(0.0, 14.0),
                        },
                    );
                }
            }
        }

        // Exact `FlashBangExplosion.RunPoints` directional BFS across open air cells.
        for (dc, dr) in [(-1_i32, 0_i32), (1, 0), (0, -1), (0, 1)] {
            if dc < 0 && dc_prev > 0 {
                continue;
            }
            if dc > 0 && dc_prev < 0 {
                continue;
            }
            if dr < 0 && dr_prev > 0 {
                continue;
            }
            if dr > 0 && dr_prev < 0 {
                continue;
            }
            let nc = col as i32 + dc;
            let nr = row as i32 + dr;
            if nc < 0 || nr < 0 || nc >= max_c || nr >= max_r {
                continue;
            }
            if grid.is_solid(nc, nr) {
                continue;
            }
            let key = (nc as usize, nr as usize);
            if cloud.visited.insert(key) {
                next_frontier.push((key.0, key.1, dc, dr));
            }
        }
    }

    cloud.frontier = next_frontier;
    if cloud.frontier.is_empty() || cloud.remaining == 0 {
        commands.entity(entity).try_despawn();
    }
}

/// `PistolWhipBro.StartCustomMelee`: starts or queues follow-up Pistol Whip (`meleeType = 12`).
pub(crate) fn start_pistol_whip(player: &Player, input: &PlayerInput, fb: &mut PlayerFeedback) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    let stance = if !player.grounded {
        RambroKnifeStance::Jumping
    } else if input.move_x.abs() > 0.1 {
        RambroKnifeStance::Dashing
    } else {
        RambroKnifeStance::Standing
    };
    if !b.brohard_whip_active || b.brohard_whip_frame > 4 {
        b.brohard_whip_active = true;
        b.brohard_whip_stance = stance;
        b.brohard_whip_frame = 0;
        b.brohard_whip_counter = -0.05;
        b.brohard_whip_followup = false;
        b.brohard_whip_hit = false;
    } else {
        b.brohard_whip_followup = true;
    }
}

/// Cancels Bro Hard's Pistol Whip cleanly (completion or Fire cancel).
pub(crate) fn cancel_pistol_whip(b: &mut ActiveSpecialBuffs) {
    b.brohard_whip_active = false;
    b.brohard_whip_frame = 0;
    b.brohard_whip_counter = 0.0;
    b.brohard_whip_followup = false;
    b.brohard_whip_hit = false;
}

/// `PistolWhipBro.RunCustomMeleeMovement` delegates directly to `RunKnifeMeleeMovement`.
pub(crate) fn apply_pistol_whip_movement(
    player: &mut Player,
    b: &mut ActiveSpecialBuffs,
    run_speed: f32,
) {
    match b.brohard_whip_stance {
        RambroKnifeStance::Dashing => {
            if b.brohard_whip_frame <= 1 {
                player.vel.x = 0.0;
                player.vel.y = 0.0;
            } else if b.brohard_whip_frame <= 3 {
                player.vel.x = player.facing * run_speed;
                player.vel.y = 0.0;
            } else {
                player.vel.x = player.facing * run_speed * 0.3;
            }
        }
        RambroKnifeStance::Standing => {
            if !player.grounded {
                cancel_pistol_whip(b);
            }
        }
        RambroKnifeStance::Jumping => {}
    }
}

/// Steps `PistolWhipBro.AnimateCustomMelee` + `PerformPistolWhip`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_pistol_whip(
    commands: &mut Commands,
    player: &Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    t: f32,
) {
    let mut should_strike = false;
    {
        let Some(b) = fb.buffs.as_deref_mut() else {
            return;
        };
        if !b.brohard_whip_active {
            return;
        }
        b.brohard_whip_counter += t;
        while b.brohard_whip_counter >= WHIP_FRAME_RATE {
            b.brohard_whip_counter -= WHIP_FRAME_RATE;
            b.brohard_whip_frame += 1;
            let f = b.brohard_whip_frame;
            if f == 1 || (2..=4).contains(&f) {
                b.brohard_whip_counter -= 0.0334;
            }
            if f == 3 && !b.brohard_whip_hit {
                should_strike = true;
            }
            if f >= 4 {
                if b.brohard_whip_followup {
                    b.brohard_whip_frame = 1;
                    b.brohard_whip_counter -= 0.08;
                    b.brohard_whip_followup = false;
                    b.brohard_whip_hit = false;
                } else {
                    cancel_pistol_whip(b);
                }
                break;
            }
        }
    }

    if should_strike {
        emit_sfx(&mut fb.sfx, Sfx::Melee);
        let dir = player.facing;
        let hit_pos = pos + Vec2::new(dir * 11.0, 8.0);
        let whip_def = bro_defs::ProjectileDef {
            class: "PistolWhip",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 18.0,
            draw_h: 32.0,
            damage: WHIP_DAMAGE,
            life: 0.06,
            size: 10.0,
            affect_scenery: false,
            wide: true,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 2,
        };
        commands.spawn((
            Bullet {
                vel: Vec2::new(dir * WHIP_KNOCK_X, 0.0),
                life: whip_def.life,
                anim_time: 0.0,
                def: whip_def,
                pierce_left: 2,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(hit_pos.x, hit_pos.y, Z_BULLET),
        ));

        try_whip_terrain(commands, grid, fb, pos, dir);
        if let Some(b) = fb.buffs.as_deref_mut() {
            b.brohard_whip_hit = true;
        }
    }
}

fn try_whip_terrain(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    dir: f32,
) {
    let start = pos + Vec2::new(-dir * 4.0, 4.0);
    let end = pos + Vec2::new(dir * 16.0, 4.0);
    let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(grid, start, end, Vec2::splat(3.0)) else {
        return;
    };
    if grid.raw(tx as i32, ty as i32) == 16 {
        let variant = crate::terrain::barrel_variant_at(grid, fb.level.as_deref(), tx, ty);
        grid.cells[ty][tx] = 0;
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
        return;
    }
    if let Some(hp) = fb.terrain_hp.as_deref_mut() {
        match damage_terrain_cell(grid, hp, tx, ty, WHIP_TERRAIN_DAMAGE) {
            CellDamageResult::Destroyed(raw) => {
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                if let Some(pending) = fb.bridges.as_deref_mut() {
                    schedule_bridge_crumble(grid, pending, tx, ty, raw == 4);
                }
                if let Some(pending) = fb.collapses.as_deref_mut() {
                    schedule_collapse_above(grid, pending, tx, ty, raw, 0.55);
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
            }
            CellDamageResult::Chipped(raw) => {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood: matches!(raw, 4 | 18),
                        count: 2,
                    },
                );
            }
            CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
        }
    }
}

/// Exact `PistolWhipBro.AnimateCustomMelee` sprite coordinates in `4_body.rgba`:
/// `row 8, cols 27..=31` (`spritePixelHeight * 9`).
pub(crate) fn pistol_whip_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    let col = 27 + b.brohard_whip_frame.clamp(0, 4) as usize;
    (col, 8)
}
