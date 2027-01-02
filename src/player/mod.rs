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

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef};
#[cfg(test)]
use crate::assets::local_assets_dir;
use crate::audio::{Sfx, Voices, emit_sfx, emit_voice, next_sound};
use crate::blows::DoodadBlow;
use crate::coop::{Bros, Inputs, PlayerSlot, all_slots, slot_of};
use crate::cutscene::CutsceneState;
use crate::extraction::ExtractionState;
use crate::footsteps::Tread;
use crate::hearing::Whisper;
#[cfg(test)]
use crate::hud::{HudAvatar, HudGrenadePip};
use crate::input::PlayerInput;
use crate::level::LevelData;
use crate::parallax::ParallaxCamera;
#[cfg(test)]
use crate::parallax::TILE;
use crate::terrain::{OneWayPlatforms, TerrainGrid, TerrainHealth};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};
use crate::ziplines::Ziplines;

use self::movement::apply_ground_friction;
pub(crate) use self::movement::raycast_solid_terrain;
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
mod buffs;
mod camera;
pub mod flex;
mod lifecycle;
mod movement;
pub mod parachute;
pub mod rider;
mod specials;
#[cfg(test)]
mod tests;
mod unlocks;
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
pub use buffs::{ActiveSpecialBuffs, CoopBuffs, HeroBuffs};
pub use camera::{follow_camera, update_player_bubble};
pub use flex::{FlexPower, update_flex_teleport};
pub use lifecycle::{
    apply_bro_switch, cycle_bro, next_bro_def, spawn_player, spawn_player_for_slot,
    update_player_life,
};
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
pub use unlocks::BroUnlocks;
pub use update::update_player;
pub use weapons::update_bullets;
pub(crate) use weapons::{end_shot, ring_at_wall, shot_half, spawn_primary_shot, units_of};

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

#[derive(SystemParam)]
pub struct PlayerFeedback<'w> {
    pub cutscene: Option<Res<'w, CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub extraction: Option<Res<'w, ExtractionState>>,
    pub supply: Option<Res<'w, crate::ammo_box::SupplySprites>>,
    pub time_slow: Option<ResMut<'w, TimeSlow>>,
    pub buffs: Option<ResMut<'w, ActiveSpecialBuffs>>,
    pub coop_buffs: Option<ResMut<'w, CoopBuffs>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub voices: Option<ResMut<'w, Voices>>,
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
/// While [`BroEntityEnv::for_each_player`] runs a step, its getters without a
/// slot give what belongs to the player of that step.
#[derive(SystemParam)]
pub struct BroEntityEnv<'w> {
    pub bros: Bros<'w>,
    pub inputs: Inputs<'w>,
    pub vfx_sprites: Option<Res<'w, crate::vfx::VfxSprites>>,
    pub fb: PlayerFeedback<'w>,
}

impl PlayerFeedback<'_> {
    /// The player whose hero acts at the moment.
    pub fn slot(&self) -> PlayerSlot {
        self.buffs.as_deref().map_or(PlayerSlot::P1, |b| b.slot)
    }

    /// Those of all players.
    pub fn all_buffs(&self) -> impl Iterator<Item = &ActiveSpecialBuffs> {
        let coop = self
            .coop_buffs
            .as_deref()
            .map_or(&[][..], |coop| &coop.slots);
        self.buffs.as_deref().into_iter().chain(coop)
    }

    /// Returns the [`ActiveSpecialBuffs`] belonging to player `slot` (`0..4`).
    pub fn buffs_for(&self, slot: u8) -> Option<&ActiveSpecialBuffs> {
        let p1 = self.buffs.as_deref()?;
        Some(CoopBuffs::get(slot, p1, self.coop_buffs.as_deref()))
    }

    /// Mutable [`ActiveSpecialBuffs`] belonging to player `slot` (`0..4`).
    pub fn buffs_for_mut(&mut self, slot: u8) -> Option<&mut ActiveSpecialBuffs> {
        let p1 = self.buffs.as_deref_mut()?;
        Some(CoopBuffs::get_mut(slot, p1, self.coop_buffs.as_deref_mut()))
    }

    /// The hero of this player acts: until [`Self::end_turn`] `buffs` are his, and the
    /// sounds take his clips. Gives the id of his first sound.
    pub fn begin_turn(&mut self, hero: PlayerSlot) -> usize {
        self.swap_slot_buffs(hero.0);
        self.sfx.as_deref().map_or(0, next_sound)
    }

    pub fn end_turn(&mut self, hero: PlayerSlot, first_sound: usize) {
        self.swap_slot_buffs(hero.0);
        if let (Some(sounds), Some(voices)) = (self.sfx.as_deref(), self.voices.as_deref_mut()) {
            voices.claim(sounds, first_sound, hero);
        }
    }

    /// A sound of this player's hero outside his turn.
    pub fn emit_voice(&mut self, hero: PlayerSlot, sfx: Sfx) {
        emit_voice(&mut self.sfx, &mut self.voices, hero, sfx);
    }

    /// Swaps `self.buffs` with `self.coop_buffs.slots[slot - 1]` for `slot >= 1`.
    fn swap_slot_buffs(&mut self, slot: u8) {
        if slot > 0
            && let (Some(p1), Some(coop)) =
                (self.buffs.as_deref_mut(), self.coop_buffs.as_deref_mut())
        {
            CoopBuffs::swap_with(slot, p1, coop);
        }
    }
}

impl BroEntityEnv<'_> {
    pub fn paused(&self) -> bool {
        self.fb.cutscene.as_deref().is_some_and(|c| c.active)
            || self.fb.fail.as_deref().is_some_and(|f| f.active)
    }

    /// Runs `step` for one player after the other. Meanwhile `fb.buffs` are his.
    pub fn for_each_player(&mut self, mut step: impl FnMut(&mut Self)) {
        for slot in all_slots() {
            let first_sound = self.fb.begin_turn(slot);
            if self.slot() == slot {
                step(self);
            }
            self.fb.end_turn(slot, first_sound);
        }
    }

    pub fn slot(&self) -> PlayerSlot {
        self.fb.slot()
    }

    pub fn def(&self) -> Option<BroDef> {
        self.bros.def(self.slot())
    }

    pub fn sprites(&self) -> Option<&PlayerSprites> {
        self.bros.sprites(self.slot())
    }

    pub fn input(&self) -> PlayerInput {
        self.inputs.of(self.slot())
    }

    pub fn plays(&self, id: usize) -> bool {
        self.bros.plays(self.slot(), id)
    }
}
