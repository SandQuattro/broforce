//! Per-SFX variant selection ([`variant_slice`]), pitch, volume, and debounce cooldown tables.

use crate::assets::bro_audio::{self, BRO_AUDIO};

use super::sfx::{Sfx, is_announcer};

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
        Sfx::AnnouncerThree => bro_audio::ANNOUNCER_THREE,
        Sfx::AnnouncerTwo => bro_audio::ANNOUNCER_TWO,
        Sfx::AnnouncerOne => bro_audio::ANNOUNCER_ONE,
        Sfx::AnnouncerGo => bro_audio::ANNOUNCER_GO,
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
pub(super) fn sfx_pitch(sfx: Sfx) -> f32 {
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

pub(super) fn sfx_volume(sfx: Sfx) -> f32 {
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

pub(super) fn sfx_cooldown(sfx: Sfx) -> f32 {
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
