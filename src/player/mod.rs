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
use crate::audio::{Sfx, emit_sfx};
use crate::blows::DoodadBlow;
use crate::cutscene::CutsceneState;
use crate::extraction::{ExtractionState, FlightView};
use crate::footsteps::Tread;
use crate::hearing::Whisper;
use crate::hud::{HudAvatar, HudGrenadePip};
use crate::input::PlayerInput;
use crate::level::LevelData;
use crate::mouth_pipes::InPipe;
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::terrain::{
    OneWayPlatforms, TerrainGrid, TerrainHealth, move_on_floors, standing_on_floor,
};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};
use crate::ziplines::{Ride, Ziplines};

pub(crate) use self::movement::raycast_solid_terrain;
use self::movement::{apply_ground_friction, frame_rect};
use self::parachute::Parachute;

// Original `Rambo` prefab + `TestVanDammeAnim` constants.
const BODY_SIZE: f32 = 32.0;
pub(crate) const SPRITE_OFFSET_Y: f32 = 15.0;
#[cfg(test)]
const COLLIDER_HALF: Vec2 = Vec2::new(5.0, 9.5); // Unity BoxCollider (combat hitbox)
/// Terrain movement box: 10×14 px (< 16 px tile) matching `TestVanDammeAnim`'s
/// feet/waist terrain raycasts so the hero can walk and crawl through any
/// 1-tile-high tunnel chewed with bullets or melee.
pub(crate) const TERRAIN_HALF: Vec2 = Vec2::new(5.0, 7.0);
#[cfg(test)]
const RUN_SPEED: f32 = 110.0;
const RUN_ACCEL: f32 = 220.0; // speed * 2
const RUN_REVERSE_ACCEL: f32 = 286.0; // speed * 2.6
const GROUND_FRICTION: f32 = 25.0;
const GRAVITY: f32 = 1100.0;
const WALL_DRAG_MAX_FALL: f32 = -40.0; // ClampWallDragYI
const WALL_GRIP_MAX_RISE: f32 = 100.0; // maxWallClimbYI
const WALL_GRIP_MIN_HEIGHT: f32 = 6.0; // ConstrainToWalls: Y - groundHeight > 6
const WALL_HOLD_TIME: f32 = 0.2; // wallDragTime after a fresh grip, Up, or Jump
const WALL_FIRE_HOLD_TIME: f32 = 0.25; // wallDragTime while firing
const KNIFE_CLIMB_STAB_HEIGHT: f32 = 18.0; // knifeClimbStabHeight
const WALL_CLIMB_BOOST: f32 = 190.0; // AnimateWallClimb: yI = 190 on frame 8
const KNIFE_RESET_CLIMB: f32 = 12.0; // AnimateWallClimb hand switch threshold
const WALL_JUMP_WAIT: f32 = 0.3; // CalculateMovement: Time.time - lastJumpTime > 0.3
const GUN_ANIM_STEP: f32 = 0.0334; // TestVanDammeAnim.RunGun
const BULLET_SPEED: f32 = 400.0;
const BULLET_SPREAD: f32 = 20.0; // UseFire Random.Range(-20, 20)
const BULLET_ANIM_RATE: f32 = 0.04;
const BULLET_HALF: Vec2 = Vec2::new(3.0, 2.5);
const IDLE_FRAME_RATE: f32 = 0.0667;
const RUN_FRAME_RATE: f32 = 0.025; // runningFrameRate
const LADDER_FRAME_RATE: f32 = 0.044455; // AnimateClimbingLadder (row 0 frames)
const LADDER_UP_FRAME_RATE: f32 = 0.02; // AnimateClimbingLadder (old frames)
const LADDER_DOWN_FRAME_RATE: f32 = 0.033;
const WALL_CLIMB_FRAME_RATE: f32 = 0.033;
const WALL_CLIMB_BOOST_RATE: f32 = 0.02;
const WALL_CLIMB_HOLD_RATE: f32 = 0.0222;
const WALL_REACH_FRAME_RATE: f32 = 0.025; // AnimateWallAnticipation
const MAX_DT: f32 = 0.0334; // TestVanDammeAnim.SetDeltaTime
const SPECIAL_FRAME_RATE: f32 = 0.0334; // AnimateSpecial (new throwing frames)
// Indiana's pickaxe swing (`IndianaBrones.AnimateMelee`). It hits on frame 3,
// 0.2 s in, when `MELEE_STRIKE_AT` is left on the timer.
const MELEE_DURATION: f32 = 0.3333;
const MELEE_COOLDOWN: f32 = 0.26;
const MELEE_STRIKE_AT: f32 = 0.1333;
pub(crate) const GRENADE_HALF: Vec2 = Vec2::new(4.0, 4.0);
const GRENADE_LIFE: f32 = 1.8;

pub const Z_PLAYER: f32 = -90.0;
pub const Z_BULLET: f32 = -85.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Idle,
    Run,
    /// Running with an active dash.
    Sprint,
    Air,
    DuckIdle,
    DuckRun,
    Ladder,
    WallDrag,
    WallClimb,
}

impl Action {
    /// Strides on the ground, with or without a dash.
    pub fn is_run(self) -> bool {
        matches!(self, Self::Run | Self::Sprint)
    }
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

pub mod bros;
pub mod flex;
mod movement;
pub mod parachute;
pub mod rider;
mod specials;
#[cfg(test)]
mod tests;
mod update;
pub(crate) mod walker;
mod weapons;

pub use bros::anderbro::{AirDashDir, UsedAirDashes};
pub use bros::boondock::update_boondock_companions;
#[cfg(test)]
pub use bros::boondock::{BoondockCompanion, BoondockCompanionKind};
pub use bros::brade::BradeAfterimage;
#[cfg(test)]
pub use bros::brobocop::BrobocopTargetVisual;
pub use bros::brobocop::{BrobocopTargeting, update_brobocop_targeting};
pub use bros::brochete::update_brochete_machetes;
#[cfg(test)]
pub use bros::brochete::{MacheteAfterimage, MacheteImpaled, MacheteProjectile};
pub use bros::brodator::{PredabroSpearState, update_brodator_targeting};
#[cfg(test)]
pub use bros::broddock::CookedGrenade;
pub use bros::brodell::ChuckKickStance;
#[cfg(test)]
pub use bros::brodell::{AirstrikeBeacon, AirstrikeLaserBeam, BombardmentRocket};
#[cfg(test)]
pub use bros::brohard::FlashBangGrenade;
#[cfg(test)]
pub use bros::broheart::BroveheartSword;
pub use bros::broheart::update_broveheart_sword;
pub use bros::broinblack::NeuraliserBeam;
#[cfg(test)]
pub use bros::broinblack::NoisyCricketState;
#[cfg(test)]
pub use bros::brommando::{BrommandoRocket, DrunkRocketState};
pub use bros::broniversal::{RevivedAlly, RevivedAllyGun, update_revived_allies};
#[cfg(test)]
pub use bros::broracus::{FlameWaveCloud, FlameWaveGrenade};
#[cfg(test)]
pub use bros::demolition_bro::{DemolitionBomb, FreezeBomb};
pub use bros::desperabro::update_desperabro_band;
pub use bros::dredd::{DreddSeekingState, RemoteRocketState, TAZER};
pub use bros::electric_zap::update_electric_zaps;
#[cfg(test)]
pub use bros::flame_wall::FlameWallExplosion;
pub use bros::flame_wall::update_flame_walls;
pub use bros::ground_wave::update_ground_waves;
pub use bros::indiana::{IndianaWhipVisual, WhipPhase};
pub use bros::macbrover::{SachelPackSticky, TurkeyLure};
#[cfg(test)]
pub use bros::rambro::RambroFragGrenade;
pub use bros::rambro::{KNIFE, RambroKnifeStance, blow_gap};
pub use bros::seth_brondle::lower_hanging_body;
#[cfg(test)]
pub use bros::snake::{SnakeHoloDance, SnakeHoloGhost};
pub use bros::tank_bro_tank::update_tankbro_tank;
pub use bros::toll_broad::DragonPellet;
#[cfg(test)]
pub use bros::xebro::ChakramState;
pub use bros::{ShockWaveState, StrikeBox, StrikeHit, StrikeHits, spares_doodads};
pub use flex::{FlexPower, update_flex_teleport};
pub use rider::update_rider;
pub use specials::Grenade;
pub use specials::{
    AcidExplosion, BARREL_DAMAGE, BOMBER_BLAST, BarrelExplosion, BroSpecialKind, EnemyExplosion,
    Explosion, Flee, FreezePulse, GRENADE_FORCE, GRENADE_LIFT, GrenadeBlast, HERO_MIDDLE,
    HologramDecoy, MissileHit, NoisyExplosion, PIPE_BLAST, PanicPulse, PipeBlast, UnitBlast,
    WreckBlast, special_kind, update_barrel_explosions, update_delay_explosions, update_grenades,
    update_hologram_decoys, update_rc_cars, update_special_buffs, update_special_retriggers,
    update_teleport_fx,
};
#[cfg(test)]
pub use specials::{MolotovFire, RemoteControlCar};
pub(crate) use specials::{emit_missile_hit, emit_panic, launch_out_of_wall, warn_of_grenade};
pub use update::update_player;
pub use weapons::update_bullets;
pub(crate) use weapons::{end_shot, ring_at_wall, shot_half, spawn_primary_shot, units_of};

/// Active per-bro timed special forms/modes (`Brominator` T-800 Metal Mode +
/// minigun spin-up/recoil, `Brobocop` Auto-9 charge-up burst, `Brodator`
/// Stealth Cloak, `Ash` Chainsaw Rampage, `Anderbro` Bullet Return Zone).
#[derive(Resource, Default)]
pub struct ActiveSpecialBuffs {
    pub acrobatics: movement::Acrobatics,
    pub sprint: movement::Sprint,
    pub rider: rider::Rider,
    pub hug: crate::face_hugger::Hug,
    pub flex: flex::Flex,
    /// `attachedToZipline`.
    pub ride: Option<Ride>,
    /// `IsWithinGrass`: he ducks in the long grass or in a pool, and it is the first
    /// frame of that.
    pub lies_in_grass: bool,
    pub has_just_hid: bool,
    pub metal_timer: f32,
    pub rampage_timer: f32,
    pub rampage_tick: f32,
    /// `BroBase.pockettedSpecialAmmo` LIFO stack of supply-drop specials.
    pub pocketed_specials: Vec<crate::ammo_box::SupplyDrop>,
    /// Active pocketed special being thrown/triggered during `using_special`.
    pub using_pocketed_special: Option<crate::ammo_box::SupplyDrop>,
    /// `BroBase.performanceEnhancedTime`: Vitamins / Steroids buff (`10 s`).
    pub steroids_timer: f32,
    pub steroids_counter: f32,
    pub steroids_grunts: u32,
    /// The zones of `Anderbro`: a dead one still fades while the next one lives.
    /// A dead hero keeps them, so [`Self::clear_modes`] does too.
    pub return_zones: Vec<bros::return_zone::ReturnZone>,
    pub retriggered_this_frame: bool,
    /// `Brominator` (10) minigun wind-up timer (`miniGunFireDelay = 0.35s`).
    pub minigun_delay: f32,
    /// `Brominator` (10) ramping backward recoil multiplier (`1.0..=12.0`).
    pub minigun_pushback: f32,
    /// `Brominator` (10) barrel spin-down visual timer (`1.5s`).
    pub minigun_wind_down: f32,
    pub minigun_wind_counter: f32,
    pub minigun_wind_frame: usize,
    /// `Brominator` (10): custom Uppercut Punch (`row 8/9`) & Airborne T-800
    /// Meteor Smash (`row 10`, `Brominator.cs:372-569`).
    pub brominator_melee_active: bool,
    pub brominator_melee_smashing: bool,
    pub brominator_melee_frame: i32,
    pub brominator_melee_counter: f32,
    pub brominator_melee_row: usize,
    pub brominator_melee_hit: bool,
    pub brominator_melee_followup: bool,
    pub brominator_smash_blasted: bool,
    pub brominator_punch_alt: bool,
    /// `Brobocop` (11) Auto-9 hold-to-charge burst (`0..=2.65s` -> `4..=35` shots),
    /// targeting-system movement lock, and custom lunging cyborg punch (`Brobocop.cs`).
    pub brobocop_charging: bool,
    pub brobocop_charge_time: f32,
    pub brobocop_charge_ready: bool,
    pub brobocop_burst_left: u32,
    pub brobocop_burst_timer: f32,
    pub brobocop_burst_round: u32,
    pub brobocop_variation: f32,
    pub brobocop_fire_delay: f32,
    pub brobocop_targeting_active: bool,
    pub brobocop_melee_active: bool,
    pub brobocop_melee_air: bool,
    pub brobocop_melee_frame: i32,
    pub brobocop_melee_counter: f32,
    pub brobocop_melee_hit: bool,
    pub brobocop_melee_followup: bool,
    /// `B.A. Broracus` (2): custom Mr. T wall-smashing Dash-Punch (`BaBroracus.cs`).
    pub broracus_melee_active: bool,
    pub broracus_melee_air: bool,
    pub broracus_melee_frame: i32,
    pub broracus_melee_counter: f32,
    pub broracus_melee_hit: bool,
    pub broracus_melee_followup: bool,
    /// `Rambro` (0) & `Brommando` (1): authentic 3-stance `BroBase` combat knife
    /// (`Standing` row 0 cols 25..=31, `Dashing`/`Jumping` row 5 cols 17..=23) + throwback.
    /// Every other bro has it over a pig.
    pub rambro_knife_active: bool,
    pub rambro_knife_stance: RambroKnifeStance,
    pub rambro_knife_frame: i32,
    pub rambro_knife_counter: f32,
    pub rambro_knife_followup: bool,
    pub rambro_knife_hit: bool,
    pub rambro_knife_hit_terrain: bool,
    pub rambro_threw_grenade: bool,
    /// The back of a pig is right below the feet.
    pub is_over_pig: bool,
    /// `Brodell Walker` (3, `NorrisBro.cs`): Chuck Norris Roundhouse Kick
    /// (`row 8/9 cols 24..=31`, frame-2 hop, frame-3 dramatic pause, frame-4 `1.5×` burst).
    pub brodell_kick_active: bool,
    pub brodell_kick_stance: ChuckKickStance,
    pub brodell_kick_frame: i32,
    pub brodell_kick_counter: f32,
    pub brodell_kick_frame_rate: f32,
    pub brodell_kick_followup: bool,
    pub brodell_kick_hit: bool,
    pub brodell_kick_jumped: bool,
    pub brodell_kick_pre_vel: Vec2,
    /// `Bro Hard` (4, `PistolWhipBro.cs`): custom Pistol Whip (`row 8 cols 27..=31`).
    pub brohard_whip_active: bool,
    pub brohard_whip_stance: RambroKnifeStance,
    pub brohard_whip_frame: i32,
    pub brohard_whip_counter: f32,
    pub brohard_whip_followup: bool,
    pub brohard_whip_hit: bool,
    /// `Snake Broskin` (9, `SnakeBroskin.cs`): Hang Glider (`row 9 cols 0..=18`),
    /// Hologram decoy + flipping-off teleport + auto-save, and Spiked Bat melee (`row 9 cols 24..=31`).
    pub snake_glider_active: bool,
    pub snake_holo_active: bool,
    pub snake_holo_pos: Vec2,
    pub snake_holo_consume: bool,
    pub snake_flipping_off: bool,
    pub snake_fade_to_holo: bool,
    pub snake_fade_timer: f32,
    pub snake_bat_active: bool,
    pub snake_bat_stance: RambroKnifeStance,
    pub snake_bat_frame: i32,
    pub snake_bat_counter: f32,
    pub snake_bat_followup: bool,
    pub snake_bat_hit: bool,
    /// `Brade` (6), `Anderbro` (14), `Bronan` (17): melee bullet-deflection window (`Blade.DeflectProjectiles`).
    pub deflect_timer: f32,
    /// `Brommando` (1): anchored staggered 5-rocket `DrunkRocket` barrage (`0.1333 s`).
    pub brommando_barrage_left: u8,
    pub brommando_barrage_timer: f32,
    pub brommando_barrage_dir: f32,
    pub brommando_barrage_pos: Vec2,
    pub brommando_barrage_seq: u32,
    /// `Ash Brolliams` (13): 2-shot Boomstick burst + `0.50 s` reload,
    /// `5.5 s` Chainsaw Rampage, and custom chainsaw impale/slam melee (`AshBrolliams.cs`).
    pub ash_shots_left: u8,
    pub ash_reload_timer: f32,
    pub ash_auto_second: bool,
    pub ash_rampage_frame: usize,
    pub ash_rampage_frame_delay: f32,
    pub ash_rampage_hit_last: bool,
    pub ash_melee_active: bool,
    pub ash_melee_frame: i32,
    pub ash_melee_counter: f32,
    pub ash_melee_loops: u8,
    pub ash_melee_air: bool,
    pub ash_melee_hit_timer: f32,
    pub ash_melee_jump_struck: bool,
    /// `Anderbro` (14, `Nebro.cs`): alternating left/right kung-fu punches,
    /// the special button in the last frame, and 4-way air-dash + ground slam.
    pub anderbro_punch_index: u8,
    pub anderbro_punch_frame: i32,
    pub anderbro_punch_counter: f32,
    pub anderbro_special_held: bool,
    pub anderbro_airdash_used: UsedAirDashes,
    pub anderbro_airdash_dir: AirDashDir,
    /// Rest of the lean back before a side dash (`airDashDelay`).
    pub anderbro_airdash_delay: f32,
    pub anderbro_airdash_timer: f32,
    pub anderbro_airdash_tick: f32,
    pub anderbro_airdash_fade: f32,
    pub anderbro_stamp_timer: f32,
    /// Shared primary burst state (kept for Brobocop).
    pub burst_left: u8,
    pub burst_timer: f32,
    /// `BroHard` (4) & `Snake` (9): alternating dual-SMG muzzle toggle.
    pub dual_muzzle_alt: bool,
    /// `BroDredd` (7): true while steering his `RemoteRocket` special missile,
    /// plus `0.25 s` post-control input lock (`controllingProjectileDelay`).
    pub remote_rocket_active: bool,
    pub remote_rocket_delay: f32,
    /// `BroDredd` (7): custom hold-to-taze stun baton melee (`BroDredd.cs:81-224`).
    pub dredd_tazer_active: bool,
    pub dredd_tazer_frame: i32,
    pub dredd_tazer_counter: f32,
    pub dredd_tazer_cycles: u32,
    /// `previouslyTasedUnit` and `tasedCount`.
    pub dredd_tased: Option<(Entity, u32)>,
    pub dredd_tazer_stance: RambroKnifeStance,
    /// `meleeChosenUnit`.
    pub dredd_tazer_prey: Option<Entity>,
    pub dredd_shot_parity: u8,
    /// `Brade` (6): katana deflection energy, horizontal dash-slash, and
    /// `ThrowingKnife` custom melee (`Blade.cs`).
    pub brade_deflect_energy: f32,
    pub brade_hit_wall: bool,
    pub brade_dash_timer: f32,
    pub brade_dash_cooldown: f32,
    pub brade_dash_y: f32,
    pub brade_dash_tick: f32,
    pub brade_dash_frame: usize,
    pub brade_dash_frame_counter: f32,
    pub brade_knife_active: bool,
    pub brade_knife_frame: i32,
    pub brade_knife_counter: f32,
    pub brade_knife_thrown: bool,
    pub brade_knife_followup: bool,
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
    /// What throws the hero aside (`xIBlast`): it fades on its own, whatever
    /// direction is held.
    pub blast_x: f32,
    /// `BoondockBro` (15): dual-brother follow history, Enraged mode (`5.6 s`,
    /// `1.5×` speed, `4×` fire rate), `SwitchToLeadBro` promotion, and Father
    /// Il Duce (`BillyConnolly`) companion state.
    pub boondock_enraged_timer: f32,
    pub boondock_enrage_pos: Vec2,
    pub boondock_lead_is_murphy: bool,
    pub boondock_initial_spawned: bool,
    pub boondock_trail_alive: bool,
    pub boondock_trail_pos: Vec2,
    pub boondock_connolly_alive: bool,
    pub boondock_promote_trail: bool,
    pub boondock_history: Vec<bros::boondock::BoondockTrailSample>,
    /// `Brochete` (16): double-throw `fireCount`, steerable 8-way super-machete
    /// spray (`Brochete.AnimateSpecial4Frame`), and disembowelment melee (`meleeType = 2`).
    pub brochete_fire_count: u32,
    pub brochete_spray_active: bool,
    pub brochete_spray_left: u8,
    pub brochete_spray_angle: f32,
    pub brochete_spray_last_angle: f32,
    pub brochete_spray_frame: i32,
    pub brochete_spray_counter: f32,
    pub brochete_spray_rate: f32,
    pub brochete_spray_shot_index: i32,
    pub brochete_melee_active: bool,
    pub brochete_melee_air: bool,
    pub brochete_melee_dashing: bool,
    pub brochete_melee_frame: i32,
    pub brochete_melee_counter: f32,
    pub brochete_melee_hit: bool,
    pub brochete_melee_followup: bool,
    /// Shared `BroBase` punch melee state (`bros/punch.rs`).
    pub punch: bros::punch::PunchState,
    /// Shared `VanDammeBro` kick melee state (`bros/van_damme_kick.rs`).
    pub van_damme_kick: bros::van_damme_kick::VanDammeKickState,
    /// `Bronan` (17) primary charge, shared leap-slam, and `meleeType = 10` state.
    pub bronan: bros::bronan::BronanState,
    /// `EllenRipbro` (18) FL3 `FlameWallExplosion` special and `0.2 s` ammo delay state.
    pub ripbro: bros::ripbro::RipbroState,
    /// `TimeBro` (19) 6-round sustained burst rifle and unscaled-time boost state.
    pub time_bro: bros::time_bro::TimeBroState,
    /// `Broniversal` (20) 3-round burst, super-soldier serum, death grace, and revive state.
    pub broniversal: bros::broniversal::BroniversalState,
    /// `Broddock` (21) cookable primary grenade, overcook flip, and cluster special state.
    pub broddock: bros::broddock::BroddockState,
    /// `CherryBroling` (22) hover aim, somersault flip, and bouncing knife-kick melee state.
    pub cherry: bros::cherry::CherryState,
    /// `BroMax` (23) dragon's-breath shotgun, boomerang throw, and catch grab state.
    pub bro_max: bros::bro_max::BroMaxState,
    /// `TheBrode` (24) `BrocSnipes` directional combo, Five-Point Palm special,
    /// and `ThrowingKnife` custom melee state.
    pub the_brode: bros::the_brode::TheBrodeState,
    /// `DoubleBroSeven` (25) ammo-selected spy gadgets (Martini, Jetpack, Laser,
    /// Balaclava, TearGas), drunk idle counter, and gun recoil state.
    pub double_bro_seven: bros::double_bro_seven::DoubleBroSevenState,
    /// `Brodator` (26) charged spear, stealth radar, shoulder cannon, and self-destruct state.
    pub brodator: bros::brodator::BrodatorState,
    /// `TheBrocketeer` (27) jetpack hover, dive-bomb air dash, and ground-slam stamp state.
    pub brocketeer: bros::brocketeer::BrocketeerState,
    /// `Broheart` (28) Claymore swing, sword throw/disarmed state, and FREEDOM aura.
    pub broheart: bros::broheart::BroheartState,
    /// `Brofessional` (29) silenced pistol, Matilda wave special, stealth teleport, and stab melee state.
    pub brofessional: bros::brofessional::BrofessionalState,
    /// `Broden` (30) 4-shock branching lightning, impale dash, uppercut, and teleport state.
    pub broden: bros::broden::BrodenState,
    /// `Brolander` (31) sword swings, kill-powered Quickening, and resurrection state.
    pub brolander: bros::brolander::BrolanderState,
    /// `DirtyBrory` (32) 6-shot `.44 Magnum` cylinder, staged `1.6 s` reload, and gun frame state.
    pub dirty_brory: bros::dirty_brory::DirtyBroryState,
    /// `TankBro` (33) heavy bazooka, `meleeType = 10` smash, and pilotable tank state.
    pub tank_bro: bros::tank_bro::TankBroState,
    /// `BroLee` (34) directional combo, 15-hit Dragon Kick special chain, and 4-way air dash state.
    pub bro_lee: bros::bro_lee::BroLeeState,
    /// `Xebro` (35) sword swings, flip attack, and Chakram catch/out state.
    pub xebro: bros::xebro::XebroState,
    /// `DemolitionBro` (36) remote bomb handle, detonation latch, fire delay, gun frame, and somersault state.
    pub demolition_bro: bros::demolition_bro::DemolitionBroState,
    /// `BurtBrommer` (37) Elephant Gun delay/recoil, sniper reticle targeting/marks, and sticky satchel cooldown.
    pub burt_brommer: bros::burt_brommer::BurtBrommerState,
    /// `BrondleFly` (38) insect hover, ceiling hang, open-mouth slime spit, bloody form, and TeleFrag camera lerp.
    pub seth_brondle: bros::seth_brondle::SethBrondleState,
    /// `Broffy` (39) stake gun swing, standing/dashing knife melee, holy-water blessing, halo, and revive state.
    pub broffy: bros::broffy::BroffyState,
    /// `Desperabro` (40) alternating sawed-off shotguns, Mariachi serenade, slide roll, and knife melee state.
    pub desperabro: bros::desperabro::DesperabroState,
    /// `BroneyRoss` (41) alternating dual handguns and 3-sticky-grenade swarm state.
    pub broney_ross: bros::broney_ross::BroneyRossState,
    /// `LeeBroxmas` (42) sequential 3-knife throw and 15-knife parabolic spray state.
    pub lee_broxmas: bros::lee_broxmas::LeeBroxmasState,
    /// `BronnarJensen` (43) drivable RC explosive car, input lock, sticky launcher delay, and gun state.
    pub bronnar_jensen: bros::bronnar_jensen::BronnarJensenState,
    /// `BroCeasar` (44) minigun spin-up/recoil, leap-slam, and backward burst state.
    pub bro_caesar: bros::bro_caesar::BroCaesarState,
    /// `BroctorDeath` (45) `BrocSnipes` directional combo and impale dash state.
    pub broc_snipes: bros::broc_snipes::BrocSnipesState,
    /// `TollBroad` (46) dragon's-breath fire delay, gun recoil, and bullet clear state.
    pub toll_broad: bros::toll_broad::TollBroadState,
}

impl ActiveSpecialBuffs {
    /// Returns `true` while enemies should treat the hero as hidden/stealthed
    /// (`TestVanDammeAnim.IsInStealthMode`).
    pub fn hides_player(&self) -> bool {
        self.lies_in_grass
            || self.brodator.stealth_time > 0.0
            || self.broden.teleport_frame.is_some()
            || self.brofessional.teleport != bros::brofessional::TeleportPhase::None
            || self.double_bro_seven.balaclava_time > 0.0
    }

    /// Returns `true` while an active special form, dash, or teleport makes the
    /// hero invulnerable to enemy attacks (`TestVanDammeAnim.invulnerable`).
    pub fn is_invulnerable(&self) -> bool {
        self.metal_timer > 0.0
            || self.rampage_timer > 0.0
            || self.brade_dash_timer > 0.0
            || self.flex.invuln_timer > 0.0
            || self.broden.teleport_frame.is_some()
            || self.brofessional.teleport != bros::brofessional::TeleportPhase::None
    }

    /// Resets transient bro modes while keeping the player's earned Flex Power
    /// across live bro rescues (`PlayerInventory.flexPowers[playerNum]`).
    pub fn clear_modes_preserving_flex(&mut self) {
        let power = self.flex.power;
        self.clear_modes();
        self.flex.power = power;
        if power == Some(FlexPower::AirJump) {
            self.flex.air_jumps_left = 1;
        }
    }

    pub fn clear_modes(&mut self) {
        self.sprint = Default::default();
        self.rider = Default::default();
        self.hug = Default::default();
        self.flex = Default::default();
        self.ride = None;
        self.metal_timer = 0.0;
        self.rampage_timer = 0.0;
        self.rampage_tick = 0.0;
        self.retriggered_this_frame = false;
        self.minigun_delay = 0.0;
        self.minigun_pushback = 1.0;
        self.minigun_wind_down = 0.0;
        self.minigun_wind_counter = 0.0;
        self.minigun_wind_frame = 0;
        self.brominator_melee_active = false;
        self.brominator_melee_smashing = false;
        self.brominator_melee_frame = 0;
        self.brominator_melee_counter = 0.0;
        self.brominator_melee_row = 8;
        self.brominator_melee_hit = false;
        self.brominator_melee_followup = false;
        self.brominator_smash_blasted = false;
        self.brominator_punch_alt = false;
        self.brobocop_charging = false;
        self.brobocop_charge_time = 0.0;
        self.brobocop_charge_ready = false;
        self.brobocop_burst_left = 0;
        self.brobocop_burst_timer = 0.0;
        self.brobocop_burst_round = 1;
        self.brobocop_variation = 0.0;
        self.brobocop_fire_delay = 0.0;
        self.brobocop_targeting_active = false;
        self.brobocop_melee_active = false;
        self.brobocop_melee_air = false;
        self.brobocop_melee_frame = 0;
        self.brobocop_melee_counter = 0.0;
        self.brobocop_melee_hit = false;
        self.brobocop_melee_followup = false;
        self.broracus_melee_active = false;
        self.broracus_melee_air = false;
        self.broracus_melee_frame = 0;
        self.broracus_melee_counter = 0.0;
        self.broracus_melee_hit = false;
        self.broracus_melee_followup = false;
        self.deflect_timer = 0.0;
        self.brommando_barrage_left = 0;
        self.brommando_barrage_timer = 0.0;
        self.brommando_barrage_dir = 1.0;
        self.ash_shots_left = 2;
        self.ash_reload_timer = 0.0;
        self.ash_auto_second = false;
        self.ash_rampage_frame = 0;
        self.ash_rampage_frame_delay = 0.0;
        self.ash_rampage_hit_last = false;
        self.ash_melee_active = false;
        self.ash_melee_frame = 0;
        self.ash_melee_counter = 0.0;
        self.ash_melee_loops = 0;
        self.ash_melee_air = false;
        self.ash_melee_hit_timer = 0.0;
        self.ash_melee_jump_struck = false;
        self.anderbro_punch_index = 0;
        self.anderbro_punch_frame = 0;
        self.anderbro_punch_counter = 0.0;
        self.anderbro_special_held = false;
        self.anderbro_airdash_used = UsedAirDashes::default();
        self.anderbro_airdash_dir = AirDashDir::None;
        self.anderbro_airdash_delay = 0.0;
        self.anderbro_airdash_timer = 0.0;
        self.anderbro_airdash_tick = 0.0;
        self.anderbro_airdash_fade = 0.0;
        self.anderbro_stamp_timer = 0.0;
        self.burst_left = 0;
        self.burst_timer = 0.0;
        self.dual_muzzle_alt = false;
        self.remote_rocket_active = false;
        self.remote_rocket_delay = 0.0;
        self.dredd_tazer_active = false;
        self.dredd_tazer_frame = 0;
        self.dredd_tazer_counter = 0.0;
        self.dredd_tazer_cycles = 0;
        self.dredd_tased = None;
        self.dredd_tazer_stance = RambroKnifeStance::Standing;
        self.dredd_tazer_prey = None;
        self.dredd_shot_parity = 0;
        self.brade_deflect_energy = bros::brade::DEFLECT_MAX_ENERGY;
        self.brade_hit_wall = false;
        self.brade_dash_timer = 0.0;
        self.brade_dash_cooldown = 0.0;
        self.brade_dash_y = 0.0;
        self.brade_dash_tick = 0.0;
        self.brade_dash_frame = 0;
        self.brade_dash_frame_counter = 0.0;
        self.brade_knife_active = false;
        self.brade_knife_frame = 0;
        self.brade_knife_counter = 0.0;
        self.brade_knife_thrown = false;
        self.brade_knife_followup = false;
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
        self.blast_x = 0.0;
        self.boondock_enraged_timer = 0.0;
        self.boondock_enrage_pos = Vec2::ZERO;
        self.boondock_lead_is_murphy = false;
        self.boondock_initial_spawned = false;
        self.boondock_trail_alive = false;
        self.boondock_trail_pos = Vec2::ZERO;
        self.boondock_connolly_alive = false;
        self.boondock_promote_trail = false;
        self.boondock_history.clear();
        self.brochete_fire_count = 0;
        self.brochete_spray_active = false;
        self.brochete_spray_left = 0;
        self.brochete_spray_angle = 0.0;
        self.brochete_spray_last_angle = 0.0;
        self.brochete_spray_frame = 0;
        self.brochete_spray_counter = 0.0;
        self.brochete_spray_rate = bros::brochete::SPRAY_FRAME_RATE;
        self.brochete_spray_shot_index = -1;
        self.brochete_melee_active = false;
        self.brochete_melee_air = false;
        self.brochete_melee_dashing = false;
        self.brochete_melee_frame = 0;
        self.brochete_melee_counter = 0.0;
        self.brochete_melee_hit = false;
        self.brochete_melee_followup = false;
        self.punch = Default::default();
        self.van_damme_kick = Default::default();
        self.bronan = Default::default();
        self.ripbro = Default::default();
        self.time_bro = Default::default();
        self.broniversal = Default::default();
        self.broddock = Default::default();
        self.cherry = Default::default();
        self.bro_max = Default::default();
        self.the_brode = Default::default();
        self.double_bro_seven = Default::default();
        self.brodator = Default::default();
        self.brocketeer = Default::default();
        self.broheart = Default::default();
        self.brofessional = Default::default();
        self.broden = Default::default();
        self.brolander = Default::default();
        self.dirty_brory = Default::default();
        self.tank_bro = Default::default();
        self.bro_lee = Default::default();
        self.xebro = Default::default();
        self.demolition_bro = Default::default();
        self.burt_brommer = Default::default();
        self.seth_brondle = Default::default();
        self.broffy = Default::default();
        self.desperabro = Default::default();
        self.broney_ross = Default::default();
        self.lee_broxmas = Default::default();
        self.bronnar_jensen = Default::default();
        self.bro_caesar = Default::default();
        self.broc_snipes = Default::default();
        self.toll_broad = Default::default();
        self.pocketed_specials.clear();
        self.using_pocketed_special = None;
        self.steroids_timer = 0.0;
        self.steroids_counter = 0.0;
        self.steroids_grunts = 0;
    }
}

/// Campaign bro unlock thresholds from `HeroUnlockController.heroUnlockIntervals`
/// (`HeroUnlockController.cs:76-120`): `(freed_bros_required, bro_id)`.
pub const HERO_UNLOCK_INTERVALS: &[(u32, usize)] = &[
    (0, 0),    // Rambro
    (1, 1),    // Brommando
    (3, 2),    // B.A. Broracus
    (5, 3),    // Brodell Walker
    (8, 4),    // Bro Hard
    (11, 5),   // MacBrover
    (15, 6),   // Brade
    (20, 7),   // Bro Dredd
    (25, 8),   // Bro in Black (Brononymous)
    (31, 32),  // Dirty Brory (DirtyHarry)
    (37, 10),  // Brominator
    (46, 11),  // Brobocop
    (56, 12),  // Indiana Brones
    (65, 13),  // Ash Brolliams
    (75, 14),  // Mr. Anderbro (Nebro)
    (87, 15),  // Boondock Bros
    (99, 16),  // Brochete
    (115, 17), // Bronan the Brobarian
    (132, 18), // Ellen Ripbro
    (145, 27), // The Brocketeer
    (160, 19), // Time Bro
    (175, 20), // Broniversal Soldier
    (193, 21), // Col. James Broddock
    (222, 22), // Cherry Broling
    (249, 23), // BroMax
    (274, 24), // TheBrode
    (300, 25), // Double Bro Seven
    (326, 26), // Brodator (Predabro)
    (350, 28), // Broheart (BroveHeart)
    (374, 29), // The Brofessional
    (400, 30), // Broden
    (420, 31), // The Brolander
    (440, 9),  // Snake Broskin
    (460, 33), // Tank Bro
    (480, 34), // BroLee
    (500, 40), // Desperabro
    (520, 35), // Xebro
    (540, 36), // Demolition Bro
    (560, 39), // Broffy
    (580, 38), // Seth Brondle (BrondleFly)
    (600, 37), // Burt Brommer (BroGummer)
];

/// Campaign bro progression matching `PlayerProgress` + `HeroUnlockController` +
/// `HeroController.GetHeroType` (`HeroUnlockController.cs`, `HeroController.cs:1626-1748`).
///
/// Rescuing caged bros increments `freed_bros` and unlocks new bros at
/// `HERO_UNLOCK_INTERVALS` thresholds into `yet_to_be_played` (playing their
/// `BroIntroRoot` cutscene on first rescue swap). Death respawn selects strictly
/// from already-unlocked bros (`ignoreYetToBeSeenHeroes = true`) and never
/// reveals locked bros or triggers intro cutscenes. `Tab` (`cycle_bro`) stays an
/// unrestricted 48-bro debug switcher.
#[derive(Resource, Debug, Clone)]
pub struct BroUnlocks {
    pub freed_bros: u32,
    pub unlocked: Vec<usize>,
    pub yet_to_be_played: Vec<usize>,
    pub recently_chosen: Vec<usize>,
    /// Bros permanently lost during the current Ironbro run.
    pub dead_ironbros: Vec<usize>,
    rng: u32,
}

impl Default for BroUnlocks {
    fn default() -> Self {
        Self::new_with_starting(0)
    }
}

impl BroUnlocks {
    /// Initializes campaign progression with Rambro (`0`) plus an optional
    /// user-chosen starting bro (`BF_BRO` / Main Menu selector).
    pub fn new_with_starting(start_id: usize) -> Self {
        let mut s = Self {
            freed_bros: 0,
            unlocked: vec![0],
            yet_to_be_played: Vec::new(),
            recently_chosen: vec![start_id],
            dead_ironbros: Vec::new(),
            rng: 0xB40F_04CE,
        };
        s.ensure_unlocked(start_id);
        s
    }

    /// Reconstructs progression from a persisted disk save while ensuring
    /// Rambro (`0`) and `start_id` remain unlocked.
    pub fn from_save(
        freed_bros: u32,
        mut unlocked: Vec<usize>,
        yet_to_be_played: Vec<usize>,
        start_id: usize,
    ) -> Self {
        if !unlocked.contains(&0) {
            unlocked.insert(0, 0);
        }
        let mut s = Self {
            freed_bros,
            unlocked,
            yet_to_be_played,
            recently_chosen: vec![start_id],
            dead_ironbros: Vec::new(),
            rng: 0xB40F_04CE,
        };
        s.ensure_unlocked(start_id);
        s
    }

    pub fn reset_ironbro(&mut self) {
        self.dead_ironbros.clear();
    }

    pub fn mark_ironbro_dead(&mut self, id: usize) {
        if !self.dead_ironbros.contains(&id) {
            self.dead_ironbros.push(id);
        }
    }

    pub fn has_alive_ironbro(&self) -> bool {
        self.unlocked
            .iter()
            .any(|id| !self.dead_ironbros.contains(id))
    }

    /// Returns `(next_bro_id, prev_threshold, next_threshold, rescues_left)`
    /// matching `UnlockDisplay.cs` progress bar calculation, or `None` once
    /// every campaign interval has been unlocked.
    pub fn next_unlock_progress(&self) -> Option<(usize, u32, u32, u32)> {
        let mut prev = 0u32;
        for &(threshold, id) in HERO_UNLOCK_INTERVALS {
            if self.freed_bros < threshold {
                let left = threshold.saturating_sub(self.freed_bros);
                return Some((id, prev, threshold, left));
            }
            prev = threshold;
        }
        None
    }

    /// Ensures `id` is in the unlocked pool (`Player.SpawnHero`, `Player.cs:695`).
    pub fn ensure_unlocked(&mut self, id: usize) {
        if !self.unlocked.contains(&id) {
            self.unlocked.push(id);
        }
    }

    /// Records a cage rescue (`HeroUnlockController.FreeBro` +
    /// `CheckFreedBrosUnlocks(announce: true)`).
    pub fn free_bro(&mut self) {
        self.freed_bros = self.freed_bros.saturating_add(1);
        for &(threshold, id) in HERO_UNLOCK_INTERVALS {
            if self.freed_bros >= threshold
                && !self.unlocked.contains(&id)
                && !self.yet_to_be_played.contains(&id)
            {
                self.yet_to_be_played.push(id);
            }
        }
    }

    /// Selects the next bro (`HeroController.GetHeroType` + `Player.SpawnHero`).
    ///
    /// - `swapping_bro = true` (cage rescue): prioritizes newly unlocked bros in
    ///   `yet_to_be_played`, moving the chosen bro into `unlocked` and returning
    ///   `play_intro = true`.
    /// - `swapping_bro = false` (death respawn / mission restart): ignores
    ///   `yet_to_be_played`, picks strictly from `unlocked` while avoiding
    ///   repeats via `recently_chosen`, and returns `play_intro = false`.
    #[cfg(test)]
    pub fn select_next_bro(&mut self, current_id: usize, swapping_bro: bool) -> (BroDef, bool) {
        self.select_next_bro_for_mode(current_id, swapping_bro, false)
    }

    /// Selects the next bro with optional `ironbro` permadeath filtering.
    pub fn select_next_bro_for_mode(
        &mut self,
        current_id: usize,
        swapping_bro: bool,
        ironbro: bool,
    ) -> (BroDef, bool) {
        if swapping_bro
            && let Some(pos) = self
                .yet_to_be_played
                .iter()
                .position(|&id| id != current_id)
                .or_else(|| (!self.yet_to_be_played.is_empty()).then_some(0))
        {
            let id = self.yet_to_be_played.remove(pos);
            self.dead_ironbros.retain(|&d| d != id);
            self.ensure_unlocked(id);
            self.record_chosen(id);
            let def = *bro_defs::by_id(id).unwrap_or(&bro_defs::BROS[0]);
            return (def, true);
        }
        // In Ironbro mode, rescuing a bro revives one fallen comrade if no
        // brand-new bro was unlocked on this cage.
        if swapping_bro && ironbro && !self.dead_ironbros.is_empty() {
            let revived = self.dead_ironbros.remove(0);
            self.ensure_unlocked(revived);
            self.record_chosen(revived);
            let def = *bro_defs::by_id(revived).unwrap_or(&bro_defs::BROS[0]);
            return (def, false);
        }

        let mut candidates: Vec<usize> = self
            .unlocked
            .iter()
            .copied()
            .filter(|id| !self.yet_to_be_played.contains(id))
            .filter(|id| !ironbro || !self.dead_ironbros.contains(id))
            .collect();
        if candidates.is_empty() {
            candidates.push(current_id);
        }
        // `HeroController.GetHeroType` (`HeroController.cs:1702-1725`):
        // single-player count = 1, avoid repeating the active bro when >1 unlocked.
        if candidates.len() > 1 {
            candidates.retain(|&id| id != current_id);
        }
        if candidates.len() > self.recently_chosen.len() {
            candidates.retain(|id| !self.recently_chosen.contains(id));
        } else {
            let mut idx = self.recently_chosen.len();
            while candidates.len() > 1 && idx > 1 {
                idx -= 1;
                let recent = self.recently_chosen[idx];
                candidates.retain(|&id| id != recent);
            }
        }
        if candidates.is_empty() {
            candidates.push(current_id);
        }
        let chosen = if candidates.len() == 1 {
            candidates[0]
        } else {
            self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let pick = ((self.rng >> 16) as usize) % candidates.len();
            candidates[pick]
        };
        self.record_chosen(chosen);
        let def = *bro_defs::by_id(chosen).unwrap_or(&bro_defs::BROS[0]);
        (def, false)
    }

    /// Mirrors `HeroController.AddHeroToAlreadyChosenHeroes` (`HeroController.cs:1730-1748`).
    fn record_chosen(&mut self, id: usize) {
        let count = self.unlocked.len();
        if count > 2 {
            let num = (count - 1) as f32;
            if !self.recently_chosen.is_empty()
                && (self.recently_chosen.len() + 1) as f32 >= num * 0.8
            {
                self.recently_chosen.remove(0);
            }
        } else if !self.recently_chosen.is_empty() {
            self.recently_chosen.remove(0);
        }
        self.recently_chosen.push(id);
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

/// `TestVanDammeAnim.Start`: how long a new bro is invulnerable, s.
pub const START_SAFE: f32 = 2.0;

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

/// `TestVanDammeAnim.immuneToOutOfBounds` (`SetImmuneToOutOfBounds`):
/// prevents bottom-of-level pit death during scripted abyss transitions.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct ImmuneToOutOfBounds;

/// `TestVanDammeAnim.stunTime` (`ExecuteFunction("Stun")`): briefly halts
/// the hero and suppresses input until the timer expires.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct PlayerStun(pub f32);

/// Marker on the player entity while the HeroTransport intro has not released
/// the bro yet (hidden, frozen, camera stays at start position).
#[derive(Component)]
pub struct PlayerIntro {
    pub pending: bool,
}

/// Melee cooldown of every bro and the swing of Indiana's pickaxe.
#[derive(Component, Default)]
pub struct PlayerMelee {
    pub timer: f32,
    pub cooldown: f32,
    pub struck: bool,
    /// The pickaxe is stuck in the wall in front (`wallHasHitForward`).
    pub in_wall: bool,
}

/// `Player1Bubble`, a `ReactionBubble` with frames.
#[derive(Component)]
pub struct PlayerBubble {
    pub frame: usize,
    pub counter: f32,
    /// Seconds since the last input (`idleTime`).
    pub idle: f32,
    /// How long the avatar flashes (`FlashAvatar`).
    pub flash: f32,
}

impl Default for PlayerBubble {
    fn default() -> Self {
        Self {
            frame: Self::GONE,
            counter: 0.0,
            idle: 0.0,
            flash: 0.0,
        }
    }
}

impl PlayerBubble {
    /// `animatedRestFrame` and `animatedFinishFrame`.
    const REST: usize = 11;
    const GONE: usize = 17;

    /// `TestVanDammeAnim.ShowStartBubble`.
    pub fn show(&mut self) {
        self.frame = 0;
        self.counter = 0.0;
        self.flash = if self.idle > 3.0 { 2.5 } else { 1.0 };
    }

    /// `ReactionBubble.GoAway`.
    pub fn leave(&mut self) {
        if self.frame <= Self::REST {
            self.frame = Self::REST + 1;
            self.counter = 0.0;
        }
    }

    fn picture(&self) -> Rect {
        Rect::from_center_size(
            Vec2::new((self.frame as f32 + 0.5) * BODY_SIZE, BODY_SIZE * 0.5),
            Vec2::splat(BODY_SIZE),
        )
    }
}

#[derive(Component, Clone)]
#[require(Parachute)]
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

#[derive(Component, Clone)]
pub struct Bullet {
    pub vel: Vec2,
    pub life: f32,
    pub anim_time: f32,
    pub def: bro_defs::ProjectileDef,
    pub pierce_left: i32,
    pub hit_cooldown: f32,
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

/// Starting special ammo on spawn or bro switch.
/// Brolander (`id = 31`, `TheBrolander.prefab`: `originalSpecialAmmo = 0`)
/// begins empty and gains 1 charge per 5 kills (`TheBrolander.cs:557-573`).
pub fn starting_ammo(def: &BroDef) -> u8 {
    if def.id == 31 {
        0
    } else {
        def.special_ammo.max(1)
    }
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
                fire_counter: 0.07,
                special_ammo: starting_ammo(bro),
                ..Player::standing(spawn)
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
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                ..default()
            },
            // SpriteSM vertices span local y 0..32 (origin at bottom).
            Transform::from_xyz(1.0, 16.0, 1.0),
            Visibility::Hidden,
            PlayerBubble::default(),
        ));
    });
    body
}

#[derive(SystemParam)]
pub struct PlayerFeedback<'w> {
    pub cutscene: Option<Res<'w, CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub extraction: Option<Res<'w, ExtractionState>>,
    pub supply: Option<Res<'w, crate::ammo_box::SupplySprites>>,
    pub time_slow: Option<ResMut<'w, TimeSlow>>,
    pub buffs: Option<ResMut<'w, ActiveSpecialBuffs>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub treads: Option<ResMut<'w, Messages<Tread>>>,
    pub whispers: Option<ResMut<'w, Messages<Whisper>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
    pub booms: Option<ResMut<'w, Messages<Explosion>>>,
    pub wrecks: Option<ResMut<'w, Messages<WreckBlast>>>,
    pub panics: Option<ResMut<'w, Messages<PanicPulse>>>,
    pub missile_hits: Option<ResMut<'w, Messages<MissileHit>>>,
    pub doodad_blows: Option<ResMut<'w, Messages<DoodadBlow>>>,
    pub terrain_hp: Option<ResMut<'w, TerrainHealth>>,
    pub dirty: Option<ResMut<'w, crate::terrain::TerrainDirty>>,
    pub platforms: Option<Res<'w, OneWayPlatforms>>,
    pub shake: Option<ResMut<'w, crate::vfx::CameraShake>>,
    pub strikes: Option<ResMut<'w, StrikeHits>>,
    pub ziplines: Option<Res<'w, Ziplines>>,
}

/// Shared system parameter bundle for dedicated per-bro entity update systems.
#[allow(dead_code)]
#[derive(SystemParam)]
pub struct BroEntityEnv<'w> {
    pub active_bro: Option<Res<'w, ActiveBroDef>>,
    pub sprites: Option<Res<'w, PlayerSprites>>,
    pub vfx_sprites: Option<Res<'w, crate::vfx::VfxSprites>>,
    pub input: Option<Res<'w, PlayerInput>>,
    pub fb: PlayerFeedback<'w>,
}

#[allow(dead_code)]
impl BroEntityEnv<'_> {
    pub fn paused(&self) -> bool {
        self.fb.cutscene.as_deref().is_some_and(|c| c.active)
            || self.fb.fail.as_deref().is_some_and(|f| f.active)
    }

    pub fn owner_is(&self, id: usize) -> bool {
        self.active_bro.as_deref().is_some_and(|a| a.0.id == id)
    }
}

/// Handles the death delay, lives--, HUD update, checkpoint respawn and first-
/// appearance cutscene/roster switch for the respawned bro.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_player_life(
    time: Res<Time>,
    (grid, platforms): (Option<Res<TerrainGrid>>, Option<Res<OneWayPlatforms>>),
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut lives: ResMut<PlayerLives>,
    hud: Res<HudSprites>,
    mut pending: ResMut<PendingBroSwitch>,
    active: Option<Res<ActiveBroDef>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut unlocks: Option<ResMut<BroUnlocks>>,
    settings: Option<Res<crate::save::GameSettings>>,
    mut fail: ResMut<crate::flow::MissionFail>,
    extraction: Option<Res<ExtractionState>>,
    impaled: Query<(), (With<Player>, With<crate::spikes::Impaled>)>,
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
                &mut Parachute,
            ),
            Without<GunVisual>,
        >,
        Query<(&mut Transform, &mut Visibility), With<GunVisual>>,
    )>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let on_spikes = !impaled.is_empty();
    let (dead, hit_applied, grounded, feet_y) = {
        let mut pq = set.p2();
        let Ok((mut life, player, tf, ..)) = pq.single_mut() else {
            return;
        };
        if life.invuln > 0.0 {
            life.invuln = (life.invuln - dt).max(0.0);
        }
        (
            life.dead,
            life.hit_applied,
            player.grounded || on_spikes,
            tf.translation.y - SPRITE_OFFSET_Y,
        )
    };
    if !dead {
        return;
    }
    // Nothing shields him from the abyss.
    if !hit_applied
        && feet_y >= -TILE * 3.0
        && let Some(b) = buffs.as_deref_mut()
        && let Ok((mut life, ..)) = set.p2().single_mut()
        && b.hug.shields(&mut life)
    {
        return;
    }
    if !hit_applied
        && feet_y >= -TILE * 3.0
        && let Ok((mut life, _, _, _, _, mut chute)) = set.p2().single_mut()
        && chute.shields(&mut life)
    {
        return;
    }
    // `SnakeBroskin.Damage`: lethal hit while a HologramDecoy is active cancels
    // death and automatically teleports Snake to his Hologram!
    if !hit_applied
        && active.as_deref().is_some_and(|a| a.0.id == 9)
        && let Some(b) = buffs.as_deref_mut()
        && b.snake_holo_active
        && !b.snake_fade_to_holo
    {
        if let Ok((mut life, mut player, ..)) = set.p2().single_mut() {
            life.dead = false;
            life.hit_applied = false;
            life.invuln = life.invuln.max(bros::snake::TELEPORT_FADE_TIME + 0.15);
            player.vel = Vec2::ZERO;
        }
        b.snake_glider_active = false;
        b.snake_flipping_off = false;
        b.snake_fade_to_holo = true;
        b.snake_fade_timer = bros::snake::TELEPORT_FADE_TIME;
        return;
    }
    // `BoondockBro.ReduceLives` -> `SwitchToLeadBro`: if Lead Bro takes lethal
    // damage (not out-of-bounds) while Trailing Bro is alive, Trailing Bro takes
    // over seamlessly (zero lives spent!) and enters ENRAGED MODE (`5.6 s`, `4×`
    // fire rate, `1.5×` speed).
    if !hit_applied
        && active.as_deref().is_some_and(|a| a.0.id == 15)
        && let Some(b) = buffs.as_deref_mut()
        && b.boondock_trail_alive
    {
        let mut old_pos = Vec2::ZERO;
        let mut oob = false;
        if let Ok((_, _, tf, ..)) = set.p2().single_mut() {
            old_pos = tf.translation.truncate();
            oob = old_pos.y < -32.0;
        }
        if !oob {
            let promote_pos = b.boondock_trail_pos;
            emit_sfx(&mut sfx, Sfx::Hurt);
            emit_vfx(
                &mut vfx,
                VfxEvent::BloodBurst {
                    pos: old_pos,
                    count: 10,
                    big: true,
                },
            );
            if let Ok((mut life, mut player, mut tf, ..)) = set.p2().single_mut() {
                life.dead = false;
                life.hit_applied = false;
                player.vel = Vec2::ZERO;
                tf.translation.x = promote_pos.x;
                tf.translation.y = promote_pos.y + SPRITE_OFFSET_Y;
                bros::boondock::trigger_enraged(b, promote_pos, Some(&mut life));
            }
            b.boondock_lead_is_murphy = !b.boondock_lead_is_murphy;
            b.boondock_trail_alive = false;
            b.boondock_promote_trail = true;
            return;
        }
    }
    // Falling into a bottomless chasm (`feet_y < -TILE * 3.0`) always kills
    // the hero and deducts a life rather than letting slam/resurrection hooks
    // cancel death.
    if !hit_applied
        && feet_y >= -TILE * 3.0
        && let Some(a) = active.as_deref()
        && let Some(b) = buffs.as_deref_mut()
        && let Ok((mut life, mut player, _, mut body, ..)) = set.p2().single_mut()
        && bros::intercept_death(a.0.id, b, &mut life, &mut player, dt)
    {
        if life.dead {
            body.rect = Some(frame_rect(if grounded { 5 } else { 4 }, 0));
            for (_, mut gv) in &mut set.p3() {
                *gv = Visibility::Hidden;
            }
        }
        return;
    }
    if !hit_applied {
        // `PlayerHasDiedRPC` -> `Player.RemoveLife`: the life is spent at the
        // moment of death, HUD shows LIVES N and the skull avatar, and the
        // body switches to the original death frame (col 4 falling / col 5
        // grounded; `AnimateDeath`).
        lives.0 = lives.0.saturating_sub(1);
        if settings.as_deref().is_some_and(|s| s.mode.is_ironbro())
            && let Some(a) = active.as_deref()
            && let Some(u) = unlocks.as_deref_mut()
        {
            u.mark_ironbro_dead(a.0.id);
            if !u.has_alive_ironbro() {
                lives.0 = 0;
            }
        }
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
            if let Ok((mut life, _player, tf, mut body, vis, _)) = pq.single_mut() {
                life.hit_applied = true;
                body.rect = Some(frame_rect(if grounded { 5 } else { 4 }, 0));
                // A hero who has melted does not bleed.
                if *vis != Visibility::Hidden {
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
        }
        for (_, mut gv) in &mut set.p3() {
            *gv = Visibility::Hidden;
        }
    }
    let timer = {
        let mut pq = set.p2();
        let Ok((mut life, mut player, mut tf, mut body, ..)) = pq.single_mut() else {
            return;
        };
        // Let a corpse fall if airborne OR if the floor beneath it was destroyed.
        if let Some(grid) = grid.as_deref().filter(|_| !on_spikes) {
            let floors = platforms.as_deref().map_or(&[][..], |all| &all.0);
            let pos = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if player.grounded && !standing_on_floor(grid, floors, pos, TERRAIN_HALF.x) {
                player.grounded = false;
                body.rect = Some(frame_rect(4, 0));
            }
            if !player.grounded {
                player.vel.x = apply_ground_friction(player.vel.x, dt);
                player.vel.y = (player.vel.y - GRAVITY * dt).max(-400.0);
                let step = player.vel * dt;
                let (moved, _, hit_y) = move_on_floors(grid, floors, pos, TERRAIN_HALF, step);
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + SPRITE_OFFSET_Y;
                if (hit_y && player.vel.y < 0.0)
                    || standing_on_floor(grid, floors, moved, TERRAIN_HALF.x)
                {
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
        if !fail.active && !extraction.is_some_and(|end| end.is_over()) {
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
        if let Ok((mut life, mut player, mut tf, mut body, mut vis, mut chute)) = pq.single_mut() {
            life.dead = false;
            life.timer = 0.0;
            life.invuln = START_SAFE;
            life.hit_applied = false;
            reset_to_spawn(&mut player, &mut tf);
            chute.call();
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
    let ironbro = settings.as_deref().is_some_and(|s| s.mode.is_ironbro());
    // `Player.RespawnBro(swappingBro: false)` (`Player.cs:483-489`):
    // respawn strictly from already-unlocked bros; never unlock or play an intro.
    let next = if let Some(u) = unlocks.as_deref_mut() {
        u.select_next_bro_for_mode(current.id, false, ironbro).0
    } else {
        current
    };
    // He is at his place already.
    pending.0 = Some(next);
    pending.1 = false;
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
    mut commands: Commands,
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
                Option<&mut Visibility>,
                Option<&mut PlayerLife>,
            ),
            Without<GunVisual>,
        >,
        Query<(&mut Transform, &mut Sprite, Option<&mut Visibility>), With<GunVisual>>,
        Query<&mut Sprite, With<HudAvatar>>,
        Query<(&HudGrenadePip, &mut Sprite, &mut Visibility)>,
    )>,
    mut bubbles: Query<&mut PlayerBubble>,
) {
    if pending.0.is_none() {
        return;
    }
    if set
        .p0()
        .iter()
        .any(|(_, _, _, intro, ..)| intro.is_some_and(|i| i.pending))
    {
        return;
    }
    let Some(def) = pending.0.take() else {
        return;
    };
    let at_spawn = std::mem::take(&mut pending.1);
    active.0 = def;
    if let Some(b) = buffs.as_deref_mut() {
        bros::burt_brommer::despawn_markers(&mut commands, &mut b.burt_brommer);
        if at_spawn {
            b.clear_modes();
        } else {
            b.clear_modes_preserving_flex();
        }
    }
    let root = local_assets_dir();
    *sprites = PlayerSprites::load(&root, &mut images, &def);
    hud.refresh(&root, &mut images, &def);
    let mut synced_pos = None;
    let ammo = starting_ammo(&def);
    {
        let mut player_q = set.p0();
        if let Ok((mut player, mut tf, mut body, _, vis, life)) = player_q.single_mut() {
            if at_spawn {
                reset_to_spawn(&mut player, &mut tf);
            } else {
                reset_state(&mut player);
            }
            if let Some(mut life) = life {
                life.invuln = life.invuln.max(START_SAFE);
            }
            player.special_ammo = ammo;
            body.image = sprites.body.clone();
            body.rect = Some(frame_rect(0, 0));
            body.color = Color::WHITE;
            if let Some(mut v) = vis {
                *v = Visibility::Inherited;
            }
            synced_pos = Some(tf.translation.truncate());
        }
    }
    {
        let mut gun_q = set.p1();
        if let Ok((mut gtf, mut gun, gvis)) = gun_q.single_mut() {
            gun.image = sprites.gun.clone();
            gun.rect = Some(frame_rect(0, 0));
            gun.custom_size = Some(Vec2::splat(BODY_SIZE));
            gun.color = Color::WHITE;
            if let Some(mut gv) = gvis {
                *gv = Visibility::Inherited;
            }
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
    for mut bubble in &mut bubbles {
        *bubble = PlayerBubble::default();
        bubble.show();
    }
}

/// `ReactionBubble.Update` of `Player1Bubble`, and the `idleTime` of its hero.
pub fn update_player_bubble(
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    input: Res<PlayerInput>,
    lives: Query<&PlayerLife>,
    mut was_dead: Local<bool>,
    mut bubbles: Query<(&mut PlayerBubble, &mut Sprite, &mut Visibility)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    const FRAME: f32 = 0.0334;
    const REST_TIME: f32 = 4.0;
    const LONELY: f32 = 10.0;
    let t = time.delta_secs().min(0.033);
    let dead = lives.single().is_ok_and(|life| life.dead);
    let next_hero = std::mem::replace(&mut *was_dead, dead) && !dead;
    let busy = input.move_x != 0.0
        || input.move_y != 0.0
        || input.jump_held
        || input.fire_held
        || input.special_held
        || input.melee_held;
    for (mut bubble, mut look, mut vis) in &mut bubbles {
        bubble.flash -= t;
        bubble.idle = if dead || busy { 0.0 } else { bubble.idle + t };
        let gone = bubble.frame >= PlayerBubble::GONE;
        if dead {
            bubble.leave();
        } else if next_hero || (gone && bubble.idle >= LONELY) {
            bubble.show();
        }
        if bubble.frame < PlayerBubble::GONE {
            bubble.counter += t;
            if bubble.counter > FRAME {
                bubble.counter -= FRAME;
                bubble.frame += 1;
                if bubble.frame == PlayerBubble::REST {
                    bubble.counter -= REST_TIME;
                }
            }
        }
        if bubble.frame < PlayerBubble::GONE {
            look.rect = Some(bubble.picture());
            vis.set_if_neq(Visibility::Inherited);
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

/// `ClampPosition` of a camera that follows a helicopter, and the speed of `PanUpward`.
const FLIGHT_VIEW: Vec2 = Vec2::new(8000.0, 10000.0);
const RISING_VIEW: f32 = 60.0;

/// Camera follow matching the original view bounds (`SortOfFollow` subset):
/// horizontal lead/clamp at the 454-unit width and vertical clamp within the
/// level height so the camera never shows empty void beyond map edges. The zoom
/// scales the camera entity, which keeps its children (HUD, cards) as they are.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn follow_camera(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    triggers: Option<Res<crate::triggers::TriggerRuntime>>,
    extraction: Option<Res<ExtractionState>>,
    mut shake: Option<ResMut<CameraShake>>,
    active_bro: Option<Res<ActiveBroDef>>,
    buffs: Option<Res<ActiveSpecialBuffs>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    player_q: Query<
        (&Transform, Option<&PlayerIntro>, &Parachute, Has<InPipe>),
        (
            With<Player>,
            Without<ParallaxCamera>,
            Without<RemoteRocketState>,
        ),
    >,
    remote_q: Query<
        &Transform,
        (
            With<RemoteRocketState>,
            Without<ParallaxCamera>,
            Without<Player>,
        ),
    >,
    mut cam_q: Query<&mut Transform, With<ParallaxCamera>>,
    mut followed: Local<Vec2>,
) {
    let Ok(mut cam) = cam_q.single_mut() else {
        return;
    };
    let zoom = triggers.as_deref().map_or(1.0, |tr| tr.view.size);
    cam.scale = Vec3::new(zoom, zoom, 1.0);
    // Optional static camera override for visual parity captures: BF_CAM="x,y".
    if let Ok(spec) = std::env::var("BF_CAM")
        && let Some((x, y)) = spec.split_once(',')
        && let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>())
    {
        cam.translation.x = x;
        cam.translation.y = y;
        return;
    }
    let Ok((player_tf, intro, chute, is_in_pipe)) = player_q.single() else {
        return;
    };
    if intro.is_some_and(|i| i.pending) && !is_in_pipe {
        return;
    }
    let aspect = windows
        .single()
        .map(|w| w.width() / w.height().max(1.0))
        .unwrap_or(16.0 / 9.0);
    let half_width = VIEW_HALF_WIDTH * zoom;
    let half_height = half_width / aspect.max(0.1);
    let world = grid.world_size();
    // Original HeroController.GetGetFollowPosition + SortOfFollow.LateUpdate:
    // followPos tracks active RemoteRocket (`AddTemporaryPlayerTarget: true`),
    // scripted `CameraMove` triggers, or otherwise the hero's feet position.
    let scripted = triggers.as_deref().and_then(|tr| tr.camera_target());
    let boss = triggers.as_deref().and_then(|tr| tr.boss_view);
    let wreck = extraction.as_deref().and_then(|end| end.wreck);
    let flight = extraction.as_deref().and_then(|end| end.view);
    let carried = match flight {
        Some(FlightView::Follows(at)) => Some(at),
        _ => None,
    };
    let feet = scripted
        .or(boss)
        .or(wreck)
        .or(carried)
        .or_else(|| remote_q.iter().next().map(|tf| tf.translation.truncate()))
        .unwrap_or_else(|| {
            let mut raw = player_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            raw.y = chute.view(raw.y);
            if active_bro.as_deref().is_some_and(|a| a.0.id == 38)
                && let Some(b) = buffs.as_deref()
            {
                bros::seth_brondle::camera_follow_pos(b, raw)
            } else {
                raw
            }
        });
    let min_x = grid.left_edge() + half_width;
    // `GameModeController.IsHelicopterVictory`.
    let (max_x, max_y) = if carried.is_some() {
        FLIGHT_VIEW.into()
    } else {
        (
            (world.x - half_width).max(min_x),
            (world.y - half_height).max(half_height),
        )
    };
    let target = Vec2::new(feet.x.clamp(min_x, max_x), feet.y.clamp(half_height, max_y));
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let prev_shake = shake
        .as_deref()
        .map(|s| s.last_offset)
        .unwrap_or(Vec2::ZERO);
    // `SortOfFollow.LateUpdate`: a script moves the camera directly, the hero
    // drags it, and after a script it glides back within a second.
    let way_back = triggers.as_deref().and_then(|tr| tr.view.way_back());
    if way_back.is_none() {
        *followed = cam.translation.truncate() - prev_shake;
    }
    *followed = if flight == Some(FlightView::Rises) {
        *followed + Vec2::Y * RISING_VIEW * dt
    } else if scripted.is_some() {
        target
    } else if boss.is_some() {
        followed.lerp(target, dt * 0.5)
    } else if wreck.is_some() {
        followed.lerp(target, dt * 7.0)
    } else {
        followed.lerp(target, (dt * 10.0).min(1.0))
    };
    let lock_x = triggers.as_deref().and_then(|tr| tr.view.lock_x);
    if let (Some(x), None, None) = (lock_x, scripted, boss) {
        followed.x = x.clamp(min_x, max_x);
    }
    let lock_y = triggers.as_deref().and_then(|tr| tr.view.lock_y);
    if let (Some(y), None, None) = (lock_y, scripted, boss) {
        followed.y = y.clamp(half_height, max_y);
    }
    let next_base = way_back.map_or(*followed, |(from, done)| from.lerp(*followed, done));
    let next_shake = shake
        .as_deref_mut()
        .map(|s| s.step(dt))
        .unwrap_or(Vec2::ZERO);
    cam.translation.x = next_base.x + next_shake.x;
    cam.translation.y = next_base.y + next_shake.y;
}
