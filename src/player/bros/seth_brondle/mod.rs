//! **Seth Brondle (`id = 38`, `BrondleFly`)** — exact 1-to-1 parity module for
//! corrosive acid slime spit (`SlimeDrop`), once-per-jump 4 s insect hover,
//! ceiling hang, hand-alternating knife wall climb, and 8-way `TeleFrag` blink
//! with camera blend and permanent bloody sprite state.
//!
//! Sources:
//! - `BrondleFly.cs:1-618`:
//!   - `IsHovering` (`:46-73`): `4.0 s` duration while alive and airborne
//!   - `WallDrag` setter (`:75-91`): wall cling ends hover and resets `hasHovered`
//!   - `StartFiring` (`:102-106`): primes `fireCounter = fireRate` for immediate spit
//!   - `CanCheckClimbAlongCeiling` (`:109-112`): `checkCeilingForHangRadius = 6`
//!     around `(X, Y + headHeight)` (`headHeight = 15`), `-2` while rising; the
//!     hang itself is `TestVanDammeAnim.HitCeiling`, `RunHanging`,
//!     `CheckClimbAlongCeiling`, and `RunCheckHanging`
//!   - `AnimateHanging` (`:114-118`) & `StopLeftRightInputFromHanging` (`:120-124`):
//!     hides gun while hanging and tracks idle hang duration (`> 0.2 s` drops slime down)
//!   - `FireWeapon` (`:126-146`): muzzle `(X + dir * ((hover ? 8 : 7) + (duck ? 3 : 0)),
//!     y + (!hover && !duck ? 6 : 0) + (hanging ? -1 : 0))` (with `TestVanDammeAnim.UseFire`
//!     passing `y = Y + 8` and `ySpeed = Random.Range(-20, 20)` at `TestVanDammeAnim.cs:3021`),
//!     `vx = dir * 180 * rand(1.0..1.1) * rand(0.85..1.15) * (drop ? 0.17 : 1.0) + 0.7 * vx`,
//!     `vy = ySpeed * 1.2 + (drop ? -4 : 25) + 0.5 * max(vy, 0)`,
//!     open-mouth material (`EXTRA_MOUTH` / `EXTRA_MOUTH_BLOODY` + `EXTRA_MOUTH_GUN`) for `0.2 s`,
//!     vomit muzzle puff at `dir * ((hover ? 3 : 2) + (duck ? 3 : 0))`
//!   - `Update` (`:151-202`): `teleportCamLerp += t * 2` (`0.5 s` blend),
//!     `teleFragCooldown -= t`, `fireCounter += t * 2` while not firing,
//!     `hoverTime -= t` with `+40` `vy` boost at expiration, `openMouthTime -= t`
//!   - `CalculateMovement` (`:204-211`): horizontal hover drag `xI *= 1 - 5*t` without input
//!   - `UseSpecial` (`:233-249`): `teleFragCooldown = 0.12 s`
//!   - `PressHighFiveMelee` (`:251-255`): cancels hover before standard `BroBase` knife melee
//!   - `TeleFrag` (`:257-349`): 8-way input or facing, `80 px` range, best living enemy within
//!     `(80, 80)` and `50°`, else `SearchForOpenSpot` + living enemy within `(32, 32)` of open
//!     spot; target dies (`500` force both axes, `GibNow`), hero becomes bloody (`EXTRA_BLOODY`)
//!     until bro change, spawns `teleportOutAnimation` (`BrondleFly_teleport`) and
//!     `teleportInAnimation` (`BrondleFly_teleport In`), ammo `-1` only if `|dx| > 16 || |dy| > 16`,
//!     `vx = 0`, Up held gives `vy = 120` & `jumpTime = 0.1` else `vy = 0`
//!   - `SearchForOpenSpot` (`:351-395`): up to `5` cells up, then up to `6` cells back toward
//!     the hero, snapping down up to `32 px` to solid ground while guaranteeing the hero feet box
//!     never overlaps a solid cell
//!   - `AnimateWallClimb` (`:397-452`): `(12 + clamp(FL, 0, 4), 2)` / `(22 + clamp(FL, 0, 4), 2)`
//!     for `FL < 8` (`frameRate = 0.0222 / 0.0225`), boost `160` at `FL == 8`, then
//!     `(16 + n, 2)` / `(26 + n, 2)` for `FL >= 8`
//!   - `AirJump` (`:454-489`): second Jump press in the air (`> 0.05 s` after jump) starts
//!     `4 s` hover (`vy *= 0.4`); third Jump press cancels hover with `vy += 90`
//!   - `ApplyFallingGravity` (`:505-515`): hover damps `vy *= 1 - 12*t` (zero gravity)
//!   - `AddSpeedLeft` / `AddSpeedRight` (`:517-537`): hover lateral accel `±speed*t` with `1 - 3*t` drag
//!   - `GetFollowPosition` (`:520-528`): lerps camera from `teleportPos` to current pos by `teleportCamLerp`
//!   - `Death` (`:530-534`), `AnimateHovering` (`:551-556`, cells `(23 + FL % 6, 6)` at `0.033 s`),
//!     `Land` (`:558-563`)
//! - `SlimeDrop.cs:1-200` & `SlimeGroundCover.cs:1-127`:
//!   - Prefab `SlimeDrop`: `life = 0.55`, `damage = 5`, `extraUnitDamage = 6` (`11` unit damage),
//!     `projectileSize = 3` (`×2` for player units), `gravityM = 1800`, `slimeGroundDamage = 5`,
//!     `slimeTouchGroundDamage = 2` (second cell), `affectScenery = 0`
//!   - `AdjustProjectileValues` (`SlimeDrop.cs:145-151`): `xI *= 1 - t`, `yI *= 1 - t`,
//!     `yI -= gravityM * clamp(life, 0, 1) * t`, `gravityM += 150 * t`
//! - `TestVanDammeAnim.cs:3505-3521` (`AnimateSpecial`: `FL == 4` invokes `UseSpecial`),
//!   `TestVanDammeAnim.cs:3708-3735, 7296-7348` (`AnimateHanging` / `RunHanging`).
//! - Prefab `BrondleFly` (`originalSpecialAmmo = 6`, `fireRate = 0.25`, `headHeight = 15`,
//!   `checkCeilingForHangRadius = 6`, `teleportOutAnimation`/`teleportInAnimation` `64×32 × 7`
//!   @ `0.02 s` offset `(6.42, 14.8)`, `mouth` `32×32` @ `0.0334 s`).
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`TestVanDammeAnim.cs:3023`, no wildlife entities)
//! - `SatanMiniboss` reduced 50-dmg telefrag branch (`BrondleFly.cs:316-318`, no `SatanMiniboss` type)
//! - `SlimeGroundCover` lingering acid puddle doodad (`SlimeGroundCover.cs`, ground corrosion
//!   applied directly on impact as `5` primary + `2` second-cell damage)

mod movement;
mod slime;
mod telefrag;

use bevy::prelude::*;

use crate::audio::Sfx;
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::vfx::VfxEvent;

use super::super::movement::{body_frame_with_flags, wall_climb_frame, wall_drag_frame};
use super::super::{Action, ActiveSpecialBuffs, BODY_SIZE, Player};
use super::{BodyLook, BroCtx, GunLook, Motion};

pub use movement::lower_hanging_body;
pub(crate) use movement::{hit_ceiling, run_movement};
pub(crate) use slime::{burst_slime, run_primary, slime_damage_cell, step_slime_shot};
pub(crate) use telefrag::run_special;

/// Index into `PlayerSprites.extra` for `BrondleFly_anim Bloody` (`bros/38_bloody.rgba`).
pub const EXTRA_BLOODY: usize = 0;
/// Index into `PlayerSprites.extra` for `BrondleFly_anim_mouth` (`bros/38_mouth.rgba`).
pub const EXTRA_MOUTH: usize = 1;
/// Index into `PlayerSprites.extra` for `BrondleFly_anim_mouth Bloody` (`bros/38_mouth_bloody.rgba`).
pub const EXTRA_MOUTH_BLOODY: usize = 2;
/// Index into `PlayerSprites.extra` for `BrondleFly_mouth_anim` (`bros/38_mouth_gun.rgba`).
pub const EXTRA_MOUTH_GUN: usize = 3;
/// Index into `PlayerSprites.extra` for `BrondleFly_teleport In` (`bros/38_teleport_in.rgba`).
pub const EXTRA_TELEPORT_IN: usize = 4;

/// `BrondleFly.cs:58` hover duration (`4.0 s`).
const HOVER_DURATION: f32 = 4.0;
/// `BrondleFly.cs:554` hover animation step (`0.033 s`).
const HOVER_FRAME_RATE: f32 = 0.033;
/// `BrondleFly.cs:467` initial vertical velocity damping on hover start.
const HOVER_START_VY_MULT: f32 = 0.4;
/// `BrondleFly.cs:513` hover vertical velocity damping rate (`1 - 12*t`).
const HOVER_VY_DAMP: f32 = 12.0;
/// `BrondleFly.cs:209` hover horizontal drag without input (`1 - 5*t`).
const HOVER_VX_IDLE_DAMP: f32 = 5.0;
/// `BrondleFly.cs:524, 535` hover horizontal drag with input (`1 - 3*t`).
const HOVER_VX_MOVE_DAMP: f32 = 3.0;
/// `BrondleFly.cs:478` vertical boost when cancelling hover with a 3rd Jump press.
const HOVER_CANCEL_VY: f32 = 90.0;
/// `BrondleFly.cs:178` vertical boost when hover expires naturally.
const HOVER_END_VY: f32 = 40.0;
/// `BrondleFly.cs:456` minimum delay after ground/wall jump before `AirJump` triggers hover.
const AIR_JUMP_DELAY: f32 = 0.05;

/// `BrondleFly` prefab `checkCeilingForHangRadius = 6`, `headHeight = 15`.
const CEILING_HANG_RADIUS: f32 = 6.0;
const HEAD_HEIGHT: f32 = 15.0;
/// `RunHanging`: Up or Jump presses the hero against the ceiling.
const HANG_PRESS_VY: f32 = 20.0;
/// `RunHanging`: `hangGrace` that Up or Jump leaves behind.
const HANG_PRESS_GRACE: f32 = 0.1;
/// `hangGraceTime`: time to reach the ceiling beyond the lower edge of a wall.
const HANG_GRACE: f32 = 0.3;
/// `RunCheckHanging`: rise to that ceiling and slowest fall beside it.
const HANG_REACH_VY: f32 = 150.0;
const HANG_REACH_MAX_FALL: f32 = -50.0;
/// `BrondleFly.cs:132`: a hanging Seth spits forward this long after he has held
/// a direction and drops the slime otherwise.
const HANG_AIM_TIME: f32 = 0.2;

/// `FireWeapon` spits 1 px lower. One more px makes up for the head of the port,
/// which is 1 px lower than `HEAD_HEIGHT`, and one keeps the box of the slime,
/// which was a ray, clear of the ceiling.
const HANG_MUZZLE_DROP: f32 = 3.0;

/// Movement without gravity.
const FLOAT: Motion = Motion {
    gravity: 0.0,
    max_fall: 1.0,
};

/// `BrondleFly.cs:130-133` & `SlimeDrop` prefab constants.
const SLIME_BASE_SPEED: f32 = 180.0; // 150 * 1.2
const SLIME_DROP_VX_MULT: f32 = 0.17;
const SLIME_VY_NORMAL: f32 = 25.0;
const SLIME_VY_DROP: f32 = -4.0;
const SLIME_EXTRA_UNIT_DAMAGE: i32 = 6;
const SLIME_GROUND_DAMAGE: i32 = 5;
/// `slimeTouchGroundDamage`.
const SLIME_TOUCH_DAMAGE: i32 = 2;
const SLIME_GRAVITY_GROWTH: f32 = 150.0;
const OPEN_MOUTH_DURATION: f32 = 0.2;
const MOUTH_FRAME_RATE: f32 = 0.0334;
const MOUTH_FRAMES: i32 = 4;

/// `BrondleFly.cs:238, 269-349` `TeleFrag` constants.
const TELEFRAG_COOLDOWN: f32 = 0.12;
const TELEFRAG_RANGE: f32 = 80.0;
const TELEFRAG_MAX_ANGLE_DEG: f32 = 50.0;
const TELEFRAG_FALLBACK_ENEMY_RANGE: f32 = 32.0;
const TELEFRAG_FREE_DIST: f32 = 16.0;
const TELEFRAG_DAMAGE: i32 = 500;
const TELEFRAG_FORCE: f32 = 500.0;
const TELEFRAG_STRIKE_HALF: Vec2 = Vec2::new(4.0, 4.0);
const TELEFRAG_UP_VY: f32 = 120.0;
const TELEFRAG_UP_JUMP_HOLD: f32 = 0.1;
const TELEFRAG_CAM_BLEND_RATE: f32 = 2.0; // 0.5 s blend
const TELEPORT_FX_FRAMES: u32 = 7;
const TELEPORT_FX_DURATION: f32 = 0.14; // 7 frames @ 0.02 s
const TELEPORT_FX_OFFSET: Vec2 = Vec2::new(6.42, 14.8);
const TELEPORT_FX_SIZE: Vec2 = Vec2::new(64.0, 32.0);
const OPEN_SPOT_UP_STEPS: usize = 5;
const OPEN_SPOT_BACK_STEPS: usize = 6;
const OPEN_SPOT_GROUND_SNAP: f32 = 32.0;

/// Marker component attached to Seth Brondle's `SlimeDrop` primary shots
/// (`SlimeDrop.cs:1-200`), stepped by [`step_slime_shot`] in `update_bullets`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SlimeShot;

/// Per-bro runtime state for Seth Brondle (`id = 38`, `BrondleFly.cs`).
#[derive(Debug, Clone, PartialEq)]
pub struct SethBrondleState {
    pub hovering: bool,
    pub hovered: bool,
    pub hover_time: f32,
    pub hover_frame: i32,
    pub hover_counter: f32,
    pub mouth_time: f32,
    pub bloody: bool,
    pub hanging: bool,
    /// `wasHangingMoving`.
    pub crawling: bool,
    /// `hangGrace`.
    pub hang_grace: f32,
    /// Time left of [`HANG_AIM_TIME`].
    pub hang_aim: f32,
    pub blink_cooldown: f32,
    pub camera_from: Vec2,
    pub camera_lerp: f32,
    pub(crate) mouth_frame: i32,
    pub(crate) mouth_counter: f32,
    pub(crate) jump_cooldown: f32,
    /// Side of the wall that he pushes against (`constrainedLeft`, `constrainedRight`).
    pub(crate) wall_side: i32,
    pub(crate) was_grounded: bool,
    pub(crate) was_coyote: bool,
    pub(crate) prev_vel_x: f32,
    pub(crate) wall_climbed: f32,
}

impl Default for SethBrondleState {
    fn default() -> Self {
        Self {
            hovering: false,
            hovered: false,
            hover_time: 0.0,
            hover_frame: 0,
            hover_counter: 0.0,
            mouth_time: 0.0,
            bloody: false,
            hanging: false,
            crawling: false,
            hang_grace: 0.0,
            hang_aim: 0.0,
            blink_cooldown: 0.0,
            camera_from: Vec2::ZERO,
            camera_lerp: 1.0,
            mouth_frame: 0,
            mouth_counter: 0.0,
            jump_cooldown: 0.0,
            wall_side: 0,
            was_grounded: false,
            was_coyote: false,
            prev_vel_x: 0.0,
            wall_climbed: 0.0,
        }
    }
}

/// Environment bundle passed to [`step_slime_shot`] from `update_bullets`.
pub(crate) struct SlimeEnv<'a, 'w, 's> {
    pub commands: &'a mut Commands<'w, 's>,
    pub grid: &'a mut TerrainGrid,
    pub terrain_hp: Option<&'a mut TerrainHealth>,
    pub dirty: Option<&'a mut TerrainDirty>,
    pub sfx: Option<&'a mut Messages<Sfx>>,
    pub vfx: Option<&'a mut Messages<VfxEvent>>,
}

/// Blended camera follow target during Seth Brondle's `0.5 s` teleport camera lerp
/// (`BrondleFly.GetFollowPosition`, `BrondleFly.cs:520-528`).
pub(crate) fn camera_follow_pos(b: &ActiveSpecialBuffs, raw_feet: Vec2) -> Vec2 {
    let st = &b.seth_brondle;
    if st.camera_lerp < 1.0 {
        st.camera_from.lerp(raw_feet, st.camera_lerp)
    } else {
        raw_feet
    }
}

fn with_state<R>(ctx: &mut BroCtx, f: impl FnOnce(&mut BroCtx, &mut SethBrondleState) -> R) -> R {
    let mut st = ctx
        .fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.seth_brondle))
        .unwrap_or_default();
    let out = f(ctx, &mut st);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.seth_brondle = st;
    }
    out
}

/// Per-frame passive timer tick before input/movement (`BrondleFly.Update`,
/// `BrondleFly.cs:151-202`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    with_state(ctx, |ctx, st| {
        if st.camera_lerp < 1.0 {
            st.camera_lerp = (st.camera_lerp + ctx.t * TELEFRAG_CAM_BLEND_RATE).clamp(0.0, 1.0);
        }
        if st.blink_cooldown > 0.0 {
            st.blink_cooldown = (st.blink_cooldown - ctx.t).max(0.0);
        }
        if st.jump_cooldown > 0.0 {
            st.jump_cooldown = (st.jump_cooldown - ctx.t).max(0.0);
        }
        st.hang_grace = (st.hang_grace - ctx.t).max(0.0);
        st.hang_aim = (st.hang_aim - ctx.t).max(0.0);
        if st.hanging && ctx.input.fire_held && ctx.input.move_x != 0.0 {
            st.hang_aim = HANG_AIM_TIME;
        }
        if st.mouth_time > 0.0 {
            st.mouth_time = (st.mouth_time - ctx.t).max(0.0);
            st.mouth_counter += ctx.t;
            while st.mouth_counter >= MOUTH_FRAME_RATE {
                st.mouth_counter -= MOUTH_FRAME_RATE;
                st.mouth_frame = (st.mouth_frame + 1) % MOUTH_FRAMES;
            }
        }
        // Snapshot pre-movement flags so `run_movement` knows whether `update.rs`
        // just consumed this frame's Jump press for a ground/coyote/wall jump.
        st.was_grounded = ctx.player.grounded;
        st.was_coyote = ctx.player.coyote > 0.0;
        st.prev_vel_x = ctx.player.vel.x;

        if ctx.player.grounded || ctx.player.on_ladder {
            // `BrondleFly.Land` / non-Jumping reset (`BrondleFly.cs:182-186, 558-563`).
            st.hovering = false;
            st.hover_time = 0.0;
            st.hovered = false;
            st.hanging = false;
        }
        if ctx.player.action == Action::WallClimb {
            st.wall_climbed = (ctx.pos.y + ctx.def.knife_climb_stab_height
                - ctx.player.last_knife_stab_y)
                .max(0.0);
        }
    });
}

/// `BrondleFly.PressHighFiveMelee` (`BrondleFly.cs:251-255`): stops hover and
/// falls through (`false`) to the standard `BroBase` combat knife (`uses_knife`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |_ctx, st| {
        st.hovering = false;
        st.hover_time = 0.0;
        st.hanging = false;
    });
    false
}

/// Body sprite override: handles bloody / open-mouth extra sheets, hover cells
/// `(23 + FL % 6, 6)`, ceiling hang cells `(11 + FL % 12, 3)` / `(23 + clamp(FL, 0, 5), 3)`,
/// and wall-climb cells `(12/22 + clamp(FL, 0, 4), 2)` / `(16/26 + n, 2)`.
pub(crate) fn body_look(b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    let st = &b.seth_brondle;
    let sheet = match (st.mouth_time > 0.0, st.bloody) {
        (true, true) => Some(EXTRA_MOUTH_BLOODY),
        (true, false) => Some(EXTRA_MOUTH),
        (false, true) => Some(EXTRA_BLOODY),
        (false, false) => None,
    };
    if sheet.is_none() && !st.hovering && !st.hanging {
        return None;
    }
    let cell = if b.rambro_knife_active {
        super::rambro::knife_body_frame(b)
    } else if player.using_special {
        (17 + player.frame.clamp(0, 7) as usize, 4)
    } else if st.hanging {
        if st.crawling {
            (11 + (player.frame.max(0) % 12) as usize, 3)
        } else {
            (23 + player.frame.clamp(0, 5) as usize, 3)
        }
    } else if st.hovering {
        (23 + st.hover_frame.rem_euclid(6) as usize, 6)
    } else {
        match player.action {
            Action::WallDrag => wall_drag_frame(player.frame, player.knife_hand, player.vel.y),
            Action::WallClimb => wall_climb_frame(player.frame, player.knife_hand, st.wall_climbed),
            _ => body_frame_with_flags(player.action, player.frame, player.vel, true),
        }
    };
    Some(BodyLook { sheet, cell })
}

/// Gun sprite override (C5): hidden during knife melee, special, ladder, wall climb,
/// hang, and non-spitting hover; swaps to `EXTRA_MOUTH_GUN` while open-mouth (`0.2 s`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let st = &b.seth_brondle;
    let spitting = st.mouth_time > 0.0;
    let hidden = b.rambro_knife_active
        || player.using_special
        || player.on_ladder
        || player.wall_dir != 0
        || st.hanging
        || (st.hovering && !spitting);
    if spitting {
        return GunLook {
            sheet: Some(EXTRA_MOUTH_GUN),
            cell: (st.mouth_frame.rem_euclid(MOUTH_FRAMES) as usize, 0),
            size: Vec2::splat(BODY_SIZE),
            offset: Vec2::ZERO,
            hidden,
        };
    }
    let cell = if player.gun_frame > 0 {
        (player.gun_frame.clamp(0, 3) as usize, 0)
    } else if player.action == Action::DuckRun {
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

/// `BrondleFly.Death` (`BrondleFly.cs:530-534`): stops hover, hang, and mouth overlay.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    with_state(ctx, |_ctx, st| {
        st.hovering = false;
        st.hover_time = 0.0;
        st.hovered = false;
        st.hanging = false;
        st.mouth_time = 0.0;
    });
}
