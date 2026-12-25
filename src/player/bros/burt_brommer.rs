//! **Burt Brommer (`id = 37`, `BroGummer.cs` + `BulletSnakeBroskin.cs` +
//! `BulletGuidedRobrocop.cs` + `RobrocopTargetingSystem.cs`)** — exact 1-to-1
//! parity module for Burt's `.50 cal` Elephant Gun, steerable sniper targeting
//! reticle + multi-target guided sniper bullet, and sticky satchel melee plant
//! (falling back to `BroBase` punch).
//!
//! Sources:
//! - `BroGummer.cs:47-74` (`Update`: `specialCooldownTimer < 0.13`,
//!   `sachelPackCooldown -= t`, `scanningRange = 10`, mark each living unit once)
//! - `BroGummer.cs:76-94` (`FireSpecial`: despawn reticle + marks, recoil
//!   `xIBlast -= dir * 110`, spawn `specialSniperBulletPrefab` at `(X + 6*dir, Y + 11)`
//!   at `remoteProjectileSpeed = 800`, `BulletGuidedRobrocop` targets)
//! - `BroGummer.cs:96-130` (`UseFire` / `Death` / `FireWeapon`: firing while
//!   aiming calls `FireSpecial`; primary spawns at `(X + 14*dir, Y + 8.5)`,
//!   `(1200*dir, Random.Range(-10, 10))`, recoil `-110*dir`, `extraFireDelay = 0.3`,
//!   `Shake(0.2)`, `gunFrame = 5`; `Death` while aiming calls `UseFire`)
//! - `BroGummer.cs:148-259` (`RunGun`, `LateUpdate` body cell `(0, 9)`,
//!   `UseSpecial` ammo -1, cooldown `0.13 s`, `gunFrame = 12`, `targetingTime = 5`,
//!   reticle start `(X, Y + 6.5)`, `CheckInput` 4-way steering + hero lock + 5 s auto-fire)
//! - `BroGummer.cs:268-303` (`PerformPunchAttack`: plant `SachelPack` on living
//!   Mook within `(8, 8)` of `(X + 6*dir, Y + 6)` or wall at `(X + 6*dir, Y + 10)`
//!   with velocity `(±10, 10)` and cooldown `0.5 s`, else `BroBase` punch)
//! - Prefab `BroGummer` (`extraFireDelay = 0.3`, `remoteProjectileSpeed = 800`,
//!   `originalSpecialAmmo = 5`, `meleeType = 1` Punch),
//!   `Bullet BroGummer` (`damage = 6`, `life = 0.2`, `maxPenetrations = 3`,
//!   `maxWallPenetrations = 1`, `penetrateWalls = 1`),
//!   `specialSniperBulletPrefab` (`BulletGuidedRobrocop`: `damage = 25`,
//!   `life = 2.0`, `projSpeed = 300`, `maxPenetrations = 999`, `penetrateWalls = 1`),
//!   `sachelPackProjectile` (`Sachel Pack Small`: `damage = 25`, `life = 1.0`,
//!   `range = 20`, `heightOffGround = 2`, `bounceX = 0.7`, `bounceY = 0.3`,
//!   `friction = 0.4`),
//!   `broGummerSniperTargetPrefab` (`speed = 125`).
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`BroGummer.cs:108`, no wildlife entities)
//! - `HeroController.FlashSpecialAmmo` (`BroGummer.cs:224`, no HUD flash)
//! - `BulletTimeBoost` (`BroGummer.cs:256-266`, unreferenced helper)
//! - `ThrowBackMook` (`BroGummer.cs:295-303`, no Mook throw-back mechanic)

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::FirePatch;
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::raycast_solid_terrain;
use super::super::weapons::spawn_primary_shot;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, Bullet, Explosion, GUN_ANIM_STEP, Player, Z_BULLET,
};
use super::brobocop::{TARGET_DURATION, TARGET_SPEED};
use super::macbrover::{
    self, BOUNCE_CEILING_Y, BOUNCE_X, BOUNCE_Y, DYNAMITE_HEIGHT_OFF_GROUND, FLOOR_SETTLE_VY,
    FRICTION_X, SACHEL_GRAVITY, SachelPackSticky,
};
use super::{BodyLook, BroCtx, GunLook, Motion, punch};

const PRIMARY_MUZZLE_X: f32 = 14.0;
const PRIMARY_MUZZLE_Y: f32 = 8.5;
const PRIMARY_SPEED: f32 = 1200.0;
const PRIMARY_SPREAD_Y: f32 = 10.0;
const PRIMARY_FIRE_DELAY: f32 = 0.3;
const RECOIL_PUSH: f32 = 110.0;
const PRIMARY_SHAKE: f32 = 0.2;
const PRIMARY_GUN_FRAME: i32 = 5;
const PRIMARY_WALL_PENETRATIONS: i32 = 1;

const SPECIAL_COOLDOWN: f32 = 0.13;
const RETICLE_START_Y: f32 = 6.5;
const RETICLE_SPEED: f32 = TARGET_SPEED;
const AIM_DURATION: f32 = TARGET_DURATION;
const AIM_BODY_CELL: (usize, usize) = (0, 9);
const AIM_GUN_FRAME: i32 = 12;
const SCAN_RANGE: f32 = 10.0;
const SPECIAL_ORIGIN_X: f32 = 6.0;
const SPECIAL_ORIGIN_Y: f32 = 11.0;
const SPECIAL_LAUNCH_SPEED: f32 = 800.0;
const SPECIAL_STEER_SPEED: f32 = 300.0;
const SPECIAL_LIFE: f32 = 2.0;
const SPECIAL_DAMAGE: i32 = 25;
const SPECIAL_PIERCE: i32 = 999;

const SATCHEL_PROBE_X: f32 = 6.0;
const SATCHEL_PROBE_Y: f32 = 6.0;
const SATCHEL_PROBE_HALF_X: f32 = 8.0;
const SATCHEL_PROBE_HALF_Y: f32 = 8.0;
const SATCHEL_WALL_X: f32 = 6.0;
const SATCHEL_WALL_Y: f32 = 10.0;
const SATCHEL_WALL_VEL_X: f32 = 10.0;
const SATCHEL_WALL_VEL_Y: f32 = 10.0;
const SATCHEL_LIFE: f32 = 1.0;
const SATCHEL_DAMAGE: i32 = 25;
const SATCHEL_RANGE: f32 = 20.0;
const SATCHEL_COOLDOWN: f32 = 0.5;
const SATCHEL_CLASS: &str = "SachelPackSmall";

const Z_RETICLE: f32 = Z_BULLET + 5.0;
const Z_MARK_BASE: f32 = Z_BULLET + 5.1;

/// Per-bro runtime state for Burt Brommer (`id = 37`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BurtBrommerState {
    pub fire_delay: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub aiming: bool,
    pub aim_time: f32,
    pub special_cooldown: f32,
    pub reticle: Vec2,
    pub reticle_dir: Vec2,
    pub marks: Vec<Entity>,
    pub plant_cooldown: f32,
    pub(crate) reticle_entity: Option<Entity>,
    pub(crate) mark_entities: Vec<(Entity, Entity)>,
}

/// Visual marker for Burt Brommer's steerable sniper targeting reticle.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct BurtReticle;

/// Visual target-lock marker placed on a Mook marked by Burt's sniper reticle.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BurtMark {
    pub target: Entity,
}

/// Guided sniper projectile state (`BulletGuidedRobrocop`): steers through each
/// living marked target in order at `speed`, then flies straight on.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct GuidedShot {
    pub targets: Vec<Entity>,
    pub speed: f32,
}

/// Remaining solid-wall penetrations for `BulletSnakeBroskin` primary rounds
/// (`Bullet BroGummer.prefab`: `maxWallPenetrations = 1`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallPierce {
    pub left: i32,
    pub last_cell: Option<(usize, usize)>,
}

fn next_spread_y(rng: &mut u32) -> f32 {
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let unit = ((*rng >> 8) as f32) / ((1u32 << 24) as f32);
    (unit * 2.0 - 1.0) * PRIMARY_SPREAD_Y
}

/// Despawns Burt Brommer's active `BurtReticle` and `BurtMark` entities.
pub(crate) fn despawn_markers(commands: &mut Commands, st: &mut BurtBrommerState) {
    if let Some(re) = st.reticle_entity.take() {
        commands.entity(re).try_despawn();
    }
    for (_, me) in st.mark_entities.drain(..) {
        commands.entity(me).try_despawn();
    }
}

fn spawn_reticle(commands: &mut Commands, pos: Vec2) -> Entity {
    let green = Color::srgba(0.28, 1.0, 0.56, 0.85);
    let line = Color::srgba(0.28, 1.0, 0.56, 0.6);
    commands
        .spawn((
            BurtReticle,
            Sprite::from_color(green, Vec2::splat(14.0)),
            Transform::from_xyz(pos.x, pos.y, Z_RETICLE),
        ))
        .with_children(|parent| {
            parent.spawn((
                Sprite::from_color(line, Vec2::new(36.0, 1.5)),
                Transform::from_xyz(0.0, 0.0, 0.01),
            ));
            parent.spawn((
                Sprite::from_color(line, Vec2::new(1.5, 36.0)),
                Transform::from_xyz(0.0, 0.0, 0.02),
            ));
        })
        .id()
}

fn spawn_mark(commands: &mut Commands, target: Entity, pos: Vec2, index: usize) -> Entity {
    let z = Z_MARK_BASE + (index as f32) * 1e-3;
    commands
        .spawn((
            BurtMark { target },
            Sprite::from_color(Color::srgba(1.0, 0.25, 0.25, 0.88), Vec2::splat(12.0)),
            Transform::from_xyz(pos.x, pos.y, z),
        ))
        .id()
}

fn fire_special(ctx: &mut BroCtx) {
    let dir = if ctx.player.facing < 0.0 { -1.0 } else { 1.0 };
    let origin = ctx.pos + Vec2::new(SPECIAL_ORIGIN_X * dir, SPECIAL_ORIGIN_Y);

    let (targets, reticle) = {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return;
        };
        let st = &mut b.burt_brommer;
        despawn_markers(ctx.commands, st);
        st.aiming = false;
        st.aim_time = 0.0;
        st.special_cooldown = SPECIAL_COOLDOWN;
        st.fire_delay = PRIMARY_FIRE_DELAY;
        st.gun_frame = PRIMARY_GUN_FRAME;
        st.gun_counter = 0.0;
        (std::mem::take(&mut st.marks), st.reticle)
    };

    ctx.player.gun_frame = PRIMARY_GUN_FRAME;
    ctx.player.gun_counter = 0.0;
    ctx.player.vel.x -= dir * RECOIL_PUSH;

    let vel = if targets.is_empty() {
        let to_reticle = reticle - origin;
        if to_reticle.length_squared() > 1.0 {
            to_reticle.normalize() * SPECIAL_LAUNCH_SPEED
        } else {
            Vec2::new(dir * SPECIAL_LAUNCH_SPEED, 0.0)
        }
    } else {
        Vec2::new(dir * SPECIAL_LAUNCH_SPEED, 0.0)
    };

    let sdef = ctx.def.special;
    let bdef = bro_defs::ProjectileDef {
        class: "BulletGuidedRobrocop",
        sprite: sdef.sprite,
        frame_w: sdef.frame_w,
        frame_h: sdef.frame_h,
        frames: sdef.frames,
        draw_w: sdef.draw_w,
        draw_h: sdef.draw_h,
        damage: sdef.damage.max(SPECIAL_DAMAGE),
        life: SPECIAL_LIFE,
        size: 8.0,
        affect_scenery: true,
        wide: true,
        horizontal: true,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: SPECIAL_PIERCE as u32,
    };
    let ang = if vel.x >= 0.0 {
        vel.y.atan2(vel.x.max(0.01))
    } else {
        (-vel.y).atan2(-vel.x)
    };
    ctx.commands.spawn((
        Bullet {
            vel,
            life: SPECIAL_LIFE,
            anim_time: 0.0,
            def: bdef,
            pierce_left: SPECIAL_PIERCE,
            hit_cooldown: 0.0,
        },
        GuidedShot {
            targets,
            speed: SPECIAL_STEER_SPEED,
        },
        Sprite {
            image: ctx
                .sprites
                .special
                .clone()
                .or_else(|| ctx.sprites.projectile.clone())
                .unwrap_or_default(),
            rect: Some(Rect::new(0.0, 0.0, bdef.frame_w, bdef.frame_h)),
            custom_size: Some(Vec2::new(bdef.draw_w, bdef.draw_h)),
            flip_x: vel.x > 0.0,
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET).with_rotation(Quat::from_rotation_z(ang)),
    ));

    emit_sfx(&mut ctx.fb.sfx, Sfx::Sniper);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: ctx.pos + Vec2::new(dir * 14.0, 8.0),
            facing: dir,
        },
    );
    if let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(PRIMARY_SHAKE);
    }
}

/// Steps Burt Brommer's cooldowns, gun recoil animation, and sniper targeting
/// reticle + Mook marking (`BroGummer.cs:47-74, 150-250`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let enemies: Vec<(Entity, Vec2)> = ctx
        .fb
        .strikes
        .as_deref()
        .map(|s| s.enemies.clone())
        .unwrap_or_default();
    let world = ctx.grid.world_size();
    let dir = if ctx.player.facing < 0.0 { -1.0 } else { 1.0 };

    let mut start_beep = false;
    let mut lock_count = 0usize;
    let mut should_fire_special = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.burt_brommer;

        if st.fire_delay > 0.0 {
            st.fire_delay = (st.fire_delay - ctx.t).max(0.0);
        }
        if st.special_cooldown > 0.0 {
            st.special_cooldown = (st.special_cooldown - ctx.t).max(0.0);
        }
        if st.plant_cooldown > 0.0 {
            st.plant_cooldown = (st.plant_cooldown - ctx.t).max(0.0);
        }

        // `BroGummer.RunGun`: hold gun frame 12 while aiming; decay recoil otherwise.
        if !st.aiming && ctx.player.wall_dir == 0 && st.gun_frame > 0 {
            st.gun_counter += ctx.t;
            while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
            }
        }
        ctx.player.gun_frame = st.gun_frame;
        ctx.player.gun_counter = st.gun_counter;

        // `TestVanDammeAnim.UseFire`: pressing Fire cancels punch melee.
        if !st.aiming
            && b.punch.active
            && (ctx.input.fire_held || ctx.input.fire_just_pressed)
            && !ctx.player.on_ladder
            && ctx.player.wall_dir == 0
        {
            punch::cancel_punch(b);
        }

        let st = &mut b.burt_brommer;
        if !st.aiming {
            if st.reticle_entity.is_some() || !st.mark_entities.is_empty() {
                despawn_markers(ctx.commands, st);
            }

            // `BroGummer.PressSpecial` / `UseSpecial`: enter sniper targeting immediately.
            let can_start = ctx.input.special_just_pressed
                && st.special_cooldown <= 0.0
                && ctx.player.special_ammo > 0
                && !b.punch.active
                && !ctx.player.on_ladder
                && ctx.player.wall_dir == 0
                && !ctx.player.using_special;
            if can_start {
                ctx.player.special_ammo -= 1;
                let st = &mut b.burt_brommer;
                st.special_cooldown = SPECIAL_COOLDOWN;
                st.aiming = true;
                st.aim_time = AIM_DURATION;
                st.reticle = ctx.pos + Vec2::new(0.0, RETICLE_START_Y);
                st.reticle_dir = Vec2::new(dir, 0.0);
                st.marks.clear();
                st.gun_frame = AIM_GUN_FRAME;
                st.gun_counter = 0.0;
                ctx.player.gun_frame = AIM_GUN_FRAME;
                ctx.player.gun_counter = 0.0;
                ctx.player.vel.x = 0.0;
                st.reticle_entity = Some(spawn_reticle(ctx.commands, st.reticle));
                start_beep = true;
            }
        } else {
            // 4-way cardinal steering (`BroGummer.CheckInput` / `Brobocop.CheckInput`).
            if ctx.input.move_y > 0.1 {
                st.reticle_dir = Vec2::Y;
            } else if ctx.input.move_y < -0.1 {
                st.reticle_dir = Vec2::NEG_Y;
            } else if ctx.input.move_x < -0.1 {
                st.reticle_dir = Vec2::NEG_X;
            } else if ctx.input.move_x > 0.1 {
                st.reticle_dir = Vec2::X;
            }

            st.reticle += st.reticle_dir * RETICLE_SPEED * ctx.t;
            if world.x > 8.0 && world.y > 8.0 {
                st.reticle.x = st.reticle.x.clamp(4.0, world.x - 4.0);
                st.reticle.y = st.reticle.y.clamp(4.0, world.y - 4.0);
            }

            if let Some(re) = st.reticle_entity {
                ctx.commands.entity(re).try_insert(Transform::from_xyz(
                    st.reticle.x,
                    st.reticle.y,
                    Z_RETICLE,
                ));
            } else {
                st.reticle_entity = Some(spawn_reticle(ctx.commands, st.reticle));
            }

            // Keep existing marks attached to their targets (`FollowingObject`).
            for (idx, &(target, mark_e)) in st.mark_entities.iter().enumerate() {
                if let Some(&(_, feet)) = enemies.iter().find(|&&(e, _)| e == target) {
                    let z = Z_MARK_BASE + (idx as f32) * 1e-3;
                    ctx.commands.entity(mark_e).try_insert(Transform::from_xyz(
                        feet.x,
                        feet.y + 8.0,
                        z,
                    ));
                }
            }

            // Mark every living Mook within 10 px of the reticle once (`BroGummer.Update`).
            for &(enemy_e, feet) in &enemies {
                if st.marks.contains(&enemy_e) {
                    continue;
                }
                let center = feet + Vec2::new(0.0, 8.0);
                if center.distance(st.reticle) <= SCAN_RANGE
                    || feet.distance(st.reticle) <= SCAN_RANGE
                {
                    st.marks.push(enemy_e);
                    let me = spawn_mark(ctx.commands, enemy_e, center, st.mark_entities.len());
                    st.mark_entities.push((enemy_e, me));
                    lock_count += 1;
                }
            }

            st.aim_time -= ctx.t;
            let fire_pressed =
                ctx.input.fire_just_pressed || (ctx.input.fire_held && !ctx.player.was_fire);
            let special_repress = ctx.input.special_just_pressed && st.special_cooldown <= 0.0;
            if fire_pressed || special_repress || st.aim_time <= 0.0 {
                should_fire_special = true;
            }
        }
    }

    if start_beep {
        emit_sfx(&mut ctx.fb.sfx, Sfx::FocusBreath);
    }
    for _ in 0..lock_count {
        emit_sfx(&mut ctx.fb.sfx, Sfx::TargetLock);
    }
    if should_fire_special {
        fire_special(ctx);
    }
}

/// Locks standard walking/jumping/firing while steering the sniper reticle.
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.burt_brommer.aiming
}

/// Freezes horizontal movement while aiming; delegates punch lunge otherwise.
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    let aiming = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.burt_brommer.aiming);
    if aiming {
        ctx.player.vel.x = 0.0;
    } else if ctx.fb.buffs.as_deref().is_some_and(|b| b.punch.active) {
        punch::punch_movement(ctx, run_speed);
    }
    Motion::default()
}

/// Fires Burt Brommer's `.50 cal` Elephant Gun primary round
/// (`BroGummer.cs:96-130`, `Bullet BroGummer.prefab`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let blocked = ctx.fb.buffs.as_deref().is_some_and(|b| {
        b.burt_brommer.aiming || b.burt_brommer.fire_delay > 0.0 || b.punch.active
    });
    let can_fire =
        !blocked && !ctx.player.on_ladder && ctx.player.wall_dir == 0 && !ctx.player.using_special;
    let wants_fire = ctx.input.fire_held || ctx.input.fire_just_pressed;
    if !can_fire || !wants_fire {
        return true;
    }

    let dir = if ctx.player.facing < 0.0 { -1.0 } else { 1.0 };
    let origin = ctx.pos + Vec2::new(PRIMARY_MUZZLE_X * dir, PRIMARY_MUZZLE_Y);
    let vel = Vec2::new(PRIMARY_SPEED * dir, next_spread_y(ctx.rng));
    let pdef = ctx.def.projectile;
    let pierce = pdef.max_penetrations.max(1) as i32;

    let bullet_entity = spawn_primary_shot(
        ctx.commands,
        origin,
        vel,
        pdef,
        pierce,
        ctx.sprites.projectile.clone(),
        Color::WHITE,
        dir < 0.0,
    );
    ctx.commands.entity(bullet_entity).insert(WallPierce {
        left: PRIMARY_WALL_PENETRATIONS,
        last_cell: None,
    });

    ctx.player.vel.x -= dir * RECOIL_PUSH;
    ctx.player.gun_frame = PRIMARY_GUN_FRAME;
    ctx.player.gun_counter = 0.0;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.burt_brommer.fire_delay = PRIMARY_FIRE_DELAY;
        b.burt_brommer.gun_frame = PRIMARY_GUN_FRAME;
        b.burt_brommer.gun_counter = 0.0;
    }

    emit_sfx(&mut ctx.fb.sfx, Sfx::Sniper);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin,
            facing: dir,
        },
    );
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::ShellCasing {
            pos: origin - Vec2::new(dir * 6.0, 0.0),
            facing: dir,
        },
    );
    if let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(PRIMARY_SHAKE);
    }
    true
}

/// Instant targeting special is handled in `run_frame`; clear generic special flags.
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
    true
}

fn spawn_planted_satchel(
    ctx: &mut BroCtx,
    mut pos: Vec2,
    mut vel: Vec2,
    stick_to_wall: bool,
) -> bool {
    let stick = if stick_to_wall {
        macbrover::check_spawn_stick(ctx.grid, &mut pos, &mut vel, DYNAMITE_HEIGHT_OFF_GROUND)
    } else {
        macbrover::SpawnStick {
            stuck_left: false,
            stuck_right: false,
            stuck_up: false,
        }
    };

    let pdef = bro_defs::ProjectileDef {
        class: SATCHEL_CLASS,
        sprite: Some("proj/grenade.rgba"),
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 1,
        draw_w: 16.0,
        draw_h: 16.0,
        damage: SATCHEL_DAMAGE,
        life: SATCHEL_LIFE,
        size: 8.0,
        affect_scenery: true,
        wide: false,
        horizontal: true,
        explode_range: SATCHEL_RANGE,
        gravity: SACHEL_GRAVITY,
        bounce_x: BOUNCE_X,
        bounce_y: BOUNCE_Y,
        friction: FRICTION_X,
        max_penetrations: 0,
    };

    let (rot, flip_x) = macbrover::sachel_rotation(vel);
    ctx.commands.spawn((
        Bullet {
            vel,
            life: SATCHEL_LIFE,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        SachelPackSticky {
            stuck_unit: None,
            stuck_local_offset: Vec2::ZERO,
            sticky_to_units: !stick.any(),
            stuck_left: stick.stuck_left,
            stuck_right: stick.stuck_right,
            stuck_up: stick.stuck_up,
            height_off_ground: DYNAMITE_HEIGHT_OFF_GROUND,
            spark_timer: 0.05,
        },
        Sprite {
            image: ctx.sprites.grenade.clone(),
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            flip_x,
            ..default()
        },
        Transform {
            translation: pos.extend(Z_BULLET),
            rotation: rot,
            ..default()
        },
    ));
    stick.any()
}

/// Plants a sticky satchel on a nearby living Mook or adjacent wall, otherwise
/// falls back to shared `BroBase` punch melee (`BroGummer.cs:268-293`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    let (aiming, cooldown_ready) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| (b.burt_brommer.aiming, b.burt_brommer.plant_cooldown <= 0.0))
        .unwrap_or((false, false));
    if aiming {
        return true;
    }

    let dir = if ctx.player.facing < 0.0 { -1.0 } else { 1.0 };
    if cooldown_ready {
        let probe = ctx.pos + Vec2::new(SATCHEL_PROBE_X * dir, SATCHEL_PROBE_Y);
        let mook_hit = ctx.fb.strikes.as_deref().and_then(|sh| {
            sh.enemies
                .iter()
                .filter_map(|&(e, feet)| {
                    let center = feet + Vec2::new(0.0, 6.0);
                    let dx = (center.x - probe.x).abs();
                    let dy = (center.y - probe.y).abs();
                    if dx <= SATCHEL_PROBE_HALF_X && dy <= SATCHEL_PROBE_HALF_Y {
                        Some((dx + dy, e, feet))
                    } else {
                        None
                    }
                })
                .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(_, _, feet)| feet)
        });

        if let Some(mook_feet) = mook_hit {
            spawn_planted_satchel(
                ctx,
                Vec2::new(mook_feet.x, mook_feet.y + 6.0),
                Vec2::new(dir * SATCHEL_WALL_VEL_X, SATCHEL_WALL_VEL_Y),
                false,
            );
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                b.burt_brommer.plant_cooldown = SATCHEL_COOLDOWN;
            }
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
            return true;
        }

        let wall_hit = if dir < 0.0 {
            raycast_solid_terrain(
                ctx.grid,
                ctx.pos + Vec2::new(SATCHEL_WALL_X, SATCHEL_WALL_Y),
                Vec2::NEG_X,
                16.0,
            )
            .is_some()
        } else {
            raycast_solid_terrain(
                ctx.grid,
                ctx.pos + Vec2::new(-SATCHEL_WALL_X, SATCHEL_WALL_Y),
                Vec2::X,
                12.0,
            )
            .is_some()
        };
        if wall_hit {
            let stuck = spawn_planted_satchel(
                ctx,
                ctx.pos + Vec2::new(SATCHEL_WALL_X * dir, SATCHEL_WALL_Y),
                Vec2::new(dir * SATCHEL_WALL_VEL_X, SATCHEL_WALL_VEL_Y),
                true,
            );
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                b.burt_brommer.plant_cooldown = SATCHEL_COOLDOWN;
            }
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
            if stuck {
                emit_sfx(&mut ctx.fb.sfx, Sfx::TileBreakWood);
            }
            return true;
        }
    }

    punch::start_punch(ctx, &punch::DEFAULT_PUNCH);
    true
}

/// Steps shared `BroBase` punch melee, cancelling on wall drag or aiming.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.punch.active
        && (ctx.player.wall_dir != 0 || b.burt_brommer.aiming)
    {
        punch::cancel_punch(b);
    }
    punch::tick_punch(ctx, &punch::DEFAULT_PUNCH);
}

/// Body sprite override: aiming pose `(0, 9)` (`BroGummer.LateUpdate`), else
/// shared `BroBase` punch cell.
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.burt_brommer.aiming {
        return Some(BodyLook {
            sheet: None,
            cell: AIM_BODY_CELL,
        });
    }
    if b.punch.active {
        return Some(BodyLook {
            sheet: None,
            cell: punch::punch_cell(b),
        });
    }
    None
}

/// Gun sprite override: holds frame `12` while aiming, recoil `5..=1` after
/// firing, hidden during punch/ladder/wall-cling.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    if b.burt_brommer.aiming {
        return GunLook {
            sheet: None,
            cell: (AIM_GUN_FRAME as usize, 0),
            size: Vec2::splat(BODY_SIZE),
            offset: Vec2::ZERO,
            hidden: false,
        };
    }
    let hidden = player.using_special || b.punch.active || player.on_ladder || player.wall_dir != 0;
    let cell = if b.burt_brommer.gun_frame > 0 {
        (b.burt_brommer.gun_frame.clamp(0, 15) as usize, 0)
    } else if player.action == Action::DuckRun {
        (8 + (player.frame.max(0) % 8) as usize, 1)
    } else if player.action == Action::Run {
        ((player.frame.max(0) % 8) as usize, 1)
    } else {
        (0, 0)
    };
    GunLook {
        sheet: None,
        cell,
        size: Vec2::splat(BODY_SIZE),
        offset: Vec2::ZERO,
        hidden,
    }
}

/// `BroGummer.Death`: if killed while aiming, fires the guided sniper shot
/// before clearing Burt Brommer state and markers.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    let was_aiming = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.burt_brommer.aiming);
    if was_aiming {
        fire_special(ctx);
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        despawn_markers(ctx.commands, &mut b.burt_brommer);
        b.burt_brommer = BurtBrommerState::default();
        punch::cancel_punch(b);
    }
}

/// Steers Burt Brommer's `GuidedShot` toward each living marked target in
/// order at `guided.speed`, then straight on once all targets are dead.
pub(crate) fn step_guided_shot(
    bullet: &mut Bullet,
    guided: &mut GuidedShot,
    pos: Vec2,
    living_targets: &[(Entity, Vec2)],
    dt: f32,
) {
    while let Some(&target) = guided.targets.first() {
        if let Some(&(_, tpos)) = living_targets.iter().find(|&&(e, _)| e == target) {
            let dir = (tpos - pos).normalize_or_zero();
            if dir.length_squared() > 0.01 {
                let desired = dir * guided.speed;
                let k = (dt * 18.0).clamp(0.0, 1.0);
                bullet.vel = bullet.vel.lerp(desired, k);
                let mag = bullet.vel.length();
                if mag > 1.0 {
                    let target_mag = mag + (guided.speed - mag) * k;
                    bullet.vel = bullet.vel / mag * target_mag;
                }
            }
            break;
        } else {
            guided.targets.remove(0);
        }
    }
}

/// Steps Burt Brommer's planted `SachelPackSmall` (`life = 1 s`, `damage = 25`,
/// `range = 20`) reusing MacBrover's sticky wall/bounce physics.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_satchel(
    commands: &mut Commands,
    entity: Entity,
    bullet: &mut Bullet,
    sticky: &mut SachelPackSticky,
    transform: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    bullet.life -= dt;
    bullet.anim_time += dt;

    let mut pos = transform.translation.truncate();

    if sticky.stuck_unit.is_none() {
        if sticky.is_wall_stuck() {
            macbrover::verify_wall_stick(
                grid,
                &mut pos,
                &mut bullet.vel,
                &mut sticky.stuck_left,
                &mut sticky.stuck_right,
                &mut sticky.stuck_up,
                sticky.height_off_ground,
            );
        }
        if !sticky.is_wall_stuck() {
            bullet.vel.y -= SACHEL_GRAVITY * dt;
            let prev = pos;
            let mut next = prev + bullet.vel * dt;
            let half = Vec2::splat(sticky.height_off_ground.max(2.0));

            if collides_solid_centered(grid, Vec2::new(next.x, prev.y), half) {
                bullet.vel.x = -bullet.vel.x * BOUNCE_X;
                next.x = prev.x;
                sticky.sticky_to_units = false;
            }
            if collides_solid_centered(grid, Vec2::new(next.x, next.y), half) {
                if bullet.vel.y < 0.0 {
                    bullet.vel.x *= FRICTION_X;
                    if bullet.vel.y < FLOOR_SETTLE_VY {
                        bullet.vel.y = -bullet.vel.y * BOUNCE_Y;
                    } else {
                        bullet.vel.y = 0.0;
                    }
                } else {
                    bullet.vel.y = -bullet.vel.y * BOUNCE_CEILING_Y;
                }
                next.y = prev.y;
                sticky.sticky_to_units = false;
            }
            pos = next;
        }
        let (rot, flip_x) = macbrover::sachel_rotation(bullet.vel);
        transform.rotation = rot;
        sprite.flip_x = flip_x;
    }

    transform.translation.x = pos.x;
    transform.translation.y = pos.y;

    sticky.spark_timer -= dt;
    if sticky.spark_timer <= 0.0 {
        sticky.spark_timer = 0.18;
        emit_vfx(
            vfx,
            VfxEvent::BarrelSparks {
                pos: pos + Vec2::new(0.0, 2.0),
            },
        );
    }

    let world = grid.world_size();
    let out_of_bounds =
        pos.x < -32.0 || pos.y < -64.0 || pos.x > world.x + 32.0 || pos.y > world.y + 64.0;
    if bullet.life <= 0.0 || out_of_bounds {
        if !out_of_bounds {
            booms.write(Explosion {
                pos,
                radius: bullet.def.explode_range.max(SATCHEL_RANGE),
                damage: bullet.def.damage.max(SATCHEL_DAMAGE),
            });
            commands.spawn((
                FirePatch::new(2.2, 1),
                Transform::from_xyz(pos.x, pos.y, 0.0),
            ));
            emit_sfx(sfx, Sfx::Explosion);
            emit_vfx(vfx, VfxEvent::FlamePuff { pos });
        }
        commands.entity(entity).try_despawn();
    }
}
