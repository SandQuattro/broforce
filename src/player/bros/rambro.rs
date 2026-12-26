//! **Rambro (`id = 0`, `Rambro.cs` + `BulletRambro.cs` + `BroBase` Knife +
//! `Grenade.cs` / `Shrapnel.cs`)** — exact 1-to-1 parity module.
//!
//! Extracted from `Rambro.cs`, `BulletRambro.cs`, `TestVanDammeAnim.cs`
//! (`UseFire`, `FireWeapon`, `UseSpecial`, `RunKnifeMeleeMovement`,
//! `SetMeleeType`, `ThrowBackGrenade`), `BroBase.cs` (`StartKnifeMelee`,
//! `AnimateKnifeMelee`, `PerformKnifeMeleeAttack`, `TryMeleeTerrain`),
//! `Grenade.cs`, `Shrapnel.cs`, and serialized `RAMBO_anim` / `Bullet Rambo` /
//! `Grenade` / `MachineGunShell` prefabs:
//! - **Primary (M60 — `Rambro.FireWeapon` + `TestVanDammeAnim.UseFire`):**
//!   - Fires `BulletRambro` (`damage = 1`, `life = 0.45 s`, `affectScenery = 1`)
//!     from `(X + 10*dir, Y + 8)` at `(400*dir, Random.Range(-20, 20))` every
//!     `0.10 s`.
//!   - Ejects authentic spinning brass `MachineGunShell` casings (`Rambro.cs:15`)
//!     from `(muzzle.x - 15*dir, muzzle.y + 3)` = `(X - 5*dir, Y + 11)` on a
//!     high over-the-shoulder arc `(-80*dir ± 30, +170 ± 30)` with `Shrapnel`
//!     gravity `500 px/s²`, `2.0..3.0 s` lifetime, and 90° right-angle pixel
//!     tumbling (`rotateAtRightAngles = true`).
//!   - Pressing Fire during a knife slash cancels melee immediately (`UseFire`).
//! - **Special (Frag Grenade — `Grenade.prefab` + `Grenade.cs` + `Shrapnel.cs`):**
//!   - `6` grenades (`originalSpecialAmmo = 6`), thrown on frame 4 of
//!     `AnimateSpecial` (`row 4 cols 17..=24`):
//!     - Standing/air: `(X + 8*dir, Y + 8)`, velocity `(200*dir, 150)`.
//!     - Ducking on ground: `(X + 6*dir, Y + 3)`, velocity `(30*dir, 70)`.
//!   - Exact `Shrapnel` + `Grenade` physics: `life = 2.0 s` (`2.5 * lifeM` with
//!     `lifeM = 0.8`), `gravity = 500 px/s²`, wall bounce (`xI *= -0.6`,
//!     `yI *= 0.8`), floor bounce (`xI *= 0.8 * 0.6 = 0.48`, `yI *= -0.4`),
//!     angular friction (`angularFrictionM = 6.0` rolling spin matched to velocity).
//!   - Head-bonk enemy bounce (`bounceOffEnemies = 1`, `yI < -120`): bonks
//!     living Mooks for `4` damage + knockup and bounces the grenade upward
//!     (`yI = 140`, `xI = clamp(xI * 0.25, -100, 100)`), deduplicated per enemy.
//!   - Red warning pulse (`RunWarnings`): flickers between `grenade` and
//!     `grenadegLOW` at `0.133 s` (`life < 1.0 s`) accelerating to `0.0667 s`
//!     (`life < 0.5 s`), emitting `puff_WarningRed Bigger` (`32×32×6`) pulses
//!     and panicking nearby Mooks within `28 px` (`Map.PanicUnits`).
//!   - Detonates in a `48 px` / `25 dmg` blast (`Grenade.Death`).
//! - **Combat Knife (`meleeType = 0` — `BroBase.AnimateKnifeMelee`):**
//!   - Pressing Melee within `20 px` of a live grenade kicks/throws it forward
//!     (`ThrowBackGrenade`, `(200*dir, 150)`, `min_life = 0.7 s`).
//!   - Three authentic stances (`SetMeleeType`):
//!     - **Standing:** `row 0 cols 25..=31`.
//!     - **Dashing** (moving on ground): `row 5 cols 17..=23` with forward lunge
//!       (`frames 0..=1: 0`, `frames 2..=3: 1.0× speed`, `frames 4..=5: 0.3× speed`
//!       + extra `0.0334 s` hold on frames `4` and `5`).
//!     - **Jumping** (airborne): `row 5 cols 17..=23` with normal air gravity.
//!   - Combo follow-up chaining (`meleeFollowUp`: pressing melee on `frame <= 3`
//!     loops `frame == 6 -> 1` with `counter -= 0.08`).
//!   - Frame-3 impact pause (`-0.066 s`) + `damage = 4` slash hitbox (`14×24`
//!     half-extents at `(X + 8*dir, Y + 8)`) + lingering active frames
//!     (`frame > 3 && !meleeHasHit`) + `TryMeleeTerrain` (`damage = 2`, ignites
//!     barrels, breaks blocks).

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

use super::super::specials::{BarrelExplosion, Explosion, Grenade};
use super::super::weapons::{spawn_primary_shot, spread_next};
use super::super::*;

/// `TestVanDammeAnim.UseFire` & `Rambro.FireWeapon` constants.
pub(crate) const M60_MUZZLE_X: f32 = 10.0;
pub(crate) const M60_MUZZLE_Y: f32 = 8.0;
pub(crate) const M60_SPEED: f32 = 400.0;
pub(crate) const SHELL_OFFSET_FROM_MUZZLE_X: f32 = -15.0;
pub(crate) const SHELL_OFFSET_FROM_MUZZLE_Y: f32 = 3.0;

/// Serialized `Grenade.prefab` (`Grenade.cs` + `Shrapnel.cs`) constants.
pub(crate) const GRENADE_FUSE: f32 = 2.0; // Shrapnel.Launch: 2.5 * lifeM (0.8)
pub(crate) const GRENADE_GRAVITY: f32 = 500.0; // Shrapnel.ApplyGravity
pub(crate) const GRENADE_FRICTION_M: f32 = 0.6;
pub(crate) const GRENADE_BOUNCE_X: f32 = 0.6;
pub(crate) const GRENADE_BOUNCE_Y: f32 = 0.4;
pub(crate) const GRENADE_ANGULAR_FRICTION: f32 = 6.0;
pub(crate) const GRENADE_ENEMY_BOUNCE_MIN_VY: f32 = -120.0;
pub(crate) const GRENADE_ENEMY_BOUNCE_VY: f32 = 140.0; // 50 + 90 / weight (1.0)
pub(crate) const GRENADE_ENEMY_BOUNCE_DAMAGE: i32 = 4;
pub(crate) const GRENADE_PANIC_RADIUS: f32 = 28.0;
pub(crate) const GRENADE_PANIC_INTERVAL: f32 = 0.045;
pub(crate) const GRENADE_THROWBACK_RADIUS: f32 = 20.0;
pub(crate) const GRENADE_THROWBACK_MIN_LIFE: f32 = 0.7;

/// `BroBase.AnimateKnifeMelee` / `PerformKnifeMeleeAttack` constants.
pub(crate) const KNIFE_FRAME_RATE: f32 = 0.025;
pub(crate) const KNIFE_DAMAGE: i32 = 4;
pub(crate) const KNIFE_TERRAIN_DAMAGE: i32 = 2;

/// Active stance for Rambro's authentic 3-stance `BroBase` combat knife.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RambroKnifeStance {
    #[default]
    Standing,
    Dashing,
    Jumping,
}

/// Runtime warning/bounce state attached to Rambro's authentic `Grenade` special.
#[derive(Component, Debug, Default)]
pub struct RambroFragGrenade {
    pub flicker_counter: f32,
    pub panic_counter: f32,
    pub pulse_count: u32,
    pub glow_showing: bool,
    pub bounced_enemies: Vec<Entity>,
}

/// `Rambro.FireWeapon` + `TestVanDammeAnim.UseFire`: fires one `BulletRambro`
/// at `(400*dir, Random.Range(-20, 20))` and ejects a spinning brass
/// `MachineGunShell` casing over Rambro's shoulder.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_m60(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    rng: &mut u32,
    pos: Vec2,
) {
    let dir = player.facing;
    player.gun_frame = 3;
    player.gun_counter = 0.0;

    let muzzle = Vec2::new(pos.x + dir * M60_MUZZLE_X, pos.y + M60_MUZZLE_Y);
    let vy = spread_next(rng); // exact Random.Range(-20, 20)

    spawn_primary_shot(
        commands,
        muzzle,
        Vec2::new(dir * M60_SPEED, vy),
        def.projectile,
        1,
        sprites.projectile.clone(),
        Color::WHITE,
        dir < 0.0,
    );

    emit_sfx(&mut fb.sfx, Sfx::BroPrimary);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::RambroShellCasing {
            pos: Vec2::new(
                muzzle.x + dir * SHELL_OFFSET_FROM_MUZZLE_X,
                muzzle.y + SHELL_OFFSET_FROM_MUZZLE_Y,
            ),
            facing: dir,
        },
    );
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing: dir,
        },
    );
}

/// `TestVanDammeAnim.UseSpecial` for Rambro (`Grenade.prefab`): spawns a
/// `2.0 s` frag grenade with authentic `500 px/s²` `Shrapnel` gravity, rolling
/// friction, enemy head-bonk bounce, and red warning pulse.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_frag_grenade(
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
            life: GRENADE_FUSE,
            spin: (-dir * 260.0_f32).to_radians(),
            def: sdef,
            stuck: false,
        },
        RambroFragGrenade::default(),
        Sprite {
            image: simage,
            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
            ..default()
        },
        Transform::from_xyz(gx, gy, Z_BULLET - 0.2),
    ));
}

/// `TestVanDammeAnim.PressHighFiveMelee` -> `ThrowBackGrenade`: if a live
/// grenade sits within `20 px` of Rambro's waist, throws it forward with
/// `SetMinLife(0.7)`.
pub(crate) fn try_throw_back_grenade(
    player_pos: Vec2,
    dir: f32,
    grenades: &mut Query<(Entity, &mut Grenade, &mut Transform)>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
) -> bool {
    let waist = player_pos + Vec2::new(0.0, 8.0);
    let mut best: Option<(Entity, f32)> = None;
    for (entity, g, tf) in grenades.iter() {
        if g.def.class == "SachelPackTurkey" {
            continue;
        }
        let d = tf.translation.truncate().distance(waist);
        if d <= GRENADE_THROWBACK_RADIUS && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((entity, d));
        }
    }
    let Some((entity, _)) = best else {
        return false;
    };
    if let Ok((_, mut g, mut tf)) = grenades.get_mut(entity) {
        g.stuck = false;
        g.vel = Vec2::new(dir * 200.0, 150.0);
        g.spin = (-dir * 260.0_f32).to_radians();
        g.life = g.life.max(GRENADE_THROWBACK_MIN_LIFE);
        tf.translation.x = player_pos.x + dir * 8.0;
        tf.translation.y = player_pos.y + 8.0;
        emit_sfx(sfx, Sfx::Melee);
        return true;
    }
    false
}

/// Steps one `RambroFragGrenade` matching `Grenade.cs` + `Shrapnel.cs`:
/// `500 px/s²` gravity, exact wall/floor bounces & angular friction, falling
/// enemy head-bonk bounce, red warning glow/pulse, and Mook panic.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn step_frag_grenade(
    commands: &mut Commands,
    entity: Entity,
    g: &mut Grenade,
    frag: &mut RambroFragGrenade,
    tf: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    sprites: Option<&PlayerSprites>,
    vfx_sprites: Option<&VfxSprites>,
    mooks: &mut Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (Without<Grenade>, Without<super::broracus::FlameWaveCloud>),
    >,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    let prev = tf.translation.truncate();
    g.vel.y -= GRENADE_GRAVITY * dt;
    let mut next = prev + g.vel * dt;

    // `Grenade.BounceOffEnemies`: falling grenade bonks living Mooks on the head.
    if g.vel.y < GRENADE_ENEMY_BOUNCE_MIN_VY {
        let probe = Vec2::new(next.x, next.y + 2.0);
        for (me, mut mook, _extra, mtf) in mooks.iter_mut() {
            if !mook.alive || frag.bounced_enemies.contains(&me) {
                continue;
            }
            let mcenter = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
            if (mcenter.x - probe.x).abs() <= 10.0 && (mcenter.y - probe.y).abs() <= 12.0 {
                frag.bounced_enemies.push(me);
                let bonk_vx = g.vel.x;
                g.vel.y = GRENADE_ENEMY_BOUNCE_VY;
                g.vel.x = (g.vel.x * 0.25).clamp(-100.0, 100.0);
                g.spin = (-g.vel.x * GRENADE_ANGULAR_FRICTION).to_radians();
                mook.vel.x = (mook.vel.x + bonk_vx * 0.35).clamp(-140.0, 140.0);
                mook.vel.y = mook.vel.y.max(60.0);
                mook.stun = mook.stun.max(0.22);
                spawn_bounce_damage_hitbox(commands, mcenter, bonk_vx);
                emit_sfx(sfx, Sfx::Melee);
                emit_vfx(
                    vfx,
                    VfxEvent::TileChip {
                        pos: Vec2::new(next.x, next.y - 2.0),
                        wood: false,
                        count: 2,
                    },
                );
                break;
            }
        }
    }

    // Exact `Grenade.Bounce`: wall bounce (xI *= -0.6, yI *= 0.8),
    // floor bounce (xI *= 0.8 * frictionM = 0.48, yI *= -0.4), ceiling bounce.
    let hit_x = collides_solid_centered(grid, Vec2::new(next.x, prev.y), GRENADE_HALF);
    if hit_x {
        g.vel.y *= 0.8;
        g.spin = (-g.vel.x.signum() * g.vel.y * GRENADE_ANGULAR_FRICTION).to_radians();
        g.vel.x *= -GRENADE_BOUNCE_X;
        next.x = prev.x;
    }
    let hit_y = collides_solid_centered(grid, Vec2::new(next.x, next.y), GRENADE_HALF);
    if hit_y {
        if g.vel.y < 0.0 {
            g.vel.x *= 0.8 * GRENADE_FRICTION_M;
            g.spin = (-g.vel.x * GRENADE_ANGULAR_FRICTION).to_radians();
        } else {
            g.vel.x *= 0.8;
            g.spin = (g.vel.x * GRENADE_ANGULAR_FRICTION).to_radians();
        }
        g.vel.y *= -GRENADE_BOUNCE_Y;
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
            booms.write(Explosion {
                pos: next,
                radius: g.def.range,
                damage: g.def.damage,
            });
        }
        commands.entity(entity).try_despawn();
        return;
    }

    // `Grenade.RunWarnings`: red glow flicker, `puff_WarningRed Bigger` pulses,
    // and Mook panic within 28 px during the final 0.5 s.
    if g.life < 1.0 {
        let fast = g.life < 0.5;
        if fast {
            frag.panic_counter -= dt;
            if frag.panic_counter <= 0.0 {
                frag.panic_counter += GRENADE_PANIC_INTERVAL;
                for (_, mook, extra, mtf) in mooks.iter_mut() {
                    if !mook.alive {
                        continue;
                    }
                    let mpos = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
                    if mpos.distance(next) <= GRENADE_PANIC_RADIUS
                        && let Some(mut ex) = extra
                    {
                        ex.panic = ex.panic.max(0.9);
                        ex.panic_dir = if mpos.x >= next.x { 1.0 } else { -1.0 };
                    }
                }
            }
        }
        let interval = if fast { 0.0667 } else { 0.133 };
        frag.flicker_counter += dt;
        if frag.flicker_counter > interval {
            frag.flicker_counter -= interval;
            frag.glow_showing = !frag.glow_showing;
            if frag.glow_showing {
                frag.pulse_count += 1;
                if let Some(vs) = vfx_sprites {
                    sprite.image = vs.grenade_glow.clone();
                    sprite.color = Color::WHITE;
                } else {
                    sprite.color = Color::srgb(2.2, 0.35, 0.35);
                }
                if frag.pulse_count % 2 == 1 {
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

fn spawn_bounce_damage_hitbox(commands: &mut Commands, pos: Vec2, vx: f32) {
    let bdef = bro_defs::ProjectileDef {
        class: "GrenadeBounce",
        sprite: None,
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 1,
        draw_w: 16.0,
        draw_h: 16.0,
        damage: GRENADE_ENEMY_BOUNCE_DAMAGE,
        life: 0.04,
        size: 8.0,
        affect_scenery: false,
        wide: false,
        horizontal: true,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 1,
    };
    commands.spawn((
        Bullet {
            vel: Vec2::new(vx * 0.2, 0.0),
            life: bdef.life,
            anim_time: 0.0,
            def: bdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        Sprite {
            color: Color::NONE,
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_BULLET),
    ));
}

/// `BroBase.StartKnifeMelee` + `TestVanDammeAnim.SetMeleeType` for Rambro.
pub(crate) fn start_knife_melee(player: &Player, input: &PlayerInput, fb: &mut PlayerFeedback) {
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
    if !b.rambro_knife_active || b.rambro_knife_frame > 3 {
        b.rambro_knife_active = true;
        b.rambro_knife_stance = stance;
        b.rambro_knife_frame = 0;
        b.rambro_knife_counter = -0.05;
        b.rambro_knife_followup = false;
        b.rambro_knife_hit = false;
        b.rambro_knife_hit_terrain = false;
    } else {
        b.rambro_knife_followup = true;
    }
}

/// `TestVanDammeAnim.CancelMelee` for Rambro (called on end of swing, walking
/// off a ledge during standing slash, or pressing Fire to cancel into M60).
pub(crate) fn cancel_knife_melee(b: &mut ActiveSpecialBuffs) {
    b.rambro_knife_active = false;
    b.rambro_knife_frame = 0;
    b.rambro_knife_counter = 0.0;
    b.rambro_knife_followup = false;
    b.rambro_knife_hit = false;
    b.rambro_knife_hit_terrain = false;
}

/// `TestVanDammeAnim.RunKnifeMeleeMovement`: applies exact forward dash lunge
/// during `Dashing` knife slashes (`0` on windup `0..=1`, `1.0× speed` on
/// `2..=3`, `0.3× speed` on `4..=5`).
pub(crate) fn apply_knife_movement(
    player: &mut Player,
    b: &mut ActiveSpecialBuffs,
    run_speed: f32,
) {
    match b.rambro_knife_stance {
        RambroKnifeStance::Dashing => {
            if b.rambro_knife_frame <= 1 {
                player.vel.x = 0.0;
                player.vel.y = 0.0;
            } else if b.rambro_knife_frame <= 3 {
                player.vel.x = player.facing * run_speed;
                player.vel.y = 0.0;
            } else if b.rambro_knife_frame <= 5 {
                player.vel.x = player.facing * run_speed * 0.3;
            }
        }
        RambroKnifeStance::Standing => {
            if !player.grounded {
                cancel_knife_melee(b);
            }
        }
        RambroKnifeStance::Jumping => {}
    }
}

/// Steps `BroBase.AnimateKnifeMelee` (`frameRate = 0.025 s`, anticipation on
/// frame 1, impact freeze + strike on frame 3, dash hold on frames 4/5,
/// lingering active hitbox on `frame > 3`, and `meleeFollowUp` combo loop).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_knife_melee(
    commands: &mut Commands,
    player: &Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    t: f32,
) {
    let (active, prev_frame, next_frame, should_strike, try_terrain, play_sound) = {
        let Some(b) = fb.buffs.as_deref_mut() else {
            return;
        };
        if !b.rambro_knife_active {
            return;
        }
        let prev = b.rambro_knife_frame;
        b.rambro_knife_counter += t;
        let mut strike = false;
        let mut terrain = false;
        let mut sound = false;
        while b.rambro_knife_counter >= KNIFE_FRAME_RATE {
            b.rambro_knife_counter -= KNIFE_FRAME_RATE;
            b.rambro_knife_frame += 1;
            let f = b.rambro_knife_frame;
            if f == 1 {
                b.rambro_knife_counter -= 0.0334;
            } else if f == 3 {
                b.rambro_knife_counter -= 0.066;
                strike = true;
                terrain = true;
                sound = true;
            } else if matches!(f, 4 | 5) {
                if b.rambro_knife_stance == RambroKnifeStance::Dashing {
                    b.rambro_knife_counter -= 0.0334;
                }
                if !b.rambro_knife_hit {
                    strike = true;
                }
            } else if f >= 6 {
                if b.rambro_knife_followup {
                    b.rambro_knife_frame = 1;
                    b.rambro_knife_counter -= 0.08;
                    b.rambro_knife_followup = false;
                    b.rambro_knife_hit = false;
                    b.rambro_knife_hit_terrain = false;
                } else {
                    cancel_knife_melee(b);
                }
                break;
            }
        }
        (
            b.rambro_knife_active,
            prev,
            b.rambro_knife_frame,
            strike,
            terrain,
            sound,
        )
    };
    let _ = (active, prev_frame, next_frame);

    if should_strike {
        if play_sound {
            emit_sfx(&mut fb.sfx, Sfx::Melee);
        }
        let dir = player.facing;
        let slash_pos = pos + Vec2::new(dir * 8.0, 8.0);
        let slash_def = bro_defs::ProjectileDef {
            class: "MeleeKnife",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 28.0,
            draw_h: 36.0,
            damage: KNIFE_DAMAGE,
            life: 0.06,
            size: 14.0,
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
                vel: Vec2::new(dir * 200.0, 120.0),
                life: slash_def.life,
                anim_time: 0.0,
                def: slash_def,
                pierce_left: 4,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(slash_pos.x, slash_pos.y, Z_BULLET),
        ));

        if try_terrain {
            let hit_terrain = try_knife_terrain(commands, grid, fb, pos, dir);
            if hit_terrain && let Some(b) = fb.buffs.as_deref_mut() {
                b.rambro_knife_hit_terrain = true;
                b.rambro_knife_hit = true;
            }
        }
    }
}

/// `BroBase.TryMeleeTerrain(offset = 0, meleeDamage = 2)`: raycasts forward
/// from `(X - 4*dir, Y + 4)` by `16 px`, igniting barrels or dealing `2`
/// damage to solid terrain blocks.
fn try_knife_terrain(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    dir: f32,
) -> bool {
    let start = pos + Vec2::new(-dir * 4.0, 4.0);
    let end = pos + Vec2::new(dir * 16.0, 4.0);
    let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(grid, start, end, Vec2::splat(3.0)) else {
        return false;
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
        return true;
    }
    if let Some(hp) = fb.terrain_hp.as_deref_mut() {
        match damage_terrain_cell(grid, hp, tx, ty, KNIFE_TERRAIN_DAMAGE) {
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
                return true;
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
                return true;
            }
            CellDamageResult::IgnitedBarrel => return true,
            CellDamageResult::None => {}
        }
    }
    false
}

/// Exact `BroBase.AnimateKnifeMelee` sprite coordinates in `0_body.rgba`:
/// - `Standing`: `row 0, cols 25..=31` (`SetLowerLeftPixel((25 + f)*32, 1*32)`)
/// - `Dashing` / `Jumping`: `row 5, cols 17..=23` (`SetLowerLeftPixel((17 + f)*32, 6*32)`)
pub(crate) fn knife_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    let f = b.rambro_knife_frame.clamp(0, 6) as usize;
    match b.rambro_knife_stance {
        RambroKnifeStance::Standing => (25 + f, 0),
        RambroKnifeStance::Dashing | RambroKnifeStance::Jumping => (17 + f, 5),
    }
}
