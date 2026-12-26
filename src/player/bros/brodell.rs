//! **Brodell Walker (`id = 3`, `BrodellWalker.cs` + `NorrisBro.cs` +
//! `GrenadeAirstrike.cs` + `RocketBombardment.cs`)** — exact 1-to-1 parity module.
//!
//! Extracted from `BrodellWalker.cs`, `NorrisBro.cs`, `GrenadeAirstrike.cs`,
//! `RocketBombardment.cs`, and serialized `CHUCKBRO_anim` /
//! `Bullet Shotgun Adjusted` / `Grenade Airstrike` / `Rocket Bombardment`:
//! - **Primary (Pump Shotgun — `BrodellWalker.UseFire` / `FireWeapon`):**
//!   - Cadence `fireDelay (0.20) + fireRate (0.10) = 0.30 s`.
//!   - Fires 5 `Bullet Shotgun Adjusted` (`8×8`, `damage = 3`, `life = 0.30 s`)
//!     pellets from `(X + 11*dir, Y + 8)` in the exact asymmetric speed/angle
//!     spread (`0.83 / 0.90 / 0.90 / 0.85 / 0.85 × 300`, vertical
//!     `+40..+75`, `+2..+17`, `-17..-2`, `-75..-40`, `-50..+30`).
//!   - Ejects a tumbling shell casing from `(X + 9*dir, Y + 14)`.
//! - **Special (Patriot Airstrike — `GrenadeAirstrike.cs` + `RocketBombardment.cs`):**
//!   - `3` signal beacons (`originalSpecialAmmo = 3`), `500 px/s²` `Shrapnel`
//!     gravity, `~2.0 s` fuse (`lifeM = 0.8`), enemy head-bonk bounce, and red
//!     warning pulse (`grenadegLOW` + `puff_WarningRed Bigger`).
//!   - Beacon expiry does **not** explode terrain: it pops smoke puffs and calls
//!     in **5** diagonal `45°` `RocketBombardment` missiles (`rocket_dredd`,
//!     `damage = 10`, `range = 28 px`, `life = 5.0 s`) descending from the
//!     upper-left sky (`(X - 480 - num2, Y + [580,540,500,460,420] + num2)`)
//!     at `(+num, -num)` (`num = 200..230`) across a carpet-bomb sweep centered
//!     on `(X, Y)`.
//!   - Each missile projects a cycling **Red / White / Blue** targeting laser
//!     (`RocketBombardment.RedWhiteAndBlue`) down to the terrain impact point,
//!     and on detonation scorches the crater with `FirePatch` flames
//!     (`MapController.BurnGround_Local`).
//! - **Custom Melee (`meleeType = 6` — Chuck Norris Roundhouse Kick, `NorrisBro.cs`):**
//!   - `row 8 cols 24..=31` (dashing/jumping) & `row 9 cols 24..=31` (standing /
//!     follow-up combo).
//!   - Dashing kick hops upward (`yI = 150`) on frame 2; frame 3 triggers the
//!     dramatic `0.125 s` mid-kick freeze (`xI = 0`, saving `prePauseXI/YI`);
//!     frame 4 bursts forward at `1.5× prePauseXI` (`0.05 s`); frame 5 slows
//!     (`0.075 s`); airborne kick holds extended on frame 6 while Melee is held.
//!   - `PerformRoundHouseKickAttack`: `damage = 5`, huge Chuck Norris launch
//!     knockback `(dir * (350 + vel.x), +460)` + `TryMeleeTerrain` (`damage = 2`).

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef, SpecialDef};
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{FirePatch, Mook, MookExtra};
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, TerrainGrid, collides_solid_centered, damage_terrain_cell,
    schedule_bridge_crumble, schedule_collapse_above, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, VfxSprites, emit_vfx};

use super::super::movement::raycast_solid_terrain;
use super::super::specials::{BarrelExplosion, Grenade};
use super::super::weapons::spawn_primary_shot;
use super::super::*;

/// `BrodellWalker.UseFire` & `FireWeapon` constants.
pub(crate) const SHOTGUN_CADENCE: f32 = 0.30; // fireDelay 0.20 + fireRate 0.10
pub(crate) const SHOTGUN_MUZZLE_X: f32 = 11.0;
pub(crate) const SHOTGUN_MUZZLE_Y: f32 = 8.0;
pub(crate) const SHOTGUN_SPEED: f32 = 300.0;

/// `GrenadeAirstrike.cs` & `RocketBombardment.cs` constants.
pub(crate) const AIRSTRIKE_BEACON_FUSE: f32 = 2.0; // 2.5 * lifeM (0.8)
pub(crate) const AIRSTRIKE_GRAVITY: f32 = 500.0;
pub(crate) const AIRSTRIKE_Y_OFFSETS: [f32; 5] = [580.0, 540.0, 500.0, 460.0, 420.0];
pub(crate) const AIRSTRIKE_X_OFFSET: f32 = 480.0;
pub(crate) const AIRSTRIKE_MISSILE_LIFE: f32 = 5.0;
pub(crate) const AIRSTRIKE_MISSILE_DAMAGE: i32 = 10;
pub(crate) const AIRSTRIKE_MISSILE_RANGE: f32 = 28.0;
pub(crate) const AIRSTRIKE_LINE_FADE_TIME: f32 = 0.3333;
pub(crate) const AIRSTRIKE_LINE_FADE_SPEED: f32 = 3.0;
pub(crate) const AIRSTRIKE_LINE_GROW_SPEED: f32 = 2.0;

/// `NorrisBro.cs` Roundhouse Kick (`meleeType = 6`) constants.
pub(crate) const KICK_DAMAGE: i32 = 5;
pub(crate) const KICK_TERRAIN_DAMAGE: i32 = 2;
pub(crate) const KICK_KNOCK_X: f32 = 350.0;
pub(crate) const KICK_KNOCK_Y: f32 = 460.0;
pub(crate) const KICK_DASH_HOP_VY: f32 = 150.0;

/// Active stance for Brodell Walker's Chuck Norris Roundhouse Kick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChuckKickStance {
    #[default]
    Standing,
    Dashing,
    Jumping,
}

/// Marker on Brodell Walker's `GrenadeAirstrike` signal beacon.
#[derive(Component, Debug, Default)]
pub struct AirstrikeBeacon {
    pub flicker_counter: f32,
    pub pulse_count: u32,
    pub glow_showing: bool,
    pub seed: u32,
}

/// Marker on each diagonal `RocketBombardment` missile summoned by Brodell.
#[derive(Component, Debug)]
pub struct BombardmentRocket {
    pub smoke_counter: f32,
    /// `0` = Red, `1` = White, `2` = Blue (`RocketBombardment.RedWhiteAndBlue`).
    #[cfg_attr(not(test), allow(dead_code))]
    pub color_slot: u8,
}

/// Patriotic Red/White/Blue diagonal targeting laser line (`RocketBombardment.RunLine`).
#[derive(Component, Debug)]
pub struct AirstrikeLaserBeam {
    pub origin: Vec2,
    pub target: Vec2,
    pub grow: f32,
    pub fading: bool,
    pub alpha: f32,
    pub base_color: [f32; 3],
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xC40C_B407;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

/// `BrodellWalker.UseFire` + `FireWeapon`: fires exact 5-pellet shotgun cone
/// and ejects a tumbling shotgun shell casing.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_shotgun(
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

    let muzzle = Vec2::new(pos.x + dir * SHOTGUN_MUZZLE_X, pos.y + SHOTGUN_MUZZLE_Y);
    let x_speed = dir * SHOTGUN_SPEED;
    let pdef = def.projectile;
    let img = sprites.projectile.clone();
    let facing_left = dir < 0.0;

    let pellets = [
        Vec2::new(x_speed * 0.83, 40.0 + next_unit(rng) * 35.0),
        Vec2::new(x_speed * 0.90, 2.0 + next_unit(rng) * 15.0),
        Vec2::new(x_speed * 0.90, -2.0 - next_unit(rng) * 15.0),
        Vec2::new(x_speed * 0.85, -40.0 - next_unit(rng) * 35.0),
        Vec2::new(x_speed * 0.85, -50.0 + next_unit(rng) * 80.0),
    ];
    for vel in pellets {
        spawn_primary_shot(
            commands,
            muzzle,
            vel,
            pdef,
            1,
            img.clone(),
            Color::WHITE,
            facing_left,
        );
    }

    emit_sfx(&mut fb.sfx, Sfx::Shotgun);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::RambroShellCasing {
            pos: Vec2::new(muzzle.x - dir * 2.0, muzzle.y + 6.0),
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

/// Spawns Brodell Walker's `GrenadeAirstrike` signal beacon (`500 px/s²` gravity).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_airstrike_beacon(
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
    let seed = ((pos.x.abs() as u32).wrapping_mul(73856093))
        ^ ((pos.y.abs() as u32).wrapping_mul(19349663))
        ^ 0xA157_91CE;
    commands.spawn((
        Grenade {
            vel: Vec2::new(vx, vy),
            life: AIRSTRIKE_BEACON_FUSE,
            spin: (-dir * 260.0_f32).to_radians(),
            def: sdef,
            stuck: false,
        },
        AirstrikeBeacon {
            seed,
            ..Default::default()
        },
        Sprite {
            image: simage,
            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
            ..default()
        },
        Transform::from_xyz(gx, gy, Z_BULLET - 0.2),
    ));
}

/// Steps Brodell Walker's `GrenadeAirstrike` beacon and summons 5 diagonal
/// Red/White/Blue `RocketBombardment` missiles when its fuse completes.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn step_airstrike_beacon(
    commands: &mut Commands,
    entity: Entity,
    g: &mut Grenade,
    beacon: &mut AirstrikeBeacon,
    tf: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    sprites: Option<&PlayerSprites>,
    vfx_sprites: Option<&VfxSprites>,
    mooks: &mut Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (Without<Grenade>, Without<super::broracus::FlameWaveCloud>),
    >,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    let prev = tf.translation.truncate();
    g.vel.y -= AIRSTRIKE_GRAVITY * dt;
    let mut next = prev + g.vel * dt;

    // Bounce cleanly against terrain (`Grenade.Bounce` with `frictionM = 0.6`).
    let hit_x = collides_solid_centered(grid, Vec2::new(next.x, prev.y), GRENADE_HALF);
    if hit_x {
        g.vel.y *= 0.8;
        g.vel.x *= -0.6;
        next.x = prev.x;
    }
    let hit_y = collides_solid_centered(grid, Vec2::new(next.x, next.y), GRENADE_HALF);
    if hit_y {
        if g.vel.y < 0.0 {
            g.vel.x *= 0.8 * 0.6;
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
            summon_patriot_airstrike(commands, next, grid, sprites, &mut beacon.seed, sfx, vfx);
        }
        commands.entity(entity).try_despawn();
        return;
    }

    // `Grenade.RunWarnings`: flickering red glow + warning pulse + Mook panic.
    if g.life < 1.0 {
        let fast = g.life < 0.5;
        if fast {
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
        let interval = if fast { 0.0667 } else { 0.133 };
        beacon.flicker_counter += dt;
        if beacon.flicker_counter > interval {
            beacon.flicker_counter -= interval;
            beacon.glow_showing = !beacon.glow_showing;
            if beacon.glow_showing {
                beacon.pulse_count += 1;
                if let Some(vs) = vfx_sprites {
                    sprite.image = vs.grenade_glow.clone();
                    sprite.color = Color::WHITE;
                } else {
                    sprite.color = Color::srgb(2.2, 0.35, 0.35);
                }
                if beacon.pulse_count % 2 == 1 {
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

/// `GrenadeAirstrike.Death()`: pops beacon smoke + summons 5 diagonal `45°`
/// Red/White/Blue `RocketBombardment` missiles + patriotic laser lines!
#[allow(clippy::too_many_arguments)]
fn summon_patriot_airstrike(
    commands: &mut Commands,
    beacon_pos: Vec2,
    grid: &TerrainGrid,
    sprites: Option<&PlayerSprites>,
    seed: &mut u32,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    // Beacon smoke + shrapnel signal (does NOT blow up ground itself).
    emit_sfx(sfx, Sfx::Rocket);
    for dx in [-10.0_f32, 0.0, 10.0] {
        emit_vfx(
            vfx,
            VfxEvent::RocketSmoke {
                pos: beacon_pos + Vec2::new(dx, 4.0),
            },
        );
    }
    emit_vfx(
        vfx,
        VfxEvent::BarrelSparks {
            pos: beacon_pos + Vec2::new(0.0, 4.0),
        },
    );

    let rocket_img = sprites
        .and_then(|s| s.alt_special.clone().or_else(|| s.special.clone()))
        .unwrap_or_default();
    let bomb_def = bro_defs::ProjectileDef {
        class: "RocketBombardment",
        sprite: Some("special/7.rgba"),
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 4,
        draw_w: 16.0,
        draw_h: 16.0,
        damage: AIRSTRIKE_MISSILE_DAMAGE,
        life: AIRSTRIKE_MISSILE_LIFE,
        size: 8.0,
        affect_scenery: true,
        wide: false,
        horizontal: true,
        explode_range: AIRSTRIKE_MISSILE_RANGE,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 0,
    };

    // Exact `GrenadeAirstrike.Death` diagonal upper-left carpet-bombing fan:
    // `screenMaxY - Y` approximated cleanly above the beacon (`~135 px`).
    let num2 = 135.0_f32;
    let rgb_cycle: [[f32; 3]; 3] = [
        [1.0, 0.18, 0.18], // Red
        [1.0, 1.0, 1.0],   // White
        [0.20, 0.50, 1.0], // Blue
    ];

    for (i, &y_off) in AIRSTRIKE_Y_OFFSETS.iter().enumerate() {
        let spd = 200.0 + next_unit(seed) * 30.0;
        let origin = Vec2::new(
            beacon_pos.x - AIRSTRIKE_X_OFFSET - num2,
            beacon_pos.y + y_off + num2,
        );
        let vel = Vec2::new(spd, -spd);
        let color_slot = (i % 3) as u8;

        // `RocketBombardment` sprite (`rocket_dredd` faces left, so flip_x = true
        // and rotate -45° for downward-right dive).
        commands.spawn((
            Bullet {
                vel,
                life: bomb_def.life,
                anim_time: 0.0,
                def: bomb_def,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            BombardmentRocket {
                smoke_counter: 0.0,
                color_slot,
            },
            Sprite {
                image: rocket_img.clone(),
                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                custom_size: Some(Vec2::splat(16.0)),
                flip_x: true,
                ..default()
            },
            Transform::from_xyz(origin.x, origin.y, Z_BULLET)
                .with_rotation(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_4)),
        ));

        // Raycast along the 45° descent line to find exact terrain target for the
        // patriotic Red/White/Blue targeting laser beam!
        let dir_unit = Vec2::new(
            std::f32::consts::FRAC_1_SQRT_2,
            -std::f32::consts::FRAC_1_SQRT_2,
        );
        let ground_x = beacon_pos.x + (y_off - AIRSTRIKE_X_OFFSET);
        let fallback_target = Vec2::new(ground_x, beacon_pos.y);
        let visible_start = fallback_target - dir_unit * 340.0;
        let target = raycast_solid_terrain(grid, visible_start, dir_unit, 460.0)
            .map(|(hit, _, _)| hit)
            .unwrap_or(fallback_target);
        let base_color = rgb_cycle[color_slot as usize];
        commands.spawn((
            AirstrikeLaserBeam {
                origin: visible_start,
                target,
                grow: 0.08,
                fading: false,
                alpha: 0.85,
                base_color,
            },
            Sprite {
                color: Color::srgba(base_color[0], base_color[1], base_color[2], 0.85),
                custom_size: Some(Vec2::new(16.0, 2.5)),
                ..default()
            },
            Transform::from_xyz(visible_start.x, visible_start.y, Z_BULLET - 0.3)
                .with_rotation(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_4)),
        ));
    }
}

/// Steps all active Red/White/Blue `AirstrikeLaserBeam` targeting lines
/// (`RocketBombardment.RunLine`).
pub(crate) fn tick_airstrike_lasers(
    commands: &mut Commands,
    lasers: &mut Query<
        (Entity, &mut AirstrikeLaserBeam, &mut Sprite, &mut Transform),
        Without<super::super::specials::TeleportFx>,
    >,
    dt: f32,
) {
    for (entity, mut beam, mut sprite, mut tf) in lasers.iter_mut() {
        if !beam.fading {
            beam.grow = (beam.grow + dt * AIRSTRIKE_LINE_GROW_SPEED * 2.2).min(1.0);
            if beam.grow >= 1.0 {
                beam.fading = true;
                beam.alpha = AIRSTRIKE_LINE_FADE_TIME * AIRSTRIKE_LINE_FADE_SPEED;
            }
        } else {
            beam.alpha -= dt * AIRSTRIKE_LINE_FADE_SPEED;
            if beam.alpha <= 0.0 {
                commands.entity(entity).try_despawn();
                continue;
            }
        }
        let end = beam.origin.lerp(beam.target, beam.grow);
        let delta = end - beam.origin;
        let len = delta.length().max(2.0);
        let mid = (beam.origin + end) * 0.5;
        tf.translation.x = mid.x;
        tf.translation.y = mid.y;
        tf.rotation = Quat::from_rotation_z(delta.y.atan2(delta.x));
        sprite.custom_size = Some(Vec2::new(len, 2.2));
        let a = (beam.alpha * 0.75).clamp(0.0, 0.85);
        sprite.color = Color::srgba(
            beam.base_color[0],
            beam.base_color[1],
            beam.base_color[2],
            a,
        );
    }
}

/// Steps a descending `RocketBombardment` missile: keeps `45°` sprite pitch and
/// emits `0.0334 s` smoke puffs along its dive.
pub(crate) fn step_bombardment_rocket(
    bullet: &Bullet,
    bomb: &mut BombardmentRocket,
    transform: &mut Transform,
    sprite: &mut Sprite,
    pos: Vec2,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    sprite.flip_x = bullet.vel.x >= 0.0;
    let pitch = if bullet.vel.x >= 0.0 {
        bullet.vel.y.atan2(bullet.vel.x.max(0.01))
    } else {
        (-bullet.vel.y).atan2((-bullet.vel.x).max(0.01))
    };
    transform.rotation = Quat::from_rotation_z(pitch);

    bomb.smoke_counter += dt;
    if bomb.smoke_counter > 0.0334 {
        bomb.smoke_counter -= 0.0334;
        let back = -bullet.vel.normalize_or_zero() * 8.0;
        emit_vfx(vfx, VfxEvent::RocketSmoke { pos: pos + back });
    }
}

/// `RocketBombardment.MakeEffects`: scorches the impact crater with `FirePatch`
/// flames and rising flame plumes (`BurnGround_Local`).
pub(crate) fn on_bombardment_impact(
    commands: &mut Commands,
    pos: Vec2,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    for dx in [-14.0_f32, 0.0, 14.0] {
        commands.spawn((
            FirePatch::new(2.4, 1),
            Transform::from_xyz(pos.x + dx, pos.y, 0.0),
        ));
    }
    emit_vfx(vfx, VfxEvent::FlamePuff { pos });
}

/// `NorrisBro.StartCustomMelee`: starts or queues follow-up Chuck Norris
/// Roundhouse Kick (`meleeType = 6`).
pub(crate) fn start_roundhouse_kick(player: &Player, input: &PlayerInput, fb: &mut PlayerFeedback) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    let stance = if !player.grounded {
        ChuckKickStance::Jumping
    } else if input.move_x.abs() > 0.1 {
        ChuckKickStance::Dashing
    } else {
        ChuckKickStance::Standing
    };
    if !b.brodell_kick_active || b.brodell_kick_frame > 6 {
        b.brodell_kick_active = true;
        b.brodell_kick_stance = stance;
        b.brodell_kick_frame = 0;
        b.brodell_kick_counter = -0.05;
        b.brodell_kick_frame_rate = 0.025;
        b.brodell_kick_followup = false;
        b.brodell_kick_hit = false;
        b.brodell_kick_jumped = stance != ChuckKickStance::Dashing || !player.grounded;
        b.brodell_kick_pre_vel = Vec2::ZERO;
    } else if b.brodell_kick_frame <= 4 {
        b.brodell_kick_followup = true;
    }
}

/// Cancels Brodell Walker's Roundhouse Kick cleanly (on completion or Fire cancel).
pub(crate) fn cancel_roundhouse_kick(b: &mut ActiveSpecialBuffs) {
    b.brodell_kick_active = false;
    b.brodell_kick_frame = 0;
    b.brodell_kick_counter = 0.0;
    b.brodell_kick_followup = false;
    b.brodell_kick_hit = false;
}

/// `NorrisBro.RunCustomMeleeMovement`: dashing kick windup stop (`frame 0`),
/// forward lunge (`frames 1..=3`), dramatic frame-3 freeze (`xI = 0`), and
/// explosive `1.5×` frame-4 follow-through!
pub(crate) fn apply_roundhouse_movement(
    player: &mut Player,
    b: &mut ActiveSpecialBuffs,
    run_speed: f32,
) {
    if b.brodell_kick_frame == 3 {
        player.vel.x = 0.0;
        return;
    }
    if b.brodell_kick_stance == ChuckKickStance::Dashing {
        if b.brodell_kick_frame <= 0 {
            player.vel.x = 0.0;
            player.vel.y = 0.0;
        } else if b.brodell_kick_frame <= 2 {
            player.vel.x = player.facing * run_speed;
        }
    }
}

/// Steps `NorrisBro.AnimateCustomMelee` + `PerformRoundHouseKickAttack`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_roundhouse_kick(
    commands: &mut Commands,
    player: &mut Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    pos: Vec2,
    t: f32,
) {
    let mut should_strike = false;
    {
        let Some(b) = fb.buffs.as_deref_mut() else {
            return;
        };
        if !b.brodell_kick_active {
            return;
        }
        b.brodell_kick_counter += t;
        while b.brodell_kick_counter >= b.brodell_kick_frame_rate {
            b.brodell_kick_counter -= b.brodell_kick_frame_rate;
            b.brodell_kick_frame += 1;
            let f = b.brodell_kick_frame;
            b.brodell_kick_frame_rate = 0.025;
            if f == 1 {
                b.brodell_kick_counter -= 0.0334;
            } else if f == 2 {
                // `NorrisBro.cs:119-126`: dashing roundhouse hops upward (`yI = 150`)!
                if !b.brodell_kick_jumped {
                    if player.grounded {
                        player.vel.y = KICK_DASH_HOP_VY;
                        player.grounded = false;
                    }
                    b.brodell_kick_jumped = true;
                }
            } else if f == 3 {
                // Dramatic mid-kick freeze-frame (`frameRate = 0.125`, saves `prePauseXI/YI`).
                b.brodell_kick_frame_rate = 0.125;
                b.brodell_kick_pre_vel = player.vel;
                player.vel.x = 0.0;
            } else if f == 4 {
                // Explosive `1.5×` burst follow-through!
                player.vel.x = b.brodell_kick_pre_vel.x * 1.5;
                player.vel.y = b.brodell_kick_pre_vel.y;
                b.brodell_kick_frame_rate = 0.05;
            } else if f == 5 {
                b.brodell_kick_frame_rate = 0.075;
            } else if f == 6
                && b.brodell_kick_stance == ChuckKickStance::Jumping
                && !player.grounded
            {
                b.brodell_kick_counter -= 0.066;
            }

            // Flying kick hold while Melee stays held in midair (`NorrisBro.cs:115`).
            if b.brodell_kick_stance == ChuckKickStance::Jumping
                && b.brodell_kick_frame > 6
                && !player.grounded
                && input.melee_held
            {
                b.brodell_kick_frame = 6;
                break;
            }

            let in_window = if b.brodell_kick_stance == ChuckKickStance::Jumping {
                b.brodell_kick_frame > 3 && b.brodell_kick_frame < 6
            } else {
                b.brodell_kick_frame > 1 && b.brodell_kick_frame < 4
            };
            if in_window && !b.brodell_kick_hit {
                should_strike = true;
            }

            if b.brodell_kick_frame > 7 {
                if b.brodell_kick_followup {
                    b.brodell_kick_frame = 0;
                    b.brodell_kick_counter = -0.05;
                    b.brodell_kick_frame_rate = 0.025;
                    b.brodell_kick_followup = false;
                    b.brodell_kick_hit = false;
                    b.brodell_kick_stance = ChuckKickStance::Standing;
                } else {
                    cancel_roundhouse_kick(b);
                }
                break;
            }
        }
    }

    if should_strike {
        emit_sfx(&mut fb.sfx, Sfx::Melee);
        let dir = player.facing;
        let hit_pos = pos + Vec2::new(dir * 8.0, 9.0);
        let kick_def = bro_defs::ProjectileDef {
            class: "ChuckRoundhouseKick",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 24.0,
            draw_h: 24.0,
            damage: KICK_DAMAGE,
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
            max_penetrations: 4,
        };
        commands.spawn((
            Bullet {
                vel: Vec2::new(dir * (KICK_KNOCK_X + player.vel.x.abs()), KICK_KNOCK_Y),
                life: kick_def.life,
                anim_time: 0.0,
                def: kick_def,
                pierce_left: 4,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(hit_pos.x, hit_pos.y, Z_BULLET),
        ));

        let hit_terrain = try_kick_terrain(commands, grid, fb, pos, dir);
        if let Some(b) = fb.buffs.as_deref_mut() {
            b.brodell_kick_hit = true;
            let _ = hit_terrain;
        }
    }
}

fn try_kick_terrain(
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
        match damage_terrain_cell(grid, hp, tx, ty, KICK_TERRAIN_DAMAGE) {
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

/// Exact `NorrisBro.AnimateCustomMelee` sprite coordinates in `3_body.rgba`:
/// - Dashing (not follow-up) or Jumping: `row 8, cols 24..=31` (`spritePixelHeight * 9`)
/// - Standing or follow-up combo: `row 9, cols 24..=31` (`spritePixelHeight * 10`)
pub(crate) fn roundhouse_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    let col = 24 + b.brodell_kick_frame.clamp(0, 7) as usize;
    let row = if (b.brodell_kick_stance == ChuckKickStance::Dashing && !b.brodell_kick_followup)
        || b.brodell_kick_stance == ChuckKickStance::Jumping
    {
        8
    } else {
        9
    };
    (col, row)
}
