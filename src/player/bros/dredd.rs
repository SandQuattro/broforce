//! Bro Dredd (`id = 7`): Lawgiver heat-seeking ricochet pistol
//! (`BulletSeeking` + `DreddBullet`), camera-guided `RemoteRocket` with 2x
//! boost and manual detonation (`RemoteRocket.cs` + `TestVanDammeAnim.cs`),
//! and hold-to-taze electric stun baton melee (`BroDredd.cs:81-224`).

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef};
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{plasma_after, unit_in_reach};
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::player::bros::strikes::strike_for;
use crate::terrain::{CellDamageResult, TerrainGrid, strike_terrain_cell, sweep_hit_solid_cell};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::raycast_solid_terrain;
use super::super::weapons::blast_of;
use super::super::*;
use super::rambro::RambroKnifeStance;
use super::{StrikeHits, blow_doodads, spawn_strike};

// Serialized `BroDredd.prefab` & `BulletSeeking.prefab` overrides:
// - `BroDredd.remoteProjectileSpeed = 120.0` (C# default 90)
// - `BulletSeeking.maxBounceCount = 2` (C# default 8)
// - `BulletSeeking.seekTurningSpeedM = 10.0` (C# default 1)
// - `BulletSeeking.seekTurningSpeedLerpM = 5.0` (C# default 4)
// - `BulletSeeking.seekRange = 80.0`
// - `BulletSeeking.startSpeedM = 0.1` (C# default 0.3)
// - `RemoteRocket.life = 6.0`, `damage = 30`, `range = 44.0`, `projectileSize = 3.0`
pub(crate) const LAWGIVER_SPEED: f32 = 320.0;
pub(crate) const LAWGIVER_START_SPEED_M: f32 = 0.1;
pub(crate) const LAWGIVER_SEEK_RANGE: f32 = 80.0;
pub(crate) const LAWGIVER_SEEK_TURN_M: f32 = 10.0;
pub(crate) const LAWGIVER_SEEK_TURN_LERP_M: f32 = 5.0;
pub(crate) const LAWGIVER_MAX_BOUNCES: u8 = 2;
pub(crate) const LAWGIVER_MIN_BOUNCE_AGE: f32 = 0.066;

pub(crate) const REMOTE_ROCKET_SPEED: f32 = 120.0;
pub(crate) const REMOTE_ROCKET_LIFE: f32 = 6.0;
pub(crate) const REMOTE_ROCKET_DAMAGE: i32 = 30;
pub(crate) const REMOTE_ROCKET_RANGE: f32 = 44.0;
/// The tag of the blows of the baton.
pub const TAZER: &str = "tazer";
const TAZER_REACH: Vec2 = Vec2::new(13.0, 24.0);
const TAZER_DAMAGE: i32 = 1;
/// `xI` of the run toward a victim in the speeds of a run.
const LUNGE_SPEED: f32 = 1.7;
const REMOTE_ROCKET_PANIC_REACH: f32 = 35.0;
const REMOTE_ROCKET_PANIC_TIME: f32 = 0.1;
pub(crate) const REMOTE_ROCKET_DETONATE_MIN_AGE: f32 = 0.56;
pub(crate) const REMOTE_ROCKET_POST_DELAY: f32 = 0.25;

/// Per-bullet state for Bro Dredd's Lawgiver (`BulletSeeking : DreddBullet`).
#[derive(Component, Debug, Clone)]
pub struct DreddSeekingState {
    pub original_speed: f32,
    pub speed: f32,
    pub angle: f32,
    pub target_angle: f32,
    pub seek_speed_current: f32,
    pub seek_counter: f32,
    pub target_pos: Option<Vec2>,
    pub age: f32,
    pub bounce_count: u8,
    pub bounce_parity: u8,
}

/// Per-entity state for Bro Dredd's camera-guided `RemoteRocket`.
#[derive(Component, Debug, Clone, Default)]
pub struct RemoteRocketState {
    /// Who steers it.
    pub slot: PlayerSlot,
    pub elapsed: f32,
    pub double_speed: bool,
    pub smoke_timer: f32,
}

/// `BroDredd.UseFire` (`BroDredd.cs:22-35`): fires a Lawgiver `BulletSeeking`
/// round starting at `0.1 * 320 = 32 px/s` and accelerating to `320 px/s`.
pub(crate) fn fire_lawgiver(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    new_pos: Vec2,
    shot_parity: u8,
) {
    player.gun_frame = 3;
    player.gun_counter = 0.0;
    let sign = player.facing.signum();
    let origin = new_pos + Vec2::new(sign * 10.0, if player.ducking { 6.0 } else { 8.5 });
    let start_speed = LAWGIVER_SPEED * LAWGIVER_START_SPEED_M;
    let init_angle = if sign >= 0.0 {
        0.0
    } else {
        std::f32::consts::PI
    };
    let pdef = def.projectile;
    let img = sprites.projectile.clone().unwrap_or_default();
    commands.spawn((
        Bullet {
            vel: Vec2::new(sign * start_speed, 0.0),
            life: pdef.life.max(1.2),
            anim_time: 0.0,
            def: pdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        DreddSeekingState {
            original_speed: LAWGIVER_SPEED,
            speed: start_speed,
            angle: init_angle,
            target_angle: init_angle,
            seek_speed_current: 0.0,
            seek_counter: 0.0,
            target_pos: None,
            age: 0.0,
            bounce_count: 0,
            bounce_parity: shot_parity,
        },
        Sprite {
            image: img,
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            flip_x: sign < 0.0,
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET),
    ));
    emit_sfx(&mut fb.sfx, Sfx::BroPrimary);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin,
            facing: sign,
        },
    );
}

/// `BulletSeeking.Update` + `RunSeeking` + `CalculateSeek` (`BulletSeeking.cs:65-134`):
/// accelerates from `0.1x` up to `320 px/s`, acquires nearest visible target
/// within `80 px` after `0.1 s`, and curves smoothly with `seekTurningSpeedM = 10.0`.
pub(crate) fn step_seeking_bullet(
    bullet: &mut Bullet,
    seek: &mut DreddSeekingState,
    transform: &mut Transform,
    pos: Vec2,
    targets: &[Vec2],
    grid: &TerrainGrid,
    dt: f32,
) {
    seek.age += dt;
    seek.seek_counter += dt;
    if seek.seek_counter > 0.1 {
        seek.seek_counter -= 0.03;
        if seek.target_pos.is_none() {
            let best = targets
                .iter()
                .copied()
                .filter(|t| {
                    let delta = *t - pos;
                    let dist = delta.length();
                    dist <= LAWGIVER_SEEK_RANGE
                        && dist > 1.0
                        && raycast_solid_terrain(grid, pos, delta / dist, dist - 2.0).is_none()
                })
                .min_by(|a, b| {
                    a.distance_squared(pos)
                        .partial_cmp(&b.distance_squared(pos))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            if let Some(tpos) = best {
                seek.target_pos = Some(tpos);
            }
        }
        if let Some(tpos) = seek.target_pos {
            let delta = tpos - pos;
            if delta.length_squared() > 1.0 {
                seek.target_angle = delta.y.atan2(delta.x);
            }
        }
    }

    // Shortest-arc angle unwrap (`BulletSeeking.cs:69-76`).
    let tau = std::f32::consts::TAU;
    if seek.target_angle > seek.angle + std::f32::consts::PI {
        seek.angle += tau;
    } else if seek.target_angle < seek.angle - std::f32::consts::PI {
        seek.angle -= tau;
    }

    seek.speed = seek
        .speed
        .lerp(seek.original_speed, (dt * 10.0).clamp(0.0, 1.0));
    seek.seek_speed_current = seek.seek_speed_current.lerp(
        LAWGIVER_SEEK_TURN_M,
        (LAWGIVER_SEEK_TURN_LERP_M * dt).clamp(0.0, 1.0),
    );
    seek.angle = seek.angle.lerp(
        seek.target_angle,
        (dt * seek.seek_speed_current).clamp(0.0, 1.0),
    );

    bullet.vel = Vec2::new(seek.angle.cos(), seek.angle.sin()) * seek.speed;
    transform.rotation = Quat::from_rotation_z(if bullet.vel.x >= 0.0 {
        seek.angle
    } else {
        seek.angle - std::f32::consts::PI
    });
}

/// `DreddBullet.HitWalls` (`DreddBullet.cs:19-82`): point-blank shots
/// (`< 0.066 s`) or barrels destroy immediately; otherwise ricochet off walls,
/// floors, or ceilings up to `maxBounceCount = 2` times, extending life and
/// deflecting flat wall hits alternately `±45°`.
///
/// Returns `Some(bounced_pos)` if the round ricocheted (caller keeps the bullet
/// alive), or `None` if it should despawn.
pub(crate) fn try_ricochet_bullet(
    bullet: &mut Bullet,
    seek: &mut DreddSeekingState,
    grid: &TerrainGrid,
    prev: Vec2,
    hit_pos: Vec2,
    hit_cell: (usize, usize),
    half: Vec2,
) -> Option<Vec2> {
    if seek.age < LAWGIVER_MIN_BOUNCE_AGE || grid.raw(hit_cell.0 as i32, hit_cell.1 as i32) == 16 {
        return None;
    }
    if seek.bounce_count >= LAWGIVER_MAX_BOUNCES {
        return None;
    }
    if seek.bounce_count < LAWGIVER_MAX_BOUNCES / 2 || seek.bounce_count == 0 {
        bullet.life += (0.25 - f32::from(seek.bounce_count) * 0.05).max(0.05);
    }
    seek.bounce_count += 1;

    // Determine surface normal by probing X vs Y collisions from `prev`.
    let hit_x = crate::terrain::collides_solid_centered(
        grid,
        Vec2::new(hit_pos.x + bullet.vel.x.signum() * 2.0, prev.y),
        half,
    );
    let hit_y = crate::terrain::collides_solid_centered(
        grid,
        Vec2::new(prev.x, hit_pos.y + bullet.vel.y.signum() * 2.0),
        half,
    );
    let normal = if hit_x && !hit_y {
        Vec2::new(-bullet.vel.x.signum(), 0.0)
    } else if hit_y && !hit_x {
        Vec2::new(0.0, -bullet.vel.y.signum())
    } else {
        // Fallback: face of the hit cell closest to `hit_pos`.
        let cell_center = Vec2::new(hit_cell.0 as f32 * TILE, hit_cell.1 as f32 * TILE);
        let d = hit_pos - cell_center;
        if d.x.abs() >= d.y.abs() {
            Vec2::new(d.x.signum(), 0.0)
        } else {
            Vec2::new(0.0, d.y.signum())
        }
    };

    // `DreddBullet.cs:48-61`: flat horizontal shots bounce diagonally alternating ±45°.
    if bullet.vel.y.abs() < 1.0 {
        seek.bounce_parity = seek.bounce_parity.wrapping_add(1);
        let vx_half = bullet.vel.x * 0.5;
        bullet.vel.x = vx_half;
        bullet.vel.y = if seek.bounce_parity % 2 == 1 {
            vx_half.abs()
        } else {
            -vx_half.abs()
        };
    }
    if normal.y < -0.5 {
        bullet.vel.y = -bullet.vel.y.abs();
    } else if normal.y > 0.5 {
        bullet.vel.y = bullet.vel.y.abs();
    }
    if normal.x < -0.5 {
        bullet.vel.x = -bullet.vel.x.abs();
    } else if normal.x > 0.5 {
        bullet.vel.x = bullet.vel.x.abs();
    }
    let dir = bullet.vel.normalize_or_zero();
    bullet.vel = dir * seek.speed.max(LAWGIVER_SPEED * 0.5);
    seek.angle = bullet.vel.y.atan2(bullet.vel.x);
    seek.target_angle = seek.angle;
    seek.target_pos = None;
    Some(hit_pos + normal * 3.0)
}

/// Exact nose-forward rotation for `special/7.rgba` (nosecone points LEFT `-X`
/// when `flip_x = false`, so rotating by `atan2(vy, vx) - PI` points dead-ahead
/// in all 4 cardinal directions and any diagonal).
pub(crate) fn remote_rocket_rotation(vel: Vec2) -> Quat {
    Quat::from_rotation_z(vel.y.atan2(vel.x) - std::f32::consts::PI)
}

/// `BroDredd.UseSpecial` (`BroDredd.cs:37-61`): spawns the camera-guided
/// `RemoteRocket` (`120 px/s`, `life = 6.0`, `damage = 30`, `range = 44.0`) at
/// `(X + 6*dir, Y + 11)` and hands camera & directional input to the missile.
pub(crate) fn spawn_remote_rocket(
    commands: &mut Commands,
    player: &mut Player,
    sdef: bro_defs::SpecialDef,
    simage: Handle<Image>,
    fb: &mut PlayerFeedback,
    new_pos: Vec2,
) {
    let sign = player.facing.signum();
    let origin = new_pos + Vec2::new(sign * 6.0, 11.0);
    let init_vel = Vec2::new(sign * REMOTE_ROCKET_SPEED, 0.0);
    emit_sfx(&mut fb.sfx, Sfx::Rocket);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin,
            facing: sign,
        },
    );
    let mdef = bro_defs::ProjectileDef {
        class: "RemoteRocket",
        sprite: sdef.sprite,
        frame_w: sdef.frame_w,
        frame_h: sdef.frame_h,
        frames: sdef.frames.max(4),
        draw_w: sdef.draw_w,
        draw_h: sdef.draw_h,
        damage: REMOTE_ROCKET_DAMAGE,
        life: REMOTE_ROCKET_LIFE,
        size: 3.0,
        affect_scenery: true,
        wide: false,
        horizontal: false,
        explode_range: REMOTE_ROCKET_RANGE,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 0,
    };
    commands.spawn((
        Bullet {
            vel: init_vel,
            life: mdef.life,
            anim_time: 0.0,
            def: mdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        RemoteRocketState {
            slot: fb.slot(),
            ..default()
        },
        Sprite {
            image: simage,
            rect: Some(Rect::new(0.0, 0.0, mdef.frame_w, mdef.frame_h)),
            custom_size: Some(Vec2::new(mdef.draw_w, mdef.draw_h)),
            flip_x: false,
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET)
            .with_rotation(remote_rocket_rotation(init_vel)),
    ));
    player.using_special = false;
    if let Some(b) = fb.buffs.as_deref_mut() {
        b.remote_rocket_active = true;
        b.remote_rocket_delay = REMOTE_ROCKET_POST_DELAY;
    }
}

/// Handle a 2nd `Special` press while Bro Dredd's `RemoteRocket` is in flight
/// (`TestVanDammeAnim.cs:9021-9032` + `Projectile.SetDoubleSpeed`):
/// - If `!double_speed`: engage **2x speed boost** (`240 px/s`, caps `life <= 1.0 s`,
///   locks steering) and return `true`.
/// - If already `double_speed` (and `elapsed > 0.56 s`): detonate immediately!
#[allow(clippy::too_many_arguments)]
pub(crate) fn trigger_remote_rocket_retrigger(
    commands: &mut Commands,
    b: &mut ActiveSpecialBuffs,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    rockets: &mut Query<(
        Entity,
        &mut Bullet,
        &Transform,
        Option<&mut RemoteRocketState>,
    )>,
) -> bool {
    let mut handled = false;
    for (e, mut bl, tf, state) in rockets.iter_mut() {
        let owner = state.as_deref().map_or(PlayerSlot::P1, |st| st.slot);
        if bl.def.class != "RemoteRocket" || owner != b.slot {
            continue;
        }
        handled = true;
        let pos = tf.translation.truncate();
        if let Some(mut st) = state {
            if !st.double_speed {
                st.double_speed = true;
                bl.vel = bl.vel.normalize_or_zero() * (REMOTE_ROCKET_SPEED * 2.0);
                bl.life = bl.life.min(1.0);
                emit_sfx(sfx, Sfx::Rocket);
                emit_vfx(vfx, VfxEvent::RocketSmoke { pos });
            } else if st.elapsed > REMOTE_ROCKET_DETONATE_MIN_AGE {
                booms.write(blast_of(&bl, pos));
                commands.entity(e).try_despawn();
                b.remote_rocket_active = false;
                emit_sfx(sfx, Sfx::Explosion);
            }
        } else {
            booms.write(blast_of(&bl, pos));
            commands.entity(e).try_despawn();
            b.remote_rocket_active = false;
            emit_sfx(sfx, Sfx::Explosion);
        }
    }
    if handled {
        b.retriggered_this_frame = true;
    }
    handled
}

/// Per-frame steering, smoke trail, enemy panic, and Fire-to-detonate for
/// Bro Dredd's active `RemoteRocket` (`TestVanDammeAnim.cs:8999-9051` + `RemoteRocket.cs:34-48`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn update_remote_rocket<F: bevy::ecs::query::QueryFilter>(
    commands: &mut Commands,
    b: &mut ActiveSpecialBuffs,
    input: Option<&PlayerInput>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    booms: &mut Option<ResMut<Messages<Explosion>>>,
    panics: &mut Option<ResMut<Messages<PanicPulse>>>,
    rockets: &mut Query<
        (
            Entity,
            &mut Bullet,
            &mut Transform,
            &mut Sprite,
            Option<&mut RemoteRocketState>,
        ),
        F,
    >,
    dt: f32,
) {
    let mut found = false;
    let mut detonated = false;
    for (e, mut bullet, mut tf, mut sprite, state) in rockets.iter_mut() {
        let owner = state.as_deref().map_or(PlayerSlot::P1, |st| st.slot);
        if bullet.def.class != "RemoteRocket" || owner != b.slot {
            continue;
        }
        let pos = tf.translation.truncate();
        let (elapsed, double_speed) = if let Some(mut st) = state {
            st.elapsed += dt;
            st.smoke_timer -= dt;
            if st.smoke_timer <= 0.0 {
                st.smoke_timer = if st.double_speed { 0.025 } else { 0.055 };
                let tail = pos - bullet.vel.normalize_or_zero() * 7.0;
                emit_vfx(vfx, VfxEvent::RocketSmoke { pos: tail });
            }
            (st.elapsed, st.double_speed)
        } else {
            (1.0, false)
        };
        emit_panic(
            panics,
            pos,
            Vec2::splat(REMOTE_ROCKET_PANIC_REACH),
            Flee::Away,
            (REMOTE_ROCKET_PANIC_TIME, true),
        );

        // Manual detonation on `Fire` press after `0.56 s` (`TestVanDammeAnim.cs:9021`).
        if let Some(inp) = input
            && inp.fire_just_pressed
            && elapsed > REMOTE_ROCKET_DETONATE_MIN_AGE
        {
            if let Some(bm) = booms.as_deref_mut() {
                bm.write(blast_of(&bullet, pos));
            }
            emit_sfx(sfx, Sfx::Explosion);
            commands.entity(e).try_despawn();
            detonated = true;
            continue;
        }

        found = true;
        // 4-way crisp cardinal steering while `!double_speed` (`TestVanDammeAnim.cs:9001-9015`).
        if !double_speed && let Some(inp) = input {
            if inp.move_y > 0.2 {
                bullet.vel = Vec2::new(0.0, REMOTE_ROCKET_SPEED);
            }
            if inp.move_y < -0.2 {
                bullet.vel = Vec2::new(0.0, -REMOTE_ROCKET_SPEED);
            }
            if inp.move_x < -0.2 {
                bullet.vel = Vec2::new(-REMOTE_ROCKET_SPEED, 0.0);
            }
            if inp.move_x > 0.2 {
                bullet.vel = Vec2::new(REMOTE_ROCKET_SPEED, 0.0);
            }
        }
        sprite.flip_x = false;
        tf.rotation = remote_rocket_rotation(bullet.vel);
    }

    if found {
        b.remote_rocket_active = true;
        b.remote_rocket_delay = REMOTE_ROCKET_POST_DELAY;
    } else {
        b.remote_rocket_active = false;
        if detonated {
            b.remote_rocket_delay = REMOTE_ROCKET_POST_DELAY;
        } else if b.remote_rocket_delay > 0.0 {
            b.remote_rocket_delay = (b.remote_rocket_delay - dt).max(0.0);
        }
    }
}

/// `BroDredd.StartCustomMelee` (`BroDredd.cs:74-88`): begin electric stun-baton melee.
/// Each press chooses the stance (`SetMeleeType`), but a chosen soldier stays.
pub(crate) fn start_tazer_melee(
    player: &Player,
    input: &PlayerInput,
    b: &mut ActiveSpecialBuffs,
    strikes: Option<&StrikeHits>,
    pos: Vec2,
) {
    if !b.dredd_tazer_active {
        b.dredd_tazer_prey = None;
    }
    if !b.dredd_tazer_active || b.dredd_tazer_frame > 2 {
        b.dredd_tazer_active = true;
        b.dredd_tazer_frame = 0;
        b.dredd_tazer_counter = -0.05;
        b.dredd_tazer_cycles = 0;
    }
    b.dredd_tazer_stance = if !player.grounded {
        RambroKnifeStance::Jumping
    } else if input.move_x.abs() > 0.1 {
        RambroKnifeStance::Dashing
    } else {
        RambroKnifeStance::Standing
    };
    let point = pos + Vec2::new(player.facing.signum() * 16.0, 8.0);
    b.dredd_tazer_prey = b
        .dredd_tazer_prey
        .or_else(|| nearest_soldier(strikes?, point));
}

/// `Map.IsUnitNearby` of `PressHighFiveMelee`.
fn nearest_soldier(strikes: &StrikeHits, point: Vec2) -> Option<Entity> {
    let reach = Vec2::new(28.0, 14.0);
    let near = strikes
        .soldiers
        .iter()
        .filter_map(|&(soldier, feet, size)| {
            let gap = (feet + Vec2::new(0.0, size.y * 0.5 + 3.0) - point).abs();
            let gap = gap.element_sum();
            let is_near = unit_in_reach(point, reach, feet, size);
            (is_near && gap < reach.element_sum() + 1.0).then_some((soldier, gap))
        });
    let nearest = near.min_by(|a, b| a.1.total_cmp(&b.1));
    nearest.map(|(soldier, _)| soldier)
}

/// `BroDredd.RunCustomMeleeMovement`: with a direction he runs up to the chosen soldier.
pub(crate) fn apply_tazer_movement(
    player: &mut Player,
    input: &PlayerInput,
    b: &mut ActiveSpecialBuffs,
    strikes: Option<&StrikeHits>,
    pos: Vec2,
    run_speed: f32,
) {
    match b.dredd_tazer_stance {
        RambroKnifeStance::Jumping => {
            if player.grounded {
                b.dredd_tazer_stance = RambroKnifeStance::Standing;
            }
            return;
        }
        RambroKnifeStance::Standing => {
            player.vel.x = 0.0;
            b.dredd_tazer_active = player.grounded;
        }
        RambroKnifeStance::Dashing => {
            let prey = b.dredd_tazer_prey.zip(strikes);
            let prey = prey.and_then(|(prey, strikes)| {
                let mut soldiers = strikes.soldiers.iter();
                soldiers.find(|(soldier, ..)| *soldier == prey)
            });
            match (b.dredd_tazer_frame, prey) {
                (..2, _) => player.vel = Vec2::ZERO,
                (2..5, Some((_, feet, _))) => {
                    let way = feet.x - player.facing.signum() * 8.0 - pos.x;
                    let fastest = run_speed * LUNGE_SPEED;
                    player.vel.x = (way / 0.1).clamp(-fastest, fastest);
                }
                (2..5, None) => player.vel = Vec2::new(run_speed * player.facing.signum(), 0.0),
                _ => player.vel.x = 0.0,
            }
        }
    }
    // `CheckFacingDirection`.
    if player.vel.x < 0.0 || input.move_x < 0.0 {
        player.facing = -1.0;
    } else if player.vel.x > 0.0 || input.move_x > 0.0 {
        player.facing = 1.0;
    }
}

/// `BroDredd.AnimateCustomMelee` + `PerformTazerMeleeAttack` (`BroDredd.cs:90-224`):
/// - Plays `cols 25..31` on `row 8` (standing) or `row 9` (airborne or running up)
///   of `7_body.rgba`.
/// - Loops frames `5..6` while holding `Melee` (or for at least 6 shock cycles).
/// - Emits a cyan or white spark at `(X + 10*dir, Y + 11)` in each frame from 3 onward.
/// - Shocks the closest enemy, strikes the doodads, and chips adjacent terrain/barrels on
///   odd frames (`3, 5`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_tazer_melee(
    commands: &mut Commands,
    player: &Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    new_pos: Vec2,
    t: f32,
) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if !b.dredd_tazer_active {
        return;
    }
    let sign = player.facing.signum();
    let spark_pos = new_pos + Vec2::new(sign * 10.0, 11.0);
    b.dredd_tazer_counter += t;
    let step = 0.0334;
    let mut strike_now = false;
    while b.dredd_tazer_counter >= step {
        b.dredd_tazer_counter -= step;
        b.dredd_tazer_frame += 1;
        if b.dredd_tazer_frame == 3 || b.dredd_tazer_frame == 4 {
            b.dredd_tazer_counter -= 0.033;
        }
        if b.dredd_tazer_frame > 6 {
            b.dredd_tazer_cycles += 1;
            b.dredd_tazer_frame = 5;
        }
        if b.dredd_tazer_frame >= 3 {
            emit_vfx(&mut fb.vfx, VfxEvent::TazerSpark { pos: spark_pos });
        }
        if b.dredd_tazer_frame > 2 && b.dredd_tazer_frame % 2 == 1 {
            strike_now = true;
        }
        if b.dredd_tazer_cycles > 5 && !input.melee_held {
            b.dredd_tazer_active = false;
            b.dredd_tazer_frame = 0;
            return;
        }
    }

    if strike_now {
        let hit_pos = new_pos + Vec2::new(sign * 4.0, 8.0);
        // [`crate::doodads::run_shocks`] sees to the enemies, and the others take
        // the damage at once.
        let plasma = b
            .dredd_tased
            .map_or(0, |(_, count)| plasma_after(count + 1));
        let damage = TAZER_DAMAGE + plasma;
        let strike = spawn_strike(commands, TAZER, hit_pos, TAZER_REACH, damage, 1, Vec2::ZERO);
        strike_for(commands, fb.slot(), strike);
        blow_doodads(fb, new_pos + Vec2::X * sign * 4.0);
        emit_sfx(&mut fb.sfx, Sfx::Tazer);

        // `TryMeleeTerrain`: shock baton chips adjacent terrain / ignites barrels.
        if let Some((tx, ty, cell_hit)) = sweep_hit_solid_cell(
            grid,
            new_pos + Vec2::new(0.0, 9.0),
            new_pos + Vec2::new(sign * 15.0, 8.0),
            Vec2::splat(3.5),
        ) && let Some(hp) = fb.terrain_hp.as_deref_mut()
        {
            match strike_terrain_cell(grid, hp, tx, ty, 2) {
                CellDamageResult::IgnitedBarrel => {}
                CellDamageResult::Destroyed(raw) => {
                    if let Some(d) = fb.dirty.as_deref_mut() {
                        d.0 = true;
                    }
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::TileChip {
                            pos: cell_hit,
                            wood: matches!(raw, 4 | 18),
                            count: 4,
                        },
                    );
                }
                CellDamageResult::Chipped(raw) => {
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::TileChip {
                            pos: cell_hit,
                            wood: matches!(raw, 4 | 18),
                            count: 2,
                        },
                    );
                }
                CellDamageResult::None => {}
            }
        }
    }
}

/// Exact `BroDredd.AnimateCustomMelee` body sheet frame (`cols 25..31`,
/// `row 8` standing / `row 9` airborne or running up in `bros/7_body.rgba`).
pub(crate) fn tazer_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    let col = 25 + b.dredd_tazer_frame.clamp(0, 6) as usize;
    let leans = match b.dredd_tazer_stance {
        RambroKnifeStance::Standing => false,
        RambroKnifeStance::Dashing => b.dredd_tazer_frame <= 5,
        RambroKnifeStance::Jumping => true,
    };
    let row = if leans { 9 } else { 8 };
    (col, row)
}
