//! Per-frame movement integration: facing/frame counter, ladders, ziplines,
//! wall-climb/wall-drag, coyote/wall jumps, gravity, melee lunges, barbed wire,
//! swept terrain collision, one-way platforms, landing effects, and parachutes.

use crate::alien_flesh;
use crate::assets::PlayerSprites;
use crate::assets::bro_defs::BroDef;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::MookKind;
use crate::footsteps::{Move, Walker, emit_tread};
use crate::hearing::{Whisper, emit_whisper};
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{
    TerrainGrid, bump_into_floor, land_on_one_way_platforms, move_and_collide,
    standing_on_one_way_platform, standing_on_solid,
};
use crate::vfx::{
    DustKind, HARD_LANDING, LAND_DUST_MIN_FALL, VfxEvent, dash_dust, emit_vfx, foot_dust, puff_dust,
};
use crate::ziplines;

use super::super::bros::{
    self, BroCtx, anderbro, ash, brade, bro_lee, brobocop, brochete, brodell, brohard, brominator,
    broracus, dredd, indiana, rambro, seth_brondle, snake,
};
use super::super::movement::*;
use super::super::parachute::{self, Parachute};
use super::super::walker::LEAP_GRACE;
use super::super::*;
use super::FrameStats;
use super::melee::MeleeState;

pub(super) struct MoveFacing {
    pub(super) frame_changed: bool,
    pub(super) flipping: bool,
    pub(super) brochete_spraying: bool,
    pub(super) move_x: f32,
    pub(super) run_speed: f32,
}

pub(super) struct MovementOutcome {
    pub(super) new_pos: Vec2,
    pub(super) world_w: f32,
    pub(super) wall_climbing: bool,
    pub(super) touched_wall: i32,
    pub(super) climb_input: PlayerInput,
    pub(super) brade_dashing: bool,
    pub(super) anderbro_airdash: bool,
}

/// `Spikes.PlayCutSound` with the blood of the hero.
fn bleed_on_wire(fb: &mut PlayerFeedback, feet: Vec2, count: u8, vel: Vec2) {
    let blood = VfxEvent::Blood {
        kind: MookKind::Regular,
        pos: feet + Vec2::new(0.0, 10.0),
        count,
        force: 50.0,
        vel: Vec2::new(vel.x * 0.8, vel.y),
    };
    emit_vfx(&mut fb.vfx, blood);
    emit_sfx(&mut fb.sfx, Sfx::WireCut);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_move_and_facing(
    player: &mut Player,
    def: &BroDef,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    stats: &FrameStats,
    ms: &MeleeState,
    pos: Vec2,
    t: f32,
) -> MoveFacing {
    // --- Frame counter (TestVanDammeAnim.Update). ---
    player.frame_counter += t;
    let mut frame_changed = false;
    while player.frame_counter > player.frame_rate {
        player.frame_counter -= player.frame_rate;
        player.frame += 1;
        frame_changed = true;
    }
    if let Some(b) = fb.buffs.as_deref_mut() {
        if b.acrobatics.tick(t) {
            emit_tread(&mut fb.treads, Walker::Hero, Move::Roll, pos);
        }
        // `RunFiring` and `AnimateMeleeCommon` cancel a roll.
        if input.fire_held || ms.melee_active {
            b.acrobatics.stop_roll();
        }
    }
    let flipping = fb.buffs.as_deref().is_some_and(|b| b.acrobatics.flipping);

    let rambro_knife_locks_move = ms.rambro_knife_active
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.rambro_knife_stance != RambroKnifeStance::Jumping);
    let brodell_kick_locks_move = ms.brodell_kick_active
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.brodell_kick_stance != ChuckKickStance::Jumping);
    let brohard_whip_locks_move = ms.brohard_whip_active
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.brohard_whip_stance != RambroKnifeStance::Jumping);
    let snake_bat_locks_move = ms.snake_bat_active
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.snake_bat_stance != RambroKnifeStance::Jumping);
    let brochete_melee_locks_move =
        ms.brochete_melee_active && fb.buffs.as_deref().is_some_and(|b| !b.brochete_melee_air);
    let brochete_spraying =
        def.id == 16 && fb.buffs.as_deref().is_some_and(|b| b.brochete_spray_active);
    let snake_gliding_now =
        def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_glider_active);
    let dredd_tazer_locks_move = ms.dredd_tazer_active
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.dredd_tazer_stance != RambroKnifeStance::Jumping);
    let (move_x, run_speed) = if def.id == 13 && stats.rampage_on {
        ash::rampage_move_and_speed(player.facing, input.move_x, def.speed)
    } else if dredd_tazer_locks_move
        || ms.ash_melee_active
        || ms.brominator_melee_active
        || ms.brobocop_melee_active
        || ms.broracus_melee_active
        || rambro_knife_locks_move
        || brodell_kick_locks_move
        || brohard_whip_locks_move
        || snake_bat_locks_move
        || brochete_melee_locks_move
        || brochete_spraying
        || snake_gliding_now
    {
        (0.0, stats.run_speed)
    } else {
        (input.move_x, stats.run_speed)
    };
    if def.id == 7
        && input.move_x != 0.0
        && let Some((_, count)) = (fb.buffs.as_deref_mut()).and_then(|b| b.dredd_tased.as_mut())
    {
        *count = 0;
    }

    // --- Facing. ---
    if flipping {
        // `CheckFacingDirection` waits for the end of a chimney flip.
    } else if move_x < 0.0 {
        player.facing = -1.0;
    } else if move_x > 0.0 {
        player.facing = 1.0;
    }

    MoveFacing {
        frame_changed,
        flipping,
        brochete_spraying,
        move_x,
        run_speed,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn step_movement(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    real_input: &PlayerInput,
    input: &PlayerInput,
    mut life: Option<&mut PlayerLife>,
    mut melee: Option<&mut PlayerMelee>,
    chute: &mut Parachute,
    rng: &mut u32,
    mut pos: Vec2,
    stats: &FrameStats,
    ms: &MeleeState,
    mf: &MoveFacing,
    t: f32,
) -> MovementOutcome {
    let run_speed = mf.run_speed;
    let move_x = mf.move_x;

    if def.id == 12
        && let Some(b) = fb.buffs.as_deref_mut()
    {
        indiana::tick_whip_lifecycle(player, b, grid, input, t);
    }

    // A melee does not take the directions away on a ladder or a wall:
    // `RunMovement` handles `ClimbingLadder` before `RunMelee`, and
    // `ConstrainToWalls` runs after both.
    let climb_input = if stats.locked
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| bros::climbs_while_locked(def.id, b))
    {
        *real_input
    } else {
        *input
    };
    let mut ladder_input = climb_input;
    let knife_spraying = mf.brochete_spraying
        || (def.id == 42
            && fb
                .buffs
                .as_deref()
                .is_some_and(|b| b.lee_broxmas.spray_frame.is_some()));
    if knife_spraying {
        // `CalculateMovement` of `Brochete` and `LeeBroxmas` skips running and
        // jumping during the spray.
        ladder_input.move_x = 0.0;
        ladder_input.jump_just_pressed = false;
        ladder_input.jump_button_just_pressed = false;
        ladder_input.jump_held = false;
    } else if def.id == 13 && stats.rampage_on {
        // `AshBrolliams.CalculateMovement` keeps running forward.
        ladder_input.move_x = move_x;
    }

    // --- Ladder engagement (climb up/down onto ladders, jump off cleanly). ---
    let mut ladder_col = grid.ladder_at_feet(pos);
    if ladder_col.is_none() && ladder_input.move_y < 0.0 {
        ladder_col = grid.ladder_below_feet(pos);
    }
    if !player.on_ladder {
        if let Some(col) = ladder_col
            && ladder_input.move_y != 0.0
            && fb
                .buffs
                .as_deref()
                .is_none_or(|b| b.ride.is_none() && bros::can_grab_ladder(def.id, b))
        {
            player.on_ladder = true;
            player.grounded = false;
            player.ducking = false;
            player.wall_dir = 0;
            player.vel = Vec2::ZERO;
            pos.x = col as f32 * TILE;
        }
    } else if ladder_col.is_none() {
        player.on_ladder = false;
    }

    let mut new_pos = pos;
    let mut wall_climbing = false;
    let mut touched_wall = 0;
    let brade_dashing = def.id == 6
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.brade_dash_timer > 0.0);
    let anderbro_airdash = def.id == 14
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.anderbro_airdash_dir != AirDashDir::None);
    let indiana_swinging = def.id == 12
        && !player.grounded
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.whip_phase == WhipPhase::Attached);
    let mut on_cable = None;
    if let Some(b) = fb.buffs.as_deref_mut() {
        let in_slam = def.id == 17 && player.using_special;
        if !in_slam && !brade_dashing && b.tank_bro.piloting.is_none() {
            let gun_at = gun_offset(Action::Air, player.vel.y);
            let lines = fb.ziplines.as_deref();
            ziplines::take_hold(lines, b, player, pos, input, gun_at, t);
        }
        on_cable = ziplines::ride(b, player, input, stats.jump_force, pos, t);
    }

    if let Some(feet) = on_cable {
        new_pos = feet;
    } else if brade_dashing {
        brade::step_dash_movement(
            commands,
            player,
            sprites,
            grid,
            fb,
            life.as_deref_mut(),
            &mut new_pos,
            t,
        );
    } else if anderbro_airdash {
        anderbro::step_airdash_movement(
            commands,
            player,
            sprites,
            grid,
            fb,
            life.as_deref_mut(),
            &mut new_pos,
            def,
            t,
        );
    } else if player.on_ladder {
        // Original RunClimbingLadder: horizontal input moves the bro sideways
        // (so he can dismount off the ladder) while a 5/s decay keeps the
        // sideways drift gentle; only holding Down snaps to the ladder centre.
        if ladder_input.move_x != 0.0 {
            player.vel.x = run_towards(
                player,
                fb.buffs.as_deref(),
                ladder_input.move_x,
                run_speed,
                t,
            );
        } else {
            player.vel.x = 0.0;
        }
        player.vel.x *= (1.0 - 5.0 * t).max(0.0);

        if ladder_input.move_y < 0.0
            && let Some(col) = ladder_col
        {
            let target_x = col as f32 * TILE;
            new_pos.x += (target_x - new_pos.x) * (20.0 * t).min(1.0);
        }

        // Vertical speed constants from RunClimbingLadder (speed = 110):
        // up accelerates 300/s to 159.9 then eases at 200/s, capped 249.9;
        // down accelerates 600/s, capped at 550, minimum 139.9.
        let speed = run_speed;
        if ladder_input.move_y > 0.0 {
            if player.vel.y < speed * 0.45 {
                player.vel.y = speed * 0.45;
            }
            if player.vel.y < speed * 1.454 {
                player.vel.y += 300.0 * t;
            } else {
                player.vel.y -= 200.0 * t;
            }
            player.vel.y = player.vel.y.min(speed * 2.272);
        } else if ladder_input.move_y < 0.0 {
            if player.vel.y > -speed * 1.272 {
                player.vel.y = -speed * 1.272;
            }
            player.vel.y -= 600.0 * t;
            player.vel.y = player.vel.y.max(-speed * 5.0);
        } else {
            player.vel.y = 0.0;
        }

        // `TestVanDammeAnim.IsOverLadder`: keeps `jumpTime = 0.07` armed while
        // on a ladder so climbing off the top while holding Up/Jump pops the
        // hero upward with a crisp jump above the ledge!
        player.jump_hold = 0.07;

        // Side-jump or explicit Space/C/K jumps cleanly off the ladder even
        // while Up/W is held.
        if ladder_input.jump_button_just_pressed
            || (ladder_input.jump_just_pressed && ladder_input.move_y <= 0.0)
        {
            player.on_ladder = false;
            player.vel.y = stats.jump_force * 0.92;
            player.vel.x = ladder_input.move_x * run_speed;
            player.jump_hold = stats.jump_time * 0.6;
            emit_tread(&mut fb.treads, Walker::Hero, Move::Jump, new_pos);
        } else {
            let (moved, hit_x, hit_y) =
                move_and_collide(grid, new_pos, TERRAIN_HALF, player.vel * t);
            new_pos = moved;
            if hit_x {
                player.vel.x = 0.0;
            }
            if hit_y && player.vel.y < 0.0 {
                player.on_ladder = false;
                player.grounded = true;
                player.vel.y = 0.0;
                player.jump_hold = 0.0;
            } else if hit_y && player.vel.y > 0.0 {
                player.vel.y = 0.0;
                player.jump_hold = 0.0;
            } else if grid.ladder_at_feet(new_pos).is_none() {
                // Exited the ladder: if climbing up off the top while holding
                // Up/Jump, pop upward (`jumpTime = 0.07` -> `yI = jumpForce`,
                // matching `TestVanDammeAnim.IsOverLadder` + `CalculateMovement`).
                player.on_ladder = false;
                emit_tread(&mut fb.treads, Walker::Hero, Move::LeaveLadder, new_pos);
                if ladder_input.move_y > 0.0 || ladder_input.jump_held {
                    player.vel.y = player.vel.y.max(stats.jump_force);
                } else {
                    player.jump_hold = 0.0;
                }
            }
        }
    } else if indiana_swinging {
        indiana::step_swing_movement(player, grid, fb, input, &mut new_pos, move_x, t);
    } else {
        // --- Ducking when grounded on solid terrain; holding Down on a
        // one-way platform drops straight through (`TestVanDammeAnim.GetGroundLayer`). ---
        let drop_through = input.move_y < 0.0;
        let on_solid_start = standing_on_solid(grid, new_pos, TERRAIN_HALF.x);
        if drop_through && player.grounded && !on_solid_start {
            player.grounded = false;
            player.coyote = 0.0;
        }
        let allow_duck = def.can_duck
            && fb
                .buffs
                .as_deref()
                .is_none_or(|b| bros::can_duck(def.id, b));
        player.ducking = allow_duck && player.grounded && on_solid_start && input.move_y < 0.0;

        // --- Horizontal velocity (CalculateMovement: same AddSpeed in air,
        // RunGroundFriction only on the ground, RunAirFriction is a no-op). ---
        if move_x != 0.0 {
            let push = if chute.is_open() { 0.5 } else { 1.0 };
            let t = t * push;
            player.vel.x = run_towards(player, fb.buffs.as_deref(), move_x, run_speed, t);
        } else if player.grounded
            && let Some(b) = fb.buffs.as_deref_mut()
            && b.acrobatics.roll_frames > 0
        {
            player.vel.x = b
                .acrobatics
                .slide(grid, new_pos, player.facing, player.vel.x, t);
        } else if player.grounded {
            let minigun_recoiling = def.id == 10
                && input.fire_held
                && fb.buffs.as_deref().is_some_and(|b| b.minigun_delay <= 0.0);
            if !minigun_recoiling {
                player.vel.x = apply_ground_friction(player.vel.x, t);
            } else {
                player.vel.x *= (1.0 - 3.5 * t).max(0.0);
            }
        }

        // --- Wall-slide / wall-climb probe (essential Broforce mechanic). ---
        let mut blast_x = 0.0;
        if let Some(b) = fb.buffs.as_deref_mut() {
            b.blast_x *= (1.0 - 4.0 * t).max(0.0);
            blast_x = b.blast_x;
        }
        let was_hanging = player.wall_dir != 0;
        let was_reaching = !was_hanging && player.action == Action::WallClimb;
        player.wall_dir = 0;
        let allow_wall_climb = def.can_wall_climb
            && fb
                .buffs
                .as_deref()
                .is_none_or(|b| bros::can_wall_climb(def.id, b));
        if allow_wall_climb && !player.grounded {
            let push_dir = if climb_input.move_x > 0.0 {
                1
            } else if climb_input.move_x < 0.0 {
                -1
            } else {
                0
            };
            let thrown_off = (player.vel.x + blast_x) * (push_dir as f32) < 0.0;
            if push_dir != 0 && !thrown_off && grid.wall_touching(new_pos, TERRAIN_HALF, push_dir) {
                touched_wall = push_dir;
            }
        }
        let holds_up = climb_input.move_y > 0.0 || climb_input.jump_held;
        // `ConstrainToWalls`: only a climbing hero hangs on while he rises fast.
        if touched_wall != 0
            && (player.vel.y <= WALL_GRIP_MAX_RISE || (was_hanging && holds_up))
            && !near_ground(
                grid,
                fb.platforms.as_deref().map_or(&[], |p| p.0.as_slice()),
                new_pos,
                drop_through,
            )
        {
            player.wall_dir = touched_wall;
        }
        let holds_wall = player.wall_dir != 0 && holds_up;
        if def.id == 12
            && holds_wall
            && let Some(m) = melee.as_deref_mut()
        {
            // `IndianaBrones.SetGunSprite`.
            m.timer = 0.0;
        }
        let melee_running = melee.as_deref().is_some_and(|m| m.timer > 0.0)
            || fb
                .buffs
                .as_deref()
                .is_some_and(|b| bros::melee_running(def.id, b));
        // `AnimateWallClimb` waits for the end of an attack.
        let climbs = holds_wall && !melee_running && !player.using_special;
        // The shots do not stop the climb itself, only its animation.
        wall_climbing = climbs && !input.fire_held;
        let mut climb_starts = climbs;
        let mut wall_hold = 0.0;
        if let Some(b) = fb.buffs.as_deref_mut() {
            let grip = &mut b.acrobatics;
            grip.landed_ago += t;
            climb_starts &= !grip.wall_climbing;
            grip.wall_climbing = climbs;
            grip.wall_hold -= t;
            if !was_hanging || holds_wall {
                grip.wall_hold = WALL_HOLD_TIME;
            }
            wall_hold = grip.wall_hold;
            if input.fire_held {
                grip.wall_hold = WALL_FIRE_HOLD_TIME;
            }
        }

        // --- Coyote time and `pressedJumpInAirSoJumpIfTouchGroundGrace`. ---
        if player.grounded {
            player.coyote = stats.jump_time;
        } else {
            player.coyote = (player.coyote - t).max(0.0);
        }
        if input.jump_just_pressed {
            player.jump_buffer = LEAP_GRACE;
        } else {
            player.jump_buffer = (player.jump_buffer - t).max(0.0);
        }
        let wants_jump = input.jump_just_pressed || player.jump_buffer > 0.0 && input.jump_held;

        // --- Jump execution (ground/coyote jump OR wall-jump). ---
        let rested = fb
            .buffs
            .as_deref()
            .is_none_or(|b| b.acrobatics.wall_jump_wait <= 0.0);
        let mut jumped = false;
        let mut wall_jumped = false;
        if wants_jump && (player.grounded || player.coyote > 0.0) {
            if player.grounded {
                emit_vfx(
                    &mut fb.vfx,
                    puff_dust(DustKind::Jump, new_pos, player.vel.x, player.facing, false),
                );
            }
            player.vel.y = stats.jump_force;
            if player.grounded
                && let Some(block) = alien_flesh::springboard(grid, new_pos)
            {
                if !grid.has_alien_cage(block) {
                    grid.flesh.bounce_on(block);
                }
                // `graceJumping`: Jump came before the landing, or at once after it.
                let landed_ago = fb.buffs.as_deref().map(|b| b.acrobatics.landed_ago);
                if landed_ago.is_some_and(|ago| ago < 0.1) {
                    player.vel.y *= alien_flesh::HIGH_JUMP;
                }
            }
            player.grounded = false;
            player.ducking = false;
            player.coyote = 0.0;
            player.jump_buffer = 0.0;
            player.jump_hold = stats.jump_time;
            jumped = true;
            emit_tread(&mut fb.treads, Walker::Hero, Move::Jump, new_pos);
            if stats.wire.is_some() {
                player.vel.y = stats.jump_force * 0.8;
                player.jump_hold = 0.0;
                bleed_on_wire(fb, new_pos, 3, player.vel);
            }
        } else if wants_jump
            && fb
                .buffs
                .as_deref()
                .is_none_or(|b| bros::can_wall_jump(def.id, b))
            && can_wall_jump(grid, player, new_pos, input, rested)
        {
            // `Jump(wallJump: true)` has no push of its own: the held direction
            // carries the hero away or up along the wall.
            player.vel = Vec2::new(0.0, stats.jump_force);
            player.wall_dir = 0;
            player.jump_buffer = 0.0;
            player.jump_hold = 0.0;
            player.frame = 0;
            player.last_knife_stab_y = new_pos.y + stats.knife_stab_height;
            wall_jumped = true;
            emit_tread(&mut fb.treads, Walker::Hero, Move::WallJump, new_pos);
        }
        if let Some(b) = fb.buffs.as_deref_mut() {
            b.acrobatics.wall_jumped = wall_jumped;
            b.acrobatics.wall_jump_wait = if jumped || wall_jumped {
                WALL_JUMP_WAIT
            } else {
                b.acrobatics.wall_jump_wait - t
            };
            if player.wall_dir != 0 || wall_jumped {
                // `ConstrainToWalls` and `Jump` call `SetAirdashAvailable`.
                b.anderbro_airdash_used = UsedAirDashes::default();
                b.bro_lee.airdash.used = [false; 4];
            }
        }

        // Exact `TestVanDammeAnim.CalculateMovement` + `RunMovement` jump hold:
        // while Jump stays held during `jumpTime` (`def.jump_time` = 0.123 s for
        // Rambro, or `0.07 s` on ladder-top exit), `yI` is held at `jumpForce`
        // before gravity runs, producing the authentic ~3.5-tile full jump!
        let holding_jump = input.jump_held || (player.jump_hold > 0.0 && input.move_y > 0.0);
        let melee_now = melee.as_deref().is_some_and(|m| m.timer > 0.0);
        if holding_jump && !player.grounded && player.jump_hold > 0.0 && !melee_now {
            if player.vel.y < stats.jump_force {
                player.vel.y = stats.jump_force;
            }
            player.jump_hold = (player.jump_hold - t).max(0.0);
        } else {
            player.jump_hold = 0.0;
        }

        let motion = {
            let mut ctx = BroCtx {
                commands,
                player,
                def,
                sprites,
                grid,
                fb,
                input: real_input,
                life: life.as_deref_mut(),
                rng,
                pos: new_pos,
                t,
            };
            let m = bros::run_movement(&mut ctx, run_speed);
            new_pos = ctx.pos;
            m
        };

        // --- Gravity / knife wall-climb. ---
        if !player.grounded {
            if player.wall_dir != 0 && climbs {
                if climb_starts {
                    if !was_reaching {
                        player.frame = 0;
                        player.frame_counter = 0.0;
                    }
                    player.frame_rate = WALL_CLIMB_FRAME_RATE;
                    player.last_knife_stab_y = pos.y + stats.knife_stab_height;
                }
                if wall_climbing {
                    animate_knife_wall_climb(player, pos.y, stats.knife_stab_height);
                }
                // Frames 0..7 decelerate to >= 0 (`ClampWallDragYI`), 8+ are the
                // slow boosted climb with a 30 px/s minimum upward speed.
                if player.frame <= 7 {
                    player.vel.y = (player.vel.y - GRAVITY * t).max(0.0);
                } else {
                    player.vel.y = (player.vel.y - GRAVITY * 0.66 * t).max(30.0);
                }
            } else if player.wall_dir != 0 {
                if !player.using_special {
                    if !(was_hanging || was_reaching) || melee_running {
                        player.frame = 0;
                        player.frame_counter = 0.0;
                    }
                    if player.vel.y > 100.0 && player.frame > 1 {
                        player.frame = 1;
                    }
                }
                // Knife wall-drag: hold to the wall, then slide down (`ClampWallDragYI`).
                let max_fall = if wall_hold > 0.0 {
                    0.0
                } else {
                    WALL_DRAG_MAX_FALL
                };
                player.vel.y = (player.vel.y - GRAVITY * t).max(max_fall);
            } else if def.id == 9
                && let Some(b) = fb.buffs.as_deref_mut()
                && snake::step_glider_gravity(player, b, input, t)
            {
                // Snake Broskin Hang Glider aerodynamic pitch/stall flight!
            } else if mf.brochete_spraying {
                // `Brochete.CalculateMovement`: suspends mid-air (`xI = 0, yI = 0`) while spraying!
                player.vel = Vec2::ZERO;
            } else if chute.is_open() {
                parachute::fall(&mut player.vel, t);
            } else {
                // ApplyNormalGravity (via ApplyFallingGravity): constant 1100*t.
                player.vel.y = (player.vel.y - GRAVITY * motion.gravity * t)
                    .max(stats.max_fall_speed * motion.max_fall);
                if def.id == 10
                    && let Some(b) = fb.buffs.as_deref()
                {
                    brominator::apply_smash_gravity(player, b, t);
                }
            }
        }

        // Apply BroboCop's forward cyborg punch lunge (`Brobocop.RunCustomMeleeMovement`),
        // B.A. Broracus's Mr. T dash-punch (`BaBroracus.RunCustomMeleeMovement`),
        // and Rambro's dashing knife lunge (`TestVanDammeAnim.RunKnifeMeleeMovement`).
        if ms.brobocop_melee_active
            && let Some(b) = fb.buffs.as_deref()
        {
            brobocop::apply_melee_lunge(player, b, run_speed);
        } else if ms.broracus_melee_active
            && let Some(b) = fb.buffs.as_deref()
        {
            broracus::apply_melee_dash(player, b, run_speed);
        } else if ms.rambro_knife_active
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            rambro::apply_knife_movement(player, b, run_speed);
        } else if ms.brodell_kick_active
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            brodell::apply_roundhouse_movement(player, b, run_speed);
        } else if ms.brohard_whip_active
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            brohard::apply_pistol_whip_movement(player, b, run_speed);
        } else if ms.snake_bat_active
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            snake::apply_baseball_bat_movement(player, b, run_speed);
        } else if ms.brochete_melee_active
            && let Some(b) = fb.buffs.as_deref()
        {
            brochete::apply_melee_movement(player, b, run_speed);
        } else if ms.dredd_tazer_active
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            let strikes = fb.strikes.as_deref();
            dredd::apply_tazer_movement(player, input, b, strikes, new_pos, run_speed);
        }

        let speed = player.vel.x;
        if let Some(block) = stats.wire
            && catch_on_wire(&mut player.vel, &mut blast_x, run_speed, move_x)
        {
            grid.wire.insert(block, true);
            bleed_on_wire(fb, new_pos, 1, Vec2::new(speed, 70.0));
            if let Some(b) = fb.buffs.as_deref_mut() {
                b.blast_x = blast_x;
            }
        }

        // --- Swept AABB move & collide against terrain grid + one-way platforms. ---
        // Terrain collision uses 10x14 (< 16px tile) so 1-tile-high tunnels
        // carved by bullets are always walkable/crawlable like original Broforce.
        let prev_pos = new_pos;
        let step_y = player.vel.y * t;
        let mut flip_drives = false;
        if !player.grounded
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            flip_drives = b
                .acrobatics
                .step_flip(grid, player, new_pos, input, step_y, t);
            if b.acrobatics.flipping && !mf.flipping {
                emit_tread(&mut fb.treads, Walker::Hero, Move::Flip, new_pos);
                emit_sfx(&mut fb.sfx, Sfx::BroDash);
            }
        }
        let laden = fb.buffs.as_deref().map_or(1.0, |b| b.rider.step_scale());
        let step = Vec2::new((player.vel.x + blast_x) * laden * t, step_y);
        let (moved, hit_x, mut hit_y) = move_and_collide(grid, new_pos, TERRAIN_HALF, step);
        new_pos = moved;
        let plats = fb
            .platforms
            .as_deref()
            .map(|p| p.0.as_slice())
            .unwrap_or(&[]);
        if let Some(y) = bump_into_floor(plats, prev_pos, new_pos, TERRAIN_HALF) {
            new_pos.y = y;
            hit_y = true;
        }
        if hit_x {
            player.vel.x = 0.0;
            if let Some(b) = fb.buffs.as_deref_mut() {
                b.blast_x = 0.0;
            }
        }
        // `BroBase.HitLeftWall` / `HitRightWall`: a melee that has already hit ends.
        if touched_wall != 0 && player.vel.x * touched_wall as f32 >= 0.0 {
            if let Some(b) = fb.buffs.as_deref_mut() {
                bros::end_spent_melee(def.id, b);
            }
            if let Some(m) = melee
                && m.struck
            {
                m.timer = 0.0;
            }
        }
        if hit_y && player.vel.y > 0.0 && !flip_drives {
            // Head bonk on ceiling stops upward velocity and jump-hold boost immediately.
            let flips = fb.buffs.as_deref().is_some_and(|b| b.acrobatics.flipping);
            if player.vel.y > 100.0 && !flips {
                emit_tread(&mut fb.treads, Walker::Hero, Move::Bump, new_pos);
            }
            player.vel.y = 0.0;
            player.jump_hold = 0.0;
            if def.id == 38
                && let Some(b) = fb.buffs.as_deref_mut()
            {
                seth_brondle::hit_ceiling(b, player, input);
            }
        }

        let fall_speed = -player.vel.y;
        if player.vel.y <= 0.0 {
            let mut best_top =
                land_on_one_way_platforms(plats, prev_pos, new_pos, TERRAIN_HALF.x, drop_through);
            if let Some(ltop) =
                grid.land_on_ladder_top(prev_pos, new_pos, TERRAIN_HALF.x, drop_through)
            {
                best_top = Some(best_top.map_or(ltop, |b| b.max(ltop)));
            }
            if let Some(top) = best_top {
                new_pos.y = top;
                player.vel.y = 0.0;
            }
        }

        let on_solid = standing_on_solid(grid, new_pos, TERRAIN_HALF.x);
        let on_plat = standing_on_one_way_platform(plats, new_pos, TERRAIN_HALF.x, drop_through)
            .is_some()
            || grid.standing_on_ladder_top(new_pos, TERRAIN_HALF.x, drop_through);
        let skims = fb.buffs.as_deref().is_some_and(bro_lee::skims_floor);
        let grounded = (on_solid || on_plat) && player.vel.y <= 0.0 && !skims;
        if grounded {
            player.vel.y = 0.0;
            player.jump_hold = 0.0;
        }
        // `TestVanDammeAnim.Land`.
        if grounded && !player.grounded {
            if fall_speed > LAND_DUST_MIN_FALL {
                emit_vfx(
                    &mut fb.vfx,
                    puff_dust(DustKind::Land, new_pos, player.vel.x, player.facing, false),
                );
            }
            if fall_speed > HARD_LANDING {
                let landing = VfxEvent::HardLanding {
                    feet: new_pos,
                    who: Walker::Hero,
                };
                emit_vfx(&mut fb.vfx, landing);
            }
            if fall_speed > LOUD_LANDING {
                let landing = Whisper::Around {
                    at: new_pos,
                    reach: Vec2::new(24.0, 16.0),
                };
                emit_whisper(&mut fb.whispers, landing);
            }
            if input.move_x != 0.0 {
                emit_vfx(&mut fb.vfx, foot_dust(new_pos + Vec2::Y, Vec2::Y, false));
            }
            if let Some(b) = fb.buffs.as_deref_mut() {
                b.acrobatics.landed_ago = 0.0;
                let dashing = b.sprint.active;
                if input.move_x != 0.0 && b.sprint.land() {
                    if !dashing {
                        emit_sfx(&mut fb.sfx, Sfx::BroDash);
                    }
                    emit_vfx(&mut fb.vfx, dash_dust(new_pos, player.vel.x, player.facing));
                }
                let hard = fall_speed > ROLL_MIN_FALL && input.move_x != 0.0;
                b.acrobatics.stop_roll();
                // Desperabro (40) slides on frames of his own.
                if (def.roll_on_land && hard && def.id != 40 && b.rider.mook.is_none())
                    || (def.id == 22 && input.move_y < 0.0)
                {
                    b.acrobatics.start_roll();
                }
            }
        }
        player.grounded = grounded;
        if grounded {
            player.wall_dir = 0;
            if def.id == 9
                && let Some(b) = fb.buffs.as_deref_mut()
            {
                b.snake_glider_active = false;
            }
        }
    }

    // Clamp horizontally within level bounds so the player can never leave the map.
    let world_w = grid.world_size().x;
    new_pos.x = new_pos
        .x
        .clamp(grid.left_edge() + TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);

    chute.check(player, input.move_y < 0.0, life);
    if let Some(b) = fb.buffs.as_deref_mut() {
        if player.grounded || player.on_ladder {
            b.acrobatics.flipping = false;
        }
        if !player.grounded || player.on_ladder {
            b.acrobatics.stop_roll();
        }
        // `Brominator.BecomeExhausted` is empty.
        if !stats.locked && b.sprint.tire(player.grounded, def.id == 10, t) {
            let chest = if player.ducking { 8.0 } else { 10.0 };
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::Sweat {
                    pos: new_pos + Vec2::new(0.0, chest),
                    vel: player.vel,
                },
            );
        }
    }

    MovementOutcome {
        new_pos,
        world_w,
        wall_climbing,
        touched_wall,
        climb_input,
        brade_dashing,
        anderbro_airdash,
    }
}
