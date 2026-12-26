//! **Brodator (`id = 26`, `Predabro.cs` + `PredabroSpear.cs` +
//! `BulletPredabroShoulderCannon.cs` + `PredabroTarget.cs` + `PredabroSymbol.cs`)**
//! — exact 1-to-1 parity module.
//!
//! Extracted from `Predabro.cs:137-719`, `PredabroSpear.cs:1-204`,
//! `BulletPredabroShoulderCannon.cs:1-125`, `PredabroTarget.cs:1-96`,
//! `PredabroSymbol.cs:1-29`, and serialized `Predabro.prefab` /
//! `PredabroSpear` / `chargedSpearProectilePrefab` / `shoulderCannonBullet`:
//! - **Primary (Charged Spear — `Predabro.RunFiring` / `FireWeapon`, `:137-196`):**
//!   - Hold Fire to draw spear (gun cell `(11, 0)` from `SetLowerLeftPixel(352, 32)`).
//!   - Release throws from `(X + 14*dir, Y + 11)` (`Y + 8` ducking), sets
//!     `fireDelay = 0.4 s`, throw pose `throwSpearDelay = 0.066 s`, body pose
//!     `(22, 4)`.
//!   - Below `0.5 s` (`fullyChargedDuration = 0.5`): `400 px/s`, `damage = 5`,
//!     `life = 0.3 s`, `maxPenetrations = 1`, `groundLayersCrushLeft = 1`.
//!   - From `0.5 s`: `664 px/s` (`400 * 1.66`), `damage = 13`, `life = 0.3 s`,
//!     `maxPenetrations = 4`, `groundLayersCrushLeft = 2`.
//!   - `PredabroSpear.Bounce` / `Stick` / `HitUnits` (`PredabroSpear.cs:21-168`):
//!     crushes terrain in radius `16 px` (`life += 0.05 s`) while `crush_left > 0`,
//!     then sticks `5 px` deep into walls and heavy units (`MookKind::BigGuy`),
//!     and gains `+0.15 s` life on normal unit hits.
//! - **Special (Stealth Cloak + Radar Search Ring + Shoulder Cannon —
//!   `Predabro.TurnOnStealthMode` / `StopUsingSpecialRPC` /
//!   `RunShoulderCannonAutoTarget` / `GetClosesetInSightUnitAndRemoveOutOfSightUnits`,
//!   `:198-588`):**
//!   - Spends 1 special ammo, enables `4.0 s` stealth (`stealthModeDuration = 4.0`),
//!     triggers `Map.ForgetPlayer`, swaps body to `EXTRA_GLITCH` (`bros/26_glitch.rgba`)
//!     with 8-level grey glitch stepping every `0.025 s` (`glitchFrameRate = 0.025`).
//!   - Radar pulse grows at `pulse_timer += 0.9 * dt`, radius `250 * min(pulse_timer, 1)`,
//!     rendering `EXTRA_RING` (`bros/26_ring.rgba`), `EXTRA_CANNON` (`bros/26_cannon.rgba`),
//!     and rotating `EXTRA_TARGET` reticles (`bros/26_target.rgba`).
//!   - Targets living enemies and enemy projectiles inside the pulse, on screen,
//!     in front of Brodator (unless wall-climbing/dragging), with clear line of sight
//!     (radius `3 px`) to `feet + (0, 10)`. Each target is fired at once.
//!   - Lock-on grows `6/s`, fires `BulletPredabroShoulderCannon` (`700 px/s`,
//!     `damage = 10`, `life = 1.0 s`, shake `0.15`) at `1.0`, cooldown `0.5 s`.
//!   - Ends at `pulse_timer > 3.3` or `pulse_timer > 1.3` with no active target;
//!     if no target was ever acquired, refunds `+1` special ammo (`:239-241`).
//! - **Self-Destruct (`Predabro.RunSelfDestructTimer` / `SelfDestructRPC` /
//!   `IsAlive`, `:590-693`):**
//!   - `intercept_death` keeps the round running (`notConsideredDead`) while
//!     `beeps <= 5` and `!self_destructed`.
//!   - First beep at `1.0 s`, each interval `0.2 s` shorter, floor `0.3 s`.
//!     Each beep attracts Mooks within `(200, 100)`, emits red warning pulse +
//!     floating `PredabroSymbol` (`EXTRA_SYMBOLS`), and counts down HUD ammo.
//!   - Pressing Fire after `beeps > 1`, or reaching beep 7, detonates: ground
//!     damage `25` radius `100`, unit strike `(150, 133)` damage `25` force
//!     `(100, 400)`, plus `Explosion { radius: 100, damage: 25 }`.
//! - **Melee (`meleeType = 0`):** standard `BroBase` combat knife (`uses_knife`).

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{EnemyBullet, Mook, MookExtra, PureEvil};
use crate::idle::Idle;
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::terrain::{
    TerrainGrid, TerrainHealth, cell_bounds, move_and_collide, overlapping_cells,
    standing_on_solid, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::{
    apply_ground_friction, body_frame_with_flags, wall_climb_frame, wall_drag_frame,
};
use super::super::weapons::spawn_primary_shot;
use super::super::{
    ActiveSpecialBuffs, BODY_SIZE, BroEntityEnv, Bullet, GRAVITY, MAX_DT, Player, PlayerLife,
    SPRITE_OFFSET_Y, TERRAIN_HALF, Z_BULLET, Z_PLAYER,
};
use super::{BodyLook, BroCtx, GunLook, ShotOutcome, damage_ground_range, spawn_strike};

/// Indices into `PlayerSprites.extra` matching `EXTRA_SHEETS[26]` and `extra_sheets(26)`.
pub const EXTRA_CANNON: usize = 0;
pub const EXTRA_RING: usize = 1;
pub const EXTRA_GLITCH: usize = 2;
pub const EXTRA_TARGET: usize = 3;
pub const EXTRA_SYMBOLS: usize = 4;

// --- Primary: Charged Spear (`Predabro.cs:137-196`, `PredabroSpear.cs:1-204`) ---
pub const SPEAR_CHARGE_THRESHOLD: f32 = 0.5;
pub const SPEAR_SPEED: f32 = 400.0;
pub const SPEAR_CHARGED_MULT: f32 = 1.66;
pub const SPEAR_CHARGED_SPEED: f32 = SPEAR_SPEED * SPEAR_CHARGED_MULT; // 664.0
pub const SPEAR_DAMAGE: i32 = 5;
pub const SPEAR_CHARGED_DAMAGE: i32 = 13;
pub const SPEAR_PENETRATIONS: i32 = 1;
pub const SPEAR_CHARGED_PENETRATIONS: i32 = 4;
pub const SPEAR_CRUSH: u8 = 1;
pub const SPEAR_CHARGED_CRUSH: u8 = 2;
pub const SPEAR_LIFE: f32 = 0.3;
pub const SPEAR_FIRE_DELAY: f32 = 0.4;
pub const SPEAR_THROW_TIME: f32 = 0.066;
pub const SPEAR_STICK_OFFSET: f32 = 5.0;
pub const SPEAR_NEARBY_DESTROY_RADIUS: f32 = 9.0;
pub const SPEAR_CRUSH_RADIUS: f32 = 16.0;
pub const SPEAR_CRUSH_LIFE_BONUS: f32 = 0.05;
pub const SPEAR_UNIT_LIFE_BONUS: f32 = 0.15;

// --- Special: Stealth + Radar + Shoulder Cannon (`Predabro.cs:198-588`) ---
pub const STEALTH_DURATION: f32 = 4.0;
pub const GLITCH_STEP: f32 = 0.025;
pub const PULSE_MAX_RADIUS: f32 = 250.0;
pub const PULSE_RATE: f32 = 0.9;
pub const PULSE_END_WITH_TARGET: f32 = 3.3;
pub const PULSE_END_NO_TARGET: f32 = 1.3;
pub const CANNON_LOCK_RATE: f32 = 6.0;
pub const CANNON_COOLDOWN: f32 = 0.5;
pub const CANNON_BULLET_SPEED: f32 = 700.0;
pub const CANNON_BULLET_DAMAGE: i32 = 10;
pub const CANNON_BULLET_LIFE: f32 = 1.0;
pub const CANNON_SHAKE: f32 = 0.15;
pub const LOS_SPHERE_RADIUS: f32 = 3.0;
pub const TARGET_UNIT_Y_OFFSET: f32 = 10.0;
const SHOULDER_OFFSET: Vec2 = Vec2::new(3.0, 13.8);

// --- Self-Destruct (`Predabro.cs:590-693`) ---
pub const BEEP_INITIAL_INTERVAL: f32 = 1.0;
pub const BEEP_INTERVAL_DEC: f32 = 0.2;
pub const BEEP_MIN_INTERVAL: f32 = 0.3;
pub const ATTRACT_RANGE_X: f32 = 200.0;
pub const ATTRACT_RANGE_Y: f32 = 100.0;
pub const SELF_DESTRUCT_RADIUS: f32 = 100.0;
pub const SELF_DESTRUCT_DAMAGE: i32 = 25;
pub const SELF_DESTRUCT_UNIT_X: f32 = 150.0;
pub const SELF_DESTRUCT_UNIT_Y: f32 = 133.0;
pub const SELF_DESTRUCT_FORCE: Vec2 = Vec2::new(100.0, 400.0);

/// Per-bro runtime state for Brodator (`id = 26`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrodatorState {
    pub charge_time: f32,
    pub holding: bool,
    pub fire_delay: f32,
    pub throw_time: f32,
    pub stealth_time: f32,
    pub pulse_timer: f32,
    pub scanning: bool,
    pub found_target: bool,
    pub glitch_timer: f32,
    pub glitch_frame: u8,
    pub beeps: u8,
    pub beep_timer: f32,
    pub beep_interval: f32,
    pub self_destructed: bool,
    pub forget_mooks_pending: bool,
    pub attract_mooks_pending: bool,
    pub spawn_symbol_pending: Option<u8>,
    pub start_scan_pending: bool,
    pub was_dead_fire: bool,
}

/// Shoulder cannon auto-targeting phase (`Predabro.SpecialState`, `Predabro.cs:7-15`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CannonPhase {
    #[default]
    Wait,
    Acquire,
    LockOn,
    Clear,
    Finish,
}

/// Active shoulder cannon entity component (`Predabro.RunShoulderCannonAutoTarget`).
#[derive(Component, Debug, Clone)]
pub struct BrodatorTargeting {
    pub phase: CannonPhase,
    pub target: Option<Entity>,
    pub fired_at: Vec<Entity>,
    pub lock_on: f32,
    pub cooldown: f32,
    pub angle: f32,
    prev_angle: f32,
    target_angle: f32,
    dist: f32,
    prev_dist: f32,
    target_dist: f32,
    had_targets: bool,
}

impl Default for BrodatorTargeting {
    fn default() -> Self {
        Self {
            phase: CannonPhase::Wait,
            target: None,
            fired_at: Vec::new(),
            lock_on: 0.0,
            cooldown: 0.0,
            angle: 0.0,
            prev_angle: 0.0,
            target_angle: 0.0,
            dist: 0.0,
            prev_dist: 0.0,
            target_dist: 0.0,
            had_targets: false,
        }
    }
}

/// Visual entities owned by Brodator (`Predabro Search Ring`, laser sight,
/// `PredabroTarget` reticle, and `PredabroSymbol` countdown glyph).
#[derive(Component, Debug, Clone)]
pub enum BrodatorVisual {
    SearchRing,
    LaserSight,
    TargetMarker {
        target: Entity,
        frame: i32,
        anim_timer: f32,
        destroy_timer: f32,
    },
    Symbol {
        lerp: f32,
    },
}

/// Per-shot state for `PredabroSpear` (`PredabroSpear.cs:5-11`).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct PredabroSpearState {
    pub crush_left: u8,
    pub stuck: bool,
    pub charged: bool,
    /// Solid terrain cell `(tx, ty)` this spear is embedded in (`PredabroSpear.Stick`).
    pub stuck_cell: Option<(i32, i32)>,
    /// Heavy unit entity this spear is embedded in (`PredabroSpear.HitUnits`).
    pub stuck_victim: Option<Entity>,
    /// World point where the spear just stuck, consumed by `update_bullets` to
    /// destroy nearby stuck spears within 9 px (`PredabroSpear.DestroyNearBySpears`).
    pub just_stuck_at: Option<Vec2>,
}

/// Mutable terrain/VFX bundle passed into [`step_spear`] from `update_bullets`.
pub(crate) struct SpearEnv<'a, 'w, 's> {
    pub commands: &'a mut Commands<'w, 's>,
    pub grid: &'a mut TerrainGrid,
    pub terrain_hp: Option<&'a mut TerrainHealth>,
    pub dirty: Option<&'a mut crate::terrain::TerrainDirty>,
    pub bridges: Option<&'a mut crate::terrain::PendingBridgeCollapse>,
    pub collapses: Option<&'a mut crate::terrain::PendingBlockCollapse>,
    pub level: Option<&'a crate::level::LevelData>,
    pub sfx: Option<&'a mut Messages<Sfx>>,
    pub vfx: Option<&'a mut Messages<VfxEvent>>,
}

fn next_rand01(rng: &mut u32) -> f32 {
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

/// 8-level grey stealth tint (`Predabro.RunStealthGlitch`, `Predabro.cs:324-328`).
pub(crate) fn stealth_glitch_color(st: &BrodatorState) -> Color {
    let grey = 0.25 + (st.glitch_frame as f32 / 8.0) * 0.5;
    Color::srgba(grey, grey, grey, 1.0)
}

/// Per-frame stealth timer and 8-level grey glitch step (`Predabro.cs:316-329`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    let st = &mut b.brodator;
    if st.stealth_time > 0.0 {
        st.stealth_time = (st.stealth_time - ctx.t).max(0.0);
        st.glitch_timer += ctx.t;
        if st.glitch_timer > GLITCH_STEP {
            let r = next_rand01(ctx.rng);
            st.glitch_timer = -r * GLITCH_STEP;
            let step = if (*ctx.rng & 1) == 0 { 1 } else { 2 };
            st.glitch_frame = (st.glitch_frame + step) % 8;
        }
    } else {
        st.glitch_timer = 0.0;
    }
}

/// `Predabro.RunFiring` & `FireWeapon` (`Predabro.cs:137-196`):
/// hold Fire to draw the spear, release to throw uncharged (`< 0.5 s`) or
/// charged (`>= 0.5 s`) `PredabroSpear`.
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return true;
    };
    let melee_active = b.rambro_knife_active;
    let st = &mut b.brodator;
    if st.throw_time > 0.0 {
        st.throw_time = (st.throw_time - ctx.t).max(0.0);
    }
    if st.fire_delay > 0.0 {
        st.fire_delay = (st.fire_delay - ctx.t).max(0.0);
    }
    let can_fire = !ctx.player.using_special && !melee_active && !st.scanning;
    let fire = can_fire && ctx.input.fire_held;

    if st.throw_time > 0.0 {
        if !can_fire {
            st.holding = false;
            st.charge_time = 0.0;
        }
        return true;
    }

    if fire {
        st.holding = true;
        st.charge_time += ctx.t;
        ctx.player.gun_frame = 0;
        return true;
    }

    if st.holding {
        let charged = st.charge_time >= SPEAR_CHARGE_THRESHOLD;
        st.holding = false;
        st.charge_time = 0.0;
        st.fire_delay = SPEAR_FIRE_DELAY;
        st.throw_time = SPEAR_THROW_TIME;
        ctx.player.gun_frame = 0;
        ctx.player.gun_counter = 0.0;

        let dir = ctx.player.facing;
        let origin = ctx.pos + Vec2::new(dir * 14.0, if ctx.player.ducking { 8.0 } else { 11.0 });
        let mut sp = ctx.def.projectile;
        sp.life = SPEAR_LIFE;
        let (speed, pierce, crush, tint) = if charged {
            sp.damage = SPEAR_CHARGED_DAMAGE;
            sp.max_penetrations = SPEAR_CHARGED_PENETRATIONS as u32;
            (
                SPEAR_CHARGED_SPEED,
                SPEAR_CHARGED_PENETRATIONS,
                SPEAR_CHARGED_CRUSH,
                Color::srgb(0.75, 0.96, 1.0),
            )
        } else {
            sp.damage = SPEAR_DAMAGE;
            sp.max_penetrations = SPEAR_PENETRATIONS as u32;
            (SPEAR_SPEED, SPEAR_PENETRATIONS, SPEAR_CRUSH, Color::WHITE)
        };
        let spear_e = spawn_primary_shot(
            ctx.commands,
            origin,
            Vec2::new(dir * speed, 0.0),
            sp,
            pierce,
            ctx.sprites.projectile.clone(),
            tint,
            dir < 0.0,
        );
        ctx.commands.entity(spear_e).insert(PredabroSpearState {
            crush_left: crush,
            stuck: false,
            charged,
            stuck_cell: None,
            stuck_victim: None,
            just_stuck_at: None,
        });
        emit_sfx(&mut ctx.fb.sfx, Sfx::BroPrimary);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::MuzzleFlash {
                pos: origin,
                facing: dir,
            },
        );
    }

    true
}

/// `Predabro.UseSpecial` / `TurnOnStealthMode` (`Predabro.cs:207-263`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if ctx.player.using_special && ctx.player.frame >= 7 {
        // `AnimateSpecial` ends long before the stealth does.
        ctx.player.using_special = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
    }
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return true;
    };
    if !ctx.input.special_just_pressed {
        return true;
    }
    if ctx.player.special_ammo == 0 || b.brodator.scanning {
        return true;
    }
    ctx.player.special_ammo -= 1;
    let st = &mut b.brodator;
    st.stealth_time = STEALTH_DURATION;
    st.pulse_timer = 0.0;
    st.scanning = true;
    st.found_target = false;
    st.glitch_timer = 0.0;
    st.glitch_frame = 0;
    st.holding = false;
    st.charge_time = 0.0;
    st.forget_mooks_pending = true;
    st.start_scan_pending = true;
    emit_sfx(&mut ctx.fb.sfx, Sfx::BroSpecial);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::WhitePop {
            pos: ctx.pos + Vec2::new(0.0, 12.0),
        },
    );
    true
}

/// Body sprite override: uses `EXTRA_GLITCH` (`bros/26_glitch.rgba`, 32×8 grid)
/// while stealthed, or throw pose `(22, 4)` during `throw_time` (`Predabro.cs:180-182`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    let st = &b.brodator;
    if st.stealth_time > 0.0 {
        let (col, row) = if b.rambro_knife_active {
            super::rambro::knife_body_frame(b)
        } else if st.throw_time > 0.0 {
            (22, 4)
        } else if let Some(cell) = b.acrobatics.body_cell(player) {
            cell
        } else {
            match player.action {
                super::super::Action::WallDrag => {
                    wall_drag_frame(player.frame, player.knife_hand, player.vel.y)
                }
                super::super::Action::WallClimb => {
                    wall_climb_frame(player.frame, player.knife_hand, 0.0)
                }
                _ => body_frame_with_flags(player.action, player.frame, player.vel, true),
            }
        };
        return Some(BodyLook {
            sheet: Some(EXTRA_GLITCH),
            cell: (col, row.min(7)),
        });
    }
    if st.throw_time > 0.0 && !b.rambro_knife_active {
        return Some(BodyLook {
            sheet: None,
            cell: (22, 4),
        });
    }
    None
}

/// Gun sprite override (`Predabro.cs:156-184`, `256`):
/// hides gun during knife melee, stealth scanning, ladders, and wall-cling;
/// draws cell `(11, 0)` (`SetLowerLeftPixel(352, 32)`) while holding Fire.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let st = &b.brodator;
    let hidden = b.rambro_knife_active
        || st.scanning
        || player.on_ladder
        || player.wall_dir != 0
        || player.using_special;
    let cell = if st.holding {
        (11, 0)
    } else if st.throw_time > 0.0 {
        (0, 0)
    } else if player.gun_frame > 0 {
        (player.gun_frame as usize, 0)
    } else if player.action == super::super::Action::DuckRun {
        (8 + (player.frame.max(0) % 8) as usize, 1)
    } else if player.action.is_run() {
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

/// `Predabro.IsAlive()` & `RunSelfDestructTimer` (`Predabro.cs:629-632, 666-672`):
/// keeps the round running (`notConsideredDead`) while `beeps <= 5` and
/// `!self_destructed`, cancelling any active stealth scan on death.
pub(crate) fn intercept_death(
    b: &mut ActiveSpecialBuffs,
    life: &mut PlayerLife,
    _player: &mut Player,
) -> bool {
    let st = &mut b.brodator;
    if st.scanning || st.stealth_time > 0.0 {
        st.scanning = false;
        st.stealth_time = 0.0;
        st.pulse_timer = 0.0;
    }
    if !st.self_destructed && st.beeps <= 5 {
        life.timer = life.timer.max(1.8);
        return true;
    }
    false
}

fn trigger_self_destruct(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        if b.brodator.self_destructed {
            return;
        }
        b.brodator.self_destructed = true;
        b.brodator.scanning = false;
        b.brodator.stealth_time = 0.0;
        b.brodator.pulse_timer = 0.0;
    }
    let pos = ctx.pos;
    // `Predabro.SelfDestructRPC` (`Predabro.cs:652-664`):
    // `MapController.DamageGround(..., 100f)` carves terrain in `100 * 0.5 = 50 px`
    // (`MapController.cs:88`), while `Map.ExplodeUnits` hits units within `(150, 133)`
    // for 25 damage and force `(100, 400)`. Do not emit a duplicate `Explosion`
    // message, which would carve terrain a second time at full radius 100.
    damage_ground_range(
        ctx.commands,
        ctx.grid,
        ctx.fb,
        pos,
        SELF_DESTRUCT_RADIUS,
        SELF_DESTRUCT_DAMAGE,
    );
    spawn_strike(
        ctx.commands,
        "brodator_self_destruct",
        pos,
        Vec2::new(SELF_DESTRUCT_UNIT_X, SELF_DESTRUCT_UNIT_Y),
        SELF_DESTRUCT_DAMAGE,
        64,
        SELF_DESTRUCT_FORCE,
    );
    emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);
    emit_sfx(&mut ctx.fb.sfx, Sfx::GibSplat);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::Explosion {
            pos,
            radius: SELF_DESTRUCT_RADIUS,
        },
    );
    emit_vfx(&mut ctx.fb.vfx, VfxEvent::DistortionRing { pos });
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::Plumes {
            pos,
            count: 6,
            speed: 250.0,
        },
    );
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::BloodBurst {
            pos,
            count: 14,
            big: true,
        },
    );
    if let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(1.0);
    }
}

/// `Predabro.RunSelfDestructTimer` (`Predabro.cs:605-642`):
/// ticks the accelerating self-destruct countdown while dead, attracts Mooks
/// within `(200, 100)`, reads Fire after `beeps > 1`, and detonates at beep 7.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    // Settle airborne corpse onto terrain during the self-destruct countdown.
    if ctx.player.grounded && !standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x) {
        ctx.player.grounded = false;
    }
    if !ctx.player.grounded {
        ctx.player.vel.x = apply_ground_friction(ctx.player.vel.x, ctx.t);
        ctx.player.vel.y = (ctx.player.vel.y - GRAVITY * ctx.t).max(-400.0);
        let (moved, _, hit_y) =
            move_and_collide(ctx.grid, ctx.pos, TERRAIN_HALF, ctx.player.vel * ctx.t);
        ctx.pos = moved;
        if (hit_y && ctx.player.vel.y < 0.0) || standing_on_solid(ctx.grid, moved, TERRAIN_HALF.x) {
            ctx.player.grounded = true;
            ctx.player.vel = Vec2::ZERO;
        }
    }

    let mut detonate_now = false;
    let mut beeped = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.brodator;
        if st.scanning || st.stealth_time > 0.0 {
            st.scanning = false;
            st.stealth_time = 0.0;
            st.pulse_timer = 0.0;
        }
        if st.self_destructed {
            return;
        }
        if st.beep_interval <= 0.0 {
            st.beep_interval = BEEP_INITIAL_INTERVAL;
        }
        let fire_pressed =
            ctx.input.fire_just_pressed || (ctx.input.fire_held && !st.was_dead_fire);
        st.was_dead_fire = ctx.input.fire_held;
        if fire_pressed && st.beeps > 1 {
            detonate_now = true;
        } else {
            st.beep_timer += ctx.t;
            if st.beep_timer > st.beep_interval {
                st.beeps += 1;
                st.beep_timer = 0.0;
                st.beep_interval = (st.beep_interval - BEEP_INTERVAL_DEC).max(BEEP_MIN_INTERVAL);
                st.attract_mooks_pending = true;
                st.spawn_symbol_pending = Some((st.beeps % 8).max(1));
                ctx.player.special_ammo = if st.beeps < 2 {
                    3
                } else if st.beeps < 4 {
                    2
                } else {
                    1
                };
                beeped = true;
                if st.beeps > 6 {
                    detonate_now = true;
                }
            }
        }
    }
    if beeped {
        emit_sfx(&mut ctx.fb.sfx, Sfx::TargetBeep);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::RedWarningPulse {
                pos: ctx.pos + Vec2::new(0.0, 4.0),
            },
        );
    }
    if detonate_now {
        trigger_self_destruct(ctx);
    }
}

/// Damages every solid terrain cell whose AABB touches `(center, radius)` for
/// `PredabroSpear.Bounce` (`PredabroSpear.cs:26`) inside `update_bullets`.
fn crush_spear_ground(env: &mut SpearEnv, center: Vec2, radius: f32, damage: i32) {
    if env.grid.width == 0 || env.grid.height == 0 {
        return;
    }
    let r2 = radius * radius;
    let (tx0, tx1, ty0, ty1) =
        overlapping_cells(center - Vec2::splat(radius), center + Vec2::splat(radius));
    for ty in ty0.max(0)..=ty1.min(env.grid.height as i32 - 1) {
        for tx in tx0.max(0)..=tx1.min(env.grid.width as i32 - 1) {
            if !env.grid.is_solid(tx, ty) {
                continue;
            }
            let (cmin, cmax) = cell_bounds(tx, ty);
            if center.clamp(cmin, cmax).distance_squared(center) > r2 {
                continue;
            }
            let txu = tx as usize;
            let tyu = ty as usize;
            let hit_pos = Vec2::new(tx as f32 * TILE, ty as f32 * TILE);
            let raw = env.grid.raw(tx, ty);
            if raw == 16 {
                let variant = crate::terrain::barrel_variant_at(env.grid, env.level, txu, tyu);
                env.grid.cells[tyu][txu] = 0;
                if let Some(hp) = env.terrain_hp.as_deref_mut()
                    && tyu < hp.height
                    && txu < hp.width
                {
                    hp.hp[tyu][txu] = 0;
                }
                if let Some(d) = env.dirty.as_deref_mut() {
                    d.0 = true;
                }
                let (br, fire) = match variant {
                    2 => (64.0, false),
                    1 => (48.0, true),
                    _ => (48.0, false),
                };
                env.commands.spawn((
                    super::super::BarrelExplosion {
                        timer: 0.24,
                        radius: br,
                        damage: crate::player::BARREL_DAMAGE,
                        fire,
                    },
                    Transform::from_xyz(hit_pos.x, hit_pos.y, 0.0),
                ));
                if let Some(vfx) = env.vfx.as_deref_mut() {
                    vfx.write(VfxEvent::BarrelSparks { pos: hit_pos });
                }
                continue;
            }
            if let Some(hp) = env.terrain_hp.as_deref_mut() {
                match crate::terrain::damage_terrain_cell(env.grid, hp, txu, tyu, damage) {
                    crate::terrain::CellDamageResult::Destroyed(r) => {
                        if let Some(d) = env.dirty.as_deref_mut() {
                            d.0 = true;
                        }
                        if let Some(pending) = env.bridges.as_deref_mut() {
                            crate::terrain::schedule_bridge_crumble(
                                env.grid,
                                pending,
                                txu,
                                tyu,
                                r == 4,
                            );
                        }
                        if let Some(pending) = env.collapses.as_deref_mut() {
                            crate::terrain::schedule_collapse_above(
                                env.grid, pending, txu, tyu, r, 0.55,
                            );
                        }
                        let wood = matches!(r, 4 | 18);
                        if let Some(sfx) = env.sfx.as_deref_mut() {
                            sfx.write(if wood {
                                Sfx::TileBreakWood
                            } else if matches!(r, 2 | 8 | 21) {
                                Sfx::TileBreakStone
                            } else {
                                Sfx::TileBreakDirt
                            });
                        }
                        if let Some(vfx) = env.vfx.as_deref_mut() {
                            vfx.write(VfxEvent::TileChip {
                                pos: hit_pos,
                                wood,
                                count: 5,
                            });
                        }
                    }
                    crate::terrain::CellDamageResult::Chipped(r) => {
                        if let Some(vfx) = env.vfx.as_deref_mut() {
                            vfx.write(VfxEvent::TileChip {
                                pos: hit_pos,
                                wood: matches!(r, 4 | 18),
                                count: 2,
                            });
                        }
                    }
                    crate::terrain::CellDamageResult::None
                    | crate::terrain::CellDamageResult::IgnitedBarrel => {}
                }
            }
        }
    }
}

/// Steps a `PredabroSpear` projectile (`PredabroSpear.cs:21-203`):
/// crushes wall cells in `MapController.DamageGround` range `16` (`radius 8`)
/// while `crush_left > 0` (`+0.05 s` life), then sticks `5 px` deep into walls
/// and despawns once its supporting tile or heavy unit is gone.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_spear(
    bullet: &mut Bullet,
    spear: &mut PredabroSpearState,
    transform: &mut Transform,
    sprite: &mut Sprite,
    env: &mut SpearEnv,
    living_targets: &[(Entity, Vec2)],
    world_size: Vec2,
    dt: f32,
) -> ShotOutcome {
    if spear.stuck {
        bullet.vel = Vec2::ZERO;
        let still_supported = if let Some((tx, ty)) = spear.stuck_cell {
            env.grid.is_solid(tx, ty)
        } else if let Some(victim) = spear.stuck_victim {
            living_targets.iter().any(|&(e, _)| e == victim)
        } else {
            false
        };
        if !still_supported {
            if let Some(vfx) = env.vfx.as_deref_mut() {
                vfx.write(VfxEvent::ProjectilePop {
                    pos: transform.translation.truncate(),
                    large: false,
                });
            }
            return ShotOutcome::Despawn;
        }
        return ShotOutcome::Keep;
    }
    bullet.life -= dt;
    bullet.anim_time += dt;
    if bullet.hit_cooldown > 0.0 {
        bullet.hit_cooldown = (bullet.hit_cooldown - dt).max(0.0);
    }
    let prev = transform.translation.truncate();
    let next = prev + bullet.vel * dt;
    if bullet.vel.x.abs() > 1.0 {
        sprite.flip_x = bullet.vel.x < 0.0;
    }

    let half = Vec2::new(3.0, 2.0);
    if let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(env.grid, prev, next, half) {
        if spear.crush_left > 0 {
            spear.crush_left -= 1;
            bullet.life += SPEAR_CRUSH_LIFE_BONUS;
            // `MapController.DamageGround(..., 16f)` uses `range * 0.5f` (`MapController.cs:88`).
            crush_spear_ground(
                env,
                hit_pos,
                SPEAR_CRUSH_RADIUS * 0.5,
                bullet.def.damage.max(1),
            );
            if let Some(vfx) = env.vfx.as_deref_mut() {
                vfx.write(VfxEvent::ProjectilePop {
                    pos: hit_pos,
                    large: false,
                });
            }
            transform.translation.x = next.x;
            transform.translation.y = next.y;
        } else {
            // `PredabroSpear.Stick` (`PredabroSpear.cs:37-51`): stick 5 px deep.
            let dir = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
            spear.stuck = true;
            spear.stuck_cell = Some((tx as i32, ty as i32));
            spear.stuck_victim = None;
            spear.just_stuck_at = Some(hit_pos);
            bullet.vel = Vec2::ZERO;
            bullet.pierce_left = 0;
            bullet.life = f32::INFINITY;
            transform.translation.x = hit_pos.x - dir * SPEAR_STICK_OFFSET;
            transform.translation.y = hit_pos.y;
            if let Some(vfx) = env.vfx.as_deref_mut() {
                vfx.write(VfxEvent::ProjectilePop {
                    pos: hit_pos,
                    large: false,
                });
            }
            if let Some(sfx) = env.sfx.as_deref_mut() {
                sfx.write(Sfx::TileBreakWood);
            }
            return ShotOutcome::Keep;
        }
    } else {
        transform.translation.x = next.x;
        transform.translation.y = next.y;
    }

    let cur = transform.translation.truncate();
    let oob = cur.x < 0.0 || cur.y < 0.0 || cur.x > world_size.x || cur.y > world_size.y;
    if bullet.life <= 0.0 || oob {
        return ShotOutcome::Despawn;
    }
    ShotOutcome::Keep
}

#[derive(Clone, Copy)]
struct TargetCandidate {
    entity: Entity,
    feet: Vec2,
    aim: Vec2,
    is_unit: bool,
}

/// Drives Brodator's stealth radar scan, shoulder cannon auto-targeting,
/// `PredabroTarget` reticles, `Predabro Search Ring`, `PredabroSymbol` glyphs,
/// and Mook forget/attract triggers (`Predabro.cs:223-642`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_brodator_targeting(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut env: BroEntityEnv,
    mut set: ParamSet<(
        Query<(&mut Player, &Transform, Option<&PlayerLife>)>,
        Query<(Entity, &mut BrodatorTargeting, &mut Transform, &mut Sprite)>,
        Query<(
            Entity,
            &mut BrodatorVisual,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
        )>,
        Query<(
            Entity,
            &mut Mook,
            Option<&mut MookExtra>,
            &Transform,
            &mut Idle,
        )>,
        Query<(Entity, &PureEvil, &Transform)>,
        Query<(Entity, &EnemyBullet, &Transform)>,
        Query<(Entity, &Bullet, &Transform)>,
        Query<&Transform, With<ParallaxCamera>>,
    )>,
) {
    if !env.owner_is(26) {
        for (e, _, _, _) in &set.p1() {
            commands.entity(e).try_despawn();
        }
        for (e, _, _, _, _) in &set.p2() {
            commands.entity(e).try_despawn();
        }
        return;
    }
    if env.paused() {
        return;
    }

    let dt = time.delta_secs().clamp(0.0, MAX_DT);

    let hero_info = {
        let pq = set.p0();
        pq.single().ok().map(|(p, tf, life)| {
            (
                tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
                p.facing,
                p.wall_dir,
                life.is_none_or(|l| !l.dead),
            )
        })
    };
    let Some((hero_feet, hero_facing, hero_wall_dir, hero_alive)) = hero_info else {
        return;
    };

    let (forget_pending, attract_pending, symbol_frame, start_scan, scanning_now) =
        if let Some(b) = env.fb.buffs.as_deref_mut() {
            let st = &mut b.brodator;
            (
                std::mem::take(&mut st.forget_mooks_pending),
                std::mem::take(&mut st.attract_mooks_pending),
                st.spawn_symbol_pending.take(),
                std::mem::take(&mut st.start_scan_pending),
                st.scanning,
            )
        } else {
            (false, false, None, false, false)
        };

    // 1) `Map.ForgetPlayer` on entering stealth (`Predabro.cs:248`).
    if forget_pending {
        for (_, mut mook, mut extra, ..) in &mut set.p3() {
            if !mook.alive {
                continue;
            }
            mook.fire_timer = mook.fire_timer.max(1.2);
            if let Some(ex) = extra.as_deref_mut() {
                ex.attracted = false;
            }
        }
    }

    // 2) `Map.AttractMooks(X, Y, 200f, 100f)` on each self-destruct beep (`Predabro.cs:625`).
    if attract_pending {
        for (_, mut mook, mut extra, tf, mut idle) in &mut set.p3() {
            if !mook.alive {
                continue;
            }
            let mfeet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if (mfeet.x - hero_feet.x).abs() <= ATTRACT_RANGE_X
                && (mfeet.y - hero_feet.y).abs() <= ATTRACT_RANGE_Y
            {
                let dx = hero_feet.x - mfeet.x;
                if dx.abs() > 2.0 {
                    mook.facing = dx.signum();
                }
                idle.walk_to(hero_feet.x);
                if let Some(ex) = extra.as_deref_mut()
                    && !ex.attracted
                {
                    ex.attracted = true;
                    emit_sfx(&mut env.fb.sfx, Sfx::MookAlert);
                    emit_vfx(
                        &mut env.fb.vfx,
                        VfxEvent::AlertBubble {
                            pos: mfeet + Vec2::new(0.0, 28.0),
                        },
                    );
                }
            }
        }
    }

    // 3) Spawn floating `PredabroSymbol` on beep (`PredabroSymbol.cs:10-28`).
    if let Some(sym_frame) = symbol_frame {
        let sym_img = env
            .sprites
            .as_deref()
            .and_then(|s| s.extra.get(EXTRA_SYMBOLS))
            .cloned()
            .unwrap_or_default();
        let f = (sym_frame as usize).min(7);
        commands.spawn((
            BrodatorVisual::Symbol { lerp: 0.0 },
            Sprite {
                image: sym_img,
                rect: Some(Rect::new(f as f32 * 16.0, 0.0, (f + 1) as f32 * 16.0, 16.0)),
                custom_size: Some(Vec2::splat(16.0)),
                ..default()
            },
            Transform::from_xyz(hero_feet.x, hero_feet.y + 28.0, Z_BULLET + 4.0),
            Visibility::Inherited,
        ));
    }

    // 4) Intercept enemy projectiles hit by `BulletPredabroShoulderCannon`.
    {
        let cannon_shots: Vec<(Entity, Vec2)> = set
            .p6()
            .iter()
            .filter(|(_, b, _)| b.def.class == "BulletPredabroShoulderCannon")
            .map(|(e, _, tf)| (e, tf.translation.truncate()))
            .collect();
        if !cannon_shots.is_empty() {
            let mut hit_pairs = Vec::new();
            for (eb_e, _, eb_tf) in &set.p5() {
                let eb_pos = eb_tf.translation.truncate();
                if let Some(&(cs_e, _)) = cannon_shots
                    .iter()
                    .find(|&&(_, cpos)| cpos.distance_squared(eb_pos) <= 14.0 * 14.0)
                {
                    hit_pairs.push((cs_e, eb_e, eb_pos));
                }
            }
            for (cs_e, eb_e, pos) in hit_pairs {
                commands.entity(cs_e).try_despawn();
                commands.entity(eb_e).try_despawn();
                emit_vfx(&mut env.fb.vfx, VfxEvent::WhitePop { pos });
                emit_vfx(&mut env.fb.vfx, VfxEvent::ElectricSparks { pos });
            }
        }
    }

    // 5) Snapshot living candidate targets (Mooks, PureEvil, EnemyBullets).
    let mut all_targets: Vec<TargetCandidate> = Vec::new();
    for (e, m, _, tf, _) in &set.p3() {
        if m.alive {
            let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            all_targets.push(TargetCandidate {
                entity: e,
                feet,
                aim: feet + Vec2::new(0.0, TARGET_UNIT_Y_OFFSET),
                is_unit: true,
            });
        }
    }
    for (e, ev, tf) in &set.p4() {
        if ev.alive {
            let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            all_targets.push(TargetCandidate {
                entity: e,
                feet,
                aim: feet + Vec2::new(0.0, TARGET_UNIT_Y_OFFSET),
                is_unit: true,
            });
        }
    }
    for (e, _, tf) in &set.p5() {
        let p = tf.translation.truncate();
        all_targets.push(TargetCandidate {
            entity: e,
            feet: p,
            aim: p,
            is_unit: false,
        });
    }

    // 6) Step `PredabroSymbol` and `PredabroTarget` visual entities (even when dead).
    {
        for (ve, mut vis_kind, mut tf, mut sprite, _) in &mut set.p2() {
            match &mut *vis_kind {
                BrodatorVisual::Symbol { lerp } => {
                    *lerp += dt * 3.0;
                    tf.translation.y += dt * 70.0;
                    tf.scale += Vec3::splat(dt * 2.0);
                    sprite.color = Color::srgba(1.0, 1.0, 1.0, (1.0 - *lerp).clamp(0.0, 1.0));
                    if *lerp >= 1.0 {
                        commands.entity(ve).try_despawn();
                    }
                }
                BrodatorVisual::TargetMarker {
                    target,
                    frame,
                    anim_timer,
                    destroy_timer,
                } => {
                    *destroy_timer -= dt;
                    if let Some(cand) = all_targets.iter().find(|c| c.entity == *target) {
                        tf.translation.x = cand.aim.x;
                        tf.translation.y = cand.aim.y;
                    } else {
                        *destroy_timer = 0.0;
                    }
                    tf.rotate_z(dt * std::f32::consts::PI);
                    *anim_timer += dt;
                    let fading = *destroy_timer <= 0.0;
                    if *anim_timer > 0.03 {
                        *anim_timer -= 0.03;
                        if fading {
                            *frame = (*frame - 1).max(0);
                        } else {
                            *frame = (*frame + 1).min(4);
                        }
                        let f = *frame as f32;
                        sprite.rect = Some(Rect::new(f * 32.0, 0.0, (f + 1.0) * 32.0, 32.0));
                    }
                    if fading && *frame == 0 {
                        commands.entity(ve).try_despawn();
                    }
                }
                BrodatorVisual::SearchRing | BrodatorVisual::LaserSight => {}
            }
        }
    }

    // 7) If hero died or is no longer scanning, tear down cannon / ring / laser.
    if !hero_alive || (!scanning_now && !start_scan) {
        if !hero_alive && let Some(b) = env.fb.buffs.as_deref_mut() {
            b.brodator.scanning = false;
            b.brodator.stealth_time = 0.0;
            b.brodator.pulse_timer = 0.0;
        }
        for (e, _, _, _) in &set.p1() {
            commands.entity(e).try_despawn();
        }
        for (e, vis_kind, _, _, _) in &set.p2() {
            if matches!(
                vis_kind,
                BrodatorVisual::SearchRing | BrodatorVisual::LaserSight
            ) {
                commands.entity(e).try_despawn();
            }
        }
        return;
    }

    let cannon_pos = hero_feet + Vec2::new(SHOULDER_OFFSET.x * hero_facing, SHOULDER_OFFSET.y);

    // 8) Spawn shoulder cannon, search ring, and laser sight on scan start.
    if start_scan {
        for (e, _, _, _) in &set.p1() {
            commands.entity(e).try_despawn();
        }
        for (e, vis_kind, _, _, _) in &set.p2() {
            if matches!(
                vis_kind,
                BrodatorVisual::SearchRing | BrodatorVisual::LaserSight
            ) {
                commands.entity(e).try_despawn();
            }
        }
        let cannon_img = env
            .sprites
            .as_deref()
            .and_then(|s| s.extra.get(EXTRA_CANNON))
            .cloned()
            .unwrap_or_default();
        let ring_img = env
            .sprites
            .as_deref()
            .and_then(|s| s.extra.get(EXTRA_RING))
            .cloned()
            .unwrap_or_default();
        commands.spawn((
            BrodatorTargeting::default(),
            Sprite {
                image: cannon_img,
                rect: Some(Rect::new(1.0, 1.0, 7.0, 4.0)),
                custom_size: Some(Vec2::new(6.0, 3.0)),
                flip_x: hero_facing < 0.0,
                ..default()
            },
            Transform::from_xyz(cannon_pos.x, cannon_pos.y, Z_PLAYER + 0.15),
        ));
        commands.spawn((
            BrodatorVisual::SearchRing,
            Sprite {
                image: ring_img,
                custom_size: Some(Vec2::splat(2.0)),
                color: Color::srgba(1.0, 1.0, 1.0, 1.0),
                ..default()
            },
            Transform::from_xyz(
                hero_feet.x + hero_facing,
                hero_feet.y + 10.0,
                Z_BULLET + 2.0,
            ),
            Visibility::Inherited,
        ));
        commands.spawn((
            BrodatorVisual::LaserSight,
            Sprite::from_color(Color::srgba(1.0, 0.12, 0.12, 0.85), Vec2::new(1.0, 1.5)),
            Transform::from_xyz(cannon_pos.x, cannon_pos.y, Z_PLAYER + 0.14),
            Visibility::Hidden,
        ));
        // Entities spawned via Commands appear next frame; advance `pulse_timer`
        // on the subsequent tick so the first frame shows the freshly spawned ring.
        return;
    }

    let (cam_center, zoom) = set
        .p7()
        .iter()
        .next()
        .map(|tf| (tf.translation.truncate(), tf.scale.x))
        .unwrap_or((hero_feet, 1.0));
    let half_w = VIEW_HALF_WIDTH * zoom;
    let half_h = half_w / (16.0 / 9.0);

    // 9) Advance radar pulse & shoulder cannon state machine.
    let mut pulse_timer = env
        .fb
        .buffs
        .as_deref()
        .map(|b| b.brodator.pulse_timer)
        .unwrap_or(0.0);
    pulse_timer += dt * PULSE_RATE;

    let mut stop_scan = false;
    let mut found_any_now = false;
    let mut visible_targets: Vec<TargetCandidate> = Vec::new();
    let mut cannon_dist = 0.0_f32;
    let mut cannon_angle = 0.0_f32;
    let mut shots_to_spawn: Vec<(Vec2, Vec2)> = Vec::new();

    {
        let mut tq = set.p1();
        if let Ok((_, mut tgt, mut ctf, mut cspr)) = tq.single_mut() {
            if pulse_timer > PULSE_END_WITH_TARGET
                || (pulse_timer > PULSE_END_NO_TARGET && !tgt.had_targets)
            {
                stop_scan = true;
            } else {
                let pulse_radius = PULSE_MAX_RADIUS * pulse_timer.min(1.0);
                let mut closest: Option<(f32, TargetCandidate)> = None;

                for &cand in &all_targets {
                    if tgt.fired_at.contains(&cand.entity) {
                        continue;
                    }
                    if cand.feet.distance(hero_feet) > pulse_radius {
                        continue;
                    }
                    // On-screen viewport check (`Predabro.cs:539-543`).
                    if (cand.aim.x - cam_center.x).abs() > half_w
                        || (cand.aim.y - cam_center.y).abs() > half_h
                    {
                        continue;
                    }
                    // In front of Brodator unless wall-climbing / wall-dragging (`Predabro.cs:544-549`).
                    if hero_wall_dir == 0 && (cand.feet.x - hero_feet.x) * hero_facing < 0.0 {
                        continue;
                    }
                    // Clear line of sight (radius 3) from cannon to target aim (`Predabro.cs:553-568`).
                    let to = cand.aim - cannon_pos;
                    let dist = to.length();
                    if let Some((_, _, hit_pos)) = sweep_hit_solid_cell(
                        &grid,
                        cannon_pos,
                        cand.aim,
                        Vec2::splat(LOS_SPHERE_RADIUS),
                    ) {
                        let margin = if cand.is_unit { 5.0 } else { 8.0 };
                        if hit_pos.distance(cannon_pos) < dist - margin {
                            continue;
                        }
                    }
                    visible_targets.push(cand);
                    if closest.is_none_or(|(best_d, _)| dist < best_d) {
                        closest = Some((dist, cand));
                    }
                }

                tgt.had_targets = !visible_targets.is_empty();
                found_any_now = tgt.had_targets;

                tgt.cooldown = (tgt.cooldown - dt).max(0.0);
                match tgt.phase {
                    CannonPhase::Wait => {
                        if closest.is_some() {
                            if tgt.dist <= 0.02 {
                                tgt.target_angle = 0.0;
                            }
                            tgt.phase = CannonPhase::Acquire;
                        }
                        tgt.target_dist = 0.0;
                    }
                    CannonPhase::Acquire => {
                        if let Some((_, cand)) = closest {
                            tgt.target = Some(cand.entity);
                            tgt.prev_dist = tgt.dist;
                            tgt.prev_angle = tgt.angle;
                            tgt.lock_on = 0.0;
                            tgt.phase = CannonPhase::LockOn;
                            tgt.cooldown = CANNON_COOLDOWN;
                            emit_sfx(&mut env.fb.sfx, Sfx::TargetLock);
                        } else {
                            tgt.phase = CannonPhase::Clear;
                        }
                    }
                    CannonPhase::LockOn => {
                        let active_cand = tgt
                            .target
                            .and_then(|te| all_targets.iter().copied().find(|c| c.entity == te));
                        if let Some(cand) = active_cand {
                            if !tgt.fired_at.contains(&cand.entity) {
                                let muzzle = cannon_pos + Vec2::new(hero_facing * 4.0, 0.0);
                                let to = cand.aim - muzzle;
                                let mag = to.length();
                                tgt.target_dist = (mag - 4.0).max(0.0);
                                let dir = to.normalize_or_zero();
                                let local_x = dir.x * hero_facing;
                                tgt.target_angle = dir.y.atan2(local_x);
                                if tgt.lock_on >= 1.0 {
                                    shots_to_spawn.push((muzzle, dir * CANNON_BULLET_SPEED));
                                    tgt.fired_at.push(cand.entity);
                                }
                            }
                        } else {
                            tgt.target = None;
                        }
                        let fired_done = tgt.lock_on >= 1.0
                            && (tgt.target.is_none()
                                || tgt.target.is_some_and(|te| tgt.fired_at.contains(&te)));
                        if tgt.cooldown <= 0.0 || (fired_done && tgt.target.is_none()) {
                            tgt.phase = CannonPhase::Clear;
                        }
                    }
                    CannonPhase::Clear => {
                        tgt.target_dist = 0.0;
                        tgt.lock_on = 0.0;
                        tgt.prev_dist = tgt.dist;
                        tgt.prev_angle = tgt.angle;
                        tgt.target = None;
                        tgt.phase = if scanning_now {
                            CannonPhase::Wait
                        } else {
                            CannonPhase::Finish
                        };
                    }
                    CannonPhase::Finish => {
                        tgt.target_angle = 0.0;
                        tgt.target_dist = 0.0;
                    }
                }

                tgt.lock_on = (tgt.lock_on + dt * CANNON_LOCK_RATE).clamp(0.0, 1.0);
                tgt.dist = tgt.prev_dist + (tgt.target_dist - tgt.prev_dist) * tgt.lock_on;
                tgt.angle = tgt.prev_angle + (tgt.target_angle - tgt.prev_angle) * tgt.lock_on;

                cannon_dist = tgt.dist;
                cannon_angle = tgt.angle;
                ctf.translation.x = cannon_pos.x;
                ctf.translation.y = cannon_pos.y;
                ctf.rotation = Quat::from_rotation_z(tgt.angle * hero_facing);
                cspr.flip_x = hero_facing < 0.0;
            }
        }
    }

    // Spawn fired shoulder cannon plasma bolts (`FireShoulderCannonAtUnit`, `Predabro.cs:296-314`).
    if !shots_to_spawn.is_empty() {
        let sdef = env
            .active_bro
            .as_deref()
            .map(|a| a.0.special)
            .unwrap_or(bro_defs::BROS[26].special);
        let simage = env
            .sprites
            .as_deref()
            .and_then(|s| s.special.clone())
            .unwrap_or_default();
        let bdef = bro_defs::ProjectileDef {
            class: "BulletPredabroShoulderCannon",
            sprite: sdef.sprite,
            frame_w: sdef.frame_w,
            frame_h: sdef.frame_h,
            frames: sdef.frames,
            draw_w: sdef.draw_w,
            draw_h: sdef.draw_h,
            damage: CANNON_BULLET_DAMAGE,
            life: CANNON_BULLET_LIFE,
            size: 4.0,
            affect_scenery: true,
            wide: false,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 1,
        };
        for (muzzle, vel) in shots_to_spawn {
            let rot = if vel.x >= 0.0 {
                vel.y.atan2(vel.x.max(0.01))
            } else {
                (-vel.y).atan2(-vel.x)
            };
            commands.spawn((
                Bullet {
                    vel,
                    life: bdef.life,
                    anim_time: 0.0,
                    def: bdef,
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Sprite {
                    image: simage.clone(),
                    rect: Some(Rect::new(0.0, 0.0, bdef.frame_w, bdef.frame_h)),
                    custom_size: Some(Vec2::new(bdef.draw_w, bdef.draw_h)),
                    flip_x: vel.x > 0.0,
                    ..default()
                },
                Transform::from_xyz(muzzle.x, muzzle.y, Z_BULLET)
                    .with_rotation(Quat::from_rotation_z(rot)),
            ));
            emit_sfx(&mut env.fb.sfx, Sfx::NoisyCricket);
            emit_vfx(
                &mut env.fb.vfx,
                VfxEvent::MuzzleFlash {
                    pos: muzzle,
                    facing: hero_facing,
                },
            );
            emit_vfx(&mut env.fb.vfx, VfxEvent::ElectricSparks { pos: muzzle });
            if let Some(sh) = env.fb.shake.as_deref_mut() {
                sh.add(CANNON_SHAKE);
            }
        }
    }

    // 10) Sync `SearchRing`, `LaserSight`, and spawn/refresh `TargetMarker` reticles.
    if stop_scan {
        let refund = if let Some(b) = env.fb.buffs.as_deref_mut() {
            let st = &mut b.brodator;
            st.scanning = false;
            st.stealth_time = 0.0;
            st.pulse_timer = 0.0;
            !st.found_target
        } else {
            false
        };
        if refund && let Ok((mut player, _, _)) = set.p0().single_mut() {
            player.special_ammo = player.special_ammo.saturating_add(1);
        }
        emit_sfx(&mut env.fb.sfx, Sfx::Electric);
        for (e, _, _, _) in &set.p1() {
            commands.entity(e).try_despawn();
        }
        for (e, vis_kind, _, _, _) in &set.p2() {
            if matches!(
                vis_kind,
                BrodatorVisual::SearchRing | BrodatorVisual::LaserSight
            ) {
                commands.entity(e).try_despawn();
            }
        }
        return;
    }

    if let Some(b) = env.fb.buffs.as_deref_mut() {
        b.brodator.pulse_timer = pulse_timer;
        if found_any_now {
            b.brodator.found_target = true;
        }
    }

    let mut marked: Vec<Entity> = Vec::new();
    {
        let pulse_radius = PULSE_MAX_RADIUS * pulse_timer.min(1.0);
        for (_, mut vis_kind, mut tf, mut sprite, mut vis) in &mut set.p2() {
            match &mut *vis_kind {
                BrodatorVisual::SearchRing => {
                    tf.translation.x = hero_feet.x + hero_facing;
                    tf.translation.y = hero_feet.y + 10.0;
                    if pulse_timer > 1.0 {
                        *vis = Visibility::Hidden;
                    } else {
                        *vis = Visibility::Inherited;
                        sprite.custom_size = Some(Vec2::splat((pulse_radius * 2.0).max(2.0)));
                        let alpha = ((1.0 - pulse_timer) * 4.0).clamp(0.0, 1.0);
                        sprite.color = Color::srgba(1.0, 1.0, 1.0, alpha);
                    }
                }
                BrodatorVisual::LaserSight => {
                    if cannon_dist <= 1.0 {
                        *vis = Visibility::Hidden;
                    } else {
                        *vis = Visibility::Inherited;
                        let dir = Vec2::new(hero_facing * cannon_angle.cos(), cannon_angle.sin());
                        let mid = cannon_pos + dir * (cannon_dist * 0.5 + 4.0);
                        tf.translation.x = mid.x;
                        tf.translation.y = mid.y;
                        tf.rotation = Quat::from_rotation_z(dir.y.atan2(dir.x));
                        sprite.custom_size = Some(Vec2::new(cannon_dist, 1.5));
                    }
                }
                BrodatorVisual::TargetMarker {
                    target,
                    destroy_timer,
                    ..
                } => {
                    if visible_targets.iter().any(|c| c.entity == *target) {
                        *destroy_timer = 0.15;
                        marked.push(*target);
                    }
                }
                BrodatorVisual::Symbol { .. } => {}
            }
        }
    }

    let target_img = env
        .sprites
        .as_deref()
        .and_then(|s| s.extra.get(EXTRA_TARGET))
        .cloned()
        .unwrap_or_default();
    for cand in visible_targets {
        if !marked.contains(&cand.entity) {
            commands.spawn((
                BrodatorVisual::TargetMarker {
                    target: cand.entity,
                    frame: 0,
                    anim_timer: 0.0,
                    destroy_timer: 0.15,
                },
                Sprite {
                    image: target_img.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(32.0)),
                    ..default()
                },
                Transform::from_xyz(cand.aim.x, cand.aim.y, Z_BULLET + 3.0),
                Visibility::Inherited,
            ));
        }
    }
}
