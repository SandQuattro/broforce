//! **Broden (`id = 30`)** — exact 1-to-1 parity module for Raiden's 4-shock
//! branching chain-lightning primary, horizontal lightning impale dash with
//! explosive finish and backflip spin, custom uppercut melee, and double-down
//! stealth teleport.
//!
//! Sources:
//! - `Broden.cs:56-60` (`WallDrag` setter clears `postDashSpinning`)
//! - `Broden.cs:73-93` (`RunFiring`: `electricShocks` 4-shock burst at
//!   `fireRate = 0.1 s`, `UseFire`)
//! - `Broden.cs:104-124` (`CalculateMovement`: grounded slow `xI *= 1 - 25*t`
//!   while `electricShocks >= 3`; `postDashSpinningUpTime` holds `yI = jumpForce`
//!   until ceiling bonk or expiry)
//! - `Broden.cs:126-216` (`RunMovement`, `UnimpaleAllImpaledUnits`,
//!   `ExplosiveEndToSpecialAttack`: `0.5 s` dash at `240 * dir`, locked `Y`,
//!   `0.3 s` invuln, deflect radius `16` at `(X + dir, Y + 6)`, `0.0333 s` tick
//!   with `DamageGround(3, 12)` -> sphere radius `6` (`MapController.cs:88`) at
//!   `(X + 4*dir, Y + 7)`, wall-stop after `0.2 s`, impale radius `8` at
//!   `(X + 12*dir, Y + 4)`, fader trail; end: `DamageGround(15, 24)` -> sphere
//!   radius `12` at `(X + 6*dir, Y + 7)` + `WhitePop` + `Shake(1.0)`, unimpale
//!   `5` (`+10` heavy) + `Shake(0.6)` + `special2Sounds`, `yI = jumpForce` for
//!   `0.11 s`, `xIBlast = -170 * dir`, `postDashSpinning = true`)
//! - `Broden.cs:219-341` (`ChangeFrame`: teleport cells `(FL, 12)` for `1..=12`
//!   then `(25 - FL, 12)` at `0.025 s`, at FL12 `teleportFrame += 5`, `yI = 160`,
//!   target nearest Mook within `(32, 32)` else `(90, 44)` at `24`/`14`/`8 px`
//!   behind it and flip facing, else free-cell fallback at `60/44/72` (`±16` y)
//!   and `88/28/12/6` using original `GetCollumn(X + dx)` without `dir`, ends
//!   at FL25; dash cell `(11, 8)`)
//! - `Broden.cs:344-426` (`StartFiring`, `PressSpecial`, `UseSpecial` `0.55 s`
//!   cooldown, `AddSpeedLeft`/`AddSpeedRight` blocked while `electricShocks >= 2`)
//! - `Broden.cs:433-465` (`UseFire` `gunFrame = 6` from `(X + 10*dir, Y + 6.5)`;
//!   `FireWeapon`: close `HitUnits` dmg `3` half `(20, 10)` at `(x + 9*dir, y + 4)`
//!   force `(25*dir, 25)`; nearest enemy within `lightningRange + 35 = 95` gets
//!   `ElectricZap` dmg `3` force `(50*dir, 25)` branching up to 2 levels within
//!   `chainLightningRange = 50` (`* 0.66` per hop, `ElectricZapLineElement.cs:62-70`);
//!   else 4 wall rays length `lightningRange + 12 = 72` for `8` dmg; else visual
//!   zap; destroys enemy bullets in half `(32, 12)`)
//! - `Broden.cs:478-589` (`Damage` dash immunity; `AnimateCustomMelee` /
//!   `PerformUpperCut`: cells `(22 + clamp(FL, 0, 9), 7)` at `0.033 s`, FL7 hold
//!   `-0.066 s`, FL5/FL6 strike radius `9` at `(X + 8*dir, Y + 16)` dmg `8`
//!   force `(vx + 80*dir, vy + 700)` + terrain dmg `10`, ends FL9; idle spark
//!   puffs; `Land` clears spin; `AnimateActualJumpingFrames` spin cells
//!   `(11 + 9 - FL % 10, 9)` at `0.025 s`)
//! - `Broden.cs:591-629` (`CheckInput` double-Down within `0.2 s`,
//!   `StartTeleporting`, `IsInStealthMode`)
//! - `Broden` prefab (`speed = 120`, `_jumpForce = 260`, `fireRate = 0.1`,
//!   `originalSpecialAmmo = 4`, `maxElectricShocks = 4`, `lightningRange = 60`,
//!   `chainLightningRange = 50`, `zapperXOffset = -12`, `zapperYOffset = -8`,
//!   `upperCutAnimationRow = 8` -> repo row `7`, `meleeType = 5`, `gunSprite`
//!   32×32 at local `(0, 0)`, `ZAPPER` reposition `0.03..0.033 s`)
//!
//! Out-of-scope original code not ported:
//! - `RunAvatarFiring` (`Broden.cs:95-102`, HUD manages avatar state)
//! - `OpenDoorsAndBreakWindows` / `Map.HurtWildLife` / `Map.DamageDoodads`
//!   (`Broden.cs:142, 173, 467-476`, no door/window/wildlife entities)
//! - `SetGunSprite` hanging/zipline branch (`Broden.cs:631-645`, no ziplines)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::{TerrainGrid, collides_solid_centered, sweep_hit_solid_cell};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::{apply_ground_friction, frame_rect};
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, BradeAfterimage, Player, PlayerLife, SPRITE_OFFSET_Y,
    TERRAIN_HALF, Z_PLAYER,
};
use super::electric_zap::{BRODEN_ZAP, spawn_zap};
use super::{
    BodyLook, BroCtx, GunLook, Motion, damage_ground, damage_single_cell, spawn_strike, strike_wall,
};

// Serialized `Broden` prefab + `Broden.cs` constants.
const MAX_ELECTRIC_SHOCKS: u8 = 4;
const SHOCK_FIRE_RATE: f32 = 0.1;
const LIGHTNING_RANGE: f32 = 60.0;
const CHAIN_LIGHTNING_RANGE: f32 = 50.0;
const ZAPPER_X_OFFSET: f32 = -12.0;
const ZAPPER_Y_OFFSET: f32 = -8.0;

const DASH_DURATION: f32 = 0.50;
const DASH_COOLDOWN: f32 = 0.55;
const DASH_SPEED: f32 = 240.0;
const DASH_TICK_STEP: f32 = 0.0333;
const DASH_WALL_STOP_AFTER: f32 = 0.20;
const DASH_INVULN: f32 = 0.30;
// `MapController.DamageGround` (`MapController.cs:88`) uses `range * 0.5f` as sphere radius.
const DASH_TICK_GROUND_RADIUS: f32 = 6.0; // range 12 * 0.5
const DASH_TICK_GROUND_DAMAGE: i32 = 3;
const DASH_IMPALE_RADIUS: f32 = 8.0;
const DASH_END_GROUND_RADIUS: f32 = 12.0; // range 24 * 0.5
const DASH_END_GROUND_DAMAGE: i32 = 15;
const DASH_UNIMPALE_DAMAGE: i32 = 5;
const DASH_UNIMPALE_HEAVY_BONUS: i32 = 10;
const SPIN_PUSH_SPEED: f32 = 170.0;
const SPIN_UP_TIME: f32 = 0.11;
const SPIN_FRAME_RATE: f32 = 0.025;

const UPPERCUT_FRAME_RATE: f32 = 0.033;
const UPPERCUT_HOLD_FL7: f32 = -0.066;
const UPPERCUT_DAMAGE: i32 = 8;
const UPPERCUT_TERRAIN_DAMAGE: i32 = 10;

const TELEPORT_DOUBLE_TAP_WINDOW: f32 = 0.20;
const TELEPORT_FRAME_RATE: f32 = 0.025;
const TELEPORT_POP_VY: f32 = 160.0;

/// Free-cell fallback probes (`Broden.cs:260-320`).
const TELEPORT_FALLBACK_PROBES: &[(f32, f32)] = &[
    (60.0, 0.0),
    (60.0, 16.0),
    (60.0, -16.0),
    (44.0, 0.0),
    (44.0, 16.0),
    (44.0, -16.0),
    (72.0, 0.0),
    (72.0, 16.0),
    (72.0, -16.0),
    (88.0, 0.0),
    (28.0, 0.0),
    (12.0, 0.0),
    (6.0, 0.0),
];

/// Per-bro runtime state for Broden (`id = 30`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrodenState {
    pub shocks: u8,
    pub shock_counter: f32,
    pub dash_time: f32,
    pub dash_tick: f32,
    pub dash_y: f32,
    pub dash_cooldown: f32,
    pub dash_target: Option<Entity>,
    pub spin_frame: Option<i32>,
    pub uppercut_frame: Option<i32>,
    pub uppercut_counter: f32,
    pub teleport_frame: Option<i32>,
    pub teleport_to: Vec2,
    pub last_down_press: f32,
    // Small helper fields for exact C# state transitions.
    pub has_electrified_unit: bool,
    pub dash_elapsed: f32,
    pub spin_counter: f32,
    pub spin_up_time: f32,
    pub uppercut_hit: bool,
    pub uppercut_played_sound: bool,
    pub uppercut_followup: bool,
    pub uppercut_last_try_frame: i32,
    pub teleport_counter: f32,
    pub was_down: bool,
    pub prev_vel_x: f32,
    pub prev_vel_y: f32,
    pub idle_spark_counter: f32,
    pub shock_bullet_clear: Option<Vec2>,
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xB40D_E430;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

fn next_seed(rng: &mut u32) -> u32 {
    if *rng == 0 {
        *rng = 0xB40D_E430;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*rng).max(1)
}

fn with_state<R>(ctx: &mut BroCtx, f: impl FnOnce(&mut BroCtx, &mut BrodenState) -> R) -> R {
    let mut st = ctx
        .fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.broden))
        .unwrap_or_default();
    let out = f(ctx, &mut st);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.broden = st;
    }
    out
}

fn get_col(x: f32) -> i32 {
    ((x + 8.0) / TILE).floor() as i32
}

fn get_row(y: f32) -> i32 {
    ((y + 8.0) / TILE).floor() as i32
}

fn is_solid_world(grid: &TerrainGrid, x: f32, y: f32) -> bool {
    let col = get_col(x);
    let row = get_row(y);
    if col < 0 || row < 0 || col >= grid.width as i32 || row >= grid.height as i32 {
        return true;
    }
    grid.is_solid(col, row)
}

fn is_cell_empty(grid: &TerrainGrid, col: i32, row: i32) -> bool {
    if col < 0 || row < 0 || col >= grid.width as i32 || row >= grid.height as i32 {
        return false;
    }
    !grid.is_solid(col, row)
}

fn teleport_pos_clear(grid: &TerrainGrid, feet: Vec2) -> bool {
    let world_w = grid.world_size().x;
    let world_h = grid.world_size().y;
    if feet.x < TERRAIN_HALF.x
        || feet.x > world_w - TERRAIN_HALF.x
        || feet.y < 0.0
        || feet.y + TERRAIN_HALF.y * 2.0 > world_h
    {
        return false;
    }
    !collides_solid_centered(grid, feet + Vec2::new(0.0, TERRAIN_HALF.y), TERRAIN_HALF)
}

fn spawn_fader_trail(ctx: &mut BroCtx, cell: (usize, usize)) {
    ctx.commands.spawn((
        BradeAfterimage {
            timer: 0.16,
            max_time: 0.16,
        },
        Sprite {
            image: ctx.sprites.body.clone(),
            rect: Some(frame_rect(cell.0, cell.1)),
            custom_size: Some(Vec2::splat(BODY_SIZE)),
            flip_x: ctx.player.facing < 0.0,
            color: Color::srgba(0.65, 0.92, 1.0, 0.55),
            ..default()
        },
        Transform::from_xyz(ctx.pos.x, ctx.pos.y + SPRITE_OFFSET_Y, Z_PLAYER - 0.5),
    ));
}

/// Consumes `StrikeHits`, checks double-down teleport trigger, advances active
/// teleport animation, and emits idle electric spark puffs (`Broden.cs:219-331,
/// 561-569, 591-621`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut uppercut_hit_now = false;
    let mut zap_hit_positions: Vec<Vec2> = Vec::new();
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "broden_uppercut" => {
                uppercut_hit_now = true;
                false
            }
            "broden_zap" => {
                zap_hit_positions.push(h.pos);
                false
            }
            "broden_shock" | "broden_unimpale" => false,
            _ => true,
        });
    }

    for zpos in zap_hit_positions {
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: zpos + Vec2::new(0.0, 9.0),
            },
        );
    }

    if uppercut_hit_now {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.3);
        }
    }

    with_state(ctx, |ctx, st| {
        if uppercut_hit_now {
            st.uppercut_hit = true;
        }
        st.prev_vel_x = ctx.player.vel.x;
        st.prev_vel_y = ctx.player.vel.y;

        if st.last_down_press > 0.0 {
            st.last_down_press = (st.last_down_press - ctx.t).max(0.0);
        }

        // `Broden.CheckInput` (`Broden.cs:591-603`): double-Down within 0.2 s.
        let down = ctx.input.move_y < -0.5;
        if down
            && !st.was_down
            && !ctx.player.on_ladder
            && st.teleport_frame.is_none()
            && st.dash_time <= 0.0
        {
            if st.last_down_press > 0.0 {
                start_teleport(ctx, st);
            } else {
                st.last_down_press = TELEPORT_DOUBLE_TAP_WINDOW;
            }
        }
        st.was_down = down;

        // `Broden.ChangeFrame` teleport progression (`Broden.cs:221-331`).
        if let Some(mut fl) = st.teleport_frame {
            if let Some(life) = ctx.life.as_deref_mut() {
                life.invuln = life.invuln.max(0.05);
            }
            st.teleport_counter += ctx.t;
            while st.teleport_counter >= TELEPORT_FRAME_RATE {
                st.teleport_counter -= TELEPORT_FRAME_RATE;
                fl += 1;
                if fl == 12 {
                    fl += 5;
                    execute_teleport(ctx, st);
                }
                if fl >= 25 {
                    st.teleport_frame = None;
                    st.teleport_counter = 0.0;
                    st.last_down_press = 0.0;
                    if let Some(life) = ctx.life.as_deref_mut() {
                        life.invuln = 0.0;
                    }
                    emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
                    return;
                }
            }
            st.teleport_frame = Some(fl);
            return;
        }

        // `Broden.AnimateActualIdleFrames` (`Broden.cs:561-569`): ambient sparks.
        if ctx.player.action == Action::Idle
            && st.dash_time <= 0.0
            && st.uppercut_frame.is_none()
            && st.spin_frame.is_none()
        {
            st.idle_spark_counter += ctx.t;
            if st.idle_spark_counter > 0.4 {
                st.idle_spark_counter -= 0.4 + next_unit(ctx.rng);
                emit_vfx(
                    &mut ctx.fb.vfx,
                    VfxEvent::ElectricSparks {
                        pos: ctx.pos + Vec2::new(0.0, 9.0),
                    },
                );
            }
        }
    });
}

fn start_teleport(ctx: &mut BroCtx, st: &mut BrodenState) {
    st.teleport_frame = Some(1);
    st.teleport_counter = 0.0;
    st.teleport_to = ctx.pos;
    st.last_down_press = 0.0;
    st.uppercut_frame = None;
    st.spin_frame = None;
    st.spin_up_time = 0.0;
    ctx.player.using_special = false;
    ctx.player.ducking = false;
    ctx.player.on_ladder = false;
    ctx.player.wall_dir = 0;
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(0.5);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::ElectricSparks {
            pos: ctx.pos + Vec2::new(0.0, 9.0),
        },
    );
}

fn find_nearby_mook(ctx: &BroCtx, x_range: f32, y_range: f32) -> Option<Vec2> {
    let enemies = &ctx.fb.strikes.as_deref()?.enemies;
    let dir = ctx.player.facing;
    let ox = ctx.pos.x + dir * 7.0;
    let oy = ctx.pos.y;
    let mut best: Option<(f32, Vec2)> = None;
    let limit = x_range.max(y_range) + 1.0;
    for &(_, feet) in enemies {
        let dx = feet.x - ox;
        if dx.abs() <= x_range && dx * dir > 0.0 {
            let dy = feet.y - oy;
            if dy.abs() <= y_range {
                let dist = dx.abs() + dy.abs();
                if dist < limit && best.is_none_or(|(b, _)| dist < b) {
                    best = Some((dist, feet));
                }
            }
        }
    }
    best.map(|(_, feet)| feet)
}

fn execute_teleport(ctx: &mut BroCtx, st: &mut BrodenState) {
    let dir = ctx.player.facing;
    ctx.player.vel.y = TELEPORT_POP_VY;
    ctx.player.grounded = false;

    let mook = find_nearby_mook(ctx, 32.0, 32.0).or_else(|| find_nearby_mook(ctx, 90.0, 44.0));
    if let Some(mpos) = mook {
        let cand_24 = Vec2::new(mpos.x + dir * 24.0, mpos.y);
        let cand_14 = Vec2::new(mpos.x + dir * 14.0, mpos.y);
        let cand_8 = Vec2::new(mpos.x + dir * 8.0, mpos.y);

        let dest = if !is_solid_world(ctx.grid, mpos.x + dir * 24.0, mpos.y + 1.0)
            && is_solid_world(ctx.grid, mpos.x + dir * 22.0, mpos.y - 8.0)
            && teleport_pos_clear(ctx.grid, cand_24)
        {
            cand_24
        } else if !is_solid_world(ctx.grid, mpos.x + dir * 14.0, mpos.y + 1.0)
            && is_solid_world(ctx.grid, mpos.x + dir * 13.0, mpos.y - 8.0)
            && teleport_pos_clear(ctx.grid, cand_14)
        {
            cand_14
        } else if teleport_pos_clear(ctx.grid, cand_8) {
            cand_8
        } else if teleport_pos_clear(ctx.grid, mpos) {
            mpos
        } else {
            ctx.pos
        };
        ctx.pos = dest;
        st.teleport_to = dest;
        ctx.player.vel.x = 0.0;
        ctx.player.facing = -dir;
    } else {
        // Original quirk (`Broden.cs:260-320`): free-cell probe checks
        // `GetCollumn(X + dx)` without `dir`, then shifts by `dir * dx`.
        let mut dest = ctx.pos;
        for &(dx, dy) in TELEPORT_FALLBACK_PROBES {
            let probe_col = get_col(ctx.pos.x + dx);
            let probe_row = get_row(ctx.pos.y + dy);
            if is_cell_empty(ctx.grid, probe_col, probe_row) {
                let cand = Vec2::new(ctx.pos.x + dir * dx, ctx.pos.y + dy);
                if teleport_pos_clear(ctx.grid, cand) {
                    dest = cand;
                    break;
                }
            }
        }
        ctx.pos = dest;
        st.teleport_to = dest;
    }

    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::ElectricSparks {
            pos: ctx.pos + Vec2::new(0.0, 9.0),
        },
    );
}

pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.broden.dash_time > 0.0 || b.broden.teleport_frame.is_some()
}

pub(crate) fn run_movement(ctx: &mut BroCtx, _run_speed: f32) -> Motion {
    with_state(ctx, |ctx, st| {
        if let Some(fl) = st.teleport_frame {
            ctx.player.vel.x = 0.0;
            ctx.player.ducking = false;
            ctx.player.on_ladder = false;
            ctx.player.wall_dir = 0;
            if fl < 17 {
                ctx.player.vel.y = 0.0;
                return Motion {
                    gravity: 0.0,
                    max_fall: 1.0,
                };
            }
            return Motion::default();
        }

        if st.dash_time > 0.0 {
            let dir = ctx.player.facing;
            ctx.player.vel = Vec2::new(DASH_SPEED * dir, 0.0);
            ctx.pos.y = st.dash_y;
            ctx.player.grounded = false;
            ctx.player.ducking = false;
            ctx.player.on_ladder = false;
            ctx.player.wall_dir = 0;
            return Motion {
                gravity: 0.0,
                max_fall: 1.0,
            };
        }

        // `Broden.CalculateMovement` (`Broden.cs:106-123`): post-dash spin jump boost.
        if st.spin_up_time > 0.0 {
            st.spin_up_time = (st.spin_up_time - ctx.t).max(0.0);
        }
        if st.prev_vel_y > 25.0 && ctx.player.vel.y == 0.0 && !ctx.player.grounded {
            st.spin_up_time = 0.0;
        }
        if st.spin_frame.is_some() && st.spin_up_time > 0.0 {
            ctx.player.vel.y = ctx.def.jump_force;
        }

        // `Broden.AddSpeedLeft/Right` (`Broden.cs:412-426`): no steering while >= 2 shocks remain.
        if st.shocks >= 2 {
            ctx.player.vel.x = if ctx.player.grounded {
                apply_ground_friction(st.prev_vel_x, ctx.t)
            } else {
                st.prev_vel_x
            };
        }
        // `Broden.CalculateMovement` (`Broden.cs:109-112`): grounded slow while >= 3 shocks remain.
        if ctx.player.grounded && st.shocks >= 3 {
            ctx.player.vel.x *= (1.0 - 25.0 * ctx.t).max(0.0);
        }

        Motion::default()
    })
}

fn find_primary_zap_target(ctx: &BroCtx, fx: f32, fy: f32) -> Option<(Entity, Vec2)> {
    let enemies = &ctx.fb.strikes.as_deref()?.enemies;
    let dir = ctx.player.facing;
    let search_x = fx - 15.0 * dir;
    let x_range = LIGHTNING_RANGE + 35.0;
    let y_range = 10.0;
    let mut best: Option<(f32, Entity, Vec2)> = None;
    for &(entity, feet) in enemies {
        let dx = feet.x - search_x;
        if dx * dir <= 0.0 || dx.abs() > x_range {
            continue;
        }
        let dy = (feet.y + 6.0 - fy).abs();
        if dy > y_range {
            continue;
        }
        let score = dx.abs() + dy;
        if best.is_none_or(|(b, _, _)| score < b) {
            best = Some((score, entity, feet));
        }
    }
    let (_, entity, feet) = best?;
    let dist_x = (feet.x - fx).abs();
    if dist_x >= 16.0 {
        let from = Vec2::new(fx, fy + 8.5);
        let to = Vec2::new(fx + dir * (dist_x - 16.0), fy + 8.5);
        if sweep_hit_solid_cell(ctx.grid, from, to, Vec2::splat(1.0)).is_some() {
            return None;
        }
    }
    Some((entity, feet))
}

fn find_chain_target(
    enemies: &[(Entity, Vec2)],
    visited: &[Entity],
    start: Vec2,
    dir: f32,
    chain_range: f32,
) -> Option<(Entity, Vec2)> {
    let ox = start.x + dir * 4.0;
    let mut best: Option<(f32, Entity, Vec2)> = None;
    for &(entity, feet) in enemies {
        if visited.contains(&entity) {
            continue;
        }
        let dx = feet.x - ox;
        if dx * dir <= 0.0 || dx.abs() > chain_range {
            continue;
        }
        let dy = (feet.y + 6.0 - start.y).abs();
        if dy > 16.0 {
            continue;
        }
        let score = dx.abs() + dy;
        if best.is_none_or(|(b, _, _)| score < b) {
            best = Some((score, entity, feet));
        }
    }
    best.map(|(_, e, p)| (e, p))
}

fn fire_shock(ctx: &mut BroCtx, st: &mut BrodenState) {
    let dir = ctx.player.facing;
    ctx.player.gun_frame = 6;
    ctx.player.gun_counter = 0.0;

    let fx = ctx.pos.x + dir * 10.0;
    let fy = ctx.pos.y + 6.5;
    let zap_start = Vec2::new(
        fx + dir * (3.0 + ZAPPER_X_OFFSET),
        fy + 12.0 + ZAPPER_Y_OFFSET,
    );

    // Close-range shock hitbox (`Broden.cs:443`): dmg 3, half (20, 10), force (25*dir, 25).
    spawn_strike(
        ctx.commands,
        "broden_shock",
        Vec2::new(fx + dir * 9.0, fy + 4.0),
        Vec2::new(20.0, 10.0),
        3,
        16,
        Vec2::new(25.0 * dir, 25.0),
    );

    // Destroy enemy bullets in half (32, 12) (`Broden.cs:454, 461`) via `update_special_buffs`.
    st.shock_bullet_clear = Some(Vec2::new(fx + dir * 32.0, fy + 12.0));

    if let Some(fl) = ctx.fb.flash.as_deref_mut() {
        fl.timer = fl.timer.max(0.06);
    }

    if let Some((target_entity, target_feet)) = find_primary_zap_target(ctx, fx, fy) {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        let end = Vec2::new(
            target_feet.x,
            target_feet.y + 8.0 + next_unit(ctx.rng) * 4.0,
        );
        let seed = next_seed(ctx.rng);
        spawn_zap(ctx.commands, zap_start, end, BRODEN_ZAP, seed);
        spawn_strike(
            ctx.commands,
            "broden_zap",
            target_feet + Vec2::new(0.0, 10.0),
            Vec2::new(6.0, 8.0),
            3,
            1,
            Vec2::new(50.0 * dir, 25.0),
        );
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.1);
        }

        // Branch up to 2 levels within `chainLightningRange = 50` (`Broden.cs:449`,
        // `ElectricZapLineElement.cs:62-70`).
        if !st.has_electrified_unit {
            let snapshot: Vec<(Entity, Vec2)> = ctx
                .fb
                .strikes
                .as_deref()
                .map(|s| s.enemies.clone())
                .unwrap_or_default();
            let mut visited = vec![target_entity];
            let mut cur_pos = end;
            let mut chain_range = CHAIN_LIGHTNING_RANGE;
            for _ in 0..2 {
                let Some((next_e, next_feet)) =
                    find_chain_target(&snapshot, &visited, cur_pos, dir, chain_range)
                else {
                    break;
                };
                let next_end = Vec2::new(next_feet.x, next_feet.y + 9.0 + next_unit(ctx.rng) * 7.0);
                let cseed = next_seed(ctx.rng);
                spawn_zap(ctx.commands, cur_pos, next_end, BRODEN_ZAP, cseed);
                spawn_strike(
                    ctx.commands,
                    "broden_zap",
                    next_feet + Vec2::new(0.0, 10.0),
                    Vec2::new(6.0, 8.0),
                    3,
                    1,
                    Vec2::new(50.0 * dir, 25.0),
                );
                visited.push(next_e);
                cur_pos = next_end;
                chain_range *= 0.66;
            }
        }
        st.has_electrified_unit = true;
    } else {
        // Wall check: 4 rays of length `lightningRange + 12 = 72 px` (`Broden.cs:451-456`).
        let mut wall_hit: Option<(usize, usize, Vec2)> = None;
        for y_off in [8.5_f32, 3.5, 12.5, 17.5] {
            let from = Vec2::new(fx - dir * 12.0, fy + y_off);
            let to = from + Vec2::new(dir * (LIGHTNING_RANGE + 12.0), 0.0);
            if let Some(hit) = sweep_hit_solid_cell(ctx.grid, from, to, Vec2::splat(1.0)) {
                wall_hit = Some(hit);
                break;
            }
        }
        if let Some((tx, ty, hit_pos)) = wall_hit {
            damage_single_cell(ctx.commands, ctx.grid, ctx.fb, tx, ty, hit_pos, 8);
            let seed = next_seed(ctx.rng);
            spawn_zap(
                ctx.commands,
                zap_start,
                hit_pos - Vec2::new(0.0, 4.0),
                BRODEN_ZAP,
                seed,
            );
            emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: hit_pos });
            emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        } else {
            let end = Vec2::new(
                fx + dir * (LIGHTNING_RANGE - 4.0 + next_unit(ctx.rng) * 8.0),
                fy + 5.0 + next_unit(ctx.rng) * 5.0,
            );
            let seed = next_seed(ctx.rng);
            spawn_zap(ctx.commands, zap_start, end, BRODEN_ZAP, seed);
            emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        }
    }
}

pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, st| {
        // Post-dash spin progression & landing/wall-drag clear (`Broden.cs:56-60, 575-589`).
        if let Some(fl) = st.spin_frame.as_mut() {
            if (ctx.player.grounded && st.spin_up_time <= 0.0)
                || ctx.player.wall_dir != 0
                || ctx.player.on_ladder
            {
                st.spin_frame = None;
                st.spin_counter = 0.0;
            } else {
                st.spin_counter += ctx.t;
                while st.spin_counter >= SPIN_FRAME_RATE {
                    st.spin_counter -= SPIN_FRAME_RATE;
                    *fl += 1;
                }
            }
        }

        let can_start = !ctx.player.on_ladder
            && ctx.player.wall_dir == 0
            && !ctx.player.using_special
            && st.dash_time <= 0.0
            && st.teleport_frame.is_none()
            && st.uppercut_frame.is_none();
        let pressed = ctx.input.fire_just_pressed || (ctx.input.fire_held && !ctx.player.was_fire);
        if can_start && pressed {
            st.has_electrified_unit = false;
            st.shocks = MAX_ELECTRIC_SHOCKS;
            st.shock_counter = SHOCK_FIRE_RATE;
            st.spin_frame = None;
            st.spin_up_time = 0.0;
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::ElectricSparks {
                    pos: ctx.pos + Vec2::new(0.0, 9.0),
                },
            );
        }

        if st.shocks > 0 && st.dash_time <= 0.0 && st.teleport_frame.is_none() {
            st.shock_counter += ctx.t;
            while st.shocks > 0 && st.shock_counter >= SHOCK_FIRE_RATE {
                st.shock_counter -= SHOCK_FIRE_RATE;
                fire_shock(ctx, st);
                st.shocks -= 1;
            }
        }
    });
    true
}

fn start_dash(ctx: &mut BroCtx, st: &mut BrodenState) {
    ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
    ctx.player.using_special = false;
    ctx.player.grounded = false;
    ctx.player.ducking = false;
    ctx.player.on_ladder = false;
    ctx.player.wall_dir = 0;

    st.dash_time = DASH_DURATION;
    st.dash_cooldown = DASH_COOLDOWN;
    st.dash_elapsed = 0.0;
    st.dash_tick = 0.0;
    st.dash_y = ctx.pos.y;
    st.dash_target = None;
    st.spin_frame = None;
    st.spin_up_time = 0.0;
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(DASH_INVULN);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
}

fn carry_impaled(ctx: &mut BroCtx, target: Entity, dir: f32) {
    let carry_x = ctx.pos.x + dir * 8.0;
    let carry_y = ctx.pos.y + SPRITE_OFFSET_Y;
    ctx.commands.queue(move |world: &mut World| {
        let gun_entity = if let Ok(mut e) = world.get_entity_mut(target) {
            let gun = if let Some(mut mook) = e.get_mut::<crate::doodads::Mook>() {
                if !mook.alive {
                    return;
                }
                mook.vel = Vec2::ZERO;
                mook.stun = mook.stun.max(0.15);
                mook.grounded = false;
                Some(mook.gun)
            } else {
                None
            };
            if let Some(mut tf) = e.get_mut::<Transform>() {
                tf.translation.x = carry_x;
                tf.translation.y = carry_y;
            }
            gun
        } else {
            None
        };
        if let Some(ge) = gun_entity
            && let Ok(mut gtf) = world.get_entity_mut(ge)
            && let Some(mut tf) = gtf.get_mut::<Transform>()
        {
            tf.translation.x = carry_x;
            tf.translation.y = carry_y;
        }
    });
}

fn finish_dash(ctx: &mut BroCtx, st: &mut BrodenState) {
    let dir = ctx.player.facing;
    ctx.player.gun_frame = 0;

    // `ExplosiveEndToSpecialAttack` (`Broden.cs:207-215`): 15 ground damage, range 24 (radius 12).
    let end_center = ctx.pos + Vec2::new(6.0 * dir, 7.0);
    if damage_ground(
        ctx.commands,
        ctx.grid,
        ctx.fb,
        end_center,
        DASH_END_GROUND_RADIUS,
        DASH_END_GROUND_DAMAGE,
    ) {
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: end_center });
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(1.0);
        }
    }

    // `UnimpaleAllImpaledUnits` (`Broden.cs:159-165, 190-205`): 5 dmg (+10 heavy).
    if let Some(target) = st.dash_target.take() {
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.6);
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        // Apply +10 heavy bonus on `BigGuy` before the 5-damage strike resolves.
        ctx.commands.queue(move |world: &mut World| {
            if let Ok(mut e) = world.get_entity_mut(target)
                && let Some(mut extra) = e.get_mut::<crate::doodads::MookExtra>()
                && extra.kind == crate::doodads::MookKind::BigGuy
            {
                extra.hp = (extra.hp - DASH_UNIMPALE_HEAVY_BONUS).max(1);
            }
        });
        let unimpale_vy = 250.0 + next_unit(ctx.rng) * 250.0;
        spawn_strike(
            ctx.commands,
            "broden_unimpale",
            ctx.pos + Vec2::new(8.0 * dir, 13.0),
            Vec2::splat(16.0),
            DASH_UNIMPALE_DAMAGE,
            1,
            Vec2::new(dir * 24.0, unimpale_vy),
        );
    }

    // Backflip spin launch (`Broden.cs:166-171`).
    ctx.player.vel.y = ctx.def.jump_force;
    ctx.player.vel.x = -SPIN_PUSH_SPEED * dir;
    ctx.player.grounded = false;
    st.spin_up_time = SPIN_UP_TIME;
    st.spin_frame = Some(0);
    st.spin_counter = 0.0;
}

pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, st| {
        if st.dash_cooldown > 0.0 {
            st.dash_cooldown = (st.dash_cooldown - ctx.t).max(0.0);
        }

        if st.dash_time > 0.0 {
            let dir = ctx.player.facing;
            if let Some(life) = ctx.life.as_deref_mut() {
                life.invuln = life.invuln.max(DASH_INVULN);
            }
            ctx.pos.y = st.dash_y;
            ctx.player.vel = Vec2::new(DASH_SPEED * dir, 0.0);

            st.dash_time -= ctx.t;
            st.dash_elapsed += ctx.t;
            st.dash_tick += ctx.t;
            while st.dash_tick >= DASH_TICK_STEP {
                st.dash_tick -= DASH_TICK_STEP;
                let hit_wall = damage_ground(
                    ctx.commands,
                    ctx.grid,
                    ctx.fb,
                    ctx.pos + Vec2::new(4.0 * dir, 7.0),
                    DASH_TICK_GROUND_RADIUS,
                    DASH_TICK_GROUND_DAMAGE,
                );
                if hit_wall && st.dash_elapsed > DASH_WALL_STOP_AFTER {
                    st.dash_time = 0.0;
                }
                if st.dash_target.is_none()
                    && let Some(sh) = ctx.fb.strikes.as_deref()
                {
                    let probe = ctx.pos + Vec2::new(12.0 * dir, 4.0);
                    if let Some(&(enemy, _)) = sh
                        .enemies
                        .iter()
                        .find(|&&(_, feet)| feet.distance(probe) <= DASH_IMPALE_RADIUS)
                    {
                        st.dash_target = Some(enemy);
                    }
                }
                spawn_fader_trail(ctx, (11, 8));
            }

            if let Some(target) = st.dash_target {
                carry_impaled(ctx, target, dir);
            }

            if st.dash_time <= 0.0 {
                st.dash_time = 0.0;
                finish_dash(ctx, st);
            }
            return;
        }

        if ctx.input.special_just_pressed {
            ctx.player.using_special = false;
            if st.dash_cooldown <= 0.0
                && ctx.player.special_ammo > 0
                && !ctx.player.on_ladder
                && ctx.player.wall_dir == 0
                && st.uppercut_frame.is_none()
                && st.teleport_frame.is_none()
            {
                start_dash(ctx, st);
            }
        }
    });
    true
}

pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, st| {
        if st.dash_time > 0.0 || st.teleport_frame.is_some() {
            return;
        }
        if st.uppercut_frame.is_none() {
            st.uppercut_frame = Some(0);
            st.uppercut_counter = 0.0;
            st.uppercut_hit = false;
            st.uppercut_played_sound = false;
            st.uppercut_followup = false;
            st.uppercut_last_try_frame = -1;
            st.spin_frame = None;
            st.spin_up_time = 0.0;
            ctx.player.using_special = false;
        } else if st.uppercut_frame.is_some_and(|f| f >= 5) {
            st.uppercut_followup = true;
        }
    });
    true
}

pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    with_state(ctx, |ctx, st| {
        let Some(mut fl) = st.uppercut_frame else {
            return;
        };
        if st.dash_time > 0.0 || st.teleport_frame.is_some() {
            st.uppercut_frame = None;
            return;
        }

        st.uppercut_counter += ctx.t;
        while st.uppercut_counter >= UPPERCUT_FRAME_RATE {
            st.uppercut_counter -= UPPERCUT_FRAME_RATE;
            fl += 1;
            if fl == 7 {
                st.uppercut_counter = UPPERCUT_HOLD_FL7;
            }
            if fl >= 9 {
                if st.uppercut_followup {
                    fl = 0;
                    st.uppercut_counter = 0.0;
                    st.uppercut_hit = false;
                    st.uppercut_played_sound = false;
                    st.uppercut_followup = false;
                    st.uppercut_last_try_frame = -1;
                } else {
                    st.uppercut_frame = None;
                    return;
                }
            }
        }
        st.uppercut_frame = Some(fl);

        if fl > 1 && !st.uppercut_hit && !st.uppercut_played_sound {
            st.uppercut_played_sound = true;
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        }

        if (5..7).contains(&fl) && !st.uppercut_hit && st.uppercut_last_try_frame != fl {
            st.uppercut_last_try_frame = fl;
            let dir = ctx.player.facing;
            spawn_strike(
                ctx.commands,
                "broden_uppercut",
                ctx.pos + Vec2::new(8.0 * dir, 16.0),
                Vec2::splat(9.0),
                UPPERCUT_DAMAGE,
                1,
                Vec2::new(ctx.player.vel.x + 80.0 * dir, ctx.player.vel.y + 700.0),
            );
            let from = ctx.pos + Vec2::new(0.0, 12.0);
            let to = ctx.pos + Vec2::new(14.0 * dir, 12.0);
            if strike_wall(
                ctx.commands,
                ctx.grid,
                ctx.fb,
                from,
                to,
                UPPERCUT_TERRAIN_DAMAGE,
            ) {
                st.uppercut_hit = true;
            }
        }
    });
}

pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    let st = &b.broden;
    if let Some(fl) = st.teleport_frame {
        let col = if fl <= 12 {
            fl.max(0) as usize
        } else {
            (25 - fl).max(0) as usize
        };
        return Some(BodyLook {
            sheet: None,
            cell: (col, 12),
        });
    }
    if st.dash_time > 0.0 {
        return Some(BodyLook {
            sheet: None,
            cell: (11, 8),
        });
    }
    if let Some(fl) = st.uppercut_frame {
        return Some(BodyLook {
            sheet: None,
            cell: (22 + fl.clamp(0, 9) as usize, 7),
        });
    }
    if let Some(fl) = st.spin_frame {
        return Some(BodyLook {
            sheet: None,
            cell: (11 + (9 - fl.rem_euclid(10) as usize), 9),
        });
    }
    None
}

pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let st = &b.broden;
    if st.dash_time > 0.0
        || st.spin_frame.is_some()
        || st.uppercut_frame.is_some()
        || st.teleport_frame.is_some()
        || player.on_ladder
        || player.wall_dir != 0
        || player.using_special
    {
        return GunLook {
            sheet: None,
            cell: (0, 0),
            size: Vec2::splat(BODY_SIZE),
            offset: Vec2::ZERO,
            hidden: true,
        };
    }

    let cell = if player.gun_frame > 0 {
        (player.gun_frame as usize, 0)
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
        hidden: false,
    }
}

pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.broden = BrodenState::default();
    }
}

pub(crate) fn intercept_death(b: &ActiveSpecialBuffs, life: &mut PlayerLife) -> bool {
    if b.broden.dash_time > 0.0 || b.broden.teleport_frame.is_some() {
        life.dead = false;
        life.hit_applied = false;
        life.invuln = life.invuln.max(0.05);
        true
    } else {
        false
    }
}
