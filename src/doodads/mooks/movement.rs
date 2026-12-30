//! Ledge checks, gravity/hover/parachute descent, horizontal acceleration, wall/door
//! constraints, landing fall-damage resolution, and landing/skid dust.

use bevy::prelude::*;

use super::ai::{BehaviorDecision, StatusTick};
use super::{
    MOOK_GRAVITY, MOOK_HALF, MOOK_MAX_FALL, Mook, MookExtra, fall_damage, ground_friction, stride,
    wall_ahead,
};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::doodads::DoodadSprites;
use crate::doodads::mook_kinds::MookKind;
use crate::doors::{HALF_WIDTH, door_on_way};
use crate::footsteps::Walker;
use crate::idle::Idle;
use crate::melter;
use crate::parallax::TILE;
use crate::scout::Led;
use crate::terrain::{OneWayPlatform, TerrainGrid, move_on_floors, standing_on_one_way_platform};
use crate::vfx::{
    DustKind, HARD_LANDING, LAND_DUST_MIN_FALL, VfxEvent, emit_vfx, foot_dust, puff_dust,
};

/// Result of a single enemy movement step, passed to animation and weapon updates.
pub(super) struct MoveResult {
    pub pos: Vec2,
    pub dir: f32,
    pub was_grounded: bool,
    pub is_tossing: bool,
    pub lifts_weight: bool,
    pub bloody: bool,
    pub climbs: bool,
}

/// Steps movement, wall/door/floor collisions, fall damage, pit death, and landing VFX.
/// Returns `None` if the mook died on impact or fell out of the level.
#[allow(clippy::too_many_arguments)]
pub(super) fn step_movement(
    grid: &TerrainGrid,
    floors: &[OneWayPlatform],
    slabs: &[OneWayPlatform],
    sprites: &DoodadSprites,
    elapsed: f32,
    dt: f32,
    is_hard: bool,
    entity: Entity,
    who: Victim,
    pos: Vec2,
    status: StatusTick,
    decision: &BehaviorDecision,
    mook: &mut Mook,
    mut extra: Option<&mut MookExtra>,
    idle: &mut Idle,
    mut led: Option<&mut Led>,
    commands: &mut Commands,
    booms: &mut Option<ResMut<Messages<crate::player::Explosion>>>,
    enemy_booms: &mut Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) -> Option<MoveResult> {
    let StatusTick {
        burning,
        panicking,
        stunned,
        is_blind,
        ..
    } = status;
    let kind = decision.kind;
    let mut dir = decision.dir;

    // Ledge & ladder-shaft edge check BEFORE horizontal acceleration
    // (`PolymorphicAI.SetupAvailableGridPoints`):
    // - Panicking, burning, and turkey-attracted Mooks run straight off cliffs
    //   and ladder shafts!
    // - Alerted gun Mooks halt cleanly at the edge and shoot (no creeping).
    // - Calmly patrolling Mooks stop at the edge.
    // - A hunting brute walks and charges on over any edge.
    // - Whoever has a way to go jumps, climbs, and drops as it demands.
    let ignore_ledges = decision.is_ball
        || panicking
        || burning
        || decision.attracted_turkey.is_some()
        || decision.hunting
        || decision.keys.is_some()
        || decision.thinks
        || decision.deed.is_some()
        || decision.is_pig;
    if !ignore_ledges && dir != 0.0 && mook.grounded {
        let lead_x = pos.x + dir * (MOOK_HALF.x + 2.0);
        let lead_col = ((lead_x + TILE * 0.5) / TILE).floor() as i32;
        let below_row = ((pos.y - 0.5 + TILE * 0.5) / TILE).floor() as i32;
        let on_floor = standing_on_one_way_platform(floors, Vec2::new(lead_x, pos.y), 0.1, false);
        if !grid.is_solid(lead_col, below_row) && on_floor.is_none() {
            if decision.alert {
                dir = 0.0;
                mook.vel.x = 0.0;
            } else {
                idle.give_up();
                dir = 0.0;
                mook.vel.x = 0.0;
            }
        }
    }

    // `MookGrenadier.RunMovement` and `AnimateJumping`.
    if let Some(ex) = extra.as_deref_mut().filter(|_| !mook.grounded) {
        ex.reflexes.drop_toss();
    }
    let is_tossing = extra.as_deref().is_some_and(|ex| ex.reflexes.tosses());
    // `MookHellBoomer.AddSpeedLeft`.
    let lifts_weight = kind.is_boomer() && matches!(mook.frame.rem_euclid(8), 5 | 6);
    // `SkinnedMook.GetFootPoofColor`.
    let bloody = kind == MookKind::Skinless;
    let spiralling = extra.as_deref().is_some_and(|e| e.jetpack_spiral.active);
    let was_grounded = mook.grounded;
    let (moved, landed_with) = if spiralling {
        if let Some(ex) = extra.as_deref_mut() {
            ex.jetpack_spiral.step_velocity(mook, pos, dt, vfx);
        }
        let delta = mook.vel * dt;
        let (moved, hit_x, hit_y) = move_on_floors(grid, floors, pos, kind.half(), delta);
        let landed_with = (hit_y && mook.vel.y < 0.0 && !mook.grounded).then_some(-mook.vel.y);
        if hit_x && mook.vel.x.abs() > 10.0 {
            let bounce_dir = -mook.vel.x.signum();
            if let Some(ex) = extra.as_deref_mut() {
                ex.jetpack_spiral.on_wall_hit(mook, bounce_dir, sfx);
            }
        } else if hit_y && mook.vel.y < 0.0 {
            let explode_now = extra
                .as_deref_mut()
                .is_some_and(|ex| ex.jetpack_spiral.on_land(mook, sfx));
            if explode_now {
                super::explode_jetpack(commands, entity, mook, extra, who, moved, booms, sfx, vfx);
                return None;
            }
            if !extra.as_deref().is_some_and(|ex| ex.jetpack_spiral.active) && mook.vel.y <= 0.0 {
                mook.grounded = true;
                mook.vel.y = 0.0;
            }
        } else if hit_y {
            mook.vel.y = 0.0;
        }
        (moved, landed_with)
    } else if let (Some(led), Some(keys)) = (led.as_deref_mut(), &decision.keys) {
        led.walk(grid, mook, pos, keys, dt)
    } else {
        if let Some(led) = led.as_deref_mut() {
            led.let_go();
        }
        // Gravity (gentle -48 px/s while parachuting; hover thrust for Jetpack / Mosquito).
        if decision.flies && !stunned && !burning {
            let target_y = extra
                .as_deref()
                .map(|e| e.jetpack_y)
                .filter(|&y| y > 0.0)
                .unwrap_or(pos.y + 40.0);
            let bob = (elapsed * 4.0 + pos.x * 0.05).sin() * 6.0;
            mook.vel.y = ((target_y + bob - pos.y) * 5.0).clamp(-90.0, 110.0);
            if kind == MookKind::Jetpack
                && let Some(ex) = extra.as_deref_mut()
            {
                ex.jetpack_vfx -= dt;
                if ex.jetpack_vfx <= 0.0 {
                    ex.jetpack_vfx = 0.09;
                    emit_vfx(
                        vfx,
                        VfxEvent::FlamePuff {
                            pos: pos + Vec2::new(-mook.facing * 4.0, 4.0),
                        },
                    );
                }
            }
        } else if decision.on_chute {
            mook.vel.y = (mook.vel.y - MOOK_GRAVITY * 0.25 * dt).max(-48.0);
        } else {
            mook.vel.y = (mook.vel.y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
        }
        let (calm, alerted, scared) = kind.run_speeds();
        let mut speed = if kind == MookKind::Scout
            && let Some(led) = led.as_deref()
        {
            led.gait.speed
        } else if panicking || burning || is_blind && kind.is_dog() {
            scared
        } else if decision.alert || decision.is_ball {
            alerted
        } else {
            calm
        };
        if decision.on_chute {
            // `Mook.AddSpeedLeft`.
            speed *= 0.4;
        }
        if lifts_weight {
            speed *= 0.3;
        }
        if grid.wire_at(pos).is_some() {
            speed *= 0.5;
        }
        mook.vel.x = if kind == MookKind::AlienBrute
            && let Some(ex) = extra.as_deref_mut()
        {
            ex.brute.pace(mook, dir, speed, dt)
        } else if decision.nature.is_some() && !decision.flies && !mook.grounded {
            if dir == 0.0 {
                mook.vel.x
            } else {
                stride(mook.vel.x, dir, speed, dt)
            }
        } else if !mook.grounded || mook.vel.x.abs() > speed && !kind.is_boomer() {
            // In the air, in a pounce, or thrown by a blast.
            let target_vx = dir * speed;
            let accel = 260.0 * dt;
            if mook.vel.x < target_vx {
                (mook.vel.x + accel).min(target_vx)
            } else {
                (mook.vel.x - accel).max(target_vx)
            }
        } else if dir == 0.0 {
            ground_friction(mook.vel.x, dt)
        } else {
            stride(mook.vel.x, dir, speed, dt)
        };
        if is_tossing {
            mook.vel.x = 0.0;
        }
        let mut delta = mook.vel * dt;
        if let Some(ex) = extra.as_deref_mut() {
            ex.blast_x *= (1.0 - 4.0 * dt).max(0.0);
            delta.x += ex.blast_x * dt;
        }
        let mut held = false;
        if let Some(half_width) = kind.half_width().filter(|_| delta.x != 0.0) {
            // `ConstrainToWalls`: the rays at `waistHeight` and below the head.
            let side = delta.x.signum();
            let reach = half_width + delta.x.abs();
            for height in [10.0, 20.0] {
                let from = pos + Vec2::new(0.0, height);
                if let Some((col, _)) = wall_ahead(grid, from, side, reach) {
                    let face = col as f32 * TILE - side * TILE * 0.5;
                    let free = (face - pos.x) * side - half_width;
                    delta.x = side * free.clamp(0.0, delta.x.abs());
                    held = true;
                }
            }
        }
        if decision.at_rest && delta.x != 0.0 {
            // `Mook.ConstrainToFragileBarriers`: whoever is not calm runs
            // [`crate::doors::run_doors`] open.
            let side = delta.x.signum();
            let half_width = kind.half_width().unwrap_or(HALF_WIDTH);
            let ahead = |x: f32| pos + Vec2::new(x * side, 10.0);
            let reach = half_width + delta.x.abs();
            if let Some(gap) = door_on_way(grid, ahead(-2.0), ahead(reach)) {
                delta.x = side * (gap - 2.0 - half_width).clamp(0.0, delta.x.abs());
                held = true;
            }
        }
        let active_floors = if kind.is_bomber() && decision.is_alert {
            slabs
        } else {
            floors
        };
        let (moved, hit_x, hit_y) = move_on_floors(grid, active_floors, pos, kind.half(), delta);
        let hit_x = hit_x || held;
        let landed_with = (hit_y && mook.vel.y < 0.0 && !mook.grounded).then_some(-mook.vel.y);
        if hit_x {
            mook.vel.x = 0.0;
            if decision.is_ball && !panicking {
                // `AlienMelterAI.GetInput`.
                if let Some(ex) = extra.as_deref_mut() {
                    ex.suicide_timer -= dt * 2.5;
                }
            } else {
                idle.give_up();
                if let Some(ex) = extra.as_deref_mut().filter(|_| !decision.is_pig) {
                    ex.panic_dir = -ex.panic_dir;
                }
            }
        }
        if hit_y {
            if mook.vel.y < 0.0 {
                mook.grounded = true;
                mook.vel.y = 0.0;
            } else {
                mook.vel.y = 0.0;
            }
        } else {
            mook.grounded = false;
        }
        if decision.is_ball
            && let Some(fall_speed) = landed_with
            && fall_speed > melter::BOUNCES_ABOVE
        {
            // `AlienMelter.Land`.
            mook.vel.y = fall_speed * melter::BOUNCE;
            mook.grounded = false;
            emit_sfx(sfx, Sfx::MelterThump);
        }
        (moved, landed_with)
    };
    if let Some(led) = led.as_deref_mut() {
        led.landed_with = landed_with;
    }
    let climbs = led.as_deref().is_some_and(Led::climbs);

    // Track fall start height for `AlienBrute.Land` (`lastTouchedGroundHeight`).
    if let Some(ex) = extra.as_deref_mut() {
        if ex.was_grounded && !mook.grounded {
            ex.fall_start_y = pos.y;
        }
        ex.was_grounded = mook.grounded;
        if climbs || decision.on_chute {
            ex.fall_start_y = moved.y;
        }
    }
    // Velocity-based `FallDamage` (`Mook.cs`, `MookBigGuy.cs`, `MookSuicide.cs`,
    // `MookDog.cs`, `MookHellBigGuy.cs`, `MookHellBoomer.cs`, `AlienBrute.cs`).
    if fall_damage::resolve_landing(
        commands,
        sprites,
        entity,
        mook,
        extra.as_deref_mut(),
        who,
        moved,
        landed_with,
        decision.on_chute,
        is_hard,
        booms,
        enemy_booms,
        sfx,
        vfx,
    ) {
        return None;
    }

    let pos = moved;
    if pos.y < -TILE * 3.0 {
        mook.alive = false;
        if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
            commands.entity(para).try_despawn();
        }
        commands.entity(entity).try_despawn();
        commands.entity(mook.gun).try_despawn();
        return None;
    }
    // `TestVanDammeAnim.Land`.
    if let Some(fall_speed) = landed_with
        && fall_speed > LAND_DUST_MIN_FALL
    {
        emit_vfx(
            vfx,
            puff_dust(DustKind::Land, moved, mook.vel.x, mook.facing, bloody),
        );
        if dir != 0.0 {
            emit_vfx(vfx, foot_dust(moved + Vec2::Y, Vec2::Y, false));
        }
        if fall_speed > HARD_LANDING {
            let landing = VfxEvent::HardLanding {
                feet: moved,
                who: Walker::Unit(kind),
            };
            emit_vfx(vfx, landing);
        }
    }
    if kind == MookKind::AlienBrute
        && let Some(ex) = extra
    {
        let brute = &mut ex.brute;
        if let Some(fall_speed) = landed_with {
            // `AlienBrute.Land`.
            if fall_speed > 210.0 {
                brute.halt(0.6);
                brute.crouch = 6;
                brute.slam = fall_speed > 260.0;
                mook.vel.x = 0.0;
                mook.frame_counter = 0.0;
                dir = 0.0;
            }
            brute.shake = match fall_speed {
                ..=60.0 => 0.0,
                ..=210.0 => 0.3,
                ..=260.0 => 0.5,
                _ => 0.8,
            };
        }
        brute.skid_dust -= dt;
        if brute.skidding && mook.grounded && brute.skid_dust < 0.0 {
            brute.skid_dust = 0.03;
            brute.shake = brute.shake.max(0.05);
            for x in [12.0, -8.0] {
                let at = pos + Vec2::new(x * mook.facing, 2.0);
                emit_vfx(vfx, foot_dust(at, mook.vel, false));
            }
        }
    }

    Some(MoveResult {
        pos,
        dir,
        was_grounded,
        is_tossing,
        lifts_weight,
        bloody,
        climbs,
    })
}
