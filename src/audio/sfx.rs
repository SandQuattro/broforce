//! Gameplay sound effect enum ([`Sfx`]), weapon-to-SFX mapping, and [`SoundBank`] loader.

use bevy::audio::AudioSource;
use std::sync::{Arc, Mutex};

use bevy::prelude::*;

use crate::assets::bro_audio::{ALL_CLIPS, BRO_AUDIO};
use crate::assets::load_local_audio;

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
    AnnouncerThree,
    AnnouncerTwo,
    AnnouncerOne,
    AnnouncerGo,
    AnnouncerMissionFailed,
    AnnouncerMissionFailedDesperate,
    AnnouncerCelebration,
    AnnouncerEncouragement,
    AnnouncerSatanLaugh,
    AnnouncerBro,
    /// `BF_Cinematic_HeartOfTheHive_HeartBeat_Faster` (`BossSlugHeart.heartbeat`).
    HeartBeat,
}

pub(super) const BASE_SFX_COUNT: usize = 34;
/// The last one is the last of [`Sfx`].
pub(super) const SFX_COUNT: usize = Sfx::HeartBeat as usize + 1;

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
    asset_server: Option<AssetServer>,
    bank: Arc<Mutex<Vec<Option<Handle<AudioSource>>>>>,
}

impl SoundBank {
    pub fn load(asset_server: &AssetServer) -> Self {
        let clip = |name: &str| load_local_audio(asset_server, &format!("audio/{name}.wav"));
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
            asset_server: Some(asset_server.clone()),
            bank: Arc::new(Mutex::new(vec![None; ALL_CLIPS.len()])),
        }
    }

    #[cfg(test)]
    pub(crate) fn silent() -> Self {
        Self {
            sfx: std::array::from_fn(|_| Handle::default()),
            asset_server: None,
            bank: Arc::new(Mutex::new(vec![None; ALL_CLIPS.len()])),
        }
    }

    /// Lazily loads and caches one indexed clip from `ALL_CLIPS` so startup
    /// avoids eagerly loading ~205 MB of unused WAV clips.
    pub fn clip(&self, idx: usize) -> Option<Handle<AudioSource>> {
        let rel = *ALL_CLIPS.get(idx)?;
        let Some(server) = &self.asset_server else {
            return Some(Handle::default());
        };
        if let Ok(mut guard) = self.bank.lock() {
            if let Some(handle) = guard.get(idx).and_then(|slot| slot.as_ref()) {
                return Some(handle.clone());
            }
            let handle = load_local_audio(server, rel);
            if let Some(slot) = guard.get_mut(idx) {
                *slot = Some(handle.clone());
            }
            return Some(handle);
        }
        Some(load_local_audio(server, rel))
    }

    /// Loads an uncached named clip (e.g. a 15-28 MB music track) on demand so
    /// Bevy frees the WAV automatically once the playing entity despawns.
    pub fn named_clip(&self, name: &str) -> Handle<AudioSource> {
        let Some(server) = &self.asset_server else {
            return Handle::default();
        };
        load_local_audio(server, &format!("audio/{name}.wav"))
    }

    /// Drops cached sound-bank handles on level transitions so unused voice
    /// and boss clips from earlier missions are freed from RAM.
    pub fn clear_bank_cache(&self) {
        if let Ok(mut guard) = self.bank.lock() {
            for slot in guard.iter_mut() {
                *slot = None;
            }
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
        self.clip(idx)
    }
}

pub(super) fn is_announcer(sfx: Sfx) -> bool {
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
