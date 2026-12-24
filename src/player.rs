//! Rambro (BroType 0) — playable hero reconstructed from the original `Rambo`
//! prefab and `TestVanDammeAnim` / `BroBase` / `Rambro` movement rules.
//!
//! Frame sheets are the original `RAMBO_anim` (32×32 grid) and
//! `RAMBRO_gun_anim` textures; row/column rules follow
//! `AnimateActualIdleFrames`, `AnimateActualNewRunningFrames`,
//! `AnimateActualJumpingFrames`, `AnimateActualIdleDuckingFrames`,
//! `AnimateActualDuckingRunning`, `AnimateClimbingLadder`,
//! `AnimateWallDrag`/`AnimateWallClimb` (knife-climbing frames), and
//! `SetGunSprite` / `RunGun`.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::assets::bro_defs::{self, BroDef};
use crate::assets::{HudSprites, PlayerSprites, local_assets_dir};
use crate::audio::{Sfx, emit_sfx, weapon_sfx};
use crate::cutscene::CutsceneState;
use crate::extraction::ExtractionState;
use crate::hud::{HudAvatar, HudGrenadePip};
use crate::input::PlayerInput;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::terrain::{
    CellDamageResult, OneWayPlatforms, TerrainGrid, TerrainHealth, collides_solid_centered,
    damage_terrain_cell, land_on_one_way_platforms, move_and_collide, schedule_bridge_crumble,
    schedule_collapse_above, standing_on_one_way_platform, standing_on_solid, sweep_hit_solid_cell,
    sweep_solid_centered,
};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

// Original `Rambo` prefab + `TestVanDammeAnim` constants.
const BODY_SIZE: f32 = 32.0;
pub(crate) const SPRITE_OFFSET_Y: f32 = 15.0;
#[cfg(test)]
const COLLIDER_HALF: Vec2 = Vec2::new(5.0, 9.5); // Unity BoxCollider (combat hitbox)
/// Terrain movement box: 10×14 px (< 16 px tile) matching `TestVanDammeAnim`'s
/// feet/waist terrain raycasts so the hero can walk and crawl through any
/// 1-tile-high tunnel chewed with bullets or melee.
const TERRAIN_HALF: Vec2 = Vec2::new(5.0, 7.0);
#[cfg(test)]
const RUN_SPEED: f32 = 110.0;
const RUN_ACCEL: f32 = 220.0; // speed * 2
const RUN_REVERSE_ACCEL: f32 = 286.0; // speed * 2.6
const GROUND_FRICTION: f32 = 25.0;
const GRAVITY: f32 = 1100.0;
const WALL_DRAG_MAX_FALL: f32 = -40.0; // ClampWallDragYI
#[cfg(test)]
const KNIFE_CLIMB_STAB_HEIGHT: f32 = 18.0; // knifeClimbStabHeight
const WALL_CLIMB_BOOST: f32 = 190.0; // AnimateWallClimb: yI = 190 on frame 8
const KNIFE_RESET_CLIMB: f32 = 12.0; // AnimateWallClimb hand switch threshold
const WALL_JUMP_X: f32 = 125.0;
const WALL_JUMP_Y: f32 = 255.0;
const GUN_ANIM_STEP: f32 = 0.0334; // TestVanDammeAnim.RunGun
const BULLET_SPEED: f32 = 400.0;
const BULLET_SPREAD: f32 = 20.0; // UseFire Random.Range(-20, 20)
const BULLET_ANIM_RATE: f32 = 0.04;
const BULLET_HALF: Vec2 = Vec2::new(3.0, 2.5);
const IDLE_FRAME_RATE: f32 = 0.0667;
const RUN_FRAME_RATE: f32 = 0.025; // runningFrameRate
const LADDER_UP_FRAME_RATE: f32 = 0.02; // AnimateClimbingLadder (old frames)
const LADDER_DOWN_FRAME_RATE: f32 = 0.033;
const WALL_CLIMB_FRAME_RATE: f32 = 0.033;
const WALL_CLIMB_BOOST_RATE: f32 = 0.02;
const WALL_CLIMB_HOLD_RATE: f32 = 0.0222;
const MAX_DT: f32 = 0.0334; // TestVanDammeAnim.SetDeltaTime
const SPECIAL_FRAME_RATE: f32 = 0.0334; // AnimateSpecial (new throwing frames)
const MELEE_DURATION: f32 = 0.20; // 6 frames of row 10 @ 0.0333s
const MELEE_COOLDOWN: f32 = 0.26;
const MELEE_STRIKE_AT: f32 = 0.14;
const GRENADE_HALF: Vec2 = Vec2::new(4.0, 4.0);
const GRENADE_LIFE: f32 = 1.8;

pub const Z_PLAYER: f32 = -90.0;
pub const Z_BULLET: f32 = -85.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Idle,
    Run,
    Air,
    DuckIdle,
    DuckRun,
    Ladder,
    WallDrag,
    WallClimb,
}

/// `Player1Bubble` ReactionBubble timing from the original: flies in from
/// yStart-5 to yStart during the first tween, holds, then rises by 5 and
/// disappears after `life` (1.5 s) of clamped 0.033 s ticks.
/// Active slow-motion effect (`TimeBro` special): slows Mooks and enemy
/// bullets to 25% speed while `timer > 0.0`.
#[derive(Resource, Default)]
pub struct TimeSlow {
    pub timer: f32,
}

/// `IndianaBrones` (`id=12`) whip state machine (`WhipState` + `whippingAnimation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WhipPhase {
    #[default]
    Inactive,
    /// 8-frame `64x64` overhead whip coil/crack (`12_gun.rgba` row `y = 64..128`,
    /// `0.02 s` per frame). Frame `2` runs `StartWhip()`; frame `0` runs `UseWhip()`.
    Windup,
    /// `WhipState.Attached`: grappling and swinging from an overhead block.
    Attached,
}

/// Active per-bro timed special forms/modes (`Brominator` T-800 Metal Mode +
/// minigun spin-up/recoil, `Brobocop` Auto-9 charge-up burst, `Brodator`
/// Stealth Cloak, `Broniversal` Serum, `Ash` Chainsaw Rampage, `Anderbro`
/// Bullet Return Zone, `DoubleBroSeven` cycling spy gadget index).
#[derive(Resource, Default)]
pub struct ActiveSpecialBuffs {
    pub metal_timer: f32,
    pub stealth_timer: f32,
    pub serum_timer: f32,
    pub rampage_timer: f32,
    pub rampage_tick: f32,
    pub return_zone_timer: f32,
    pub bond_gadget: u8,
    pub retriggered_this_frame: bool,
    /// `Brominator` (10) minigun wind-up timer (`miniGunFireDelay = 0.35s`).
    pub minigun_delay: f32,
    /// `Brominator` (10) ramping backward recoil multiplier (`1.0..=12.0`).
    pub minigun_pushback: f32,
    /// `Brominator` (10) barrel spin-down visual timer (`1.5s`).
    pub minigun_wind_down: f32,
    pub minigun_wind_counter: f32,
    pub minigun_wind_frame: usize,
    /// `Brobocop` (11) Auto-9 hold-to-charge burst (`0..=2.65s` -> `3..=35` shots).
    pub brobocop_charging: bool,
    pub brobocop_charge_time: f32,
    pub brobocop_charge_ready: bool,
    pub brobocop_burst_left: u32,
    pub brobocop_burst_timer: f32,
    pub brobocop_burst_round: u32,
    /// `Brade` (6), `Anderbro` (14), `Bronan` (17): melee bullet-deflection window (`Blade.DeflectProjectiles`).
    pub deflect_timer: f32,
    /// `Brommando` (1): staggered 4-rocket `DrunkRocket` barrage (`0.1333s` spacing).
    pub brommando_barrage_left: u8,
    pub brommando_barrage_timer: f32,
    pub brommando_barrage_dir: f32,
    /// `Ash Brolliams` (13): 2-shot double-barrel Boomstick + `0.50s` reload.
    pub ash_shots_left: u8,
    pub ash_reload_timer: f32,
    /// `TimeBro` (19) & `Broniversal` (20): 3-round primary burst state.
    pub burst_left: u8,
    pub burst_timer: f32,
    /// `BroHard` (4) & `Snake` (9): alternating dual-SMG muzzle toggle.
    pub dual_muzzle_alt: bool,
    /// `Bronan` (17): hold-to-charge Great-Sword wave (`0..=0.60s`).
    pub bronan_charging: bool,
    pub bronan_charge_time: f32,
    /// `BroDredd` (7): true while steering his `RemoteRocket` special missile.
    pub remote_rocket_active: bool,
    /// `DirtyBrory` (32): 6-shot `.44 Magnum` cylinder + `0.90s` reload.
    pub dirty_shots_left: u8,
    pub dirty_reload_timer: f32,
    /// `TheBrocketeer` (27): mid-air jetpack hover fuel (`1.5s`, recharges on landing).
    pub jetpack_fuel: f32,
    pub jetpack_fx_tick: f32,
    /// `Brodator` (26): hold-to-charge throwing spear (`0..=0.55s`).
    pub spear_charging: bool,
    pub spear_charge_time: f32,
    /// `IndianaBrones` (12): authentic whip windup, wall-clipped crack, and
    /// overhead block pendulum swing (`IndianaBrones.cs`).
    pub whip_phase: WhipPhase,
    pub whip_gun_frame: i32,
    pub whip_gun_counter: f32,
    pub whip_last_time: f32,
    pub whip_from_jump: bool,
    pub whip_hit_point: Vec2,
    pub whip_hit_cell: Option<(usize, usize)>,
    pub whip_attach_cell: Option<(usize, usize)>,
    pub whip_dir: Vec2,
    pub whip_extend_time: f32,
    pub whip_draw_timer: f32,
    pub whip_angle: f32,
    pub whip_rot_speed: f32,
    pub whip_range: f32,
    pub whip_jump_swing_timer: f32,
    pub whip_release_boost: f32,
    pub whip_deflect_center: Vec2,
    pub whip_deflect_half: f32,
}

impl ActiveSpecialBuffs {
    pub fn clear_modes(&mut self) {
        self.metal_timer = 0.0;
        self.stealth_timer = 0.0;
        self.serum_timer = 0.0;
        self.rampage_timer = 0.0;
        self.rampage_tick = 0.0;
        self.return_zone_timer = 0.0;
        self.bond_gadget = 0;
        self.retriggered_this_frame = false;
        self.minigun_delay = 0.0;
        self.minigun_pushback = 1.0;
        self.minigun_wind_down = 0.0;
        self.minigun_wind_counter = 0.0;
        self.minigun_wind_frame = 0;
        self.brobocop_charging = false;
        self.brobocop_charge_time = 0.0;
        self.brobocop_charge_ready = false;
        self.brobocop_burst_left = 0;
        self.brobocop_burst_timer = 0.0;
        self.brobocop_burst_round = 1;
        self.deflect_timer = 0.0;
        self.brommando_barrage_left = 0;
        self.brommando_barrage_timer = 0.0;
        self.brommando_barrage_dir = 1.0;
        self.ash_shots_left = 2;
        self.ash_reload_timer = 0.0;
        self.burst_left = 0;
        self.burst_timer = 0.0;
        self.dual_muzzle_alt = false;
        self.bronan_charging = false;
        self.bronan_charge_time = 0.0;
        self.remote_rocket_active = false;
        self.dirty_shots_left = 6;
        self.dirty_reload_timer = 0.0;
        self.jetpack_fuel = 1.5;
        self.jetpack_fx_tick = 0.0;
        self.spear_charging = false;
        self.spear_charge_time = 0.0;
        self.whip_phase = WhipPhase::Inactive;
        self.whip_gun_frame = 0;
        self.whip_gun_counter = 0.0;
        self.whip_last_time = 1.0;
        self.whip_from_jump = false;
        self.whip_hit_point = Vec2::ZERO;
        self.whip_hit_cell = None;
        self.whip_attach_cell = None;
        self.whip_dir = Vec2::X;
        self.whip_extend_time = 0.0;
        self.whip_draw_timer = 0.0;
        self.whip_angle = 0.0;
        self.whip_rot_speed = 0.0;
        self.whip_range = 64.0;
        self.whip_jump_swing_timer = 0.0;
        self.whip_release_boost = 0.0;
        self.whip_deflect_center = Vec2::ZERO;
        self.whip_deflect_half = 0.0;
    }
}

/// Distinct per-bro special behaviors matching each hero's original C#
/// `UseSpecial()` / `PressSpecial()` in `Assembly-CSharp.dll`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BroSpecialKind {
    Grenade,
    DrunkRocketBarrage,
    TurkeyBomb,
    KatanaDash,
    RemoteRocket,
    Neuralyzer,
    MetalMode,
    LockOnVolley,
    IndianaRevolver,
    ChainsawRampage,
    BulletReturnZone,
    SummonTwinBro,
    MacheteFan,
    GroundShockwave,
    FlameWall,
    TimeSlow,
    SuperSoldierSerum,
    SomersaultRocket,
    Boomerang,
    SpyGadgets,
    StealthCloak,
    JetpackBlastOff,
    FreedomWarcry,
    QuickeningStorm,
    Chakram,
    RemoteSniper,
    TeleFrag,
    MariachiSerenade,
    StickySwarm,
    RcBuggy,
}

pub fn special_kind(def: &BroDef) -> BroSpecialKind {
    match def.id {
        // 0 Rambro (Grenade), 2 Broracus (Cluster), 3 Brodell (Airstrike),
        // 4 BroHard (FlashBang), 9 Snake (Hologram+Teleport), 21 Broddock (Cluster),
        // 32 DirtyBrory (Molotov), 36 DemolitionBro (FreezeBomb),
        // 39 Broffy (HolyWater), 46 TollBroad (Cluster), 47 TrentBroser (Airstrike)
        0 | 2 | 3 | 4 | 9 | 21 | 32 | 36 | 39 | 46 | 47 => BroSpecialKind::Grenade,
        1 | 33 | 44 => BroSpecialKind::DrunkRocketBarrage, // Brommando, TankBro, BroCaesar
        5 => BroSpecialKind::TurkeyBomb,                   // MacBrover: explosive TURKEY decoy
        6 | 24 | 30 | 34 | 45 => BroSpecialKind::KatanaDash, // Brade, TheBrode, Broden, BroLee, BroctorDeath
        7 => BroSpecialKind::RemoteRocket,                   // BroDredd: rocket_dredd homing
        8 => BroSpecialKind::Neuralyzer,                     // BroInBlack (Brononymous): Neuralyzer
        10 => BroSpecialKind::MetalMode,                     // Brominator: T-800 Metal Mode
        11 => BroSpecialKind::LockOnVolley,                  // Brobocop: Auto-lock burst
        12 => BroSpecialKind::IndianaRevolver, // Indiana: Revolver fan + indierope whip
        13 => BroSpecialKind::ChainsawRampage, // Ash: Chainsaw Rampage
        14 => BroSpecialKind::BulletReturnZone, // Anderbro (Nebro): Reflect enemy bullets
        15 => BroSpecialKind::SummonTwinBro,   // Boondock: Billy Connolly twin burst
        16 | 42 => BroSpecialKind::MacheteFan, // Brochete (6) & LeeBroxmas (4)
        17 => BroSpecialKind::GroundShockwave, // Bronan: Ground Wave + Huge Shockwave
        18 | 29 => BroSpecialKind::FlameWall,  // Ellen Ripbro & The Brofessional
        19 => BroSpecialKind::TimeSlow,        // TimeBro: Bullet Time
        20 => BroSpecialKind::SuperSoldierSerum, // Broniversal: Serum + ReviveBlast
        22 => BroSpecialKind::SomersaultRocket, // Cherry Broling: Flip + RocketGrenade
        23 => BroSpecialKind::Boomerang,       // BroMax: Boomerang return & catch
        25 => BroSpecialKind::SpyGadgets,      // DoubleBroSeven: 4 cycling gadgets
        26 => BroSpecialKind::StealthCloak,    // Brodator: Stealth + Shoulder Plasma
        27 => BroSpecialKind::JetpackBlastOff, // Brocketeer: Jetpack + FlameWall
        28 => BroSpecialKind::FreedomWarcry,   // Broveheart: FREEDOM scare + Claymore
        31 => BroSpecialKind::QuickeningStorm, // Brolander: Chain Lightning Storm
        35 => BroSpecialKind::Chakram,         // Xebro: Chakram boomerang
        37 => BroSpecialKind::RemoteSniper,    // Burt Brommer: Guided Remote Bullet
        38 => BroSpecialKind::TeleFrag,        // Seth Brondle: TeleFrag teleport
        40 => BroSpecialKind::MariachiSerenade, // Desperabro: Guitar serenade + barrage
        41 => BroSpecialKind::StickySwarm,     // Broney Ross: 3-sticky-grenade swarm
        43 => BroSpecialKind::RcBuggy,         // Bronnar Jensen: Dolph RC explosive car
        _ => BroSpecialKind::Grenade,
    }
}

/// Selected playable hero definition (chosen at startup / bro switch).
#[derive(Resource, Clone, Copy)]
pub struct ActiveBroDef(pub BroDef);

/// Number of player lives shown in HUD (`LIVES N`); cage rescues add +1.
#[derive(Resource)]
pub struct PlayerLives(pub u32);

/// Requested bro swap handled by `apply_bro_switch`.
/// `.0` is the target bro; `.1` is true for respawns that return to the
/// checkpoint (`RespawnBro` after death), false for in-place swaps (rescues
/// and debug cycling keep the current transform).
#[derive(Resource, Default)]
pub struct PendingBroSwitch(pub Option<BroDef>, pub bool);

/// Health/invulnerability state for the hero (original heroes die in one hit).
#[derive(Component, Default)]
pub struct PlayerLife {
    pub dead: bool,
    pub timer: f32,
    pub invuln: f32,
    /// Set once the death has deducted a life, shown the skull avatar and
    /// switched the body to the death frame.
    pub hit_applied: bool,
}

/// Marker on the player entity while the HeroTransport intro has not released
/// the bro yet (hidden, frozen, camera stays at start position).
#[derive(Component)]
pub struct PlayerIntro {
    pub pending: bool,
}

/// Knife melee slash state (`V`/`F`/`U`/RMB): plays row 10 cols 0..5 and
/// spawns a wide high-damage slash hitbox + chips adjacent destructible tiles.
#[derive(Component, Default)]
pub struct PlayerMelee {
    pub timer: f32,
    pub cooldown: f32,
    pub struck: bool,
}

#[derive(Component)]
pub struct PlayerBubble {
    pub counter: f32,
}

#[derive(Component, Clone)]
pub struct Player {
    pub spawn: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    pub grounded: bool,
    pub ducking: bool,
    pub on_ladder: bool,
    /// `-1` clinging to left wall, `+1` clinging to right wall, `0` none.
    pub wall_dir: i32,
    pub action: Action,
    pub frame: i32,
    pub frame_counter: f32,
    pub frame_rate: f32,
    pub coyote: f32,
    pub jump_buffer: f32,
    /// Remaining variable-height jump hold window (`TestVanDammeAnim.jumpTime`).
    /// Initialised to `def.jump_time` (`0.123 s`) on ground jump and `0.07 s`
    /// while climbing a ladder (`IsOverLadder`), keeping `vel.y >= jump_force`
    /// while the jump key stays held.
    pub jump_hold: f32,
    pub fire_counter: f32,
    pub was_fire: bool,
    pub gun_frame: i32,
    pub gun_counter: f32,
    /// Alternating wall-climb hand (`TestVanDammeAnim.knifeHand`).
    pub knife_hand: i32,
    /// Last knife stab height (`TestVanDammeAnim.lastKnifeClimbStabY`).
    pub last_knife_stab_y: f32,
    pub special_ammo: u8,
    pub using_special: bool,
    pub special_thrown: bool,
}

#[derive(Component)]
pub struct GunVisual;

/// Dedicated visual entity for Indiana Brones's (`id=12`) extending wavy whip
/// (`indierope.png`) and taut grapple swing rope (`Whip.png`).
#[derive(Component)]
pub struct IndianaWhipVisual;

#[derive(Component)]
pub struct Bullet {
    pub vel: Vec2,
    pub life: f32,
    pub anim_time: f32,
    pub def: bro_defs::ProjectileDef,
    pub pierce_left: i32,
    pub hit_cooldown: f32,
}

/// Deterministic PRNG for the original's `Random.Range(-20, 20)` spread.
fn spread_next(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let unit = ((*state >> 8) as f32) / ((1u32 << 24) as f32);
    (unit * 2.0 - 1.0) * BULLET_SPREAD
}

/// `TollBroad.FireWeapon`: 6 flameProjectiles scattered in a cone plus the
/// main projectile (damage 5). Returns `(velocity, damage)` for the pellets.
fn toll_broad_pellets(facing: f32) -> Vec<(Vec2, i32)> {
    const ANGLES: [f32; 6] = [-0.5, -0.3, -0.12, 0.12, 0.3, 0.5];
    const SPEEDS: [f32; 6] = [260.0, 260.0, 260.0, 260.0, 140.0, 260.0];
    const DAMAGE: [i32; 6] = [3, 5, 5, 5, 5, 5];
    (0..6)
        .map(|i| {
            let v = Vec2::from_angle(ANGLES[i]).rotate(Vec2::new(facing * SPEEDS[i], 0.0));
            (v, DAMAGE[i])
        })
        .collect()
}

fn chakram_def(sdef: bro_defs::SpecialDef) -> bro_defs::ProjectileDef {
    bro_defs::ProjectileDef {
        class: "Chakram",
        sprite: sdef.sprite,
        frame_w: sdef.frame_w,
        frame_h: sdef.frame_h,
        frames: sdef.frames,
        draw_w: sdef.draw_w,
        draw_h: sdef.draw_h,
        damage: sdef.damage,
        life: 1.2,
        size: 5.0,
        affect_scenery: false,
        wide: true,
        horizontal: false,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 6,
    }
}

fn frame_rect(col: usize, row: usize) -> Rect {
    Rect::new(
        col as f32 * BODY_SIZE,
        row as f32 * BODY_SIZE,
        (col + 1) as f32 * BODY_SIZE,
        (row + 1) as f32 * BODY_SIZE,
    )
}

/// `TestVanDammeAnim.AnimateWallDrag` knifing frames (row 2): hand even uses
/// cols 12..16, odd uses 22..26; while rising fast (`yI > 100`) the frame is
/// clamped to 0..1 (`set_frame(1)`).
fn wall_drag_frame(frame: i32, knife_hand: i32, vel_y: f32) -> (usize, usize) {
    let f = frame.max(0);
    let base = if knife_hand.rem_euclid(2) == 0 {
        12
    } else {
        22
    };
    if vel_y > 100.0 {
        (base + f.min(1) as usize, 2)
    } else {
        (base + f.min(4) as usize, 2)
    }
}

/// `TestVanDammeAnim.AnimateWallClimb` knifing frames (row 2):
/// frames 0..8 -> cols 12..16 / 22..26; frames >= 8 stretch the arm upward
/// through cols 16..21 / 26..31 as the unit rises from the last stab.
fn wall_climb_frame(frame: i32, knife_hand: i32, climbed_since_stab: f32) -> (usize, usize) {
    let even = knife_hand.rem_euclid(2) == 0;
    if frame < 8 {
        let base = if even { 12 } else { 22 };
        (base + frame.clamp(0, 4) as usize, 2)
    } else {
        let reach = (climbed_since_stab * 0.5).clamp(0.0, 5.0) as usize;
        let base = if even { 16 } else { 26 };
        (base + reach, 2)
    }
}

/// Body frame `(column, row)` in `RAMBO_anim` for the current action/velocity.
///
/// Row 0 col 0 is the single standing idle frame (`AnimateActualIdleFrames` uses
/// `frame % 1`, whereas col 1 is a jump/stride pose); row 0 col 6 is the single
/// crouching idle frame (`AnimateActualIdleDuckingFrames` uses `6 + frame % 1`).
#[cfg(test)]
fn body_frame(action: Action, frame: i32, vel: Vec2) -> (usize, usize) {
    body_frame_with_flags(action, frame, vel, true)
}

fn body_frame_with_flags(
    action: Action,
    frame: i32,
    vel: Vec2,
    use_new_ducking_frames: bool,
) -> (usize, usize) {
    let f = frame.max(0);
    match action {
        Action::Idle => (0, 0),
        Action::Run => ((f % 8) as usize, 1),
        Action::DuckIdle => (6, 0),
        Action::DuckRun => {
            if use_new_ducking_frames {
                (8 + (f % 8) as usize, 1)
            } else {
                (6 + (f % 4) as usize, 0)
            }
        }
        Action::Ladder => {
            if vel.y < 0.0 {
                (8 + (f % 3) as usize, 5)
            } else {
                ((f % 8) as usize, 5)
            }
        }
        Action::WallDrag => wall_drag_frame(f, 0, 0.0),
        Action::WallClimb => wall_climb_frame(f, 0, 0.0),
        Action::Air => {
            // Rambo has `useNewFrames = 1`: rising uses frames 0..2 (moving)
            // or 6..8 (static); falling/near-peak uses 3..5 or 9..11.
            if vel.y > 20.0 {
                if vel.x.abs() > 50.0 {
                    ((f % 3) as usize, 2)
                } else {
                    (6 + (f % 3) as usize, 2)
                }
            } else if vel.x.abs() > 50.0 {
                (3 + (f % 3) as usize, 2)
            } else {
                (9 + (f % 3) as usize, 2)
            }
        }
    }
}

/// State updates from `TestVanDammeAnim.AnimateWallClimb` (new knife frames):
/// frame 8 launches a 190 px/s upward stab and records the stab height;
/// frame 1 holds the wind-up while rising fast; once the unit has climbed
/// 12 px past the last stab, the animation resets and the other hand takes over.
fn animate_knife_wall_climb(player: &mut Player, y: f32, stab_height: f32) {
    if player.frame == 8 {
        player.vel.y = WALL_CLIMB_BOOST;
        player.frame_rate = WALL_CLIMB_BOOST_RATE;
        player.last_knife_stab_y = y + stab_height;
    }
    if player.frame < 8 {
        if player.frame == 1 {
            player.frame_rate = WALL_CLIMB_HOLD_RATE;
            if player.vel.y > 16.0 {
                player.frame -= 1;
            } else {
                player.frame_rate = WALL_CLIMB_FRAME_RATE;
            }
        }
    } else {
        let climbed = y + stab_height - player.last_knife_stab_y;
        if climbed > KNIFE_RESET_CLIMB {
            player.frame = -1;
            player.knife_hand += 1;
        }
    }
}

fn apply_ground_friction(vel_x: f32, t: f32) -> f32 {
    vel_x * (1.0 - GROUND_FRICTION * t).max(0.0)
}

fn accel_right(vel_x: f32, max_speed: f32, t: f32) -> f32 {
    let mut x = vel_x;
    if x < 25.0 {
        x = 25.0;
    }
    x += RUN_ACCEL * t;
    if x > max_speed {
        x = max_speed;
    } else if x < 50.0 {
        x += RUN_REVERSE_ACCEL * t;
        x = x.min(max_speed);
    }
    x
}

fn accel_left(vel_x: f32, max_speed: f32, t: f32) -> f32 {
    let mut x = vel_x;
    if x > -25.0 {
        x = -25.0;
    }
    x -= RUN_ACCEL * t;
    if x < -max_speed {
        x = -max_speed;
    } else if x > -50.0 {
        x -= RUN_REVERSE_ACCEL * t;
        x = x.max(-max_speed);
    }
    x
}

/// `SetGunPosition(x, y)` offsets applied by the original animation states:
/// ducking uses (2, -1); jumping uses (0, 0) rising, (0, 2) fast fall and
/// (0, 1) neutral air; idle/run/wall/ladder use (0, 0).
fn gun_offset(action: Action, vel_y: f32) -> Vec2 {
    match action {
        Action::DuckIdle | Action::DuckRun => Vec2::new(2.0, -1.0),
        Action::Air => {
            if vel_y > 20.0 {
                Vec2::ZERO
            } else if vel_y < -55.0 {
                Vec2::new(0.0, 2.0)
            } else {
                Vec2::new(0.0, 1.0)
            }
        }
        _ => Vec2::ZERO,
    }
}

pub(crate) fn reset_state(player: &mut Player) {
    player.vel = Vec2::ZERO;
    player.facing = 1.0;
    player.grounded = false;
    player.ducking = false;
    player.on_ladder = false;
    player.wall_dir = 0;
    player.action = Action::Idle;
    player.frame = 0;
    player.frame_counter = 0.0;
    player.frame_rate = IDLE_FRAME_RATE;
    player.coyote = 0.0;
    player.jump_buffer = 0.0;
    player.jump_hold = 0.0;
    player.fire_counter = 0.0;
    player.was_fire = false;
    player.gun_frame = 0;
    player.gun_counter = 0.0;
    player.knife_hand = 0;
    player.last_knife_stab_y = 0.0;
    player.using_special = false;
    player.special_thrown = false;
}

pub(crate) fn reset_to_spawn(player: &mut Player, transform: &mut Transform) {
    reset_state(player);
    transform.translation.x = player.spawn.x;
    transform.translation.y = player.spawn.y + SPRITE_OFFSET_Y;
}

pub fn spawn_player(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    level: &LevelData,
    bro: &BroDef,
) -> Entity {
    let spawn = Vec2::new(
        level.spawn_tile.0 as f32 * TILE,
        level.spawn_tile.1 as f32 * TILE,
    );
    let body = commands
        .spawn((
            Sprite {
                image: sprites.body.clone(),
                rect: Some(frame_rect(0, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                ..default()
            },
            Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER),
            Visibility::Hidden,
            PlayerIntro { pending: true },
            PlayerLife::default(),
            PlayerMelee::default(),
            Player {
                spawn,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: false,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: IDLE_FRAME_RATE,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.07,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: bro.special_ammo.max(1),
                using_special: false,
                special_thrown: false,
            },
        ))
        .id();
    commands.spawn((
        GunVisual,
        Sprite {
            image: sprites.gun.clone(),
            rect: Some(frame_rect(0, 0)),
            custom_size: Some(Vec2::splat(BODY_SIZE)),
            ..default()
        },
        Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER + 0.1),
        Visibility::Hidden,
    ));
    commands.spawn((
        IndianaWhipVisual,
        Sprite {
            image: sprites.special.clone().unwrap_or_default(),
            custom_size: Some(Vec2::new(64.0, 8.0)),
            ..default()
        },
        Transform::from_xyz(spawn.x, spawn.y + 8.0, Z_PLAYER + 0.05),
        Visibility::Hidden,
    ));
    // `Player1Bubble` is a child of the hero at local (1, 15) in original
    // feet-space; our transform is already feet + SPRITE_OFFSET_Y (15).
    commands.entity(body).with_children(|parent| {
        parent.spawn((
            Sprite {
                image: sprites.indicator.clone(),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            // SpriteSM vertices span local y 0..32 (origin at bottom).
            Transform::from_xyz(1.0, 16.0, 1.0),
            PlayerBubble { counter: 0.0 },
        ));
    });
    body
}

#[derive(SystemParam)]
pub struct PlayerFeedback<'w> {
    pub cutscene: Option<Res<'w, CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub extraction: Option<Res<'w, ExtractionState>>,
    pub hitstop: Option<Res<'w, crate::vfx::HitStop>>,
    pub time_slow: Option<ResMut<'w, TimeSlow>>,
    pub buffs: Option<ResMut<'w, ActiveSpecialBuffs>>,
    pub flash: Option<ResMut<'w, crate::flow::ScreenFlash>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
    pub booms: Option<ResMut<'w, Messages<Explosion>>>,
    pub stuns: Option<ResMut<'w, Messages<FlashStun>>>,
    pub terrain_hp: Option<ResMut<'w, TerrainHealth>>,
    pub dirty: Option<ResMut<'w, crate::terrain::TerrainDirty>>,
    pub bridges: Option<ResMut<'w, crate::terrain::PendingBridgeCollapse>>,
    pub collapses: Option<ResMut<'w, crate::terrain::PendingBlockCollapse>>,
    pub platforms: Option<Res<'w, OneWayPlatforms>>,
    pub level: Option<Res<'w, LevelData>>,
    pub shake: Option<ResMut<'w, crate::vfx::CameraShake>>,
}

const WHIP_RANGE: f32 = 128.0;
const WHIP_MIN_RANGE: f32 = 18.0;
const WHIP_OFFSET_Y: f32 = 8.0;

fn raycast_solid_terrain(
    grid: &TerrainGrid,
    origin: Vec2,
    dir: Vec2,
    max_dist: f32,
) -> Option<(Vec2, usize, usize)> {
    let d = dir.normalize_or_zero();
    if d.length_squared() < 1e-6 || max_dist <= 0.0 {
        return None;
    }
    let steps = ((max_dist / 2.0).ceil() as usize).max(1);
    for i in 2..=steps {
        let dist = (i as f32 * 2.0).min(max_dist);
        let p = origin + d * dist;
        let col = ((p.x + TILE * 0.5) / TILE).floor() as i32;
        let row = ((p.y + TILE * 0.5) / TILE).floor() as i32;
        if grid.is_solid(col, row) {
            return Some((p, col as usize, row as usize));
        }
    }
    None
}

/// Exact `IndianaBrones.TryAttachToBlock` (`IndianaBrones.cs:1174-1251`):
/// sweeps 45 rays around `(facing, 1).normalize()` and picks the best overhead
/// solid block minimizing `distance + (1 - dot(diag, dir)) * 240`.
fn try_attach_whip_to_block(
    grid: &TerrainGrid,
    origin: Vec2,
    facing: f32,
) -> Option<(Vec2, usize, usize)> {
    let diag = Vec2::new(facing, 1.0).normalize();
    let up_lim = Vec2::new(0.1 * facing, 1.0).normalize();
    let fwd_lim = Vec2::new(facing, -0.1).normalize();
    let mut best: Option<(f32, Vec2, usize, usize)> = None;
    for i in 0..45 {
        let target = if i % 2 != 0 { fwd_lim } else { up_lim };
        let step_rad = (if i % 2 != 0 { 1.2 } else { 1.0 }) * (i as f32).to_radians();
        let cur_ang = diag.y.atan2(diag.x);
        let tgt_ang = target.y.atan2(target.x);
        let mut diff = tgt_ang - cur_ang;
        while diff > std::f32::consts::PI {
            diff -= std::f32::consts::TAU;
        }
        while diff < -std::f32::consts::PI {
            diff += std::f32::consts::TAU;
        }
        let ang = cur_ang + diff.clamp(-step_rad, step_rad);
        let dir = Vec2::new(ang.cos(), ang.sin()).normalize();
        let dot_45 = Vec2::new(dir.x.abs(), dir.y)
            .dot(Vec2::splat(std::f32::consts::FRAC_1_SQRT_2))
            .clamp(0.0, 1.0);
        let max_range = (WHIP_RANGE + WHIP_RANGE * 0.3 * (dot_45 * 3.4 - 2.4)).clamp(36.0, 166.0);
        if let Some((hit, col, row)) = raycast_solid_terrain(grid, origin, dir, max_range) {
            let delta = hit - origin;
            let dist = delta.length();
            if dist < WHIP_MIN_RANGE || hit.y < origin.y - 4.0 {
                continue;
            }
            let score = dist + (1.0 - diag.dot(delta / dist)) * 240.0;
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, hit, col, row));
            }
        }
    }
    best.map(|(_, hit, col, row)| (hit, col, row))
}

fn detach_indiana_whip(player: &mut Player, b: &mut ActiveSpecialBuffs) {
    let p0 = b.whip_hit_point - Vec2::new(b.whip_angle.sin(), b.whip_angle.cos()) * b.whip_range;
    let next_ang = b.whip_angle + b.whip_rot_speed * 0.1;
    let p1 = b.whip_hit_point - Vec2::new(next_ang.sin(), next_ang.cos()) * b.whip_range;
    let dv = p1 - p0;
    if b.whip_rot_speed.abs() > 0.05 {
        player.vel.x = (dv.x * 9.0).clamp(-340.0, 340.0);
        player.vel.y = if dv.y > 0.0 { dv.y * 15.0 } else { dv.y * 6.0 }.clamp(-360.0, 380.0);
    }
    if b.whip_range < WHIP_MIN_RANGE + 8.0 {
        player.vel.y += 130.0;
    }
    b.whip_phase = WhipPhase::Inactive;
    b.whip_attach_cell = None;
    b.whip_rot_speed = 0.0;
    b.whip_release_boost = 0.25;
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_player(
    mut commands: Commands,
    time: Res<Time>,
    input: Res<PlayerInput>,
    sprites: Res<PlayerSprites>,
    active_bro: Option<Res<ActiveBroDef>>,
    mut fb: PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    mut rng: Local<u32>,
    mut player_q: Query<(
        &mut Player,
        &mut Transform,
        &mut Sprite,
        Option<&PlayerIntro>,
        Option<&mut PlayerLife>,
        Option<&mut PlayerMelee>,
    )>,
    mut gun_q: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (With<GunVisual>, Without<Player>),
    >,
) {
    let Ok((mut player, mut transform, mut body_sprite, intro, mut life, mut melee)) =
        player_q.single_mut()
    else {
        return;
    };
    if intro.is_some_and(|i| i.pending) {
        return;
    }
    if life.as_deref().is_some_and(|l| l.dead) {
        return;
    }
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.extraction.as_deref().is_some_and(|e| e.is_boarded())
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let def = active_bro.map(|a| a.0).unwrap_or(bro_defs::BROS[0]);
    let (metal_on, serum_on, rampage_on) = fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.metal_timer > 0.0,
                b.serum_timer > 0.0,
                b.rampage_timer > 0.0,
            )
        })
        .unwrap_or((false, false, false));
    let run_speed = if rampage_on {
        def.speed.max(160.0)
    } else if serum_on {
        def.speed.max(135.0)
    } else if metal_on {
        // `Brominator.UseSpecialRPC`: heavy unstoppable T-800 walk (`originalSpeed * 0.7`).
        def.speed * 0.7
    } else {
        def.speed
    };
    let jump_force = if serum_on {
        def.jump_force * 1.12
    } else {
        def.jump_force
    };
    let max_fall_speed = def.max_fall_speed;
    let jump_time = def.jump_time;
    // Exact effective fire cadence matching `fireRate + fireDelay` in each
    // bro's original C# `UseFire()` (`Assembly-CSharp.dll`).
    let fire_rate = match def.id {
        1 => 0.85,  // Brommando: fireDelay 0.75 + fireRate 0.10 (weighty RPG!)
        3 => 0.30,  // BrodellWalker: fireDelay 0.20 + fireRate 0.10 (pump shotgun!)
        5 => 0.50,  // MacBrover: fireDelay 0.30 + fireRate 0.20 (sticky dynamite!)
        7 => 0.27,  // BroDredd: fireDelay 0.10 + fireRate 0.17 (Lawgiver!)
        8 => 0.30,  // BroInBlack: fireDelay 0.20 + fireRate 0.10 (Noisy Cricket!)
        12 => 0.30, // IndianaBrones: whip crack cadence
        13 => 0.15, // AshBrolliams: 0.15s between double-barrel shots (+ 0.50s reload)
        16 => 0.42, // Brochete: fireDelay 0.42s heavy machete throw
        19 => 0.24, // TimeBro: 3-round burst cycle
        20 => 0.33, // Broniversal: 3-round burst cycle
        21 => 0.48, // ColJamesBrodock: grenade launcher
        23 => 0.48, // BroMax: heavy sawed-off shotgun (`TollBroad` fireDelay 0.40)
        26 => 0.36, // Brodator: chargeable throwing spear
        28 => 0.26, // Broheart: Claymore sword slashes
        30 => 0.22, // Broden: chain-lightning bolts
        32 => 0.25, // DirtyBrory: 6-shot .44 Magnum (+ 0.90s reload)
        33 => 0.95, // TankBro: heavy tank cannon (`fireDelay = 1.1`)
        34 => 0.16, // BroLee: rapid martial-arts flurry
        35 => 0.24, // Xebro: fast sword slashes (`RunGun` melee cadence)
        36 => 0.55, // DemolitionBro: bouncing time-bomb launcher
        37 => 0.78, // BurtBrommer: .50 cal elephant gun (`fireDelay = 0.80`)
        40 => 0.45, // Desperabro: alternating dual sawed-off shotguns
        42 => 0.42, // LeeBroxmas: 3-knife throwing burst (`fireDelay = 0.42`)
        43 => 0.58, // BronnarJensen: sticky grenade launcher (`fireDelay = 0.60`)
        46 => 0.48, // TollBroad: AA-12 explosive shotgun (`fireDelay = 0.40`)
        47 => 0.15, // TrentBroser: 800 px/s heavy rifle (`fireDelay = 0.05`)
        _ => {
            if def.fire_rate > 0.0 {
                def.fire_rate.max(0.033)
            } else {
                0.25
            }
        }
    };
    let knife_stab_height = def.knife_climb_stab_height;
    let t = time.delta_secs().clamp(0.0, MAX_DT);
    if let Some(ts) = fb.time_slow.as_deref_mut()
        && ts.timer > 0.0
    {
        ts.timer = (ts.timer - t).max(0.0);
    }

    // Quick respawn on `R`; falling into a bottomless chasm kills the hero.
    let mut pos = transform.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    if input.respawn_just_pressed {
        reset_to_spawn(&mut player, &mut transform);
        if let Some(m) = melee.as_deref_mut() {
            *m = PlayerMelee::default();
        }
        pos = player.spawn;
    } else if pos.y < -TILE * 3.0 {
        if let Some(l) = life.as_deref_mut() {
            l.dead = true;
            l.timer = 1.8;
            l.hit_applied = false;
            if let Some(m) = melee.as_deref_mut() {
                *m = PlayerMelee::default();
            }
            return;
        }
        reset_to_spawn(&mut player, &mut transform);
        pos = player.spawn;
    }

    // --- Knife melee slash timer & trigger (`V`/`F`/`U`/RMB). ---
    if let Some(m) = melee.as_deref_mut() {
        if m.cooldown > 0.0 {
            m.cooldown = (m.cooldown - t).max(0.0);
        }
        if m.timer > 0.0 {
            m.timer = (m.timer - t).max(0.0);
        }
        if input.melee_just_pressed
            && m.cooldown <= 0.0
            && !player.using_special
            && !player.on_ladder
            && player.wall_dir == 0
        {
            m.timer = MELEE_DURATION;
            m.cooldown = MELEE_COOLDOWN;
            m.struck = false;
            emit_sfx(&mut fb.sfx, Sfx::Melee);
        }
    }
    let melee_active = melee.as_deref().is_some_and(|m| m.timer > 0.0);

    // --- Frame counter (TestVanDammeAnim.Update). ---
    player.frame_counter += t;
    while player.frame_counter > player.frame_rate {
        player.frame_counter -= player.frame_rate;
        player.frame += 1;
    }

    // While BroDredd (7) is steering his RemoteRocket, arrows steer the missile
    // instead of walking Dredd (`BroDredd.controllingProjectile`).
    let remote_steering =
        def.id == 7 && fb.buffs.as_deref().is_some_and(|b| b.remote_rocket_active);
    let move_x = if remote_steering { 0.0 } else { input.move_x };

    // --- Facing. ---
    if move_x < 0.0 {
        player.facing = -1.0;
    } else if move_x > 0.0 {
        player.facing = 1.0;
    }

    // --- Special attack (PressSpecial / AnimateSpecial). ---
    let skind = special_kind(&def);
    let can_use_special = skind != BroSpecialKind::Grenade || def.special.class != "None";
    let retriggered = fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.retriggered_this_frame))
        .unwrap_or(false);
    if input.special_just_pressed
        && !retriggered
        && !player.using_special
        && !melee_active
        && player.special_ammo > 0
        && can_use_special
        && !player.on_ladder
        && player.wall_dir == 0
    {
        if skind == BroSpecialKind::IndianaRevolver {
            // `IndianaBrones.PressSpecial` (`IndianaBrones.cs:1091-1127`):
            // instant `.44 Magnum` shot (`BulletSnakeBroskin`: 800 px/s,
            // damage 15, non-explosive piercing slug, recoil ±50/+50, shake 0.4)
            // — works while running, jumping, or even swinging on the whip!
            player.special_ammo = player.special_ammo.saturating_sub(1);
            player.gun_frame = 3;
            player.gun_counter = 0.0;
            let sign = player.facing.signum();
            let origin = pos + Vec2::new(sign * 14.0, 9.0);
            let mut rdef = def.projectile;
            rdef.damage = 15;
            rdef.life = 0.5;
            rdef.explode_range = 0.0;
            rdef.max_penetrations = 8;
            let pimage = sprites.projectile.clone().unwrap_or_default();
            let vy = spread_next(&mut rng) * 0.5;
            commands.spawn((
                Bullet {
                    vel: Vec2::new(sign * 800.0, vy),
                    life: rdef.life,
                    anim_time: 0.0,
                    def: rdef,
                    pierce_left: 8,
                    hit_cooldown: 0.0,
                },
                Sprite {
                    image: pimage,
                    rect: Some(Rect::new(0.0, 0.0, rdef.frame_w, rdef.frame_h)),
                    custom_size: Some(Vec2::new(rdef.draw_w, rdef.draw_h)),
                    flip_x: sign < 0.0,
                    ..default()
                },
                Transform::from_xyz(origin.x, origin.y, Z_BULLET),
            ));
            emit_sfx(&mut fb.sfx, Sfx::Magnum);
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::MuzzleFlash {
                    pos: origin + Vec2::new(sign * 5.0, 0.0),
                    facing: sign,
                },
            );
            if let Some(sh) = fb.shake.as_deref_mut() {
                sh.add(0.4);
            }
            if fb
                .buffs
                .as_deref()
                .is_none_or(|b| b.whip_phase != WhipPhase::Attached)
            {
                player.vel.x = (player.vel.x - sign * 50.0).clamp(-220.0, 220.0);
                player.vel.y = (player.vel.y + 50.0).min(240.0);
                player.grounded = false;
            }
        } else {
            player.using_special = true;
            player.special_thrown = false;
            player.frame = 0;
            player.frame_counter = 0.0;
            player.frame_rate = SPECIAL_FRAME_RATE;
        }
    }

    // Tick Indiana Brones (`id=12`) whip timers & auto-detach if Fire released
    // or the anchored block was destroyed (`IndianaBrones.LateUpdate:204-212`).
    if def.id == 12
        && let Some(b) = fb.buffs.as_deref_mut()
    {
        b.whip_last_time = (b.whip_last_time + t).min(5.0);
        b.whip_draw_timer = (b.whip_draw_timer - t).max(0.0);
        b.whip_release_boost = (b.whip_release_boost - t).max(0.0);
        if b.whip_draw_timer <= 0.0 && b.whip_phase == WhipPhase::Inactive {
            b.whip_deflect_half = 0.0;
        }
        if b.whip_phase == WhipPhase::Attached {
            let block_broken = b
                .whip_attach_cell
                .is_some_and(|(cx, cy)| !grid.is_solid(cx as i32, cy as i32));
            if !input.fire_held || player.on_ladder || block_broken {
                detach_indiana_whip(&mut player, b);
            }
        }
    }

    // --- Ladder engagement (climb up/down onto ladders, jump off cleanly). ---
    let mut ladder_col = grid.ladder_at_feet(pos);
    if ladder_col.is_none() && input.move_y < 0.0 {
        ladder_col = grid.ladder_below_feet(pos);
    }
    if !player.on_ladder {
        if let Some(col) = ladder_col
            && input.move_y != 0.0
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
    let indiana_swinging = def.id == 12
        && !player.grounded
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.whip_phase == WhipPhase::Attached);

    if player.on_ladder {
        // Original RunClimbingLadder: horizontal input moves the bro sideways
        // (so he can dismount off the ladder) while a 5/s decay keeps the
        // sideways drift gentle; only holding Down snaps to the ladder centre.
        if input.move_x < 0.0 {
            player.vel.x = accel_left(player.vel.x, run_speed, t);
        } else if input.move_x > 0.0 {
            player.vel.x = accel_right(player.vel.x, run_speed, t);
        } else {
            player.vel.x = 0.0;
        }
        player.vel.x *= (1.0 - 5.0 * t).max(0.0);

        if input.move_y < 0.0
            && let Some(col) = ladder_col
        {
            let target_x = col as f32 * TILE;
            new_pos.x += (target_x - new_pos.x) * (20.0 * t).min(1.0);
        }

        // Vertical speed constants from RunClimbingLadder (speed = 110):
        // up accelerates 300/s to 159.9 then eases at 200/s, capped 249.9;
        // down accelerates 600/s, capped at 550, minimum 139.9.
        let speed = run_speed;
        if input.move_y > 0.0 {
            if player.vel.y < speed * 0.45 {
                player.vel.y = speed * 0.45;
            }
            if player.vel.y < speed * 1.454 {
                player.vel.y += 300.0 * t;
            } else {
                player.vel.y -= 200.0 * t;
            }
            player.vel.y = player.vel.y.min(speed * 2.272);
        } else if input.move_y < 0.0 {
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
        if input.jump_button_just_pressed || (input.jump_just_pressed && input.move_y <= 0.0) {
            player.on_ladder = false;
            player.vel.y = jump_force * 0.92;
            player.vel.x = input.move_x * run_speed;
            player.jump_hold = jump_time * 0.6;
            emit_sfx(&mut fb.sfx, Sfx::Jump);
        } else {
            let (moved, hit_x, hit_y) =
                move_and_collide(&grid, new_pos, TERRAIN_HALF, player.vel * t);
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
                if input.move_y > 0.0 || input.jump_held {
                    player.vel.y = player.vel.y.max(jump_force);
                    emit_sfx(&mut fb.sfx, Sfx::Jump);
                } else {
                    player.jump_hold = 0.0;
                }
            }
        }
    } else if indiana_swinging {
        // `IndianaBrones.LateUpdate` (`IndianaBrones.cs:225-385`): pendulum
        // grapple swing! `←/→` pumps the swing, `↑/↓` adjusts rope length,
        // `Jump` kicks into a high swing and reels in, releasing `Fire`
        // launches Indiana tangentially.
        player.wall_dir = 0;
        player.ducking = false;
        if let Some(b) = fb.buffs.as_deref_mut() {
            // Serialized `IndianaBrones.prefab` overrides (`CAB-c3d5d784...`, len=1240):
            // `rotationGravity = 11.0`, `rotationSwingForce = 3.38`, `rotationDrag = 0.8`,
            // `whipSwingLengthChangeSpeed = 144.0`, `jumpSwingRotationSpeed = 1.6`,
            // `jumpIntoSwingPullupSpeed = 110.0`.
            let origin = new_pos + Vec2::new(0.0, WHIP_OFFSET_Y);
            let len_scale = 1.0 + (1.0 - b.whip_range / WHIP_RANGE);
            let mut acc = -b.whip_angle.clamp(-0.8, 0.8) * 11.0 * len_scale;
            let pump_scale = 1.0 + (1.0 - b.whip_range / WHIP_RANGE) * 3.5;
            if move_x < -0.1 {
                acc += 3.38 * pump_scale;
                player.facing = -1.0;
            } else if move_x > 0.1 {
                acc -= 3.38 * pump_scale;
                player.facing = 1.0;
            }
            if input.jump_just_pressed {
                b.whip_rot_speed = if b.whip_angle < 0.0 { -1.6 } else { 1.6 };
                b.whip_jump_swing_timer = 0.20;
            }
            if b.whip_jump_swing_timer > 0.0 {
                b.whip_jump_swing_timer = (b.whip_jump_swing_timer - t).max(0.0);
                b.whip_range = (b.whip_range - 110.0 * t).clamp(WHIP_MIN_RANGE, WHIP_RANGE);
            }
            if input.move_y > 0.2 {
                b.whip_range = (b.whip_range - 144.0 * t).clamp(WHIP_MIN_RANGE, WHIP_RANGE);
            } else if input.move_y < -0.2 {
                b.whip_range = (b.whip_range + 144.0 * t).clamp(WHIP_MIN_RANGE, WHIP_RANGE);
            }
            b.whip_rot_speed += acc * t;
            b.whip_rot_speed *= (1.0 - t * 0.8 * pump_scale).clamp(0.5, 1.0);
            b.whip_angle = (b.whip_angle + b.whip_rot_speed * t).clamp(-1.48, 1.48);

            let radial = Vec2::new(b.whip_angle.sin(), b.whip_angle.cos()) * b.whip_range;
            let target_origin = b.whip_hit_point - radial;
            let delta = target_origin - origin;
            let (moved, hit_x, hit_y) = move_and_collide(&grid, new_pos, TERRAIN_HALF, delta);
            let actual = moved - new_pos;
            new_pos = moved;
            player.vel = if t > 1e-4 { actual / t } else { Vec2::ZERO };
            if move_x.abs() <= 0.1 && player.vel.x.abs() > 25.0 {
                player.facing = player.vel.x.signum();
            }
            if hit_x || hit_y {
                let d_now = b.whip_hit_point - (new_pos + Vec2::new(0.0, WHIP_OFFSET_Y));
                b.whip_range = d_now.length().clamp(WHIP_MIN_RANGE, WHIP_RANGE);
                b.whip_angle = d_now.x.atan2(d_now.y);
                b.whip_rot_speed *= -0.2;
            }
            let landed = standing_on_solid(&grid, new_pos, TERRAIN_HALF.x) && player.vel.y <= 0.0;
            player.grounded = landed;
            if landed && (b.whip_hit_point.y <= new_pos.y + 8.0 || input.move_y < -0.2) {
                detach_indiana_whip(&mut player, b);
            }
        }
    } else {
        // --- Ducking when grounded on solid terrain; holding Down on a
        // one-way platform drops straight through (`TestVanDammeAnim.GetGroundLayer`). ---
        let drop_through = input.move_y < 0.0;
        let on_solid_start = standing_on_solid(&grid, new_pos, TERRAIN_HALF.x);
        if drop_through && player.grounded && !on_solid_start {
            player.grounded = false;
            player.coyote = 0.0;
        }
        player.ducking = def.can_duck && player.grounded && on_solid_start && input.move_y < 0.0;

        // --- Horizontal velocity (CalculateMovement: same AddSpeed in air,
        // RunGroundFriction only on the ground, RunAirFriction is a no-op). ---
        if move_x < 0.0 {
            player.vel.x = accel_left(player.vel.x, run_speed, t);
        } else if move_x > 0.0 {
            player.vel.x = accel_right(player.vel.x, run_speed, t);
        } else if player.grounded {
            let minigun_recoiling = matches!(def.id, 10 | 44)
                && input.fire_held
                && fb.buffs.as_deref().is_some_and(|b| b.minigun_delay <= 0.0);
            if !minigun_recoiling {
                player.vel.x = apply_ground_friction(player.vel.x, t);
            } else {
                player.vel.x *= (1.0 - 3.5 * t).max(0.0);
            }
        }

        // --- Wall-slide / wall-climb probe (essential Broforce mechanic). ---
        player.wall_dir = 0;
        if def.can_wall_climb && !player.grounded {
            let push_dir = if input.move_x > 0.0 {
                1
            } else if input.move_x < 0.0 {
                -1
            } else {
                0
            };
            if push_dir != 0 && grid.wall_touching(new_pos, TERRAIN_HALF, push_dir) {
                player.wall_dir = push_dir;
            }
            wall_climbing = player.wall_dir != 0 && (input.move_y > 0.0 || input.jump_held);
        }

        // --- Coyote time & jump buffering (0.123 s). ---
        if player.grounded {
            player.coyote = jump_time;
        } else {
            player.coyote = (player.coyote - t).max(0.0);
        }
        if input.jump_just_pressed {
            player.jump_buffer = jump_time;
        } else {
            player.jump_buffer = (player.jump_buffer - t).max(0.0);
        }

        // --- Jump execution (ground/coyote jump OR wall-jump). ---
        let explicit_wall_jump =
            input.jump_button_just_pressed || (player.jump_buffer > 0.0 && input.move_y <= 0.0);
        if player.jump_buffer > 0.0 && (player.grounded || player.coyote > 0.0) {
            player.vel.y = jump_force;
            player.grounded = false;
            player.ducking = false;
            player.coyote = 0.0;
            player.jump_buffer = 0.0;
            player.jump_hold = jump_time;
            emit_sfx(&mut fb.sfx, Sfx::Jump);
        } else if player.jump_buffer > 0.0 && player.wall_dir != 0 && explicit_wall_jump {
            // Broforce wall-kick: launch up & away from the cliff face.
            let away = -(player.wall_dir as f32);
            player.vel.x = away * WALL_JUMP_X;
            player.vel.y = WALL_JUMP_Y;
            player.facing = away;
            player.wall_dir = 0;
            player.jump_buffer = 0.0;
            player.jump_hold = 0.0;
            emit_sfx(&mut fb.sfx, Sfx::Jump);
        }

        // Exact `TestVanDammeAnim.CalculateMovement` + `RunMovement` jump hold:
        // while Jump stays held during `jumpTime` (`def.jump_time` = 0.123 s for
        // Rambro, or `0.07 s` on ladder-top exit), `yI` is held at `jumpForce`
        // before gravity runs, producing the authentic ~3.5-tile full jump!
        let holding_jump = input.jump_held || (player.jump_hold > 0.0 && input.move_y > 0.0);
        let melee_now = melee.as_deref().is_some_and(|m| m.timer > 0.0);
        if holding_jump && !player.grounded && player.jump_hold > 0.0 && !melee_now {
            if player.vel.y < jump_force {
                player.vel.y = jump_force;
            }
            player.jump_hold = (player.jump_hold - t).max(0.0);
        } else {
            player.jump_hold = 0.0;
        }

        // --- Gravity / knife wall-climb / Brocketeer (27) jetpack hover. ---
        if player.grounded
            && def.id == 27
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            b.jetpack_fuel = 1.5;
        }
        if !player.grounded {
            let mut jetpack_hovering = false;
            if def.id == 27
                && input.jump_held
                && player.wall_dir == 0
                && player.vel.y <= 140.0
                && let Some(b) = fb.buffs.as_deref_mut()
                && b.jetpack_fuel > 0.0
            {
                jetpack_hovering = true;
                b.jetpack_fuel = (b.jetpack_fuel - t).max(0.0);
                player.vel.y = (player.vel.y + 1350.0 * t).min(115.0);
                b.jetpack_fx_tick -= t;
                if b.jetpack_fx_tick <= 0.0 {
                    b.jetpack_fx_tick = 0.06;
                    emit_sfx(&mut fb.sfx, Sfx::Jetpack);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::RocketSmoke {
                            pos: new_pos + Vec2::new(-player.facing * 3.0, 1.0),
                        },
                    );
                }
            }
            if jetpack_hovering {
                // Buoyant jetpack thrust replaces gravity while fuel lasts.
            } else if player.wall_dir != 0 && wall_climbing {
                if player.action != Action::WallClimb {
                    player.frame = 0;
                    player.frame_counter = 0.0;
                    player.frame_rate = WALL_CLIMB_FRAME_RATE;
                    player.last_knife_stab_y = pos.y + knife_stab_height;
                }
                animate_knife_wall_climb(&mut player, pos.y, knife_stab_height);
                // Frames 0..1 fall, 2..7 decelerate to >= 0, 8+ are the slow
                // boosted climb with a 30 px/s minimum upward speed.
                if player.frame <= 1 {
                    player.vel.y = (player.vel.y - GRAVITY * t).max(max_fall_speed);
                } else if player.frame <= 7 {
                    player.vel.y = (player.vel.y - GRAVITY * t).max(0.0);
                } else {
                    player.vel.y = (player.vel.y - GRAVITY * 0.66 * t).max(30.0);
                }
            } else if player.wall_dir != 0 {
                if player.action != Action::WallDrag {
                    player.frame = 0;
                    player.frame_counter = 0.0;
                }
                // Knife wall-drag: hold to the wall while sliding down.
                if player.vel.y > 100.0 && player.frame > 1 {
                    player.frame = 1;
                }
                player.vel.y = (player.vel.y - GRAVITY * t).max(WALL_DRAG_MAX_FALL);
            } else {
                // ApplyNormalGravity (via ApplyFallingGravity): constant 1100*t.
                player.vel.y = (player.vel.y - GRAVITY * t).max(max_fall_speed);
            }
        }

        // --- Swept AABB move & collide against terrain grid + one-way platforms. ---
        // Terrain collision uses 10x14 (< 16px tile) so 1-tile-high tunnels
        // carved by bullets are always walkable/crawlable like original Broforce.
        let prev_pos = new_pos;
        let (moved, hit_x, hit_y) = move_and_collide(&grid, new_pos, TERRAIN_HALF, player.vel * t);
        new_pos = moved;
        if hit_x {
            player.vel.x = 0.0;
        }
        if hit_y && player.vel.y > 0.0 {
            // Head bonk on ceiling stops upward velocity and jump-hold boost immediately.
            player.vel.y = 0.0;
            player.jump_hold = 0.0;
        }

        let plats = fb
            .platforms
            .as_deref()
            .map(|p| p.0.as_slice())
            .unwrap_or(&[]);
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

        let on_solid = standing_on_solid(&grid, new_pos, TERRAIN_HALF.x);
        let on_plat = standing_on_one_way_platform(plats, new_pos, TERRAIN_HALF.x, drop_through)
            .is_some()
            || grid.standing_on_ladder_top(new_pos, TERRAIN_HALF.x, drop_through);
        let grounded = (on_solid || on_plat) && player.vel.y <= 0.0;
        if grounded {
            player.vel.y = 0.0;
            player.jump_hold = 0.0;
        }
        player.grounded = grounded;
        if grounded {
            player.wall_dir = 0;
        }
    }

    // Clamp horizontally within level bounds so the player can never leave the map.
    let world_w = grid.world_size().x;
    new_pos.x = new_pos.x.clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);

    // --- Action state & animation cadence. ---
    let new_action = if player.on_ladder {
        Action::Ladder
    } else if player.wall_dir != 0 {
        if wall_climbing {
            Action::WallClimb
        } else {
            Action::WallDrag
        }
    } else if !player.grounded {
        Action::Air
    } else if player.ducking {
        if player.vel.x.abs() > 5.0 {
            Action::DuckRun
        } else {
            Action::DuckIdle
        }
    } else if player.vel.x.abs() > 5.0 {
        Action::Run
    } else {
        Action::Idle
    };
    let action_changed = new_action != player.action;
    if action_changed {
        player.action = new_action;
        // The original keeps `frame`/`counter` running across state changes;
        // only the states that own a cadence write `frameRate`.
    }
    if player.using_special {
        player.frame_rate = SPECIAL_FRAME_RATE;
    } else {
        match player.action {
            Action::Idle | Action::DuckIdle => player.frame_rate = IDLE_FRAME_RATE,
            Action::Run => player.frame_rate = RUN_FRAME_RATE,
            Action::DuckRun => {
                player.frame_rate = if def.use_new_ducking_frames {
                    RUN_FRAME_RATE
                } else {
                    0.033
                };
            }
            Action::Ladder => {
                player.frame_rate = if player.vel.y < 0.0 {
                    LADDER_DOWN_FRAME_RATE
                } else {
                    LADDER_UP_FRAME_RATE
                };
            }
            // Jumping and wall-drag keep whatever frameRate the previous state set.
            Action::Air | Action::WallDrag | Action::WallClimb => {}
        }
    }

    // --- Firing (BroBase.Update order: RunGun, then RunFiring). ---
    player.gun_counter += t;
    while player.gun_counter > GUN_ANIM_STEP {
        player.gun_counter -= GUN_ANIM_STEP;
        if player.gun_frame > 0 {
            player.gun_frame -= 1;
        }
    }
    let can_fire = !player.on_ladder
        && player.wall_dir == 0
        && !player.using_special
        && !melee_active
        && !remote_steering;
    let fire = can_fire && input.fire_held;
    let is_minigun = matches!(def.id, 10 | 44);
    let is_brobocop = def.id == 11;
    let is_bronan = def.id == 17;
    let is_brodator = def.id == 26;

    // Helper for spawning primary projectiles consistently across standard,
    // Brominator minigun, and Brobocop Auto-9 charged bursts.
    let spawn_primary_shot = |commands: &mut Commands,
                              pos: Vec2,
                              vel: Vec2,
                              pdef: bro_defs::ProjectileDef,
                              pierce: i32,
                              image: Option<Handle<Image>>,
                              color: Color,
                              facing_left: bool| {
        commands.spawn((
            Bullet {
                vel,
                life: pdef.life,
                anim_time: 0.0,
                def: pdef,
                pierce_left: pierce,
                hit_cooldown: 0.0,
            },
            Sprite {
                image: image.unwrap_or_default(),
                rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
                custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
                color,
                flip_x: facing_left,
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, Z_BULLET),
        ));
    };

    if is_minigun {
        // `Brominator` (10) & `BroCeasar` (44) `RunFiring` / `RunGun`:
        // 1) Holding fire plays `MinigunWindup2` and spins up barrel (`0.35s`
        //    Brominator / `0.45s` BroCaesar; `1/3` in Metal Mode) before bullets fire.
        // 2) Once spun up, roars at `0.033s` (30 rps), ejects spinning brass shells,
        //    and ramps `pushBackForceM` (`1.0 -> 12.0` at `+6/s`) pushing the bro
        //    backward (and slightly upward in mid-air)!
        // 3) Releasing fire plays `MiniGunWindown` and winds the barrel down over 1.5s.
        let base_windup = if def.id == 44 { 0.45 } else { 0.35 };
        let windup_target = if metal_on {
            base_windup / 3.0
        } else {
            base_windup
        };
        let mut should_fire_bullets = false;
        let mut pushback = 1.0_f32;
        if let Some(b) = fb.buffs.as_deref_mut() {
            if fire {
                if !player.was_fire {
                    b.minigun_delay = windup_target;
                    b.minigun_pushback = 1.0;
                    emit_sfx(&mut fb.sfx, Sfx::MinigunWindup);
                }
                b.minigun_wind_down = 1.5;
                b.minigun_wind_counter += t;
                while b.minigun_wind_counter >= 0.0334 {
                    b.minigun_wind_counter -= 0.0334;
                    b.minigun_wind_frame = b.minigun_wind_frame.wrapping_add(1);
                }
                if b.minigun_delay > 0.0 {
                    b.minigun_delay = (b.minigun_delay - t).max(0.0);
                    player.fire_counter = 0.0;
                } else {
                    should_fire_bullets = true;
                    b.minigun_pushback = (b.minigun_pushback + 6.0 * t).clamp(1.0, 12.0);
                    pushback = b.minigun_pushback;
                }
            } else {
                if player.was_fire {
                    emit_sfx(&mut fb.sfx, Sfx::MinigunWinddown);
                }
                b.minigun_pushback = 1.0;
                b.minigun_delay = windup_target;
                if b.minigun_wind_down > 0.0 {
                    b.minigun_wind_down = (b.minigun_wind_down - t).max(0.0);
                    b.minigun_wind_counter += t * b.minigun_wind_down;
                    while b.minigun_wind_counter >= 0.0667 {
                        b.minigun_wind_counter -= 0.0667;
                        b.minigun_wind_frame = b.minigun_wind_frame.wrapping_add(1);
                    }
                }
            }
        } else if fire {
            should_fire_bullets = true;
        }
        if should_fire_bullets {
            player.fire_counter += t;
            while player.fire_counter >= fire_rate {
                player.fire_counter -= fire_rate;
                player.gun_frame = 3;
                player.gun_counter = 0.0;
                let muzzle_y = if player.ducking { 6.0 } else { 8.0 };
                let jitter_y = spread_next(&mut rng) * 0.14;
                let origin = new_pos + Vec2::new(player.facing * 12.0, muzzle_y + jitter_y);
                let vel = Vec2::new(player.facing * BULLET_SPEED, spread_next(&mut rng) * 2.5);
                spawn_primary_shot(
                    &mut commands,
                    origin,
                    vel,
                    def.projectile,
                    1,
                    sprites.projectile.clone(),
                    Color::WHITE,
                    player.facing < 0.0,
                );
                // `Brominator.FireWeapon`: ramping backward pushback & mid-air lift!
                let mult = if metal_on { 12.0 } else { 9.5 };
                let max_slide = if player.grounded { 160.0 } else { 220.0 };
                player.vel.x =
                    (player.vel.x - player.facing * (mult * pushback)).clamp(-max_slide, max_slide);
                if !player.grounded {
                    player.vel.y = (player.vel.y + (3.5 * pushback).clamp(4.0, 18.0)).min(220.0);
                }
                emit_sfx(&mut fb.sfx, Sfx::Rifle);
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: origin,
                        facing: player.facing,
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::ShellCasing {
                        pos: origin - Vec2::new(player.facing * 5.0, 0.0),
                        facing: player.facing,
                    },
                );
            }
        }
    } else if is_brobocop {
        // `Brobocop.RunFiring` & `UseFire`:
        // - Hold fire to charge Auto-9 (`0..2.65s`, `AmmoLoading9` -> `AmmoLoadingFinish1`).
        // - Release fire (or quick tap) to unleash a 3..35-round rapid Auto-9 burst
        //   (`burstDelay = 0.0333s`, 1.25x bullet velocity = 500 px/s)!
        let mut shots_now = 0u32;
        if let Some(b) = fb.buffs.as_deref_mut() {
            if fire && b.brobocop_burst_left == 0 {
                if !b.brobocop_charging {
                    b.brobocop_charging = true;
                    b.brobocop_charge_time = 0.0;
                    b.brobocop_charge_ready = false;
                    emit_sfx(&mut fb.sfx, Sfx::BrobocopCharge);
                }
                b.brobocop_charge_time = (b.brobocop_charge_time + t).min(2.65);
                if b.brobocop_charge_time >= 2.65 && !b.brobocop_charge_ready {
                    b.brobocop_charge_ready = true;
                    emit_sfx(&mut fb.sfx, Sfx::BrobocopChargeReady);
                }
            } else if !fire && b.brobocop_charging {
                b.brobocop_charging = false;
                let total = if b.brobocop_charge_time < 0.25 {
                    3
                } else {
                    ((b.brobocop_charge_time / 0.075).round() as u32).clamp(3, 35)
                };
                b.brobocop_burst_left = total;
                b.brobocop_burst_round = if total >= 15 { 2 } else { 1 };
                b.brobocop_burst_timer = 0.0;
                b.brobocop_charge_time = 0.0;
                b.brobocop_charge_ready = false;
            }
            if b.brobocop_burst_left > 0 && can_fire {
                b.brobocop_burst_timer -= t;
                if b.brobocop_burst_timer <= 0.0 {
                    b.brobocop_burst_timer = 0.0333;
                    shots_now = b.brobocop_burst_round.min(b.brobocop_burst_left);
                    b.brobocop_burst_left -= shots_now;
                }
            }
        } else if fire && (!player.was_fire || input.fire_just_pressed) {
            shots_now = 1;
        }
        for _ in 0..shots_now {
            player.gun_frame = 3;
            player.gun_counter = 0.0;
            let muzzle_y = if player.ducking { 6.0 } else { 8.5 };
            let origin = new_pos + Vec2::new(player.facing * 10.0, muzzle_y);
            let vel = Vec2::new(
                player.facing * (BULLET_SPEED * 1.25),
                spread_next(&mut rng) * 0.7,
            );
            spawn_primary_shot(
                &mut commands,
                origin,
                vel,
                def.projectile,
                1,
                sprites.projectile.clone(),
                Color::WHITE,
                player.facing < 0.0,
            );
            emit_sfx(&mut fb.sfx, Sfx::Rifle);
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::MuzzleFlash {
                    pos: origin,
                    facing: player.facing,
                },
            );
        }
    } else if is_bronan {
        // `BronanTheBrobarian.RunGun` / `FireWeapon`:
        // - Tap Fire: quick great-sword slash + `BulletShockWave` (`250 px/s`)
        //   that deflects enemy bullets (`Blade.DeflectProjectiles`).
        // - Hold Fire (`>= 0.55s`) & release: CHARGED GREAT-SWORD WAVE — huge
        //   piercing shockwave + minor ground blast + screen shake!
        let mut release_slash: Option<bool> = None;
        if let Some(b) = fb.buffs.as_deref_mut() {
            if fire {
                if !b.bronan_charging {
                    b.bronan_charging = true;
                    b.bronan_charge_time = 0.0;
                }
                b.bronan_charge_time = (b.bronan_charge_time + t).min(1.0);
            } else if b.bronan_charging {
                let charged = b.bronan_charge_time >= 0.55;
                b.bronan_charging = false;
                b.bronan_charge_time = 0.0;
                b.deflect_timer = 0.25;
                release_slash = Some(charged);
            }
        } else if fire && (!player.was_fire || input.fire_just_pressed) {
            release_slash = Some(false);
        }
        if let Some(charged) = release_slash {
            player.gun_frame = 3;
            player.gun_counter = 0.0;
            let origin = new_pos + Vec2::new(player.facing * 14.0, 9.0);
            let mut sdef = def.projectile;
            if charged {
                sdef.damage = 18;
                sdef.draw_w = 34.0;
                sdef.draw_h = 34.0;
                sdef.life = 0.34;
                sdef.explode_range = 32.0;
                sdef.max_penetrations = 8;
                emit_sfx(&mut fb.sfx, Sfx::Explosion);
                if let Some(booms) = fb.booms.as_deref_mut() {
                    booms.write(Explosion {
                        pos: origin + Vec2::new(player.facing * 20.0, -2.0),
                        radius: 28.0,
                        damage: 14,
                    });
                }
            } else {
                sdef.damage = sdef.damage.max(6);
                emit_sfx(&mut fb.sfx, Sfx::SwordSlash);
            }
            spawn_primary_shot(
                &mut commands,
                origin,
                Vec2::new(player.facing * if charged { 320.0 } else { 250.0 }, 0.0),
                sdef,
                sdef.max_penetrations.max(4) as i32,
                sprites.projectile.clone(),
                if charged {
                    Color::srgb(1.0, 0.9, 0.5)
                } else {
                    Color::WHITE
                },
                player.facing < 0.0,
            );
        }
    } else if is_brodator {
        // `Predabro.RunFiring` (26): hold Fire to charge throwing spear (`>= 0.45s`),
        // release to hurl a high-velocity skewering spear (`560 px/s`, `damage = 18`,
        // `pierce = 8`); quick tap throws a standard `400 px/s` spear!
        let mut release_spear: Option<bool> = None;
        if let Some(b) = fb.buffs.as_deref_mut() {
            if fire {
                if !b.spear_charging {
                    b.spear_charging = true;
                    b.spear_charge_time = 0.0;
                }
                b.spear_charge_time = (b.spear_charge_time + t).min(0.8);
            } else if b.spear_charging {
                let charged = b.spear_charge_time >= 0.45;
                b.spear_charging = false;
                b.spear_charge_time = 0.0;
                release_spear = Some(charged);
            }
        } else if fire && (!player.was_fire || input.fire_just_pressed) {
            release_spear = Some(false);
        }
        if let Some(charged) = release_spear {
            player.gun_frame = 3;
            player.gun_counter = 0.0;
            let origin = new_pos + Vec2::new(player.facing * 12.0, 9.0);
            let mut sp = def.projectile;
            let speed = if charged {
                sp.damage = 18;
                sp.max_penetrations = 8;
                sp.life = 0.9;
                560.0
            } else {
                sp.damage = sp.damage.max(8);
                sp.max_penetrations = 2;
                400.0
            };
            spawn_primary_shot(
                &mut commands,
                origin,
                Vec2::new(player.facing * speed, 0.0),
                sp,
                sp.max_penetrations as i32,
                sprites.projectile.clone(),
                if charged {
                    Color::srgb(0.6, 0.92, 1.0)
                } else {
                    Color::WHITE
                },
                player.facing < 0.0,
            );
            emit_sfx(&mut fb.sfx, Sfx::Melee);
        }
    } else {
        // Tick Ash's (13) double-barrel reload, Dirty Brory's (32) 6-shot
        // Magnum cylinder reload, and TimeBro (19) / Broniversal (20) 3-round bursts.
        let mut reload_blocked = false;
        let mut extra_burst_fire = false;
        if let Some(b) = fb.buffs.as_deref_mut() {
            if def.id == 13 {
                if b.ash_reload_timer > 0.0 {
                    b.ash_reload_timer = (b.ash_reload_timer - t).max(0.0);
                    reload_blocked = true;
                    if b.ash_reload_timer <= 0.0 {
                        b.ash_shots_left = 2;
                    }
                } else if b.ash_shots_left == 0 {
                    b.ash_shots_left = 2;
                }
            } else if def.id == 32 {
                if b.dirty_reload_timer > 0.0 {
                    b.dirty_reload_timer = (b.dirty_reload_timer - t).max(0.0);
                    reload_blocked = true;
                    if b.dirty_reload_timer <= 0.0 {
                        b.dirty_shots_left = 6;
                    }
                } else if b.dirty_shots_left == 0 {
                    b.dirty_shots_left = 6;
                }
            }
            if matches!(def.id, 19 | 20) && b.burst_left > 0 && can_fire {
                b.burst_timer -= t;
                if b.burst_timer <= 0.0 {
                    b.burst_timer = if def.id == 19 { 0.035 } else { 0.07 };
                    b.burst_left -= 1;
                    extra_burst_fire = true;
                }
            }
        }
        if fire && (!player.was_fire || input.fire_just_pressed) {
            player.fire_counter = fire_rate - GUN_ANIM_STEP;
        }
        let mut shots_to_fire = usize::from(extra_burst_fire);
        if fire && !reload_blocked {
            player.fire_counter += t;
            while player.fire_counter >= fire_rate {
                player.fire_counter -= fire_rate;
                shots_to_fire += 1;
                if let Some(b) = fb.buffs.as_deref_mut() {
                    if def.id == 13 {
                        b.ash_shots_left = b.ash_shots_left.saturating_sub(1);
                        if b.ash_shots_left == 0 {
                            b.ash_reload_timer = 0.50;
                            emit_sfx(&mut fb.sfx, Sfx::Reload);
                            for dx in [4.0_f32, 7.0] {
                                emit_vfx(
                                    &mut fb.vfx,
                                    VfxEvent::ShellCasing {
                                        pos: new_pos + Vec2::new(-player.facing * dx, 9.0),
                                        facing: player.facing,
                                    },
                                );
                            }
                            break;
                        }
                    } else if def.id == 32 {
                        b.dirty_shots_left = b.dirty_shots_left.saturating_sub(1);
                        if b.dirty_shots_left == 0 {
                            b.dirty_reload_timer = 0.90;
                            emit_sfx(&mut fb.sfx, Sfx::Reload);
                            break;
                        }
                    } else if matches!(def.id, 19 | 20) {
                        // Queue 2 follow-up shots for an authentic 3-round burst!
                        b.burst_left = 2;
                        b.burst_timer = if def.id == 19 { 0.035 } else { 0.07 };
                    }
                }
            }
        }
        for _ in 0..shots_to_fire {
            player.gun_frame = 3; // FireWeapon: gunFrame = 3, SetGunSprite(3, 0)
            player.gun_counter = 0.0;
            let muzzle_y = if player.ducking { 6.0 } else { 8.0 };
            let jitter_y = spread_next(&mut rng) * 0.12; // ±2.4 px muzzle jitter
            let mut pdef = def.projectile;
            let is_noisy = pdef.class == "NoisyCricket";
            let is_plasma = pdef.class == "PlasmaBullet";

            // Dual-wielding alternating muzzles (`BroHard` 4, `Snake` 9,
            // `Desperabro` 40, `BroneyRoss` 41).
            let dual_x = if matches!(def.id, 4 | 9 | 40 | 41) {
                let alt = fb
                    .buffs
                    .as_deref_mut()
                    .map(|b| {
                        b.dual_muzzle_alt = !b.dual_muzzle_alt;
                        b.dual_muzzle_alt
                    })
                    .unwrap_or(false);
                if def.id == 41 {
                    if alt { 16.5 } else { 5.5 }
                } else if alt {
                    12.5
                } else {
                    4.5
                }
            } else {
                10.0
            };

            let origin = if is_noisy {
                new_pos + Vec2::new(player.facing * 14.0, if player.ducking { 6.5 } else { 9.5 })
            } else {
                new_pos + Vec2::new(player.facing * dual_x, muzzle_y + jitter_y)
            };

            // Indiana Brones (`id=12`): authentic `UseFire` -> 8-frame `64x64`
            // windup -> `StartWhip` (wall-clipped raycast OR overhead grapple
            // `TryAttachToBlock`) -> `UseWhip` (crack / pendulum swing)!
            if def.id == 12 {
                if let Some(b) = fb.buffs.as_deref_mut()
                    && b.whip_phase == WhipPhase::Inactive
                {
                    b.whip_phase = WhipPhase::Windup;
                    b.whip_from_jump = !player.grounded;
                    b.whip_gun_frame = if b.whip_last_time < 0.133 { 6 } else { 8 };
                    b.whip_gun_counter = 0.0;
                    b.whip_last_time = 0.0;
                    b.whip_attach_cell = None;
                    b.whip_hit_cell = None;
                    b.whip_extend_time = 0.0;
                    if player.wall_dir != 0 {
                        player.vel.x = -player.wall_dir as f32 * 190.0;
                        player.vel.y += 70.0;
                        player.wall_dir = 0;
                    }
                    emit_sfx(&mut fb.sfx, Sfx::Whip);
                }
                continue;
            }

            // BaBroracus (`id=2`): billowing 2-stream short-range flamethrower cone
            // (`120 px/s + xI` and `150 px/s + xI` with vertical scatter).
            if def.id == 2 {
                let image = sprites.projectile.clone();
                let facing_left = player.facing < 0.0;
                for (base_vx, y_off, spread_y) in [(120.0_f32, 6.0, 30.0), (150.0, 7.0, 35.0)] {
                    let fpos = new_pos + Vec2::new(player.facing * 11.0, y_off);
                    let fvel = Vec2::new(
                        player.facing * base_vx + player.vel.x * 0.55,
                        spread_next(&mut rng) * (spread_y / BULLET_SPREAD),
                    );
                    spawn_primary_shot(
                        &mut commands,
                        fpos,
                        fvel,
                        pdef,
                        1,
                        image.clone(),
                        Color::WHITE,
                        facing_left,
                    );
                }
                emit_sfx(&mut fb.sfx, Sfx::Flame);
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: origin,
                        facing: player.facing,
                    },
                );
                continue;
            }

            if def.id == 21 {
                // `ColJamesBrodock`: authentic arcing bouncing Grenade Launcher
                // (`shootGrenadeSpeedX = 250, shootGrenadeSpeedY = 60`), NOT a shotgun!
                pdef.gravity = 380.0;
                pdef.bounce_x = 0.55;
                pdef.bounce_y = 0.55;
                pdef.friction = 0.85;
                pdef.explode_range = 42.0;
                pdef.damage = pdef.damage.max(18);
                pdef.life = 1.15;
                pdef.affect_scenery = true;
            } else if def.id == 36 {
                // `DemolitionBro`: arcing bouncing time-bomb (`vx = 165, vy = 115`).
                pdef.gravity = 380.0;
                pdef.bounce_x = 0.6;
                pdef.bounce_y = 0.65;
                pdef.friction = 0.88;
                pdef.explode_range = pdef.explode_range.max(40.0);
                pdef.damage = pdef.damage.max(18);
                pdef.life = 1.35;
                pdef.affect_scenery = true;
            } else if def.id == 43 {
                // `BronnarJensen`: arcing sticky grenade launcher (`300, 60`).
                pdef.gravity = 380.0;
                pdef.bounce_x = 0.2;
                pdef.bounce_y = 0.2;
                pdef.explode_range = pdef.explode_range.max(38.0);
                pdef.damage = pdef.damage.max(18);
                pdef.life = 1.15;
                pdef.affect_scenery = true;
            } else if def.id == 38 {
                // `BrondleFly`: arcing corrosive acid slime spit.
                pdef.gravity = 320.0;
                pdef.life = 0.85;
            } else if def.id == 32 {
                // `DirtyHarry`: high-impact piercing .44 Magnum round.
                pdef.damage = pdef.damage.max(14);
                pdef.max_penetrations = 4;
            } else if def.id == 37 {
                // `BroGummer`: devastating `.50 cal` Elephant Gun round.
                pdef.damage = pdef.damage.max(20);
                pdef.max_penetrations = 8;
            } else if def.id == 30 {
                // `Broden`: chain-lightning electric bolts + mini-zap stun!
                pdef.damage = pdef.damage.max(6);
                pdef.max_penetrations = 4;
                pdef.life = 0.26;
                if let Some(stuns) = fb.stuns.as_deref_mut() {
                    stuns.write(FlashStun {
                        pos: origin + Vec2::new(player.facing * 26.0, 0.0),
                        radius: 44.0,
                    });
                }
            } else if def.id == 46 {
                // `TollBroad.FireWeapon` sets main projectile damage to 5.
                pdef.damage = 5;
            } else if matches!(def.id, 24 | 28 | 31 | 34 | 35 | 45) {
                // Melee & blade masters (`TheBrode` 24, `BroveHeart` 28,
                // `TheBrolander` 31, `BroLee` 34, `Xebro` 35, `BrocSnipes` 45):
                // fast piercing melee arc + bullet deflection (`DeflectProjectiles`)!
                pdef.life = if matches!(def.id, 28 | 31) {
                    0.14
                } else {
                    0.09
                };
                pdef.damage = pdef.damage.max(6);
                pdef.max_penetrations = 6;
                pdef.wide = true;
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.deflect_timer = 0.24;
                }
                player.vel.x = (player.vel.x + player.facing * 45.0).clamp(-185.0, 185.0);
                if def.id == 34 && !player.grounded {
                    player.vel.y = player.vel.y.max(45.0);
                }
            }
            if def.id == 14 {
                // Anderbro (`Nebro.FireWeapon`): kung-fu melee punch wave + bullet deflection
                // + mid-air forward punch air-dash!
                pdef.life = 0.085;
                pdef.damage = 5;
                pdef.max_penetrations = 4;
                pdef.affect_scenery = true;
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.deflect_timer = 0.24;
                }
                if !player.grounded {
                    player.vel.x = player.facing * 175.0;
                    player.vel.y = player.vel.y.max(40.0);
                }
            } else if def.id == 6 {
                // Brade (`Blade.FireWeapon`): katana slash deflects enemy bullets + brief boost!
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.deflect_timer = 0.22;
                }
                player.vel.x = (player.vel.x + player.facing * 45.0).clamp(-180.0, 180.0);
            }

            let image = sprites.projectile.clone();
            let cherry_air_hover = def.id == 22 && !player.grounded;
            let bullet_vel = if cherry_air_hover {
                // `CherryBroling.UseFire`: mid-air prosthetic leg machine-gun
                // aims downward (`(0, -370)` or angled `(±240, -300)`) and
                // hovers Cherry upward on recoil!
                Vec2::new(input.move_x * 240.0 + spread_next(&mut rng) * 1.4, -370.0)
            } else {
                match def.id {
                    1 => Vec2::new(player.facing * 150.0, 0.0), // Brommando RPG
                    3 | 13 => Vec2::new(player.facing * 300.0, spread_next(&mut rng) * 0.5),
                    4 | 41 => Vec2::new(player.facing * 450.0, spread_next(&mut rng) * 1.4),
                    5 => Vec2::new(player.facing * 100.0 + player.vel.x * 0.7, 105.0),
                    6 | 28 | 31 => Vec2::new(player.facing * 250.0, 0.0),
                    7 | 19 => Vec2::new(player.facing * 320.0, spread_next(&mut rng) * 0.5),
                    8 => Vec2::new(player.facing * 700.0, 0.0), // NoisyCricket
                    9 => Vec2::new(player.facing * 300.0, spread_next(&mut rng) * 2.2),
                    14 => Vec2::new(player.facing * 240.0, 0.0), // Anderbro punch
                    16 | 42 => Vec2::new(player.facing * 270.0, 0.0), // Machete/knife
                    18 => Vec2::new(player.facing * 700.0, spread_next(&mut rng) * 0.4),
                    20 => Vec2::new(player.facing * 420.0, spread_next(&mut rng) * 0.8),
                    21 => Vec2::new(player.facing * 250.0 + player.vel.x * 0.4, 65.0),
                    23 | 46 => Vec2::new(player.facing * 300.0, spread_next(&mut rng) * 0.6),
                    24 | 34 | 35 | 45 => Vec2::new(player.facing * 360.0, 0.0),
                    25 => Vec2::new(player.facing * 320.0, 0.0), // Suppressed PPK
                    29 => Vec2::new(player.facing * 340.0, 0.0), // Brofessional pistol
                    30 => Vec2::new(player.facing * 380.0, spread_next(&mut rng) * 0.6),
                    32 => Vec2::new(player.facing * 750.0, 0.0), // Dirty Brory .44
                    33 => Vec2::new(player.facing * 280.0, 0.0), // Tank Bro cannon
                    36 => Vec2::new(player.facing * 165.0 + player.vel.x * 0.5, 115.0),
                    37 => Vec2::new(player.facing * 1100.0, 0.0), // Burt .50 cal
                    38 => Vec2::new(
                        player.facing * 165.0 + player.vel.x * 0.6,
                        55.0 + spread_next(&mut rng) * 0.8,
                    ),
                    39 => Vec2::new(player.facing * 400.0, 0.0), // Broffy stake
                    40 => Vec2::new(player.facing * 360.0, spread_next(&mut rng) * 0.6),
                    43 => Vec2::new(player.facing * 300.0 + player.vel.x * 0.3, 65.0),
                    47 => Vec2::new(player.facing * 800.0, spread_next(&mut rng) * 0.4),
                    _ => Vec2::new(player.facing * BULLET_SPEED, spread_next(&mut rng) * 1.35),
                }
            };
            let pierce = match pdef.class {
                "BulletSnakeBroskin" | "BulletShockWave" | "None" => {
                    pdef.max_penetrations.max(1) as i32
                }
                "FlameShotgunProjectile" => 6,
                _ => {
                    if matches!(def.id, 14 | 24 | 28 | 30 | 31 | 34 | 35 | 39 | 45) {
                        pdef.max_penetrations.max(3) as i32
                    } else {
                        1
                    }
                }
            };
            let (spawn_pos, vel, color) = if is_noisy || is_plasma || matches!(def.id, 14 | 34) {
                (origin, bullet_vel, Color::NONE)
            } else if cherry_air_hover {
                (new_pos + Vec2::new(0.0, 2.0), bullet_vel, Color::WHITE)
            } else if def.id == 30 {
                (origin, bullet_vel, Color::srgb(0.45, 0.92, 1.0))
            } else if pdef.sprite.is_some() {
                (origin, bullet_vel, Color::WHITE)
            } else {
                (
                    new_pos + Vec2::new(player.facing * 8.0, 6.0),
                    if def.id == 35 { bullet_vel } else { Vec2::ZERO },
                    Color::NONE,
                )
            };
            let facing_left = player.facing < 0.0;
            spawn_primary_shot(
                &mut commands,
                spawn_pos,
                vel,
                pdef,
                pierce,
                image.clone(),
                color,
                facing_left,
            );
            // Weapon recoil impulses matching original C# `FireWeapon` / `UseFire`:
            if is_noisy {
                player.vel.y = (player.vel.y + 150.0).min(260.0);
                player.vel.x = (player.vel.x - player.facing * 185.0).clamp(-260.0, 260.0);
                player.grounded = false;
            } else if cherry_air_hover {
                player.vel.y = (player.vel.y + 48.0).min(175.0);
            } else if def.id == 37 {
                // Burt Brommer `.50 cal` Elephant Gun massive kickback (`xIBlast = 110`).
                player.vel.x = (player.vel.x - player.facing * 135.0).clamp(-220.0, 220.0);
            } else if def.id == 33 {
                // Tank Bro heavy cannon recoil.
                player.vel.x = (player.vel.x - player.facing * 110.0).clamp(-200.0, 200.0);
            } else if matches!(def.id, 23 | 32 | 46) {
                // Heavy shotgun / .44 Magnum kickback.
                player.vel.x = (player.vel.x - player.facing * 55.0).clamp(-180.0, 180.0);
            }
            emit_sfx(
                &mut fb.sfx,
                if def.id == 14 {
                    Sfx::Melee
                } else {
                    weapon_sfx(pdef.class, def.id)
                },
            );
            // Brass shell casings for bullet/shotgun weapons.
            if matches!(
                def.id,
                0 | 3 | 20 | 22 | 23 | 25 | 27 | 29 | 32 | 37 | 40 | 41 | 46 | 47
            ) {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::ShellCasing {
                        pos: origin - Vec2::new(player.facing * 6.0, 0.0),
                        facing: player.facing,
                    },
                );
            }
            if is_noisy {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::NoisyMuzzleKick {
                        pos: origin,
                        facing: player.facing,
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::NoisyBeamSegment {
                        pos: origin + Vec2::new(player.facing * 8.0, 0.0),
                        frame_time: 0.025,
                    },
                );
            } else if def.id == 30 {
                // Broden electric arc crackle!
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::NoisyBeamSegment {
                        pos: origin + Vec2::new(player.facing * 10.0, 0.0),
                        frame_time: 0.02,
                    },
                );
            } else if is_plasma {
                emit_vfx(&mut fb.vfx, VfxEvent::PlasmaTrail { pos: origin });
            } else if pdef.sprite.is_some()
                && !matches!(
                    def.id,
                    5 | 6 | 14 | 16 | 24 | 28 | 31 | 34 | 35 | 38 | 39 | 42 | 45
                )
            {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: origin,
                        facing: player.facing,
                    },
                );
            }
            if def.id == 46 {
                for (pel_vel, pel_damage) in toll_broad_pellets(player.facing) {
                    let mut pd = pdef;
                    pd.damage = pel_damage;
                    spawn_primary_shot(
                        &mut commands,
                        origin,
                        pel_vel,
                        pd,
                        6,
                        image.clone(),
                        Color::WHITE,
                        facing_left,
                    );
                }
            } else if def.id == 42 {
                // `LeeBroxmas.FireWeapon`: throws 3-knife spread (`0, +20, -20`).
                for vy in [-22.0_f32, 22.0] {
                    spawn_primary_shot(
                        &mut commands,
                        origin,
                        Vec2::new(player.facing * 270.0, vy),
                        pdef,
                        pierce,
                        image.clone(),
                        Color::WHITE,
                        facing_left,
                    );
                }
            } else if matches!(def.id, 3 | 13 | 23 | 40) {
                // Shotgun bros (`BrodellWalker`, `AshBrolliams`, `BroMax`, `Desperabro`):
                // authentic 5-pellet cone!
                let base_spd = if def.id == 40 { 360.0 } else { 300.0 };
                for (spd_m, vy) in [
                    (0.93_f32, -50.0_f32),
                    (0.96, -24.0),
                    (0.96, 24.0),
                    (0.93, 50.0),
                ] {
                    let pel_vel = Vec2::new(
                        player.facing * (base_spd * spd_m),
                        vy + spread_next(&mut rng) * 0.5,
                    );
                    spawn_primary_shot(
                        &mut commands,
                        origin,
                        pel_vel,
                        pdef,
                        pierce,
                        image.clone(),
                        Color::WHITE,
                        facing_left,
                    );
                }
            }
        }
    }
    player.was_fire = fire;

    // --- Indiana Brones (`id=12`) whip windup, `StartWhip`, and `UseWhip` ---
    if def.id == 12
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.whip_phase == WhipPhase::Windup
    {
        let origin = new_pos + Vec2::new(0.0, WHIP_OFFSET_Y);
        if b.whip_gun_frame <= 2 {
            b.whip_extend_time += t * 3.0;
        }
        b.whip_gun_counter += t;
        while b.whip_gun_counter >= 0.02 && b.whip_phase == WhipPhase::Windup {
            b.whip_gun_counter -= 0.02;
            b.whip_gun_frame -= 1;
            if b.whip_gun_frame == 2 {
                // `IndianaBrones.StartWhip`: try overhead grapple if airborne
                // & holding Fire, else raycast solid terrain up to 102.4 px.
                b.whip_extend_time = 0.02;
                let attached = if (b.whip_from_jump || !player.grounded) && input.fire_held {
                    try_attach_whip_to_block(&grid, origin, player.facing)
                } else {
                    None
                };
                if let Some((hit, cx, cy)) = attached {
                    b.whip_attach_cell = Some((cx, cy));
                    b.whip_hit_cell = Some((cx, cy));
                    b.whip_hit_point = hit;
                    b.whip_dir = (hit - origin).normalize_or_zero();
                    b.whip_range = origin.distance(hit).clamp(WHIP_MIN_RANGE, WHIP_RANGE);
                } else {
                    let dir = if !player.grounded && (input.jump_held || input.move_y > 0.3) {
                        Vec2::new(player.facing, 1.0).normalize()
                    } else {
                        Vec2::new(player.facing, 0.0)
                    };
                    b.whip_dir = dir;
                    let max_d = WHIP_RANGE * 0.8;
                    if let Some((hit, cx, cy)) = raycast_solid_terrain(&grid, origin, dir, max_d) {
                        b.whip_hit_point = hit;
                        b.whip_hit_cell = Some((cx, cy));
                    } else {
                        b.whip_hit_point = origin + dir * max_d;
                        b.whip_hit_cell = None;
                    }
                }
            } else if b.whip_gun_frame <= 0 {
                // `IndianaBrones.UseWhip`: engage pendulum swing if attached &
                // Fire held, otherwise crack the whip along `origin..=hit_point`!
                if b.whip_attach_cell.is_some() && input.fire_held {
                    b.whip_phase = WhipPhase::Attached;
                    let to_anchor = b.whip_hit_point - origin;
                    b.whip_range = to_anchor.length().clamp(WHIP_MIN_RANGE, WHIP_RANGE);
                    b.whip_angle = to_anchor.x.atan2(to_anchor.y);
                    // `CalculateRotationBasedOnStartingVelocity` with the exact
                    // serialized `IndianaBrones.prefab` override
                    // `velocityToRopeAngularVelocityRatio = -8.0`.
                    let dir_v = Vec2::new(b.whip_angle.sin(), b.whip_angle.cos());
                    let tang = Vec2::new(dir_v.y, -dir_v.x);
                    let spd = player.vel.length();
                    let vn = if spd > 1.0 {
                        player.vel / spd
                    } else {
                        Vec2::ZERO
                    };
                    b.whip_rot_speed = ((tang.dot(vn) - (-tang).dot(vn)) / b.whip_range.max(18.0))
                        * -8.0
                        * spd.sqrt();
                    player.vel = Vec2::ZERO;
                } else {
                    b.whip_phase = WhipPhase::Inactive;
                    b.whip_attach_cell = None;
                    b.whip_draw_timer = 0.08;
                    b.whip_extend_time = 1.0;
                    let span = b.whip_hit_point - origin;
                    let dist = span.length().max(16.0);
                    let dir = span / dist;
                    let whip_def = bro_defs::ProjectileDef {
                        class: "None",
                        sprite: None,
                        frame_w: 16.0,
                        frame_h: 16.0,
                        frames: 1,
                        draw_w: 24.0,
                        draw_h: 16.0,
                        damage: 5,
                        life: 0.07,
                        size: 16.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 8,
                    };
                    // Place whip hitboxes strictly inside `origin..=whip_hit_point`.
                    let count = ((dist / 28.0).ceil() as usize).clamp(1, 4);
                    for k in 1..=count {
                        let frac = k as f32 / count as f32;
                        let p = origin + dir * (dist * frac).min(dist - 4.0).max(8.0);
                        commands.spawn((
                            Bullet {
                                vel: dir * 60.0,
                                life: whip_def.life,
                                anim_time: 0.0,
                                def: whip_def,
                                pierce_left: 8,
                                hit_cooldown: 0.0,
                            },
                            Sprite {
                                color: Color::NONE,
                                custom_size: Some(Vec2::splat(16.0)),
                                ..default()
                            },
                            Transform::from_xyz(p.x, p.y, Z_BULLET),
                        ));
                    }
                    // `Map.HitProjectiles` + `Map.PanicUnits` along the whip span.
                    let mid = (origin + b.whip_hit_point) * 0.5;
                    b.deflect_timer = 0.16;
                    b.whip_deflect_center = mid;
                    b.whip_deflect_half = (dist * 0.5).max(16.0);
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: mid,
                            radius: (dist * 0.55).max(24.0),
                        });
                    }
                    // `IndianaBrones.UseWhip` (line 587): deal `damage = 2` to struck terrain!
                    if let Some((tx, ty)) = b.whip_hit_cell
                        && let Some(hp) = fb.terrain_hp.as_deref_mut()
                    {
                        match damage_terrain_cell(&mut grid, hp, tx, ty, 2) {
                            CellDamageResult::IgnitedBarrel => {
                                if let Some(d) = fb.dirty.as_deref_mut() {
                                    d.0 = true;
                                }
                                commands.spawn((
                                    BarrelExplosion {
                                        timer: 0.25,
                                        radius: 48.0,
                                        damage: 25,
                                        fire: false,
                                    },
                                    Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                                ));
                            }
                            CellDamageResult::Destroyed(raw) => {
                                if let Some(d) = fb.dirty.as_deref_mut() {
                                    d.0 = true;
                                }
                                if let Some(bp) = fb.bridges.as_deref_mut() {
                                    schedule_bridge_crumble(&grid, bp, tx, ty, raw == 4);
                                }
                                if let Some(cp) = fb.collapses.as_deref_mut() {
                                    schedule_collapse_above(&grid, cp, tx, ty, raw, 0.65);
                                }
                                emit_vfx(
                                    &mut fb.vfx,
                                    VfxEvent::TileChip {
                                        pos: b.whip_hit_point,
                                        wood: matches!(raw, 4 | 18),
                                        count: 4,
                                    },
                                );
                            }
                            CellDamageResult::Chipped(raw) => {
                                emit_vfx(
                                    &mut fb.vfx,
                                    VfxEvent::TileChip {
                                        pos: b.whip_hit_point,
                                        wood: matches!(raw, 4 | 18),
                                        count: 3,
                                    },
                                );
                            }
                            CellDamageResult::None => {}
                        }
                    }
                    if let Some(sh) = fb.shake.as_deref_mut() {
                        sh.add(0.18);
                    }
                }
            }
        }
    }

    // --- Special attack: frame 4 releases the bro's unique special, frame 7 ends. ---
    if player.using_special {
        if player.frame >= 4 && !player.special_thrown {
            player.special_thrown = true;
            player.special_ammo = player.special_ammo.saturating_sub(1);
            let sign = player.facing.signum();
            let origin = new_pos + Vec2::new(sign * 10.0, 8.0);
            let sdef = def.special;
            let simage = sprites
                .special
                .clone()
                .unwrap_or_else(|| sprites.grenade.clone());
            let pimage = sprites.projectile.clone().unwrap_or_else(|| simage.clone());
            let mut spawn_special_proj = |pos: Vec2,
                                          vel: Vec2,
                                          pdef: bro_defs::ProjectileDef,
                                          pierce: i32,
                                          img: Handle<Image>,
                                          visible: bool| {
                commands.spawn((
                    Bullet {
                        vel,
                        life: pdef.life,
                        anim_time: 0.0,
                        def: pdef,
                        pierce_left: pierce,
                        hit_cooldown: 0.0,
                    },
                    Sprite {
                        image: img,
                        rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
                        custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
                        color: if visible { Color::WHITE } else { Color::NONE },
                        flip_x: vel.x < 0.0 || (vel.x == 0.0 && sign < 0.0),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_BULLET),
                ));
            };

            match skind {
                BroSpecialKind::DrunkRocketBarrage => {
                    // Brommando (1): authentic staggered 4-rocket `DrunkRocket` barrage
                    // spaced `0.1333s` apart (`Brommando.UseSpecial` / `Update`),
                    // launching at `150 px/s` with accelerating wavy flight!
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    let rdef = bro_defs::ProjectileDef {
                        class: "DrunkRocket",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(10),
                        life: 1.7,
                        size: 8.0,
                        affect_scenery: true,
                        wide: false,
                        horizontal: true,
                        explode_range: sdef.range.max(28.0),
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 0,
                    };
                    if def.id == 1
                        && let Some(b) = fb.buffs.as_deref_mut()
                    {
                        commands.spawn((
                            Bullet {
                                vel: Vec2::new(sign * 150.0, 0.0),
                                life: rdef.life,
                                anim_time: 0.0,
                                def: rdef,
                                pierce_left: 1,
                                hit_cooldown: 0.0,
                            },
                            Sprite {
                                image: simage.clone(),
                                rect: Some(Rect::new(0.0, 0.0, rdef.frame_w, rdef.frame_h)),
                                custom_size: Some(Vec2::new(rdef.draw_w, rdef.draw_h)),
                                flip_x: sign > 0.0,
                                ..default()
                            },
                            Transform::from_xyz(origin.x, origin.y, Z_BULLET),
                        ));
                        b.brommando_barrage_left = 3;
                        b.brommando_barrage_timer = 0.1333;
                        b.brommando_barrage_dir = sign;
                    } else if def.id == 33 {
                        // `TankBro.UseSpecial`: heavy 6-shell falling tank barrage (`barageCount`)!
                        for step in 0..6 {
                            let dx = sign * (42.0 + step as f32 * 26.0);
                            commands.spawn((
                                Bullet {
                                    vel: Vec2::new(sign * 35.0, -290.0),
                                    life: 1.5,
                                    anim_time: 0.0,
                                    def: rdef,
                                    pierce_left: 1,
                                    hit_cooldown: 0.0,
                                },
                                Sprite {
                                    image: simage.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, rdef.frame_w, rdef.frame_h)),
                                    custom_size: Some(Vec2::new(rdef.draw_w, rdef.draw_h)),
                                    flip_x: sign > 0.0,
                                    ..default()
                                },
                                Transform::from_xyz(
                                    new_pos.x + dx,
                                    new_pos.y + 150.0 + step as f32 * 24.0,
                                    Z_BULLET,
                                ),
                            ));
                        }
                    } else {
                        // `BroCeasar` (44): leaps forward (`210, 160`) + DrunkRocket salvo +
                        // bidirectional ground shockwave!
                        player.vel.x = sign * 210.0;
                        player.vel.y = 160.0;
                        player.grounded = false;
                        if let Some(l) = life.as_deref_mut() {
                            l.invuln = l.invuln.max(0.45);
                        }
                        for (i, vy) in [-42.0_f32, -14.0, 14.0, 42.0].into_iter().enumerate() {
                            let pos = origin + Vec2::new(sign * (i as f32 * 4.0), 0.0);
                            commands.spawn((
                                Bullet {
                                    vel: Vec2::new(sign * 200.0, vy),
                                    life: rdef.life,
                                    anim_time: i as f32 * 0.22,
                                    def: rdef,
                                    pierce_left: 1,
                                    hit_cooldown: 0.0,
                                },
                                Sprite {
                                    image: simage.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, rdef.frame_w, rdef.frame_h)),
                                    custom_size: Some(Vec2::new(rdef.draw_w, rdef.draw_h)),
                                    flip_x: sign > 0.0,
                                    ..default()
                                },
                                Transform::from_xyz(pos.x, pos.y, Z_BULLET),
                            ));
                        }
                        if let Some(booms) = fb.booms.as_deref_mut() {
                            booms.write(Explosion {
                                pos: new_pos + Vec2::new(sign * 20.0, 6.0),
                                radius: 48.0,
                                damage: 20,
                            });
                        }
                        for dir in [-1.0_f32, 1.0] {
                            commands.spawn((
                                DelayExplosion {
                                    timer: 0.10,
                                    radius: 36.0,
                                    damage: 18,
                                },
                                Transform::from_xyz(new_pos.x + dir * 34.0, new_pos.y + 4.0, 0.0),
                            ));
                        }
                    }
                }
                BroSpecialKind::TurkeyBomb => {
                    // MacBrover (5): throws real 32x32 TURKEY decoy that lures Mooks
                    // and detonates on 2nd Special press or after 3.5 s in an 80 px blast.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let (gx, gy, vx, vy) = (
                        new_pos.x + sign * 10.0,
                        new_pos.y + 12.0,
                        sign * 150.0,
                        130.0,
                    );
                    commands.spawn((
                        Grenade {
                            vel: Vec2::new(vx, vy),
                            life: 3.5,
                            spin: 0.0,
                            def: sdef,
                            stuck: false,
                        },
                        HologramDecoy { timer: 3.5 },
                        Sprite {
                            image: simage,
                            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                            flip_x: sign < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(gx, gy, Z_BULLET - 0.1),
                    ));
                }
                BroSpecialKind::KatanaDash => {
                    // Brade (6), TheBrode (24 Five-Point Palm), Broden (30 Lightning Dash),
                    // BroLee (34 directional flurry kick), BroctorDeath (45 Knife Dash).
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let dash_speed = if def.id == 30 { 440.0 } else { 410.0 };
                    let dy = if def.id == 34 && input.move_y.abs() > 0.1 {
                        input.move_y.signum() * 240.0
                    } else {
                        player.vel.y.max(45.0)
                    };
                    player.vel.x = sign * dash_speed;
                    player.vel.y = dy;
                    player.grounded = false;
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(0.5);
                    }
                    let dash_def = bro_defs::ProjectileDef {
                        class: "None",
                        sprite: None,
                        frame_w: 16.0,
                        frame_h: 16.0,
                        frames: 1,
                        draw_w: 28.0,
                        draw_h: 22.0,
                        damage: sdef.damage.max(14),
                        life: 0.24,
                        size: 16.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 12,
                    };
                    spawn_special_proj(
                        origin,
                        Vec2::new(sign * dash_speed, if def.id == 34 { dy * 0.5 } else { 0.0 }),
                        dash_def,
                        12,
                        Handle::default(),
                        false,
                    );
                    if def.id == 24 {
                        // TheBrode: Five-Point Palm Exploding Heart delayed blast ahead.
                        commands.spawn((
                            DelayExplosion {
                                timer: 0.45,
                                radius: 48.0,
                                damage: 28,
                            },
                            Transform::from_xyz(new_pos.x + sign * 56.0, new_pos.y + 8.0, 0.0),
                        ));
                    } else if def.id == 30 {
                        // Broden: Lightning Dash shocks & stuns along the path.
                        if let Some(fl) = fb.flash.as_deref_mut() {
                            fl.timer = fl.timer.max(0.14);
                        }
                        if let Some(stuns) = fb.stuns.as_deref_mut() {
                            stuns.write(FlashStun {
                                pos: new_pos + Vec2::new(sign * 40.0, 8.0),
                                radius: 72.0,
                            });
                        }
                        commands.spawn((
                            DelayExplosion {
                                timer: 0.12,
                                radius: 44.0,
                                damage: 18,
                            },
                            Transform::from_xyz(new_pos.x + sign * 48.0, new_pos.y + 8.0, 0.0),
                        ));
                    }
                }
                BroSpecialKind::RemoteRocket => {
                    // BroDredd (7): player-steerable `RemoteRocket` (`rocket_dredd`)!
                    // Arrows/WASD steer in 360 degrees; 2nd Special detonates on command!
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
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(30),
                        life: 3.5,
                        size: 8.0,
                        affect_scenery: true,
                        wide: false,
                        horizontal: false,
                        explode_range: sdef.range.max(48.0),
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 0,
                    };
                    spawn_special_proj(origin, Vec2::new(sign * 185.0, 0.0), mdef, 1, simage, true);
                    if let Some(b) = fb.buffs.as_deref_mut() {
                        b.remote_rocket_active = true;
                    }
                }
                BroSpecialKind::Neuralyzer => {
                    // BroInBlack (`Brononymous`, 8): Neuralyzer flash wipes/stuns
                    // all enemies in a huge forward cone!
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    if let Some(fl) = fb.flash.as_deref_mut() {
                        fl.timer = fl.timer.max(0.28);
                    }
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos + Vec2::new(sign * 56.0, 8.0),
                            radius: sdef.range.max(120.0),
                        });
                    }
                }
                BroSpecialKind::MetalMode => {
                    // Brominator (10): 6.0 s T-800 Metal Mode (swaps body/gun/avatar
                    // to authentic metal sheets, full invuln, speed boost + burst).
                    emit_sfx(&mut fb.sfx, Sfx::Shotgun);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    if let Some(b) = fb.buffs.as_deref_mut() {
                        b.metal_timer = 5.5;
                    }
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(6.0);
                    }
                }
                BroSpecialKind::LockOnVolley => {
                    // Brobocop (11): `RobrocopTargetingSystem`! Spawns the sweeping
                    // neon-green RoboCop crosshair + laser scan lines that lock onto
                    // enemies/cages and fire a homing volley on 2nd Special press
                    // or after 5.0 s (`Brobocop.UseSpecial` / `FireSpecial`).
                    emit_sfx(&mut fb.sfx, Sfx::TargetBeep);
                    commands.spawn(BrobocopTargeting::new(
                        new_pos + Vec2::new(sign * 18.0, 10.0),
                        Vec2::new(sign, 0.0),
                    ));
                }
                BroSpecialKind::IndianaRevolver => {
                    // Handled instantaneously in `PressSpecial` above so Indiana
                    // can fire his `.44 Magnum` while running, jumping, or swinging!
                }
                BroSpecialKind::ChainsawRampage => {
                    // Ash Brolliams (13) `UseSpecial`: full `5.5s` Chainsaw Rampage
                    // (invuln, speed 160, bloody HUD portrait, `chainsaw_fulltilt`,
                    // continuous forward chainsaw shred!).
                    emit_sfx(&mut fb.sfx, Sfx::Chainsaw);
                    if let Some(b) = fb.buffs.as_deref_mut() {
                        b.rampage_timer = 5.5;
                        b.rampage_tick = 0.0;
                    }
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(5.5);
                    }
                    player.vel.x = sign * 240.0;
                }
                BroSpecialKind::BulletReturnZone => {
                    // Anderbro (`Nebro`, 14): ProjectileReturnZone catches & reflects
                    // enemy bullets back as lethal player bullets for 2.2 s!
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    if let Some(b) = fb.buffs.as_deref_mut() {
                        b.return_zone_timer = 2.2;
                    }
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(2.2);
                    }
                    if let Some(fl) = fb.flash.as_deref_mut() {
                        fl.timer = fl.timer.max(0.14);
                    }
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: 88.0,
                        });
                    }
                }
                BroSpecialKind::SummonTwinBro => {
                    // Boondock Bros (15): summons Billy Connolly buddy sprite + 6-round twin volley.
                    emit_sfx(&mut fb.sfx, Sfx::Shotgun);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    for vy in [-60.0_f32, -36.0, -12.0, 12.0, 36.0, 60.0] {
                        spawn_special_proj(
                            origin,
                            Vec2::new(sign * 420.0, vy),
                            def.projectile,
                            2,
                            pimage.clone(),
                            true,
                        );
                    }
                    if sprites.special.is_some() {
                        commands.spawn((
                            TeleportFx {
                                timer: 1.8,
                                duration: 1.8,
                                frames: 1,
                                frame_w: 32.0,
                                frame_h: 32.0,
                            },
                            Sprite {
                                image: simage,
                                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                                custom_size: Some(Vec2::splat(32.0)),
                                flip_x: sign < 0.0,
                                ..default()
                            },
                            Transform::from_xyz(
                                new_pos.x - sign * 16.0,
                                new_pos.y + SPRITE_OFFSET_Y,
                                Z_PLAYER - 0.1,
                            ),
                        ));
                    }
                }
                BroSpecialKind::MacheteFan => {
                    // Brochete (16: authentic `knifeSprayCount = 12` 180-degree fan at 320 px/s!)
                    // & LeeBroxmas (42: 4-knife spray).
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let mdef = bro_defs::ProjectileDef {
                        class: sdef.class,
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(5),
                        life: 0.65,
                        size: 8.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 4,
                    };
                    if def.id == 16 {
                        for i in 0..12 {
                            let ang = -0.82 + (i as f32 / 11.0) * 1.64;
                            let v = Vec2::from_angle(ang).rotate(Vec2::new(sign * 320.0, 0.0));
                            spawn_special_proj(origin, v, mdef, 4, simage.clone(), true);
                        }
                    } else {
                        // `LeeBroxmas` (42): authentic `knifeSprayCount = 12` at `520 px/s`!
                        for i in 0..12 {
                            let ang = -0.68 + (i as f32 / 11.0) * 1.36;
                            let v = Vec2::from_angle(ang).rotate(Vec2::new(sign * 520.0, 0.0));
                            spawn_special_proj(origin, v, mdef, 4, simage.clone(), true);
                        }
                    }
                }
                BroSpecialKind::GroundShockwave => {
                    // Bronan (17) `PressSpecial`/`UseSpecial`: leaps up & forward
                    // (`yI = 260, xIBlast = 180`), hot flash, and slams a huge
                    // bidirectional shockwave (`leftWave` + `rightWave`)!
                    emit_sfx(&mut fb.sfx, Sfx::Explosion);
                    player.vel.y = 240.0;
                    player.vel.x = sign * 165.0;
                    player.grounded = false;
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(0.5);
                    }
                    if let Some(fl) = fb.flash.as_deref_mut() {
                        fl.timer = fl.timer.max(0.18);
                    }
                    if let Some(booms) = fb.booms.as_deref_mut() {
                        booms.write(Explosion {
                            pos: new_pos + Vec2::new(0.0, 6.0),
                            radius: 56.0,
                            damage: 25,
                        });
                    }
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: 112.0,
                        });
                    }
                    for dir in [-1.0_f32, 1.0] {
                        for step in 1..=3 {
                            commands.spawn((
                                DelayExplosion {
                                    timer: 0.09 * step as f32,
                                    radius: 36.0,
                                    damage: 20,
                                },
                                Transform::from_xyz(
                                    new_pos.x + dir * (28.0 * step as f32),
                                    new_pos.y + 4.0,
                                    0.0,
                                ),
                            ));
                        }
                    }
                }
                BroSpecialKind::FlameWall => {
                    // Ellen Ripbro (18) & The Brofessional (29): marching FlameWallExplosion!
                    emit_sfx(&mut fb.sfx, Sfx::Flame);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    for step in 1..=5 {
                        commands.spawn((
                            DelayExplosion {
                                timer: 0.08 * step as f32,
                                radius: 34.0,
                                damage: 22,
                            },
                            Transform::from_xyz(
                                new_pos.x + sign * (24.0 * step as f32),
                                new_pos.y + 6.0,
                                0.0,
                            ),
                        ));
                    }
                }
                BroSpecialKind::TimeSlow => {
                    // TimeBro (19): bullet-time slow-motion for 4.0 s.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    if let Some(ts) = fb.time_slow.as_deref_mut() {
                        ts.timer = 4.0;
                    }
                }
                BroSpecialKind::SuperSoldierSerum => {
                    // Broniversal Soldier (20): 6.0 s super-soldier serum + radial ReviveBlast.
                    emit_sfx(&mut fb.sfx, Sfx::Explosion);
                    if let Some(b) = fb.buffs.as_deref_mut() {
                        b.serum_timer = 6.0;
                    }
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(6.0);
                    }
                    if let Some(booms) = fb.booms.as_deref_mut() {
                        booms.write(Explosion {
                            pos: new_pos + Vec2::new(0.0, 8.0),
                            radius: 56.0,
                            damage: 25,
                        });
                    }
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: 88.0,
                        });
                    }
                }
                BroSpecialKind::SomersaultRocket => {
                    // Cherry Broling (22): invulnerable somersault + 2 RocketGrenades!
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    player.vel.y = 260.0;
                    player.vel.x = -sign * 80.0;
                    player.grounded = false;
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(0.55);
                    }
                    let rdef = bro_defs::ProjectileDef {
                        class: "Rocket",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(15),
                        life: 0.75,
                        size: 8.0,
                        affect_scenery: true,
                        wide: false,
                        horizontal: false,
                        explode_range: sdef.range.max(48.0),
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 0,
                    };
                    for (vx, vy) in [(sign * 220.0, -180.0), (sign * 120.0, -240.0)] {
                        spawn_special_proj(
                            origin,
                            Vec2::new(vx, vy),
                            rdef,
                            1,
                            simage.clone(),
                            true,
                        );
                    }
                }
                BroSpecialKind::Boomerang => {
                    // Bro Max (23): throws real `Boomerang` (16x16x8) that returns & is caught!
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let bdef = bro_defs::ProjectileDef {
                        class: "Boomerang",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(6),
                        life: 1.5,
                        size: 8.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: false,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 8,
                    };
                    spawn_special_proj(
                        origin,
                        Vec2::new(sign * 240.0, 20.0),
                        bdef,
                        8,
                        simage,
                        true,
                    );
                }
                BroSpecialKind::SpyGadgets => {
                    // DoubleBroSeven (25): cycles 4 authentic Bond gadgets:
                    // 0 = Martini Glass bomb, 1 = Tear Gas grenade,
                    // 2 = Laser Watch sweep, 3 = Jetpack BlastOff.
                    let gadget = fb
                        .buffs
                        .as_deref_mut()
                        .map(|b| {
                            let cur = b.bond_gadget % 4;
                            b.bond_gadget = (cur + 1) % 4;
                            cur
                        })
                        .unwrap_or(0);
                    match gadget {
                        0 => {
                            // Martini Glass explosive cocktail.
                            emit_sfx(&mut fb.sfx, Sfx::Melee);
                            let mdef = bro_defs::SpecialDef {
                                class: "MartiniGlass",
                                ..sdef
                            };
                            commands.spawn((
                                Grenade {
                                    vel: Vec2::new(sign * 210.0, 140.0),
                                    life: GRENADE_LIFE,
                                    spin: sign * 14.0,
                                    def: mdef,
                                    stuck: false,
                                },
                                Sprite {
                                    image: simage,
                                    rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                                    custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                                    ..default()
                                },
                                Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
                            ));
                        }
                        1 => {
                            // Tear Gas grenade (`special/25_teargas.rgba`).
                            emit_sfx(&mut fb.sfx, Sfx::Melee);
                            let tg_img = sprites.alt_special.clone().unwrap_or(simage);
                            let tg_def = bro_defs::SpecialDef {
                                class: "GrenadeTearGas",
                                range: 64.0,
                                ..sdef
                            };
                            commands.spawn((
                                Grenade {
                                    vel: Vec2::new(sign * 195.0, 145.0),
                                    life: 1.4,
                                    spin: sign * 12.0,
                                    def: tg_def,
                                    stuck: false,
                                },
                                Sprite {
                                    image: tg_img,
                                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                    custom_size: Some(Vec2::splat(16.0)),
                                    ..default()
                                },
                                Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
                            ));
                        }
                        2 => {
                            // Laser Watch piercing beam sweep!
                            emit_sfx(&mut fb.sfx, Sfx::Rifle);
                            let ldef = bro_defs::ProjectileDef {
                                class: "BulletSnakeBroskin",
                                sprite: def.projectile.sprite,
                                frame_w: def.projectile.frame_w,
                                frame_h: def.projectile.frame_h,
                                frames: def.projectile.frames,
                                draw_w: 28.0,
                                draw_h: 6.0,
                                damage: 18,
                                life: 0.32,
                                size: 10.0,
                                affect_scenery: true,
                                wide: true,
                                horizontal: true,
                                explode_range: 24.0,
                                gravity: 0.0,
                                bounce_x: 0.0,
                                bounce_y: 0.0,
                                friction: 0.0,
                                max_penetrations: 10,
                            };
                            for vy in [-30.0_f32, 0.0, 30.0] {
                                spawn_special_proj(
                                    origin,
                                    Vec2::new(sign * 560.0, vy),
                                    ldef,
                                    10,
                                    pimage.clone(),
                                    true,
                                );
                            }
                        }
                        _ => {
                            // Jetpack Escape!
                            emit_sfx(&mut fb.sfx, Sfx::Rocket);
                            player.vel.y = 385.0;
                            player.grounded = false;
                            if let Some(booms) = fb.booms.as_deref_mut() {
                                booms.write(Explosion {
                                    pos: new_pos - Vec2::new(0.0, 6.0),
                                    radius: 40.0,
                                    damage: 20,
                                });
                            }
                        }
                    }
                }
                BroSpecialKind::StealthCloak => {
                    // Brodator (`Predabro`, 26): 4.5 s Stealth Cloak (swaps to stealth
                    // sheets & hides from Mooks) + fires blue shoulder plasma bolt (`Bullet4blue`)!
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    if let Some(b) = fb.buffs.as_deref_mut() {
                        b.stealth_timer = 4.5;
                    }
                    let bdef = bro_defs::ProjectileDef {
                        class: "BulletSeeking",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(12),
                        life: 1.0,
                        size: 8.0,
                        affect_scenery: true,
                        wide: false,
                        horizontal: true,
                        explode_range: 28.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 0,
                    };
                    spawn_special_proj(
                        origin + Vec2::new(0.0, 4.0),
                        Vec2::new(sign * 380.0, 0.0),
                        bdef,
                        1,
                        simage,
                        true,
                    );
                }
                BroSpecialKind::JetpackBlastOff => {
                    // The Brocketeer (27): Jetpack BlastOff + downward flame wall.
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    player.vel.y = 390.0;
                    player.grounded = false;
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(0.4);
                    }
                    if let Some(booms) = fb.booms.as_deref_mut() {
                        booms.write(Explosion {
                            pos: new_pos - Vec2::new(0.0, 6.0),
                            radius: 44.0,
                            damage: 20,
                        });
                    }
                }
                BroSpecialKind::FreedomWarcry => {
                    // Broveheart (28): FREEDOM warcry scares/stuns enemies + throws 32x32 Claymore!
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    if let Some(fl) = fb.flash.as_deref_mut() {
                        fl.timer = fl.timer.max(0.12);
                    }
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: 110.0,
                        });
                    }
                    let swdef = bro_defs::ProjectileDef {
                        class: "BroveheartSword",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(14),
                        life: 0.75,
                        size: 14.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 220.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 8,
                    };
                    spawn_special_proj(
                        origin,
                        Vec2::new(sign * 320.0, 70.0),
                        swdef,
                        8,
                        simage,
                        true,
                    );
                }
                BroSpecialKind::QuickeningStorm => {
                    // The Brolander (31): Quickening lightning storm zaps enemies in 110 px!
                    emit_sfx(&mut fb.sfx, Sfx::Explosion);
                    if let Some(fl) = fb.flash.as_deref_mut() {
                        fl.timer = fl.timer.max(0.24);
                    }
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: 120.0,
                        });
                    }
                    for (i, dx) in [-72.0_f32, -28.0, 28.0, 72.0].into_iter().enumerate() {
                        commands.spawn((
                            DelayExplosion {
                                timer: 0.06 * (i as f32 + 1.0),
                                radius: 42.0,
                                damage: 28,
                            },
                            Transform::from_xyz(new_pos.x + dx, new_pos.y + 8.0, 0.0),
                        ));
                    }
                }
                BroSpecialKind::Chakram => {
                    // `Xebro.ThrowChakram` (35): boomerang disc that returns and is caught.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let pdef = chakram_def(sdef);
                    spawn_special_proj(
                        new_pos + Vec2::new(sign * 6.5, 6.5),
                        Vec2::new(sign * 140.0, 0.0),
                        pdef,
                        6,
                        simage,
                        true,
                    );
                }
                BroSpecialKind::RemoteSniper => {
                    // Burt Brommer (`BroGummer`, 37): guided anti-materiel `Remote Bullet`
                    // (`remoteProjectileSpeed = 800`, piercing, `Sfx::Sniper`, heavy kickback!).
                    emit_sfx(&mut fb.sfx, Sfx::Sniper);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    let sn = bro_defs::ProjectileDef {
                        class: "BulletSeeking",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(28),
                        life: 1.5,
                        size: 8.0,
                        affect_scenery: true,
                        wide: false,
                        horizontal: true,
                        explode_range: 20.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 10,
                    };
                    spawn_special_proj(origin, Vec2::new(sign * 800.0, 0.0), sn, 10, simage, true);
                    player.vel.x = (player.vel.x - sign * 110.0).clamp(-220.0, 220.0);
                }
                BroSpecialKind::TeleFrag => {
                    // Seth Brondle (`BrondleFly`, 38): teleports ~96 px forward with
                    // `BrondleFly_teleport` (64x32x6) VFX and TeleFrags enemies at destination!
                    emit_sfx(&mut fb.sfx, Sfx::Explosion);
                    let old_pos = new_pos;
                    let max_steps = 6;
                    let mut dest = old_pos;
                    for step in 1..=max_steps {
                        let cand = Vec2::new(
                            (old_pos.x + sign * 16.0 * step as f32)
                                .clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
                            old_pos.y,
                        );
                        if !collides_solid_centered(
                            &grid,
                            cand + Vec2::new(0.0, TERRAIN_HALF.y),
                            TERRAIN_HALF,
                        ) {
                            dest = cand;
                        } else {
                            break;
                        }
                    }
                    new_pos = dest;
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(0.4);
                    }
                    if sprites.special.is_some() {
                        for p in [old_pos, dest] {
                            commands.spawn((
                                TeleportFx {
                                    timer: 0.24,
                                    duration: 0.24,
                                    frames: sdef.frames.max(1),
                                    frame_w: sdef.frame_w,
                                    frame_h: sdef.frame_h,
                                },
                                Sprite {
                                    image: simage.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                                    custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                                    ..default()
                                },
                                Transform::from_xyz(p.x, p.y + SPRITE_OFFSET_Y, Z_BULLET),
                            ));
                        }
                    }
                    if let Some(booms) = fb.booms.as_deref_mut() {
                        booms.write(Explosion {
                            pos: dest + Vec2::new(0.0, 8.0),
                            radius: sdef.range.max(36.0),
                            damage: sdef.damage.max(30),
                        });
                    }
                }
                BroSpecialKind::MariachiSerenade => {
                    // Desperabro (40): Mariachi guitar serenade charms/stuns enemies
                    // then unleashes a delayed barrage of blasts!
                    emit_sfx(&mut fb.sfx, Sfx::Shotgun);
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: sdef.range.max(115.0),
                        });
                    }
                    for vy in [-48.0_f32, -16.0, 16.0, 48.0] {
                        spawn_special_proj(
                            origin,
                            Vec2::new(sign * 360.0, vy),
                            def.projectile,
                            2,
                            pimage.clone(),
                            true,
                        );
                    }
                    for (i, dx) in [36.0_f32, 72.0, 108.0].into_iter().enumerate() {
                        commands.spawn((
                            DelayExplosion {
                                timer: 0.35 + 0.14 * i as f32,
                                radius: 36.0,
                                damage: 22,
                            },
                            Transform::from_xyz(new_pos.x + sign * dx, new_pos.y + 8.0, 0.0),
                        ));
                    }
                }
                BroSpecialKind::StickySwarm => {
                    // Broney Ross (41): throws a 3-grenade sticky swarm!
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let st_def = bro_defs::SpecialDef {
                        class: "GrenadeSticky",
                        ..sdef
                    };
                    for (vx, vy) in [(160.0_f32, 130.0), (210.0, 160.0), (260.0, 120.0)] {
                        commands.spawn((
                            Grenade {
                                vel: Vec2::new(sign * vx, vy),
                                life: 1.4,
                                spin: sign * 12.0,
                                def: st_def,
                                stuck: false,
                            },
                            Sprite {
                                image: simage.clone(),
                                rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                                custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                                ..default()
                            },
                            Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
                        ));
                    }
                }
                BroSpecialKind::RcBuggy => {
                    // Bronnar Jensen (43): deploys real `Dolph_Buggy_anim` (32x32x17) RC car
                    // that drives along terrain and detonates on enemies, fuse, or 2nd press!
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    commands.spawn((
                        RemoteControlCar {
                            vel: Vec2::new(sign * 130.0, 40.0),
                            dir: sign,
                            life: 4.5,
                            anim_time: 0.0,
                            damage: sdef.damage.max(50),
                            range: sdef.range.max(50.0),
                        },
                        Sprite {
                            image: simage,
                            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                            flip_x: sign < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(
                            new_pos.x + sign * 14.0,
                            new_pos.y + 16.0,
                            Z_BULLET - 0.1,
                        ),
                    ));
                }
                BroSpecialKind::Grenade => {
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let launch_x = if def.id == 21 { 235.0 } else { 200.0 };
                    let (gx, gy, vx, vy) = if player.ducking {
                        (new_pos.x + sign * 6.0, new_pos.y + 3.0, sign * 30.0, 70.0)
                    } else {
                        (
                            new_pos.x + sign * 8.0,
                            new_pos.y + 8.0,
                            sign * launch_x,
                            150.0,
                        )
                    };
                    commands.spawn((
                        Grenade {
                            vel: Vec2::new(vx, vy),
                            life: GRENADE_LIFE,
                            spin: sign * 12.0,
                            def: sdef,
                            stuck: false,
                        },
                        Sprite {
                            image: simage,
                            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                            ..default()
                        },
                        Transform::from_xyz(gx, gy, Z_BULLET - 0.2),
                    ));
                }
            }
        }
        if player.frame >= 7 {
            player.using_special = false;
            player.special_thrown = false;
            player.frame = 0;
            player.frame_counter = 0.0;
        }
    }

    // --- Knife melee strike at peak of slash arc. ---
    if let Some(m) = melee.as_deref_mut()
        && m.timer > 0.0
        && m.timer <= MELEE_STRIKE_AT
        && !m.struck
    {
        m.struck = true;
        let slash_pos = new_pos + Vec2::new(player.facing * 12.0, 9.0);
        let slash_def = bro_defs::ProjectileDef {
            class: "MeleeKnife",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 20.0,
            draw_h: 20.0,
            damage: 5,
            life: 0.06,
            size: 10.0,
            affect_scenery: false,
            wide: true,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 8,
        };
        commands.spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: slash_def.life,
                anim_time: 0.0,
                def: slash_def,
                pierce_left: 8,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(slash_pos.x, slash_pos.y, Z_BULLET),
        ));
        // Knife also carves adjacent soft blocks / ignites barrels right in front.
        if let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(
            &grid,
            new_pos + Vec2::new(0.0, 9.0),
            slash_pos + Vec2::new(player.facing * 4.0, 0.0),
            Vec2::splat(3.5),
        ) {
            if grid.raw(tx as i32, ty as i32) == 16 {
                let variant = crate::terrain::barrel_variant_at(&grid, fb.level.as_deref(), tx, ty);
                grid.cells[ty][tx] = 0;
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                let (radius, fire) = match variant {
                    2 => (64.0, false),
                    1 => (48.0, true),
                    _ => (48.0, false),
                };
                commands.spawn((
                    BarrelExplosion {
                        timer: 0.24,
                        radius,
                        damage: 25,
                        fire,
                    },
                    Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                ));
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::BarrelSparks {
                        pos: Vec2::new(tx as f32 * TILE, ty as f32 * TILE),
                    },
                );
            } else if let Some(hp) = fb.terrain_hp.as_deref_mut() {
                match damage_terrain_cell(&mut grid, hp, tx, ty, 3) {
                    CellDamageResult::Destroyed(raw) => {
                        if let Some(d) = fb.dirty.as_deref_mut() {
                            d.0 = true;
                        }
                        if let Some(pending) = fb.bridges.as_deref_mut() {
                            crate::terrain::schedule_bridge_crumble(
                                &grid,
                                pending,
                                tx,
                                ty,
                                raw == 4,
                            );
                        }
                        if let Some(pending) = fb.collapses.as_deref_mut() {
                            crate::terrain::schedule_collapse_above(
                                &grid, pending, tx, ty, raw, 0.55,
                            );
                        }
                        let wood = matches!(raw, 4 | 18);
                        emit_sfx(
                            &mut fb.sfx,
                            if wood {
                                Sfx::TileBreakWood
                            } else if matches!(raw, 2 | 8 | 21) {
                                Sfx::TileBreakStone
                            } else {
                                Sfx::TileBreakDirt
                            },
                        );
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::TileChip {
                                pos: hit_pos,
                                wood,
                                count: 5,
                            },
                        );
                    }
                    CellDamageResult::Chipped(raw) => {
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::TileChip {
                                pos: hit_pos,
                                wood: matches!(raw, 4 | 18),
                                count: 2,
                            },
                        );
                    }
                    CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
                }
            }
        }
    }

    // --- Apply transforms and sprite frames. ---
    transform.translation.x = new_pos.x;
    transform.translation.y = new_pos.y + SPRITE_OFFSET_Y;
    body_sprite.flip_x = player.facing < 0.0;
    let (body_col, body_row) = if let Some(m) = melee.as_deref()
        && m.timer > 0.0
    {
        // Universal knife melee slash: row 10 cols 0..5.
        let elapsed = (MELEE_DURATION - m.timer).max(0.0);
        let col = ((elapsed / MELEE_DURATION) * 6.0).floor().clamp(0.0, 5.0) as usize;
        (col, 10)
    } else if player.using_special {
        // AnimateSpecial (useNewThrowingFrames = 1): cols 17..24 row 4.
        (17 + player.frame.clamp(0, 7) as usize, 4)
    } else {
        match player.action {
            Action::WallDrag => wall_drag_frame(player.frame, player.knife_hand, player.vel.y),
            Action::WallClimb => {
                let climbed = new_pos.y + knife_stab_height - player.last_knife_stab_y;
                wall_climb_frame(player.frame, player.knife_hand, climbed)
            }
            _ => body_frame_with_flags(
                player.action,
                player.frame,
                player.vel,
                def.use_new_ducking_frames,
            ),
        }
    };
    body_sprite.rect = Some(frame_rect(body_col, body_row));

    if let Ok((mut gun_tf, mut gun_sprite, mut gun_vis)) = gun_q.single_mut() {
        let indiana_whip_windup = def.id == 12
            && fb
                .buffs
                .as_deref()
                .is_some_and(|b| b.whip_phase == WhipPhase::Windup && b.whip_gun_frame >= 1);
        if !can_fire && !indiana_whip_windup {
            *gun_vis = Visibility::Hidden;
        } else if indiana_whip_windup && let Some(b) = fb.buffs.as_deref() {
            // `IndianaBrones.SetWhipSprite` (`IndianaBrones.cs:759-770, 819-820`):
            // `64x64` overhead whip frames `1..=8` at `y = 64..128` of `12_gun.rgba`.
            // Hat/torso sit 16 px below center in each 64x64 cell (`y=43..61` vs
            // `y=11..31` in 32x32 body), so `gun_tf.y` shifts up by exact `+16.0`.
            *gun_vis = Visibility::Inherited;
            let whip_col = (9 - b.whip_gun_frame).clamp(1, 8) as f32;
            let off = gun_offset(player.action, player.vel.y);
            gun_tf.translation.x = new_pos.x + off.x * player.facing;
            gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + 16.0 + off.y;
            gun_sprite.flip_x = player.facing < 0.0;
            gun_sprite.custom_size = Some(Vec2::splat(64.0));
            gun_sprite.rect = Some(Rect::new(
                whip_col * 64.0,
                64.0,
                (whip_col + 1.0) * 64.0,
                128.0,
            ));
            gun_sprite.color = Color::WHITE;
        } else {
            *gun_vis = Visibility::Inherited;
            gun_sprite.custom_size = Some(Vec2::splat(BODY_SIZE));
            let off = gun_offset(player.action, player.vel.y);
            gun_tf.translation.x = new_pos.x + off.x * player.facing;
            gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + off.y;
            gun_sprite.flip_x = player.facing < 0.0;
            let (gun_col, gun_row) = if is_minigun && let Some(b) = fb.buffs.as_deref() {
                // `Brominator` (10) & `BroCeasar` (44) `RunGun`: row 0 cols 1..7 roaring
                // muzzle flames while firing; row 1 cols 0..14 spinning minigun barrel.
                if fire && b.minigun_delay <= 0.0 {
                    (1 + (b.minigun_wind_frame % 7), 0)
                } else if (fire && b.minigun_delay > 0.0) || b.minigun_wind_down > 0.0 {
                    (b.minigun_wind_frame % 15, 1)
                } else {
                    (0, 0)
                }
            } else if player.gun_frame > 0 {
                (player.gun_frame as usize, 0)
            } else if matches!(player.action, Action::DuckRun) {
                // AnimateActualDuckingRunning: SetGunSprite(8 + frame % 8, 1).
                (8 + (player.frame.max(0) % 8) as usize, 1)
            } else if player.action == Action::Run {
                ((player.frame.max(0) % 8) as usize, 1)
            } else {
                (0, 0)
            };
            gun_sprite.rect = Some(frame_rect(gun_col, gun_row));
            if is_brobocop
                && let Some(b) = fb.buffs.as_deref()
                && b.brobocop_charging
            {
                let blink = (b.brobocop_charge_time.powf(1.5) * 15.0).sin() > 0.0;
                gun_sprite.color = if b.brobocop_charge_ready {
                    Color::srgb(1.0, 0.35, 0.35)
                } else if blink {
                    Color::srgb(1.0, 0.65, 0.65)
                } else {
                    Color::WHITE
                };
            } else if is_bronan
                && let Some(b) = fb.buffs.as_deref()
                && b.bronan_charging
            {
                gun_sprite.color = if b.bronan_charge_time >= 0.55 {
                    Color::srgb(1.0, 0.92, 0.4)
                } else {
                    Color::srgb(1.0, 0.95, 0.78)
                };
            } else if is_brodator
                && let Some(b) = fb.buffs.as_deref()
                && b.spear_charging
            {
                gun_sprite.color = if b.spear_charge_time >= 0.45 {
                    Color::srgb(0.45, 0.92, 1.0)
                } else {
                    Color::srgb(0.8, 0.95, 1.0)
                };
            } else if gun_sprite.color != Color::WHITE {
                gun_sprite.color = Color::WHITE;
            }
        }
    }
}

/// Handles the death delay, lives--, HUD update, checkpoint respawn and first-
/// appearance cutscene/roster switch for the respawned bro.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_player_life(
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut lives: ResMut<PlayerLives>,
    hud: Res<HudSprites>,
    mut pending: ResMut<PendingBroSwitch>,
    active: Option<Res<ActiveBroDef>>,
    mut cutscene_queue: ResMut<crate::cutscene::CutsceneQueue>,
    mut seen_intros: ResMut<crate::cutscene::SeenIntros>,
    mut fail: ResMut<crate::flow::MissionFail>,
    mut set: ParamSet<(
        Query<&mut Sprite, With<crate::hud::HudLivesText>>,
        Query<&mut Sprite, With<crate::hud::HudAvatar>>,
        Query<
            (
                &mut PlayerLife,
                &mut Player,
                &mut Transform,
                &mut Sprite,
                &mut Visibility,
            ),
            Without<GunVisual>,
        >,
        Query<(&mut Transform, &mut Visibility), With<GunVisual>>,
    )>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let (dead, hit_applied, grounded) = {
        let mut pq = set.p2();
        let Ok((mut life, player, _, _, _)) = pq.single_mut() else {
            return;
        };
        if life.invuln > 0.0 {
            life.invuln = (life.invuln - dt).max(0.0);
        }
        (life.dead, life.hit_applied, player.grounded)
    };
    if !dead {
        return;
    }
    if !hit_applied {
        // `PlayerHasDiedRPC` -> `Player.RemoveLife`: the life is spent at the
        // moment of death, HUD shows LIVES N and the skull avatar, and the
        // body switches to the original death frame (col 4 falling / col 5
        // grounded; `AnimateDeath`).
        lives.0 = lives.0.saturating_sub(1);
        emit_sfx(&mut sfx, Sfx::Hurt);
        let digit = (lives.0 as usize).min(9);
        if let Some(handle) = hud.lives.get(digit) {
            for mut text in &mut set.p0() {
                text.image = handle.clone();
            }
        }
        for mut avatar in &mut set.p1() {
            avatar.image = hud.dead_avatar.clone();
        }
        {
            let mut pq = set.p2();
            if let Ok((mut life, _player, tf, mut body, _vis)) = pq.single_mut() {
                life.hit_applied = true;
                body.rect = Some(frame_rect(if grounded { 5 } else { 4 }, 0));
                emit_vfx(
                    &mut vfx,
                    VfxEvent::BloodBurst {
                        pos: tf.translation.truncate(),
                        count: 10,
                        big: true,
                    },
                );
            }
        }
        for (_, mut gv) in &mut set.p3() {
            *gv = Visibility::Hidden;
        }
    }
    let timer = {
        let mut pq = set.p2();
        let Ok((mut life, mut player, mut tf, mut body, _)) = pq.single_mut() else {
            return;
        };
        // Let a corpse fall if airborne OR if the floor beneath it was destroyed.
        if let Some(grid) = grid.as_deref() {
            let pos = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if player.grounded && !standing_on_solid(grid, pos, TERRAIN_HALF.x) {
                player.grounded = false;
                body.rect = Some(frame_rect(4, 0));
            }
            if !player.grounded {
                player.vel.x = apply_ground_friction(player.vel.x, dt);
                player.vel.y = (player.vel.y - GRAVITY * dt).max(-400.0);
                let (moved, _, hit_y) = move_and_collide(grid, pos, TERRAIN_HALF, player.vel * dt);
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + SPRITE_OFFSET_Y;
                if (hit_y && player.vel.y < 0.0) || standing_on_solid(grid, moved, TERRAIN_HALF.x) {
                    player.grounded = true;
                    player.vel = Vec2::ZERO;
                    body.rect = Some(frame_rect(5, 0));
                }
            }
        }
        life.timer -= dt;
        life.timer
    };
    if timer > 0.0 {
        return;
    }
    if lives.0 == 0 {
        if !fail.active {
            fail.active = true;
            fail.timer = 0.0;
            fail.overlay_spawned = false;
            fail.restart = false;
        }
        return;
    }
    let mut respawn_pos = Vec2::ZERO;
    {
        let mut pq = set.p2();
        if let Ok((mut life, mut player, mut tf, mut body, mut vis)) = pq.single_mut() {
            life.dead = false;
            life.timer = 0.0;
            life.invuln = 1.0;
            life.hit_applied = false;
            reset_to_spawn(&mut player, &mut tf);
            body.rect = Some(frame_rect(0, 0));
            respawn_pos = tf.translation.truncate();
            *vis = Visibility::Inherited;
        }
    }
    for (mut gtf, mut gv) in &mut set.p3() {
        gtf.translation.x = respawn_pos.x;
        gtf.translation.y = respawn_pos.y;
        *gv = Visibility::Inherited;
    }
    for mut avatar in &mut set.p1() {
        avatar.image = hud.avatar.clone();
    }
    let current = active.map(|a| a.0).unwrap_or(bro_defs::BROS[0]);
    let next = next_bro_def(current);
    pending.0 = Some(next);
    pending.1 = true;
    if let Some(slot) = seen_intros.0.get_mut(next.id)
        && !*slot
        && crate::assets::bro_intros::by_id(next.id).is_some()
    {
        *slot = true;
        cutscene_queue.0 = Some(next.id);
    }
}

#[derive(Component)]
pub struct Grenade {
    pub vel: Vec2,
    pub life: f32,
    pub spin: f32,
    pub def: bro_defs::SpecialDef,
    pub stuck: bool,
}

/// Decoy spawned by `GrenadeHologram`; fades out after 2 s.
#[derive(Component)]
pub struct HologramDecoy {
    pub timer: f32,
}

/// Barrel chain-reaction explosion (short warning fuse after blast hits it).
#[derive(Component)]
pub struct BarrelExplosion {
    pub timer: f32,
    pub radius: f32,
    pub damage: i32,
    pub fire: bool,
}

/// Delayed secondary explosion (airstrike/lingering fire/fire pools).
#[derive(Component)]
pub struct DelayExplosion {
    pub timer: f32,
    pub radius: f32,
    pub damage: i32,
}

/// Explosion event emitted when a grenade fuse ends (`Grenade.Death`).
/// FlashBang stun pulse (does not damage, blinds Mooks in radius).
#[derive(Message)]
pub struct FlashStun {
    pub pos: Vec2,
    pub radius: f32,
}

/// Freeze pulse emitted by Demolition Bro's Freeze Bomb (`FreezeGrenade`).
#[derive(Message)]
pub struct FreezePulse {
    pub pos: Vec2,
    pub radius: f32,
}

/// Bronnar Jensen's RC Explosive Buggy (`Dolph_Buggy_anim`, 32×32).
#[derive(Component)]
pub struct RemoteControlCar {
    pub vel: Vec2,
    pub dir: f32,
    pub life: f32,
    pub anim_time: f32,
    pub damage: i32,
    pub range: f32,
}

/// Short-lived special visual overlay (`BrondleFly_teleport`, `indierope`,
/// `boondockbro_leeroy_anim`).
#[derive(Component)]
pub struct TeleportFx {
    pub timer: f32,
    pub duration: f32,
    pub frames: u32,
    pub frame_w: f32,
    pub frame_h: f32,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct Explosion {
    pub pos: Vec2,
    pub radius: f32,
    pub damage: i32,
}

/// Blue plasma sonic explosion emitted by Bro in Black's `NoisyCricket`.
#[derive(Message, Clone, Copy, Debug)]
pub struct NoisyExplosion(pub Explosion);

/// `RobrocopTargetingSystem` active state for Brobocop (`id=11`) special:
/// sweeps a neon-green crosshair & scan lines at `125 px/s`, locks green `[ ]`
/// reticles onto Mooks/Satan/Cages within range, and fires a rapid homing Auto-9
/// volley at every locked target on 2nd Special press or timer/range expiry.
#[derive(Component)]
pub struct BrobocopTargeting {
    pub pos: Vec2,
    pub dir: Vec2,
    pub timer: f32,
    pub beep_timer: f32,
    pub text_visible: bool,
    pub firing: bool,
    pub fire_timer: f32,
    pub visuals_spawned: bool,
    pub h_line: Option<Entity>,
    pub v_line: Option<Entity>,
    pub reticle: Option<Entity>,
    pub label: Option<Entity>,
    pub locked: Vec<Entity>,
    pub lock_markers: Vec<(Entity, Entity)>,
}

impl BrobocopTargeting {
    pub fn new(pos: Vec2, dir: Vec2) -> Self {
        Self {
            pos,
            dir: if dir.length_squared() > 0.01 {
                dir.normalize()
            } else {
                Vec2::X
            },
            timer: 5.0,
            beep_timer: 0.333,
            text_visible: true,
            firing: false,
            fire_timer: 0.0,
            visuals_spawned: false,
            h_line: None,
            v_line: None,
            reticle: None,
            label: None,
            locked: Vec::new(),
            lock_markers: Vec::new(),
        }
    }
}

/// Tag on Brobocop's green scan lines, crosshair box, `TARGETING.` label, and
/// locked-enemy `[ ]` brackets so they never conflict with gameplay queries.
#[derive(Component)]
pub struct BrobocopTargetVisual;

/// Handles 2nd-press triggers BEFORE `update_player` spends ammo:
/// - MacBrover (5): detonate active Turkey decoy immediately.
/// - Snake Broskin (9): teleport to active Hologram decoy.
/// - Brobocop (11): execute `Brobocop.FireSpecial` on all locked targets immediately.
/// - Bronnar Jensen (43): detonate active RC Buggy immediately.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_special_retriggers(
    mut commands: Commands,
    input: Res<PlayerInput>,
    active_bro: Option<Res<ActiveBroDef>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut booms: MessageWriter<Explosion>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut set: ParamSet<(
        Query<(&mut Player, &mut Transform, Option<&PlayerLife>)>,
        Query<(Entity, &Grenade, &Transform)>,
        Query<(Entity, &HologramDecoy, &Transform), Without<Grenade>>,
        Query<(Entity, &RemoteControlCar, &Transform)>,
        Query<&mut BrobocopTargeting>,
        Query<(Entity, &Bullet, &Transform)>,
    )>,
) {
    let Some(b) = buffs.as_deref_mut() else {
        return;
    };
    b.retriggered_this_frame = false;
    if !input.special_just_pressed {
        return;
    }
    let def_id = active_bro.map(|a| a.0.id).unwrap_or(0);
    if def_id == 7 {
        let remotes: Vec<(Entity, Vec2, f32, i32)> = set
            .p5()
            .iter()
            .filter(|(_, bl, _)| bl.def.class == "RemoteRocket")
            .map(|(e, bl, tf)| {
                (
                    e,
                    tf.translation.truncate(),
                    bl.def.explode_range.max(48.0),
                    bl.def.damage.max(30),
                )
            })
            .collect();
        if !remotes.is_empty() {
            for (e, pos, radius, damage) in remotes {
                booms.write(Explosion {
                    pos,
                    radius,
                    damage,
                });
                commands.entity(e).try_despawn();
            }
            b.remote_rocket_active = false;
            b.retriggered_this_frame = true;
            emit_sfx(&mut sfx, Sfx::Explosion);
            return;
        }
    }
    if def_id == 11 {
        let mut fired_any = false;
        for mut tgt in &mut set.p4() {
            if !tgt.firing {
                tgt.firing = true;
                tgt.fire_timer = 0.0;
                fired_any = true;
            }
        }
        if fired_any {
            b.retriggered_this_frame = true;
        }
        return;
    }
    if def_id == 5 {
        let turkeys: Vec<(Entity, Vec2, f32, i32)> = set
            .p1()
            .iter()
            .filter(|(_, g, _)| g.def.class == "SachelPackTurkey")
            .map(|(e, g, tf)| {
                (
                    e,
                    tf.translation.truncate(),
                    g.def.range.max(80.0),
                    g.def.damage.max(35),
                )
            })
            .collect();
        if !turkeys.is_empty() {
            for (e, pos, radius, damage) in turkeys {
                booms.write(Explosion {
                    pos,
                    radius,
                    damage,
                });
                commands.entity(e).try_despawn();
            }
            emit_sfx(&mut sfx, Sfx::Explosion);
            b.retriggered_this_frame = true;
        }
    } else if def_id == 9 {
        let decoy = set
            .p2()
            .iter()
            .next()
            .map(|(e, _, tf)| (e, tf.translation.truncate()));
        if let Some((de, dpos)) = decoy {
            if let Ok((mut player, mut tf, life)) = set.p0().single_mut()
                && !life.is_some_and(|l| l.dead)
            {
                tf.translation.x = dpos.x;
                tf.translation.y = dpos.y;
                player.vel = Vec2::ZERO;
            }
            commands.entity(de).try_despawn();
            emit_sfx(&mut sfx, Sfx::Melee);
            b.retriggered_this_frame = true;
        }
    } else if def_id == 43 {
        let cars: Vec<(Entity, Vec2, f32, i32)> = set
            .p3()
            .iter()
            .map(|(e, c, tf)| (e, tf.translation.truncate(), c.range, c.damage))
            .collect();
        if !cars.is_empty() {
            for (e, pos, radius, damage) in cars {
                booms.write(Explosion {
                    pos,
                    radius,
                    damage,
                });
                commands.entity(e).try_despawn();
            }
            emit_sfx(&mut sfx, Sfx::Explosion);
            b.retriggered_this_frame = true;
        }
    }
}

/// Drives Brobocop's (`id=11`) authentic `RobrocopTargetingSystem`:
/// sweeps the neon-green laser scan lines & `TARGETING.` reticle at `125 px/s`,
/// locks green `[ ]` brackets onto nearby Mooks/Satan/Cages with `beepTriple`,
/// then unleashes a rapid targeted Auto-9 volley (`ShootSpecialEnumerator`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_brobocop_targeting(
    mut commands: Commands,
    time: Res<Time>,
    input: Res<PlayerInput>,
    active_bro: Option<Res<ActiveBroDef>>,
    sprites: Res<PlayerSprites>,
    vfx_sprites: Option<Res<crate::vfx::VfxSprites>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut tgt_q: Query<(Entity, &mut BrobocopTargeting)>,
    mut set: ParamSet<(
        Query<(&mut Player, &Transform, Option<&PlayerLife>), Without<BrobocopTargetVisual>>,
        Query<(&mut Transform, &mut Visibility), With<BrobocopTargetVisual>>,
        Query<
            (Entity, &Transform, &crate::doodads::Mook),
            (Without<BrobocopTargetVisual>, Without<Player>),
        >,
        Query<
            (Entity, &Transform, &crate::doodads::PureEvil),
            (Without<BrobocopTargetVisual>, Without<Player>),
        >,
        Query<
            (Entity, &Transform, &crate::doodads::Cage),
            (Without<BrobocopTargetVisual>, Without<Player>),
        >,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    if tgt_q.is_empty() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let bro_ok = active_bro.as_deref().is_some_and(|a| a.0.id == 11);
    let player_info = {
        let pq = set.p0();
        pq.single().ok().and_then(|(p, tf, life)| {
            if life.is_some_and(|l| l.dead) {
                None
            } else {
                Some((
                    tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
                    p.facing,
                ))
            }
        })
    };
    let Some((player_feet, _player_facing)) = player_info.filter(|_| bro_ok) else {
        // Bro swapped or died: clean up targeting overlay cleanly.
        for (e, tgt) in &tgt_q {
            for h in [tgt.h_line, tgt.v_line, tgt.reticle, tgt.label]
                .into_iter()
                .flatten()
            {
                commands.entity(h).try_despawn();
            }
            for &(_, marker) in &tgt.lock_markers {
                commands.entity(marker).try_despawn();
            }
            commands.entity(e).try_despawn();
        }
        return;
    };

    // Snapshot candidate targets (alive Mooks, alive Satan, unbroken Cages).
    let mut candidates: Vec<(Entity, Vec2)> = Vec::new();
    for (e, tf, m) in &set.p2() {
        if m.alive {
            candidates.push((e, tf.translation.truncate()));
        }
    }
    for (e, tf, ev) in &set.p3() {
        if ev.alive {
            candidates.push((e, tf.translation.truncate()));
        }
    }
    for (e, tf, c) in &set.p4() {
        if !c.broken {
            candidates.push((e, tf.translation.truncate()));
        }
    }

    let z_scan = Z_BULLET + 5.0;
    let green_line = Color::srgba(0.28, 1.0, 0.56, 0.72);
    let tex = vfx_sprites.as_deref().map(|v| v.brobocop_targeting.clone());

    for (entity, mut tgt) in &mut tgt_q {
        if !tgt.visuals_spawned {
            tgt.visuals_spawned = true;
            let h = commands
                .spawn((
                    BrobocopTargetVisual,
                    Sprite::from_color(green_line, Vec2::new(620.0, 1.5)),
                    Transform::from_xyz(tgt.pos.x, tgt.pos.y, z_scan),
                ))
                .id();
            let v = commands
                .spawn((
                    BrobocopTargetVisual,
                    Sprite::from_color(green_line, Vec2::new(1.5, 420.0)),
                    Transform::from_xyz(tgt.pos.x, tgt.pos.y, z_scan + 0.01),
                ))
                .id();
            let ret = if let Some(img) = tex.clone() {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite {
                            image: img,
                            rect: Some(Rect::new(16.0, 0.0, 48.0, 32.0)),
                            custom_size: Some(Vec2::splat(34.0)),
                            ..default()
                        },
                        Transform::from_xyz(tgt.pos.x, tgt.pos.y, z_scan + 0.02),
                    ))
                    .id()
            } else {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite::from_color(green_line, Vec2::splat(20.0)),
                        Transform::from_xyz(tgt.pos.x, tgt.pos.y, z_scan + 0.02),
                    ))
                    .id()
            };
            let lbl = if let Some(img) = tex.clone() {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite {
                            image: img,
                            rect: Some(Rect::new(1.0, 35.0, 141.0, 48.0)),
                            custom_size: Some(Vec2::new(62.0, 6.0)),
                            ..default()
                        },
                        Transform::from_xyz(tgt.pos.x, tgt.pos.y - 22.0, z_scan + 0.03),
                    ))
                    .id()
            } else {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite::from_color(green_line, Vec2::new(40.0, 4.0)),
                        Transform::from_xyz(tgt.pos.x, tgt.pos.y - 22.0, z_scan + 0.03),
                    ))
                    .id()
            };
            tgt.h_line = Some(h);
            tgt.v_line = Some(v);
            tgt.reticle = Some(ret);
            tgt.label = Some(lbl);
        }

        if !tgt.firing {
            tgt.timer -= dt;
            // Sweep at `RobrocopTargetingSystem.speed = 125 px/s`; arrows/WASD steer!
            let steer = Vec2::new(input.move_x, input.move_y);
            if steer.length_squared() > 0.01 {
                tgt.dir = steer.normalize();
            }
            let dir = tgt.dir;
            tgt.pos += dir * 125.0 * dt;

            // `RobrocopTargetingSystem.Update`: beep + blink `TARGETING.` every 0.333s.
            tgt.beep_timer -= dt;
            if tgt.beep_timer <= 0.0 {
                tgt.beep_timer = 0.333;
                tgt.text_visible = !tgt.text_visible;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            }

            // Lock onto nearby Mooks, Satan, and Cages within scanning radius.
            const SCAN_RADIUS: f32 = 34.0;
            for &(cand_e, cand_pos) in &candidates {
                if tgt.locked.len() < 12
                    && !tgt.locked.contains(&cand_e)
                    && cand_pos.distance(tgt.pos) <= SCAN_RADIUS
                {
                    tgt.locked.push(cand_e);
                    let marker = if let Some(img) = tex.clone() {
                        commands
                            .spawn((
                                BrobocopTargetVisual,
                                Sprite {
                                    image: img,
                                    rect: Some(Rect::new(16.0, 0.0, 48.0, 32.0)),
                                    custom_size: Some(Vec2::splat(26.0)),
                                    color: Color::srgb(0.45, 1.0, 0.65),
                                    ..default()
                                },
                                Transform::from_xyz(
                                    cand_pos.x,
                                    cand_pos.y,
                                    z_scan + 0.05 + tgt.locked.len() as f32 * 1e-3,
                                ),
                            ))
                            .id()
                    } else {
                        commands
                            .spawn((
                                BrobocopTargetVisual,
                                Sprite::from_color(green_line, Vec2::splat(16.0)),
                                Transform::from_xyz(cand_pos.x, cand_pos.y, z_scan + 0.05),
                            ))
                            .id()
                    };
                    tgt.lock_markers.push((cand_e, marker));
                    emit_sfx(&mut sfx, Sfx::TargetLock);
                }
            }

            // Sync scan line, crosshair box, label, and locked `[ ]` marker transforms.
            {
                let mut vq = set.p1();
                for h in [tgt.h_line, tgt.v_line, tgt.reticle].into_iter().flatten() {
                    if let Ok((mut tf, _)) = vq.get_mut(h) {
                        tf.translation.x = tgt.pos.x;
                        tf.translation.y = tgt.pos.y;
                    }
                }
                if let Some(lbl) = tgt.label
                    && let Ok((mut tf, mut vis)) = vq.get_mut(lbl)
                {
                    tf.translation.x = tgt.pos.x;
                    tf.translation.y = tgt.pos.y - 22.0;
                    *vis = if tgt.text_visible {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                }
                for &(target_e, marker_e) in &tgt.lock_markers {
                    if let Some(&(_, tpos)) = candidates.iter().find(|&&(e, _)| e == target_e)
                        && let Ok((mut tf, _)) = vq.get_mut(marker_e)
                    {
                        tf.translation.x = tpos.x;
                        tf.translation.y = tpos.y;
                    }
                }
            }

            if tgt.timer <= 0.0 || tgt.pos.distance(player_feet) > 260.0 {
                tgt.firing = true;
                tgt.fire_timer = 0.0;
            }
        } else {
            // `Brobocop.FireSpecial` (`ShootSpecialEnumerator`): hide scanner HUD
            // and rapidly snipe every locked target with lethal Auto-9 rounds!
            for h in [
                tgt.h_line.take(),
                tgt.v_line.take(),
                tgt.reticle.take(),
                tgt.label.take(),
            ]
            .into_iter()
            .flatten()
            {
                commands.entity(h).try_despawn();
            }
            tgt.fire_timer -= dt;
            if tgt.fire_timer <= 0.0 {
                tgt.fire_timer = 0.065;
                let bro_def = active_bro
                    .as_deref()
                    .map(|a| a.0)
                    .unwrap_or(bro_defs::BROS[11]);
                let pimage = sprites.projectile.clone().unwrap_or_default();
                let mut ldef = bro_def.projectile;
                ldef.class = "BulletSeeking";
                ldef.damage = 12;
                ldef.life = 1.1;
                ldef.affect_scenery = false;

                if let Some(next_target) = tgt.locked.first().copied() {
                    tgt.locked.remove(0);
                    if let Some(pos_idx) = tgt
                        .lock_markers
                        .iter()
                        .position(|&(te, _)| te == next_target)
                    {
                        let (_, marker_e) = tgt.lock_markers.remove(pos_idx);
                        commands.entity(marker_e).try_despawn();
                    }
                    let origin = player_feet + Vec2::new(0.0, 9.0);
                    let target_pos = candidates
                        .iter()
                        .find(|&&(e, _)| e == next_target)
                        .map(|&(_, p)| p)
                        .unwrap_or(tgt.pos);
                    let dir = (target_pos - origin).normalize_or_zero();
                    let sign = if dir.x < 0.0 { -1.0 } else { 1.0 };
                    if let Ok((mut p, _, _)) = set.p0().single_mut() {
                        p.facing = sign;
                        p.gun_frame = 3;
                        p.gun_counter = 0.0;
                    }
                    commands.spawn((
                        Bullet {
                            vel: dir * 560.0,
                            life: ldef.life,
                            anim_time: 0.0,
                            def: ldef,
                            pierce_left: 1,
                            hit_cooldown: 0.0,
                        },
                        Sprite {
                            image: pimage,
                            rect: Some(Rect::new(0.0, 0.0, ldef.frame_w, ldef.frame_h)),
                            custom_size: Some(Vec2::new(ldef.draw_w, ldef.draw_h)),
                            flip_x: dir.x < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(origin.x + sign * 10.0, origin.y, Z_BULLET),
                    ));
                    emit_sfx(&mut sfx, Sfx::Rifle);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin + Vec2::new(sign * 10.0, 0.0),
                            facing: sign,
                        },
                    );
                } else {
                    // If fired with zero locks, unleash a quick 5-round seeking fan ahead.
                    if tgt.lock_markers.is_empty() && tgt.timer > 0.0 {
                        let sign = if tgt.dir.x < 0.0 { -1.0 } else { 1.0 };
                        let origin = player_feet + Vec2::new(sign * 10.0, 9.0);
                        for vy in [-80.0_f32, -40.0, 0.0, 40.0, 80.0] {
                            commands.spawn((
                                Bullet {
                                    vel: Vec2::new(sign * 420.0, vy),
                                    life: 0.85,
                                    anim_time: 0.0,
                                    def: ldef,
                                    pierce_left: 1,
                                    hit_cooldown: 0.0,
                                },
                                Sprite {
                                    image: pimage.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, ldef.frame_w, ldef.frame_h)),
                                    custom_size: Some(Vec2::new(ldef.draw_w, ldef.draw_h)),
                                    flip_x: sign < 0.0,
                                    ..default()
                                },
                                Transform::from_xyz(origin.x, origin.y, Z_BULLET),
                            ));
                        }
                        emit_sfx(&mut sfx, Sfx::Rifle);
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::MuzzleFlash {
                                pos: origin,
                                facing: sign,
                            },
                        );
                    }
                    for &(_, marker_e) in &tgt.lock_markers {
                        commands.entity(marker_e).try_despawn();
                    }
                    commands.entity(entity).try_despawn();
                }
            }
        }
    }
}

/// Ticks timed special forms (`Brominator` Metal Mode, `Brodator` Stealth Cloak,
/// `Broniversal` Serum, `Ash` Chainsaw Rampage, `Anderbro` Bullet Return Zone),
/// swaps body/gun sheets while active, shreds enemies in front during Ash's
/// rampage, and reflects `EnemyBullet`s during Anderbro's return zone.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_special_buffs(
    mut commands: Commands,
    time: Res<Time>,
    input: Option<Res<PlayerInput>>,
    sprites: Res<PlayerSprites>,
    active_bro: Option<Res<ActiveBroDef>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut set: ParamSet<(
        Query<(&Player, &Transform, &mut Sprite), (Without<GunVisual>, Without<IndianaWhipVisual>)>,
        Query<&mut Sprite, (With<GunVisual>, Without<IndianaWhipVisual>)>,
        Query<(Entity, &crate::doodads::EnemyBullet, &Transform)>,
        Query<
            (&mut Bullet, &mut Transform),
            (
                Without<Player>,
                Without<GunVisual>,
                Without<IndianaWhipVisual>,
            ),
        >,
        Query<
            (&mut Transform, &mut Sprite, &mut Visibility),
            (With<IndianaWhipVisual>, Without<Player>, Without<GunVisual>),
        >,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let Some(mut b) = buffs else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    b.metal_timer = (b.metal_timer - dt).max(0.0);
    b.stealth_timer = (b.stealth_timer - dt).max(0.0);
    b.serum_timer = (b.serum_timer - dt).max(0.0);
    b.rampage_timer = (b.rampage_timer - dt).max(0.0);
    b.return_zone_timer = (b.return_zone_timer - dt).max(0.0);
    b.deflect_timer = (b.deflect_timer - dt).max(0.0);

    let (player_pos, facing) = {
        let mut pq = set.p0();
        let Ok((player, tf, mut body)) = pq.single_mut() else {
            return;
        };
        let use_alt = (b.metal_timer > 0.0 || b.stealth_timer > 0.0) && sprites.alt_body.is_some();
        let desired_body = if use_alt {
            sprites.alt_body.as_ref().unwrap()
        } else {
            &sprites.body
        };
        if body.image != *desired_body {
            body.image = desired_body.clone();
        }
        let desired_color = if b.stealth_timer > 0.0 {
            Color::srgba(0.75, 0.9, 1.0, 0.45)
        } else if b.return_zone_timer > 0.0 {
            Color::srgb(0.75, 1.0, 0.85)
        } else if b.serum_timer > 0.0 {
            Color::srgb(1.0, 0.92, 0.65)
        } else {
            Color::WHITE
        };
        if body.color != desired_color {
            body.color = desired_color;
        }
        (
            tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            player.facing.signum(),
        )
    };
    {
        let mut gq = set.p1();
        if let Ok(mut gun) = gq.single_mut() {
            let use_alt =
                (b.metal_timer > 0.0 || b.stealth_timer > 0.0) && sprites.alt_gun.is_some();
            let desired_gun = if use_alt {
                sprites.alt_gun.as_ref().unwrap()
            } else {
                &sprites.gun
            };
            if gun.image != *desired_gun {
                gun.image = desired_gun.clone();
            }
            gun.color = if b.stealth_timer > 0.0 {
                Color::srgba(0.75, 0.9, 1.0, 0.45)
            } else {
                Color::WHITE
            };
        }
    }

    // Ash Brolliams: continuous chainsaw shred hitbox while on rampage.
    if b.rampage_timer > 0.0 {
        b.rampage_tick -= dt;
        if b.rampage_tick <= 0.0 {
            b.rampage_tick = 0.08;
            let saw_def = bro_defs::ProjectileDef {
                class: "None",
                sprite: None,
                frame_w: 16.0,
                frame_h: 16.0,
                frames: 1,
                draw_w: 24.0,
                draw_h: 20.0,
                damage: 8,
                life: 0.07,
                size: 14.0,
                affect_scenery: false,
                wide: true,
                horizontal: true,
                explode_range: 0.0,
                gravity: 0.0,
                bounce_x: 0.0,
                bounce_y: 0.0,
                friction: 0.0,
                max_penetrations: 8,
            };
            commands.spawn((
                Bullet {
                    vel: Vec2::new(facing * 120.0, 0.0),
                    life: saw_def.life,
                    anim_time: 0.0,
                    def: saw_def,
                    pierce_left: 8,
                    hit_cooldown: 0.0,
                },
                Sprite {
                    color: Color::NONE,
                    ..default()
                },
                Transform::from_xyz(player_pos.x + facing * 14.0, player_pos.y + 9.0, Z_BULLET),
            ));
        }
    }

    // Brommando (`id=1`): staggered follow-up DrunkRockets spaced `0.1333s` apart!
    if b.brommando_barrage_left > 0 {
        b.brommando_barrage_timer -= dt;
        if b.brommando_barrage_timer <= 0.0 {
            b.brommando_barrage_timer = 0.1333;
            let idx = 4 - b.brommando_barrage_left;
            b.brommando_barrage_left -= 1;
            let dir = b.brommando_barrage_dir;
            let sdef = active_bro
                .as_deref()
                .map(|a| a.0.special)
                .unwrap_or(bro_defs::BROS[1].special);
            let simage = sprites
                .special
                .clone()
                .unwrap_or_else(|| sprites.grenade.clone());
            let rdef = bro_defs::ProjectileDef {
                class: "DrunkRocket",
                sprite: sdef.sprite,
                frame_w: sdef.frame_w,
                frame_h: sdef.frame_h,
                frames: sdef.frames,
                draw_w: sdef.draw_w,
                draw_h: sdef.draw_h,
                damage: sdef.damage.max(10),
                life: 1.7,
                size: 8.0,
                affect_scenery: true,
                wide: false,
                horizontal: true,
                explode_range: sdef.range.max(28.0),
                gravity: 0.0,
                bounce_x: 0.0,
                bounce_y: 0.0,
                friction: 0.0,
                max_penetrations: 0,
            };
            let pos = player_pos + Vec2::new(dir * 14.0, 9.0);
            commands.spawn((
                Bullet {
                    vel: Vec2::new(dir * 150.0, 12.0 + ((idx as f32) - 1.5) * 8.0),
                    life: rdef.life,
                    anim_time: idx as f32 * 0.25,
                    def: rdef,
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Sprite {
                    image: simage,
                    rect: Some(Rect::new(0.0, 0.0, rdef.frame_w, rdef.frame_h)),
                    custom_size: Some(Vec2::new(rdef.draw_w, rdef.draw_h)),
                    flip_x: dir > 0.0,
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_BULLET),
            ));
            emit_sfx(&mut sfx, Sfx::Rocket);
            emit_vfx(&mut vfx, VfxEvent::MuzzleFlash { pos, facing: dir });
        }
    }

    // BroDredd (`id=7`): steer active `RemoteRocket` with arrows/WASD in 360 deg!
    let mut found_remote = false;
    {
        let steer = input
            .as_deref()
            .map(|i| Vec2::new(i.move_x, i.move_y))
            .unwrap_or(Vec2::ZERO);
        for (mut bullet, mut tf) in &mut set.p3() {
            if bullet.def.class == "RemoteRocket" {
                found_remote = true;
                if steer.length_squared() > 0.01 {
                    let desired = steer.normalize() * 190.0;
                    let k = (dt * 9.0).clamp(0.0, 1.0);
                    bullet.vel = bullet.vel.lerp(desired, k).normalize_or_zero() * 190.0;
                }
                let ang = bullet.vel.y.atan2(bullet.vel.x);
                tf.rotation = Quat::from_rotation_z(if bullet.vel.x >= 0.0 {
                    ang
                } else {
                    ang - std::f32::consts::PI
                });
            }
        }
    }
    b.remote_rocket_active = found_remote;

    // `IndianaBrones.DrawWhip` (`IndianaBrones.cs:700-762`): render wall-clipped
    // unrolling `indierope.png` during whip crack, or taut `Whip.png` rope while
    // attached & swinging on a ceiling/ledge block!
    {
        let is_indiana = active_bro.as_deref().is_some_and(|a| a.0.id == 12);
        let mut wq = set.p4();
        if let Ok((mut wtf, mut wsp, mut wvis)) = wq.single_mut() {
            let origin = player_pos + Vec2::new(0.0, WHIP_OFFSET_Y);
            let span = b.whip_hit_point - origin;
            let dist = span.length();
            if is_indiana && b.whip_phase == WhipPhase::Attached && dist > 2.0 {
                *wvis = Visibility::Inherited;
                let rope_img = sprites
                    .alt_special
                    .clone()
                    .or_else(|| sprites.special.clone())
                    .unwrap_or_default();
                wsp.image = rope_img;
                wsp.rect = None;
                wsp.flip_x = false;
                wsp.custom_size = Some(Vec2::new(dist, 3.0));
                let mid = (origin + b.whip_hit_point) * 0.5;
                wtf.translation = Vec3::new(mid.x, mid.y, Z_PLAYER + 0.05);
                wtf.rotation = Quat::from_rotation_z(span.y.atan2(span.x));
            } else if is_indiana
                && ((b.whip_phase == WhipPhase::Windup && b.whip_gun_frame <= 2)
                    || b.whip_draw_timer > 0.0)
                && dist > 2.0
            {
                *wvis = Visibility::Inherited;
                if let Some(wave_img) = sprites.special.clone() {
                    wsp.image = wave_img;
                }
                let shown = (b.whip_extend_time * 1280.0).clamp(16.0, dist.min(WHIP_RANGE));
                wsp.rect = Some(Rect::new(128.0 - shown, 0.0, 128.0, 8.0));
                wsp.flip_x = false;
                wsp.custom_size = Some(Vec2::new(shown, 8.0));
                let dir = span / dist;
                let mid = origin + dir * (shown * 0.5);
                wtf.translation = Vec3::new(mid.x, mid.y, Z_PLAYER + 0.05);
                wtf.rotation = Quat::from_rotation_z(dir.y.atan2(dir.x));
            } else {
                *wvis = Visibility::Hidden;
            }
        }
    }

    // Anderbro (`Nebro`) ReturnZone OR Brade/Anderbro/Bronan/Indiana melee/whip
    // bullet deflection (`Blade.DeflectProjectiles`, `IndianaBrones.UseWhip`):
    if b.return_zone_timer > 0.0 || b.deflect_timer > 0.0 {
        let is_zone = b.return_zone_timer > 0.0;
        let is_indiana_whip = !is_zone
            && active_bro.as_deref().is_some_and(|a| a.0.id == 12)
            && b.whip_deflect_half > 0.0;
        let center = if is_zone {
            player_pos + Vec2::new(0.0, 9.0)
        } else if is_indiana_whip {
            b.whip_deflect_center
        } else {
            player_pos + Vec2::new(facing * 12.0, 9.0)
        };
        let rad = if is_zone {
            72.0
        } else if is_indiana_whip {
            b.whip_deflect_half + 8.0
        } else {
            28.0
        };
        let caught: Vec<(Entity, Vec2, Vec2)> = set
            .p2()
            .iter()
            .filter(|(_, _, tf)| tf.translation.truncate().distance(center) <= rad)
            .map(|(e, eb, tf)| (e, tf.translation.truncate(), eb.vel))
            .collect();
        if !caught.is_empty() {
            emit_sfx(&mut sfx, if is_zone { Sfx::Melee } else { Sfx::SwordSlash });
            let rdef = bro_defs::ProjectileDef {
                class: "BulletRambro",
                sprite: None,
                frame_w: 16.0,
                frame_h: 16.0,
                frames: 1,
                draw_w: 16.0,
                draw_h: 16.0,
                damage: 8,
                life: 0.8,
                size: 8.0,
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
            let img = sprites.projectile.clone().unwrap_or_default();
            for (e, pos, vel) in caught {
                commands.entity(e).try_despawn();
                let rvel = -vel.normalize_or_zero() * 420.0;
                commands.spawn((
                    Bullet {
                        vel: rvel,
                        life: rdef.life,
                        anim_time: 0.0,
                        def: rdef,
                        pierce_left: 2,
                        hit_cooldown: 0.0,
                    },
                    Sprite {
                        image: img.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        color: Color::srgb(0.6, 1.0, 0.7),
                        flip_x: rvel.x < 0.0,
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_BULLET),
                ));
            }
        }
    }
}

/// Drives Bronnar Jensen's RC Explosive Buggy along terrain and detonates on
/// enemy contact or fuse end.
#[allow(clippy::type_complexity)]
pub fn update_rc_cars(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut set: ParamSet<(
        Query<(Entity, &mut RemoteControlCar, &mut Transform, &mut Sprite)>,
        Query<&Transform, Or<(With<crate::doodads::Mook>, With<crate::doodads::PureEvil>)>>,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world = grid.world_size();
    let enemies: Vec<Vec2> = set
        .p1()
        .iter()
        .map(|tf| tf.translation.truncate() - Vec2::new(0.0, 5.5))
        .collect();
    let car_half = Vec2::new(7.0, 6.0);
    for (entity, mut car, mut tf, mut sprite) in &mut set.p0() {
        car.life -= dt;
        car.anim_time += dt;
        car.vel.x = car.dir * 130.0;
        car.vel.y = (car.vel.y - GRAVITY * dt).max(-360.0);
        let feet = tf.translation.truncate() - Vec2::new(0.0, 16.0);
        let (moved, hit_x, hit_y) = move_and_collide(&grid, feet, car_half, car.vel * dt);
        if hit_x {
            car.dir = -car.dir;
        }
        if hit_y && car.vel.y < 0.0 {
            car.vel.y = 0.0;
        }
        let center = moved + Vec2::new(0.0, 8.0);
        let hit_enemy = enemies.iter().any(|&e| e.distance(center) <= 18.0);
        let out = moved.x < -32.0 || moved.y < -64.0 || moved.x > world.x + 32.0;
        if car.life <= 0.0 || hit_enemy || out {
            if car.life <= 0.0 || hit_enemy {
                booms.write(Explosion {
                    pos: center,
                    radius: car.range,
                    damage: car.damage,
                });
            }
            commands.entity(entity).try_despawn();
            continue;
        }
        tf.translation.x = moved.x;
        tf.translation.y = moved.y + 16.0;
        sprite.flip_x = car.dir < 0.0;
        let frame = ((car.anim_time / 0.05) as usize) % 4;
        sprite.rect = Some(Rect::new(
            frame as f32 * 32.0,
            0.0,
            (frame + 1) as f32 * 32.0,
            32.0,
        ));
    }
}

/// Animates and expires short-lived special VFX sprites (`BrondleFly_teleport`,
/// `indierope`, twin bro summon).
pub fn update_teleport_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut TeleportFx, &mut Sprite)>,
) {
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut fx, mut sprite) in &mut q {
        fx.timer -= dt;
        if fx.timer <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        if fx.frames > 1 && fx.duration > 0.0 {
            let progress = 1.0 - (fx.timer / fx.duration).clamp(0.0, 1.0);
            let f = ((progress * fx.frames as f32) as u32).min(fx.frames - 1);
            // `BrondleFly_teleport` is a vertical strip (64×256, 64×32 frames).
            sprite.rect = Some(Rect::new(
                0.0,
                f as f32 * fx.frame_h,
                fx.frame_w,
                (f + 1) as f32 * fx.frame_h,
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_grenades(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut stuns: MessageWriter<FlashStun>,
    mut freezes: Option<MessageWriter<FreezePulse>>,
    mut flash: Option<ResMut<crate::flow::ScreenFlash>>,
    sprites: Option<Res<PlayerSprites>>,
    mut q: Query<(Entity, &mut Grenade, &mut Transform, &mut Sprite)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world = grid.world_size();
    for (entity, mut g, mut tf, mut sprite) in &mut q {
        let def = g.def;
        let prev = tf.translation.truncate();
        let mut next = prev;
        let mut detonate = false;
        if !g.stuck {
            g.vel.y -= GRAVITY * dt;
            next = prev + g.vel * dt;
            let hit_x = collides_solid_centered(&grid, Vec2::new(next.x, prev.y), GRENADE_HALF);
            match def.class {
                "GrenadeSticky" => {
                    let hit_y =
                        collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                    if hit_x || hit_y {
                        g.stuck = true;
                        g.vel = Vec2::ZERO;
                        next = prev;
                    }
                }
                "GrenadeMolotov" | "MartiniGlass" | "GrenadeHolyWater" => {
                    let hit_y =
                        collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                    if hit_x || hit_y {
                        detonate = true;
                    }
                }
                _ => {
                    if hit_x {
                        g.vel.x = -g.vel.x * 0.4;
                        next.x = prev.x;
                    }
                    let hit_y =
                        collides_solid_centered(&grid, Vec2::new(next.x, next.y), GRENADE_HALF);
                    if hit_y {
                        g.vel.y = -g.vel.y * 0.4;
                        if def.class == "SachelPackTurkey" {
                            g.vel.x *= 0.65;
                            if g.vel.y.abs() < 25.0 {
                                g.vel.y = 0.0;
                            }
                        }
                        next.y = prev.y;
                    }
                }
            }
        }
        g.life -= dt;
        // Animate multi-frame thrown specials (e.g. `TURKEY` 32×32×4, `HologramGrenade` 16×16×2).
        if def.frames > 1 {
            let f = (((GRENADE_LIFE - g.life).abs() / 0.12) as u32) % def.frames;
            sprite.rect = Some(Rect::new(
                f as f32 * def.frame_w,
                0.0,
                (f + 1) as f32 * def.frame_w,
                def.frame_h,
            ));
        }
        let out =
            next.x < -32.0 || next.y < -64.0 || next.x > world.x + 32.0 || next.y > world.y + 64.0;
        if g.life <= 0.0 || out || detonate {
            if g.life <= 0.0 || detonate {
                if def.class == "FlashBang" {
                    if let Some(flash) = flash.as_mut() {
                        flash.timer = 0.25;
                    }
                    stuns.write(FlashStun {
                        pos: next,
                        radius: def.range,
                    });
                } else if def.class == "FreezeBomb" {
                    if let Some(flash) = flash.as_mut() {
                        flash.timer = 0.16;
                    }
                    stuns.write(FlashStun {
                        pos: next,
                        radius: def.range.max(64.0),
                    });
                    if let Some(fr) = freezes.as_mut() {
                        fr.write(FreezePulse {
                            pos: next,
                            radius: def.range.max(72.0),
                        });
                    }
                    booms.write(Explosion {
                        pos: next,
                        radius: 28.0,
                        damage: def.damage.max(10),
                    });
                } else {
                    booms.write(Explosion {
                        pos: next,
                        radius: def.range,
                        damage: def.damage,
                    });
                }
                match def.class {
                    "GrenadeCluster" => {
                        // GrenadeCluster splits into three short-fuse bomblets.
                        let child = bro_defs::SpecialDef {
                            class: "Grenade",
                            ..def
                        };
                        for ang in [0.6_f32, 1.57, 2.55] {
                            let vel = Vec2::new(ang.cos(), ang.sin()) * 180.0;
                            commands.spawn((
                                Grenade {
                                    vel,
                                    life: 0.5,
                                    spin: 10.0,
                                    def: child,
                                    stuck: false,
                                },
                                sprite.clone(),
                                Transform::from_xyz(next.x, next.y, Z_BULLET - 0.2),
                            ));
                        }
                    }
                    "GrenadeMolotov" | "GrenadeTearGas" | "MartiniGlass" | "GrenadeHolyWater" => {
                        if matches!(def.class, "GrenadeTearGas" | "GrenadeHolyWater") {
                            stuns.write(FlashStun {
                                pos: next,
                                radius: def.range.max(64.0),
                            });
                        }
                        for step in 1..=3 {
                            commands.spawn((
                                DelayExplosion {
                                    timer: 0.2 * step as f32,
                                    radius: 24.0,
                                    damage: 10,
                                },
                                Transform::from_xyz(next.x, next.y, Z_BULLET - 0.2),
                            ));
                        }
                        if def.class == "GrenadeMolotov" {
                            for dx in [-16.0_f32, 0.0, 16.0] {
                                commands.spawn((
                                    crate::doodads::FirePatch::new(2.8, 2),
                                    Transform::from_xyz(next.x + dx, next.y, 0.0),
                                ));
                            }
                        }
                    }
                    "GrenadeHologram" => {
                        let image = sprites.as_ref().map(|s| s.body.clone()).unwrap_or_default();
                        commands.spawn((
                            Sprite {
                                image,
                                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                                custom_size: Some(Vec2::splat(32.0)),
                                color: Color::srgba(0.6, 0.9, 1.0, 0.65),
                                ..default()
                            },
                            Transform::from_xyz(next.x, next.y + 15.0, Z_BULLET - 0.1),
                            HologramDecoy { timer: 5.0 },
                        ));
                    }
                    "GrenadeAirstrike" => {
                        // Three falling rockets from above the camera.
                        let world = grid.world_size();
                        let top = (next.y + 160.0).min(world.y - 16.0);
                        let airstrike_def = bro_defs::ProjectileDef {
                            class: "Rocket",
                            sprite: def.sprite,
                            frame_w: def.frame_w,
                            frame_h: def.frame_h,
                            frames: def.frames,
                            draw_w: def.draw_w,
                            draw_h: def.draw_h,
                            damage: 25,
                            life: 2.0,
                            size: 8.0,
                            affect_scenery: true,
                            wide: false,
                            horizontal: false,
                            explode_range: 48.0,
                            gravity: 0.0,
                            bounce_x: 0.0,
                            bounce_y: 0.0,
                            friction: 0.0,
                            max_penetrations: 0,
                        };
                        let image = sprites
                            .as_ref()
                            .and_then(|s| s.special.clone())
                            .unwrap_or_default();
                        for dx in [-40.0_f32, 0.0, 40.0] {
                            let x = (next.x + dx).clamp(8.0, world.x - 8.0);
                            commands.spawn((
                                Bullet {
                                    vel: Vec2::new(0.0, -420.0),
                                    life: airstrike_def.life,
                                    anim_time: 0.0,
                                    def: airstrike_def,
                                    pierce_left: 1,
                                    hit_cooldown: 0.0,
                                },
                                Sprite {
                                    image: image.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, def.frame_w, def.frame_h)),
                                    custom_size: Some(Vec2::new(def.draw_w, def.draw_h)),
                                    ..default()
                                },
                                Transform::from_xyz(x, top, Z_BULLET).with_rotation(
                                    Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2),
                                ),
                            ));
                        }
                    }
                    _ => {}
                }
            }
            commands.entity(entity).try_despawn();
            continue;
        }
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        if !g.stuck {
            tf.rotate_z(g.spin * dt);
        }
    }
}

pub fn update_hologram_decoys(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut q: Query<(Entity, &mut HologramDecoy)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut decoy) in &mut q {
        decoy.timer -= dt;
        if decoy.timer <= 0.0 {
            commands.entity(entity).try_despawn();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_barrel_explosions(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut spark_tick: Local<f32>,
    mut q: Query<(Entity, &mut BarrelExplosion, &Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    *spark_tick -= dt;
    let emit_spark = *spark_tick <= 0.0;
    if emit_spark {
        *spark_tick = 0.06;
    }
    for (entity, mut b, tf) in &mut q {
        b.timer -= dt;
        let pos = tf.translation.truncate();
        if b.timer > 0.0 {
            if emit_spark {
                emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos });
            }
            continue;
        }
        booms.write(Explosion {
            pos,
            radius: b.radius,
            damage: b.damage,
        });
        if b.fire {
            for step in 1..=3 {
                commands.spawn((
                    DelayExplosion {
                        timer: 0.2 * step as f32,
                        radius: 24.0,
                        damage: 10,
                    },
                    Transform::from_xyz(pos.x, pos.y, 0.0),
                ));
            }
            for dx in [-16.0_f32, 0.0, 16.0] {
                commands.spawn((
                    crate::doodads::FirePatch::new(3.0, 2),
                    Transform::from_xyz(pos.x + dx, pos.y, 0.0),
                ));
            }
        }
        commands.entity(entity).try_despawn();
    }
}

pub fn update_delay_explosions(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut q: Query<(Entity, &mut DelayExplosion, &Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut d, tf) in &mut q {
        d.timer -= dt;
        if d.timer <= 0.0 {
            booms.write(Explosion {
                pos: tf.translation.truncate(),
                radius: d.radius,
                damage: d.damage,
            });
            commands.entity(entity).try_despawn();
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_bullets(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: Option<ResMut<crate::terrain::TerrainDirty>>,
    mut bridges: Option<ResMut<crate::terrain::PendingBridgeCollapse>>,
    mut collapses: Option<ResMut<crate::terrain::PendingBlockCollapse>>,
    mut ricochet_rng: Local<u32>,
    level: Option<Res<LevelData>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut booms: MessageWriter<Explosion>,
    mut noisy_booms: Option<ResMut<Messages<NoisyExplosion>>>,
    mut set: ParamSet<(
        Query<(Entity, &mut Bullet, &mut Transform, &mut Sprite)>,
        Query<&Transform, Or<(With<crate::doodads::Mook>, With<crate::doodads::PureEvil>)>>,
        Query<(&Transform, Option<&PlayerLife>), With<Player>>,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world_size = grid.world_size();
    let targets: Vec<Vec2> = set
        .p1()
        .iter()
        .map(|tf| tf.translation.truncate() - Vec2::new(0.0, 5.5))
        .collect();
    let player_pos: Option<Vec2> = set
        .p2()
        .iter()
        .find(|(_, life)| life.is_none_or(|l| !l.dead))
        .map(|(tf, _)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y - 6.5));
    for (entity, mut bullet, mut transform, mut sprite) in &mut set.p0() {
        bullet.life -= dt;
        bullet.anim_time += dt;
        if bullet.hit_cooldown > 0.0 {
            bullet.hit_cooldown = (bullet.hit_cooldown - dt).max(0.0);
        }
        let def = bullet.def;
        if def.gravity > 0.0 {
            bullet.vel.y -= def.gravity * dt;
        }
        let prev = transform.translation.truncate();
        if matches!(
            def.class,
            "Rocket" | "DrunkRocket" | "RemoteRocket" | "RocketTankbro"
        ) {
            // `Rocket.RunSmokeTrail` + smooth rocket booster acceleration!
            if !matches!(def.class, "RemoteRocket" | "RocketTankbro") {
                let sign = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
                bullet.vel.x = sign * (bullet.vel.x.abs() + 360.0 * dt).min(380.0);
            }
            if def.class == "DrunkRocket" {
                // `DrunkRocket`: sinusoidal erratic vertical weave in flight
                // with a slight upward bias so staggered rockets don't nosedive
                // into flat ground right in front of Brommando.
                bullet.vel.y = (bullet.anim_time * 16.0).sin() * 62.0 + 10.0;
            }
            let prev_tick = ((bullet.anim_time - dt).max(0.0) / 0.045).floor() as i32;
            let cur_tick = (bullet.anim_time / 0.045).floor() as i32;
            if cur_tick > prev_tick {
                let back = -bullet.vel.normalize_or_zero() * 6.0;
                emit_vfx(&mut vfx, VfxEvent::RocketSmoke { pos: prev + back });
            }
        }
        if matches!(def.class, "Chakram" | "Boomerang") {
            let turn_at = if def.class == "Boomerang" { 0.38 } else { 0.45 };
            let ret_speed = if def.class == "Boomerang" {
                240.0
            } else {
                200.0
            };
            if bullet.anim_time < turn_at {
                let speed = (bullet.vel.length() + 400.0 * dt).min(ret_speed);
                let dir = bullet.vel.normalize_or_zero();
                bullet.vel = dir * speed;
            } else if let Some(target) = player_pos {
                let delta = target - prev;
                // Caught by hero on return.
                if delta.length() <= 14.0 {
                    commands.entity(entity).try_despawn();
                    continue;
                }
                bullet.vel = delta.normalize_or_zero() * ret_speed;
            }
        }
        if def.class == "BulletSeeking" {
            let seek_range = if def.explode_range > 0.0 {
                220.0
            } else {
                140.0
            };
            let nearest = targets
                .iter()
                .copied()
                .filter(|t| t.distance(prev) <= seek_range)
                .min_by(|a, b| {
                    a.distance_squared(prev)
                        .partial_cmp(&b.distance_squared(prev))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            if let Some(target) = nearest {
                let speed = bullet.vel.length();
                let dir = (target - prev).normalize_or_zero();
                let desired = dir * speed;
                let k = (dt * 10.0).clamp(0.0, 1.0);
                bullet.vel = bullet.vel.lerp(desired, k);
            }
        }
        let mut next = prev + bullet.vel * dt;
        let frames = def.frames.max(1);
        let frame_idx = ((bullet.anim_time / BULLET_ANIM_RATE) as usize) % frames as usize;
        sprite.rect = Some(Rect::new(
            frame_idx as f32 * def.frame_w,
            0.0,
            (frame_idx + 1) as f32 * def.frame_w,
            def.frame_h,
        ));
        let left_facing_art = matches!(
            def.class,
            "Rocket"
                | "DrunkRocket"
                | "RemoteRocket"
                | "RocketTankbro"
                | "PlasmaBullet"
                | "NoisyCricket"
                | "BroveheartSword"
                | "BroxmasSpecialKnife"
        ) || (def.class == "BulletSeeking"
            && def.sprite.is_some_and(|s| {
                matches!(s, "special/7.rgba" | "special/26.rgba" | "special/37.rgba")
            }));
        if bullet.vel.x.abs() > 1.0 {
            sprite.flip_x = if left_facing_art {
                bullet.vel.x > 0.0
            } else {
                bullet.vel.x < 0.0
            };
        }
        if def.class != "RemoteRocket"
            && bullet.vel.y.abs() > 40.0
            && matches!(
                def.class,
                "BulletRambro" | "BroxmasSpecialKnife" | "BrocheteMachete" | "RocketTankbro"
            )
        {
            let ang = if bullet.vel.x >= 0.0 {
                bullet.vel.y.atan2(bullet.vel.x.max(0.01))
            } else {
                (-bullet.vel.y).atan2(-bullet.vel.x)
            };
            transform.rotation = Quat::from_rotation_z(ang);
        }
        let half = Vec2::new(
            BULLET_HALF.x * (def.size / 8.0) * if def.wide { 1.6 } else { 1.0 },
            BULLET_HALF.y * (def.size / 8.0),
        );
        let bouncy = def.gravity > 0.0 && (def.bounce_x > 0.0 || def.bounce_y > 0.0);
        let mut hit_wall = false;
        let mut wall_hit_pos: Option<Vec2> = None;
        if def.affect_scenery {
            if bouncy {
                let mut nx = next.x;
                let mut ny = next.y;
                if collides_solid_centered(&grid, Vec2::new(nx, prev.y), half) {
                    if matches!(def.class, "SachelPack" | "GrenadeStickyPrimary") {
                        // Sticky dynamite/grenade clings to walls!
                        bullet.vel = Vec2::ZERO;
                    } else {
                        bullet.vel.x = -bullet.vel.x * def.bounce_x;
                    }
                    nx = prev.x;
                }
                if collides_solid_centered(&grid, Vec2::new(nx, ny), half) {
                    if matches!(def.class, "SachelPack" | "GrenadeStickyPrimary")
                        && (bullet.vel.y > 0.0 || def.class == "GrenadeStickyPrimary")
                    {
                        // Sticks to ceiling/floor!
                        bullet.vel = Vec2::ZERO;
                    } else {
                        bullet.vel.y = -bullet.vel.y * def.bounce_y;
                        if bullet.vel.y.abs() < 25.0 {
                            bullet.vel.y = 0.0;
                        }
                        bullet.vel.x *= def.friction;
                    }
                    ny = prev.y;
                }
                next = Vec2::new(nx, ny);
            } else {
                hit_wall = sweep_solid_centered(&grid, prev, next, half);
                if hit_wall
                    && let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(&grid, prev, next, half)
                {
                    wall_hit_pos = Some(hit_pos);
                    if def.class == "FlameBullet"
                        && matches!(grid.raw(tx as i32, ty as i32), 1 | 4 | 18 | 43)
                    {
                        commands.spawn((
                            crate::doodads::FirePatch::new(2.0, 1),
                            Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE + 8.0, 0.0),
                        ));
                    }
                    if grid.raw(tx as i32, ty as i32) == 16 {
                        let variant =
                            crate::terrain::barrel_variant_at(&grid, level.as_deref(), tx, ty);
                        grid.cells[ty][tx] = 0;
                        if let Some(hp) = terrain_hp.as_deref_mut()
                            && ty < hp.height
                            && tx < hp.width
                        {
                            hp.hp[ty][tx] = 0;
                        }
                        if let Some(dirty) = dirty.as_deref_mut() {
                            dirty.0 = true;
                        }
                        let (radius, fire) = match variant {
                            2 => (64.0, false),
                            1 => (48.0, true),
                            _ => (48.0, false),
                        };
                        commands.spawn((
                            BarrelExplosion {
                                timer: 0.24,
                                radius,
                                damage: 25,
                                fire,
                            },
                            Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                        ));
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::BarrelSparks {
                                pos: Vec2::new(tx as f32 * TILE, ty as f32 * TILE),
                            },
                        );
                    } else if let Some(hp) = terrain_hp.as_deref_mut() {
                        match damage_terrain_cell(&mut grid, hp, tx, ty, def.damage) {
                            CellDamageResult::Destroyed(raw) => {
                                if let Some(dirty) = dirty.as_deref_mut() {
                                    dirty.0 = true;
                                }
                                if let Some(pending) = bridges.as_deref_mut() {
                                    crate::terrain::schedule_bridge_crumble(
                                        &grid,
                                        pending,
                                        tx,
                                        ty,
                                        raw == 4,
                                    );
                                }
                                if let Some(pending) = collapses.as_deref_mut() {
                                    crate::terrain::schedule_collapse_above(
                                        &grid, pending, tx, ty, raw, 0.55,
                                    );
                                }
                                let wood = matches!(raw, 4 | 18);
                                emit_sfx(
                                    &mut sfx,
                                    if wood {
                                        Sfx::TileBreakWood
                                    } else if matches!(raw, 2 | 8 | 21) {
                                        Sfx::TileBreakStone
                                    } else {
                                        Sfx::TileBreakDirt
                                    },
                                );
                                emit_vfx(
                                    &mut vfx,
                                    VfxEvent::TileChip {
                                        pos: hit_pos,
                                        wood,
                                        count: 5,
                                    },
                                );
                            }
                            CellDamageResult::Chipped(raw) => {
                                emit_vfx(
                                    &mut vfx,
                                    VfxEvent::TileChip {
                                        pos: hit_pos,
                                        wood: matches!(raw, 4 | 18),
                                        count: 2,
                                    },
                                );
                            }
                            CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
                        }
                        // Rare grazing ricochet / overlap-sphere nibble: angled
                        // or deflected bullets occasionally bite a 1-HP chip off
                        // the terrain cell directly above or below the impact,
                        // producing organic jagged Broforce tunnels.
                        *ricochet_rng = ricochet_rng
                            .wrapping_mul(1_664_525)
                            .wrapping_add(1_013_904_223 ^ (tx as u32) ^ ((ty as u32) << 8));
                        let roll = ((*ricochet_rng >> 8) as f32) / ((1u32 << 24) as f32);
                        let graze_chance = if bullet.vel.y.abs() > 28.0 {
                            0.45
                        } else {
                            0.24
                        };
                        if roll < graze_chance {
                            let go_up = if bullet.vel.y > 8.0 {
                                true
                            } else if bullet.vel.y < -8.0 {
                                false
                            } else {
                                (*ricochet_rng & 1) == 0
                            };
                            let ny = if go_up {
                                (ty + 1).min(grid.height.saturating_sub(1))
                            } else {
                                ty.saturating_sub(1)
                            };
                            if ny != ty
                                && grid.raw(tx as i32, ny as i32) != 16
                                && grid.raw(tx as i32, ny as i32) != 6
                            {
                                match damage_terrain_cell(&mut grid, hp, tx, ny, 1) {
                                    CellDamageResult::Destroyed(nraw) => {
                                        if let Some(dirty) = dirty.as_deref_mut() {
                                            dirty.0 = true;
                                        }
                                        if let Some(pending) = bridges.as_deref_mut() {
                                            crate::terrain::schedule_bridge_crumble(
                                                &grid,
                                                pending,
                                                tx,
                                                ny,
                                                nraw == 4,
                                            );
                                        }
                                        if let Some(pending) = collapses.as_deref_mut() {
                                            crate::terrain::schedule_collapse_above(
                                                &grid, pending, tx, ny, nraw, 0.45,
                                            );
                                        }
                                        emit_vfx(
                                            &mut vfx,
                                            VfxEvent::TileChip {
                                                pos: Vec2::new(tx as f32 * TILE, ny as f32 * TILE),
                                                wood: matches!(nraw, 4 | 18),
                                                count: 4,
                                            },
                                        );
                                    }
                                    CellDamageResult::Chipped(nraw) => {
                                        emit_vfx(
                                            &mut vfx,
                                            VfxEvent::TileChip {
                                                pos: Vec2::new(tx as f32 * TILE, ny as f32 * TILE),
                                                wood: matches!(nraw, 4 | 18),
                                                count: 2,
                                            },
                                        );
                                    }
                                    CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
                                }
                            }
                        }
                    }
                }
            }
        }
        // `NoisyCricket.RunBeam`: lay down vibrating 16x8 cyan sine-wave beam
        // segments every 16 px along the flight path with progressively longer
        // linger (`puffLife += 0.05; frameRate = puffLife / 8`).
        if def.class == "NoisyCricket" {
            let end_pos = wall_hit_pos.unwrap_or(next);
            let step_len = (end_pos.x - prev.x).abs();
            let dir = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
            let speed = bullet.vel.x.abs().max(1.0);
            let prev_dist = ((bullet.anim_time - dt).max(0.0)) * speed;
            let cur_dist = prev_dist + step_len;
            let first_k = (prev_dist / 16.0).floor() as i32 + 1;
            let last_k = (cur_dist / 16.0).floor() as i32;
            for k in first_k..=last_k {
                let d = (k as f32 * 16.0 - prev_dist).clamp(0.0, step_len);
                let seg_pos = Vec2::new(prev.x + dir * (d + 8.0), prev.y);
                let ft = 0.025 + (k.max(0) as f32 * 0.0055);
                emit_vfx(
                    &mut vfx,
                    VfxEvent::NoisyBeamSegment {
                        pos: seg_pos,
                        frame_time: ft,
                    },
                );
            }
        } else if def.class == "PlasmaBullet" {
            emit_vfx(&mut vfx, VfxEvent::PlasmaTrail { pos: next });
        }
        transform.translation.x = next.x;
        transform.translation.y = next.y;
        let out_of_bounds =
            next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y;
        if bullet.life <= 0.0 || out_of_bounds || hit_wall {
            if def.explode_range > 0.0 && !out_of_bounds {
                let boom = Explosion {
                    pos: wall_hit_pos.unwrap_or(next),
                    radius: def.explode_range,
                    damage: def.damage.max(1),
                };
                if def.class == "NoisyCricket"
                    && let Some(nb) = noisy_booms.as_deref_mut()
                {
                    nb.write(NoisyExplosion(boom));
                } else {
                    booms.write(boom);
                }
            }
            commands.entity(entity).try_despawn();
        }
    }
}

/// Next `BroDef` in the 48-slot roster (cycles back to 0).
pub fn next_bro_def(def: BroDef) -> BroDef {
    let pos = bro_defs::BROS
        .iter()
        .position(|b| b.id == def.id)
        .unwrap_or(0);
    bro_defs::BROS[(pos + 1) % bro_defs::BROS.len()]
}

/// `Tab` debug switch: queues the next playable BroDef in the roster.
pub fn cycle_bro(
    input: Res<PlayerInput>,
    active: Res<ActiveBroDef>,
    mut pending: ResMut<PendingBroSwitch>,
) {
    if input.cycle_bro_just_pressed {
        let cur = pending.0.unwrap_or(active.0);
        pending.0 = Some(next_bro_def(cur));
        pending.1 = true;
    }
}

/// Applies a queued bro swap: sheets, HUD portrait/icons/pips, respawn.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn apply_bro_switch(
    mut pending: ResMut<PendingBroSwitch>,
    mut images: ResMut<Assets<Image>>,
    mut sprites: ResMut<PlayerSprites>,
    mut active: ResMut<ActiveBroDef>,
    mut hud: ResMut<HudSprites>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut set: ParamSet<(
        Query<
            (
                &mut Player,
                &mut Transform,
                &mut Sprite,
                Option<&PlayerIntro>,
            ),
            Without<GunVisual>,
        >,
        Query<(&mut Transform, &mut Sprite), With<GunVisual>>,
        Query<&mut Sprite, With<HudAvatar>>,
        Query<(&HudGrenadePip, &mut Sprite, &mut Visibility)>,
    )>,
) {
    if pending.0.is_none() {
        return;
    }
    if set
        .p0()
        .iter()
        .any(|(_, _, _, intro)| intro.is_some_and(|i| i.pending))
    {
        return;
    }
    let Some(def) = pending.0.take() else {
        return;
    };
    let at_spawn = std::mem::take(&mut pending.1);
    active.0 = def;
    if let Some(b) = buffs.as_deref_mut() {
        b.clear_modes();
    }
    let root = local_assets_dir();
    *sprites = PlayerSprites::load(&root, &mut images, &def);
    hud.refresh(&root, &mut images, &def);
    let mut synced_pos = None;
    let ammo = def.special_ammo.max(1);
    {
        let mut player_q = set.p0();
        if let Ok((mut player, mut tf, mut body, _)) = player_q.single_mut() {
            if at_spawn {
                reset_to_spawn(&mut player, &mut tf);
            } else {
                reset_state(&mut player);
            }
            player.special_ammo = ammo;
            body.image = sprites.body.clone();
            body.rect = Some(frame_rect(0, 0));
            body.color = Color::WHITE;
            synced_pos = Some(tf.translation.truncate());
        }
    }
    {
        let mut gun_q = set.p1();
        if let Ok((mut gtf, mut gun)) = gun_q.single_mut() {
            gun.image = sprites.gun.clone();
            gun.rect = Some(frame_rect(0, 0));
            gun.custom_size = Some(Vec2::splat(BODY_SIZE));
            gun.color = Color::WHITE;
            if let Some(p) = synced_pos {
                gtf.translation.x = p.x;
                gtf.translation.y = p.y;
            }
        }
    }
    {
        let mut avatar_q = set.p2();
        if let Ok(mut avatar) = avatar_q.single_mut() {
            avatar.image = hud.avatar.clone();
        }
    }
    for (pip, mut sprite, mut vis) in set.p3().iter_mut() {
        sprite.image = hud.grenade.clone();
        *vis = if pip.0 < ammo as usize {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// `ReactionBubble.Update` for the P1 indicator: tween yStart-5 -> yStart,
/// hold, then yStart -> yStart+5 and deactivate after `life = 1.5` seconds.
pub fn update_player_bubble(
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut bubbles: Query<(&mut PlayerBubble, &mut Transform, &mut Visibility)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    const LIFE: f32 = 1.5;
    const TWEEN: f32 = 0.18;
    const Y_START: f32 = 20.0;
    // Bubble is a child of our player transform (feet + SPRITE_OFFSET_Y), so
    // the SpriteSM centre (bottom-origin +16) sits at original y + 1.
    let t = time.delta_secs().clamp(0.0, 0.033);
    for (mut bubble, mut tf, mut vis) in &mut bubbles {
        bubble.counter += t;
        if bubble.counter >= LIFE {
            *vis = Visibility::Hidden;
            continue;
        }
        let c = bubble.counter;
        let y = if c < TWEEN {
            (Y_START - 5.0) + (5.0 * c / TWEEN)
        } else if c < LIFE - TWEEN {
            Y_START
        } else {
            (Y_START + 5.0) - (5.0 * ((LIFE - c) / TWEEN))
        };
        tf.translation.y = y + 1.0;
    }
}

/// Camera follow matching the original view bounds (`SortOfFollow` subset):
/// horizontal lead/clamp at the fixed 454-unit width and vertical clamp within
/// the level height so the camera never shows empty void beyond map edges.
#[allow(clippy::type_complexity)]
pub fn follow_camera(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    triggers: Option<Res<crate::triggers::TriggerRuntime>>,
    mut shake: Option<ResMut<CameraShake>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    player_q: Query<(&Transform, Option<&PlayerIntro>), (With<Player>, Without<ParallaxCamera>)>,
    mut cam_q: Query<&mut Transform, With<ParallaxCamera>>,
) {
    let Ok(mut cam) = cam_q.single_mut() else {
        return;
    };
    // Optional static camera override for visual parity captures: BF_CAM="x,y".
    if let Ok(spec) = std::env::var("BF_CAM")
        && let Some((x, y)) = spec.split_once(',')
        && let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>())
    {
        cam.translation.x = x;
        cam.translation.y = y;
        return;
    }
    let Ok((player_tf, intro)) = player_q.single() else {
        return;
    };
    if intro.is_some_and(|i| i.pending) {
        return;
    }
    let aspect = windows
        .single()
        .map(|w| w.width() / w.height().max(1.0))
        .unwrap_or(16.0 / 9.0);
    let half_height = VIEW_HALF_WIDTH / aspect.max(0.1);
    let world = grid.world_size();
    // Original HeroController.GetGetFollowPosition + SortOfFollow.LateUpdate:
    // followPos is the hero's transform position (feet) with no lead offset;
    // scripted `CameraMove` triggers temporarily override the target position.
    let feet = triggers
        .as_deref()
        .and_then(|tr| tr.camera_override.as_ref().map(|c| c.target))
        .unwrap_or_else(|| player_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y));
    let max_x = (world.x - VIEW_HALF_WIDTH).max(VIEW_HALF_WIDTH);
    let max_y = (world.y - half_height).max(half_height);
    let target = Vec2::new(
        feet.x.clamp(VIEW_HALF_WIDTH, max_x),
        feet.y.clamp(half_height, max_y),
    );
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let prev_shake = shake
        .as_deref()
        .map(|s| s.last_offset)
        .unwrap_or(Vec2::ZERO);
    let base_cam = cam.translation.truncate() - prev_shake;
    let alpha = (dt * 10.0).min(1.0);
    let next_base = base_cam.lerp(target, alpha);
    let next_shake = shake
        .as_deref_mut()
        .map(|s| s.step(dt))
        .unwrap_or(Vec2::ZERO);
    cam.translation.x = next_base.x + next_shake.x;
    cam.translation.y = next_base.y + next_shake.y;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_uses_row_one_and_eight_frames() {
        assert_eq!(body_frame(Action::Run, 0, Vec2::ZERO), (0, 1));
        assert_eq!(body_frame(Action::Run, 7, Vec2::ZERO), (7, 1));
        assert_eq!(body_frame(Action::Run, 8, Vec2::ZERO), (0, 1));
    }

    #[test]
    fn idle_and_duck_idle_stay_planted_on_single_frame() {
        for f in 0..8 {
            assert_eq!(body_frame(Action::Idle, f, Vec2::ZERO), (0, 0));
            assert_eq!(body_frame(Action::DuckIdle, f, Vec2::ZERO), (6, 0));
        }
    }

    #[test]
    fn duck_and_climb_use_original_sheet_rows() {
        assert_eq!(body_frame(Action::DuckIdle, 0, Vec2::ZERO), (6, 0));
        assert_eq!(body_frame(Action::DuckRun, 0, Vec2::ZERO), (8, 1));
        assert_eq!(body_frame(Action::Ladder, 0, Vec2::ZERO), (0, 5));
        assert_eq!(body_frame(Action::Ladder, 3, Vec2::new(0.0, 90.0)), (3, 5));
        assert_eq!(body_frame(Action::Ladder, 4, Vec2::new(0.0, -90.0)), (9, 5));
        assert_eq!(body_frame(Action::WallDrag, 0, Vec2::ZERO), (12, 2));
        assert_eq!(body_frame(Action::WallClimb, 2, Vec2::ZERO), (14, 2));
    }

    #[test]
    fn jump_frames_follow_original_velocity_branches() {
        // Rising fast, moving horizontally.
        assert_eq!(body_frame(Action::Air, 1, Vec2::new(80.0, 40.0)), (1, 2));
        // useNewFrames=1: fast fall while moving x uses 3..5 row 2;
        // static fall uses 9..11 row 2.
        assert_eq!(body_frame(Action::Air, 5, Vec2::new(80.0, -100.0)), (5, 2));
        assert_eq!(body_frame(Action::Air, 5, Vec2::new(0.0, -100.0)), (11, 2));
    }

    #[test]
    fn horizontal_acceleration_reaches_run_speed() {
        let mut x = 0.0;
        for _ in 0..120 {
            x = accel_right(x, RUN_SPEED, 1.0 / 60.0);
            assert!(x <= RUN_SPEED);
        }
        assert!((x - RUN_SPEED).abs() < 0.01);
        let mut left = 0.0;
        for _ in 0..120 {
            left = accel_left(left, RUN_SPEED, 1.0 / 60.0);
        }
        assert!((left + RUN_SPEED).abs() < 0.01);
    }

    #[test]
    fn chakram_returns_to_xebro_and_is_caught() {
        use std::time::Duration;
        let mut grid = TerrainGrid {
            width: 9,
            height: 9,
            cells: vec![vec![0; 9]; 9],
            back: vec![vec![0; 9]; 9],
            ..default()
        };
        grid.cells[0][1] = 2;
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.insert_resource(grid);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(crate::flow::ScreenFlash::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_bullets,
            )
                .chain(),
        );
        let player_pos = Vec2::new(72.0, 24.0);
        app.world_mut().spawn((
            Player {
                spawn: player_pos,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: 0.0667,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 3,
                using_special: false,
                special_thrown: false,
            },
            Transform::from_xyz(player_pos.x, player_pos.y + SPRITE_OFFSET_Y, 0.0),
        ));
        let sdef = bro_defs::BROS[35].special;
        assert_eq!(sdef.class, "Chakram");
        let cdef = chakram_def(sdef);
        let chakram = app
            .world_mut()
            .spawn((
                Bullet {
                    vel: Vec2::new(140.0, 0.0),
                    life: cdef.life,
                    anim_time: 0.5,
                    def: cdef,
                    pierce_left: 6,
                    hit_cooldown: 0.0,
                },
                Transform::from_xyz(player_pos.x + 60.0, player_pos.y + 6.0, 0.0),
                Sprite::default(),
            ))
            .id();
        app.update();
        let bullet = app.world().get::<Bullet>(chakram).expect("chakram alive");
        assert!(
            bullet.vel.x < 0.0,
            "returns left toward Xebro: {:?}",
            bullet.vel
        );
        for _ in 0..40 {
            app.update();
        }
        assert!(app.world().get_entity(chakram).is_err(), "caught on return");
    }

    #[test]
    fn grenade_specials_split_and_linger() {
        use std::time::Duration;
        let mut grid = TerrainGrid {
            width: 9,
            height: 9,
            cells: vec![vec![0; 9]; 9],
            back: vec![vec![0; 9]; 9],
            ..default()
        };
        for cell in &mut grid.cells[0][..] {
            *cell = 2;
        }
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.insert_resource(grid);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(crate::flow::ScreenFlash::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_grenades,
                update_delay_explosions,
            )
                .chain(),
        );
        // Cluster grenade splits into 3 short-fuse bomblets.
        let cluster = bro_defs::BROS[2].special;
        assert_eq!(cluster.class, "GrenadeCluster");
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::ZERO,
                life: 0.01,
                spin: 0.0,
                def: cluster,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(72.0, 60.0, 0.0),
        ));
        app.update();
        let mut q = app.world_mut().query::<(&Grenade, &Transform)>();
        let (children, delays) = q
            .iter(app.world())
            .fold((0, 0), |(g, d), (_gren, _tf)| (g + 1, d));
        assert_eq!(children, 3, "cluster spawns 3 bomblets");
        assert_eq!(delays, 0);

        // Molotov (`DirtyBrory`, id=32) detonates on bounce and leaves lingering fire ticks.
        let molotov = bro_defs::BROS[32].special;
        assert_eq!(molotov.class, "GrenadeMolotov");
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::new(0.0, -200.0),
                life: 1.8,
                spin: 0.0,
                def: molotov,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(72.0, 12.0, 0.0),
        ));
        app.update();
        let mut dq = app.world_mut().query::<&DelayExplosion>();
        let delays = dq.iter(app.world()).count();
        assert!(delays >= 3, "molotov leaves delayed fire explosions");

        // FlashBang triggers the white screen flash overlay.
        let flashbang = bro_defs::BROS[4].special;
        assert_eq!(flashbang.class, "FlashBang");
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::ZERO,
                life: 0.01,
                spin: 0.0,
                def: flashbang,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(72.0, 60.0, 0.0),
        ));
        app.update();
        assert!(app.world().resource::<crate::flow::ScreenFlash>().timer > 0.0);
        let stuns: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<FlashStun>>()
            .drain()
            .collect();
        assert_eq!(stuns.len(), 1, "FlashBang emits a stun pulse");
        assert_eq!(stuns[0].radius, 48.0);

        // Hologram grenade spawns a temporary decoy of the active bro.
        let hologram = bro_defs::BROS[9].special;
        assert_eq!(hologram.class, "GrenadeHologram");
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::ZERO,
                life: 0.01,
                spin: 0.0,
                def: hologram,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(72.0, 60.0, 0.0),
        ));
        app.update();
        let mut dq = app.world_mut().query::<&HologramDecoy>();
        assert!(dq.iter(app.world()).count() >= 1, "hologram decoy spawned");

        // Airstrike spawns three falling rockets above the blast.
        let airstrike = bro_defs::BROS[3].special;
        assert_eq!(airstrike.class, "GrenadeAirstrike");
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::ZERO,
                life: 0.01,
                spin: 0.0,
                def: airstrike,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(72.0, 60.0, 0.0),
        ));
        app.update();
        let mut bq = app.world_mut().query::<&Bullet>();
        let rockets: Vec<_> = bq.iter(app.world()).collect();
        assert_eq!(rockets.len(), 3, "airstrike spawns 3 falling rockets");
        assert!(
            rockets
                .iter()
                .all(|b| b.vel.y < 0.0 && b.def.explode_range == 48.0)
        );
    }

    #[test]
    fn toll_broad_fires_six_scattered_pellets() {
        let right = toll_broad_pellets(1.0);
        assert_eq!(right.len(), 6);
        assert!(right.iter().any(|(v, _)| v.y > 0.0));
        assert!(right.iter().any(|(v, _)| v.y < 0.0));
        assert_eq!(right[0].1, 3);
        assert_eq!(right[1].1, 5);
        assert!(right.iter().all(|(v, d)| v.x > 0.0 && *d >= 3));
        let left = toll_broad_pellets(-1.0);
        assert!(left.iter().all(|(v, _)| v.x < 0.0));
        assert!(left.iter().any(|(v, _)| v.y > 0.0));
    }

    #[test]
    fn in_place_bro_swap_keeps_transform() {
        use crate::assets::HudSprites;
        let root = local_assets_dir();
        if !root.join("bros/1_body.rgba").exists() || !root.join("props/avatar_1.rgba").exists() {
            return;
        }
        let mut app = App::new();
        let mut images = Assets::<Image>::default();
        let def0 = bro_defs::BROS[0];
        let def1 = bro_defs::BROS[1];
        let sprites = PlayerSprites::load(&root, &mut images, &def0);
        let hud = HudSprites::load(&root, &mut images, &def0);
        app.insert_resource(images);
        app.insert_resource(sprites);
        app.insert_resource(hud);
        app.insert_resource(ActiveBroDef(def0));
        app.insert_resource(PendingBroSwitch(Some(def1), false));
        app.add_systems(Update, apply_bro_switch);
        let p = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(123.0, 45.0, 0.0),
                Player {
                    spawn: Vec2::new(48.0, 8.0),
                    vel: Vec2::new(30.0, -10.0),
                    facing: -1.0,
                    grounded: true,
                    ducking: true,
                    on_ladder: false,
                    wall_dir: 0,
                    action: Action::DuckRun,
                    frame: 4,
                    frame_counter: 0.0,
                    frame_rate: IDLE_FRAME_RATE,
                    coyote: 0.0,
                    jump_buffer: 0.0,
                    jump_hold: 0.0,
                    fire_counter: 0.0,
                    was_fire: false,
                    gun_frame: 0,
                    gun_counter: 0.0,
                    knife_hand: 0,
                    last_knife_stab_y: 0.0,
                    special_ammo: 0,
                    using_special: false,
                    special_thrown: false,
                },
            ))
            .id();
        app.update();
        assert_eq!(app.world().resource::<ActiveBroDef>().0.id, def1.id);
        let tf = app.world().entity(p).get::<Transform>().unwrap();
        assert!((tf.translation.x - 123.0).abs() < 0.01);
        assert!((tf.translation.y - 45.0).abs() < 0.01);
        let player = app.world().entity(p).get::<Player>().unwrap();
        assert_eq!(player.vel, Vec2::ZERO);
        assert_eq!(player.action, Action::Idle);
        assert_eq!(player.special_ammo, def1.special_ammo);
    }

    #[test]
    fn cycle_bro_system_swaps_sheets_and_hud_pips() {
        use crate::assets::HudSprites;
        let root = local_assets_dir();
        if !root.join("bros/1_body.rgba").exists() || !root.join("props/avatar_1.rgba").exists() {
            return; // assets/local is a gitignored local cache
        }
        let mut app = App::new();
        let mut images = Assets::<Image>::default();
        let def0 = bro_defs::BROS[0];
        let sprites = PlayerSprites::load(&root, &mut images, &def0);
        let hud = HudSprites::load(&root, &mut images, &def0);
        app.insert_resource(images);
        app.insert_resource(sprites);
        app.insert_resource(hud);
        app.insert_resource(ActiveBroDef(def0));
        app.insert_resource(PendingBroSwitch::default());
        app.insert_resource(PlayerInput {
            cycle_bro_just_pressed: true,
            ..Default::default()
        });
        app.add_systems(Update, (cycle_bro, apply_bro_switch).chain());
        let spawn = Vec2::new(48.0, 8.0);
        let p = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(100.0, 100.0, 0.0),
                Player {
                    spawn,
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    ducking: false,
                    on_ladder: false,
                    wall_dir: 0,
                    action: Action::Idle,
                    frame: 0,
                    frame_counter: 0.0,
                    frame_rate: IDLE_FRAME_RATE,
                    coyote: 0.0,
                    jump_buffer: 0.0,
                    jump_hold: 0.0,
                    fire_counter: 0.0,
                    was_fire: false,
                    gun_frame: 0,
                    gun_counter: 0.0,
                    knife_hand: 0,
                    last_knife_stab_y: 0.0,
                    special_ammo: 6,
                    using_special: false,
                    special_thrown: false,
                },
            ))
            .id();
        let gun = app.world_mut().spawn((Sprite::default(), GunVisual)).id();
        let avatar = app.world_mut().spawn((Sprite::default(), HudAvatar)).id();
        let mut pips = vec![];
        for i in 0..6 {
            pips.push(
                app.world_mut()
                    .spawn((Sprite::default(), HudGrenadePip(i), Visibility::Inherited))
                    .id(),
            );
        }
        app.update();
        let def1 = bro_defs::BROS[1];
        assert_eq!(app.world().resource::<ActiveBroDef>().0.id, def1.id);
        let tf = app.world().entity(p).get::<Transform>().unwrap();
        assert!((tf.translation.x - spawn.x).abs() < 0.01);
        assert!(app.world().entity(gun).get::<Sprite>().unwrap().image != Handle::default());
        assert!(app.world().entity(avatar).get::<Sprite>().unwrap().image != Handle::default());
        let visible = pips
            .iter()
            .filter(|e| {
                *app.world().entity(**e).get::<Visibility>().unwrap() == Visibility::Inherited
            })
            .count();
        assert_eq!(visible, def1.special_ammo.min(6) as usize);
    }

    #[test]
    fn bro_roster_cycles_through_all_48_and_wraps() {
        let mut def = bro_defs::BROS[0];
        for _ in 0..bro_defs::BROS.len() {
            def = next_bro_def(def);
        }
        assert_eq!(def.id, bro_defs::BROS[0].id);
        assert_eq!(next_bro_def(bro_defs::BROS[0]).id, bro_defs::BROS[1].id);
        assert_eq!(
            next_bro_def(*bro_defs::BROS.last().unwrap()).id,
            bro_defs::BROS[0].id
        );
    }

    #[test]
    fn gun_offsets_match_set_gun_position_calls() {
        assert_eq!(gun_offset(Action::Idle, 0.0), Vec2::ZERO);
        assert_eq!(gun_offset(Action::Run, 0.0), Vec2::ZERO);
        assert_eq!(gun_offset(Action::DuckIdle, 0.0), Vec2::new(2.0, -1.0));
        assert_eq!(gun_offset(Action::DuckRun, 0.0), Vec2::new(2.0, -1.0));
        assert_eq!(gun_offset(Action::Air, 40.0), Vec2::ZERO);
        assert_eq!(gun_offset(Action::Air, 0.0), Vec2::new(0.0, 1.0));
        assert_eq!(gun_offset(Action::Air, -80.0), Vec2::new(0.0, 2.0));
    }

    #[test]
    fn horizontal_accel_matches_add_speed_formulas() {
        // First frame from rest: clamp to 25, +2*speed*t, and when under 50
        // the reverse/turn bonus +2.6*speed*t is also applied.
        let first = accel_right(0.0, RUN_SPEED, 1.0 / 60.0);
        let expected = 25.0 + (RUN_ACCEL + RUN_REVERSE_ACCEL) / 60.0;
        assert!((first - expected).abs() < 1e-3, "first={first}");
        // Above 50 only the +2*speed*t term applies.
        let before = 80.0;
        let after = accel_right(before, RUN_SPEED, 1.0 / 60.0);
        assert!((after - (before + RUN_ACCEL / 60.0)).abs() < 1e-3);
        // Mirrored left formula enforces -25 start and -2.6*speed turn bonus.
        let left = accel_left(0.0, RUN_SPEED, 1.0 / 60.0);
        assert!((left + expected).abs() < 1e-3, "left={left}");
    }

    #[test]
    fn solid_half_extents_match_original_box_collider() {
        assert_eq!(COLLIDER_HALF.x, 5.0);
        assert_eq!(COLLIDER_HALF.y, 9.5);
    }
    #[test]
    fn knife_wall_drag_and_climb_frames_match_original_sheet() {
        // AnimateWallDrag: even hand cols 12..16, odd hand 22..26 on row 2.
        assert_eq!(wall_drag_frame(0, 0, 0.0), (12, 2));
        assert_eq!(wall_drag_frame(4, 0, 0.0), (16, 2));
        assert_eq!(wall_drag_frame(3, 1, 0.0), (25, 2));
        // Fast rise clamps to cols 12/13 or 22/23.
        assert_eq!(wall_drag_frame(4, 0, 120.0), (13, 2));
        assert_eq!(wall_drag_frame(4, 1, 120.0), (23, 2));

        // AnimateWallClimb: frames 0..7 use 12..16 / 22..26; frames >= 8
        // stretch the arm upward with 16..21 / 26..31 as climbed grows.
        assert_eq!(wall_climb_frame(0, 0, 0.0), (12, 2));
        assert_eq!(wall_climb_frame(2, 0, 0.0), (14, 2));
        assert_eq!(wall_climb_frame(2, 1, 0.0), (24, 2));
        assert_eq!(wall_climb_frame(8, 0, 0.0), (16, 2));
        assert_eq!(wall_climb_frame(8, 0, 10.0), (21, 2));
        assert_eq!(wall_climb_frame(9, 1, 4.0), (28, 2));
    }

    #[test]
    fn knife_wall_climb_boost_hold_and_hand_switch() {
        let mut player = Player {
            spawn: Vec2::ZERO,
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: false,
            ducking: false,
            on_ladder: false,
            wall_dir: 1,
            action: Action::WallClimb,
            frame: 8,
            frame_counter: 0.0,
            frame_rate: WALL_CLIMB_FRAME_RATE,
            coyote: 0.0,
            jump_buffer: 0.0,
            jump_hold: 0.0,
            fire_counter: 0.0,
            was_fire: false,
            gun_frame: 0,
            gun_counter: 0.0,
            knife_hand: 0,
            last_knife_stab_y: 0.0,
            special_ammo: 6,
            using_special: false,
            special_thrown: false,
        };
        animate_knife_wall_climb(&mut player, 100.0, KNIFE_CLIMB_STAB_HEIGHT);
        assert_eq!(player.vel.y, WALL_CLIMB_BOOST);
        assert_eq!(player.frame_rate, WALL_CLIMB_BOOST_RATE);
        assert_eq!(player.last_knife_stab_y, 100.0 + KNIFE_CLIMB_STAB_HEIGHT);

        // Frame 1 holds while rising fast.
        player.frame = 1;
        player.vel.y = 50.0;
        animate_knife_wall_climb(&mut player, 101.0, KNIFE_CLIMB_STAB_HEIGHT);
        assert_eq!(player.frame, 0);
        assert_eq!(player.frame_rate, WALL_CLIMB_HOLD_RATE);

        // Climbing 12+ px past the stab resets the cycle and swaps hands.
        player.frame = 9;
        player.vel.y = 40.0;
        animate_knife_wall_climb(
            &mut player,
            100.0 + KNIFE_CLIMB_STAB_HEIGHT + 12.5,
            KNIFE_CLIMB_STAB_HEIGHT,
        );
        assert_eq!(player.frame, -1);
        assert_eq!(player.knife_hand, 1);
    }
    // --- Headless end-to-end simulation of the real `update_player` system ---

    fn ladder_test_app() -> App {
        let mut grid = TerrainGrid {
            width: 7,
            height: 9,
            cells: vec![vec![0; 7]; 9],
            back: vec![vec![0; 7]; 9],
            ..default()
        };
        // Ground floor (top edge y = 8).
        for cell in &mut grid.cells[0][..] {
            *cell = 2;
        }
        // Ladder column x=3 (world x=48), rows 1..=4 (vertical span 8..72).
        for row in &mut grid.cells[1..=4] {
            row[3] = 6;
        }
        // Platform at the ladder top (row 4 top edge y = 72) around the shaft.
        for x in [1, 2, 4, 5] {
            grid.cells[4][x] = 2;
        }

        let spawn = Vec2::new(48.0, 8.0);
        app_with_grid(grid, spawn)
    }

    fn app_with_grid(grid: TerrainGrid, spawn: Vec2) -> App {
        use std::time::Duration;

        let mut app = App::new();
        app.insert_resource(grid);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(PlayerInput::default());
        app.insert_resource(PlayerSprites {
            body: Handle::default(),
            gun: Handle::default(),
            alt_body: None,
            alt_gun: None,
            projectile: None,
            special: None,
            alt_special: None,
            indicator: Handle::default(),
            grenade: Handle::default(),
        });
        app.add_systems(Update, update_player);
        app.world_mut().spawn((
            Sprite::default(),
            Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER),
            Player {
                spawn,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: false,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: IDLE_FRAME_RATE,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 6,
                using_special: false,
                special_thrown: false,
            },
        ));
        app.add_systems(
            Update,
            (|mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            })
            .before(update_player),
        );
        app
    }

    fn step_app(app: &mut App, input: PlayerInput) {
        app.insert_resource(input);
        app.update();
    }

    fn player_state(app: &mut App) -> (Vec2, bool, bool) {
        let mut q = app
            .world_mut()
            .query_filtered::<(&Transform, &Player), Without<GunVisual>>();
        let (tf, p) = q.single(app.world()).unwrap();
        (
            tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            p.grounded,
            p.on_ladder,
        )
    }

    fn hold(up: bool, down: bool, left: bool, right: bool) -> PlayerInput {
        PlayerInput {
            move_x: if left {
                -1.0
            } else if right {
                1.0
            } else {
                0.0
            },
            move_y: if up {
                1.0
            } else if down {
                -1.0
            } else {
                0.0
            },
            ..Default::default()
        }
    }

    #[test]
    fn e2e_ladder_climb_with_side_input_keeps_climbing() {
        let mut app = ladder_test_app();
        let start = player_state(&mut app).0;
        // Early frames: still gripping the ladder while moving up and right.
        for _ in 0..8 {
            step_app(&mut app, hold(true, false, false, true));
        }
        let (pos, _, on_ladder) = player_state(&mut app);
        assert!(
            on_ladder,
            "still gripping the ladder early in the sideways drift"
        );
        assert!(
            pos.y > start.y + 2.0,
            "holding up + right must still climb (start {start:?}, now {pos:?})"
        );
        assert!(
            pos.x > start.x,
            "holding right moves the bro right on the ladder"
        );

        // Continuing right dismounts sideways while keeping climb progress.
        for _ in 0..40 {
            step_app(&mut app, hold(true, false, false, true));
        }
        let (pos, grounded, on_ladder) = player_state(&mut app);
        assert!(
            !on_ladder,
            "holding right must let the bro leave the ladder sideways"
        );
        assert!(pos.x > start.x + 4.0, "sideways exit moved right ({pos:?})");
        assert!(
            grounded && (pos.y - start.y).abs() < 0.5,
            "after dismounting sideways the bro lands on the floor ({pos:?})"
        );
    }

    #[test]
    fn e2e_ladder_top_launches_above_the_ledge() {
        let mut app = ladder_test_app();
        let mut max_y: f32 = 0.0;
        for _ in 0..150 {
            step_app(&mut app, hold(true, false, false, false));
            let (pos, _, _) = player_state(&mut app);
            max_y = max_y.max(pos.y);
        }
        assert!(
            max_y > 72.5,
            "climbing to the top must retain upward momentum over the ledge top (max_y={max_y})"
        );
    }

    #[test]
    fn e2e_ladder_top_step_onto_platform_sideways() {
        let mut app = ladder_test_app();
        for _ in 0..40 {
            step_app(&mut app, hold(true, false, false, false));
        }
        let (near_top, _, _) = player_state(&mut app);
        assert!(
            near_top.y > 55.0,
            "reached near ladder top first ({near_top:?})"
        );
        let mut landed = false;
        for _ in 0..140 {
            step_app(&mut app, hold(true, false, true, false));
            let (pos, grounded, on_ladder) = player_state(&mut app);
            if grounded && !on_ladder && pos.y > 70.0 && pos.x < 48.0 {
                landed = true;
                assert!(
                    (pos.y - 72.0).abs() < 0.5,
                    "landed on platform top ({pos:?})"
                );
                break;
            }
        }
        assert!(
            landed,
            "holding up + left at ladder top must step onto the platform"
        );
    }
    #[test]
    fn player_bubble_tweens_rises_and_hides_after_life() {
        use std::time::Duration;
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_player_bubble,
            )
                .chain(),
        );
        let bubble = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(1.0, 16.0, 1.0),
                Visibility::Visible,
                PlayerBubble { counter: 0.0 },
            ))
            .id();
        // First 0.18s: rises from yStart-5 (centre 16) to yStart (centre 21).
        for _ in 0..12 {
            app.update();
        }
        let tf = app.world().entity(bubble).get::<Transform>().unwrap();
        let vis = app.world().entity(bubble).get::<Visibility>().unwrap();
        assert!(
            tf.translation.y > 20.5 && tf.translation.y < 21.2,
            "y={}",
            tf.translation.y
        );
        assert_eq!(*vis, Visibility::Visible);
        // Hold at yStart.
        for _ in 0..60 {
            app.update();
        }
        let tf = app.world().entity(bubble).get::<Transform>().unwrap();
        assert!(
            (tf.translation.y - 21.0).abs() < 0.01,
            "y={}",
            tf.translation.y
        );
        // Last 0.18s rises to centre 26, then hides after 1.5s.
        for _ in 0..16 {
            app.update();
        }
        let tf = app.world().entity(bubble).get::<Transform>().unwrap();
        assert!(
            tf.translation.y > 24.4 && tf.translation.y <= 26.01,
            "y={}",
            tf.translation.y
        );
        for _ in 0..4 {
            app.update();
        }
        let vis = app.world().entity(bubble).get::<Visibility>().unwrap();
        assert_eq!(*vis, Visibility::Hidden);
    }

    fn flat_test_app() -> App {
        let mut grid = TerrainGrid {
            width: 20,
            height: 9,
            cells: vec![vec![0; 20]; 9],
            back: vec![vec![0; 20]; 9],
            ..default()
        };
        for cell in &mut grid.cells[0][..] {
            *cell = 2;
        }
        app_with_grid(grid, Vec2::new(48.0, 8.0))
    }

    fn player_full(app: &mut App) -> (Player, Vec2) {
        let mut q = app
            .world_mut()
            .query_filtered::<(&Transform, &Player), Without<GunVisual>>();
        let (tf, p) = q.single(app.world()).unwrap();
        (
            p.clone(),
            tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
        )
    }

    #[test]
    fn e2e_duck_run_uses_new_ducking_frames_and_rate() {
        let mut app = flat_test_app();
        for _ in 0..20 {
            step_app(&mut app, hold(false, false, false, false));
        }
        for _ in 0..20 {
            step_app(&mut app, hold(false, true, false, true));
        }
        let (p, _) = player_full(&mut app);
        assert!(p.ducking);
        assert_eq!(p.action, Action::DuckRun);
        assert!((p.frame_rate - 0.025).abs() < 1e-6, "rate={}", p.frame_rate);
        // max speed is the ordinary bro speed (GetSpeed), not halved.
        assert!(
            p.vel.x > 100.0 && p.vel.x <= RUN_SPEED + 0.01,
            "vx={}",
            p.vel.x
        );
    }

    #[test]
    fn e2e_air_keeps_horizontal_momentum_and_frame_rate() {
        let mut app = flat_test_app();
        for _ in 0..20 {
            step_app(&mut app, hold(false, false, false, false));
        }
        for _ in 0..40 {
            step_app(&mut app, hold(false, false, false, true));
        }
        let (running, _) = player_full(&mut app);
        assert_eq!(running.action, Action::Run);
        let rate_before = running.frame_rate;
        let vx_before = running.vel.x;
        let mut jump = PlayerInput {
            move_x: 1.0,
            jump_just_pressed: true,
            jump_held: true,
            ..Default::default()
        };
        step_app(&mut app, jump);
        jump.jump_just_pressed = false;
        jump.move_x = 0.0;
        jump.jump_held = true;
        for _ in 0..12 {
            step_app(&mut app, jump);
        }
        let (air, _) = player_full(&mut app);
        assert_eq!(air.action, Action::Air);
        // RunAirFriction is empty in the original: horizontal speed persists.
        assert!(
            (air.vel.x - vx_before).abs() < 0.01,
            "vx={} before={vx_before}",
            air.vel.x
        );
        // AnimateActualJumpingFrames does not set frameRate: keep running rate.
        assert!((air.frame_rate - rate_before).abs() < 1e-6);
    }

    #[test]
    fn e2e_special_throw_spends_ammo_and_spawns_grenade() {
        let mut app = flat_test_app();
        for _ in 0..20 {
            step_app(&mut app, hold(false, false, false, false));
        }
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        let (p, _) = player_full(&mut app);
        assert!(p.using_special);
        for _ in 0..30 {
            step_app(&mut app, hold(false, false, false, false));
        }
        let (p, _) = player_full(&mut app);
        assert!(!p.using_special);
        assert_eq!(p.special_ammo, 5);
        let mut q = app.world_mut().query::<&Grenade>();
        assert_eq!(q.iter(app.world()).count(), 1, "one grenade thrown");
    }

    #[test]
    fn e2e_jump_peak_matches_original_ballistics() {
        // Original: yI = jumpForce (260), gravity 1100*t, no release cut.
        // Peak height = 260^2 / (2 * 1100) ~= 30.73 px.
        let peak_for = |hold_jump: bool| -> f32 {
            let mut grid = TerrainGrid {
                width: 9,
                height: 9,
                cells: vec![vec![0; 9]; 9],
                back: vec![vec![0; 9]; 9],
                ..default()
            };
            for cell in &mut grid.cells[0][..] {
                *cell = 2;
            }
            let spawn = Vec2::new(72.0, 8.0);
            let mut app = app_with_grid(grid, spawn);
            for _ in 0..20 {
                step_app(&mut app, hold(false, false, false, false));
            }
            let (start, _, _) = player_state(&mut app);
            let mut max_y = start.y;
            let mut input = PlayerInput {
                jump_just_pressed: true,
                jump_held: true,
                ..Default::default()
            };
            step_app(&mut app, input);
            input.jump_just_pressed = false;
            input.jump_held = hold_jump;
            for _ in 0..80 {
                step_app(&mut app, input);
                let (pos, _, _) = player_state(&mut app);
                max_y = max_y.max(pos.y);
            }
            max_y - start.y
        };
        let tapped = peak_for(false);
        let held = peak_for(true);
        assert!(
            (tapped - 260.0_f32 * 260.0 / (2.0 * 1100.0)).abs() < 3.0,
            "tap jump must match 260/1100 short hop ~30.7 px (got {tapped})"
        );
        assert!(
            held > 52.0 && held < 65.0,
            "holding jump for jump_time=0.123s must match original ~58 px (~3.6-tile) peak (got {held})"
        );
        assert!(
            held > tapped + 20.0,
            "holding jump must jump substantially higher than tap (tapped={tapped}, held={held})"
        );
    }

    #[test]
    fn e2e_ladder_top_hops_and_lands_on_ladder_without_falling_through() {
        let mut app = ladder_test_app();
        // Climb up past the top of the ladder (ledge top = 72.0): holding Up
        // pops the hero well above the ledge via `jumpTime = 0.07`!
        let mut max_y = 0.0_f32;
        for _ in 0..90 {
            step_app(&mut app, hold(true, false, false, false));
            let (pos, _, _) = player_state(&mut app);
            max_y = max_y.max(pos.y);
        }
        assert!(
            max_y > 95.0,
            "exiting ladder top while holding Up must pop high above ledge 72.0 (max_y={max_y})"
        );

        // Release all input: hero must fall back down and STAND ON TOP of the
        // ladder at y = 72.0 instead of falling down the shaft!
        for _ in 0..80 {
            step_app(&mut app, hold(false, false, false, false));
        }
        let (pos, grounded, on_ladder) = player_state(&mut app);
        assert!(
            grounded && !on_ladder,
            "must land grounded on ladder top (pos={pos:?}, grounded={grounded}, on_ladder={on_ladder})"
        );
        assert!(
            (pos.y - 72.0).abs() < 0.8,
            "must stay on ladder top y=72.0 without falling through (got {})",
            pos.y
        );

        // Pressing Down climbs back down the ladder cleanly!
        for _ in 0..6 {
            step_app(&mut app, hold(false, true, false, false));
        }
        let (down_pos, _, on_ladder_down) = player_state(&mut app);
        assert!(
            on_ladder_down && down_pos.y < 68.0,
            "pressing Down on ladder top must climb back down (pos={down_pos:?}, on_ladder={on_ladder_down})"
        );
    }

    #[test]
    fn e2e_real_level1a_ladder_climb_and_top_step() {
        let path = crate::assets::local_assets_dir().join("levels/level1a.full");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return; // assets/local is a gitignored local cache
        };
        let level = crate::level::parse_level(&text).expect("level1a parses");
        let grid = TerrainGrid::from_level(&level);
        // Ladder at column 53 spans rows 10..=17 (world y 152..280); the
        // platform at row 17 has solid blocks on both sides (x=52 and x=54).
        let spawn = Vec2::new(53.0 * TILE, 152.0);
        let mut app = app_with_grid(grid, spawn);
        for _ in 0..100 {
            step_app(&mut app, hold(true, false, false, false));
        }
        let (near_top, _, _) = player_state(&mut app);
        assert!(
            near_top.y > 250.0,
            "climbed the real Level1a ladder to the top (feet={near_top:?})"
        );
        let mut landed = false;
        for _ in 0..180 {
            step_app(&mut app, hold(true, false, true, false));
            let (pos, grounded, on_ladder) = player_state(&mut app);
            if grounded && !on_ladder && (pos.y - 280.0).abs() < 0.5 && pos.x < 848.0 {
                landed = true;
                break;
            }
        }
        assert!(
            landed,
            "holding up+left at the top of real Level1a ladder steps onto the platform"
        );
    }

    #[test]
    fn accel_left_and_right_are_symmetric_above_50() {
        let dt = 1.0 / 60.0;
        let r = accel_right(80.0, RUN_SPEED, dt);
        let l = accel_left(-80.0, RUN_SPEED, dt);
        assert!(
            (r + l).abs() < 1e-4,
            "left/right acceleration must be symmetric (r={r}, l={l})"
        );
    }

    #[test]
    fn cycle_bro_advances_through_multiple_bros() {
        let mut app = App::new();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[0]));
        app.insert_resource(PendingBroSwitch::default());
        app.insert_resource(PlayerInput {
            cycle_bro_just_pressed: true,
            ..Default::default()
        });
        app.add_systems(Update, cycle_bro);

        app.update();
        let b1 = app
            .world_mut()
            .resource_mut::<PendingBroSwitch>()
            .0
            .take()
            .unwrap();
        assert_eq!(b1.id, bro_defs::BROS[1].id);
        app.world_mut().resource_mut::<ActiveBroDef>().0 = b1;

        app.update();
        let b2 = app
            .world_mut()
            .resource_mut::<PendingBroSwitch>()
            .0
            .take()
            .unwrap();
        assert_eq!(b2.id, bro_defs::BROS[2].id);
        app.world_mut().resource_mut::<ActiveBroDef>().0 = b2;

        app.update();
        let b3 = app
            .world_mut()
            .resource_mut::<PendingBroSwitch>()
            .0
            .take()
            .unwrap();
        assert_eq!(b3.id, bro_defs::BROS[3].id);
    }

    #[test]
    fn broheart_zero_fire_rate_does_not_hang() {
        let mut app = flat_test_app();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[28]));
        assert_eq!(bro_defs::BROS[28].name, "Broheart");
        assert_eq!(bro_defs::BROS[28].fire_rate, 0.0);
        for i in 0..4 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        let bullets = app.world_mut().query::<&Bullet>().iter(app.world()).count();
        assert_eq!(bullets, 1, "fires one projectile cleanly without hanging");
    }

    #[test]
    fn grenade_wall_bounce_preserves_y_velocity_and_spins_continuously() {
        use std::time::Duration;
        let mut grid = TerrainGrid {
            width: 8,
            height: 8,
            cells: vec![vec![0; 8]; 8],
            back: vec![vec![0; 8]; 8],
            ..default()
        };
        for row in &mut grid.cells {
            row[5] = 1; // vertical wall at x = 80 (left edge 72)
        }
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.insert_resource(grid);
        app.insert_resource(Time::<()>::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_grenades,
            )
                .chain(),
        );
        let g = app
            .world_mut()
            .spawn((
                Grenade {
                    vel: Vec2::new(200.0, 150.0),
                    life: 1.8,
                    spin: 12.0,
                    def: bro_defs::BROS[0].special,
                    stuck: false,
                },
                Sprite::default(),
                Transform::from_xyz(66.0, 64.0, 0.0),
            ))
            .id();
        app.update();
        let gren = app.world().get::<Grenade>(g).unwrap();
        assert!(gren.vel.x < 0.0, "bounced horizontally off wall");
        assert!(
            gren.vel.y > 100.0,
            "vertical velocity must not flip on pure wall hit (vy={})",
            gren.vel.y
        );
        // After 10 more frames at spin=12 rad/s (~2.2 rad total), rotation must
        // pass 1.5 rad (broken `Quat::from_rotation_z(spin*dt + q.z)` stalled < 1.1).
        for _ in 0..10 {
            app.update();
        }
        let rot = app.world().get::<Transform>(g).unwrap().rotation;
        let angle = rot.to_euler(EulerRot::ZYX).0.abs();
        assert!(
            angle > 1.5,
            "grenade keeps spinning cleanly (angle={angle})"
        );
    }

    #[test]
    fn early_roster_audit_parity_brommando_broracus_macbrover_dredd_indiana_ash_bronan() {
        // 1) Brommando (id=1): slow 0.85s RPG that launches at 150 px/s, accelerates,
        //    and special launches staggered 4-rocket DrunkRocket barrage.
        let mut app = flat_test_app();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[1]));
        app.insert_resource(ActiveSpecialBuffs::default());
        app.add_message::<Explosion>();
        app.add_message::<VfxEvent>();
        app.add_message::<Sfx>();
        app.add_systems(
            Update,
            (
                update_special_buffs.after(update_player),
                update_bullets.after(update_special_buffs),
            ),
        );
        for i in 0..10 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        assert_eq!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count(),
            1,
            "Brommando RPG fires once in 0.16s (weighty 0.85s cadence, not machine gun)"
        );
        // Special launches 1 rocket immediately + 3 staggered rockets over 0.45s.
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..40 {
            step_app(&mut app, PlayerInput::default());
        }
        let drunks = app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .filter(|b| b.def.class == "DrunkRocket")
            .count();
        assert!(
            drunks >= 3,
            "Brommando staggered DrunkRocket barrage fires follow-up rockets ({drunks})"
        );

        // 2) Broracus (id=2): billowing 2-stream short-range flamethrower (120..150 px/s).
        let mut app2 = flat_test_app();
        app2.insert_resource(ActiveBroDef(bro_defs::BROS[2]));
        app2.insert_resource(ActiveSpecialBuffs::default());
        for i in 0..4 {
            step_app(
                &mut app2,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        let flames: Vec<f32> = app2
            .world_mut()
            .query::<&Bullet>()
            .iter(app2.world())
            .map(|b| b.vel.x)
            .collect();
        assert!(
            flames.len() >= 2 && flames.iter().all(|&vx| vx > 100.0 && vx < 200.0),
            "Broracus fires dual short-range flame streams ({flames:?})"
        );

        // 3) MacBrover (id=5): arcing sticky dynamite (`vy > 80`, `vx ~ 100`).
        let mut app5 = flat_test_app();
        app5.insert_resource(ActiveBroDef(bro_defs::BROS[5]));
        app5.insert_resource(ActiveSpecialBuffs::default());
        for i in 0..4 {
            step_app(
                &mut app5,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        let dyn_vel = app5
            .world_mut()
            .query::<&Bullet>()
            .iter(app5.world())
            .next()
            .expect("dynamite thrown")
            .vel;
        assert!(
            dyn_vel.x > 80.0 && dyn_vel.x < 140.0 && dyn_vel.y > 80.0,
            "MacBrover arcs dynamite instead of shooting flat 400 px/s ({dyn_vel:?})"
        );

        // 4) BroDredd (id=7): steerable RemoteRocket turns upward when holding Up!
        let mut app7 = flat_test_app();
        app7.insert_resource(ActiveBroDef(bro_defs::BROS[7]));
        app7.insert_resource(ActiveSpecialBuffs::default());
        app7.add_message::<Explosion>();
        app7.add_systems(
            Update,
            (
                update_special_retriggers.before(update_player),
                update_special_buffs.after(update_player),
            ),
        );
        step_app(
            &mut app7,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..16 {
            step_app(
                &mut app7,
                PlayerInput {
                    move_y: 1.0,
                    ..Default::default()
                },
            );
        }
        let rvel = app7
            .world_mut()
            .query::<&Bullet>()
            .iter(app7.world())
            .find(|b| b.def.class == "RemoteRocket")
            .expect("RemoteRocket active")
            .vel;
        assert!(
            rvel.y > 80.0,
            "holding Up steers BroDredd's RemoteRocket upward ({rvel:?})"
        );

        // 5) Indiana Brones (id=12): Primary = Whip (Sfx::Whip + FlashStun),
        //    Special = 800 px/s Magnum (Sfx::Magnum + recoil!).
        let mut app12 = flat_test_app();
        app12.insert_resource(ActiveBroDef(bro_defs::BROS[12]));
        app12.insert_resource(ActiveSpecialBuffs::default());
        app12.add_message::<FlashStun>();
        app12.add_message::<Sfx>();
        let pe12 = app12
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app12.world())
            .unwrap();
        let mut sfx12 = Vec::new();
        for i in 0..4 {
            step_app(
                &mut app12,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
            sfx12.extend(app12.world_mut().resource_mut::<Messages<Sfx>>().drain());
        }
        assert!(
            sfx12.contains(&Sfx::Whip),
            "Indiana Brones primary cracks his whip"
        );
        step_app(
            &mut app12,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        sfx12.extend(app12.world_mut().resource_mut::<Messages<Sfx>>().drain());
        assert!(
            app12.world().get::<Player>(pe12).unwrap().vel.x < -20.0,
            "Magnum kicks Indiana backward immediately on PressSpecial"
        );
        for _ in 0..4 {
            step_app(&mut app12, PlayerInput::default());
            sfx12.extend(app12.world_mut().resource_mut::<Messages<Sfx>>().drain());
        }
        assert!(
            sfx12.contains(&Sfx::Magnum),
            "Indiana Brones special fires his .44 Magnum"
        );
        assert!(
            app12
                .world_mut()
                .query::<&Bullet>()
                .iter(app12.world())
                .any(|b| b.vel.x >= 750.0 && b.def.damage == 15 && b.def.explode_range == 0.0),
            "Magnum slug flies at 800 px/s with exact BulletSnakeBroskin damage=15 and no explosion"
        );

        // 6) Ash Brolliams (id=13): double-barrel Boomstick fires 2 shots then reloads!
        let mut app13 = flat_test_app();
        app13.insert_resource(ActiveBroDef(bro_defs::BROS[13]));
        app13.insert_resource(ActiveSpecialBuffs::default());
        app13.add_message::<Sfx>();
        let mut sfx13 = Vec::new();
        for i in 0..16 {
            step_app(
                &mut app13,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
            sfx13.extend(app13.world_mut().resource_mut::<Messages<Sfx>>().drain());
        }
        assert!(sfx13.contains(&Sfx::Shotgun));
        assert!(
            sfx13.contains(&Sfx::Reload),
            "Ash reloads after emptying both shotgun barrels"
        );

        // 7) Bronan (id=17): holding Fire >= 0.55s charges Great-Sword shockwave!
        let mut app17 = flat_test_app();
        app17.insert_resource(ActiveBroDef(bro_defs::BROS[17]));
        app17.insert_resource(ActiveSpecialBuffs::default());
        app17.add_message::<Explosion>();
        for i in 0..38 {
            step_app(
                &mut app17,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        step_app(&mut app17, PlayerInput::default());
        assert!(
            app17
                .world_mut()
                .query::<&Bullet>()
                .iter(app17.world())
                .any(|b| b.def.damage >= 18 && b.def.explode_range >= 28.0),
            "releasing charged Bronan Great-Sword unleashes explosive giant wave"
        );
    }

    #[test]
    fn late_roster_audit_parity_21_to_47() {
        // 1) ColJamesBrodock (id=21): arcing bouncing Grenade Launcher (NOT shotgun!).
        let mut app21 = flat_test_app();
        app21.insert_resource(ActiveBroDef(bro_defs::BROS[21]));
        app21.insert_resource(ActiveSpecialBuffs::default());
        app21.add_message::<Sfx>();
        let mut sfx21 = Vec::new();
        for i in 0..4 {
            step_app(
                &mut app21,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
            sfx21.extend(app21.world_mut().resource_mut::<Messages<Sfx>>().drain());
        }
        let b21: Vec<_> = app21
            .world_mut()
            .query::<&Bullet>()
            .iter(app21.world())
            .collect();
        assert_eq!(b21.len(), 1, "Broddock launches 1 grenade, not 5 pellets");
        assert!(b21[0].def.gravity >= 350.0 && b21[0].def.explode_range >= 40.0);
        assert!(sfx21.contains(&Sfx::Cannon));

        // 2) CherryBroling (id=22): mid-air leg machine-gun fires DOWNWARD & hovers!
        let mut app22 = flat_test_app();
        app22.insert_resource(ActiveBroDef(bro_defs::BROS[22]));
        app22.insert_resource(ActiveSpecialBuffs::default());
        let pe22 = app22
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app22.world())
            .unwrap();
        // Lift Cherry into mid-air with downward fall velocity, then hold Fire.
        {
            let mut tf = app22.world_mut().get_mut::<Transform>(pe22).unwrap();
            tf.translation.y = 80.0;
            let mut p = app22.world_mut().get_mut::<Player>(pe22).unwrap();
            p.grounded = false;
            p.vel.y = -40.0;
        }
        for i in 0..10 {
            step_app(
                &mut app22,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        assert!(
            app22
                .world_mut()
                .query::<&Bullet>()
                .iter(app22.world())
                .any(|b| b.vel.y <= -350.0),
            "Cherry fires prosthetic leg machine-gun downward in mid-air"
        );

        // 3) Brodator (id=26): hold Fire >= 0.45s charges high-velocity skewering spear!
        let mut app26 = flat_test_app();
        app26.insert_resource(ActiveBroDef(bro_defs::BROS[26]));
        app26.insert_resource(ActiveSpecialBuffs::default());
        for i in 0..32 {
            step_app(
                &mut app26,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        step_app(&mut app26, PlayerInput::default());
        assert!(
            app26
                .world_mut()
                .query::<&Bullet>()
                .iter(app26.world())
                .any(|b| b.vel.x >= 540.0 && b.def.damage >= 18 && b.pierce_left >= 8),
            "charged Brodator spear flies at 560 px/s with damage 18 and 8 pierce"
        );

        // 4) TheBrocketeer (id=27): holding Jump in mid-air hovers on jetpack!
        let mut app27 = flat_test_app();
        app27.insert_resource(ActiveBroDef(bro_defs::BROS[27]));
        app27.insert_resource(ActiveSpecialBuffs {
            jetpack_fuel: 1.5,
            ..Default::default()
        });
        app27.add_message::<Sfx>();
        let pe27 = app27
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app27.world())
            .unwrap();
        {
            let mut tf = app27.world_mut().get_mut::<Transform>(pe27).unwrap();
            tf.translation.y = 70.0;
            let mut p = app27.world_mut().get_mut::<Player>(pe27).unwrap();
            p.grounded = false;
            p.vel.y = -20.0;
        }
        let mut sfx27 = Vec::new();
        for _ in 0..12 {
            step_app(
                &mut app27,
                PlayerInput {
                    jump_held: true,
                    ..Default::default()
                },
            );
            sfx27.extend(app27.world_mut().resource_mut::<Messages<Sfx>>().drain());
        }
        assert!(
            app27.world().get::<Player>(pe27).unwrap().vel.y > 40.0,
            "Brocketeer jetpack counters gravity and lifts upward"
        );
        assert!(
            app27.world().resource::<ActiveSpecialBuffs>().jetpack_fuel < 1.4,
            "jetpack burns fuel while hovering"
        );
        assert!(sfx27.contains(&Sfx::Jetpack));

        // 5) DirtyBrory (id=32): 6-shot 750 px/s .44 Magnum then reloads!
        let mut app32 = flat_test_app();
        app32.insert_resource(ActiveBroDef(bro_defs::BROS[32]));
        app32.insert_resource(ActiveSpecialBuffs::default());
        app32.add_message::<Sfx>();
        let mut sfx32 = Vec::new();
        for i in 0..95 {
            step_app(
                &mut app32,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
            sfx32.extend(app32.world_mut().resource_mut::<Messages<Sfx>>().drain());
        }
        assert!(sfx32.contains(&Sfx::Magnum));
        assert!(
            sfx32.contains(&Sfx::Reload),
            "Dirty Brory reloads his 6-shot .44 Magnum cylinder"
        );
        assert!(
            app32
                .world_mut()
                .query::<&Bullet>()
                .iter(app32.world())
                .any(|b| b.vel.x >= 740.0 && b.def.damage >= 14),
            "Dirty Brory fires 750 px/s high-impact Magnum slugs"
        );

        // 6) BurtBrommer (id=37): 1100 px/s .50 cal Elephant Gun + heavy recoil!
        let mut app37 = flat_test_app();
        app37.insert_resource(ActiveBroDef(bro_defs::BROS[37]));
        app37.insert_resource(ActiveSpecialBuffs::default());
        app37.add_message::<Sfx>();
        let pe37 = app37
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app37.world())
            .unwrap();
        let mut sfx37 = Vec::new();
        for i in 0..4 {
            step_app(
                &mut app37,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
            sfx37.extend(app37.world_mut().resource_mut::<Messages<Sfx>>().drain());
        }
        assert!(sfx37.contains(&Sfx::Sniper));
        assert!(
            app37
                .world_mut()
                .query::<&Bullet>()
                .iter(app37.world())
                .any(|b| b.vel.x >= 1050.0 && b.def.damage >= 20),
            "Burt Brommer fires 1100 px/s .50 cal rounds"
        );
        assert!(
            app37.world().get::<Player>(pe37).unwrap().vel.x < -40.0,
            "Elephant Gun kicks Burt backward"
        );

        // 7) LeeBroxmas (id=42): 3-knife primary burst + 12-knife 520 px/s Special!
        let mut app42 = flat_test_app();
        app42.insert_resource(ActiveBroDef(bro_defs::BROS[42]));
        app42.insert_resource(ActiveSpecialBuffs::default());
        for i in 0..4 {
            step_app(
                &mut app42,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        assert_eq!(
            app42
                .world_mut()
                .query::<&Bullet>()
                .iter(app42.world())
                .count(),
            3,
            "LeeBroxmas throws a 3-knife spread on primary"
        );
        step_app(
            &mut app42,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..14 {
            step_app(&mut app42, PlayerInput::default());
        }
        assert!(
            app42
                .world_mut()
                .query::<&Bullet>()
                .iter(app42.world())
                .count()
                >= 15,
            "LeeBroxmas special adds a 12-knife fan"
        );

        // 8) BroCaesar (id=44): 0.45s minigun spin-up & backward recoil!
        let mut app44 = flat_test_app();
        app44.insert_resource(ActiveBroDef(bro_defs::BROS[44]));
        app44.insert_resource(ActiveSpecialBuffs::default());
        app44.add_message::<Sfx>();
        let pe44 = app44
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app44.world())
            .unwrap();
        let mut sfx44 = Vec::new();
        for i in 0..14 {
            step_app(
                &mut app44,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
            sfx44.extend(app44.world_mut().resource_mut::<Messages<Sfx>>().drain());
        }
        assert!(sfx44.contains(&Sfx::MinigunWindup));
        assert_eq!(
            app44
                .world_mut()
                .query::<&Bullet>()
                .iter(app44.world())
                .count(),
            0,
            "BroCaesar minigun spins up for 0.45s before firing"
        );
        for _ in 0..32 {
            step_app(
                &mut app44,
                PlayerInput {
                    fire_held: true,
                    ..Default::default()
                },
            );
        }
        assert!(
            app44
                .world_mut()
                .query::<&Bullet>()
                .iter(app44.world())
                .count()
                >= 5,
            "BroCaesar minigun roars after spin-up"
        );
        assert!(
            app44.world().get::<Player>(pe44).unwrap().vel.x < -30.0,
            "BroCaesar minigun pushes him backward"
        );
    }

    #[test]
    fn brominator_minigun_spins_up_ejects_shells_and_pushes_backward() {
        let mut app = flat_test_app();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[10]));
        app.insert_resource(ActiveSpecialBuffs::default());
        app.add_message::<VfxEvent>();
        app.add_message::<Sfx>();
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();

        let mut all_sfx = Vec::new();
        let mut all_vfx = Vec::new();
        // First 12 frames (~0.20s < 0.35s wind-up): plays windup SFX, NO bullets yet!
        for i in 0..12 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
            all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
            all_vfx.extend(app.world_mut().resource_mut::<Messages<VfxEvent>>().drain());
        }
        assert!(all_sfx.contains(&Sfx::MinigunWindup));
        assert_eq!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count(),
            0,
            "minigun must spin up for 0.35s before firing bullets"
        );

        // Hold for another 25 frames (~0.42s): bullets pour out, brass shells eject,
        // and ramping recoil pushes Brominator backward (`vel.x < -30`)!
        for _ in 0..25 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    ..Default::default()
                },
            );
            all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
            all_vfx.extend(app.world_mut().resource_mut::<Messages<VfxEvent>>().drain());
        }
        let bullets = app.world_mut().query::<&Bullet>().iter(app.world()).count();
        assert!(
            bullets >= 6,
            "spun-up minigun fires rapid stream ({bullets})"
        );
        assert!(
            app.world().get::<Player>(pe).unwrap().vel.x < -30.0,
            "minigun recoil pushes Brominator backward (vel.x={})",
            app.world().get::<Player>(pe).unwrap().vel.x
        );
        assert!(
            all_vfx
                .iter()
                .any(|e| matches!(e, VfxEvent::ShellCasing { .. })),
            "minigun ejects brass shell casings"
        );

        // Release fire: plays MinigunWinddown SFX.
        step_app(&mut app, PlayerInput::default());
        all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
        assert!(all_sfx.contains(&Sfx::MinigunWinddown));
    }

    #[test]
    fn brobocop_charge_burst_and_targeting_lock_on_volley() {
        let mut app = flat_test_app();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[11]));
        app.insert_resource(ActiveSpecialBuffs::default());
        app.add_message::<Explosion>();
        app.add_message::<VfxEvent>();
        app.add_message::<Sfx>();
        app.add_systems(
            Update,
            (
                update_special_retriggers.before(update_player),
                update_brobocop_targeting.after(update_player),
            ),
        );
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        let ppos = app
            .world()
            .get::<Transform>(pe)
            .unwrap()
            .translation
            .truncate();

        // 1) Primary Auto-9 charge-up: hold fire for ~0.6s, release -> fires multi-round burst!
        let mut all_sfx = Vec::new();
        for i in 0..36 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
            all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
        }
        assert!(all_sfx.contains(&Sfx::BrobocopCharge));
        assert_eq!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count(),
            0,
            "charging Auto-9 holds shots until release"
        );
        for _ in 0..22 {
            step_app(&mut app, PlayerInput::default());
        }
        let burst_bullets = app.world_mut().query::<&Bullet>().iter(app.world()).count();
        assert!(
            burst_bullets >= 6,
            "releasing charged Auto-9 fires rapid multi-round burst ({burst_bullets})"
        );
        // Clear primary bullets before testing special.
        let old: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<Bullet>>()
            .iter(app.world())
            .collect();
        for e in old {
            app.world_mut().entity_mut(e).despawn();
        }

        // 2) Special: spawn a Mook ahead, activate RobrocopTargetingSystem, sweep & lock, then fire!
        let dummy_gun = app.world_mut().spawn_empty().id();
        let mook_e = app
            .world_mut()
            .spawn((
                crate::doodads::Mook {
                    vel: Vec2::ZERO,
                    facing: -1.0,
                    grounded: true,
                    frame: 0,
                    frame_counter: 0.0,
                    gun_frame: 0,
                    fire_timer: 1.0,
                    fire_anim: 0.0,
                    alive: true,
                    home_x: ppos.x + 80.0,
                    patrol_dir: -1.0,
                    gun: dummy_gun,
                    stun: 0.0,
                },
                Transform::from_xyz(ppos.x + 70.0, ppos.y, 0.0),
            ))
            .id();

        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        // Let special animation reach frame 4 and sweep crosshair over the Mook.
        for _ in 0..45 {
            step_app(&mut app, PlayerInput::default());
            all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
        }
        let locked_count = app
            .world_mut()
            .query::<&BrobocopTargeting>()
            .iter(app.world())
            .next()
            .map(|t| t.locked.len())
            .unwrap_or(0);
        assert!(
            locked_count >= 1 && all_sfx.contains(&Sfx::TargetLock),
            "sweeping green crosshair locks onto Mook with TargetLock SFX (locked={locked_count})"
        );
        assert!(
            app.world_mut()
                .query::<&BrobocopTargetVisual>()
                .iter(app.world())
                .count()
                >= 5,
            "scan lines, crosshair box, label, and lock bracket spawned"
        );

        // 2nd Special press triggers FireSpecial immediately without spending extra ammo!
        let ammo_before = app.world().get::<Player>(pe).unwrap().special_ammo;
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..8 {
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(
            app.world().get::<Player>(pe).unwrap().special_ammo,
            ammo_before,
            "2nd Special press fires locked volley without spending extra ammo"
        );
        assert!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count() >= 1,
            "Brobocop fires lock-on Auto-9 round straight at locked Mook"
        );
        let _ = mook_e;
    }

    #[test]
    fn noisy_cricket_fires_invisible_700px_beam_with_heavy_recoil_and_blue_blast() {
        let mut app = flat_test_app();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[8]));
        app.add_message::<Explosion>();
        app.add_message::<NoisyExplosion>();
        app.add_message::<VfxEvent>();
        app.add_message::<Sfx>();
        app.add_systems(Update, update_bullets.after(update_player));
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();

        let mut all_vfx = Vec::new();
        let mut all_sfx = Vec::new();
        let mut all_noisy = Vec::new();
        for i in 0..18 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: i < 3,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
            if i == 2 {
                // Verify recoil kick and invisible 700 px/s carrier right after firing!
                let p = app.world().get::<Player>(pe).unwrap();
                assert!(
                    p.vel.x < -120.0 && p.vel.y > 80.0 && !p.grounded,
                    "Noisy Cricket blasts Bro in Black backward and upward (vel={:?})",
                    p.vel
                );
                let mut bq = app.world_mut().query::<(&Bullet, &Sprite)>();
                let (b, sp) = bq.iter(app.world()).next().expect("NoisyCricket spawned");
                assert_eq!(b.def.class, "NoisyCricket");
                assert!(
                    (b.vel.x - 700.0).abs() < 1.0,
                    "exact 700 px/s speed ({})",
                    b.vel.x
                );
                assert_eq!(
                    sp.color,
                    Color::NONE,
                    "MeshRenderer disabled: no rocket sprite drawn"
                );
            }
            all_vfx.extend(app.world_mut().resource_mut::<Messages<VfxEvent>>().drain());
            all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
            all_noisy.extend(
                app.world_mut()
                    .resource_mut::<Messages<NoisyExplosion>>()
                    .drain(),
            );
        }
        assert!(all_sfx.contains(&Sfx::NoisyCricket));
        assert!(
            all_vfx
                .iter()
                .any(|e| matches!(e, VfxEvent::NoisyMuzzleKick { .. })),
            "muzzle kick VFX emitted"
        );
        let beam_segs = all_vfx
            .iter()
            .filter(|e| matches!(e, VfxEvent::NoisyBeamSegment { .. }))
            .count();
        assert!(
            beam_segs >= 5,
            "continuous 16px sine-wave beam segments along flight ({beam_segs})"
        );
        assert!(
            !all_noisy.is_empty(),
            "NoisyCricket detonates into a blue plasma NoisyExplosion"
        );
    }

    #[test]
    fn chasm_fall_kills_hero_and_special_blocks_fire() {
        let mut app = flat_test_app();
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(pe).insert(PlayerLife::default());
        // Start special throw while also holding fire: primary gun must not fire.
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                fire_held: true,
                fire_just_pressed: true,
                ..Default::default()
            },
        );
        assert_eq!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count(),
            0
        );
        // BroInBlack (`Brononymous`, id=8): primary is Noisy Cricket (explosive + recoil!),
        // and special is Neuralyzer (wide stun + white flash!).
        app.world_mut()
            .entity_mut(pe)
            .get_mut::<Player>()
            .unwrap()
            .using_special = false;
        app.insert_resource(ActiveBroDef(bro_defs::BROS[8]));
        app.insert_resource(crate::flow::ScreenFlash::default());
        app.add_message::<FlashStun>();
        for i in 0..3 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        assert!(
            app.world().get::<Player>(pe).unwrap().vel.x < -50.0,
            "Noisy Cricket primary kicks BroInBlack backward"
        );
        assert!(
            app.world_mut()
                .query::<&Bullet>()
                .iter(app.world())
                .any(|b| b.def.class == "NoisyCricket" && b.def.explode_range >= 25.0),
            "Noisy Cricket spawns an explosive primary shot"
        );
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        assert!(app.world().get::<Player>(pe).unwrap().using_special);
        let mut neural_stuns = Vec::new();
        for _ in 0..16 {
            step_app(&mut app, PlayerInput::default());
            neural_stuns.extend(
                app.world_mut()
                    .resource_mut::<Messages<FlashStun>>()
                    .drain(),
            );
        }
        assert!(
            app.world().resource::<crate::flow::ScreenFlash>().timer > 0.0,
            "Neuralyzer triggers bright screen flash"
        );
        assert_eq!(neural_stuns.len(), 1, "Neuralyzer emits a stun pulse");
        assert!(neural_stuns[0].radius >= 120.0);
        // Falling into a bottomless chasm kills the hero via PlayerLife.
        app.world_mut()
            .entity_mut(pe)
            .get_mut::<Transform>()
            .unwrap()
            .translation
            .y = -TILE * 4.0 + SPRITE_OFFSET_Y;
        step_app(&mut app, PlayerInput::default());
        assert!(app.world().get::<PlayerLife>(pe).unwrap().dead);
    }

    #[test]
    fn up_key_on_wall_starts_knife_climb_without_wall_kick() {
        let mut grid = TerrainGrid {
            width: 8,
            height: 8,
            cells: vec![vec![0; 8]; 8],
            back: vec![vec![0; 8]; 8],
            ..default()
        };
        grid.cells[0].fill(1);
        for row in &mut grid.cells[1..7] {
            row[4] = 1; // vertical wall at x=64 (left edge 56)
        }
        // Start airborne flush against the wall with a stale high frame (> 8).
        let mut app = app_with_grid(grid, Vec2::new(51.0, 40.0));
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .entity_mut(pe)
            .get_mut::<Player>()
            .unwrap()
            .frame = 12;
        // Simulate pressing W/ArrowUp + Right (jump_just_pressed = true,
        // jump_button_just_pressed = false, move_y = 1.0).
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                move_y: 1.0,
                jump_just_pressed: true,
                jump_button_just_pressed: false,
                jump_held: true,
                ..Default::default()
            },
        );
        let (p, _) = player_full(&mut app);
        assert_eq!(
            p.action,
            Action::WallClimb,
            "pressing Up against a wall climbs instead of wall-kicking"
        );
        assert!(
            p.frame >= 0 && p.frame <= 1,
            "frame reset cleanly on climb entry"
        );
        assert!(
            p.last_knife_stab_y > 50.0,
            "last_knife_stab_y initialized to wall height ({})",
            p.last_knife_stab_y
        );
    }

    #[test]
    fn knife_melee_plays_row_10_spawns_hitbox_and_breaks_adjacent_wood() {
        let mut grid = TerrainGrid {
            width: 8,
            height: 6,
            cells: vec![vec![0; 8]; 6],
            back: vec![vec![0; 8]; 6],
            ..default()
        };
        grid.cells[0].fill(1);
        grid.cells[1][4] = 18; // wooden block at x=64 (left edge 56), HP=3
        let hp = TerrainHealth::from_grid(&grid);
        let mut app = app_with_grid(grid, Vec2::new(48.0, 8.0));
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.add_message::<Sfx>();
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .entity_mut(pe)
            .insert(PlayerMelee::default());

        // Trigger melee slash (`V`) and step to peak of swing.
        step_app(
            &mut app,
            PlayerInput {
                melee_just_pressed: true,
                ..Default::default()
            },
        );
        let rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
        assert_eq!(rect.min.y, 10.0 * 32.0, "melee uses row 10 slash frames");
        for _ in 0..5 {
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count(),
            1,
            "melee spawns wide slash hitbox"
        );
        assert_eq!(
            app.world().resource::<TerrainGrid>().raw(4, 1),
            0,
            "knife slash breaks adjacent 3-HP wood block"
        );
        assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
    }

    #[test]
    fn bullets_erode_and_destroy_dirt_and_bridge_blocks() {
        use std::time::Duration;
        let mut grid = TerrainGrid {
            width: 8,
            height: 5,
            cells: vec![vec![0; 8]; 5],
            back: vec![vec![0; 8]; 5],
            ..default()
        };
        grid.cells[1][4] = 1; // dirt (HP = 4)
        grid.cells[2][4] = 4; // bridge (HP = 3)
        let hp = TerrainHealth::from_grid(&grid);
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_bullets,
            )
                .chain(),
        );
        let shoot = |app: &mut App, y: f32| {
            app.world_mut().spawn((
                Bullet {
                    vel: Vec2::new(400.0, 0.0),
                    life: 0.45,
                    anim_time: 0.0,
                    def: bro_defs::BROS[0].projectile, // damage = 1
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Sprite::default(),
                Transform::from_xyz(50.0, y, 0.0),
            ));
            for _ in 0..3 {
                app.update();
            }
        };
        // 3 bullets chip dirt (HP 4 -> 1), 4th destroys it.
        for _ in 0..3 {
            shoot(&mut app, 16.0);
        }
        assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 1);
        shoot(&mut app, 16.0);
        assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 0);
        // 3 bullets destroy bridge (HP = 3).
        for _ in 0..3 {
            shoot(&mut app, 32.0);
        }
        assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 2), 0);
        assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
    }

    #[test]
    fn unique_bro_specials_replace_generic_grenade() {
        // Brommando (id=1) fires a 4-rocket barrage, NOT a grenade.
        let mut app = flat_test_app();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[1]));
        app.insert_resource(TimeSlow::default());
        app.add_message::<Explosion>();
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..20 {
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(
            app.world_mut()
                .query::<&Grenade>()
                .iter(app.world())
                .count(),
            0,
            "Brommando special does not throw a generic grenade"
        );
        assert_eq!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count(),
            4,
            "Brommando special fires a 4-rocket salvo"
        );

        // TimeBro (id=19) activates bullet-time TimeSlow.
        app.insert_resource(ActiveBroDef(bro_defs::BROS[19]));
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..20 {
            step_app(&mut app, PlayerInput::default());
        }
        assert!(
            app.world().resource::<TimeSlow>().timer > 2.5,
            "TimeBro activates slow-motion"
        );

        // Brocketeer (id=27) rocket-jumps upward and blasts below boots.
        app.insert_resource(ActiveBroDef(bro_defs::BROS[27]));
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        let mut peak_y = 0.0_f32;
        for _ in 0..25 {
            step_app(&mut app, PlayerInput::default());
            peak_y = peak_y.max(player_state(&mut app).0.y);
        }
        assert!(
            peak_y > 40.0,
            "Brocketeer jetpack launches high (peak_y={peak_y})"
        );
    }

    #[test]
    fn all_48_bros_have_authentic_specials_and_extracted_sprites() {
        let root = crate::assets::local_assets_dir();
        if !root.join("special/0.rgba").exists() {
            return;
        }
        assert_eq!(bro_defs::BROS.len(), 48);
        for b in bro_defs::BROS {
            assert_ne!(
                b.special.class, "None",
                "bro {} ({}) must have a real special class",
                b.id, b.name
            );
            if let Some(rel) = b.special.sprite {
                let (w, h, _) = crate::assets::read_rgba_file(&root.join(rel))
                    .unwrap_or_else(|e| panic!("missing special sprite for {}: {e}", b.name));
                assert!(w > 0 && h > 0);
            }
        }
        for aux in [
            "bros/10_metal_body.rgba",
            "bros/10_metal_gun.rgba",
            "props/avatar_10_metal.rgba",
            "props/avatar_13_bloody.rgba",
            "special/25_teargas.rgba",
            "bros/26_stealth_body.rgba",
            "bros/26_stealth_gun.rgba",
        ] {
            let (w, h, _) = crate::assets::read_rgba_file(&root.join(aux))
                .unwrap_or_else(|e| panic!("missing auxiliary special texture {aux}: {e}"));
            assert!(w > 0 && h > 0);
        }
    }

    #[test]
    fn authentic_special_mechanics_turkey_boomerang_telefrag_rc_buggy_and_bond() {
        let mut app = flat_test_app();
        app.insert_resource(ActiveSpecialBuffs::default());
        app.insert_resource(crate::flow::ScreenFlash::default());
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.add_message::<FreezePulse>();
        app.add_systems(
            Update,
            (
                update_special_retriggers.before(update_player),
                update_bullets.after(update_player),
                update_grenades.after(update_player),
                update_rc_cars.after(update_player),
                update_teleport_fx.after(update_player),
            ),
        );

        // 1. MacBrover (5): throws Turkey decoy, 2nd press detonates it early without spending extra ammo.
        app.insert_resource(ActiveBroDef(bro_defs::BROS[5]));
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 3;
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..18 {
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(app.world().get::<Player>(pe).unwrap().special_ammo, 2);
        assert_eq!(
            app.world_mut()
                .query::<&Grenade>()
                .iter(app.world())
                .filter(|g| g.def.class == "SachelPackTurkey")
                .count(),
            1,
            "MacBrover spawns a SachelPackTurkey grenade decoy"
        );
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        assert_eq!(
            app.world_mut()
                .query::<&Grenade>()
                .iter(app.world())
                .count(),
            0,
            "2nd Special press detonates MacBrover's turkey immediately"
        );
        assert_eq!(
            app.world().get::<Player>(pe).unwrap().special_ammo,
            2,
            "detonating turkey does not spend extra ammo"
        );

        // 2. Snake (9): 2nd Special press teleports Snake to an active HologramDecoy!
        app.insert_resource(ActiveBroDef(bro_defs::BROS[9]));
        app.world_mut().spawn((
            HologramDecoy { timer: 4.0 },
            Transform::from_xyz(180.0, 48.0, 0.0),
        ));
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        let snake_x = app.world().get::<Transform>(pe).unwrap().translation.x;
        assert!(
            (snake_x - 180.0).abs() < 2.0,
            "Snake teleports directly to active hologram decoy (x={snake_x})"
        );

        // 3. BroMax (23): Boomerang flies out, reverses, and is caught!
        app.insert_resource(ActiveBroDef(bro_defs::BROS[23]));
        app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 3;
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        let mut saw_out = false;
        let mut saw_return = false;
        for _ in 0..80 {
            step_app(&mut app, PlayerInput::default());
            for b in app.world_mut().query::<&Bullet>().iter(app.world()) {
                if b.def.class == "Boomerang" {
                    if b.vel.x > 0.0 {
                        saw_out = true;
                    }
                    if b.vel.x < 0.0 {
                        saw_return = true;
                    }
                }
            }
        }
        assert!(
            saw_out && saw_return,
            "BroMax boomerang flies out and returns"
        );

        // 4. SethBrondle (38): TeleFrag teleports hero forward & emits blast!
        app.insert_resource(ActiveBroDef(bro_defs::BROS[38]));
        let before_x = player_state(&mut app).0.x;
        app.world_mut()
            .resource_mut::<Messages<Explosion>>()
            .clear();
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        let mut saw_tele_boom = false;
        for _ in 0..18 {
            step_app(&mut app, PlayerInput::default());
            if app
                .world_mut()
                .resource_mut::<Messages<Explosion>>()
                .drain()
                .next()
                .is_some()
            {
                saw_tele_boom = true;
            }
        }
        let after_x = player_state(&mut app).0.x;
        assert!(
            after_x > before_x + 48.0,
            "SethBrondle TeleFrag teleports forward ({before_x} -> {after_x})"
        );
        assert!(saw_tele_boom, "TeleFrag emits explosion at arrival");

        // 5. BronnarJensen (43): spawns RC explosive buggy that drives along terrain!
        app.insert_resource(ActiveBroDef(bro_defs::BROS[43]));
        app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 3;
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..20 {
            step_app(&mut app, PlayerInput::default());
        }
        let car_x0 = app
            .world_mut()
            .query::<(&RemoteControlCar, &Transform)>()
            .iter(app.world())
            .next()
            .expect("BronnarJensen spawns RC buggy")
            .1
            .translation
            .x;
        for _ in 0..15 {
            step_app(&mut app, PlayerInput::default());
        }
        let car_x1 = app
            .world_mut()
            .query::<(&RemoteControlCar, &Transform)>()
            .iter(app.world())
            .next()
            .expect("RC buggy still driving")
            .1
            .translation
            .x;
        assert!(
            car_x1 > car_x0 + 15.0,
            "RC buggy drives forward along terrain"
        );

        // 6. DoubleBroSeven (25): cycles 4 spy gadgets across consecutive uses!
        app.insert_resource(ActiveBroDef(bro_defs::BROS[25]));
        app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 4;
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .bond_gadget = 0;
        for expected_next in [1u8, 2, 3, 0] {
            step_app(
                &mut app,
                PlayerInput {
                    special_just_pressed: true,
                    ..Default::default()
                },
            );
            for _ in 0..18 {
                step_app(&mut app, PlayerInput::default());
            }
            assert_eq!(
                app.world().resource::<ActiveSpecialBuffs>().bond_gadget,
                expected_next
            );
        }
    }

    #[test]
    fn e2e_real_level1a_chew_1tile_tunnel_through_cliff_and_walk_through() {
        let path = crate::assets::local_assets_dir().join("levels/level1a.full");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let level = crate::level::parse_level(&text).expect("level1a parses");
        let grid = TerrainGrid::from_level(&level);
        let hp = TerrainHealth::from_grid(&grid);
        // Start just before the Level1a dirt cliff (col 22, row 10 top y=168).
        let mut app = app_with_grid(grid, Vec2::new(22.0 * TILE, 168.0));
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.add_systems(Update, update_bullets.after(update_player));

        // Hold Right + Fire: Rambro must chew a 1-tile tunnel through cols 23..=38
        // and walk all the way through to the checkpoint clearing at col 40+!
        for i in 0..520 {
            step_app(
                &mut app,
                PlayerInput {
                    move_x: 1.0,
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        let (pos, grounded, _) = player_state(&mut app);
        assert!(
            pos.x > 39.0 * TILE,
            "Rambro must chew through the 16-tile dirt cliff and emerge at col 40+ (got x={:.1}, col={:.1})",
            pos.x,
            pos.x / TILE
        );
        assert!(
            grounded,
            "standing cleanly on the floor after exiting tunnel"
        );
    }

    #[test]
    fn e2e_real_level1a_knife_climb_first_cliff_to_ladder() {
        let path = crate::assets::local_assets_dir().join("levels/level1a.full");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let level = crate::level::parse_level(&text).expect("level1a parses");
        let grid = TerrainGrid::from_level(&level);
        // Stand at col 22 on row 10 (y=168), jump against the 6-tile cliff at col 23 (rows 11..16, top y=264).
        let mut app = app_with_grid(grid, Vec2::new(22.0 * TILE, 168.0));
        // Settle onto ground first.
        for _ in 0..4 {
            step_app(&mut app, PlayerInput::default());
        }
        // Jump into the cliff face while holding Right + Up.
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                move_y: 1.0,
                jump_just_pressed: true,
                jump_button_just_pressed: false,
                jump_held: true,
                ..Default::default()
            },
        );
        let mut max_y = 168.0_f32;
        for _ in 0..260 {
            step_app(
                &mut app,
                PlayerInput {
                    move_x: 1.0,
                    move_y: 1.0,
                    jump_held: true,
                    ..Default::default()
                },
            );
            let (pos, _, _) = player_state(&mut app);
            max_y = max_y.max(pos.y);
            if pos.y >= 263.5 && pos.x >= 23.0 * TILE {
                break;
            }
        }
        let (pos, _, _) = player_state(&mut app);
        assert!(
            max_y >= 263.5,
            "knife wall-climb must scale the 6-tile cliff to y=264 (max_y={max_y:.1}, final={pos:?})"
        );
    }

    #[test]
    fn e2e_real_level1a_fortress_ladders_reach_satan_roof() {
        let path = crate::assets::local_assets_dir().join("levels/level1a.full");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let level = crate::level::parse_level(&text).expect("level1a parses");
        let grid = TerrainGrid::from_level(&level);
        // Verify each fortress ladder climbs cleanly onto its upper platform:
        // c57 (rows 18..20 -> y=328), c46 (rows 21..23 -> y=376), c60 (rows 24..26 -> y=424 Satan roof).
        for (col, start_y, target_y, exit_left) in [
            (57.0, 280.0, 328.0, true),
            (46.0, 328.0, 376.0, false),
            (60.0, 376.0, 424.0, true),
        ] {
            let mut app = app_with_grid(grid.clone(), Vec2::new(col * TILE, start_y));
            for _ in 0..80 {
                step_app(&mut app, hold(true, false, false, false));
            }
            let mut landed = false;
            for _ in 0..140 {
                step_app(&mut app, hold(true, false, exit_left, !exit_left));
                let (pos, grounded, on_ladder) = player_state(&mut app);
                if grounded && !on_ladder && (pos.y - target_y).abs() < 0.5 {
                    landed = true;
                    break;
                }
            }
            assert!(
                landed,
                "ladder col {col} must step cleanly onto floor y={target_y}"
            );
        }
    }

    #[test]
    fn shotgun_spread_and_bullet_grazing_chip_above_and_below() {
        let mut grid = TerrainGrid {
            width: 10,
            height: 8,
            cells: vec![vec![0; 10]; 8],
            back: vec![vec![0; 10]; 8],
            ..default()
        };
        grid.cells[0].fill(1);
        grid.cells[1].fill(1);
        for row in &mut grid.cells[2..=5] {
            row[5..=8].fill(1);
        }
        let hp = TerrainHealth::from_grid(&grid);
        // Stand on top of row 1 (y = 24.0), shooting right into the dirt wall at col 5.
        let mut app = app_with_grid(grid, Vec2::new(2.0 * TILE, 24.0));
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.insert_resource(crate::terrain::PendingBlockCollapse::default());
        app.add_message::<Explosion>();
        app.add_systems(
            Update,
            (
                update_bullets.after(update_player),
                crate::terrain::update_block_collapse.after(update_bullets),
            ),
        );

        // 1. Brodell Walker (id=3) fires a 5-pellet vertical shotgun spread.
        app.insert_resource(ActiveBroDef(bro_defs::BROS[3]));
        for i in 0..4 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        let pellets = app.world_mut().query::<&Bullet>().iter(app.world()).count();
        assert!(
            pellets >= 5,
            "Brodell Walker fires a multi-pellet shotgun fan (got {pellets})"
        );

        // 2. Sustained rifle fire (Rambro) into the wall chews chunks both on
        // the aim row (row 2) AND grazes/crumbles adjacent rows (row 1 or row 3).
        app.insert_resource(ActiveBroDef(bro_defs::BROS[0]));
        for _ in 0..90 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    ..Default::default()
                },
            );
        }
        let g = app.world().resource::<TerrainGrid>();
        let hp_res = app.world().resource::<TerrainHealth>();
        assert_eq!(g.raw(5, 2), 0, "aim row dirt at (5, 2) destroyed");
        let neighbor_affected = g.raw(5, 3) == 0
            || g.raw(5, 1) == 0
            || hp_res.hp[3][5] < crate::terrain::initial_cell_hp(1)
            || hp_res.hp[1][5] < crate::terrain::initial_cell_hp(1);
        assert!(
            neighbor_affected,
            "sustained fire must also chip/crumble cells above or below the aim line"
        );
    }

    #[test]
    fn indiana_whip_windup_wall_clip_deflect_and_terrain_chip() {
        // Dirt floor on rows 0..=1, solid dirt wall at col 5 (x=80, left face x=72)
        // on rows 2..=5. Indiana stands at col 2 (x=32, y=24), 40 px from the wall.
        let mut grid = TerrainGrid {
            width: 10,
            height: 8,
            cells: vec![vec![0; 10]; 8],
            back: vec![vec![0; 10]; 8],
            ..default()
        };
        grid.cells[0].fill(1);
        grid.cells[1].fill(1);
        for row in &mut grid.cells[2..=5] {
            row[5..=8].fill(1);
        }
        let hp = TerrainHealth::from_grid(&grid);
        let init_hp = hp.hp[2][5];
        let mut app = app_with_grid(grid, Vec2::new(2.0 * TILE, 24.0));
        app.insert_resource(ActiveBroDef(bro_defs::BROS[12]));
        app.insert_resource(ActiveSpecialBuffs::default());
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.insert_resource(crate::terrain::PendingBridgeCollapse::default());
        app.insert_resource(crate::terrain::PendingBlockCollapse::default());
        app.insert_resource(CameraShake::default());
        app.add_message::<FlashStun>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.add_systems(Update, update_special_buffs.after(update_player));
        app.world_mut()
            .spawn((GunVisual, Sprite::default(), Transform::default()));

        // Let Indiana settle grounded on row 1 (y=24).
        for _ in 0..8 {
            step_app(&mut app, PlayerInput::default());
        }
        let (p_start, _) = player_full(&mut app);
        assert!(p_start.grounded);

        // Spawn an incoming enemy bullet halfway between Indiana and the wall.
        let ebullet = app
            .world_mut()
            .spawn((
                crate::doodads::EnemyBullet {
                    vel: Vec2::new(-180.0, 0.0),
                    life: 1.0,
                },
                Transform::from_xyz(56.0, 32.0, Z_BULLET),
            ))
            .id();

        // Press Fire (2 ticks to clear `GUN_ANIM_STEP` pre-warm) -> enters 8-frame 64×64 whip windup.
        for i in 0..3 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        let b_wind = app.world().resource::<ActiveSpecialBuffs>();
        assert_eq!(b_wind.whip_phase, WhipPhase::Windup);
        assert!(b_wind.whip_gun_frame >= 6);
        let gun_sprite = app
            .world_mut()
            .query_filtered::<&Sprite, With<GunVisual>>()
            .single(app.world())
            .unwrap();
        let rect = gun_sprite.rect.expect("whip windup sets 64x64 rect");
        assert!(
            (rect.height() - 64.0).abs() < 0.01 && (rect.min.y - 64.0).abs() < 0.01,
            "whip windup uses y=64..128 64x64 row from 12_gun.rgba (got {rect:?})"
        );

        // Advance through frames 7 -> 0 (0.16s = ~10 frames at 1/60s) to trigger
        // `StartWhip` (frame 2) and `UseWhip` (frame 0).
        let mut saw_whip_hitboxes = false;
        let mut max_hitbox_x = 0.0_f32;
        for _ in 0..14 {
            step_app(&mut app, PlayerInput::default());
            for (bul, tf) in app
                .world_mut()
                .query::<(&Bullet, &Transform)>()
                .iter(app.world())
            {
                if bul.def.damage == 5 {
                    saw_whip_hitboxes = true;
                    max_hitbox_x = max_hitbox_x.max(tf.translation.x);
                }
            }
        }

        let b_end = app.world().resource::<ActiveSpecialBuffs>();
        assert_eq!(b_end.whip_phase, WhipPhase::Inactive);
        assert_eq!(b_end.whip_hit_cell, Some((5, 2)));
        assert!(
            b_end.whip_hit_point.x <= 73.0,
            "whip raycast must clip at wall face x=72 (got x={})",
            b_end.whip_hit_point.x
        );
        assert!(saw_whip_hitboxes, "whip crack spawns damage=5 hitboxes");
        assert!(
            max_hitbox_x <= 73.0,
            "whip hitboxes must not pierce past the wall (max_x={max_hitbox_x})"
        );
        let hp_after = app.world().resource::<TerrainHealth>().hp[2][5];
        assert_eq!(
            hp_after,
            init_hp - 2,
            "whip crack deals exact damage=2 to struck terrain cell"
        );
        // Enemy bullet in the whip span was deflected by `update_special_buffs`
        // (despawned as an enemy bullet and replaced by a reflected friendly bullet)!
        assert!(
            app.world()
                .get::<crate::doodads::EnemyBullet>(ebullet)
                .is_none(),
            "whip crack must deflect (despawn) incoming enemy bullets along the whip span"
        );
        assert!(
            app.world_mut()
                .query::<&Bullet>()
                .iter(app.world())
                .any(|b| b.vel.x > 100.0 && b.def.damage != 5),
            "deflected enemy bullet spawns a reflected player projectile"
        );
    }

    #[test]
    fn indiana_midair_whip_grapples_ceiling_swings_and_launches_on_release() {
        // Open canyon: floor on row 0, overhead ceiling block at col 6, row 7 (x=96, y=112).
        let mut grid = TerrainGrid {
            width: 14,
            height: 10,
            cells: vec![vec![0; 14]; 10],
            back: vec![vec![0; 14]; 10],
            ..default()
        };
        grid.cells[0].fill(1);
        grid.cells[7][5..=8].fill(1);
        // Start Indiana airborne at (x=48, y=56), below and left of the ceiling ledge.
        let mut app = app_with_grid(grid, Vec2::new(48.0, 56.0));
        app.insert_resource(ActiveBroDef(bro_defs::BROS[12]));
        app.insert_resource(ActiveSpecialBuffs::default());
        app.insert_resource(CameraShake::default());
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.add_systems(Update, update_special_buffs.after(update_player));
        app.world_mut()
            .spawn((GunVisual, Sprite::default(), Transform::default()));

        // Hold Fire in mid-air -> windup reaches frame 2 -> TryAttachToBlock latches onto ceiling!
        let mut attached = false;
        for i in 0..16 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    move_x: 1.0,
                    ..Default::default()
                },
            );
            if app.world().resource::<ActiveSpecialBuffs>().whip_phase == WhipPhase::Attached {
                attached = true;
                break;
            }
        }
        assert!(
            attached,
            "mid-air Fire below overhead ceiling must latch Indiana's whip"
        );
        let (x_at_attach, y_at_attach) = {
            let (pos, _, _) = player_state(&mut app);
            (pos.x, pos.y)
        };
        let anchor_cell = app
            .world()
            .resource::<ActiveSpecialBuffs>()
            .whip_hit_cell
            .expect("attached whip tracks anchor cell");
        assert_eq!(anchor_cell.1, 7, "latched onto ceiling row 7");

        // Keep holding Fire + Right to swing across the gap for ~0.45s.
        for _ in 0..27 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    move_x: 1.0,
                    ..Default::default()
                },
            );
        }
        assert_eq!(
            app.world().resource::<ActiveSpecialBuffs>().whip_phase,
            WhipPhase::Attached
        );
        let (pos_swing, grounded_swing, _) = player_state(&mut app);
        assert!(!grounded_swing, "Indiana stays airborne while swinging");
        assert!(
            pos_swing.x > x_at_attach + 16.0,
            "pendulum swing moves Indiana horizontally across gap (from {x_at_attach} to {})",
            pos_swing.x
        );
        assert!(
            pos_swing.y > 16.0 && (pos_swing.y - y_at_attach).abs() < 80.0,
            "whip holds Indiana suspended instead of falling to floor (y={})",
            pos_swing.y
        );

        // Release Fire -> detaches with tangential launch velocity!
        step_app(&mut app, PlayerInput::default());
        assert_eq!(
            app.world().resource::<ActiveSpecialBuffs>().whip_phase,
            WhipPhase::Inactive
        );
        let (p_launch, _) = player_full(&mut app);
        assert!(
            p_launch.vel.length() > 40.0,
            "releasing Fire launches Indiana tangentially (vel={:?})",
            p_launch.vel
        );

        // Re-attach and destroy the anchor cell -> must auto-detach!
        {
            let mut b = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
            b.whip_phase = WhipPhase::Attached;
            b.whip_attach_cell = Some(anchor_cell);
            b.whip_hit_cell = Some(anchor_cell);
            b.whip_hit_point = Vec2::new(anchor_cell.0 as f32 * TILE, anchor_cell.1 as f32 * TILE);
            b.whip_range = 64.0;
        }
        app.world_mut().resource_mut::<TerrainGrid>().cells[anchor_cell.1][anchor_cell.0] = 0;
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                ..Default::default()
            },
        );
        assert_eq!(
            app.world().resource::<ActiveSpecialBuffs>().whip_phase,
            WhipPhase::Inactive,
            "destroying the anchored ceiling block must detach the whip"
        );
    }

    #[test]
    fn indiana_magnum_special_fires_instantly_without_explosion_even_while_swinging() {
        let mut app = flat_test_app();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[12]));
        app.insert_resource(ActiveSpecialBuffs::default());
        app.insert_resource(CameraShake::default());
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();

        // Put Indiana in an active grapple swing to verify `.44 Magnum` fires
        // mid-swing without freezing or detaching!
        {
            let mut b = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
            b.whip_phase = WhipPhase::Attached;
            b.whip_hit_cell = None;
            b.whip_hit_point = Vec2::new(80.0, 120.0);
            b.whip_range = 72.0;
            b.whip_angle = -0.3;
        }

        let ammo_before = player_full(&mut app).0.special_ammo;
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                special_just_pressed: true,
                ..Default::default()
            },
        );

        let (p, _) = player_full(&mut app);
        assert!(
            !p.using_special,
            "Indiana's .44 Magnum special fires immediately without entering grenade-throw state"
        );
        assert_eq!(p.special_ammo, ammo_before - 1);
        assert_eq!(p.gun_frame, 3, "revolver recoil frame set to 3");
        assert_eq!(
            app.world().resource::<ActiveSpecialBuffs>().whip_phase,
            WhipPhase::Attached,
            "shooting .44 Magnum mid-swing keeps whip attached"
        );
        let bullets: Vec<&Bullet> = app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .collect();
        assert_eq!(bullets.len(), 1);
        assert_eq!(bullets[0].def.damage, 15);
        assert_eq!(bullets[0].def.explode_range, 0.0);
        assert!(bullets[0].vel.x.abs() >= 799.0);
        assert!(bullets[0].pierce_left >= 8);
    }
}
