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

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::audio::{Sfx, emit_sfx};
use crate::input::PlayerInput;
use crate::level::LevelData;
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, PendingBlockCollapse, PendingBridgeCollapse, TerrainDirty, TerrainGrid,
    TerrainHealth, collides_solid_centered, damage_terrain_cell, schedule_bridge_crumble,
    schedule_collapse_above, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::{
    body_frame_with_flags, solid_above, wall_climb_frame, wall_drag_frame,
};
use super::super::specials::TeleportFx;
use super::super::weapons::spawn_primary_shot;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, BULLET_ANIM_RATE, Bullet, GRAVITY, Player, TERRAIN_HALF,
    Z_BULLET,
};
use super::{BodyLook, BroCtx, GunLook, Motion, ShotOutcome, spawn_strike};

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
const SLIME_SECOND_CELL_DAMAGE: i32 = 2;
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
    pub(crate) was_wall_dir: i32,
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
            was_wall_dir: 0,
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
    pub bridges: Option<&'a mut PendingBridgeCollapse>,
    pub collapses: Option<&'a mut PendingBlockCollapse>,
    pub level: Option<&'a LevelData>,
    pub sfx: Option<&'a mut Messages<Sfx>>,
    pub vfx: Option<&'a mut Messages<VfxEvent>>,
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0x5345_5448;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

fn spot_is_open(grid: &TerrainGrid, feet: Vec2) -> bool {
    let world = grid.world_size();
    if world.x <= 0.0
        || world.y <= 0.0
        || feet.x < TERRAIN_HALF.x
        || feet.x > world.x - TERRAIN_HALF.x
        || feet.y < 0.0
        || feet.y + TERRAIN_HALF.y * 2.0 > world.y
    {
        return false;
    }
    !collides_solid_centered(grid, feet + Vec2::new(0.0, TERRAIN_HALF.y), TERRAIN_HALF)
}

fn snap_down_to_ground(grid: &TerrainGrid, feet: Vec2, max_drop: f32) -> Vec2 {
    if grid.width == 0 || grid.height == 0 {
        return feet;
    }
    let col = ((feet.x + TILE * 0.5) / TILE).floor() as i32;
    if col < 0 || col >= grid.width as i32 {
        return feet;
    }
    let start_row =
        (((feet.y + 1.0 + TILE * 0.5) / TILE).floor() as i32).clamp(0, grid.height as i32 - 1);
    let min_y = feet.y - max_drop;
    for row in (0..=start_row).rev() {
        let top = row as f32 * TILE + TILE * 0.5;
        if top < min_y {
            break;
        }
        if grid.is_solid(col, row) && top <= feet.y + 1.0 {
            let snapped = Vec2::new(feet.x, top);
            if spot_is_open(grid, snapped) {
                return snapped;
            }
            break;
        }
    }
    feet
}

/// Searches for a free teleport destination around `target` (`BrondleFly.SearchForOpenSpot`,
/// `BrondleFly.cs:351-395`): tries up to `5` cells up, then up to `6` cells back toward the
/// hero along `-dir`, snapping down up to `32 px` to solid ground.
///
/// Guarantees that any returned `Some(pos)` keeps the full hero feet box
/// (`TERRAIN_HALF` centered at `pos + (0, TERRAIN_HALF.y)`) strictly outside solid cells.
pub fn find_open_spot(grid: &TerrainGrid, target: Vec2, dir: Vec2) -> Option<Vec2> {
    let d = if dir.length_squared() > 1e-6 {
        dir.normalize()
    } else {
        Vec2::X
    };
    let mut pos = target;
    let mut found = false;
    for _ in 0..OPEN_SPOT_UP_STEPS {
        if spot_is_open(grid, pos) {
            found = true;
            break;
        }
        pos.y += TILE;
    }
    if !found {
        for step in 1..=OPEN_SPOT_BACK_STEPS {
            let cand = target - d * (step as f32 * TILE);
            if spot_is_open(grid, cand) {
                pos = cand;
                found = true;
                break;
            }
        }
    }
    if !found {
        return None;
    }
    let snapped = snap_down_to_ground(grid, pos, OPEN_SPOT_GROUND_SNAP);
    if spot_is_open(grid, snapped) {
        Some(snapped)
    } else if spot_is_open(grid, pos) {
        Some(pos)
    } else {
        None
    }
}

/// `BrondleFly.CanCheckClimbAlongCeiling`: solid ground touches the head.
fn can_hang(ctx: &BroCtx) -> bool {
    let radius = CEILING_HANG_RADIUS - if ctx.player.vel.y > 0.0 { 2.0 } else { 0.0 };
    let head = ctx.pos + Vec2::new(0.0, HEAD_HEIGHT);
    let cell = |v: f32| ((v + TILE * 0.5) / TILE).floor() as i32;
    let touches = |col: i32, row: i32| {
        let center = Vec2::new(col as f32, row as f32) * TILE;
        let gap = ((head - center).abs() - TILE * 0.5).max(Vec2::ZERO);
        ctx.grid.is_solid(col, row) && gap.length() <= radius
    };
    !ctx.player.using_special
        && ctx.input.move_y >= 0.0
        && (cell(head.y - radius)..=cell(head.y + radius))
            .any(|row| (cell(head.x - radius)..=cell(head.x + radius)).any(|col| touches(col, row)))
}

/// Whether the ground above starts less than `reach` over the chest, `dx` aside.
fn ceiling_above(ctx: &BroCtx, dx: f32, reach: f32) -> bool {
    solid_above(ctx.grid, ctx.pos + Vec2::new(dx, 5.0), reach)
}

/// `TestVanDammeAnim.HitCeiling`: Up or Jump grabs the ceiling, and so does a
/// hero who has just swung off a wall.
pub(crate) fn hit_ceiling(b: &mut ActiveSpecialBuffs, player: &Player, input: &PlayerInput) {
    let st = &mut b.seth_brondle;
    let up = input.move_y > 0.0 || input.jump_held;
    if st.hang_grace > 0.0 || (up && input.move_y >= 0.0 && !player.using_special) {
        st.hanging = true;
        st.hovering = false;
        st.hover_time = 0.0;
        st.hovered = false;
    }
}

/// `TestVanDammeAnim.RunHanging`. Returns `false` when Seth lets go.
fn run_hanging(ctx: &mut BroCtx, st: &mut SethBrondleState, run_speed: f32) -> bool {
    let up = ctx.input.move_y > 0.0 || ctx.input.jump_held;
    // `StopLeftRightInputFromHanging`.
    let crawls = ctx.input.move_x != 0.0 && !ctx.input.fire_held;
    let player = &mut *ctx.player;
    player.jump_hold = 0.0;
    player.vel.y = if up { HANG_PRESS_VY } else { 0.0 };
    let pull = match player.frame.rem_euclid(6) {
        0 => 0.0,
        1 => 0.8,
        _ => 0.6,
    };
    let drag = if crawls { 8.0 } else { 17.0 };
    player.vel.x =
        player.vel.x.clamp(-pull * run_speed, pull * run_speed) * (1.0 - drag * ctx.t).max(0.0);
    // `AnimateHanging`.
    player.frame_rate = if crawls { 0.0667 } else { 0.045 };
    if st.crawling && !crawls {
        player.frame = 0;
        player.frame_counter = 0.0;
    }
    st.crawling = crawls;
    if up {
        st.hang_grace = HANG_PRESS_GRACE;
    }
    if !can_hang(ctx) {
        st.hang_grace = 0.0;
        return false;
    }
    ceiling_above(ctx, 4.0, HEAD_HEIGHT) || ceiling_above(ctx, -4.0, HEAD_HEIGHT)
}

/// `AnimateHanging` calls `SetSpriteOffset(0, -2)`; one more px makes up for the
/// head of the port, which is 1 px lower than [`HEAD_HEIGHT`].
pub fn lower_hanging_body(
    buffs: Res<ActiveSpecialBuffs>,
    mut bodies: Query<&mut Anchor, With<Player>>,
) {
    let lower = if buffs.seth_brondle.hanging { 3.0 } else { 0.0 };
    for mut anchor in &mut bodies {
        anchor.set_if_neq(Anchor(Vec2::new(0.0, lower / BODY_SIZE)));
    }
}

/// Swings Seth round the lower edge of a wall onto the ceiling beyond it
/// (`CheckClimbAlongCeiling`, `RunCheckHanging`). Returns `true` while he rises.
fn reach_ceiling(ctx: &mut BroCtx, st: &mut SethBrondleState, left_wall: bool) -> bool {
    let dir = ctx.input.move_x;
    if left_wall && can_hang(ctx) {
        let up = ctx.input.move_y > 0.0 || ctx.input.jump_held;
        let side = dir * (TERRAIN_HALF.x + 4.0);
        if up && ceiling_above(ctx, 0.0, HEAD_HEIGHT + 16.0) {
            st.hang_grace = HANG_GRACE * 1.33;
            ctx.player.vel.y = 50.0;
        } else if dir != 0.0 && ceiling_above(ctx, side, HEAD_HEIGHT + 14.0) {
            st.hang_grace = HANG_GRACE;
            let low = ceiling_above(ctx, side, HEAD_HEIGHT - 5.0);
            ctx.player.vel.y = if low { 0.0 } else { 50.0 };
        }
    }
    if st.hang_grace <= 0.0
        || dir == 0.0
        || st.wall_side != 0
        || !can_hang(ctx)
        || !ceiling_above(ctx, dir * (TERRAIN_HALF.x + 1.0), HEAD_HEIGHT + 5.0)
    {
        return false;
    }
    let slowest = if ceiling_above(ctx, dir * 4.0, HEAD_HEIGHT + 5.0) {
        HANG_REACH_VY
    } else {
        HANG_REACH_MAX_FALL
    };
    ctx.player.vel.y = (ctx.player.vel.y - GRAVITY * ctx.t).max(slowest);
    true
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
        st.was_wall_dir = ctx.player.wall_dir;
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

/// Hover, ceiling hang, and custom wall-climb cadence (`BrondleFly.cs:75-124,
/// 168-211, 397-556`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    with_state(ctx, |ctx, st| {
        let jump_pressed = ctx.input.jump_just_pressed || ctx.input.jump_button_just_pressed;

        // Detect a ground/coyote/wall jump that `update.rs` just executed this frame
        // (`BrondleFly.cs:456`: `Time.time - lastJumpTime > 0.05f`).
        let just_jumped_from_surface = ((st.was_grounded || st.was_coyote) && !ctx.player.grounded)
            || (st.was_wall_dir != 0 && ctx.player.wall_dir == 0 && jump_pressed);
        if just_jumped_from_surface {
            st.jump_cooldown = AIR_JUMP_DELAY;
        }

        let push = ctx.input.move_x as i32;
        let wall_side = i32::from(ctx.grid.wall_touching(ctx.pos, TERRAIN_HALF, push)) * push;
        let left_wall = std::mem::replace(&mut st.wall_side, wall_side) != 0 && wall_side == 0;

        // `BrondleFly.WallDrag` setter (`BrondleFly.cs:75-91`): wall cling ends hover
        // and refreshes `hovered` so Seth can hover again after wall-jumping.
        if ctx.player.wall_dir != 0 {
            st.hovering = false;
            st.hover_time = 0.0;
            st.hovered = false;
            st.hanging = false;
            if ctx.player.action == Action::WallClimb {
                // `BrondleFly.AnimateWallClimb` (`BrondleFly.cs:400-445`):
                // 160 px/s boost on FL8 and 0.0225 s cadence for FL < 8 (!= 1).
                if ctx.player.frame == 8 && ctx.player.vel.y > 160.0 {
                    ctx.player.vel.y = 160.0;
                }
                if ctx.player.frame < 8 && ctx.player.frame != 1 {
                    ctx.player.frame_rate = 0.0225;
                }
                st.wall_climbed = (ctx.pos.y + ctx.def.knife_climb_stab_height
                    - ctx.player.last_knife_stab_y)
                    .max(0.0);
            }
            return Motion::default();
        }

        if ctx.player.grounded || ctx.player.on_ladder {
            st.hovering = false;
            st.hover_time = 0.0;
            st.hovered = false;
            st.hanging = false;
            return Motion::default();
        }

        if st.hanging {
            st.hanging = run_hanging(ctx, st, run_speed);
            return FLOAT;
        }
        if reach_ceiling(ctx, st, left_wall) {
            return FLOAT;
        }

        // --- Hover (`BrondleFly.AirJump`, `BrondleFly.cs:454-489`). ---
        if jump_pressed && !just_jumped_from_surface && st.jump_cooldown <= 0.0 {
            if !st.hovered {
                st.hovered = true;
                st.hovering = true;
                st.hover_time = HOVER_DURATION;
                st.hover_frame = 0;
                st.hover_counter = 0.0;
                ctx.player.jump_hold = 0.0;
                ctx.player.jump_buffer = 0.0;
                ctx.player.vel.y *= HOVER_START_VY_MULT;
                emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
            } else if st.hovering && st.hover_time > 0.0 {
                st.hovering = false;
                st.hover_time = 0.0;
                ctx.player.jump_buffer = 0.0;
                ctx.player.vel.y += HOVER_CANCEL_VY;
                emit_sfx(&mut ctx.fb.sfx, Sfx::Jump);
            }
        }

        if st.hovering {
            st.hover_time -= ctx.t;
            if st.hover_time <= 0.0 {
                st.hovering = false;
                st.hover_time = 0.0;
                ctx.player.vel.y += HOVER_END_VY;
                return Motion::default();
            }
            // `BrondleFly.ApplyFallingGravity` (`BrondleFly.cs:513`): `yI *= 1 - 12*t`.
            ctx.player.vel.y *= (1.0 - HOVER_VY_DAMP * ctx.t).max(0.0);
            // `BrondleFly.CalculateMovement` / `AddSpeedLeft` / `AddSpeedRight`.
            if ctx.input.move_x == 0.0 {
                ctx.player.vel.x *= (1.0 - HOVER_VX_IDLE_DAMP * ctx.t).max(0.0);
            } else {
                ctx.player.vel.x = (st.prev_vel_x + ctx.input.move_x.signum() * run_speed * ctx.t)
                    * (1.0 - HOVER_VX_MOVE_DAMP * ctx.t).max(0.0);
            }
            // `BrondleFly.AnimateHovering` (`BrondleFly.cs:551-556`): 0.033 s cadence.
            st.hover_counter += ctx.t;
            while st.hover_counter >= HOVER_FRAME_RATE {
                st.hover_counter -= HOVER_FRAME_RATE;
                st.hover_frame += 1;
            }
            return FLOAT;
        }

        Motion::default()
    })
}

/// Primary weapon: corrosive `SlimeDrop` spit (`BrondleFly.FireWeapon`,
/// `BrondleFly.cs:102-146, 164-167`, `SlimeDrop.cs:1-200`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let fire_rate = ctx.def.fire_rate.max(0.033);
    let knife_active = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.rambro_knife_active);
    let can_fire = !ctx.player.using_special && !knife_active;
    let fire = can_fire && ctx.input.fire_held;

    if !fire {
        // `BrondleFly.Update` (`BrondleFly.cs:164-167`): fast recharge when not firing.
        if ctx.player.fire_counter < fire_rate {
            ctx.player.fire_counter = (ctx.player.fire_counter + ctx.t * 2.0).min(fire_rate);
        }
        return true;
    }

    if !ctx.player.was_fire || ctx.input.fire_just_pressed {
        // `BrondleFly.StartFiring` (`BrondleFly.cs:102-106`): immediate first spit.
        ctx.player.fire_counter = fire_rate;
    }
    ctx.player.fire_counter += ctx.t;
    let mut shots = 0usize;
    while ctx.player.fire_counter >= fire_rate {
        ctx.player.fire_counter -= fire_rate;
        shots += 1;
    }

    with_state(ctx, |ctx, st| {
        for _ in 0..shots {
            let dir = ctx.player.facing;
            let hovering = st.hovering;
            let ducking = ctx.player.ducking;
            let hanging = st.hanging;
            let drop_down = ctx.input.move_y < 0.0 || (hanging && st.hang_aim <= 0.0);

            // `BrondleFly.FireWeapon` (`BrondleFly.cs:128-129`) + `TestVanDammeAnim.UseFire` (`y = Y + 8`).
            let spawn_x = ctx.pos.x
                + dir * (if hovering { 8.0 } else { 7.0 } + if ducking { 3.0 } else { 0.0 });
            let spawn_y = ctx.pos.y
                + 8.0
                + if !hovering && !ducking { 6.0 } else { 0.0 }
                + if hanging { -HANG_MUZZLE_DROP } else { 0.0 };

            let r_mult = 1.0 + next_unit(ctx.rng) * 0.1; // 1.0..1.1
            let r_spread = 0.85 + next_unit(ctx.rng) * 0.3; // 0.85..1.15
            let y_jitter = (next_unit(ctx.rng) * 2.0 - 1.0) * 20.0 * 1.2; // Random.Range(-20, 20) * 1.2
            let vx = dir
                * SLIME_BASE_SPEED
                * r_mult
                * r_spread
                * if drop_down { SLIME_DROP_VX_MULT } else { 1.0 }
                + ctx.player.vel.x * 0.7;
            let vy = y_jitter
                + if drop_down {
                    SLIME_VY_DROP
                } else {
                    SLIME_VY_NORMAL
                }
                + ctx.player.vel.y.max(0.0) * 0.5;

            // `SlimeDrop.Awake` + `SlimeDrop.HitUnits` (`SlimeDrop.cs:39, 65-69`):
            // `unitDamage = damage (5) + extraUnitDamage (6) = 11`, player hit size `3 * 2 = 6`.
            let mut pdef = ctx.def.projectile;
            pdef.damage += SLIME_EXTRA_UNIT_DAMAGE;
            pdef.size *= 2.0;

            let shot = spawn_primary_shot(
                ctx.commands,
                Vec2::new(spawn_x, spawn_y),
                Vec2::new(vx, vy),
                pdef,
                1,
                ctx.sprites.projectile.clone(),
                Color::WHITE,
                dir < 0.0,
            );
            ctx.commands.entity(shot).insert(SlimeShot);

            // Open-mouth animation for `0.2 s` (`BrondleFly.cs:134-143`).
            st.mouth_time = OPEN_MOUTH_DURATION;
            st.mouth_frame = 0;
            st.mouth_counter = 0.0;
            ctx.player.gun_frame = 3;
            ctx.player.gun_counter = 0.0;

            // Vomit muzzle puff & spit audio (`BrondleFly.cs:144-145, 213-231`).
            let puff_x = ctx.pos.x
                + dir * (if hovering { 3.0 } else { 2.0 } + if ducking { 3.0 } else { 0.0 });
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::MuzzleFlash {
                    pos: Vec2::new(puff_x, spawn_y),
                    facing: dir,
                },
            );
            emit_sfx(&mut ctx.fb.sfx, Sfx::BroPrimary);
        }
    });

    true
}

/// Damages a single solid terrain cell from `SlimeShot` impact (`SlimeDrop.cs:56-59, 86-90`).
fn slime_damage_cell(env: &mut SlimeEnv, tx: usize, ty: usize, hit_pos: Vec2, damage: i32) {
    if tx >= env.grid.width || ty >= env.grid.height {
        return;
    }
    let raw = env.grid.raw(tx as i32, ty as i32);
    if raw == 16 {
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
            super::super::BarrelExplosion {
                timer: 0.24,
                radius,
                damage: 25,
                fire,
            },
            Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
        ));
        if let Some(vfx) = env.vfx.as_deref_mut() {
            vfx.write(VfxEvent::BarrelSparks {
                pos: Vec2::new(tx as f32 * TILE, ty as f32 * TILE),
            });
        }
        return;
    }
    let Some(hp) = env.terrain_hp.as_deref_mut() else {
        return;
    };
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
            if let Some(sfx) = env.sfx.as_deref_mut() {
                sfx.write(if wood {
                    Sfx::TileBreakWood
                } else if matches!(raw, 2 | 8 | 21) {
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
        CellDamageResult::Chipped(raw) => {
            if let Some(vfx) = env.vfx.as_deref_mut() {
                vfx.write(VfxEvent::TileChip {
                    pos: hit_pos,
                    wood: matches!(raw, 4 | 18),
                    count: 2,
                });
            }
        }
        CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
    }
}

/// Steps one `SlimeShot` (`SlimeDrop.RunProjectile` / `AdjustProjectileValues` /
/// `MakeEffects`, `SlimeDrop.cs:49-190`) inside `update_bullets`.
pub(crate) fn step_slime_shot(
    bullet: &mut Bullet,
    transform: &mut Transform,
    sprite: &mut Sprite,
    env: &mut SlimeEnv,
    world_size: Vec2,
    dt: f32,
) -> ShotOutcome {
    bullet.life -= dt;
    bullet.anim_time += dt;
    if bullet.hit_cooldown > 0.0 {
        bullet.hit_cooldown = (bullet.hit_cooldown - dt).max(0.0);
    }

    // `SlimeDrop.AdjustProjectileValues` (`SlimeDrop.cs:145-151`):
    // `xI *= 1 - t; yI *= 1 - t; yI -= gravityM * clamp(life, 0, 1) * t; gravityM += 150 * t`.
    let grav_m = bullet.def.gravity + SLIME_GRAVITY_GROWTH * bullet.anim_time;
    let drag = (1.0 - dt).max(0.0);
    bullet.vel.x *= drag;
    bullet.vel.y *= drag;
    bullet.vel.y -= grav_m * bullet.life.clamp(0.0, 1.0) * dt;

    let prev = transform.translation.truncate();
    let next = prev + bullet.vel * dt;

    let frames = bullet.def.frames.max(1);
    let frame_idx = ((bullet.anim_time / BULLET_ANIM_RATE) as usize) % frames as usize;
    sprite.rect = Some(Rect::new(
        frame_idx as f32 * bullet.def.frame_w,
        0.0,
        (frame_idx + 1) as f32 * bullet.def.frame_w,
        bullet.def.frame_h,
    ));
    if bullet.vel.length_squared() > 1.0 {
        sprite.flip_x = bullet.vel.x < 0.0;
        let ang = if bullet.vel.x >= 0.0 {
            bullet.vel.y.atan2(bullet.vel.x.max(0.01))
        } else {
            (-bullet.vel.y).atan2(-bullet.vel.x)
        };
        transform.rotation = Quat::from_rotation_z(ang);
    }

    // Ground collision (`SlimeDrop.cs:56-59, 86-143`): damages hit cell by 5 and
    // an adjacent second solid cell by 2.
    if let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(env.grid, prev, next, Vec2::splat(1.5)) {
        slime_damage_cell(env, tx, ty, hit_pos, SLIME_GROUND_DAMAGE);
        let dx = if bullet.vel.x.abs() > 1.0 {
            bullet.vel.x.signum() as i32
        } else {
            0
        };
        let dy = if bullet.vel.y.abs() > 1.0 {
            bullet.vel.y.signum() as i32
        } else {
            -1
        };
        let candidates = [
            (tx as i32 + dx, ty as i32),
            (tx as i32, ty as i32 + dy),
            (tx as i32, ty as i32 - 1),
            (tx as i32 + 1, ty as i32),
            (tx as i32 - 1, ty as i32),
            (tx as i32, ty as i32 + 1),
        ];
        for (cx, cy) in candidates {
            if cx >= 0
                && cy >= 0
                && (cx as usize, cy as usize) != (tx, ty)
                && env.grid.is_solid(cx, cy)
            {
                slime_damage_cell(
                    env,
                    cx as usize,
                    cy as usize,
                    Vec2::new(cx as f32 * TILE, cy as f32 * TILE),
                    SLIME_SECOND_CELL_DAMAGE,
                );
                break;
            }
        }
        if let Some(sfx) = env.sfx.as_deref_mut() {
            sfx.write(Sfx::GibSplat);
        }
        if let Some(vfx) = env.vfx.as_deref_mut() {
            vfx.write(VfxEvent::WhitePop { pos: hit_pos });
        }
        return ShotOutcome::Despawn;
    }

    transform.translation.x = next.x;
    transform.translation.y = next.y;
    let out_of_bounds =
        next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y;
    if bullet.life <= 0.0 || out_of_bounds {
        if !out_of_bounds {
            if let Some(sfx) = env.sfx.as_deref_mut() {
                sfx.write(Sfx::GibSplat);
            }
            if let Some(vfx) = env.vfx.as_deref_mut() {
                vfx.write(VfxEvent::WhitePop { pos: next });
            }
        }
        return ShotOutcome::Despawn;
    }
    ShotOutcome::Keep
}

/// Spawns `BrondleFly_teleport` (out) or `BrondleFly_teleport In` (in) vertical strip overlay.
fn spawn_teleport_overlay(commands: &mut Commands, image: Handle<Image>, feet: Vec2, facing: f32) {
    let pos = feet + Vec2::new(TELEPORT_FX_OFFSET.x * facing, TELEPORT_FX_OFFSET.y);
    commands.spawn((
        TeleportFx {
            timer: TELEPORT_FX_DURATION,
            duration: TELEPORT_FX_DURATION,
            frames: TELEPORT_FX_FRAMES,
            frame_w: TELEPORT_FX_SIZE.x,
            frame_h: TELEPORT_FX_SIZE.y,
        },
        Sprite {
            image,
            rect: Some(Rect::new(0.0, 0.0, TELEPORT_FX_SIZE.x, TELEPORT_FX_SIZE.y)),
            custom_size: Some(TELEPORT_FX_SIZE),
            flip_x: facing < 0.0,
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_BULLET),
    ));
}

/// Executes `BrondleFly.TeleFrag` (`BrondleFly.cs:257-349`).
fn execute_telefrag(ctx: &mut BroCtx, st: &mut SethBrondleState) {
    let old_pos = ctx.pos;
    st.camera_from = old_pos;
    st.camera_lerp = 0.0;

    let raw_dir = Vec2::new(ctx.input.move_x, ctx.input.move_y);
    let dir = if raw_dir.length_squared() > 1e-4 {
        raw_dir.normalize()
    } else {
        Vec2::new(ctx.player.facing, 0.0)
    };

    let mut target_pos = old_pos + dir * TELEFRAG_RANGE;
    let enemies: Vec<(Entity, Vec2)> = ctx
        .fb
        .strikes
        .as_deref()
        .map(|s| s.enemies.clone())
        .unwrap_or_default();

    // 1) Best living enemy within `(80, 80)` and `50°` of `dir` (`BrondleFly.cs:271-286`).
    let mut best_angle = TELEFRAG_MAX_ANGLE_DEG;
    let mut target_enemy: Option<(Entity, Vec2)> = None;
    for &(e, e_feet) in &enemies {
        if (e_feet.x - old_pos.x).abs() <= TELEFRAG_RANGE
            && (e_feet.y - old_pos.y).abs() <= TELEFRAG_RANGE
        {
            let delta = e_feet - old_pos;
            let angle = if delta.length_squared() < 1e-4 {
                0.0
            } else {
                delta
                    .normalize()
                    .dot(dir)
                    .clamp(-1.0, 1.0)
                    .acos()
                    .to_degrees()
            };
            if angle < best_angle {
                best_angle = angle;
                target_enemy = Some((e, e_feet));
            }
        }
    }

    // 2) Without one: `find_open_spot`, then check enemy within `32 px` of the free spot
    // (`BrondleFly.cs:288-308`).
    let mut found = false;
    if target_enemy.is_none() {
        if let Some(open) = find_open_spot(ctx.grid, target_pos, dir) {
            target_pos = open;
            found = true;
        }
        for &(e, e_feet) in &enemies {
            if (e_feet.x - target_pos.x).abs() <= TELEFRAG_FALLBACK_ENEMY_RANGE
                && (e_feet.y - target_pos.y).abs() <= TELEFRAG_FALLBACK_ENEMY_RANGE
            {
                target_enemy = Some((e, e_feet));
                found = true;
                break;
            }
        }
    } else {
        found = true;
    }

    // 3) Telefrag target kill (`BrondleFly.cs:310-322`): 500 force both ways, bloody sheet.
    if let Some((_, e_feet)) = target_enemy {
        target_pos = e_feet;
        spawn_strike(
            ctx.commands,
            "telefrag",
            e_feet + Vec2::new(0.0, 10.0),
            TELEFRAG_STRIKE_HALF,
            TELEFRAG_DAMAGE,
            4,
            Vec2::new(TELEFRAG_FORCE * ctx.player.facing, TELEFRAG_FORCE),
        );
        st.bloody = true;
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::BloodBurst {
                pos: e_feet + Vec2::new(0.0, 10.0),
                count: 12,
                big: true,
            },
        );
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::GibSplat {
                pos: e_feet + Vec2::new(0.0, 10.0),
                vel: Vec2::new(0.0, 100.0),
            },
        );
        emit_sfx(&mut ctx.fb.sfx, Sfx::GibSplat);
        emit_sfx(&mut ctx.fb.sfx, Sfx::TeleportZap);
        if let Some(shake) = ctx.fb.shake.as_deref_mut() {
            shake.add(0.35);
        }
    }

    // 4) Teleport out overlay at origin (`BrondleFly.cs:323-324`).
    if let Some(out_img) = ctx.sprites.special.clone() {
        spawn_teleport_overlay(ctx.commands, out_img, old_pos, ctx.player.facing);
    }

    // 5) Move hero & spend ammo only when moving > 16 px on an axis (`BrondleFly.cs:325-332`).
    if found {
        if (target_pos.x - old_pos.x).abs() > TELEFRAG_FREE_DIST
            || (target_pos.y - old_pos.y).abs() > TELEFRAG_FREE_DIST
        {
            ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
        }
        let world_w = ctx.grid.world_size().x;
        ctx.pos = Vec2::new(
            target_pos.x.clamp(
                TERRAIN_HALF.x,
                (world_w - TERRAIN_HALF.x).max(TERRAIN_HALF.x),
            ),
            target_pos.y,
        );
    }

    // 6) Post-blink velocity & Up-held lift (`BrondleFly.cs:333-342`).
    ctx.player.vel.x = 0.0;
    if ctx.input.move_y > 0.0 {
        ctx.player.jump_hold = TELEFRAG_UP_JUMP_HOLD;
        ctx.player.vel.y = TELEFRAG_UP_VY;
        ctx.player.grounded = false;
    } else {
        ctx.player.vel.y = 0.0;
    }
    st.hanging = false;

    // 7) Teleport in overlay at destination + audio (`BrondleFly.cs:343-346`).
    if let Some(in_img) = ctx.sprites.extra.get(EXTRA_TELEPORT_IN).cloned() {
        spawn_teleport_overlay(ctx.commands, in_img, ctx.pos, ctx.player.facing);
    }
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::WhitePop {
            pos: ctx.pos + Vec2::new(0.0, 10.0),
        },
    );
    emit_sfx(&mut ctx.fb.sfx, Sfx::TeleportZap);

    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
    ctx.player.frame = 0;
    ctx.player.frame_counter = 0.0;
}

/// Special attack hook (`TestVanDammeAnim.AnimateSpecial` + `BrondleFly.UseSpecial`,
/// `BrondleFly.cs:233-249`, `TestVanDammeAnim.cs:3505-3521`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if !ctx.player.using_special {
        return true;
    }
    with_state(ctx, |ctx, st| {
        if ctx.player.frame >= 4 && !ctx.player.special_thrown {
            ctx.player.special_thrown = true;
            if ctx.player.special_ammo > 0 && st.blink_cooldown <= 0.0 {
                st.blink_cooldown = TELEFRAG_COOLDOWN;
                execute_telefrag(ctx, st);
                return;
            }
        }
        if ctx.player.frame >= 7 {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
            ctx.player.frame = 0;
            ctx.player.frame_counter = 0.0;
        }
    });
    true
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
