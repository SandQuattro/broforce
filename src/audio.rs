//! Original Broforce audio playback: per-bro `SoundHolder` + `SoundHolderVoice`
//! multi-variant SFX banks, `SoundHolderAnnouncer` voiceovers for all 48 bros
//! and mission events, pitch variation, debounce, and dynamic background music
//! (`music_menu`, `music_action`, `music_boss`, `victory`).

use std::time::Duration;

use bevy::audio::{
    AudioPlayer, AudioSink, AudioSinkPlayback, AudioSource, PlaybackSettings, Volume,
};
use bevy::prelude::*;

use crate::assets::bro_audio::{self, ALL_CLIPS, BRO_AUDIO};
use crate::beefy_satan::Satan;
use crate::bone_worm::VOMIT_TIME;
use crate::doodads::PureEvil;
use crate::enemies::Terrorcopter;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::menu::GameScreen;
use crate::parallax::ParallaxCamera;
use crate::player::{ActiveBroDef, Explosion, Player, SPRITE_OFFSET_Y};
use crate::save::GameSettings;
use crate::triggers::LevelCue;
use crate::vfx::next_unit;

/// Gameplay sound effect and announcer events dispatched across systems.
#[allow(dead_code)]
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Sfx {
    Rifle = 0,
    Shotgun,
    Rocket,
    NoisyCricket,
    MinigunWindup,
    MinigunWinddown,
    BrobocopCharge,
    BrobocopChargeReady,
    TargetBeep,
    TargetLock,
    Whip,
    Magnum,
    Chainsaw,
    Reload,
    SwordSlash,
    Electric,
    Cannon,
    Sniper,
    Jetpack,
    Flame,
    Melee,
    Jump,
    Hurt,
    Explosion,
    TileBreakDirt,
    TileBreakStone,
    TileBreakWood,
    MookAlert,
    MookDeath,
    GibSplat,
    SatanLaugh,
    SatanDeath,
    Checkpoint,
    /// `BF_Checkpoint_Platform`.
    SuperCheckpoint,
    MookDoorBlast,
    /// `PlayYeahSound` at a checkpoint.
    Cheer,
    Rescue,
    // Per-bro SoundHolder / SoundHolderVoice events
    BroPrimary,
    BroSpecial,
    BroSpecial2,
    BroDash,
    BroThrow,
    BroDefend,
    BroEffort,
    BroFlex,
    BroMiss,
    // World variations
    GrenadeBounce,
    MookPanic,
    SkinlessGrab,
    SkinlessMurmur,
    BodyFall,
    CageLand,
    CageBurst,
    ChainJangle,
    ChainSnap,
    Impale,
    WireCut,
    WireLand,
    UndeadAlert,
    UndeadPanic,
    UndeadDeath,
    UndeadWake,
    UndeadRise,
    DogAlert,
    DogPanic,
    DogDeath,
    DogLeap,
    DogMunch,
    DogHowl,
    HellDogAlert,
    HellDogPanic,
    HellDogDeath,
    HellDogJump,
    HellDogMunch,
    HellDogBirth,
    HellDogSpit,
    BomberCharge,
    BomberLeap,
    BomberDizzy,
    /// The baton of Dredd (`alternateMeleeHitSound`), and whom its plasma strikes.
    Tazer,
    Zapped,
    /// The grenade with the tear gas, a cell full of it, and whoever chokes on it.
    TearGasBurst,
    TearGas,
    Choke,
    MookDizzy,
    UndeadDizzy,
    BigGuyDizzy,
    HellBruteDizzy,
    BoomerDizzy,
    HellDogDizzy,
    LostSoulDizzy,
    WarlockDizzy,
    BomberDeath,
    WarlockAlert,
    WarlockPanic,
    WarlockDeath,
    WarlockSpell,
    PortalOpen,
    PortalClose,
    PortalThrow,
    ExitPortalSpawn,
    ExitPortalOpen,
    ExitPortalZap,
    EnterPortalZap,
    EnterPortalClose,
    BoomerAlert,
    BoomerPanic,
    BoomerDeath,
    BoomerVomit,
    HellBruteAlert,
    HellBrutePanic,
    HellBruteDeath,
    LostSoulAlert,
    LostSoulPanic,
    LostSoulDeath,
    LostSoulHit,
    LostSoulCharge,
    WormRise,
    WormGreet,
    WormPanic,
    WormDeath,
    WormSpit,
    WormVomit,
    WormVomitRoar,
    WormCrack,
    FlameWormScream,
    VomitSplat,
    MaggotSquish,
    SlimeHit,
    SlimeSizzle,
    Melt,
    SawCut,
    SawLooseCut,
    /// `Helicopter.hitEffect`.
    RotorCut,
    SawDetach,
    SawBounce,
    SawGrind,
    SawBreak,
    TruckStop,
    ArtilleryFire,
    ArtilleryUnfold,
    TankTurn,
    TankSettle,
    HeroTruckStop,
    DoorOpen,
    DoorClose,
    DoorBreak,
    ScaffoldBreak,
    /// `SoundHolder Metal Doodad`.
    MetalBreak,
    SlabShake,
    SlabHit,
    SandbagLand,
    SandBreak,
    TrashBreak,
    GrassHit,
    GrassStep,
    BushHit,
    BushDeath,
    SkullBreak,
    PotBreak,
    BottleBreak,
    BikeHoot,
    CarLand,
    DrillStop,
    DrillThrow,
    BalloonTear,
    BeehiveBurst,
    CrushWallHit,
    CrushWallGrind,
    TurretRise,
    TurretStop,
    TurretShot,
    TurretBreak,
    VillagerShot,
    VillagerUpgradedShot,
    VillagerDeath,
    DenizenUpgradedShot,
    VillagerPromoted,
    VillagerUsed,
    VillagerArmed,
    AmmoLaunch,
    AmmoBounce,
    AmmoTaken,
    Behead,
    NeckSquirt,
    GullSquawk,
    GullFlap,
    SatanShot,
    SatanChant,
    SatanChantEnd,
    SatanJump,
    SatanLand,
    SatanArm,
    SatanDizzy,
    SatanGreet,
    SatanStomp,
    FireSatanShot,
    FireSatanDeath,
    FireSatanJump,
    FireSatanLand,
    FireSatanGreet,
    FireSatanLaugh,
    BassDrop,
    DolfSiege,
    DolfLaugh,
    DolfGreet,
    DolfThrow,
    DolfJump,
    DolfLand,
    DolfRise,
    DolfHit,
    DolfDeath,
    DolfDash,
    FieldHit,
    FieldDeath,
    EggPulse,
    EggWarn,
    EggOpen,
    EggDrip,
    EggDeath,
    CageHit,
    FleshBreak,
    FleshGrow,
    FleshGrown,
    BoneShoots,
    BoneRetreats,
    BoneArmed,
    BoneBreaks,
    MouthEnter,
    MouthExit,
    MouthBreak,
    PipeSuck,
    MookConfused,
    MookLaugh,
    HuggerConfused,
    UndeadConfused,
    BigGuyConfused,
    GrenadierConfused,
    WarlockConfused,
    BoomerConfused,
    HellBruteConfused,
    DogConfused,
    HellDogConfused,
    MookMocks,
    SuicideMocks,
    UndeadMocks,
    BigGuyMocks,
    GrenadierMocks,
    GrenadierThrow,
    /// `deathSounds` of the grenades of the grenadier.
    GrenadeBlast,
    HellDogMocks,
    SuicideScream,
    SkinlessScream,
    SkinlessAlert,
    SkinlessConfused,
    DogBite,
    HellDogBite,
    MelterConfused,
    XenoConfused,
    BruteConfused,
    HuggerAlert,
    HuggerPanic,
    HuggerWindup,
    HuggerLeap,
    HuggerGrab,
    HuggerDrop,
    HuggerDeath,
    MuffledScream,
    ChestBurst,
    MelterAlert,
    MelterPanic,
    MelterCurl,
    MelterRoll,
    MelterThump,
    MelterHit,
    MelterDrop,
    MelterDeath,
    XenoAlert,
    XenoPanic,
    XenoBite,
    XenoHit,
    XenoDeath,
    PigPanic,
    PigDeath,
    PigSquash,
    ScoutCry,
    Siren,
    AlarmSwitch,
    ElevatorStart,
    ElevatorStop,
    VillagerPanic,
    // Signature per-bro special SFX
    Neuraliser,
    HoloActivate,
    HoloTeleport,
    MariachiJingle,
    GuitarMelee,
    HolyWaterSmash,
    BroffyResuscitate,
    AirFreeze,
    ChakramRicochet,
    ChakramCatch,
    LaserBeam,
    TankCannon,
    TeleportZap,
    FocusBreath,
    DashChargeUp,
    WhipSwing,
    WhipTip,
    WhipTipSoft,
    WhipGrapple,
    /// The tank of Tank Bro gets ready to leap, leaps, and comes down hard or softly.
    TankWindup,
    TankLiftoff,
    TankLand,
    TankTouch,
    // SoundHolderAnnouncer voiceovers
    AnnouncerBroforce,
    AnnouncerChooseBro,
    AnnouncerMissionFailed,
    AnnouncerMissionFailedDesperate,
    AnnouncerCelebration,
    AnnouncerEncouragement,
    AnnouncerSatanLaugh,
    AnnouncerBro,
    /// `BF_Cinematic_HeartOfTheHive_HeartBeat_Faster` (`BossSlugHeart.heartbeat`).
    HeartBeat,
}

const BASE_SFX_COUNT: usize = 34;
/// The last one is the last of [`Sfx`].
const SFX_COUNT: usize = Sfx::HeartBeat as usize + 1;

/// Helper so gameplay systems can emit SFX without failing in minimal headless
/// tests that do not register `Messages<Sfx>`.
pub fn emit_sfx(out: &mut Option<ResMut<Messages<Sfx>>>, sfx: Sfx) {
    if let Some(msgs) = out.as_deref_mut() {
        msgs.write(sfx);
    }
}

/// Maps a bro's primary projectile class to its matching original weapon clip.
pub fn weapon_sfx(projectile_class: &str, bro_id: usize) -> Sfx {
    match bro_id {
        3 | 13 | 23 | 40 | 46 => return Sfx::Shotgun,
        12 => return Sfx::Whip,
        21 | 33 | 43 => return Sfx::Cannon,
        24 | 28 | 31 | 35 | 45 => return Sfx::SwordSlash,
        30 => return Sfx::Electric,
        32 => return Sfx::Magnum,
        34 | 38 | 39 | 42 => return Sfx::Melee,
        37 => return Sfx::Sniper,
        _ => {}
    }
    if projectile_class == "FlameShotgunProjectile" {
        return Sfx::Shotgun;
    }
    match projectile_class {
        "NoisyCricket" => Sfx::NoisyCricket,
        "Rocket"
        | "RocketTankbro"
        | "SachelPack"
        | "DemolitionBroBomb"
        | "GrenadeStickyPrimary" => Sfx::Rocket,
        "FlameBullet" => Sfx::Flame,
        "BulletShockWave" => Sfx::SwordSlash,
        "None" => Sfx::Melee,
        _ => Sfx::Rifle,
    }
}

#[derive(Resource, Clone)]
pub struct SoundBank {
    pub sfx: [Handle<AudioSource>; BASE_SFX_COUNT],
    pub bank: Vec<Handle<AudioSource>>,
    pub music_menu: Handle<AudioSource>,
    pub music_action: Handle<AudioSource>,
    pub music_boss: Handle<AudioSource>,
    pub music_satan: Handle<AudioSource>,
    pub music_satan_chant: Handle<AudioSource>,
    pub music_hell_pulse: Handle<AudioSource>,
    pub music_hell_chase: Handle<AudioSource>,
    pub music_mech_pulse: Handle<AudioSource>,
    pub music_soldier_pulse: Handle<AudioSource>,
    pub music_alien: Handle<AudioSource>,
    pub music_alien_creepy: Handle<AudioSource>,
    pub music_alien_pulse: Handle<AudioSource>,
    pub music_alien_boss: Handle<AudioSource>,
    pub music_swiss_army_pulse: Handle<AudioSource>,
    pub music_forest_boss: Handle<AudioSource>,
    pub music_star_spangled: Handle<AudioSource>,
    pub music_war_pulse: Handle<AudioSource>,
    pub music_desert: Handle<AudioSource>,
    pub music_muscle_temple_pulse: Handle<AudioSource>,
    pub music_desert_boss: Handle<AudioSource>,
    pub heart_beat: Handle<AudioSource>,
    pub music_victory: Handle<AudioSource>,
    pub music_flight: Handle<AudioSource>,
    pub flight_engine: Handle<AudioSource>,
}

impl SoundBank {
    pub fn load(asset_server: &AssetServer) -> Self {
        let clip = |name: &str| asset_server.load(format!("local/audio/{name}.wav"));
        let bank = ALL_CLIPS
            .iter()
            .map(|&rel| asset_server.load(rel))
            .collect();
        Self {
            sfx: [
                clip("rifle"),
                clip("shotgun"),
                clip("rocket"),
                clip("noisy_cricket"),
                clip("minigun_windup"),
                clip("minigun_winddown"),
                clip("brobocop_charge"),
                clip("brobocop_charge_ready"),
                clip("target_beep"),
                clip("target_lock"),
                clip("whip"),
                clip("magnum"),
                clip("chainsaw"),
                clip("reload"),
                clip("sword_slash"),
                clip("electric"),
                clip("cannon"),
                clip("sniper"),
                clip("jetpack"),
                clip("flame"),
                clip("melee"),
                clip("jump"),
                clip("hurt"),
                clip("explosion"),
                clip("tile_break_dirt"),
                clip("tile_break_stone"),
                clip("tile_break_wood"),
                clip("alert"),
                clip("mook_death"),
                clip("gib_splat"),
                clip("satan_laugh"),
                clip("satan_death"),
                clip("checkpoint"),
                clip("rescue"),
            ],
            bank,
            music_menu: clip("music_menu"),
            music_action: clip("music_action"),
            music_boss: clip("music_boss"),
            music_satan: clip("music_satan"),
            music_satan_chant: clip("music_satan_chant"),
            music_hell_pulse: clip("music_hell_pulse"),
            music_hell_chase: clip("music_hell_chase"),
            music_mech_pulse: clip("music_mech_pulse"),
            music_soldier_pulse: clip("music_soldier_pulse"),
            music_alien: clip("music_alien"),
            music_alien_creepy: clip("music_alien_creepy"),
            music_alien_pulse: clip("music_alien_pulse"),
            music_alien_boss: clip("music_alien_boss"),
            music_swiss_army_pulse: clip("music_swiss_army_pulse"),
            music_forest_boss: clip("music_forest_boss"),
            music_star_spangled: clip("music_star_spangled"),
            music_war_pulse: clip("music_war_pulse"),
            music_desert: clip("music_desert"),
            music_muscle_temple_pulse: clip("music_muscle_temple_pulse"),
            music_desert_boss: clip("music_desert_boss"),
            heart_beat: clip("heart_beat"),
            music_victory: clip("victory"),
            music_flight: clip("music_flight"),
            flight_engine: clip("flight_engine"),
        }
    }

    /// Picks a deterministic-random clip handle for `bro_id`'s announcer bark
    /// (used by both `BroIntroRoot` cutscenes and rescue announcements).
    pub fn announcer_clip_for_bro(&self, bro_id: usize, seed: u32) -> Option<Handle<AudioSource>> {
        let def = BRO_AUDIO.get(bro_id)?;
        if def.announcer.is_empty() {
            return None;
        }
        let idx = def.announcer[(seed as usize) % def.announcer.len()] as usize;
        self.bank.get(idx).cloned()
    }
}

fn is_announcer(sfx: Sfx) -> bool {
    matches!(
        sfx,
        Sfx::AnnouncerBroforce
            | Sfx::AnnouncerChooseBro
            | Sfx::AnnouncerMissionFailed
            | Sfx::AnnouncerMissionFailedDesperate
            | Sfx::AnnouncerCelebration
            | Sfx::AnnouncerEncouragement
            | Sfx::AnnouncerSatanLaugh
            | Sfx::AnnouncerBro
    )
}

/// Resolves the multi-variant `ALL_CLIPS` slice for an `Sfx` event given the
/// currently active bro (`0..48`), or empty to fall back to the legacy base clip.
pub(crate) fn variant_slice(sfx: Sfx, bro_id: usize) -> &'static [u16] {
    let bro = BRO_AUDIO.get(bro_id).unwrap_or(&BRO_AUDIO[0]);
    let use_bro_attack = bro_id != 2 && bro_id != 12 && !bro.attack.is_empty();
    match sfx {
        Sfx::BroPrimary => bro.attack,
        Sfx::Shotgun
        | Sfx::Rocket
        | Sfx::NoisyCricket
        | Sfx::Magnum
        | Sfx::SwordSlash
        | Sfx::Electric
        | Sfx::Cannon
        | Sfx::Sniper
            if use_bro_attack =>
        {
            bro.attack
        }
        Sfx::BroSpecial => bro.special,
        Sfx::BroSpecial2 => bro.special2,
        Sfx::BroDash => bro.dash,
        Sfx::BroThrow => bro.throw,
        Sfx::BroDefend => bro.defend,
        Sfx::BroEffort => bro.effort,
        Sfx::BroFlex => bro.flex,
        Sfx::BroMiss => bro.miss,
        Sfx::Melee => bro.melee,
        Sfx::Hurt => bro.death,
        Sfx::Rescue | Sfx::Cheer => bro.yeah,
        Sfx::SuperCheckpoint => bro_audio::WORLD_SUPER_CHECKPOINT,
        Sfx::MookDoorBlast => bro_audio::WORLD_MOOK_DOOR_BLAST,
        Sfx::Explosion => bro_audio::WORLD_EXPLOSION,
        Sfx::MookDeath => bro_audio::WORLD_MOOK_DEATH,
        Sfx::MookAlert => bro_audio::WORLD_MOOK_ALERT,
        Sfx::GibSplat => bro_audio::WORLD_GIB_SPLAT,
        Sfx::TileBreakDirt => bro_audio::WORLD_DIRT_BREAK,
        Sfx::TileBreakWood => bro_audio::WORLD_WOOD_BREAK,
        Sfx::TileBreakStone => bro_audio::WORLD_STONE_BREAK,
        Sfx::SatanLaugh => bro_audio::WORLD_SATAN_LAUGH,
        Sfx::SatanDeath => bro_audio::WORLD_SATAN_DEATH,
        Sfx::GrenadeBounce => bro_audio::WORLD_GRENADE_BOUNCE,
        Sfx::MookPanic => bro_audio::WORLD_MOOK_PANIC,
        Sfx::SkinlessGrab => bro_audio::WORLD_SKINLESS_GRAB,
        Sfx::SkinlessMurmur => bro_audio::WORLD_SKINLESS_MURMUR,
        Sfx::BodyFall => bro_audio::WORLD_BODY_FALL,
        Sfx::CageLand => bro_audio::WORLD_CAGE_LAND,
        Sfx::CageBurst => bro_audio::WORLD_CAGE_BURST,
        Sfx::ChainJangle => bro_audio::WORLD_CHAIN_JANGLE,
        Sfx::ChainSnap => bro_audio::WORLD_CHAIN_SNAP,
        Sfx::Impale => bro_audio::WORLD_IMPALE,
        Sfx::WireCut => bro_audio::WORLD_WIRE_CUT,
        Sfx::WireLand => bro_audio::WORLD_WIRE_LAND,
        Sfx::UndeadAlert => bro_audio::WORLD_UNDEAD_ALERT,
        Sfx::UndeadPanic => bro_audio::WORLD_UNDEAD_PANIC,
        Sfx::UndeadDeath => bro_audio::WORLD_UNDEAD_DEATH,
        Sfx::UndeadWake => bro_audio::WORLD_UNDEAD_WAKE,
        Sfx::UndeadRise => bro_audio::WORLD_UNDEAD_RISE,
        Sfx::DogAlert => bro_audio::WORLD_DOG_ALERT,
        Sfx::DogPanic => bro_audio::WORLD_DOG_PANIC,
        Sfx::DogDeath => bro_audio::WORLD_DOG_DEATH,
        Sfx::DogLeap => bro_audio::WORLD_DOG_LEAP,
        Sfx::DogMunch => bro_audio::WORLD_DOG_MUNCH,
        Sfx::DogHowl => bro_audio::WORLD_DOG_HOWL,
        Sfx::HellDogAlert => bro_audio::WORLD_HELL_DOG_ALERT,
        Sfx::HellDogPanic => bro_audio::WORLD_HELL_DOG_PANIC,
        Sfx::HellDogDeath => bro_audio::WORLD_HELL_DOG_DEATH,
        Sfx::HellDogJump => bro_audio::WORLD_HELL_DOG_JUMP,
        Sfx::HellDogMunch => bro_audio::WORLD_HELL_DOG_MUNCH,
        Sfx::HellDogBirth => bro_audio::WORLD_HELL_DOG_BIRTH,
        Sfx::HellDogSpit => bro_audio::WORLD_HELL_DOG_SPIT,
        Sfx::BomberCharge => bro_audio::WORLD_BOMBER_CHARGE,
        Sfx::BomberLeap => bro_audio::WORLD_BOMBER_LEAP,
        Sfx::BomberDizzy | Sfx::UndeadDizzy => bro_audio::WORLD_BOMBER_DIZZY,
        Sfx::Tazer => bro_audio::WORLD_TAZER,
        Sfx::Zapped => bro_audio::WORLD_ZAPPED,
        Sfx::TearGas => bro_audio::WORLD_TEAR_GAS,
        Sfx::Choke => bro_audio::WORLD_CHOKE,
        Sfx::MookDizzy => bro_audio::WORLD_MOOK_DIZZY,
        Sfx::BigGuyDizzy => bro_audio::WORLD_BIG_GUY_DIZZY,
        Sfx::HellBruteDizzy => bro_audio::WORLD_HELL_BRUTE_DIZZY,
        Sfx::BoomerDizzy => bro_audio::WORLD_BOOMER_DIZZY,
        Sfx::HellDogDizzy => bro_audio::WORLD_HELL_DOG_DIZZY,
        Sfx::LostSoulDizzy => bro_audio::WORLD_LOST_SOUL_DIZZY,
        Sfx::WarlockDizzy => bro_audio::WORLD_WARLOCK_DIZZY,
        Sfx::BomberDeath => bro_audio::WORLD_BOMBER_DEATH,
        Sfx::WarlockAlert => bro_audio::WORLD_WARLOCK_ALERT,
        Sfx::WarlockPanic => bro_audio::WORLD_WARLOCK_PANIC,
        Sfx::WarlockDeath => bro_audio::WORLD_WARLOCK_DEATH,
        Sfx::WarlockSpell => bro_audio::WORLD_WARLOCK_SPELL,
        Sfx::PortalOpen => bro_audio::WORLD_PORTAL_OPEN,
        Sfx::PortalClose => bro_audio::WORLD_PORTAL_CLOSE,
        Sfx::PortalThrow => bro_audio::WORLD_PORTAL_THROW,
        Sfx::ExitPortalSpawn => bro_audio::WORLD_EXIT_PORTAL_SPAWN,
        Sfx::ExitPortalOpen => bro_audio::WORLD_EXIT_PORTAL_OPEN,
        Sfx::ExitPortalZap | Sfx::EnterPortalZap => bro_audio::WORLD_EXIT_PORTAL_ZAP,
        // `endSound`.
        Sfx::EnterPortalClose => bro_audio::WORLD_RETURN_ZONE_END,
        Sfx::BoomerAlert => bro_audio::WORLD_BOOMER_ALERT,
        Sfx::BoomerPanic => bro_audio::WORLD_BOOMER_PANIC,
        Sfx::BoomerDeath => bro_audio::WORLD_BOOMER_DEATH,
        Sfx::BoomerVomit => bro_audio::WORLD_BOOMER_VOMIT,
        Sfx::HellBruteAlert => bro_audio::WORLD_HELL_BRUTE_ALERT,
        Sfx::HellBrutePanic => bro_audio::WORLD_HELL_BRUTE_PANIC,
        Sfx::HellBruteDeath => bro_audio::WORLD_HELL_BRUTE_DEATH,
        Sfx::LostSoulAlert => bro_audio::WORLD_LOST_SOUL_ALERT,
        Sfx::LostSoulPanic => bro_audio::WORLD_LOST_SOUL_PANIC,
        Sfx::LostSoulDeath => bro_audio::WORLD_LOST_SOUL_DEATH,
        Sfx::LostSoulHit => bro_audio::WORLD_LOST_SOUL_HIT,
        Sfx::LostSoulCharge => bro_audio::WORLD_LOST_SOUL_CHARGE,
        Sfx::WormRise => bro_audio::WORLD_WORM_RISE,
        Sfx::WormGreet | Sfx::FlameWormScream => bro_audio::WORLD_WORM_GREET,
        Sfx::WormPanic => bro_audio::WORLD_WORM_PANIC,
        Sfx::WormDeath => bro_audio::WORLD_WORM_DEATH,
        Sfx::WormSpit => bro_audio::WORLD_WORM_SPIT,
        Sfx::WormVomit => bro_audio::WORLD_WORM_VOMIT,
        Sfx::WormVomitRoar => bro_audio::WORLD_WORM_VOMIT_ROAR,
        Sfx::WormCrack => bro_audio::WORLD_WORM_CRACK,
        Sfx::VomitSplat => bro_audio::WORLD_VOMIT_SPLAT,
        Sfx::MaggotSquish | Sfx::SlimeHit => bro_audio::WORLD_MAGGOT_SQUISH,
        Sfx::SlimeSizzle => bro_audio::WORLD_SLIME_SIZZLE,
        Sfx::Melt => bro_audio::WORLD_MELT,
        Sfx::SawCut => bro_audio::WORLD_SAW_CUT,
        Sfx::SawLooseCut => bro_audio::WORLD_SAW_LOOSE_CUT,
        Sfx::RotorCut => bro_audio::WORLD_ROTOR_CUT,
        Sfx::SawDetach => bro_audio::WORLD_SAW_DETACH,
        Sfx::SawBounce => bro_audio::WORLD_SAW_BOUNCE,
        Sfx::SawGrind => bro_audio::WORLD_SAW_GRIND,
        Sfx::SawBreak => bro_audio::WORLD_SAW_BREAK,
        Sfx::TruckStop => bro_audio::WORLD_TRUCK_STOP,
        Sfx::ArtilleryFire => bro_audio::WORLD_ARTILLERY_FIRE,
        Sfx::ArtilleryUnfold => bro_audio::WORLD_ARTILLERY_UNFOLD,
        Sfx::TankTurn => bro_audio::WORLD_TANK_TURN,
        Sfx::TankSettle => bro_audio::WORLD_TANK_SETTLE,
        Sfx::HeroTruckStop => bro_audio::WORLD_HERO_TRUCK_STOP,
        Sfx::DoorOpen => bro_audio::WORLD_DOOR_OPEN,
        Sfx::DoorClose => bro_audio::WORLD_DOOR_CLOSE,
        Sfx::DoorBreak | Sfx::ScaffoldBreak => bro_audio::WORLD_DOOR_BREAK,
        Sfx::MetalBreak => bro_audio::WORLD_METAL_BREAK,
        Sfx::SlabShake => bro_audio::WORLD_SLAB_SHAKE,
        Sfx::SlabHit => bro_audio::WORLD_SLAB_HIT,
        Sfx::SandbagLand => bro_audio::WORLD_SANDBAG_LAND,
        Sfx::SandBreak => bro_audio::WORLD_SAND_BREAK,
        Sfx::TrashBreak => bro_audio::WORLD_TRASH_BREAK,
        Sfx::GrassHit => bro_audio::WORLD_GRASS_HIT,
        Sfx::GrassStep => bro_audio::WORLD_GRASS_STEP,
        Sfx::TankWindup => bro_audio::TANK_WINDUP,
        Sfx::TankLiftoff => bro_audio::TANK_LIFTOFF,
        Sfx::TankLand | Sfx::TankTouch => bro_audio::TANK_LAND,
        Sfx::BushHit => bro_audio::WORLD_BUSH_HIT,
        Sfx::BushDeath => bro_audio::WORLD_BUSH_DEATH,
        Sfx::SkullBreak => bro_audio::WORLD_SKULL_BREAK,
        Sfx::PotBreak => bro_audio::WORLD_POT_BREAK,
        Sfx::BottleBreak => bro_audio::WORLD_BOTTLE_BREAK,
        Sfx::BikeHoot => bro_audio::WORLD_BIKE_HOOT,
        Sfx::CarLand => bro_audio::WORLD_CAR_LAND,
        Sfx::DrillStop => bro_audio::WORLD_DRILL_STOP,
        Sfx::DrillThrow => bro_audio::WORLD_DRILL_THROW,
        Sfx::BalloonTear => bro_audio::WORLD_BALLOON_TEAR,
        Sfx::BeehiveBurst => bro_audio::WORLD_BEEHIVE_BURST,
        Sfx::CrushWallHit => bro_audio::WORLD_CRUSH_WALL_HIT,
        Sfx::CrushWallGrind => bro_audio::WORLD_CRUSH_WALL_GRIND,
        Sfx::TurretRise => bro_audio::WORLD_TURRET_RISE,
        Sfx::TurretStop => bro_audio::WORLD_TURRET_STOP,
        Sfx::TurretShot => bro_audio::WORLD_TURRET_SHOT,
        Sfx::TurretBreak => bro_audio::WORLD_TURRET_BREAK,
        Sfx::VillagerShot => bro_audio::WORLD_VILLAGER_SHOT,
        Sfx::VillagerUpgradedShot => bro_audio::WORLD_VILLAGER_UPGRADED_SHOT,
        Sfx::VillagerDeath => bro_audio::WORLD_VILLAGER_DEATH,
        Sfx::DenizenUpgradedShot => bro_audio::WORLD_DENIZEN_SHOT,
        Sfx::VillagerPromoted => bro_audio::WORLD_VILLAGER_PROMOTED,
        Sfx::VillagerUsed => bro_audio::WORLD_VILLAGER_USED,
        Sfx::VillagerArmed => bro_audio::WORLD_VILLAGER_ARMED,
        Sfx::AmmoLaunch => bro_audio::WORLD_AMMO_LAUNCH,
        Sfx::AmmoBounce => bro_audio::WORLD_AMMO_BOUNCE,
        Sfx::AmmoTaken => bro_audio::WORLD_AMMO_TAKEN,
        Sfx::Behead => bro_audio::WORLD_BEHEAD,
        Sfx::NeckSquirt => bro_audio::WORLD_NECK_SQUIRT,
        Sfx::GullSquawk => bro_audio::WORLD_GULL_SQUAWK,
        Sfx::GullFlap => bro_audio::WORLD_GULL_FLAP,
        Sfx::SatanShot => bro_audio::WORLD_SATAN_SHOT,
        Sfx::SatanChant => bro_audio::WORLD_SATAN_CHANT_START,
        Sfx::SatanChantEnd => bro_audio::WORLD_SATAN_CHANT_END,
        Sfx::SatanJump => bro_audio::WORLD_SATAN_JUMP,
        Sfx::SatanLand => bro_audio::WORLD_SATAN_LAND,
        Sfx::SatanArm => bro_audio::WORLD_SATAN_ARM,
        Sfx::SatanDizzy => bro_audio::WORLD_SATAN_DIZZY,
        Sfx::SatanGreet => bro_audio::WORLD_SATAN_GREET,
        Sfx::SatanStomp => bro_audio::WORLD_SATAN_STOMP,
        Sfx::FireSatanShot => bro_audio::WORLD_FIRE_SATAN_SHOT,
        Sfx::FireSatanDeath => bro_audio::WORLD_FIRE_SATAN_DEATH,
        Sfx::FireSatanJump => bro_audio::WORLD_FIRE_SATAN_JUMP,
        Sfx::FireSatanLand => bro_audio::WORLD_FIRE_SATAN_LAND,
        Sfx::FireSatanGreet => bro_audio::WORLD_FIRE_SATAN_GREET,
        Sfx::FireSatanLaugh => bro_audio::WORLD_FIRE_SATAN_LAUGH,
        Sfx::BassDrop => bro_audio::WORLD_BASS_DROP,
        Sfx::DolfSiege => bro_audio::WORLD_DOLF_SIEGE,
        Sfx::DolfLaugh => bro_audio::WORLD_DOLF_LAUGH,
        Sfx::DolfGreet => bro_audio::WORLD_DOLF_GREET,
        Sfx::DolfThrow => bro_audio::WORLD_DOLF_THROW,
        Sfx::DolfJump => bro_audio::WORLD_DOLF_JUMP,
        Sfx::DolfLand => bro_audio::WORLD_DOLF_LAND,
        Sfx::DolfRise => bro_audio::WORLD_DOLF_RISE,
        Sfx::DolfHit => bro_audio::WORLD_DOLF_HIT,
        Sfx::DolfDeath => bro_audio::WORLD_DOLF_DEATH,
        Sfx::DolfDash => bro_audio::WORLD_DOLF_DASH,
        Sfx::FieldHit => bro_audio::WORLD_FIELD_HIT,
        Sfx::FieldDeath => bro_audio::WORLD_FIELD_DEATH,
        Sfx::EggPulse | Sfx::EggWarn | Sfx::CageHit => bro_audio::WORLD_EGG_PULSE,
        Sfx::EggOpen | Sfx::ChestBurst => bro_audio::WORLD_EGG_OPEN,
        Sfx::EggDrip => bro_audio::WORLD_EGG_DRIP,
        Sfx::EggDeath => bro_audio::WORLD_EGG_DEATH,
        Sfx::FleshBreak => bro_audio::WORLD_FLESH_BREAK,
        Sfx::FleshGrow => bro_audio::WORLD_FLESH_GROW,
        Sfx::FleshGrown => bro_audio::WORLD_FLESH_GROWN,
        Sfx::BoneShoots => bro_audio::WORLD_BONE_SHOOTS,
        Sfx::BoneRetreats => bro_audio::WORLD_BONE_RETREATS,
        Sfx::BoneArmed => bro_audio::WORLD_BONE_ARMED,
        Sfx::BoneBreaks => bro_audio::WORLD_IMPALE,
        Sfx::MouthEnter => bro_audio::WORLD_MOUTH_ENTER,
        Sfx::MouthExit => bro_audio::WORLD_MOUTH_EXIT,
        Sfx::MouthBreak => bro_audio::WORLD_MOUTH_BREAK,
        Sfx::PipeSuck => bro_audio::WORLD_MOUTH_PIPE_SUCK,
        Sfx::MookConfused => bro_audio::WORLD_MOOK_CONFUSED,
        Sfx::MookLaugh => bro_audio::WORLD_MOOK_LAUGH,
        Sfx::UndeadConfused => bro_audio::WORLD_UNDEAD_CONFUSED,
        Sfx::BigGuyConfused => bro_audio::WORLD_BIG_GUY_CONFUSED,
        Sfx::GrenadierConfused => bro_audio::WORLD_GRENADIER_CONFUSED,
        Sfx::WarlockConfused => bro_audio::WORLD_WARLOCK_CONFUSED,
        Sfx::BoomerConfused => bro_audio::WORLD_BOOMER_CONFUSED,
        Sfx::HellBruteConfused => bro_audio::WORLD_HELL_BRUTE_CONFUSED,
        Sfx::DogConfused => bro_audio::WORLD_DOG_CONFUSED,
        Sfx::HellDogConfused => bro_audio::WORLD_HELL_DOG_CONFUSED,
        Sfx::MookMocks => bro_audio::WORLD_MOOK_MOCKS,
        Sfx::SuicideMocks => bro_audio::WORLD_SUICIDE_MOCKS,
        Sfx::UndeadMocks => bro_audio::WORLD_UNDEAD_MOCKS,
        Sfx::BigGuyMocks => bro_audio::WORLD_BIG_GUY_MOCKS,
        Sfx::GrenadierMocks => bro_audio::WORLD_GRENADIER_MOCKS,
        Sfx::GrenadierThrow => bro_audio::WORLD_GRENADIER_THROW,
        Sfx::GrenadeBlast | Sfx::TearGasBurst => bro_audio::WORLD_GRENADE_BLAST,
        Sfx::HellDogMocks => bro_audio::WORLD_HELL_DOG_MOCKS,
        Sfx::SuicideScream => bro_audio::WORLD_SUICIDE_SCREAM,
        Sfx::SkinlessScream => bro_audio::WORLD_SKINLESS_SCREAM,
        Sfx::SkinlessAlert => bro_audio::WORLD_MOOK_ALERT,
        Sfx::SkinlessConfused => bro_audio::WORLD_MOOK_CONFUSED,
        Sfx::DogBite => bro_audio::WORLD_DOG_BITE,
        Sfx::HellDogBite => bro_audio::WORLD_HELL_DOG_BITE,
        Sfx::HuggerConfused => bro_audio::WORLD_HUGGER_CONFUSED,
        Sfx::MelterConfused => bro_audio::WORLD_MELTER_CONFUSED,
        Sfx::XenoConfused => bro_audio::WORLD_XENO_CONFUSED,
        Sfx::BruteConfused => bro_audio::WORLD_BRUTE_CONFUSED,
        Sfx::HuggerAlert => bro_audio::WORLD_HUGGER_ALERT,
        Sfx::HuggerPanic => bro_audio::WORLD_HUGGER_PANIC,
        Sfx::HuggerWindup => bro_audio::WORLD_HUGGER_WINDUP,
        Sfx::HuggerLeap => bro_audio::WORLD_HUGGER_LEAP,
        Sfx::HuggerGrab => bro_audio::WORLD_HUGGER_GRAB,
        Sfx::HuggerDrop => bro_audio::WORLD_HUGGER_DROP,
        Sfx::HuggerDeath => bro_audio::WORLD_HUGGER_DEATH,
        Sfx::MuffledScream => bro_audio::WORLD_MUFFLED_SCREAM,
        Sfx::MelterAlert => bro_audio::WORLD_MELTER_ALERT,
        Sfx::MelterPanic => bro_audio::WORLD_MELTER_PANIC,
        Sfx::MelterCurl => bro_audio::WORLD_MELTER_CURL,
        Sfx::MelterRoll => bro_audio::WORLD_MELTER_ROLL,
        Sfx::MelterThump => bro_audio::WORLD_MELTER_THUMP,
        Sfx::MelterHit => bro_audio::WORLD_MELTER_HIT,
        Sfx::MelterDrop => bro_audio::WORLD_MELTER_DROP,
        Sfx::MelterDeath => bro_audio::WORLD_MELTER_DEATH,
        Sfx::XenoAlert => bro_audio::WORLD_XENO_ALERT,
        Sfx::XenoPanic => bro_audio::WORLD_XENO_PANIC,
        Sfx::XenoBite => bro_audio::WORLD_XENO_BITE,
        Sfx::XenoHit => bro_audio::WORLD_XENO_HIT,
        Sfx::XenoDeath => bro_audio::WORLD_XENO_DEATH,
        Sfx::PigPanic => bro_audio::WORLD_PIG_PANIC,
        Sfx::PigDeath => bro_audio::WORLD_PIG_DEATH,
        Sfx::PigSquash => bro_audio::WORLD_PIG_SQUASH,
        Sfx::ScoutCry => bro_audio::WORLD_SCOUT_CRY,
        Sfx::Siren => bro_audio::WORLD_SIREN,
        Sfx::AlarmSwitch => bro_audio::WORLD_ALARM_SWITCH,
        Sfx::ElevatorStart => bro_audio::WORLD_ELEVATOR_START,
        Sfx::ElevatorStop => bro_audio::WORLD_ELEVATOR_STOP,
        Sfx::VillagerPanic => bro_audio::WORLD_VILLAGER_PANIC,
        Sfx::Neuraliser => bro_audio::SIG_NEURALISER,
        Sfx::HoloActivate => bro_audio::SIG_HOLO_ACTIVATE,
        Sfx::HoloTeleport => bro_audio::SIG_HOLO_TELEPORT,
        Sfx::MariachiJingle => bro_audio::SIG_MARIACHI_JINGLE,
        Sfx::GuitarMelee => bro_audio::SIG_GUITAR_MELEE,
        Sfx::HolyWaterSmash => bro_audio::SIG_HOLY_WATER_SMASH,
        Sfx::BroffyResuscitate => bro_audio::SIG_BROFFY_RESUSCITATE,
        Sfx::AirFreeze => bro_audio::SIG_AIR_FREEZE,
        Sfx::ChakramRicochet => bro_audio::SIG_CHAKRAM_RICOCHET,
        Sfx::ChakramCatch => bro_audio::SIG_CHAKRAM_CATCH,
        Sfx::LaserBeam => bro_audio::SIG_LASER_BEAM,
        Sfx::TankCannon => bro_audio::SIG_TANK_CANNON,
        Sfx::TeleportZap => bro_audio::SIG_TELEPORT_ZAP,
        Sfx::FocusBreath => bro_audio::SIG_FOCUS_BREATH,
        Sfx::DashChargeUp => bro_audio::SIG_DASH_CHARGE_UP,
        Sfx::WhipSwing => bro.special,
        Sfx::Whip => bro_audio::SIG_WHIP_CRACK,
        Sfx::WhipTip | Sfx::WhipTipSoft => bro_audio::SIG_WHIP_TIP,
        Sfx::WhipGrapple => bro_audio::SIG_WHIP_GRAPPLE,
        Sfx::AnnouncerBroforce => bro_audio::ANNOUNCER_BROFORCE,
        Sfx::AnnouncerChooseBro => bro_audio::ANNOUNCER_CHOOSE_BRO,
        Sfx::AnnouncerMissionFailed => bro_audio::ANNOUNCER_MISSION_FAILED,
        Sfx::AnnouncerMissionFailedDesperate => bro_audio::ANNOUNCER_MISSION_FAILED_DESPERATE,
        Sfx::AnnouncerCelebration => bro_audio::ANNOUNCER_CELEBRATION,
        Sfx::AnnouncerEncouragement => bro_audio::ANNOUNCER_ENCOURAGEMENT,
        Sfx::AnnouncerSatanLaugh => bro_audio::ANNOUNCER_SATAN_LAUGH,
        Sfx::AnnouncerBro => bro.announcer,
        _ => &[],
    }
}

/// `wormVoicePitch` and the pitch of its other sounds.
fn sfx_pitch(sfx: Sfx) -> f32 {
    match sfx {
        Sfx::WormGreet
        | Sfx::WormPanic
        | Sfx::WormDeath
        | Sfx::WormSpit
        | Sfx::WormVomit
        | Sfx::WormVomitRoar => 0.5,
        Sfx::WormCrack => 0.8,
        Sfx::FlameWormScream => 0.9,
        Sfx::TankLand | Sfx::TankTouch => 0.9,
        // From 0.8 to 1.
        Sfx::Choke => 0.9,
        Sfx::DrillThrow | Sfx::PipeSuck => 0.7,
        // From 0.8 to 0.94.
        Sfx::HuggerConfused | Sfx::MelterConfused => 0.87,
        Sfx::BalloonTear => 0.66,
        Sfx::VillagerPanic => 1.09,
        Sfx::GrenadierThrow => 1.15,
        Sfx::FleshGrow => 0.6,
        Sfx::FleshGrown => 1.1,
        Sfx::BoneShoots => 1.2,
        _ => 1.0,
    }
}

fn sfx_volume(sfx: Sfx) -> f32 {
    if is_announcer(sfx) {
        return 0.78;
    }
    match sfx {
        Sfx::MelterRoll => 0.07,
        Sfx::HuggerDrop | Sfx::MelterDrop | Sfx::FleshGrown | Sfx::GrassStep => 0.1,
        Sfx::EggPulse => 0.12,
        Sfx::EnterPortalZap => 0.13,
        Sfx::MelterCurl => 0.14,
        Sfx::HuggerWindup => 0.16,
        Sfx::HuggerLeap | Sfx::MuffledScream | Sfx::MelterHit | Sfx::MelterDeath => 0.2,
        Sfx::ElevatorStop | Sfx::XenoHit => 0.2,
        Sfx::EggDrip | Sfx::MelterAlert => 0.22,
        Sfx::EggOpen | Sfx::HuggerAlert | Sfx::ElevatorStart | Sfx::PigSquash => 0.25,
        Sfx::PigPanic => 0.65,
        Sfx::HuggerConfused | Sfx::MelterConfused => 0.2,
        Sfx::XenoConfused => 0.25,
        Sfx::MookConfused | Sfx::BruteConfused | Sfx::UndeadConfused => 0.31,
        Sfx::BigGuyConfused | Sfx::GrenadierConfused | Sfx::WarlockConfused => 0.31,
        Sfx::BoomerConfused | Sfx::HellBruteConfused => 0.31,
        Sfx::DogConfused | Sfx::HellDogConfused => 0.31,
        Sfx::SkinlessScream => 0.18,
        Sfx::SkinlessAlert | Sfx::SkinlessConfused | Sfx::Choke => 0.24,
        Sfx::DogBite | Sfx::HellDogBite | Sfx::TearGasBurst | Sfx::TearGas => 0.3,
        Sfx::MookMocks | Sfx::SuicideMocks | Sfx::UndeadMocks | Sfx::BigGuyMocks => 0.6,
        Sfx::GrenadierMocks | Sfx::HellDogMocks | Sfx::SuicideScream => 0.6,
        Sfx::EggWarn | Sfx::MelterThump | Sfx::SandbagLand => 0.3,
        Sfx::XenoAlert | Sfx::XenoPanic | Sfx::XenoBite | Sfx::XenoDeath => 0.3,
        Sfx::HuggerPanic | Sfx::MelterPanic => 0.33,
        Sfx::MookDizzy
        | Sfx::UndeadDizzy
        | Sfx::BigGuyDizzy
        | Sfx::HellBruteDizzy
        | Sfx::BoomerDizzy
        | Sfx::HellDogDizzy
        | Sfx::LostSoulDizzy
        | Sfx::WarlockDizzy => 0.33,
        Sfx::MookLaugh | Sfx::Tazer => 0.35,
        Sfx::EggDeath | Sfx::HuggerGrab | Sfx::HuggerDeath | Sfx::ExitPortalSpawn => 0.4,
        Sfx::RotorCut => 0.4,
        Sfx::ScoutCry | Sfx::AlarmSwitch => 0.4,
        Sfx::GrenadierThrow | Sfx::Zapped => 0.25,
        Sfx::GrenadeBlast => 0.7,
        Sfx::ChestBurst | Sfx::TrashBreak | Sfx::EnterPortalClose => 0.5,
        Sfx::FieldHit | Sfx::FieldDeath => 0.25,
        Sfx::SatanShot | Sfx::FireSatanShot => 0.3,
        Sfx::SatanJump
        | Sfx::FireSatanJump
        | Sfx::SatanChant
        | Sfx::SatanChantEnd
        | Sfx::SatanDizzy
        | Sfx::SatanStomp
        | Sfx::BroFlex => 0.5,
        Sfx::SatanLand | Sfx::FireSatanLand | Sfx::HeroTruckStop => 0.6,
        Sfx::SatanArm | Sfx::ExitPortalOpen | Sfx::PigDeath => 0.7,
        // From 0.1 to 0.45 with the blood.
        Sfx::ExitPortalZap => 0.28,
        Sfx::SatanGreet | Sfx::FireSatanGreet => 0.75,
        Sfx::FireSatanLaugh | Sfx::BassDrop => 0.9,
        Sfx::BodyFall => 0.1,
        Sfx::DrillStop => 0.17,
        Sfx::SlimeHit => 0.22,
        Sfx::SlimeSizzle => 0.03,
        Sfx::CageBurst | Sfx::SawCut | Sfx::DogMunch => 0.25,
        Sfx::SkinlessGrab => 0.18,
        Sfx::HellDogMunch | Sfx::GullSquawk => 0.15,
        Sfx::UndeadWake | Sfx::HellDogAlert | Sfx::HellDogPanic | Sfx::AmmoBounce => 0.2,
        Sfx::LostSoulDeath | Sfx::WormCrack => 0.14,
        Sfx::LostSoulAlert | Sfx::SawLooseCut => 0.15,
        Sfx::LostSoulCharge => 0.16,
        Sfx::LostSoulHit => 0.2,
        Sfx::PortalOpen | Sfx::BeehiveBurst => 0.23,
        Sfx::CrushWallHit => 0.4,
        Sfx::CrushWallGrind => 0.35,
        Sfx::UndeadPanic
        | Sfx::HellDogBirth
        | Sfx::WarlockPanic
        | Sfx::HellBrutePanic
        | Sfx::LostSoulPanic
        | Sfx::BoneBreaks
        | Sfx::WormVomit => 0.25,
        Sfx::HellBruteAlert
        | Sfx::UndeadAlert
        | Sfx::UndeadRise
        | Sfx::HellDogSpit
        | Sfx::WarlockAlert
        | Sfx::WarlockSpell
        | Sfx::SawBounce
        | Sfx::VillagerShot
        | Sfx::VillagerUpgradedShot
        | Sfx::DenizenUpgradedShot
        | Sfx::VillagerPromoted
        | Sfx::GullFlap
        | Sfx::SlabShake
        | Sfx::SlabHit
        | Sfx::BoneShoots
        | Sfx::BoneRetreats
        | Sfx::WireCut => 0.3,
        Sfx::TankWindup | Sfx::TankLiftoff => 0.3,
        Sfx::TankLand => 0.55,
        Sfx::HellDogDeath | Sfx::Cheer | Sfx::GrassHit | Sfx::TankTouch => 0.35,
        Sfx::DogAlert
        | Sfx::BomberLeap
        | Sfx::SawBreak
        | Sfx::BalloonTear
        | Sfx::VillagerUsed
        | Sfx::VillagerArmed
        | Sfx::ScaffoldBreak
        | Sfx::MetalBreak
        | Sfx::SkullBreak
        | Sfx::PotBreak
        | Sfx::BoneArmed
        | Sfx::ArtilleryFire
        | Sfx::BottleBreak => 0.4,
        Sfx::TurretBreak | Sfx::AmmoLaunch => 0.33,
        Sfx::TurretRise | Sfx::NeckSquirt | Sfx::DoorBreak => 0.45,
        Sfx::DogLeap | Sfx::DogHowl | Sfx::HellDogJump | Sfx::TruckStop | Sfx::ArtilleryUnfold => {
            0.5
        }
        Sfx::WormSpit | Sfx::TurretStop | Sfx::TurretShot | Sfx::AmmoTaken | Sfx::Behead => 0.5,
        Sfx::TankTurn | Sfx::TankSettle => 0.56,
        Sfx::WormPanic => 0.58,
        Sfx::BomberCharge | Sfx::PortalClose | Sfx::WormRise | Sfx::SawGrind | Sfx::HeartBeat => {
            0.6
        }
        Sfx::PipeSuck => 0.6,
        Sfx::DoorClose => 0.6,
        Sfx::DogPanic | Sfx::VillagerPanic => 0.65,
        Sfx::BomberDizzy => 0.66,
        Sfx::DogDeath
        | Sfx::UndeadDeath
        | Sfx::BomberDeath
        | Sfx::WarlockDeath
        | Sfx::HellBruteDeath
        | Sfx::WormGreet
        | Sfx::WormDeath
        | Sfx::CarLand
        | Sfx::DrillThrow
        | Sfx::VillagerDeath
        | Sfx::WireLand
        | Sfx::MouthEnter
        | Sfx::MouthExit
        | Sfx::FleshGrow => 0.7,
        Sfx::BikeHoot => 0.9,
        Sfx::FlameWormScream | Sfx::WormVomitRoar | Sfx::CageHit => 0.8,
        Sfx::PortalThrow | Sfx::SawDetach => 1.0,
        Sfx::Impale | Sfx::Siren | Sfx::MouthBreak => 0.75,
        Sfx::DoorOpen => 0.77,
        Sfx::SkinlessMurmur => 0.16,
        Sfx::WhipTipSoft => 0.2,
        Sfx::WhipSwing => 0.3,
        Sfx::Rifle
        | Sfx::BroPrimary
        | Sfx::Flame
        | Sfx::Jetpack
        | Sfx::TileBreakDirt
        | Sfx::TileBreakStone
        | Sfx::TileBreakWood
        | Sfx::FleshBreak
        | Sfx::SandBreak
        | Sfx::GrenadeBounce => 0.35,
        Sfx::Jump
        | Sfx::Melee
        | Sfx::BroEffort
        | Sfx::BroDash
        | Sfx::BroThrow
        | Sfx::BroDefend
        | Sfx::BroMiss
        | Sfx::GibSplat
        | Sfx::MinigunWindup
        | Sfx::MinigunWinddown
        | Sfx::BrobocopCharge
        | Sfx::TargetBeep
        | Sfx::Reload
        | Sfx::SwordSlash
        | Sfx::ChakramRicochet
        | Sfx::ChakramCatch
        | Sfx::FocusBreath => 0.45,
        Sfx::Shotgun
        | Sfx::Rocket
        | Sfx::Electric
        | Sfx::MookAlert
        | Sfx::MookDeath
        | Sfx::MookPanic
        | Sfx::Hurt
        | Sfx::BrobocopChargeReady
        | Sfx::TargetLock
        | Sfx::Whip
        | Sfx::Chainsaw
        | Sfx::BroSpecial
        | Sfx::BroSpecial2
        | Sfx::HoloActivate
        | Sfx::HoloTeleport
        | Sfx::GuitarMelee
        | Sfx::HolyWaterSmash
        | Sfx::AirFreeze
        | Sfx::TeleportZap => 0.55,
        Sfx::Explosion
        | Sfx::NoisyCricket
        | Sfx::Magnum
        | Sfx::Cannon
        | Sfx::TankCannon
        | Sfx::Sniper
        | Sfx::SatanLaugh
        | Sfx::SatanDeath
        | Sfx::FireSatanDeath
        | Sfx::Checkpoint
        | Sfx::SuperCheckpoint
        | Sfx::MookDoorBlast
        | Sfx::Rescue
        | Sfx::Neuraliser
        | Sfx::MariachiJingle
        | Sfx::BroffyResuscitate
        | Sfx::LaserBeam => 0.65,
        _ => 0.55,
    }
}

fn sfx_cooldown(sfx: Sfx) -> f32 {
    if is_announcer(sfx) {
        return 0.55;
    }
    match sfx {
        Sfx::Rifle | Sfx::BroPrimary | Sfx::Flame => 0.03,
        Sfx::Jetpack | Sfx::LaserBeam => 0.14,
        Sfx::BushHit | Sfx::BushDeath => 0.25,
        Sfx::MinigunWindup | Sfx::MinigunWinddown | Sfx::BrobocopCharge | Sfx::FocusBreath => 0.25,
        Sfx::TargetBeep | Sfx::MariachiJingle => 0.25,
        Sfx::TargetLock | Sfx::ChakramRicochet => 0.06,
        Sfx::TileBreakDirt | Sfx::TileBreakStone | Sfx::TileBreakWood => 0.08,
        Sfx::SandBreak | Sfx::GrenadeBounce => 0.08,
        Sfx::Explosion => 0.06,
        Sfx::GibSplat | Sfx::MookDeath => 0.05,
        Sfx::MookAlert
        | Sfx::MookPanic
        | Sfx::UndeadAlert
        | Sfx::UndeadPanic
        | Sfx::DogAlert
        | Sfx::DogPanic
        | Sfx::HellDogAlert
        | Sfx::HellDogPanic => 0.35,
        _ => 0.05,
    }
}

/// Per-SFX debounce timestamp table + LCG seed for variant & pitch picking.
pub struct SfxPlaybackState {
    last_played: [f32; SFX_COUNT],
    last_announcer: f32,
    rng: u32,
}

impl Default for SfxPlaybackState {
    fn default() -> Self {
        Self {
            last_played: [0.0; SFX_COUNT],
            last_announcer: -10.0,
            rng: 0xA0D1_042F,
        }
    }
}

impl SfxPlaybackState {
    fn next_u32(&mut self) -> u32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.rng
    }

    /// Subtle `0.95..=1.05` pitch variation (`Sound.PlaySoundEffect`).
    fn next_pitch(&mut self) -> f32 {
        let u = ((self.next_u32() >> 8) as f32) / ((1u32 << 24) as f32);
        0.95 + u * 0.10
    }
}

/// `SortOfFollow` camera Z offset in Unity gameplay scenes (`Main Camera`).
pub const CAMERA_AUDIO_Z: f32 = 70.359_88;

/// `Sound.PlayAudioClip` (`Sound.cs:1414-1425`): linear distance falloff from the
/// active gameplay camera, clamped to `[0.1, 1.0]`.
pub fn camera_sound_falloff(pos: Vec2, camera: Vec2) -> f32 {
    let dist = (pos - camera).extend(CAMERA_AUDIO_Z).length();
    (1.0 - (dist - 64.0) / 286.0).clamp(0.1, 1.0)
}

/// Positioned gameplay sound effect (`Sound.PlaySoundEffectAt`).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct SfxAt {
    pub sfx: Sfx,
    pub at: Vec2,
}

/// Helper to emit a positioned [`SfxAt`] when the message bus is registered.
#[allow(dead_code)]
pub fn emit_sfx_at(out: &mut Option<ResMut<Messages<SfxAt>>>, sfx: Sfx, at: Vec2) {
    if let Some(writer) = out.as_deref_mut() {
        writer.write(SfxAt { sfx, at });
    }
}

/// Consumes queued [`Sfx`] and [`SfxAt`] messages and spawns one-shot `AudioPlayer`
/// entities with per-bro `SoundHolder` variant picking, subtle pitch variation,
/// camera-distance attenuation, and debounce so bursts never clip the mixer.
#[allow(clippy::too_many_arguments)]
pub fn play_sfx(
    mut commands: Commands,
    time: Res<Time>,
    bank: Option<Res<SoundBank>>,
    active_bro: Option<Res<ActiveBroDef>>,
    settings: Option<Res<GameSettings>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut reader: MessageReader<Sfx>,
    mut spatial: Option<MessageReader<SfxAt>>,
    mut explosions: Option<MessageReader<Explosion>>,
    mut state: Local<SfxPlaybackState>,
) {
    let Some(bank) = bank else {
        reader.clear();
        if let Some(spatial) = spatial.as_mut() {
            spatial.clear();
        }
        if let Some(explosions) = explosions.as_mut() {
            explosions.clear();
        }
        return;
    };
    let vol_scale = settings.as_deref().map(|s| s.volume_scale()).unwrap_or(1.0);
    let bro_id = active_bro.map(|a| a.0.id).unwrap_or(0);
    let now = time.elapsed_secs();
    let cam = cameras.iter().next().map(|tf| tf.translation.truncate());
    // Nearest explosion on this frame provides world position for `Sfx::Explosion`
    // callers that only emit bare `Sfx`.
    let blast_falloff = explosions.as_mut().and_then(|reader| {
        let cam = cam?;
        reader
            .read()
            .map(|boom| camera_sound_falloff(boom.pos, cam))
            .reduce(f32::max)
    });
    let mut queued: Vec<(Sfx, Option<Vec2>)> = reader.read().map(|&sfx| (sfx, None)).collect();
    if let Some(spatial) = spatial.as_mut() {
        queued.extend(spatial.read().map(|ev| (ev.sfx, Some(ev.at))));
    }
    for (sfx, at) in queued {
        let idx = sfx as usize;
        let cd = sfx_cooldown(sfx);
        if state.last_played[idx] > 0.0 && now - state.last_played[idx] < cd {
            continue;
        }
        let announcer = is_announcer(sfx);
        if announcer && now - state.last_announcer < 0.55 {
            continue;
        }
        let variants = variant_slice(sfx, bro_id);
        let handle = if sfx == Sfx::HeartBeat {
            Some(bank.heart_beat.clone())
        } else if !variants.is_empty() {
            let pick = (state.next_u32() as usize) % variants.len();
            let clip_idx = variants[pick] as usize;
            bank.bank.get(clip_idx).cloned()
        } else if idx < BASE_SFX_COUNT {
            Some(bank.sfx[idx].clone())
        } else {
            None
        };
        let Some(handle) = handle else {
            continue;
        };
        state.last_played[idx] = now;
        if announcer {
            state.last_announcer = now;
        }
        let falloff = if announcer {
            1.0
        } else if let (Some(pos), Some(cam)) = (at, cam) {
            camera_sound_falloff(pos, cam)
        } else if sfx == Sfx::Explosion {
            blast_falloff.unwrap_or(1.0)
        } else {
            1.0
        };
        let vol = sfx_volume(sfx) * vol_scale * falloff;
        if vol <= 0.0001 {
            continue;
        }
        let mut settings = PlaybackSettings::DESPAWN.with_volume(Volume::Linear(vol));
        if !announcer {
            settings = settings.with_speed(state.next_pitch() * sfx_pitch(sfx));
        }
        if sfx == Sfx::WormVomitRoar {
            // A loop that ends with the vomit. The length is that before the pitch.
            let length = VOMIT_TIME * sfx_pitch(sfx);
            settings = settings.with_duration(Duration::from_secs_f32(length));
        }
        commands.spawn((AudioPlayer::new(handle), settings));
    }
}

/// One of these clips of the bank, exactly this loud and at this pitch
/// (`Sound.PlaySoundEffectAt`).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ClipSfx {
    pub clips: &'static [u16],
    pub volume: f32,
    pub pitch: f32,
    /// World position for `Sound.PlayAudioClip` camera-distance attenuation.
    pub at: Option<Vec2>,
}

pub fn play_clips(
    mut commands: Commands,
    bank: Option<Res<SoundBank>>,
    settings: Option<Res<GameSettings>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut sounds: MessageReader<ClipSfx>,
    mut rng: Local<u32>,
) {
    let Some(bank) = bank else {
        sounds.clear();
        return;
    };
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    let cam = cameras.iter().next().map(|tf| tf.translation.truncate());
    for sound in sounds.read() {
        let pick = (next_unit(&mut rng) * sound.clips.len() as f32) as usize;
        let Some(&clip) = sound.clips.get(pick) else {
            continue;
        };
        let falloff = match (sound.at, cam) {
            (Some(pos), Some(cam)) => camera_sound_falloff(pos, cam),
            _ => 1.0,
        };
        let playback = PlaybackSettings::DESPAWN
            .with_volume(Volume::Linear(sound.volume * scale * falloff))
            .with_speed(sound.pitch);
        commands.spawn((
            AudioPlayer::new(bank.bank[usize::from(clip)].clone()),
            playback,
        ));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicTrack {
    #[default]
    None,
    Menu,
    Action,
    Boss,
    Victory,
    Silent,
    /// The fight with Satan, the way to him, and the run from his end.
    Satan,
    SatanChant,
    /// `BossPulseType.Hell` (`Satan` pulse, `LevelEvent(17, 9)`).
    HellPulse,
    HellChase,
    /// `BossPulseType.Mech` (`Goliath` pulse, e.g. `Ziplines` `Ominous` trigger).
    MechPulse,
    /// `BossPulseType.Soldier` (`Dolph` pulse, e.g. `alien8 and cliff chase` `Music Creepy`).
    SoldierPulse,
    /// `MusicType.Alien` (`Alien - High Intensity (LOOP)`, `music = 6`).
    Alien,
    /// `BossPulseType.AlienCreepy` (`Firstwurm`, `LevelEvent(17, 12)`).
    AlienCreepy,
    /// `BossPulseType.Alien` (`Alien Pulse`, `LevelEvent(17, 8)`).
    AlienPulse,
    /// `BossMusicType.Alien` / `Default` on Alien levels (`Alien - Boss Fight (TO USE)`).
    AlienBoss,
    /// `BossPulseType.BattleStation` (`Swiss Army` pulse, `LevelEvent(17, 6)`).
    SwissArmyPulse,
    /// `BossMusicType.Forest` (`Boss Fight ALPHA - Full`, `LevelEvent(3, 4)`).
    ForestBoss,
    /// `BossPulseType.StarSpangledBanner` (`WM_Whitehouse`, `LevelEvent(17, 11)`).
    StarSpangledBanner,
    /// `BossPulseType.War` (`Heavy` pulse, `LevelEvent(17, 7)`).
    WarPulse,
    /// `MusicType.Desert` (`Desert High Intensity (Master)`, `music = 10` or default on `BiomeTheme::Desert`).
    Desert,
    /// `BossPulseType.MuscleTemple` (`Muscle Temple (Master)`, `LevelEvent(17, 16)`).
    MuscleTemplePulse,
    /// `BossMusicType.Desert` (`Boss Fight DELTA - Full`).
    DesertBoss,
}

#[derive(Resource, Default)]
pub struct MusicState {
    pub current: MusicTrack,
    /// The track of the last event of the level.
    ordered: Option<MusicTrack>,
    /// How much of the volume is gone, and how fast it goes.
    hush: f32,
    fade: f32,
}

#[derive(Component)]
pub struct MusicPlayer;

/// Of the helicopter on the mission screen.
#[derive(Component)]
pub struct HeliLoopAudio;

impl MusicState {
    /// `SwitchToBossMusic` (3), `SwitchToOminousMusic` (17), `FadeInMusic` (11),
    /// `FadeOutMusic` (12).
    fn order(
        &mut self,
        cue: &LevelCue,
        has_satan: bool,
        has_fade_in: bool,
        is_alien: bool,
        is_hell: bool,
        is_desert: bool,
    ) {
        let (track, hush, fade) = match (cue.kind, cue.arg) {
            (3, 20) if has_satan => (Some(MusicTrack::Satan), 0.0, 0.0),
            (3, 10) => (Some(MusicTrack::AlienBoss), 0.0, 0.0),
            (3, 4) => (Some(MusicTrack::ForestBoss), 0.0, 0.0),
            (3, 0) if is_alien => (Some(MusicTrack::AlienBoss), 0.0, 0.0),
            (3, 0) if is_desert => (Some(MusicTrack::DesertBoss), 0.0, 0.0),
            (3, 0) => (Some(MusicTrack::Boss), 0.0, 0.0),
            // `fadeSpeed` of 0.02 up to 0.66 of the volume of 0.3.
            (17, 6) => (Some(MusicTrack::SwissArmyPulse), 1.0, -0.1),
            (17, 9) => (Some(MusicTrack::HellPulse), 1.0, -0.1),
            (17, 10) => (Some(MusicTrack::SatanChant), 1.0, -0.1),
            (17, 13) if has_satan || is_hell => (Some(MusicTrack::HellChase), 0.0, 0.0),
            (17, 12) => (Some(MusicTrack::AlienCreepy), 1.0, -0.1),
            (17, 8) => (Some(MusicTrack::AlienPulse), 0.0, 0.0),
            (17, 1) => (Some(MusicTrack::MechPulse), 0.0, 0.0),
            (17, 0) => (Some(MusicTrack::SoldierPulse), 1.0, -0.1),
            (17, 7) => (Some(MusicTrack::WarPulse), 0.0, 0.0),
            (17, 11) => (Some(MusicTrack::StarSpangledBanner), 0.0, 0.0),
            (17, 14) => (Some(MusicTrack::Victory), 0.0, 0.0),
            (17, 16) => (Some(MusicTrack::MuscleTemplePulse), 1.0, -0.1),
            // `Sound.FadeInMusic`: `fadeSpeed = musicVolume`.
            (11, _) => (self.ordered, self.hush, -1.0),
            (12, _)
                if has_satan
                    || has_fade_in
                    || is_alien
                    || is_hell
                    || is_desert
                    || self.ordered.is_some() =>
            {
                (self.ordered, self.hush, 0.5)
            }
            _ => return,
        };
        (self.ordered, self.hush, self.fade) = (track, hush, fade);
    }

    /// `Sound.FadeOutMusic`.
    pub fn fade_out(&mut self) {
        self.fade = 0.5;
    }

    #[cfg(test)]
    pub fn is_fading(&self) -> bool {
        self.fade > 0.0
    }

    #[cfg(test)]
    pub fn hush(&self) -> f32 {
        self.hush
    }
}

/// Manages looping level/boss music and the one-shot victory fanfare.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_music(
    time: Res<Time>,
    mut commands: Commands,
    mut cues: MessageReader<LevelCue>,
    satan: Query<(), With<Satan>>,
    bank: Option<Res<SoundBank>>,
    mut state: ResMut<MusicState>,
    settings: Option<Res<GameSettings>>,
    screen: Option<Res<GameScreen>>,
    level: Option<Res<crate::level::LevelData>>,
    fail: Res<MissionFail>,
    extraction: Res<ExtractionState>,
    player_q: Query<&Transform, With<Player>>,
    evil_q: Query<(&PureEvil, &Transform)>,
    kopter_q: Query<&Terrorcopter>,
    mut music_q: Query<(Entity, Option<&mut AudioSink>), With<MusicPlayer>>,
) {
    let Some(bank) = bank else {
        return;
    };
    let vol_scale = settings.as_deref().map(|s| s.volume_scale()).unwrap_or(1.0);
    let track_base_vol = |t: MusicTrack| match t {
        MusicTrack::Menu
        | MusicTrack::Boss
        | MusicTrack::AlienBoss
        | MusicTrack::ForestBoss
        | MusicTrack::DesertBoss => 0.32,
        MusicTrack::Action | MusicTrack::Desert => 0.28,
        MusicTrack::Alien => 0.35,
        MusicTrack::Victory => 0.55,
        MusicTrack::Satan | MusicTrack::HellChase => 0.47,
        MusicTrack::StarSpangledBanner => 0.45,
        MusicTrack::SatanChant
        | MusicTrack::HellPulse
        | MusicTrack::MechPulse
        | MusicTrack::SoldierPulse
        | MusicTrack::AlienCreepy
        | MusicTrack::AlienPulse
        | MusicTrack::SwissArmyPulse
        | MusicTrack::WarPulse
        | MusicTrack::MuscleTemplePulse => 0.31,
        MusicTrack::Silent | MusicTrack::None => 0.0,
    };
    let has_satan = !satan.is_empty();
    let is_alien = level.as_deref().is_some_and(|l| l.meta.music == 6);
    let is_hell = level
        .as_deref()
        .is_some_and(|l| l.biome_theme() == crate::level::BiomeTheme::Hell);
    let is_desert = level.as_deref().is_some_and(|l| {
        l.meta.music == 10
            || (l.meta.music == 0 && l.biome_theme() == crate::level::BiomeTheme::Desert)
    });
    let has_fade_in = level.as_deref().is_some_and(|l| {
        l.triggers.iter().any(|t| {
            t.actions.iter().any(|a| {
                matches!(
                    a,
                    crate::level::TriggerActionDef::LevelEvent {
                        action_type: 11 | 17,
                        ..
                    }
                )
            })
        })
    });
    for cue in cues.read() {
        state.order(cue, has_satan, has_fade_in, is_alien, is_hell, is_desert);
    }
    state.hush = (state.hush + state.fade * time.delta_secs()).clamp(0.0, 1.0);
    let shows = |wanted| screen.as_deref() == Some(&wanted);
    let on_menu = shows(GameScreen::MainMenu);
    // They bring their own music.
    let on_the_way =
        shows(GameScreen::Flight) || shows(GameScreen::Map) || shows(GameScreen::Credits);
    let near_boss = !on_menu
        && (kopter_q.iter().any(|k| !k.dead && k.alerted)
            || player_q.single().ok().is_some_and(|ptf| {
                let feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                evil_q.iter().any(|(e, etf)| {
                    if !e.alive {
                        return false;
                    }
                    let d = etf.translation.truncate() - feet;
                    d.x.abs() < 240.0 && d.y.abs() < 120.0
                })
            }));

    let desired = if on_menu {
        MusicTrack::Menu
    } else if fail.active || on_the_way {
        MusicTrack::Silent
    } else if extraction.is_over() {
        MusicTrack::Victory
    } else if let Some(track) = state.ordered {
        track
    } else if near_boss {
        MusicTrack::Boss
    } else if level.as_deref().is_some_and(|l| l.meta.music == 9) {
        MusicTrack::Silent
    } else if level.as_deref().is_some_and(|l| l.meta.music == 6) {
        MusicTrack::Alien
    } else if is_desert {
        MusicTrack::Desert
    } else {
        MusicTrack::Action
    };

    if desired == MusicTrack::Victory && desired != state.current {
        (state.hush, state.fade) = (0.0, 0.0);
    }
    let volume = Volume::Linear(track_base_vol(desired) * vol_scale * (1.0 - state.hush));
    if desired != state.current {
        for (e, _) in &music_q {
            commands.entity(e).try_despawn();
        }
        state.current = desired;
        let clip = match desired {
            MusicTrack::Menu => Some(&bank.music_menu),
            MusicTrack::Action => Some(&bank.music_action),
            MusicTrack::Boss => Some(&bank.music_boss),
            MusicTrack::Victory => Some(&bank.music_victory),
            MusicTrack::Satan => Some(&bank.music_satan),
            MusicTrack::SatanChant => Some(&bank.music_satan_chant),
            MusicTrack::HellPulse => Some(&bank.music_hell_pulse),
            MusicTrack::HellChase => Some(&bank.music_hell_chase),
            MusicTrack::MechPulse => Some(&bank.music_mech_pulse),
            MusicTrack::SoldierPulse => Some(&bank.music_soldier_pulse),
            MusicTrack::Alien => Some(&bank.music_alien),
            MusicTrack::AlienCreepy => Some(&bank.music_alien_creepy),
            MusicTrack::AlienPulse => Some(&bank.music_alien_pulse),
            MusicTrack::AlienBoss => Some(&bank.music_alien_boss),
            MusicTrack::SwissArmyPulse => Some(&bank.music_swiss_army_pulse),
            MusicTrack::ForestBoss => Some(&bank.music_forest_boss),
            MusicTrack::StarSpangledBanner => Some(&bank.music_star_spangled),
            MusicTrack::WarPulse => Some(&bank.music_war_pulse),
            MusicTrack::Desert => Some(&bank.music_desert),
            MusicTrack::MuscleTemplePulse => Some(&bank.music_muscle_temple_pulse),
            MusicTrack::DesertBoss => Some(&bank.music_desert_boss),
            MusicTrack::Silent | MusicTrack::None => None,
        };
        let playback = match desired {
            MusicTrack::Victory => PlaybackSettings::ONCE,
            _ => PlaybackSettings::LOOP,
        };
        if let Some(clip) = clip {
            commands.spawn((
                AudioPlayer::new(clip.clone()),
                playback.with_volume(volume),
                MusicPlayer,
            ));
        }
    } else if state.fade != 0.0 || settings.as_ref().is_some_and(|s| s.is_changed()) {
        for (_, sink) in &mut music_q {
            if let Some(mut s) = sink {
                s.set_volume(volume);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::assets::local_assets_dir;

    pub(crate) fn silent_bank() -> SoundBank {
        SoundBank {
            sfx: std::array::from_fn(|_| Handle::default()),
            bank: vec![Handle::default(); ALL_CLIPS.len()],
            music_menu: Handle::default(),
            music_action: Handle::default(),
            music_boss: Handle::default(),
            music_satan: Handle::default(),
            music_satan_chant: Handle::default(),
            music_hell_pulse: Handle::default(),
            music_hell_chase: Handle::default(),
            music_mech_pulse: Handle::default(),
            music_soldier_pulse: Handle::default(),
            music_alien: Handle::default(),
            music_alien_creepy: Handle::default(),
            music_alien_pulse: Handle::default(),
            music_alien_boss: Handle::default(),
            music_swiss_army_pulse: Handle::default(),
            music_forest_boss: Handle::default(),
            music_star_spangled: Handle::default(),
            music_war_pulse: Handle::default(),
            music_desert: Handle::default(),
            music_muscle_temple_pulse: Handle::default(),
            music_desert_boss: Handle::default(),
            heart_beat: Handle::default(),
            music_victory: Handle::default(),
            music_flight: Handle::default(),
            flight_engine: Handle::default(),
        }
    }

    #[test]
    fn weapon_sfx_maps_projectile_classes_to_expected_clips() {
        assert_eq!(weapon_sfx("BulletRambro", 0), Sfx::Rifle);
        assert_eq!(weapon_sfx("Rocket", 1), Sfx::Rocket);
        assert_eq!(weapon_sfx("NoisyCricket", 8), Sfx::NoisyCricket);
        assert_eq!(weapon_sfx("FlameBullet", 2), Sfx::Flame);
        assert_eq!(weapon_sfx("FlameShotgunProjectile", 46), Sfx::Shotgun);
        assert_eq!(weapon_sfx("BulletRambro", 46), Sfx::Shotgun);
        assert_eq!(weapon_sfx("None", 35), Sfx::SwordSlash);
        assert_eq!(weapon_sfx("BulletShockWave", 31), Sfx::SwordSlash);
        assert_eq!(weapon_sfx("Projectile", 3), Sfx::Shotgun);
        assert_eq!(weapon_sfx("Projectile", 21), Sfx::Cannon);
        assert_eq!(weapon_sfx("BulletSnakeBroskin", 12), Sfx::Whip);
        assert_eq!(weapon_sfx("Projectile", 30), Sfx::Electric);
        assert_eq!(weapon_sfx("BulletSnakeBroskin", 32), Sfx::Magnum);
        assert_eq!(weapon_sfx("RocketTankbro", 33), Sfx::Cannon);
        assert_eq!(weapon_sfx("BulletSnakeBroskin", 37), Sfx::Sniper);
    }

    #[test]
    fn emit_sfx_writes_when_message_bus_is_registered() {
        let mut msgs = Messages::<Sfx>::default();
        let mut app = App::new();
        app.insert_resource(msgs);
        app.world_mut()
            .resource_mut::<Messages<Sfx>>()
            .write(Sfx::Jump);
        msgs = app.world_mut().remove_resource::<Messages<Sfx>>().unwrap();
        let drained: Vec<Sfx> = msgs.drain().collect();
        assert_eq!(drained, vec![Sfx::Jump]);
    }

    #[test]
    fn all_48_bros_have_authentic_sound_banks_and_extracted_wavs() {
        assert_eq!(BRO_AUDIO.len(), 48);
        assert!(!bro_audio::ANNOUNCER_BROFORCE.is_empty());
        assert!(!bro_audio::ANNOUNCER_MISSION_FAILED.is_empty());
        assert!(!bro_audio::ANNOUNCER_CELEBRATION.is_empty());
        assert!(!bro_audio::ANNOUNCER_ENCOURAGEMENT.is_empty());
        assert!(!bro_audio::WORLD_EXPLOSION.is_empty());
        for (id, def) in BRO_AUDIO.iter().enumerate() {
            assert!(!def.attack.is_empty(), "bro {id} missing attackSounds");
            assert!(!def.death.is_empty(), "bro {id} missing death voice");
            assert!(!def.melee.is_empty(), "bro {id} missing melee sounds");
            assert!(!def.yeah.is_empty(), "bro {id} missing yeah cheer");
            assert!(!def.announcer.is_empty(), "bro {id} missing announcer clip");
            assert!(!variant_slice(Sfx::BroPrimary, id).is_empty());
            assert!(!variant_slice(Sfx::AnnouncerBro, id).is_empty());
        }
        // Verify extracted WAV files exist on disk when local cache is present.
        let root = local_assets_dir();
        if !root.join("audio/bank").exists() {
            return;
        }
        for rel in ALL_CLIPS {
            let trimmed = rel.strip_prefix("local/").unwrap_or(rel);
            let p = root.join(trimmed);
            assert!(
                p.exists() && p.metadata().map(|m| m.len() > 44).unwrap_or(false),
                "missing or empty extracted WAV: {}",
                p.display()
            );
        }
    }

    /// The table of the last starts has a place for every sound.
    #[test]
    fn the_announcer_is_heard() {
        for phrase in [
            Sfx::AnnouncerBroforce,
            Sfx::AnnouncerChooseBro,
            Sfx::AnnouncerMissionFailed,
            Sfx::AnnouncerMissionFailedDesperate,
            Sfx::AnnouncerCelebration,
            Sfx::AnnouncerEncouragement,
            Sfx::AnnouncerSatanLaugh,
            Sfx::AnnouncerBro,
        ] {
            let mut app = App::new();
            app.init_resource::<Time>();
            app.add_message::<Sfx>();
            app.insert_resource(silent_bank());
            app.add_systems(Update, play_sfx);
            app.world_mut().write_message(phrase);
            app.update();
            let world = app.world_mut();
            let players = world.query::<&AudioPlayer>().iter(world).count();
            assert_eq!(players, 1, "{phrase:?}");
        }
    }

    #[test]
    fn music_switches_between_action_boss_victory_and_silent() {
        let mut app = App::new();
        app.init_resource::<Time>();
        app.add_message::<LevelCue>();
        app.insert_resource(MusicState::default());
        app.insert_resource(MissionFail::default());
        app.insert_resource(ExtractionState::default());
        app.insert_resource(silent_bank());
        app.world_mut().spawn((
            Player {
                spawn: Vec2::ZERO,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: crate::player::Action::Idle,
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
                special_ammo: 0,
                using_special: false,
                special_thrown: false,
            },
            Transform::from_xyz(0.0, 0.0, 0.0),
        ));
        app.world_mut().spawn((
            PureEvil {
                health: 20,
                alive: true,
                vel_y: 0.0,
                anim_counter: 0.0,
            },
            Transform::from_xyz(500.0, 0.0, 0.0),
        ));
        app.add_systems(Update, update_music);

        app.update();
        assert_eq!(
            app.world().resource::<MusicState>().current,
            MusicTrack::Action
        );

        // Move Satan into boss range -> boss music.
        {
            let mut q = app
                .world_mut()
                .query_filtered::<&mut Transform, With<PureEvil>>();
            q.single_mut(app.world_mut()).unwrap().translation.x = 120.0;
        }
        app.update();
        assert_eq!(
            app.world().resource::<MusicState>().current,
            MusicTrack::Boss
        );

        // Boarding the helicopter -> victory fanfare.
        app.world_mut().resource_mut::<ExtractionState>().phase =
            crate::extraction::ExtractionPhase::Leaving;
        app.update();
        let st = app.world().resource::<MusicState>();
        assert_eq!(st.current, MusicTrack::Victory);

        // Mission fail -> silent music.
        app.world_mut().resource_mut::<MissionFail>().active = true;
        app.update();
        let st = app.world().resource::<MusicState>();
        assert_eq!(st.current, MusicTrack::Silent);

        // The map and the flight to the next territory have their own music.
        app.insert_resource(MissionFail::default());
        app.insert_resource(ExtractionState::default());
        app.update();
        let track = |app: &App| app.world().resource::<MusicState>().current;
        assert_eq!(track(&app), MusicTrack::Boss);
        for screen in [GameScreen::Flight, GameScreen::Playing, GameScreen::Map] {
            app.insert_resource(screen);
            app.update();
            let is_silent = track(&app) == MusicTrack::Silent;
            assert_eq!(is_silent, screen != GameScreen::Playing, "{screen:?}");
        }
    }

    /// `SwitchToBossMusic`, `SwitchToOminousMusic`, and `FadeOutMusic`.
    #[test]
    fn events_lead_the_music_of_satans_level() {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_secs_f32(0.1));
        app.insert_resource(time);
        app.init_resource::<MusicState>();
        app.init_resource::<MissionFail>();
        app.init_resource::<ExtractionState>();
        app.insert_resource(silent_bank());
        app.add_message::<LevelCue>();
        app.add_systems(Update, update_music);
        let after = |app: &mut App, kind: i32, arg: i32, frames: usize| {
            app.world_mut().write_message(LevelCue { kind, arg });
            for _ in 0..frames {
                app.update();
            }
            let music = app.world().resource::<MusicState>();
            (music.current, (music.hush * 10.0).round() as i32)
        };
        use MusicTrack::*;
        // Other bosses have no tracks yet.
        assert_eq!(after(&mut app, 3, 20, 1), (Action, 0));
        assert_eq!(after(&mut app, 12, 0, 5), (Action, 0));

        let commands = &mut app.world_mut().commands();
        crate::beefy_satan::spawn_satan(commands, Handle::default(), Vec2::ZERO);
        app.world_mut().flush();
        assert_eq!(after(&mut app, 12, 0, 10), (Action, 5));
        assert_eq!(after(&mut app, 0, 0, 20), (Action, 10));
        // `fadeSpeed` of 0.02 to 0.66 of the volume of 0.3.
        assert_eq!(after(&mut app, 17, 10, 50), (SatanChant, 5));
        assert_eq!(after(&mut app, 0, 0, 60), (SatanChant, 0));
        assert_eq!(after(&mut app, 3, 20, 1), (Satan, 0));
        assert_eq!(after(&mut app, 12, 0, 30), (Satan, 10));
        assert_eq!(after(&mut app, 17, 13, 1), (HellChase, 0));
        app.world_mut().resource_mut::<MissionFail>().active = true;
        assert_eq!(after(&mut app, 0, 0, 1).0, Silent);
    }

    #[test]
    fn camera_sound_falloff_matches_sound_play_audio_clip() {
        // Directly under camera: dz = 70.35988 -> 1 - (70.35988 - 64)/286 ≈ 0.9778
        let center = camera_sound_falloff(Vec2::ZERO, Vec2::ZERO);
        assert!((center - 0.97776).abs() < 0.001, "center={center}");
        // Screen edge (~227 px): dist ≈ 237.65 -> ≈ 0.3928
        let edge = camera_sound_falloff(Vec2::new(227.0, 0.0), Vec2::ZERO);
        assert!((edge - 0.3928).abs() < 0.002, "edge={edge}");
        // Far offscreen clamps to 0.1 floor.
        let far = camera_sound_falloff(Vec2::new(500.0, 0.0), Vec2::ZERO);
        assert!((far - 0.1).abs() < 1e-5, "far={far}");
    }

    #[test]
    fn play_sfx_attenuates_spatial_and_explosion_sounds_but_not_announcer() {
        let mut app = App::new();
        app.init_resource::<Time>();
        app.add_message::<Sfx>();
        app.add_message::<SfxAt>();
        app.add_message::<Explosion>();
        app.insert_resource(silent_bank());
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(0.0, 0.0, 0.0)));
        app.add_systems(Update, play_sfx);

        // Far positioned SFX clamps to 0.1x base volume.
        app.world_mut().write_message(SfxAt {
            sfx: Sfx::MookDeath,
            at: Vec2::new(500.0, 0.0),
        });
        // Far explosion attenuates bare Sfx::Explosion on the same frame.
        app.world_mut().write_message(Explosion {
            pos: Vec2::new(500.0, 0.0),
            radius: 32.0,
            damage: 10,
            ..default()
        });
        app.world_mut().write_message(Sfx::Explosion);
        // Announcer is never attenuated even via SfxAt.
        app.world_mut().write_message(SfxAt {
            sfx: Sfx::AnnouncerBroforce,
            at: Vec2::new(500.0, 0.0),
        });
        app.update();

        let world = app.world_mut();
        let mut vols: Vec<f32> = world
            .query::<&PlaybackSettings>()
            .iter(world)
            .map(|p| p.volume.to_linear())
            .collect();
        vols.sort_by(|a, b| a.total_cmp(b));
        assert_eq!(vols.len(), 3, "{vols:?}");
        assert!(
            (vols[0] - sfx_volume(Sfx::MookDeath) * 0.1).abs() < 0.001,
            "{vols:?}"
        );
        assert!(
            (vols[1] - sfx_volume(Sfx::Explosion) * 0.1).abs() < 0.001,
            "{vols:?}"
        );
        assert!(
            (vols[2] - sfx_volume(Sfx::AnnouncerBroforce)).abs() < 0.001,
            "{vols:?}"
        );
    }
}
