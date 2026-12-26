//! **Brocketeer (`id = 27`)** — exact 1-to-1 parity module for The Brocketeer's
//! jetpack hover (`BlastOff` + sinusoidal thrust), downward air-dash dive bomb
//! (`Rise` -> `Dive` -> `MakeDashBlast` + stamp pose), and `JetpackPunch` melee.
//! Primary firing (`BulletRambro`, `fireRate = 0.27`) uses the generic path in
//! `update.rs`.
//!
//! Sources:
//! - `TheBrocketeer.cs:1-595`:
//!   - `WallDrag` setter (`:62-75`): clears `hoverTime = 0` on wall drag
//!   - `Update` (`:97-115`): runs `RunJetpack` when `buttonJump && (airdashTime <= 0 || suspendedAirdashDelay > 0)`; ticks `stampDelay -= t`
//!   - `BlastOff` (`:135-144`): `CreateBlastOffFlames`, `hoverSinCounter = 20`, `yI += 100`, `hoverTime = 2.2`, `jetPackFlameCounter = 0`
//!   - `RunJetpack` (`:146-247`): `hoverTime -= t`; `hoverSinCounter` falls by `12/s` when `Y > groundHeight + 1 && yI < 70`; `jetPackCounter` ticks `0.04 s` at rate `0.4 + 0.3 (>1s) + 0.3 (>0.5s) + 0.2 (>0s)`; `RotateTowards` `0.133 rad` toward `(0, -370)` / `(±160, -330)`; lift `-dir.y * (0.09 + 0.08*sin(hoverSin))` (`yI < 30`), `0.05` (`< 80`), `0.016` (else), `+0.03` in first `0.5 s`; `xIBlast -= dir.x * 0.016`; sputtering flame cadence (`0.0225 s` / `0.066 s`)
//!   - `Land` (`:261-284`): dive floor impact (`MakeDashBlast(X, groundHeight + 9, true)`, snap `Y` if within `24 px`, `stampDelay = 0.6`, `frame = -3`, `SetInvulnerable(0.33)`, zero velocities); normal landing clears `hoverTime = 0`
//!   - `Jump` (`:286-306`): ground jump runs `BlastOff`; wall jump only sets `hoverTime = 2.2`; seeds `currentJetpackDirection` from held side key
//!   - `PressSpecial` (`:313-345`): ammo `-1`, ignored while diving; grounded sets `yI = 300` + `BlastOff` after `AirDashDown`
//!   - `AirDashDown` (`:367-388`) + `TestVanDammeAnim.AirDashDown` (`TestVanDammeAnim.cs:5868-5878`): `yI = jumpForce * 0.8`, `xI = 0`, `suspendedAirdashDelay = 0.45`
//!   - `RunDownwardDash` (`:390-444`) + `StartDownwardChargeOfDownwardDash` (`:451-477`): `Rise` lasts `0.45 s` or `yI <= -50`; `Dive` accelerates `yI` by `-1500*t + clamp(yI,-1000,18)*20*t` clamped to `1.25 * maxFallSpeed`, `xI = |yI| * dir`, near-floor invulnerability `0.35 s` when `yI < -100 && Y < groundHeight + 30`
//!   - `RunAirDashDamage` (`:481-490`): `2` damage radius `9` every `0.025 s`, force `(0.3*vx, 150..220)`
//!   - `RunAirDashTrail` (`:492-500`): fader trail every `0.03334 s` (`airdashFadeRate`)
//!   - `HitRightWall` / `HitLeftWall` (`:502-540`): `MakeDashBlast(X ± 7, Y + 5, true)`, `xIBlast = ∓100`, `yI += 50`
//!   - `MakeDashBlast` (`:542-559`): `25` damage in `(80, 30)` force `(300, 380)`, `DamageGround(15, 36)`, `WhiteFlashPop`, `Shake(0.9)`, `GroundWave(80)`, `PlaySpecial2Sound`
//!   - `AnimateIdle` (`:562-571`): stamp pose `(6 + clamp(FL, 0, 3), 7)` at `0.09 s` for `0.6 s`, gun hidden
//! - `TestVanDammeAnim.cs:3766-3775` (`AnimateAirdashDown`): dive cells `(3 + FL % 3, 7)`, gun hidden
//! - `BroBase.cs:870-1152` (`StartPunch`, `AnimatePunch`, `RunJetPackPunchMovement`, `PerformPunchAttack`): `JetpackPunch` damage `10`, force `(600, 250)`, terrain damage `10`, active FL3..=5, forward push `200*dir` at FL2..=4, shake `0.3`, hit recoil `yI += 80` and `xIBlast = -90*dir`
//! - `BroBase.cs:1273-1297, 1632-1643` (`CreateJetpackFlames*`, `CreateBlastOffFlames`: `LIFTOFF_WALL_SMALL` + `3` fire damage in `(14, 10)`)
//! - `TheBrocketeer` prefab (`hoverDuration = 2.2`, `hoverSinStart = 20`, `hoverSinSpeed = 12`, `defaultHoverForce = 0.09`, `hoverSinForce = 0.08`, `jetpackDownDirection = (0, -370)`, `jetpackSideDirection = (160, -330)`, `airdashFadeRate = 0.03334`, `downSlamInvulnerabilityTime = 0.33`, `fireRate = 0.27`, `meleeType = 15` (`JetpackPunch`), `originalSpecialAmmo = 8`)
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`TheBrocketeer.cs:554`, no wildlife entities).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::frame_rect;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, BradeAfterimage, Player, SPRITE_OFFSET_Y, TERRAIN_HALF,
    WALL_JUMP_X, WALL_JUMP_Y, Z_PLAYER,
};
use super::flame_wall::{LIFTOFF_WALL_SMALL, WallDir, spawn_flame_wall};
use super::ground_wave::{WaveKind, spawn_ground_wave};
use super::punch::{self, PunchParams};
use super::{BodyLook, BroCtx, GunLook, Motion, damage_ground_range, spawn_strike};

/// `TheBrocketeer` prefab `hoverDuration = 2.2`.
pub const HOVER_DURATION: f32 = 2.2;
/// `TheBrocketeer` prefab `hoverSinStart = 20.0`.
const HOVER_SIN_START: f32 = 20.0;
/// `TheBrocketeer` prefab `hoverSinSpeed = 12.0`.
const HOVER_SIN_SPEED: f32 = 12.0;
/// `TheBrocketeer` prefab `defaultHoverForce = 0.09`.
const DEFAULT_HOVER_FORCE: f32 = 0.09;
/// `TheBrocketeer` prefab `hoverSinForce = 0.08`.
const HOVER_SIN_FORCE: f32 = 0.08;
/// `TheBrocketeer` prefab `jetpackDownDirection = (0, -370)`.
const JETPACK_DOWN_DIR: Vec2 = Vec2::new(0.0, -370.0);
/// `TheBrocketeer` prefab `jetpackSideDirection = (160, -330)`.
const JETPACK_SIDE_DIR: Vec2 = Vec2::new(160.0, -330.0);
/// `TheBrocketeer.cs:27` `jetPackRate = 0.04f`.
const JETPACK_RATE: f32 = 0.04;
/// `TheBrocketeer.cs:167-175` `Vector3.RotateTowards(..., 0.133f, 45f)`.
const JETPACK_TURN_RAD: f32 = 0.133;
const JETPACK_TURN_MAG: f32 = 45.0;
/// `TheBrocketeer.cs:139` `BlastOff`: `yI += 100f`.
const BLASTOFF_VY_BONUS: f32 = 100.0;
/// `TheBrocketeer.cs:376` `AirDashDown`: `suspendedAirdashDelay = 0.45f`.
const SUSPENDED_AIRDASH_DELAY: f32 = 0.45;
/// `TheBrocketeer.cs:324, 330` grounded special launch velocity.
const GROUND_SPECIAL_VY: f32 = 300.0;
/// `TheBrocketeer.cs:392, 421` dive vertical acceleration & terminal velocity factor.
const DIVE_GRAVITY: f32 = 1500.0;
const DIVE_MAX_FALL_MULT: f32 = 1.25;
/// `TheBrocketeer.cs:486-487` dive crush hitbox cadence, radius, and damage.
const DIVE_DAMAGE_INTERVAL: f32 = 0.025;
const DIVE_DAMAGE: i32 = 2;
const DIVE_DAMAGE_RADIUS: f32 = 9.0;
/// `TheBrocketeer` prefab `airdashFadeRate = 0.03334`.
const AIRDASH_FADE_RATE: f32 = 0.03334;
/// `TheBrocketeer.cs:441` near-floor dive invulnerability.
const NEAR_FLOOR_INVULN: f32 = 0.35;
/// `TheBrocketeer` prefab `downSlamInvulnerabilityTime = 0.33`.
const DOWN_SLAM_INVULN: f32 = 0.33;
/// `TheBrocketeer.cs:544-551` `MakeDashBlast` constants.
const BLAST_UNIT_DAMAGE: i32 = 25;
const BLAST_UNIT_HALF: Vec2 = Vec2::new(80.0, 30.0);
const BLAST_UNIT_FORCE: Vec2 = Vec2::new(300.0, 380.0);
const BLAST_GROUND_DAMAGE: i32 = 15;
const BLAST_GROUND_RADIUS: f32 = 36.0;
const BLAST_SHAKE: f32 = 0.9;
const BLAST_WAVE_RANGE: f32 = 80.0;
/// `TheBrocketeer.cs:507-508, 526-527` wall-impact recoil.
const WALL_PUSH_BACK: f32 = 100.0;
const WALL_VY_BONUS: f32 = 50.0;
/// `TheBrocketeer.cs:270, 565` ground-slam stamp pose.
const STAMP_DURATION: f32 = 0.6;
const STAMP_FRAME_RATE: f32 = 0.09;

/// `BroBase.cs:972-1152` `MeleeType.JetpackPunch` parameters (`damage = 10`,
/// `force = (600, 250)`, `jetpack = true`).
pub const JETPACK_PUNCH: PunchParams = PunchParams {
    damage: 10,
    force: Vec2::new(600.0, 250.0),
    jetpack: true,
};

/// Active phase of Brocketeer's downward dive-bomb special (`TheBrocketeer.cs:367-477`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DivePhase {
    #[default]
    None,
    Rise,
    Dive,
}

/// Per-bro runtime state for Brocketeer (`id = 27`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrocketeerState {
    pub hover_time: f32,
    pub hover_sin: f32,
    pub thrust_dir: Vec2,
    pub thrust_tick: f32,
    pub flame_tick: f32,
    pub dive: DivePhase,
    pub suspended: f32,
    pub dive_tick: f32,
    pub trail_tick: f32,
    pub stamp_time: f32,
    pub stamp_frame: i32,
    pub stamp_counter: f32,
    pub flame_count: u32,
    pub dive_dir: f32,
    pub x_blast: f32,
    pub applied_x_blast: f32,
    pub was_grounded: bool,
    pub was_coyote: bool,
    pub had_jump_buf: bool,
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0x4252_4F4B;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

/// Unity `Vector3.RotateTowards` in 2D (`TheBrocketeer.cs:167-175`).
fn rotate_towards(current: Vec2, target: Vec2, max_rad: f32, max_mag_delta: f32) -> Vec2 {
    let cur_mag = current.length();
    let tgt_mag = target.length();
    if cur_mag < 1e-5 || tgt_mag < 1e-5 {
        return target;
    }
    let cur_n = current / cur_mag;
    let tgt_n = target / tgt_mag;
    let angle = cur_n.angle_to(tgt_n);
    let step = angle.clamp(-max_rad, max_rad);
    let rot_n = Vec2::from_angle(step).rotate(cur_n);
    let new_mag = cur_mag + (tgt_mag - cur_mag).clamp(-max_mag_delta, max_mag_delta);
    rot_n * new_mag
}

/// Finds the nearest solid block top at or below `pos` (`Map.GetGroundHeight`).
fn ground_height_below(grid: &TerrainGrid, pos: Vec2) -> Option<f32> {
    if grid.width == 0 || grid.height == 0 {
        return None;
    }
    let col = ((pos.x + TILE * 0.5) / TILE).floor() as i32;
    if col < 0 || col >= grid.width as i32 {
        return None;
    }
    let start_row = (((pos.y + 4.0) / TILE).floor() as i32).min(grid.height as i32 - 1);
    for row in (0..=start_row).rev() {
        if grid.is_solid(col, row) {
            return Some(row as f32 * TILE + TILE * 0.5);
        }
    }
    None
}

fn emit_jetpack_flames(vfx: &mut Option<ResMut<Messages<VfxEvent>>>, pos: Vec2, facing: f32) {
    // `BroBase.CreateJetpackFlames` (`BroBase.cs:1273-1277`): twin nozzles behind back.
    let base = pos + Vec2::new(-facing * 3.0, 7.0);
    emit_vfx(
        vfx,
        VfxEvent::FlamePuff {
            pos: base + Vec2::new(-2.5, 0.0),
        },
    );
    emit_vfx(
        vfx,
        VfxEvent::RocketSmoke {
            pos: base + Vec2::new(2.5, -2.0),
        },
    );
}

fn emit_jetpack_dash_flames(vfx: &mut Option<ResMut<Messages<VfxEvent>>>, pos: Vec2, facing: f32) {
    // `BroBase.CreateJetpackFlamesDash` (`BroBase.cs:1285-1297`): trailing plumes.
    let base = pos + Vec2::new(-facing * 4.0, 12.0);
    emit_vfx(
        vfx,
        VfxEvent::FlamePuff {
            pos: base + Vec2::new(2.5 * facing, 3.0),
        },
    );
    emit_vfx(
        vfx,
        VfxEvent::RocketSmoke {
            pos: base + Vec2::new(-2.5 * facing, -2.0),
        },
    );
}

/// `TheBrocketeer.BlastOff` (`TheBrocketeer.cs:135-144`) +
/// `BroBase.CreateBlastOffFlames` (`BroBase.cs:1632-1643`).
fn blast_off(ctx: &mut BroCtx, st: &mut BrocketeerState) {
    let dir = ctx.player.facing;
    spawn_flame_wall(
        ctx.commands,
        &LIFTOFF_WALL_SMALL,
        Vec2::new(ctx.pos.x - dir * 5.0, ctx.pos.y + 9.0),
        WallDir::Any,
    );
    spawn_strike(
        ctx.commands,
        "brocketeer_blastoff",
        Vec2::new(ctx.pos.x, ctx.pos.y + 5.0),
        Vec2::new(14.0, 10.0),
        3,
        16,
        Vec2::new(0.0, 50.0),
    );
    st.hover_sin = HOVER_SIN_START;
    ctx.player.vel.y += BLASTOFF_VY_BONUS;
    st.hover_time = HOVER_DURATION;
    st.flame_tick = 0.0;
    st.flame_count = 0;
    if st.thrust_dir == Vec2::ZERO {
        st.thrust_dir = JETPACK_DOWN_DIR;
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
}

/// `TheBrocketeer.RunJetpack` (`TheBrocketeer.cs:146-247`).
fn run_jetpack(ctx: &mut BroCtx, st: &mut BrocketeerState) {
    let t = ctx.t;
    st.hover_time = (st.hover_time - t).max(0.0);
    if st.hover_time <= 0.0 {
        return;
    }
    let ground_y = ground_height_below(ctx.grid, ctx.pos).unwrap_or(-1000.0);
    if ctx.pos.y > ground_y + 1.0 && ctx.player.vel.y < 70.0 {
        st.hover_sin = (st.hover_sin - t * HOVER_SIN_SPEED).clamp(0.0, 50.0);
    }

    let rate_mult = 0.4
        + if st.hover_time > 1.0 { 0.3 } else { 0.0 }
        + if st.hover_time > 0.5 { 0.3 } else { 0.0 }
        + if st.hover_time > 0.0 { 0.2 } else { 0.0 };
    st.thrust_tick += t * rate_mult;

    let left = ctx.input.move_x < -0.1;
    let right = ctx.input.move_x > 0.1;

    if st.thrust_tick > JETPACK_RATE {
        st.thrust_tick -= JETPACK_RATE;
        if st.thrust_dir == Vec2::ZERO {
            st.thrust_dir = JETPACK_DOWN_DIR;
        }
        let target = if left {
            JETPACK_SIDE_DIR
        } else if right {
            Vec2::new(-JETPACK_SIDE_DIR.x, JETPACK_SIDE_DIR.y)
        } else {
            JETPACK_DOWN_DIR
        };
        st.thrust_dir = rotate_towards(st.thrust_dir, target, JETPACK_TURN_RAD, JETPACK_TURN_MAG);

        if ctx.player.vel.y < 30.0 {
            ctx.player.vel.y -=
                st.thrust_dir.y * (DEFAULT_HOVER_FORCE + HOVER_SIN_FORCE * st.hover_sin.sin());
        } else if ctx.player.vel.y < 80.0 {
            ctx.player.vel.y -= st.thrust_dir.y * 0.05;
        } else {
            ctx.player.vel.y -= st.thrust_dir.y * 0.016;
        }
        if st.hover_time > HOVER_DURATION - 0.5 {
            ctx.player.vel.y -= st.thrust_dir.y * 0.03;
        }
        if (st.thrust_dir.x < 0.0 && right) || (st.thrust_dir.x > 0.0 && left) || (!right && !left)
        {
            st.x_blast = (st.x_blast - st.thrust_dir.x * 0.016).clamp(-200.0, 200.0);
        }
    }

    st.flame_tick += t;
    if st.flame_tick > 0.0225 {
        if st.hover_time > 1.7 {
            st.flame_tick -= 0.0225;
        } else if st.hover_time > 0.8 {
            st.flame_count += 1;
            st.flame_tick -= if st.flame_count % 8 < 6 {
                0.0225
            } else {
                0.066
            };
        } else if st.hover_time > 0.4 {
            st.flame_count += 1;
            st.flame_tick -= if st.flame_count % 6 < 4 {
                0.0225
            } else {
                0.066
            };
        } else {
            st.flame_count += 1;
            st.flame_tick -= if st.flame_count % 4 < 2 {
                0.0225
            } else {
                0.066
            };
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
        if st.hover_time > 1.5 || ctx.pos.y > ground_y + 16.0 {
            emit_jetpack_flames(&mut ctx.fb.vfx, ctx.pos, ctx.player.facing);
        }
    }
}

/// `TheBrocketeer.StartDownwardChargeOfDownwardDash` (`TheBrocketeer.cs:451-477`).
fn start_downward_charge(ctx: &mut BroCtx, st: &mut BrocketeerState) {
    ctx.player.vel.y = -50.0;
    st.suspended = 0.0;
    st.dive = DivePhase::Dive;
    st.dive_dir = if ctx.player.facing >= 0.0 { 1.0 } else { -1.0 };
    ctx.player.vel.x = ctx.player.vel.y.abs() * st.dive_dir;
    emit_sfx(&mut ctx.fb.sfx, Sfx::Rocket);
    emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::WhitePop {
            pos: ctx.pos + Vec2::new(0.0, 8.0),
        },
    );
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::RocketSmoke {
            pos: ctx.pos + Vec2::new(0.0, 8.0),
        },
    );
}

/// `TheBrocketeer.MakeDashBlast` (`TheBrocketeer.cs:542-559`).
fn make_dash_blast(ctx: &mut BroCtx, point: Vec2, dir: f32) {
    spawn_strike(
        ctx.commands,
        "brocketeer_blast",
        point,
        BLAST_UNIT_HALF,
        BLAST_UNIT_DAMAGE,
        32,
        Vec2::new(BLAST_UNIT_FORCE.x * dir, BLAST_UNIT_FORCE.y),
    );
    damage_ground_range(
        ctx.commands,
        ctx.grid,
        ctx.fb,
        point,
        BLAST_GROUND_RADIUS,
        BLAST_GROUND_DAMAGE,
    );
    emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: point });
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::Explosion {
            pos: point,
            radius: BLAST_GROUND_RADIUS,
        },
    );
    if let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(BLAST_SHAKE);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);
    spawn_ground_wave(
        ctx.commands,
        WaveKind::Poof,
        Vec2::new(point.x, point.y + 1.0),
        BLAST_WAVE_RANGE,
        true,
        true,
    );
}

/// Disables wall climbing/dragging while Brocketeer is executing a dive bomb so
/// hitting a wall triggers `HitRightWall` / `HitLeftWall` -> `MakeDashBlast`.
pub(crate) fn can_wall_climb(b: &ActiveSpecialBuffs) -> bool {
    b.brocketeer.dive == DivePhase::None
}

/// Per-frame passive update: consumes jetpack punch hit recoil before movement,
/// strips prior-frame `xIBlast` before horizontal acceleration, snapshots jump
/// edge flags, and ticks the ground-slam stamp pose (`TheBrocketeer.cs:97-115, 562-571`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if ctx.fb.buffs.as_deref().is_some_and(|b| b.punch.active) {
        punch::consume_punch_hit(ctx, &JETPACK_PUNCH);
    }
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    let st = &mut b.brocketeer;

    // Strip the `x_blast` contribution added during the previous frame's
    // `run_movement` so `update.rs` horizontal input runs on pure `xI`.
    if st.applied_x_blast.abs() > 0.0 {
        if ctx.player.vel.x.abs() < 1e-3 {
            // `move_and_collide` hit a wall and zeroed `vel.x`.
            st.x_blast = 0.0;
        } else {
            ctx.player.vel.x -= st.applied_x_blast;
        }
        st.applied_x_blast = 0.0;
    }

    st.was_grounded = ctx.player.grounded;
    st.was_coyote = ctx.player.coyote > 0.0;
    st.had_jump_buf = ctx.player.jump_buffer > 0.0 || ctx.input.jump_just_pressed;

    if st.stamp_time > 0.0 {
        st.stamp_time = (st.stamp_time - ctx.t).max(0.0);
        if ctx.player.grounded && ctx.player.vel.x.abs() <= 5.0 {
            st.stamp_counter += ctx.t;
            while st.stamp_counter >= STAMP_FRAME_RATE {
                st.stamp_counter -= STAMP_FRAME_RATE;
                st.stamp_frame += 1;
            }
            if st.stamp_frame >= 7 {
                st.stamp_time = 0.0;
            }
        }
    }
}

/// Applies Brocketeer's ground/wall jump hooks (`BlastOff` vs wall-jump hover
/// refill), `RunJetpack` hover thrust, `RunDownwardDash` rise/dive kinematics,
/// and `JetpackPunch` movement (`TheBrocketeer.cs:62-247, 286-306, 390-500`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    if ctx.fb.buffs.as_deref().is_some_and(|b| b.punch.active) {
        punch::punch_movement(ctx, run_speed);
        return Motion::default();
    }

    let left = ctx.input.move_x < -0.1;
    let right = ctx.input.move_x > 0.1;

    let mut st = match ctx.fb.buffs.as_deref() {
        Some(b) => b.brocketeer.clone(),
        None => return Motion::default(),
    };

    // Detect ground/coyote jump vs wall jump performed by `update.rs:786-808`.
    let did_ground_jump = (st.was_grounded || st.was_coyote)
        && !ctx.player.grounded
        && ctx.player.jump_buffer == 0.0
        && st.had_jump_buf
        && (ctx.player.vel.y - ctx.def.jump_force).abs() < 1.0;
    let did_wall_jump = !(st.was_grounded || st.was_coyote)
        && !ctx.player.grounded
        && ctx.player.wall_dir == 0
        && ctx.player.jump_buffer == 0.0
        && st.had_jump_buf
        && (ctx.player.vel.y - WALL_JUMP_Y).abs() < 1.0
        && (ctx.player.vel.x.abs() - WALL_JUMP_X).abs() < 1.0;

    if did_ground_jump {
        st.stamp_time = 0.0;
        blast_off(ctx, &mut st);
        if left {
            st.thrust_dir = JETPACK_SIDE_DIR;
        } else if right {
            st.thrust_dir = Vec2::new(-JETPACK_SIDE_DIR.x, JETPACK_SIDE_DIR.y);
        }
    } else if did_wall_jump {
        st.hover_time = HOVER_DURATION;
        if left {
            st.thrust_dir = JETPACK_SIDE_DIR;
        } else if right {
            st.thrust_dir = Vec2::new(-JETPACK_SIDE_DIR.x, JETPACK_SIDE_DIR.y);
        } else if st.thrust_dir == Vec2::ZERO {
            st.thrust_dir = JETPACK_DOWN_DIR;
        }
    }

    // `TheBrocketeer.WallDrag` setter (`TheBrocketeer.cs:71-74`).
    if ctx.player.wall_dir != 0 {
        st.hover_time = 0.0;
    }

    let motion = if st.dive != DivePhase::None {
        // `TheBrocketeer.Update` (`:102`): jetpack hover can still fire during Rise.
        if ctx.input.jump_held && st.dive == DivePhase::Rise {
            run_jetpack(ctx, &mut st);
        }

        let t = ctx.t;
        let max_fall_dive = ctx.def.max_fall_speed * DIVE_MAX_FALL_MULT;

        if st.dive == DivePhase::Rise {
            let vy = ctx.player.vel.y;
            ctx.player.vel.y = (vy - DIVE_GRAVITY * t + vy.clamp(-1000.0, 18.0) * 20.0 * t)
                .clamp(max_fall_dive, 350.0);
            ctx.player.vel.x = 0.0;
            if !ctx.input.jump_held {
                st.flame_tick += t;
                if st.flame_tick > 0.0225 {
                    st.flame_tick -= 0.02;
                    emit_jetpack_flames(&mut ctx.fb.vfx, ctx.pos, ctx.player.facing);
                }
            }
            if ctx.player.vel.y <= -50.0 {
                start_downward_charge(ctx, &mut st);
            } else if st.suspended > 0.0 {
                st.suspended -= t;
                if st.suspended <= 0.0 {
                    start_downward_charge(ctx, &mut st);
                }
            }
        } else {
            let vy = ctx.player.vel.y;
            ctx.player.vel.y = (vy - DIVE_GRAVITY * t + vy.clamp(-1000.0, 18.0) * 20.0 * t)
                .clamp(max_fall_dive, 300.0);
            ctx.player.vel.x = ctx.player.vel.y.abs() * st.dive_dir;
            ctx.player.facing = st.dive_dir;

            st.flame_tick += t;
            if st.flame_tick > 0.0225 {
                st.flame_tick -= 0.025;
                emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
                emit_jetpack_dash_flames(&mut ctx.fb.vfx, ctx.pos, ctx.player.facing);
            }

            st.trail_tick += t;
            if st.trail_tick >= AIRDASH_FADE_RATE {
                st.trail_tick -= AIRDASH_FADE_RATE;
                let col = 3 + (ctx.player.frame.max(0) % 3) as usize;
                ctx.commands.spawn((
                    BradeAfterimage {
                        timer: 0.14,
                        max_time: 0.14,
                    },
                    Sprite {
                        image: ctx.sprites.body.clone(),
                        rect: Some(frame_rect(col, 7)),
                        custom_size: Some(Vec2::splat(BODY_SIZE)),
                        color: Color::srgba(1.0, 0.92, 0.80, 0.45),
                        flip_x: ctx.player.facing < 0.0,
                        ..default()
                    },
                    Transform::from_xyz(ctx.pos.x, ctx.pos.y + SPRITE_OFFSET_Y, Z_PLAYER - 0.5),
                ));
            }
        }

        // `TheBrocketeer.RunAirDashDamage` (`:481-490`): 2 damage radius 9 every 0.025 s.
        st.dive_tick += t;
        if st.dive_tick > 0.0 {
            st.dive_tick -= DIVE_DAMAGE_INTERVAL;
            let fy = 150.0 + next_unit(ctx.rng) * 70.0;
            spawn_strike(
                ctx.commands,
                "brocketeer_dive",
                ctx.pos + Vec2::new(0.0, 8.0),
                Vec2::splat(DIVE_DAMAGE_RADIUS),
                DIVE_DAMAGE,
                16,
                Vec2::new(ctx.player.vel.x * 0.3, fy),
            );
        }

        // `TheBrocketeer.cs:439-442`: 0.35 s invulnerability near the floor.
        if ctx.player.vel.y < -100.0
            && let Some(gy) = ground_height_below(ctx.grid, ctx.pos)
            && ctx.pos.y < gy + 30.0
            && let Some(l) = ctx.life.as_deref_mut()
        {
            l.invuln = l.invuln.max(NEAR_FLOOR_INVULN);
        }

        Motion {
            gravity: 0.0,
            max_fall: DIVE_MAX_FALL_MULT,
        }
    } else {
        if ctx.input.jump_held
            && !ctx.player.grounded
            && ctx.player.wall_dir == 0
            && !ctx.player.on_ladder
        {
            run_jetpack(ctx, &mut st);
        }
        if ctx.player.grounded {
            st.x_blast = 0.0;
        } else {
            st.x_blast *= (1.0 - ctx.t * 4.0).max(0.0);
            if st.x_blast.abs() < 0.5 {
                st.x_blast = 0.0;
            }
        }
        if st.x_blast.abs() > 0.0 {
            ctx.player.vel.x += st.x_blast;
            st.applied_x_blast = st.x_blast;
        }
        Motion::default()
    };

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brocketeer = st;
    }
    motion
}

/// Blocks primary fire during dive-bomb or `JetpackPunch`; otherwise returns
/// `false` so the generic `BulletRambro` (`fireRate = 0.27`) path runs.
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let blocked = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.brocketeer.dive != DivePhase::None || b.punch.active);
    if blocked {
        return true;
    }
    if ctx.input.fire_held
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
    {
        b.brocketeer.stamp_time = 0.0;
    }
    false
}

/// Resolves post-collision dive impacts on floor/wall (`Land`, `HitRightWall`,
/// `HitLeftWall`) and starts the downward dive-bomb special (`PressSpecial`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let mut st = match ctx.fb.buffs.as_deref() {
        Some(b) => b.brocketeer.clone(),
        None => return true,
    };

    // 1) Post-collision landing / wall impact resolution.
    if st.dive != DivePhase::None && ctx.player.grounded {
        // `TheBrocketeer.Land` (`TheBrocketeer.cs:261-284`).
        let pre_gy = ground_height_below(ctx.grid, ctx.pos).unwrap_or(ctx.pos.y);
        let dir = if st.dive_dir != 0.0 {
            st.dive_dir
        } else {
            ctx.player.facing
        };
        make_dash_blast(ctx, Vec2::new(ctx.pos.x, pre_gy + 9.0), dir);
        if let Some(post_gy) = ground_height_below(ctx.grid, ctx.pos)
            && (post_gy - ctx.pos.y).abs() < 24.0
        {
            ctx.pos.y = post_gy;
        }
        if let Some(l) = ctx.life.as_deref_mut() {
            l.invuln = l.invuln.max(DOWN_SLAM_INVULN);
        }
        st.stamp_time = STAMP_DURATION;
        st.stamp_frame = -3;
        st.stamp_counter = 0.0;
        st.dive = DivePhase::None;
        st.suspended = 0.0;
        st.hover_time = 0.0;
        st.flame_tick = 0.0;
        st.x_blast = 0.0;
        st.applied_x_blast = 0.0;
        ctx.player.vel = Vec2::ZERO;
    } else if st.dive == DivePhase::Dive
        && (ctx.player.vel.x.abs() < 1.0
            || ctx
                .grid
                .wall_touching(ctx.pos, TERRAIN_HALF, st.dive_dir as i32))
    {
        // `TheBrocketeer.HitRightWall` / `HitLeftWall` (`TheBrocketeer.cs:502-540`).
        let sign = if st.dive_dir >= 0.0 { 1.0 } else { -1.0 };
        make_dash_blast(ctx, ctx.pos + Vec2::new(7.0 * sign, 5.0), sign);
        st.x_blast = -WALL_PUSH_BACK * sign;
        st.applied_x_blast = st.x_blast;
        ctx.player.vel.x = st.x_blast;
        ctx.player.vel.y += WALL_VY_BONUS;
        st.dive = DivePhase::None;
        st.suspended = 0.0;
    } else if st.dive == DivePhase::None && ctx.player.grounded {
        // Normal landing clears hover fuel (`TheBrocketeer.cs:280-283`).
        st.hover_time = 0.0;
        st.flame_tick = 0.0;
        st.x_blast = 0.0;
        st.applied_x_blast = 0.0;
    }

    // 2) `TheBrocketeer.PressSpecial` (`TheBrocketeer.cs:313-345`).
    if ctx.player.using_special {
        ctx.player.using_special = false;
        if st.dive == DivePhase::None && ctx.player.special_ammo > 0 {
            ctx.player.special_ammo -= 1;
            let on_ground = ctx.player.grounded;
            st.dive = DivePhase::Rise;
            st.dive_dir = if ctx.player.facing >= 0.0 { 1.0 } else { -1.0 };
            st.suspended = SUSPENDED_AIRDASH_DELAY;
            st.flame_tick = 0.0;
            st.dive_tick = 0.0;
            st.trail_tick = 0.0;
            st.stamp_time = 0.0;
            st.x_blast = 0.0;
            st.applied_x_blast = 0.0;
            ctx.player.jump_hold = 0.0;
            ctx.player.grounded = false;
            ctx.player.ducking = false;
            ctx.player.on_ladder = false;
            ctx.player.vel.x = 0.0;
            if on_ground {
                ctx.player.vel.y = GROUND_SPECIAL_VY;
                blast_off(ctx, &mut st);
            } else {
                ctx.player.vel.y = ctx.def.jump_force * 0.8;
                emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
            }
        }
    }

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brocketeer = st;
    }
    true
}

/// Starts Brocketeer's `JetpackPunch` melee (`BroBase.cs:870-1152`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    if ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.brocketeer.dive != DivePhase::None)
    {
        return true;
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brocketeer.stamp_time = 0.0;
    }
    punch::start_punch(ctx, &JETPACK_PUNCH);
    true
}

/// Steps Brocketeer's `JetpackPunch` melee, cancelling on wall drag.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    if ctx.player.wall_dir != 0
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.punch.active
    {
        punch::cancel_punch(b);
    }
    punch::tick_punch(ctx, &JETPACK_PUNCH);
}

/// Body sprite override: `JetpackPunch` (`row 8`, cols `25..=33`), downward
/// dive (`row 7`, cols `3..=5`), or landing stamp (`row 7`, cols `6..=9`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    if b.punch.active {
        return Some(BodyLook {
            sheet: None,
            cell: punch::punch_cell(b),
        });
    }
    if b.brocketeer.dive == DivePhase::Dive {
        return Some(BodyLook {
            sheet: None,
            cell: (3 + (player.frame.max(0) % 3) as usize, 7),
        });
    }
    if b.brocketeer.stamp_time > 0.0 && player.grounded && player.vel.x.abs() <= 5.0 {
        return Some(BodyLook {
            sheet: None,
            cell: (6 + b.brocketeer.stamp_frame.clamp(0, 3) as usize, 7),
        });
    }
    None
}

/// Gun sprite override: hidden during `JetpackPunch` (C5), downward dive,
/// landing stamp pose, special, ladder, and wall drag.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let stamping = b.brocketeer.stamp_time > 0.0 && player.grounded && player.vel.x.abs() <= 5.0;
    let hidden = b.punch.active
        || b.brocketeer.dive == DivePhase::Dive
        || stamping
        || player.using_special
        || player.on_ladder
        || player.wall_dir != 0;
    let cell = if player.gun_frame > 0 {
        (player.gun_frame.clamp(0, 15) as usize, 0)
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

/// Resets transient Brocketeer state on death.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brocketeer = BrocketeerState::default();
        punch::cancel_punch(b);
    }
}
