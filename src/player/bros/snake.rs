//! **Snake Broskin (`id = 9`, `SnakeBroskin.cs` + `BulletBroHard.cs` +
//! `GrenadeHologram.cs` + `DecoyHologram.cs`)** — exact 1-to-1 parity module.
//!
//! Extracted from `SnakeBroskin.cs`, `BulletBroHard.cs`, `GrenadeHologram.cs`,
//! `DecoyHologram.cs`, and serialized `SNAKEBROSKIN_anim` /
//! `Bullet Snake Broskin` / `GrenadeHologram` prefabs:
//! - **Primary (Dual Silenced MAC-10s — `SnakeBroskin.UseFire` / `FireWeapon` + `BulletBroHard`):**
//!   - Rapid `0.05 s` fire rate (`20 rounds/s`), alternating front/back muzzles:
//!     - Front gun: `(X + 12.5*dir, Y + 8.5)`, `gunFrame = 3` (`3 -> 2 -> 1 -> 0`).
//!     - Back gun: `(X + 4.5*dir, Y + 8.5)`, `gunFrame = 6` (`6 -> 5 -> 4 -> 0`).
//!   - Exact upward-biased circular spray (`Math.Point3OnCircle(rand * 0.3 - 0.075, 300)`)
//!     with `BulletBroHard` (`runProjectileCount = 5`, `t = 0.5*dt` -> `2.5×`
//!     effective velocity `750 px/s` & `0.07 s` real-time life = exact `52.5 px`
//!     zippy silenced burst!).
//!   - Firing automatically folds the hang glider (`DeactivateGlider`).
//! - **Passive (Escape from New York Hang Glider — `SnakeBroskin.ApplyFallingGravity`):**
//!   - Holding Jump while falling deploys the Hang Glider (`row 9 cols 0..=18`,
//!     19 live pitch-angle sprites!).
//!   - Holding Up/Down rotates velocity vector at `±180°/s * dir`, gentle
//!     aerodynamic stall/lift gravity, hides gun while gliding, and folds cleanly
//!     on landing, firing, melee, special, wall-drag, or ladder.
//! - **Special (Hologram Decoy + Flipping-Off Teleport + Lethal Auto-Save):**
//!   - `2` hologram grenades (`originalSpecialAmmo = 2`), `500 px/s²` `Shrapnel`
//!     gravity; on floor touch (`bounceY && yI <= 0`), freezes immediately and
//!     projects a glowing cyan 28-frame dancing `HologramDecoy` (`row 11 cols 0..=27`
//!     @ `0.10 s`, `15 s` life).
//!   - 2nd Special press (even at `0` ammo) plays Snake's flipping-off taunt
//!     (`row 10 cols 25..=28`, `0.075 s/frame`) -> frame 4 starts the `0.75 s`
//!     invisible/invulnerable hologram fade (`StartTeleportToHologram`), leaving
//!     a fading cyan ghost (`SnakeHoloGhost`, `row 10 col 28`), then warps Snake
//!     to the hologram with a `20 dmg` / `16 px` telefrag burst!
//!   - **Lethal Auto-Save (`SnakeBroskin.Damage`):** if Snake takes fatal damage
//!     while a live hologram exists, he cancels death and automatically teleports
//!     to safety at the hologram!
//! - **Custom Melee (`meleeType = 5` — Spiked Baseball Bat):**
//!   - `row 9 cols 24..=31`, `frameRate = 0.025 s`, `-0.0334 s` on frames 1 & 2,
//!     dashing lunge on frames `2..=4`, `PerformBaseBallBatHit` on frame 3
//!     (`damage = 5`, massive home-run knockback `(450*dir, +220)` at
//!     `(X + 15*dir, Y + 10)` with `TryMeleeTerrain` `2 dmg`), combo follow-up
//!     (`frame <= 4`), Fire cancel, and live grenade throwback.

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef, SpecialDef};
use crate::audio::{Sfx, emit_sfx};
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, TerrainGrid, collides_solid_centered, damage_terrain_cell,
    schedule_bridge_crumble, schedule_collapse_above, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::frame_rect;
use super::super::specials::{BarrelExplosion, Explosion, Grenade, HologramDecoy};
use super::super::weapons::spawn_primary_shot;
use super::super::*;

/// `SnakeBroskin.UseFire` / `FireWeapon` + `BulletBroHard` (`runProjectileCount = 5`) constants.
pub(crate) const FRONT_MUZZLE_X: f32 = 12.5;
pub(crate) const BACK_MUZZLE_X: f32 = 4.5;
pub(crate) const SMG_MUZZLE_Y: f32 = 8.5;
pub(crate) const SMG_BASE_SPEED: f32 = 300.0;
pub(crate) const BULLET_BROHARD_TIME_SCALE: f32 = 2.5; // 5 substeps * 0.5 * dt

/// `GrenadeHologram.cs` + `SnakeBroskin.StartTeleportToHologram` constants.
pub(crate) const HOLO_GRENADE_FUSE: f32 = 2.0;
pub(crate) const HOLO_GRENADE_GRAVITY: f32 = 500.0;
pub(crate) const HOLO_DECOY_LIFE: f32 = 15.0;
pub(crate) const HOLO_DANCE_FRAME_RATE: f32 = 0.10;
pub(crate) const HOLO_DANCE_FRAMES: usize = 28;
pub(crate) const FLIP_OFF_FRAME_RATE: f32 = 0.075;
pub(crate) const TELEPORT_FADE_TIME: f32 = 0.75;
pub(crate) const TELEFRAG_RADIUS: f32 = 16.0;
pub(crate) const TELEFRAG_DAMAGE: i32 = 20;

/// `SnakeBroskin.PerformBaseBallBatHit` (`meleeType = 5`) constants.
pub(crate) const BAT_FRAME_RATE: f32 = 0.025;
pub(crate) const BAT_DAMAGE: i32 = 5;
pub(crate) const BAT_TERRAIN_DAMAGE: i32 = 2;
pub(crate) const BAT_KNOCK_X: f32 = 450.0;
pub(crate) const BAT_KNOCK_Y: f32 = 220.0;

/// Marker on Snake Broskin's thrown `GrenadeHologram` before floor activation.
#[derive(Component, Debug, Default)]
pub struct SnakeHoloGrenade;

/// 28-frame dancing animation state attached to Snake's green `HologramDecoy`
/// (`DecoyHologram.cs`: 6-frame `Hologram BG` intro beam -> `row 11, cols 0..=27`
/// dance @ `0.10 s` + shimmering projector cone frames `6..=7`).
#[derive(Component, Debug, Default)]
pub struct SnakeHoloDance {
    pub anim_time: f32,
    pub bg: Option<Entity>,
}

/// Child `Hologram BG` (`48×48` × 8 frames) green projector cone behind `DecoyHologram`.
#[derive(Component, Debug, Default)]
pub struct SnakeHoloBg;

/// Fading green ghost left behind when Snake teleports (`CreateHoloTrailInstance`).
#[derive(Component, Debug)]
pub struct SnakeHoloGhost {
    pub life: f32,
    pub max_life: f32,
}

pub(crate) const HOLO_INTRO_FRAMES: usize = 6;
pub(crate) const HOLO_BG_SIZE: f32 = 48.0;
pub(crate) const HOLO_GREEN: Color = Color::srgba(0.15, 1.0, 0.25, 0.90);

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0x5A4E_B405;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

/// `SnakeBroskin.UseFire` + `FireWeapon`: alternating front/back silenced
/// MAC-10s with `BulletBroHard` `2.5×` speed (`750 px/s`) and `0.07 s` life.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_silenced_smgs(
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
            b.snake_glider_active = false;
            let cur = b.dual_muzzle_alt;
            b.dual_muzzle_alt = !cur;
            cur
        })
        .unwrap_or(false);

    player.gun_frame = if frontgun { 3 } else { 6 };
    player.gun_counter = 0.0;

    let muzzle_x = if frontgun {
        FRONT_MUZZLE_X
    } else {
        BACK_MUZZLE_X
    };
    let muzzle = Vec2::new(pos.x + dir * muzzle_x, pos.y + SMG_MUZZLE_Y);

    // `Math.Point3OnCircle(Random.value * 0.3f - 0.075f, 300f)` scaled by
    // `BulletBroHard` (`runProjectileCount = 5` * `0.5 * dt` = `2.5×`).
    let angle = next_unit(rng) * 0.30 - 0.075;
    let eff_speed = SMG_BASE_SPEED * BULLET_BROHARD_TIME_SCALE;
    let vx = dir * (angle.cos().abs() * eff_speed);
    let vy = angle.sin() * eff_speed;

    let mut pdef = def.projectile;
    pdef.life = def.projectile.life / BULLET_BROHARD_TIME_SCALE;

    spawn_primary_shot(
        commands,
        muzzle,
        Vec2::new(vx, vy),
        pdef,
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

/// `SnakeBroskin.ApplyFallingGravity` + `RunFalling`: deploys Hang Glider when
/// holding Jump while descending and runs exact aerodynamic pitch/stall math.
pub(crate) fn step_glider_gravity(
    player: &mut Player,
    b: &mut ActiveSpecialBuffs,
    input: &PlayerInput,
    t: f32,
) -> bool {
    if player.grounded || player.on_ladder || player.wall_dir != 0 {
        b.snake_glider_active = false;
        return false;
    }
    if !b.snake_glider_active && player.vel.y < -15.0 && input.jump_held {
        b.snake_glider_active = true;
    }
    if !b.snake_glider_active {
        return false;
    }
    if !input.jump_held {
        b.snake_glider_active = false;
        return false;
    }

    // Exact `SnakeBroskin.ApplyFallingGravity` (lines 113–149).
    let mut v = player.vel.clamp_length_max(400.0) * (1.0 - t * 0.5);
    let dir = player.facing;
    if input.move_y > 0.0 && (v.x.abs() > 50.0 || v.y < 0.0) {
        let ang = (180.0 * t * dir).to_radians();
        v = Vec2::from_angle(ang).rotate(v);
    } else if input.move_y < 0.0 && (v.x.abs() > 50.0 || v.y > 0.0) {
        let ang = (-180.0 * t * dir).to_radians();
        v = Vec2::from_angle(ang).rotate(v);
    }
    let mag = v.length();
    if v.y > 0.0 {
        v.y -= 1100.0 * t * 0.1;
    }
    if mag < 150.0 {
        v.y -= 1100.0 * t * (1.0 - mag / 150.0) * 0.75;
    }
    if v.x.abs() < 200.0 && v.y < 0.0 {
        v.y -= 1100.0 * t * (1.0 - v.x.abs() / 200.0) * 0.5;
    }
    player.vel = v;
    true
}

/// Exact `SnakeBroskin.AnimateActualJumpingFrames` glider sprite (`row 9 cols 0..=18`).
pub(crate) fn glider_body_frame(vel: Vec2) -> (usize, usize) {
    let angle = vel.y.atan2(vel.x.abs().max(0.01));
    let idx = 18 - (((angle / std::f32::consts::PI) + 0.5) * 18.99).floor() as i32;
    (idx.clamp(0, 18) as usize, 9)
}

/// Spawns Snake Broskin's `GrenadeHologram` special (`500 px/s²` gravity).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_holo_grenade(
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
            life: HOLO_GRENADE_FUSE,
            spin: 0.0,
            def: sdef,
            stuck: false,
        },
        SnakeHoloGrenade,
        Sprite {
            image: simage,
            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
            ..default()
        },
        Transform::from_xyz(gx, gy, Z_BULLET - 0.2),
    ));
}

/// Steps Snake's thrown `GrenadeHologram`: on floor landing (`bounceY && yI <= 0`),
/// stops dead and activates the glowing green `Hologram BG` cone + 28-frame
/// dancing `HologramDecoy` (`15 s`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_holo_grenade(
    commands: &mut Commands,
    entity: Entity,
    g: &mut Grenade,
    tf: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    sprites: Option<&PlayerSprites>,
    vfx_sprites: Option<&crate::vfx::VfxSprites>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    dt: f32,
) {
    let prev = tf.translation.truncate();
    g.vel.y -= HOLO_GRENADE_GRAVITY * dt;
    let mut next = prev + g.vel * dt;

    if collides_solid_centered(grid, Vec2::new(next.x, prev.y), GRENADE_HALF) {
        g.vel.x *= -0.6;
        g.vel.y *= 0.8;
        next.x = prev.x;
    }
    let hit_y = collides_solid_centered(grid, Vec2::new(next.x, next.y), GRENADE_HALF);
    if hit_y && g.vel.y <= 0.0 {
        // `GrenadeHologram.Bounce`: floor contact activates the dancing decoy immediately!
        let floor_pos = Vec2::new(next.x, prev.y);
        activate_hologram_decoy(commands, floor_pos, sprites, vfx_sprites, sfx);
        commands.entity(entity).try_despawn();
        return;
    }
    if hit_y {
        g.vel.y *= -0.4;
        next.y = prev.y;
    }

    g.life -= dt;
    if g.def.frames > 1 {
        let f = (((HOLO_GRENADE_FUSE - g.life).abs() / 0.12) as u32) % g.def.frames;
        sprite.rect = Some(Rect::new(
            f as f32 * g.def.frame_w,
            0.0,
            (f + 1) as f32 * g.def.frame_w,
            g.def.frame_h,
        ));
    }

    let world = grid.world_size();
    if g.life <= 0.0 || next.y < -64.0 || next.x < -32.0 || next.x > world.x + 32.0 {
        if g.life <= 0.0 {
            activate_hologram_decoy(commands, next, sprites, vfx_sprites, sfx);
        }
        commands.entity(entity).try_despawn();
        return;
    }

    tf.translation.x = next.x;
    tf.translation.y = next.y;
}

fn activate_hologram_decoy(
    commands: &mut Commands,
    pos: Vec2,
    sprites: Option<&PlayerSprites>,
    vfx_sprites: Option<&crate::vfx::VfxSprites>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
) {
    let image = sprites.map(|s| s.body.clone()).unwrap_or_default();
    let bg_img = vfx_sprites.map(|v| v.hologram_bg.clone());
    emit_sfx(sfx, Sfx::HoloActivate);
    // Floor top is `pos.y - GRENADE_HALF.y` (`pos.y - 4.0`).
    // `DecoyHologram`: `Hologram BG` metal base sits flush on the floor (`+24` center
    // for 48×48 sprite), while Snake's green dancing body sits inside the cone
    // (`+SPRITE_OFFSET_Y + 2.0`), revealed after the 6-frame intro beam (`0.60 s`).
    let floor_y = pos.y - 4.0;
    let body_y = floor_y + SPRITE_OFFSET_Y + 2.0;
    let mut bg_entity = None;
    let parent = commands
        .spawn((
            Sprite {
                image,
                rect: Some(frame_rect(0, 11)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                color: Color::srgba(0.15, 1.0, 0.25, 0.0),
                ..default()
            },
            Transform::from_xyz(pos.x, body_y, Z_BULLET - 0.1),
            HologramDecoy {
                timer: HOLO_DECOY_LIFE,
            },
            SnakeHoloDance::default(),
        ))
        .id();
    if let Some(bg_handle) = bg_img {
        let bg = commands
            .spawn((
                Sprite {
                    image: bg_handle,
                    rect: Some(Rect::new(0.0, 0.0, HOLO_BG_SIZE, HOLO_BG_SIZE)),
                    custom_size: Some(Vec2::splat(HOLO_BG_SIZE)),
                    color: Color::srgba(1.0, 1.0, 1.0, 0.90),
                    ..default()
                },
                // Local offset puts the 48×48 base flush on `floor_y` (`floor_y + 24 - body_y`).
                Transform::from_xyz(0.0, 24.0 - (SPRITE_OFFSET_Y + 2.0), -0.05),
                SnakeHoloBg,
            ))
            .id();
        commands.entity(parent).add_child(bg);
        bg_entity = Some(bg);
    }
    if bg_entity.is_some() {
        commands.entity(parent).insert(SnakeHoloDance {
            anim_time: 0.0,
            bg: bg_entity,
        });
    }
}

/// `SnakeBroskin.StartTeleportToHologram`: spawns a fading green Snake ghost at
/// `pos`, hides Snake, and grants `0.75 s` invulnerability before arrival.
pub(crate) fn start_teleport_to_hologram(
    commands: &mut Commands,
    player: &mut Player,
    b: &mut ActiveSpecialBuffs,
    sprites: &PlayerSprites,
    life: Option<&mut PlayerLife>,
    pos: Vec2,
) {
    b.snake_glider_active = false;
    b.snake_flipping_off = false;
    b.snake_fade_to_holo = true;
    b.snake_fade_timer = TELEPORT_FADE_TIME;
    player.vel = Vec2::ZERO;
    player.using_special = false;
    player.special_thrown = false;
    if let Some(l) = life {
        l.invuln = l.invuln.max(TELEPORT_FADE_TIME + 0.15);
    }
    commands.spawn((
        Sprite {
            image: sprites.body.clone(),
            rect: Some(frame_rect(28, 10)),
            custom_size: Some(Vec2::splat(BODY_SIZE)),
            color: HOLO_GREEN,
            flip_x: player.facing < 0.0,
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y + SPRITE_OFFSET_Y, Z_PLAYER + 0.1),
        SnakeHoloGhost {
            life: TELEPORT_FADE_TIME,
            max_life: TELEPORT_FADE_TIME,
        },
    ));
}

/// `SnakeBroskin.FinishTeleportToHologram`: warps Snake to `(holo.x, holo.y)`,
/// emits the `20 dmg` / `16 px` telefrag burst, and clears the decoy flag.
pub(crate) fn finish_teleport_to_hologram(
    player: &mut Player,
    fb: &mut PlayerFeedback,
    pos_out: &mut Vec2,
) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    b.snake_fade_to_holo = false;
    b.snake_fade_timer = 0.0;
    b.snake_flipping_off = false;
    b.snake_holo_consume = true;
    let dest = b.snake_holo_pos;
    *pos_out = dest;
    player.vel = Vec2::ZERO;
    emit_sfx(&mut fb.sfx, Sfx::HoloTeleport);
    if let Some(booms) = fb.booms.as_deref_mut() {
        booms.write(Explosion {
            pos: dest + Vec2::new(0.0, 8.0),
            radius: TELEFRAG_RADIUS,
            damage: TELEFRAG_DAMAGE,
        });
    }
}

/// `SnakeBroskin.StartCustomMelee`: Spiked Baseball Bat (`meleeType = 5`).
pub(crate) fn start_baseball_bat(player: &Player, input: &PlayerInput, fb: &mut PlayerFeedback) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    b.snake_glider_active = false;
    let stance = if !player.grounded {
        RambroKnifeStance::Jumping
    } else if input.move_x.abs() > 0.1 {
        RambroKnifeStance::Dashing
    } else {
        RambroKnifeStance::Standing
    };
    if !b.snake_bat_active || b.snake_bat_frame > 4 {
        b.snake_bat_active = true;
        b.snake_bat_stance = stance;
        b.snake_bat_frame = 0;
        b.snake_bat_counter = -0.05;
        b.snake_bat_followup = false;
        b.snake_bat_hit = false;
    } else {
        b.snake_bat_followup = true;
    }
}

pub(crate) fn cancel_baseball_bat(b: &mut ActiveSpecialBuffs) {
    b.snake_bat_active = false;
    b.snake_bat_frame = 0;
    b.snake_bat_counter = 0.0;
    b.snake_bat_followup = false;
    b.snake_bat_hit = false;
}

/// `SnakeBroskin.RunCustomMeleeMovement`: forward dash lunge on frames `2..=4`.
pub(crate) fn apply_baseball_bat_movement(
    player: &mut Player,
    b: &mut ActiveSpecialBuffs,
    run_speed: f32,
) {
    match b.snake_bat_stance {
        RambroKnifeStance::Dashing => {
            if b.snake_bat_frame < 2 {
                player.vel.x = 0.0;
                player.vel.y = 0.0;
            } else if b.snake_bat_frame <= 4 {
                player.vel.x = player.facing * run_speed;
                player.vel.y = 0.0;
            } else {
                player.vel.x = 0.0;
            }
        }
        RambroKnifeStance::Standing => {
            if !player.grounded {
                cancel_baseball_bat(b);
            }
        }
        RambroKnifeStance::Jumping => {}
    }
}

/// Steps `SnakeBroskin.AnimateCustomMelee` + `PerformBaseBallBatHit`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_baseball_bat(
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
        if !b.snake_bat_active {
            return;
        }
        b.snake_bat_counter += t;
        while b.snake_bat_counter >= BAT_FRAME_RATE {
            b.snake_bat_counter -= BAT_FRAME_RATE;
            b.snake_bat_frame += 1;
            let f = b.snake_bat_frame;
            if f == 1 || f == 2 {
                b.snake_bat_counter -= 0.0334;
            }
            if f == 3 && !b.snake_bat_hit {
                should_strike = true;
            }
            if f >= 8 {
                if b.snake_bat_followup {
                    b.snake_bat_frame = 1;
                    b.snake_bat_counter -= 0.08;
                    b.snake_bat_followup = false;
                    b.snake_bat_hit = false;
                } else {
                    cancel_baseball_bat(b);
                }
                break;
            }
        }
    }

    if should_strike {
        emit_sfx(&mut fb.sfx, Sfx::Melee);
        let dir = player.facing;
        let hit_pos = pos + Vec2::new(dir * 15.0, 10.0);
        let bat_def = bro_defs::ProjectileDef {
            class: "SnakeBaseballBat",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 24.0,
            draw_h: 32.0,
            damage: BAT_DAMAGE,
            life: 0.06,
            size: 12.0,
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
                vel: Vec2::new(dir * BAT_KNOCK_X, BAT_KNOCK_Y),
                life: bat_def.life,
                anim_time: 0.0,
                def: bat_def,
                pierce_left: 2,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(hit_pos.x, hit_pos.y, Z_BULLET),
        ));
        try_bat_terrain(commands, grid, fb, pos, dir);
        if let Some(b) = fb.buffs.as_deref_mut() {
            b.snake_bat_hit = true;
        }
    }
}

fn try_bat_terrain(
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
                damage: crate::player::BARREL_DAMAGE,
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
        match damage_terrain_cell(grid, hp, tx, ty, BAT_TERRAIN_DAMAGE) {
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

/// Exact `SnakeBroskin.AnimateCustomMelee` spiked bat frames (`row 9 cols 24..=31`).
pub(crate) fn bat_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (24 + b.snake_bat_frame.clamp(0, 7) as usize, 9)
}

/// Exact `SnakeBroskin.AnimateSpecial` flipping-off taunt (`row 10 cols 25..=28`).
pub(crate) fn flip_off_body_frame(frame: i32) -> (usize, usize) {
    (25 + frame.clamp(0, 3) as usize, 10)
}
