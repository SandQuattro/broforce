//! **Bro Max (`id = 23`)** — exact 1-to-1 parity module for Bro Max's
//! inherited `TollBroad` dragon's-breath shotgun (`+3` gun sprite offset),
//! returning/apex-holding/dropping `Boomerang` special with catch grab
//! animation, and shared `BroBase` `DEFAULT_PUNCH` melee.
//!
//! Sources:
//! - `BroMax.cs:3-75` (`BroMax : TollBroad`, `UseSpecial` spawns `Boomerang`
//!   at `(X + 6*dir, Y + 15)` with `vx = dir * boomerangSpeed`,
//!   `ReturnBoomerang` restores `+1` ammo and starts `grabbingFrame = 4`,
//!   `PressSpecial` cancels grab when ammo > 0, `AnimateSpecial` plays grab
//!   cells `(17 + clamp(FL, 0, 7), 4)` down to 0 at `0.045 s`)
//! - `TollBroad.cs:8-50` (inherited `UseFire` / `FireWeapon` dragon's-breath
//!   shotgun: muzzle `(X + 10*dir, Y + 8)`, `fireDelay = 0.4 s`, close blast,
//!   5 pellets `[3, 5, 1, 5, 5]`)
//! - `Boomerang.cs:1-469` (`Fire`: `xStart = x - Sign(xI) * 48`;
//!   `CheckSpawnPoint`: radius-5 terrain damage + `returnTime = 0, xI = 0`;
//!   `RunProjectile`: `returnTime = 0.25`, `vx -= speed * t * 2`, apex hold
//!   `2.0 s`, drop behind `xStart` with `vx *= 0.66`; `MoveProjectile` /
//!   `ApplyGravity`: `600 px/s²`; `HitWalls`: horizontal bounce `-0.33` +
//!   1 block dmg, dropped floor bounce `-0.40` + friction `0.30` + rest at
//!   `floor_top + 5`; `HitUnits`: `0.0667 s` pass delay, apex ground damage
//!   `1` radius `6` drains hold `3×` faster, unit hit cuts `0.2 s` off hold
//!   and scales pre-apex `vx` by `0.66`; `CheckReturnBoomerang`: catch after
//!   `1.0 s` or `> 2` hits or bounce/drop within `|dx| < 9, |dy| < 14` of
//!   `Y + 10`; `RunLife`: empty, never expires)
//! - `TestVanDammeAnim.cs:3501-3522, 6123-6136, 6618-6645, 9264-9272, 9535-9546`
//!   (`AnimateSpecial` `useNewThrowingFrames` FL4 `UseSpecial` / FL7 finish at
//!   `0.0334 s`, `StartFiring`, `RunFiring`, `RunGun` `0.0334 s` step)
//! - `BroBase.cs:870-1152` (shared `DEFAULT_PUNCH` melee)
//! - `BroMax` prefab (`boomerangSpeed = 240`, `fireRate = 0.1`,
//!   `originalSpecialAmmo = 3`, `meleeType = 1` punch, `useNewThrowingFrames = 1`,
//!   `gunSprite` 32×32 at offset `(3, 15)` -> `(+3, 0)` relative offset)
//! - `Boomerang` prefab (`damage = 4`, `projectileSize = 8`, `returnTime = 0.25`,
//!   `holdAtApexDuration = 2.0`, `returnLerpSpeed = 2.0`, `rotationSpeed = 7.0`,
//!   `bounceXM = 0.33`, `bounceYM = 0.40`, `frictionM = 0.30`,
//!   `heightOffGround = 5.0`)
//!
//! Out-of-scope original code not ported:
//! - `HeroController.FlashSpecialAmmo` (`BroMax.cs:25`, no HUD flash)
//! - `Boomerang` continuous `AudioSource` pitch modulation (`Boomerang.cs:62-74, 165-170`)
//! - `Boomerang.HitProjectiles` (`Boomerang.cs:195-201`, no projectile-vs-bullet query in `update_bullets`)
//! - `Map.DisturbWildLife` / `FullScreenFlashEffect.FlashHot` (`TollBroad.cs:17, 25`)

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::level::LevelData;
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, PendingBlockCollapse, PendingBridgeCollapse, TerrainDirty, TerrainGrid,
    TerrainHealth, cell_bounds, damage_terrain_cell, overlapping_cells, schedule_bridge_crumble,
    schedule_collapse_above, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, BarrelExplosion, Bullet, GUN_ANIM_STEP, Player,
    SPECIAL_FRAME_RATE, Z_BULLET,
};
use super::punch;
use super::toll_broad::{self, TollBroadState};
use super::{BodyLook, BroCtx, GunLook, Motion, ShotOutcome, damage_ground};

const GUN_OFFSET: Vec2 = Vec2::new(3.0, 0.0);

const THROW_OFFSET_X: f32 = 6.0;
const THROW_OFFSET_Y: f32 = 15.0;
const GRAB_FRAME_RATE: f32 = 0.045;

const BOOMERANG_SPEED: f32 = 240.0;
const BOOMERANG_DAMAGE: i32 = 4;
const BOOMERANG_SIZE: f32 = 8.0;
const BOOMERANG_PIERCE_POOL: i32 = 10_000;

const RETURN_TIME: f32 = 0.25;
const HOLD_AT_APEX_DURATION: f32 = 2.0;
const RETURN_LERP_SPEED: f32 = 2.0;
const ROTATION_SPEED: f32 = 7.0;
const HIT_UNITS_DELAY: f32 = 0.0667;
const COLLECT_DELAY: f32 = 1.0;
const DROP_BEHIND_DIST: f32 = 48.0;

const BOOMERANG_GRAVITY: f32 = 600.0;
const BOUNCE_X: f32 = 0.33;
const BOUNCE_Y: f32 = 0.40;
const FRICTION_M: f32 = 0.30;
const HEIGHT_OFF_GROUND: f32 = 5.0;
const APEX_GROUND_RADIUS: f32 = 6.0;

/// Per-bro runtime state for Bro Max (`id = 23`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BroMaxState {
    pub shotgun: TollBroadState,
    pub throw_frame: Option<i32>,
    pub throw_counter: f32,
    pub grab_frame: Option<i32>,
    pub grab_counter: f32,
    pub caught: bool,
}

/// Per-shot component for Bro Max's returning Boomerang (`Boomerang.cs`).
#[derive(Component, Debug, Clone, Copy)]
pub struct BoomerangState {
    pub fly_time: f32,
    pub apex_time: f32,
    pub returning: bool,
    pub dropped: bool,
    pub hit_tick: f32,
    pub hits: u8,
    pub start_x: f32,
    pub age: f32,
    pub last_pierce: i32,
    pub launch_speed: f32,
    pub has_reached_apex: bool,
    pub collect_ready: bool,
    pub spin_angle: f32,
    pub rot_speed: f32,
    pub wind_counter: f32,
}

/// World-side terrain and feedback handles passed from `update_bullets` into
/// [`step_boomerang`] for wall bounce and apex ground-grinding damage.
pub(crate) struct BoomerangEnv<'a, 'w, 's> {
    pub commands: &'a mut Commands<'w, 's>,
    pub grid: &'a mut TerrainGrid,
    pub terrain_hp: Option<&'a mut TerrainHealth>,
    pub dirty: Option<&'a mut TerrainDirty>,
    pub bridges: Option<&'a mut PendingBridgeCollapse>,
    pub collapses: Option<&'a mut PendingBlockCollapse>,
    pub level: Option<&'a LevelData>,
    pub sfx: Option<&'a mut Messages<Sfx>>,
    pub vfx: Option<&'a mut Messages<VfxEvent>>,
}

fn send_sfx(out: &mut Option<&mut Messages<Sfx>>, sfx: Sfx) {
    if let Some(m) = out.as_deref_mut() {
        m.write(sfx);
    }
}

fn send_vfx(out: &mut Option<&mut Messages<VfxEvent>>, ev: VfxEvent) {
    if let Some(m) = out.as_deref_mut() {
        m.write(ev);
    }
}

/// Steps shotgun gun recoil (`TestVanDammeAnim.RunGun`) and consumes caught
/// Boomerang events (`BroMax.ReturnBoomerang`, `BroMax.cs:31-41`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut start_grab = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let sg = &mut b.bro_max.shotgun;
        if ctx.player.wall_dir == 0 && sg.gun_frame > 0 {
            sg.gun_counter += ctx.t;
            while sg.gun_counter > GUN_ANIM_STEP && sg.gun_frame > 0 {
                sg.gun_counter -= GUN_ANIM_STEP;
                sg.gun_frame -= 1;
            }
        }
        ctx.player.gun_frame = sg.gun_frame;
        ctx.player.gun_counter = sg.gun_counter;

        if b.bro_max.caught {
            b.bro_max.caught = false;
            ctx.player.special_ammo = ctx.player.special_ammo.saturating_add(1);
            if !ctx.player.using_special && b.bro_max.throw_frame.is_none() {
                start_grab = true;
                b.bro_max.grab_frame = Some(4);
                b.bro_max.grab_counter = 0.0;
            }
        }
    }
    if start_grab {
        ctx.player.using_special = true;
    }
}

/// Applies shared `BroBase` punch movement when punching.
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    if ctx.fb.buffs.as_deref().is_some_and(|b| b.punch.active) {
        punch::punch_movement(ctx, run_speed);
    }
    Motion::default()
}

/// Runs inherited `TollBroad` dragon's-breath primary fire
/// (`BroMax.cs:3`, `TollBroad.cs:13-50`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.bro_max.shotgun.fire_delay > 0.0
    {
        b.bro_max.shotgun.fire_delay = (b.bro_max.shotgun.fire_delay - ctx.t).max(0.0);
    }

    let busy = ctx.fb.buffs.as_deref().is_some_and(|b| {
        b.punch.active || b.bro_max.throw_frame.is_some() || b.bro_max.grab_frame.is_some()
    });
    let can_fire =
        !ctx.player.on_ladder && ctx.player.wall_dir == 0 && !ctx.player.using_special && !busy;
    let fire = can_fire && ctx.input.fire_held;
    let fire_rate = if ctx.def.fire_rate > 0.0 {
        ctx.def.fire_rate
    } else {
        0.1
    };
    let delay = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.bro_max.shotgun.fire_delay)
        .unwrap_or(0.0);

    if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) && delay <= 0.0 {
        ctx.player.fire_counter = fire_rate;
    }
    if !fire || delay > 0.0 {
        return true;
    }

    ctx.player.fire_counter += ctx.t;
    if ctx.player.fire_counter >= fire_rate {
        ctx.player.fire_counter -= fire_rate;
        let origin = ctx.pos
            + Vec2::new(
                ctx.player.facing * toll_broad::MUZZLE_OFFSET_X,
                toll_broad::MUZZLE_OFFSET_Y,
            );
        toll_broad::fire_dragon_breath(ctx, origin);
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.bro_max.shotgun.fire_delay = toll_broad::FIRE_DELAY;
        }
    }
    true
}

/// Steps Bro Max's Boomerang throw (`useNewThrowingFrames`, FL4 spawn / FL7 end
/// at `0.0334 s`) and catch grab (`FL4..=0` at `0.045 s`) animations
/// (`BroMax.cs:14-75`, `TestVanDammeAnim.cs:3501-3522`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let (punch_active, grabbing, throwing) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.punch.active,
                b.bro_max.grab_frame.is_some(),
                b.bro_max.throw_frame.is_some(),
            )
        })
        .unwrap_or((false, false, false));

    // `BroMax.PressSpecial` (`BroMax.cs:43-50`): pressing Special with ammo > 0
    // cancels an in-progress grab animation to throw again immediately.
    if grabbing
        && ctx.input.special_just_pressed
        && ctx.player.special_ammo > 0
        && !punch_active
        && !ctx.player.on_ladder
        && ctx.player.wall_dir == 0
    {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.bro_max.grab_frame = None;
            b.bro_max.grab_counter = 0.0;
            b.bro_max.throw_frame = Some(0);
            b.bro_max.throw_counter = 0.0;
        }
        ctx.player.using_special = true;
    } else if grabbing {
        let mut finished = false;
        if let Some(b) = ctx.fb.buffs.as_deref_mut()
            && let Some(mut fl) = b.bro_max.grab_frame
        {
            b.bro_max.grab_counter += ctx.t;
            while b.bro_max.grab_counter >= GRAB_FRAME_RATE {
                b.bro_max.grab_counter -= GRAB_FRAME_RATE;
                fl -= 1;
                if fl < 0 {
                    b.bro_max.grab_frame = None;
                    b.bro_max.grab_counter = 0.0;
                    finished = true;
                    break;
                }
                b.bro_max.grab_frame = Some(fl);
            }
        }
        if finished {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
            ctx.player.frame = 0;
            ctx.player.frame_counter = 0.0;
        }
        return true;
    }

    if !throwing {
        let now_throwing = ctx
            .fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.bro_max.throw_frame.is_some());
        if !now_throwing {
            if !ctx.player.using_special {
                return true;
            }
            if ctx.player.special_ammo == 0 || punch_active {
                ctx.player.using_special = false;
                ctx.player.special_thrown = false;
                return true;
            }
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                b.bro_max.throw_frame = Some(0);
                b.bro_max.throw_counter = 0.0;
            }
        }
    }

    let mut spawn_now = false;
    let mut finished = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && let Some(mut fl) = b.bro_max.throw_frame
    {
        b.bro_max.throw_counter += ctx.t;
        while b.bro_max.throw_counter >= SPECIAL_FRAME_RATE {
            b.bro_max.throw_counter -= SPECIAL_FRAME_RATE;
            fl += 1;
            if fl == 4 {
                spawn_now = true;
            }
            if fl >= 7 {
                b.bro_max.throw_frame = None;
                b.bro_max.throw_counter = 0.0;
                finished = true;
                break;
            }
            b.bro_max.throw_frame = Some(fl);
        }
    }

    if spawn_now && ctx.player.special_ammo > 0 {
        ctx.player.special_ammo -= 1;
        spawn_boomerang(ctx);
    }

    if finished {
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
    }
    true
}

/// Spawns Bro Max's `Boomerang` at `(X + 6*dir, Y + 15)` (`BroMax.cs:14-29`,
/// `Boomerang.cs:53-108`).
fn spawn_boomerang(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let origin = ctx.pos + Vec2::new(dir * THROW_OFFSET_X, THROW_OFFSET_Y);
    let launch_speed = dir * BOOMERANG_SPEED;
    let sdef = ctx.def.special;

    let mut fly_time = RETURN_TIME;
    let mut vx = launch_speed;

    // `Boomerang.CheckSpawnPoint` (`Boomerang.cs:80-92`): if spawned inside
    // solid ground (radius 5), damage overlapping terrain and reverse immediately.
    if damage_ground(
        ctx.commands,
        ctx.grid,
        ctx.fb,
        origin,
        5.0,
        BOOMERANG_DAMAGE,
    ) {
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: origin });
        fly_time = 0.0;
        vx = 0.0;
    }

    let pdef = bro_defs::ProjectileDef {
        class: "Boomerang",
        sprite: sdef.sprite,
        frame_w: sdef.frame_w,
        frame_h: sdef.frame_h,
        frames: sdef.frames.max(1),
        draw_w: sdef.draw_w,
        draw_h: sdef.draw_h,
        damage: BOOMERANG_DAMAGE,
        life: 20.0,
        size: BOOMERANG_SIZE,
        affect_scenery: true,
        wide: false,
        horizontal: true,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: BOOMERANG_PIERCE_POOL as u32,
    };

    ctx.commands.spawn((
        Bullet {
            vel: Vec2::new(vx, 0.0),
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: BOOMERANG_PIERCE_POOL,
            hit_cooldown: 0.0,
        },
        BoomerangState {
            fly_time,
            apex_time: 0.0,
            returning: fly_time <= 0.0,
            dropped: false,
            hit_tick: 0.0,
            hits: 0,
            start_x: origin.x - dir * DROP_BEHIND_DIST,
            age: 0.0,
            last_pierce: BOOMERANG_PIERCE_POOL,
            launch_speed,
            has_reached_apex: false,
            collect_ready: false,
            spin_angle: 0.0,
            rot_speed: if dir > 0.0 {
                -ROTATION_SPEED
            } else {
                ROTATION_SPEED
            },
            wind_counter: 0.0,
        },
        Sprite {
            image: ctx.sprites.special.clone().unwrap_or_default(),
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET),
    ));

    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
}

/// Starts Bro Max's shared `BroBase` punch melee (`BroMax` prefab `meleeType = 1`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    punch::start_punch(ctx, &punch::DEFAULT_PUNCH);
    true
}

/// Steps Bro Max's shared `BroBase` punch melee, cancelling on wall drag.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    if ctx.player.wall_dir != 0
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.punch.active
    {
        punch::cancel_punch(b);
    }
    punch::tick_punch(ctx, &punch::DEFAULT_PUNCH);
}

/// Body sprite override: throw (`(17 + FL, 4)`), catch grab (`(17 + FL, 4)`),
/// or shared punch melee (`BroMax.cs:52-74`, `TestVanDammeAnim.cs:3509`,
/// `BroBase.cs:870`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if let Some(fl) = b.bro_max.throw_frame {
        return Some(BodyLook {
            sheet: None,
            cell: (17 + fl.clamp(0, 7) as usize, 4),
        });
    }
    if let Some(fl) = b.bro_max.grab_frame {
        return Some(BodyLook {
            sheet: None,
            cell: (17 + fl.clamp(0, 7) as usize, 4),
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

/// Gun sprite override (`BroMax` prefab `gunSprite.offset = (3, 15)`, C5):
/// 32×32 sheet shifted `+3 px` horizontally, hidden while punching, throwing,
/// grabbing, on ladders, or wall-clinging.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden = player.using_special
        || b.bro_max.throw_frame.is_some()
        || b.bro_max.grab_frame.is_some()
        || b.punch.active
        || player.on_ladder
        || player.wall_dir != 0;
    let cell = if b.bro_max.shotgun.gun_frame > 0 {
        (b.bro_max.shotgun.gun_frame.clamp(0, 7) as usize, 0)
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
        offset: GUN_OFFSET,
        hidden,
    }
}

/// Resets transient Bro Max state on death. Active boomerangs stay in the
/// world (`BroMax.cs` does not destroy them on death).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.bro_max = BroMaxState::default();
        punch::cancel_punch(b);
    }
}

fn damage_boomerang_cell(
    env: &mut BoomerangEnv<'_, '_, '_>,
    tx: usize,
    ty: usize,
    hit_pos: Vec2,
    damage: i32,
) -> bool {
    if tx >= env.grid.width || ty >= env.grid.height {
        return false;
    }
    let raw = env.grid.raw(tx as i32, ty as i32);
    if raw == 16 || raw == 17 {
        let variant = crate::terrain::barrel_variant_at(env.grid, env.level, tx, ty);
        env.grid.cells[ty][tx] = 0;
        if let Some(hp) = env.terrain_hp.as_deref_mut()
            && ty < hp.height
            && tx < hp.width
        {
            hp.hp[ty][tx] = 0;
        }
        if let Some(d) = env.dirty.as_deref_mut() {
            d.0 = true;
        }
        let (radius, fire) = match variant {
            2 => (64.0, false),
            1 => (48.0, true),
            _ => (48.0, false),
        };
        env.commands.spawn((
            BarrelExplosion {
                timer: 0.24,
                radius,
                damage: 25,
                fire,
            },
            Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
        ));
        send_vfx(
            &mut env.vfx,
            VfxEvent::BarrelSparks {
                pos: Vec2::new(tx as f32 * TILE, ty as f32 * TILE),
            },
        );
        return true;
    }
    if let Some(hp) = env.terrain_hp.as_deref_mut() {
        match damage_terrain_cell(env.grid, hp, tx, ty, damage) {
            CellDamageResult::Destroyed(raw) => {
                if let Some(d) = env.dirty.as_deref_mut() {
                    d.0 = true;
                }
                if let Some(pending) = env.bridges.as_deref_mut() {
                    schedule_bridge_crumble(env.grid, pending, tx, ty, raw == 4);
                }
                if let Some(pending) = env.collapses.as_deref_mut() {
                    schedule_collapse_above(env.grid, pending, tx, ty, raw, 0.55);
                }
                let wood = matches!(raw, 4 | 18);
                send_sfx(
                    &mut env.sfx,
                    if wood {
                        Sfx::TileBreakWood
                    } else if matches!(raw, 2 | 8 | 21) {
                        Sfx::TileBreakStone
                    } else {
                        Sfx::TileBreakDirt
                    },
                );
                send_vfx(
                    &mut env.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood,
                        count: 5,
                    },
                );
                return true;
            }
            CellDamageResult::Chipped(raw) => {
                send_vfx(
                    &mut env.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood: matches!(raw, 4 | 18),
                        count: 2,
                    },
                );
                return true;
            }
            CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
        }
    }
    false
}

fn damage_boomerang_ground(
    env: &mut BoomerangEnv<'_, '_, '_>,
    center: Vec2,
    radius: f32,
    damage: i32,
) -> bool {
    if env.grid.width == 0 || env.grid.height == 0 {
        return false;
    }
    let r = radius.max(0.0);
    let r2 = r * r;
    let (tx0, tx1, ty0, ty1) = overlapping_cells(center - Vec2::splat(r), center + Vec2::splat(r));
    let mut hit_any = false;
    for ty in ty0.max(0)..=ty1.min(env.grid.height as i32 - 1) {
        for tx in tx0.max(0)..=tx1.min(env.grid.width as i32 - 1) {
            if !env.grid.is_solid(tx, ty) {
                continue;
            }
            let (cmin, cmax) = cell_bounds(tx, ty);
            if center.clamp(cmin, cmax).distance_squared(center) > r2 {
                continue;
            }
            let hit_pos = Vec2::new(tx as f32 * TILE, ty as f32 * TILE);
            if damage_boomerang_cell(env, tx as usize, ty as usize, hit_pos, damage) {
                hit_any = true;
            }
        }
    }
    hit_any
}

fn apply_reverse_force(vx: &mut f32, launch_speed: f32, dt: f32) {
    let max_speed = launch_speed.abs();
    *vx = (*vx - launch_speed * dt * RETURN_LERP_SPEED).clamp(-max_speed, max_speed);
}

/// Advances Bro Max's Boomerang by `dt` (`Boomerang.cs:111-469`):
/// - never expires (`RunLife` is empty);
/// - flies straight for `0.25 s`, then decelerates (`vx -= speed * dt * 2`),
///   holds at apex for `2.0 s` (grinding terrain radius 6 for 1 dmg while
///   draining hold `3×` faster; each unit hit takes `0.2 s` off hold), then
///   accelerates back;
/// - one hit pass per `0.0667 s`; pre-apex hit starts return and scales `vx`
///   by `0.66`;
/// - catchable after `1.0 s` or `> 2` hits (or wall bounce / drop) within
///   `|dx| < 9, |dy| < 14` of `(X, Y + 10)`;
/// - drops once `48 px` behind spawn (`gravity = 600`, bounce `(0.33, 0.40)`,
///   friction `0.30`, rests at `floor_top + 5`).
pub(crate) fn step_boomerang(
    bullet: &mut Bullet,
    bs: &mut BoomerangState,
    transform: &mut Transform,
    sprite: &mut Sprite,
    env: &mut BoomerangEnv<'_, '_, '_>,
    player_feet: Option<Vec2>,
    dt: f32,
) -> ShotOutcome {
    // Never expires (`Boomerang.RunLife`, `Boomerang.cs:348-350`).
    bullet.life = 20.0;
    bullet.anim_time += dt;

    // 1. MoveProjectile + ApplyGravity (`Boomerang.cs:202-210, 458-461`).
    let prev = transform.translation.truncate();
    let mut next = prev + bullet.vel * dt;
    if bs.dropped {
        bullet.vel.y -= BOOMERANG_GRAVITY * dt;
    }

    // 2. HitWalls (`Boomerang.cs:212-324`).
    if bullet.vel.x.abs() > 1e-4
        && let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(
            env.grid,
            prev,
            Vec2::new(next.x, prev.y),
            Vec2::new(HEIGHT_OFF_GROUND, 4.0),
        )
    {
        next.x = prev.x;
        bs.collect_ready = true;
        let pre_vx = bullet.vel.x;
        if pre_vx.abs() > bs.launch_speed.abs() * 0.33 {
            send_vfx(&mut env.vfx, VfxEvent::BarrelSparks { pos: hit_pos });
        }
        bullet.vel.x *= -BOUNCE_X;
        damage_boomerang_cell(env, tx, ty, hit_pos, 1);
        if bs.fly_time > 0.0 {
            bs.fly_time = 0.0;
            bs.returning = true;
        } else if !bs.dropped && pre_vx * bs.launch_speed < 0.0 {
            bs.dropped = true;
            bs.collect_ready = true;
            bs.rot_speed = -25.0 * bullet.vel.x;
            bullet.vel.y += 80.0;
        }
        if bullet.vel.x.abs() + bullet.vel.y.abs() > 33.0 {
            send_sfx(&mut env.sfx, Sfx::TileBreakStone);
        }
    }

    if bs.dropped {
        if bullet.vel.y < 0.0 {
            let probe_y = next.y + bullet.vel.y * dt;
            if let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(
                env.grid,
                Vec2::new(next.x, prev.y),
                Vec2::new(next.x, probe_y),
                Vec2::new(4.0, HEIGHT_OFF_GROUND),
            ) {
                if bullet.vel.y < -30.0 {
                    damage_boomerang_cell(env, tx, ty, hit_pos, 0);
                }
                let floor_top = ty as f32 * TILE + TILE * 0.5;
                bullet.vel.x *= FRICTION_M;
                if bullet.vel.x.abs() < 0.5 {
                    bullet.vel.x = 0.0;
                }
                if bullet.vel.y < -40.0 {
                    bullet.vel.y *= -BOUNCE_Y;
                    next.y = floor_top + HEIGHT_OFF_GROUND;
                } else {
                    bullet.vel.y = 0.0;
                    next.y = floor_top + HEIGHT_OFF_GROUND;
                }
                bs.rot_speed = -25.0 * bullet.vel.x;
                if bullet.vel.x.abs() + bullet.vel.y.abs() > 33.0 {
                    send_sfx(&mut env.sfx, Sfx::TileBreakStone);
                }
            }
        } else if bullet.vel.y > 0.0 {
            let probe_y = next.y + bullet.vel.y * dt;
            if let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(
                env.grid,
                Vec2::new(next.x, prev.y),
                Vec2::new(next.x, probe_y),
                Vec2::new(4.0, HEIGHT_OFF_GROUND),
            ) {
                damage_boomerang_cell(env, tx, ty, hit_pos, 0);
                let ceil_bot = ty as f32 * TILE - TILE * 0.5;
                next.y = ceil_bot - HEIGHT_OFF_GROUND;
                bullet.vel.y *= -(BOUNCE_Y + 0.1);
                bs.rot_speed = -25.0 * bullet.vel.x;
                if bullet.vel.x.abs() + bullet.vel.y.abs() > 33.0 {
                    send_sfx(&mut env.sfx, Sfx::TileBreakStone);
                }
            }
        }
    }

    // 3. HitUnits & apex ground grinding (`Boomerang.cs:367-422`).
    if bullet.pierce_left < bs.last_pierce {
        let hit_delta = (bs.last_pierce - bullet.pierce_left) as u8;
        bs.last_pierce = bullet.pierce_left;
        bs.hits = bs.hits.saturating_add(hit_delta);
        bs.hit_tick = HIT_UNITS_DELAY;
        if bs.fly_time > 0.0 {
            bs.fly_time = 0.0;
            bs.returning = true;
        }
        if bullet.vel.x * bs.launch_speed > 0.0 {
            bullet.vel.x *= 0.66;
        }
        if bs.apex_time > 0.0 {
            bs.apex_time = (bs.apex_time - 0.2 * hit_delta as f32).max(0.0);
        }
        send_vfx(&mut env.vfx, VfxEvent::WhitePop { pos: next });
    } else if bs.hit_tick > 0.0 {
        bs.hit_tick = (bs.hit_tick - dt).max(0.0);
    } else if !bs.dropped
        && bs.has_reached_apex
        && bs.apex_time > 0.0
        // `MapController.DamageGround(..., 6f)` uses `range * 0.5f` (`MapController.cs:88`).
        && damage_boomerang_ground(env, next, APEX_GROUND_RADIUS * 0.5, 1)
    {
        send_vfx(&mut env.vfx, VfxEvent::BarrelSparks { pos: next });
        let min_hold = dt.min(bs.apex_time);
        bs.apex_time = (bs.apex_time - dt * 3.0).clamp(min_hold, bs.apex_time);
    }

    // 4. Phase timers, reversal, apex hold, and 48 px drop (`Boomerang.cs:111-161`).
    bs.fly_time -= dt;
    bs.age += dt;
    let mut check_catch = false;

    if bs.apex_time > 0.0 {
        bs.apex_time -= dt;
        check_catch = true;
        if bs.apex_time <= 0.0 {
            bs.apex_time = 0.0;
            apply_reverse_force(&mut bullet.vel.x, bs.launch_speed, dt);
        }
    } else if bs.fly_time <= 0.0 {
        bs.returning = true;
        if !bs.dropped {
            if bullet.vel.x * bs.launch_speed > 0.0 {
                apply_reverse_force(&mut bullet.vel.x, bs.launch_speed, dt);
                if !bs.has_reached_apex && bullet.vel.x * bs.launch_speed <= 0.0 {
                    bs.has_reached_apex = true;
                    bs.apex_time = HOLD_AT_APEX_DURATION;
                    bullet.vel.x = 0.0;
                }
            } else if !bs.has_reached_apex && bullet.vel.x == 0.0 {
                bs.has_reached_apex = true;
                bs.apex_time = HOLD_AT_APEX_DURATION;
            } else {
                apply_reverse_force(&mut bullet.vel.x, bs.launch_speed, dt);
            }
        }
        check_catch = true;
        if !bs.dropped {
            let past = bs.start_x - next.x;
            if past * bs.launch_speed > 0.0 {
                bs.dropped = true;
                bs.collect_ready = true;
                bullet.vel.x *= 0.66;
                bs.rot_speed = -25.0 * bullet.vel.x;
            }
        }
    }

    // Sync `hit_cooldown` so `resolve_doodad_hits` enforces 0.0667 s passes
    // while active and skips unit hits completely while dropped (`Boomerang.cs:376`).
    bullet.hit_cooldown = if bs.dropped { 1.0 } else { bs.hit_tick };

    // 5. Visual spin (`Boomerang.cs:162-186`).
    if !bs.dropped {
        let spin_rate = 140.0 + bullet.vel.x.abs() * 0.5;
        bs.spin_angle += (spin_rate * bs.rot_speed * dt).to_radians();
        bs.wind_counter += dt;
        if bs.wind_counter > HIT_UNITS_DELAY {
            bs.wind_counter -= HIT_UNITS_DELAY;
        }
    } else {
        bs.spin_angle += (bs.rot_speed * dt).to_radians();
    }
    transform.translation.x = next.x;
    transform.translation.y = next.y;
    transform.rotation = Quat::from_rotation_z(bs.spin_angle);
    sprite.rect = Some(Rect::new(0.0, 0.0, bullet.def.frame_w, bullet.def.frame_h));

    // 6. CheckReturnBoomerang (`Boomerang.cs:425-456`).
    if check_catch
        && let Some(pfeet) = player_feet
        && (bs.age >= COLLECT_DELAY || bs.collect_ready || bs.hits > 2)
    {
        let dx = (pfeet.x - next.x).abs();
        let dy = (pfeet.y + 10.0 - next.y).abs();
        if dx < 9.0 && dy < 14.0 {
            send_sfx(&mut env.sfx, Sfx::Melee);
            return ShotOutcome::Caught;
        }
    }

    // Guard only against falling into a bottomless pit below the map.
    if next.y < -64.0 {
        return ShotOutcome::Despawn;
    }

    ShotOutcome::Keep
}
