//! **Tank Bro (`id = 33`, `TankBro.cs` + `RocketTankbro.cs` +
//! `TankbroBazookaBlast.cs`)** — exact 1-to-1 parity module for Tank Bro's
//! slow heavy bazooka with growing `BazookaBlast`, shared `meleeType = 10`
//! uppercut/meteor-smash (with `+6 px` terrain retry), and `TankBeacon`
//! call-in tank special (`src/player/bros/tank_bro_tank.rs`).
//!
//! Sources:
//! - `TankBro.cs:28-56` (`UseFire` / `FireWeapon`: muzzle `(X + 16*dir, Y + 13)`,
//!   speed `90 * dir`, `fireDelay = 1.1 s`, `gunFrame = 5`)
//! - `TankBro.cs:41-48` (`UseSpecial`: whistle + base `GrenadeAirstrike` beacon)
//! - `TankBro.cs:111-311` (`meleeType = 10` uppercut `(50, 550)` with `+6 px`
//!   terrain retry + airborne meteor smash `(48, 12)` + `128 px` ground wave)
//! - `RocketTankbro.cs:7-19` (`MakeEffects`: shake `1`, hot flash, spawns
//!   `TankbroBazookaBlast`)
//! - `TankbroBazookaBlast.cs` + prefab (`minSize = 48`, `maxSize = 72`,
//!   `sizeGrowthPerStep = 8`, `rate = 0.1`, `damage = 10`, `groundDamage = 15`,
//!   half `(size, 0.55 * size)`, force `(100, 210)`)
//! - `TankBro.prefab` (`originalSpecialAmmo = 1`, `meleeType = 10`,
//!   `specialGrenade` = `GrenadeAirstrike` with `callInTank = 1`)
//!
//! Unreachable original code documented per C8:
//! - `TankBro.cs:65-86`: `firingBarage` is never set to `true` anywhere in
//!   `TankBro` (`UseSpecial` delegates to `base.UseSpecial()` which throws the
//!   `callInTank` beacon), so the inherited barrage loop is unreachable.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

use super::super::weapons::spawn_primary_shot;
use super::super::{Action, ActiveSpecialBuffs, BODY_SIZE, GUN_ANIM_STEP, Player, Z_BULLET};
use super::bronan::{self, SmashParams, SmashState};
use super::{BodyLook, BroCtx, GunLook, Motion};

/// Extra sheet indices into `PlayerSprites.extra` (matching `EXTRA_SHEETS[33]`).
pub(crate) const EXTRA_TANK: usize = 0;
pub(crate) const EXTRA_TURRET: usize = 1;

pub(crate) const ROCKET_SPEED: f32 = 90.0;
pub(crate) const ROCKET_FIRE_DELAY: f32 = 1.1;
pub(crate) const ROCKET_MUZZLE_X: f32 = 16.0;
pub(crate) const ROCKET_MUZZLE_Y: f32 = 13.0;
pub(crate) const ROCKET_GUN_FRAME: i32 = 5;

pub(crate) const BLAST_MIN_SIZE: f32 = 48.0;
pub(crate) const BLAST_MAX_SIZE: f32 = 72.0;
pub(crate) const BLAST_GROW_STEP: f32 = 8.0;
pub(crate) const BLAST_RATE: f32 = 0.1;
pub(crate) const BLAST_DAMAGE: i32 = 10;
pub(crate) const BLAST_GROUND_DAMAGE: i32 = 15;
pub(crate) const BLAST_FORCE: Vec2 = Vec2::new(100.0, 210.0);
pub(crate) const BLAST_SHAKE: f32 = 1.0;

/// Tank Bro's `meleeType = 10` uppercut / meteor-smash parameters (`TankBro.cs:192, 300-310`).
pub(crate) const TANK_SMASH: SmashParams = SmashParams {
    uppercut_add: Vec2::new(50.0, 550.0),
    landing_half: Vec2::new(48.0, 12.0),
    wave_range: 128.0,
};

/// Real player inputs forwarded to `TankBroTank` while Tank Bro is piloting.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TankInput {
    pub move_x: f32,
    pub jump: bool,
    pub fire: bool,
    pub switch_gun: bool,
    pub leave: bool,
}

/// Per-bro runtime state for Tank Bro (`id = 33`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TankBroState {
    pub fire_delay: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub smash: SmashState,
    pub piloting: Option<Entity>,
    pub pilot_time: f32,
    pub drive: TankInput,
    pub eject: Option<f32>,
}

impl TankBroState {
    pub(crate) fn leave_tank(&mut self) {
        self.piloting = None;
        self.pilot_time = 0.0;
        self.drive = TankInput::default();
        self.eject = None;
    }
}

/// Expanding shockwave spawned on `RocketTankbro` death (`TankbroBazookaBlast.cs`),
/// stepped from `48 px` to `72 px` in `+8 px / 0.1 s` steps by `update_tankbro_tank`.
#[derive(Component, Debug, Clone)]
pub struct BazookaBlast {
    pub size: f32,
    pub tick: f32,
    pub hit: Vec<Entity>,
}

/// Marker component on Tank Bro's `callInTank` signal beacon (`GrenadeAirstrike.cs`).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct TankBeacon;

/// Spawns a growing [`BazookaBlast`] on `RocketTankbro` death (`RocketTankbro.cs:7-19`).
pub(crate) fn spawn_bazooka_blast(
    commands: &mut Commands,
    pos: Vec2,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    shake: &mut Option<ResMut<CameraShake>>,
) {
    commands.spawn((
        BazookaBlast {
            size: BLAST_MIN_SIZE,
            // Negative sentinel so the first `update_tankbro_tank` tick executes
            // the immediate `Awake()` blast at `BLAST_MIN_SIZE` (48 px) before
            // counting the `0.1 s` step interval.
            tick: -1.0,
            hit: Vec::new(),
        },
        Transform::from_xyz(pos.x, pos.y, Z_BULLET),
    ));
    if let Some(s) = shake.as_deref_mut() {
        s.add(BLAST_SHAKE);
    }
    emit_vfx(vfx, VfxEvent::HotFlash { pos, strength: 0.7 });
    emit_sfx(sfx, Sfx::Explosion);
    emit_vfx(
        vfx,
        VfxEvent::ExplosionRangePop {
            pos,
            radius: BLAST_MIN_SIZE,
        },
    );
}

/// Locks Tank Bro's own on-foot input while piloting his tank or executing smash melee.
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.tank_bro.piloting.is_some() || b.tank_bro.smash.active
}

/// Per-frame tick: decays bazooka cooldown & gun recoil, and forwards real
/// inputs into `TankBroState::drive` while piloting.
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    let st = &mut b.tank_bro;
    st.fire_delay = (st.fire_delay - ctx.t).max(0.0);

    if ctx.player.wall_dir == 0 && st.gun_frame > 0 {
        st.gun_counter += ctx.t;
        while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
            st.gun_counter -= GUN_ANIM_STEP;
            st.gun_frame -= 1;
        }
    }
    ctx.player.gun_frame = st.gun_frame;
    ctx.player.gun_counter = st.gun_counter;

    if st.piloting.is_some() {
        st.pilot_time += ctx.t;
        st.drive = TankInput {
            move_x: ctx.input.move_x,
            jump: ctx.input.jump_held
                || ctx.input.jump_just_pressed
                || ctx.input.jump_button_just_pressed,
            fire: ctx.input.fire_held || ctx.input.fire_just_pressed,
            switch_gun: ctx.input.special_just_pressed,
            leave: ctx.input.melee_just_pressed,
        };
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        ctx.player.on_ladder = false;
        ctx.player.wall_dir = 0;
        ctx.player.ducking = false;
    } else {
        st.drive = TankInput::default();
        st.pilot_time = 0.0;
    }
}

/// Freezes on-foot gravity while piloting; delegates to `bronan::smash_movement` otherwise.
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    if ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.tank_bro.piloting.is_some())
    {
        ctx.player.vel = Vec2::ZERO;
        ctx.player.grounded = true;
        return Motion {
            gravity: 0.0,
            max_fall: 1.0,
        };
    }
    bronan::smash_movement(ctx, run_speed)
}

/// Fires Tank Bro's slow heavy bazooka (`TankBro.cs:28-56`):
/// muzzle `(X + 16*dir, Y + 13)`, speed `90 * dir`, `fireDelay = 1.1 s`, `gunFrame = 5`.
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let blocked = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| input_locked(b) || b.tank_bro.fire_delay > 0.0);
    let can_fire = !blocked && !ctx.player.using_special;
    let wants_fire = ctx.input.fire_held || ctx.input.fire_just_pressed;
    if !can_fire || !wants_fire {
        return true;
    }

    let dir = if ctx.player.facing < 0.0 { -1.0 } else { 1.0 };
    let origin = ctx.pos + Vec2::new(ROCKET_MUZZLE_X * dir, ROCKET_MUZZLE_Y);
    let vel = Vec2::new(ROCKET_SPEED * dir, 0.0);
    let pdef = ctx.def.projectile;

    spawn_primary_shot(
        ctx.commands,
        origin,
        vel,
        pdef,
        1,
        ctx.sprites.projectile.clone(),
        Color::WHITE,
        dir > 0.0, // `rocket_TankBro` faces left in the source sheet.
    );

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.tank_bro.fire_delay = ROCKET_FIRE_DELAY;
        b.tank_bro.gun_frame = ROCKET_GUN_FRAME;
        b.tank_bro.gun_counter = 0.0;
    }
    ctx.player.gun_frame = ROCKET_GUN_FRAME;
    ctx.player.gun_counter = 0.0;

    emit_sfx(&mut ctx.fb.sfx, Sfx::Cannon);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin,
            facing: dir,
        },
    );
    true
}

/// Starts Tank Bro's shared `meleeType = 10` uppercut / airborne meteor smash.
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    bronan::start_smash(ctx);
    true
}

/// Advances Tank Bro's `meleeType = 10` uppercut / airborne meteor smash.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    bronan::tick_smash(ctx, &TANK_SMASH);
}

/// Body sprite override during `meleeType = 10` smash.
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.tank_bro.smash.active {
        Some(BodyLook {
            sheet: None,
            cell: bronan::smash_cell(&b.tank_bro.smash),
        })
    } else {
        None
    }
}

/// Gun sprite override: hidden while piloting, smashing, climbing, or throwing
/// the beacon; renders recoil frames `0..=5` (`TankBro.cs:51-52, 238-259`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden = b.tank_bro.piloting.is_some()
        || b.tank_bro.smash.active
        || player.using_special
        || player.on_ladder
        || player.wall_dir != 0;
    let cell = if b.tank_bro.gun_frame > 0 {
        (b.tank_bro.gun_frame.clamp(0, 5) as usize, 0)
    } else if player.action == Action::DuckRun {
        (8 + (player.frame.max(0) % 8) as usize, 1)
    } else if player.action.is_run() {
        ((player.frame.max(0) % 8) as usize, 1)
    } else {
        (0, 0)
    };
    let offset = match player.action {
        Action::DuckIdle => Vec2::new(1.0, 0.0), // `gun_offset` already adds (2, -1) -> total (3, -1).
        Action::DuckRun => Vec2::new(-2.0, 0.0), // `gun_offset` adds (2, -1) -> total (0, -1).
        Action::Sprint => Vec2::X,               // `gun_offset` adds (1, 0) -> total (2, 0).
        _ => Vec2::ZERO,
    };
    GunLook {
        sheet: None,
        cell,
        size: Vec2::splat(BODY_SIZE),
        offset,
        hidden,
    }
}

/// Clears hero piloting/melee state on death without despawning any live tank.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.tank_bro;
        st.piloting = None;
        st.pilot_time = 0.0;
        st.drive = TankInput::default();
        st.eject = None;
        st.smash = SmashState::default();
        st.fire_delay = 0.0;
    }
}
