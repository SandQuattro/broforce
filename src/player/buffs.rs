//! Per-bro active special buff state (`ActiveSpecialBuffs`) and mode cleanup helpers.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::coop::PlayerSlot;
use crate::ziplines::Ride;

use super::{
    AirDashDir, ChuckKickStance, FlexPower, RambroKnifeStance, UsedAirDashes, WhipPhase, bros,
    flex, movement, rider,
};

/// Active per-bro timed special forms/modes (`Brominator` T-800 Metal Mode +
/// minigun spin-up/recoil, `Brobocop` Auto-9 charge-up burst, `Brodator`
/// Stealth Cloak, `Ash` Chainsaw Rampage, `Anderbro` Bullet Return Zone).
#[derive(Resource, Default)]
pub struct ActiveSpecialBuffs {
    /// Whose they are: what he sends out belongs to this player.
    pub slot: PlayerSlot,
    pub acrobatics: movement::Acrobatics,
    pub sprint: movement::Sprint,
    pub rider: rider::Rider,
    pub hug: crate::face_hugger::Hug,
    pub flex: flex::Flex,
    /// `TestVanDammeAnim.highFiveBoostTime`: `3.7 s` from High-Five (`1.4×`
    /// during slow-mo) or `5.0 s` from Broheart's FREEDOM (`1.2×`).
    pub high_five_boost_time: f32,
    /// Brief cooldown so holding Flex after a High-Five does not retrigger.
    pub high_five_cooldown: f32,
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

    /// No enemy can hurt him, for he is invulnerable or sits in his tank.
    pub fn is_out_of_reach(&self) -> bool {
        self.is_invulnerable() || self.tank_bro.piloting.is_some()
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
        self.high_five_boost_time = 0.0;
        self.high_five_cooldown = 0.0;
    }
}

/// The state of every hero, for those who only look at it.
#[derive(SystemParam)]
pub struct HeroBuffs<'w> {
    p1: Option<Res<'w, ActiveSpecialBuffs>>,
    coop: Option<Res<'w, CoopBuffs>>,
}

impl HeroBuffs<'_> {
    pub fn all(&self) -> impl Iterator<Item = &ActiveSpecialBuffs> {
        let coop = self.coop.as_deref().map_or(&[][..], |coop| &coop.slots);
        self.p1.as_deref().into_iter().chain(coop)
    }

    pub fn of(&self, slot: PlayerSlot) -> Option<&ActiveSpecialBuffs> {
        self.all().find(|buffs| buffs.slot == slot)
    }

    /// Whether this holds for the hero of the player.
    pub fn is(&self, slot: PlayerSlot, what: impl FnOnce(&ActiveSpecialBuffs) -> bool) -> bool {
        self.of(slot).is_some_and(what)
    }
}

/// Per-slot [`ActiveSpecialBuffs`] storage for co-op players `P2..=P4`
/// (slots `1..MAX_LOCAL_PLAYERS`). Slot `0` (`P1`) stays in the primary
/// [`ActiveSpecialBuffs`] resource so single-player code and tests work unchanged.
#[derive(Resource)]
pub struct CoopBuffs {
    pub slots: [ActiveSpecialBuffs; crate::coop::MAX_LOCAL_PLAYERS - 1],
}

impl Default for CoopBuffs {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(Self::fresh),
        }
    }
}

impl CoopBuffs {
    fn fresh(index: usize) -> ActiveSpecialBuffs {
        ActiveSpecialBuffs {
            slot: PlayerSlot(index as u8 + 1),
            ..default()
        }
    }

    /// Returns the `ActiveSpecialBuffs` belonging to `slot` (`0..4`).
    pub fn get<'a>(
        slot: u8,
        p1: &'a ActiveSpecialBuffs,
        coop: Option<&'a Self>,
    ) -> &'a ActiveSpecialBuffs {
        if slot == 0 {
            p1
        } else {
            coop.and_then(|c| c.slots.get(slot as usize - 1))
                .unwrap_or(p1)
        }
    }

    /// Mutable access to the `ActiveSpecialBuffs` belonging to `slot` (`0..4`).
    pub fn get_mut<'a>(
        slot: u8,
        p1: &'a mut ActiveSpecialBuffs,
        coop: Option<&'a mut Self>,
    ) -> &'a mut ActiveSpecialBuffs {
        if slot == 0 {
            p1
        } else if let Some(entry) = coop.and_then(|c| c.slots.get_mut(slot as usize - 1)) {
            entry
        } else {
            p1
        }
    }

    /// Swaps `p1` with `self.slots[slot - 1]` when `slot >= 1`. Calling this
    /// before and after processing slot `slot` lets every per-bro module
    /// operate transparently on that player's own [`ActiveSpecialBuffs`].
    pub fn swap_with(slot: u8, p1: &mut ActiveSpecialBuffs, coop: &mut Self) {
        if let Some(entry) = (slot > 0)
            .then(|| slot as usize - 1)
            .and_then(|i| coop.slots.get_mut(i))
        {
            std::mem::swap(p1, entry);
        }
    }

    /// Resets slot `1..4` to a clean default state (on drop-out or fresh join).
    pub fn clear_slot(&mut self, slot: u8) {
        if let Some(index) = (slot as usize).checked_sub(1)
            && let Some(entry) = self.slots.get_mut(index)
        {
            *entry = Self::fresh(index);
        }
    }

    /// `HeroController.BoostHeroes(time)` (`HeroController.cs:2142`): grants
    /// the High-Five / Broheart FREEDOM boost timer to every local player slot.
    pub fn boost_all_high_five(p1: &mut ActiveSpecialBuffs, coop: Option<&mut Self>, secs: f32) {
        p1.high_five_boost_time = p1.high_five_boost_time.max(secs);
        if let Some(c) = coop {
            for slot in &mut c.slots {
                slot.high_five_boost_time = slot.high_five_boost_time.max(secs);
            }
        }
    }

    /// `HeroController.TimeBroBoostHeroes(time)` (`HeroController.cs:2153`):
    /// grants Time Bro's unscaled-time boost to every local player slot so
    /// co-op teammates also move at full speed during slow-mo.
    pub fn boost_all_time_bro(p1: &mut ActiveSpecialBuffs, coop: Option<&mut Self>, secs: f32) {
        p1.time_bro.boost_time = p1.time_bro.boost_time.max(secs);
        if let Some(c) = coop {
            for slot in &mut c.slots {
                slot.time_bro.boost_time = slot.time_bro.boost_time.max(secs);
            }
        }
    }
}
