//! The kinds of enemies, and what each of them looks like and can do.

use bevy::prelude::*;

use super::brutes::BRUTE_HALF_WIDTH;
use super::mooks::MOOK_HALF;
use crate::audio::Sfx;
use crate::boomer;
use crate::player::SPRITE_OFFSET_Y;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MookKind {
    #[default]
    Regular,
    /// `MookSuicide` (`variation = 1`): sprints toward the hero flashing
    /// red/white and detonates in a 40 px suicide blast (`MookSuicide.range = 40f`).
    Suicide,
    /// `ZMookSuicideBigGuy` (`variation = 23`): 25 HP heavy suicide bruiser
    /// (`36x32` sheet, `range = 60`, `blastForce = 30`, `knockAmountM = 0.66`,
    /// `explodeOnLand` when `yI < -220`).
    SuicideBig,
    /// `MookRiotShield` (`variation = 2`): 3 HP trooper with frontal riot shield
    /// blocking bullets until `shieldDamage > 35`, melee, explosion, or flank.
    RiotShield,
    /// `MookBigGuy` (`variation = 3`): 25 HP heavy minigun bruiser (`36x32` sheet,
    /// `0.07 s` rapid `400 px/s` minigun streams, heavy knockback resistance).
    BigGuy,
    /// `ScoutMook` (`variation = 4`): 3 HP, does not shoot but raises the alarm
    /// ([`crate::scout`]).
    Scout,
    /// `MookDog` (`variation = 5`): 1 HP fast attack dog (`DogAI` leaping
    /// bite lunge). He eats corpses ([`crate::dogs`]).
    Dog,
    /// `MookDog.TransformIntoMegaDog`: a [`Self::Dog`] after his meal, 15 HP.
    MegaDog,
    /// `MookGrenadier` (`variation = 7`): 15 HP grenade-lobbing trooper that also
    /// drops a live grenade on death (`MookGrenadier.DropDeathGrenade`).
    Grenadier,
    /// `MookBazooka` (`variation = 8`): 4 HP RPG trooper firing `EnemyRocket`s.
    Bazooka,
    /// `MookJetpack` (`variation = 9`): 3 HP trooper that takes off when he
    /// is alerted and explodes on death.
    Jetpack,
    /// `ZMookJetpackBazooka` (`variation = 14`): 4 HP hovering RPG trooper.
    JetpackBazooka,
    /// `ZSnake` (`variation = 15`): 1 HP desert snake (`AlienFaceHugger` + `FacehuggerAI`).
    Snake,
    /// `Agent3 Enemy` (`DoodadType::Agents`, `variation = 1`, or `SpawnMooks` `mooks >= 200`):
    /// 10 HP `MookTrooper` agent.
    Agent,
    /// `ZMookSkinless` (`variation = 12` in Hell): 3 HP ferocious skinless Hell trooper.
    Skinless,
    /// `UndeadTrooper` (`DoodadType::HellEnemy`, `variation = 1`, dead from the
    /// start with `2`): 3 HP trooper who rises again ([`crate::undead`]).
    Undead,
    /// `HellDog` (`DoodadType::HellEnemy`, `variation = 0`): 3 HP dog that eats
    /// corpses and gives birth ([`crate::dogs`]).
    HellDog,
    /// `MookSuicideUndead` (`DoodadType::HellEnemy`, `variation = 5`): 3 HP
    /// bomber who leaps at the hero ([`crate::undead_bomber`]).
    UndeadBomber,
    /// `Warlock` (`DoodadType::HellEnemy`, `variation = 3`): 3 HP, summons
    /// undead bombers ([`crate::warlock`]).
    Warlock,
    /// `MookHellBoomer` (`DoodadType::HellEnemy`, `variation = 4`): 25 HP,
    /// vomits acid and bursts into bombers (`36×36`, [`crate::boomer`]).
    HellBoomer,
    /// `MookHellSoulCatcher` (`DoodadType::HellEnemy`, `variation = 10`): 25 HP,
    /// bursts into lost souls as soon as he sees the hero ([`crate::boomer`]).
    SoulCatcher,
    /// `MookHellBigGuy` (`DoodadType::HellEnemy`, `variation = 6`): 40 HP, sends
    /// out walls of flame ([`crate::hell_brute`]).
    HellBigGuy,
    /// `HellLostSoul` (`DoodadType::HellEnemy`, `variation = 8` and `9`): 3 HP,
    /// a burning skull that dives at the hero ([`crate::lost_soul`]).
    LostSoul,
    /// `ZAlienFaceHugger` (`DoodadType::Alien`, `variation = 0`): 1 HP leaping facehugger.
    AlienFaceHugger,
    /// `ZAlienXenomorph` (`DoodadType::Alien`, `variation = 1`): 5 HP fast stalker (`48×48`).
    AlienXenomorph,
    /// `ZAlienBrute` (`DoodadType::Alien`, `variation = 2`): heavy armored Alien Brute (`64×64`).
    AlienBrute,
    /// `ZAlienMelter` (`DoodadType::Alien`, `variation = 3`): rolls at the hero
    /// and bursts into acid ([`crate::melter`]).
    AlienMelter,
    /// `ZAlienMosquito` (`DoodadType::Alien`, `variation = 4`): 3 HP hovering alien mosquito.
    AlienMosquito,
    /// `Pig` (`DoodadType::Animal`, `variation = 0`): 3 HP, harms only those on whom
    /// it falls ([`crate::pigs`]).
    Pig,
    /// The body of a `Villager` ([`crate::villagers`]).
    Villager(crate::villagers::Look),
}

impl MookKind {
    /// Stable wire tag for online multiplayer replication (`EnemySnapshot`).
    pub fn to_u8(self) -> u8 {
        match self {
            Self::Regular => 0,
            Self::Suicide => 1,
            Self::SuicideBig => 2,
            Self::RiotShield => 3,
            Self::BigGuy => 4,
            Self::Scout => 5,
            Self::Dog => 6,
            Self::MegaDog => 7,
            Self::Grenadier => 8,
            Self::Bazooka => 9,
            Self::Jetpack => 10,
            Self::JetpackBazooka => 11,
            Self::Snake => 12,
            Self::Agent => 13,
            Self::Skinless => 14,
            Self::Undead => 15,
            Self::HellDog => 16,
            Self::UndeadBomber => 17,
            Self::Warlock => 18,
            Self::HellBoomer => 19,
            Self::SoulCatcher => 20,
            Self::HellBigGuy => 21,
            Self::LostSoul => 22,
            Self::AlienFaceHugger => 23,
            Self::AlienXenomorph => 24,
            Self::AlienBrute => 25,
            Self::AlienMelter => 26,
            Self::AlienMosquito => 27,
            Self::Pig => 28,
            Self::Villager(look) => {
                // Pack person (0..63) + armed bit into 128..=255.
                128u8 | ((look.person.min(63) as u8) << 1) | u8::from(look.armed)
            }
        }
    }

    /// Decodes a wire tag produced by [`Self::to_u8`].
    pub fn from_u8(tag: u8) -> Self {
        if (tag & 128) != 0 {
            let person = ((tag & 0x7E) >> 1) as usize;
            let armed = (tag & 1) != 0;
            return Self::Villager(crate::villagers::Look { person, armed });
        }
        match tag {
            1 => Self::Suicide,
            2 => Self::SuicideBig,
            3 => Self::RiotShield,
            4 => Self::BigGuy,
            5 => Self::Scout,
            6 => Self::Dog,
            7 => Self::MegaDog,
            8 => Self::Grenadier,
            9 => Self::Bazooka,
            10 => Self::Jetpack,
            11 => Self::JetpackBazooka,
            12 => Self::Snake,
            13 => Self::Agent,
            14 => Self::Skinless,
            15 => Self::Undead,
            16 => Self::HellDog,
            17 => Self::UndeadBomber,
            18 => Self::Warlock,
            19 => Self::HellBoomer,
            20 => Self::SoulCatcher,
            21 => Self::HellBigGuy,
            22 => Self::LostSoul,
            23 => Self::AlienFaceHugger,
            24 => Self::AlienXenomorph,
            25 => Self::AlienBrute,
            26 => Self::AlienMelter,
            27 => Self::AlienMosquito,
            28 => Self::Pig,
            _ => Self::Regular,
        }
    }

    pub fn is_alien(self) -> bool {
        matches!(
            self,
            Self::AlienFaceHugger
                | Self::AlienXenomorph
                | Self::AlienBrute
                | Self::AlienMelter
                | Self::AlienMosquito
        )
    }

    /// `playerNum` -2 of `Alien.Start`: he fights the soldiers as well as the heroes.
    pub fn is_enemy_of_mooks(self) -> bool {
        self.is_alien() && self != Self::AlienMosquito
    }

    /// `MookDog` and `HellDog`.
    pub fn is_dog(self) -> bool {
        matches!(self, Self::Dog | Self::MegaDog | Self::HellDog)
    }

    pub fn is_bomber(self) -> bool {
        matches!(self, Self::Suicide | Self::SuicideBig | Self::UndeadBomber)
    }

    /// `Unit.IsHeavy`.
    pub fn is_heavy(self) -> bool {
        self.is_big_guy() || self.is_boomer() || self == Self::SuicideBig
    }

    /// `MookBigGuy` and its subclass.
    pub fn is_big_guy(self) -> bool {
        matches!(self, Self::BigGuy | Self::HellBigGuy)
    }

    /// `MookHellBoomer` and its subclass.
    pub fn is_boomer(self) -> bool {
        matches!(self, Self::HellBoomer | Self::SoulCatcher)
    }

    /// `Unit.CanBeThrown` of a `Mook`.
    pub(crate) fn can_be_thrown(self) -> bool {
        !self.is_heavy() && !matches!(self, Self::AlienBrute | Self::AlienXenomorph | Self::Pig)
    }

    /// `Mook.canTumble`.
    pub(super) fn tumbles_over(self) -> bool {
        self.lands_on_face() || self == Self::RiotShield
    }

    /// `Mook.canLandOnFace`. The others hop once after a throw and go on.
    pub(super) fn lands_on_face(self) -> bool {
        !matches!(
            self,
            Self::RiotShield
                | Self::Scout
                | Self::Dog
                | Self::MegaDog
                | Self::HellDog
                | Self::AlienMelter
                | Self::AlienMosquito
                | Self::LostSoul
        )
    }

    pub fn is_hoverer(self) -> bool {
        matches!(
            self,
            Self::Jetpack | Self::JetpackBazooka | Self::AlienMosquito
        )
    }

    /// Running speed in px/s: calm, alerted, and frightened or burning
    /// (`speed` of the prefab and its changes in `AnimateRunning`).
    pub(crate) fn run_speeds(self) -> (f32, f32, f32) {
        match self {
            Self::Regular
            | Self::RiotShield
            | Self::Grenadier
            | Self::Bazooka
            | Self::Jetpack
            | Self::JetpackBazooka
            | Self::Agent
            | Self::Undead
            | Self::Warlock
            | Self::Pig => (70.0, 70.0, 70.0),
            Self::BigGuy | Self::HellBigGuy => (40.0, 40.0, 40.0),
            Self::HellBoomer | Self::SoulCatcher => (20.0, 20.0, 20.0),
            Self::LostSoul => (25.0, 25.0, 25.0),
            // [`Led::gait`] tells how fast he is after an alert.
            Self::Scout => (80.0, 80.0, 80.0),
            Self::Suicide | Self::SuicideBig | Self::UndeadBomber | Self::Skinless => {
                (90.0, 140.0, 90.0)
            }
            Self::Dog | Self::MegaDog | Self::HellDog => (100.0, 155.0, 70.0),
            Self::AlienFaceHugger | Self::Snake => (90.0, 135.0, 63.0),
            Self::AlienXenomorph => (90.0, 120.0, 63.0),
            Self::AlienMelter => (45.0, 150.0, 31.5),
            Self::AlienMosquito => (60.0, 79.8, 60.0),
            // `BruteHunt::pace` adds the charge.
            Self::AlienBrute => (33.0, 33.0, 33.0),
            Self::Villager(_) => (80.0, 80.0, 80.0),
        }
    }

    /// `MookDog` and the aliens built on it draw their own running frames
    /// without `CreateFootPoofEffect`.
    pub(super) fn kicks_dust(self) -> bool {
        !matches!(
            self,
            Self::Dog
                | Self::MegaDog
                | Self::HellDog
                | Self::AlienFaceHugger
                | Self::AlienXenomorph
                | Self::AlienBrute
                | Self::AlienMelter
        )
    }

    /// Running cycle: frame time, frame count, sheet row, and frames per dust
    /// puff. Only the shield mook's prefab has `useNewFrames` off
    /// (`TestVanDammeAnim.AnimateRunning`). The aliens that climb look different
    /// when they hunt.
    pub(crate) fn run_cycle(self, hurries: bool) -> (f32, i32, usize, i32) {
        match self {
            Self::AlienXenomorph if hurries => (0.02225, 12, 3, 4),
            Self::AlienXenomorph => (0.045, 12, 1, 4),
            Self::AlienFaceHugger | Self::Snake | Self::AlienMelter if hurries => (0.025, 8, 3, 4),
            Self::AlienFaceHugger | Self::Snake | Self::AlienMelter => (0.033, 8, 1, 4),
            Self::Dog | Self::MegaDog | Self::HellDog if hurries => (0.025, 8, 3, 4),
            Self::Dog | Self::MegaDog | Self::HellDog => (0.033, 8, 1, 4),
            Self::RiotShield => (0.045, 4, 0, 2),
            Self::HellBoomer | Self::SoulCatcher => (0.1, 8, 1, 4),
            _ => (0.025, 8, 1, 4),
        }
    }

    /// Running cycle of a panicking or a burning enemy: frame time, first
    /// column, frame count, and sheet row (`AnimateRunning` of `Mook` and its
    /// subclasses).
    pub(super) fn panic_cycle(self, burning: bool) -> (f32, i32, i32, usize) {
        match self {
            Self::Dog
            | Self::MegaDog
            | Self::HellDog
            | Self::AlienFaceHugger
            | Self::Snake
            | Self::AlienXenomorph
            | Self::AlienBrute
            | Self::AlienMelter => (0.04, 0, 8, 1),
            Self::Suicide | Self::SuicideBig if burning => (0.04, 21, 8, 0),
            Self::SuicideBig => (0.044455, 21, 8, 0),
            _ if self.is_heavy() => (0.044455, 13, 4, 0),
            Self::Scout => (0.044455, 21, 4, 0),
            Self::Skinless if burning => (0.04, 21, 4, 0),
            Self::UndeadBomber if burning => (0.04, 21, 4, 0),
            _ => (0.044455, 21, 8, 0),
        }
    }

    /// Only these prefabs have an enabled gun renderer: it draws the arms with
    /// the weapon. The other enemies have their arms in the body sheet.
    pub(crate) fn has_gun_sprite(self) -> bool {
        matches!(
            self,
            Self::Regular
                | Self::Bazooka
                | Self::Jetpack
                | Self::JetpackBazooka
                | Self::Agent
                | Self::BigGuy
                | Self::HellBigGuy
                | Self::RiotShield
                | Self::Skinless
                | Self::Undead
        )
    }

    /// `MookTrooper` and its subclasses. They carry the weapon upright until the
    /// alert.
    pub(crate) fn is_trooper(self) -> bool {
        matches!(
            self,
            Self::Regular
                | Self::Bazooka
                | Self::Jetpack
                | Self::JetpackBazooka
                | Self::Agent
                | Self::Undead
        )
    }

    /// Cell width of the gun sheet and the shift of the sprite towards the
    /// facing side (`SpriteSM` of `gunSprite`).
    pub(crate) fn gun_dims(self) -> (f32, f32) {
        match self {
            Self::BigGuy | Self::HellBigGuy => (36.0, 4.0),
            _ => (32.0, 0.0),
        }
    }

    /// First column and row of the twelve dancing frames
    /// (`dancingFramesSheetPosition`).
    pub(super) fn dance_cell(self) -> (i32, usize) {
        match self {
            Self::Regular
            | Self::RiotShield
            | Self::Jetpack
            | Self::JetpackBazooka
            | Self::Agent
            | Self::Skinless => (15, 13),
            Self::Undead => (15, 12),
            Self::UndeadBomber => (15, 11),
            Self::Bazooka => (0, 12),
            Self::Warlock => (0, 13),
            Self::BigGuy | Self::SuicideBig | Self::HellBigGuy | Self::AlienXenomorph => (0, 6),
            Self::Scout => (0, 9),
            Self::Grenadier => (20, 11),
            Self::HellBoomer | Self::SoulCatcher => (20, 6),
            Self::LostSoul => (0, 14),
            Self::Suicide | Self::AlienMosquito => (0, 14),
            Self::Dog | Self::HellDog | Self::AlienMelter => (0, 10),
            Self::MegaDog => (0, 7),
            Self::AlienFaceHugger | Self::Snake => (10, 6),
            Self::AlienBrute => (0, 7),
            // Only his body is of this kind. A pig has no such frames.
            Self::Villager(_) | Self::Pig => (0, 0),
        }
    }

    /// Body cell in the air (`TestVanDammeAnim.AnimateActualJumpingFrames`).
    pub(super) fn jump_cell(self, vel: Vec2, frame: i32) -> (usize, usize) {
        let rising = vel.y > 20.0;
        match self {
            Self::RiotShield => (if rising { 1 } else { 2 }, 0),
            Self::HellBoomer | Self::SoulCatcher => (12, 0),
            Self::AlienFaceHugger | Self::Snake | Self::AlienMelter => {
                (frame.clamp(0, 7) as usize, 2)
            }
            Self::AlienBrute | Self::AlienMosquito => ((frame.max(0) % 4) as usize, 2),
            _ => {
                let first = match (vel.x.abs() > 50.0, rising) {
                    (true, true) => 0,
                    (true, false) => 3,
                    (false, true) => 6,
                    (false, false) => 9,
                };
                (first + (frame.max(0) % 3) as usize, 2)
            }
        }
    }

    /// The clips of his own `SoundHolder` in place of the sounds of a mook.
    pub(crate) fn voice(self, sfx: Sfx) -> Sfx {
        match (self, sfx) {
            (Self::Undead | Self::UndeadBomber, Sfx::MookAlert) => Sfx::UndeadAlert,
            (Self::Undead | Self::UndeadBomber, Sfx::MookPanic) => Sfx::UndeadPanic,
            (Self::Undead | Self::UndeadBomber, Sfx::MookDeath) => Sfx::UndeadDeath,
            (Self::Undead | Self::UndeadBomber, Sfx::MookConfused) => Sfx::UndeadConfused,
            (Self::Undead | Self::UndeadBomber, Sfx::MookMocks) => Sfx::UndeadMocks,
            (Self::Suicide | Self::RiotShield, Sfx::MookMocks) => Sfx::SuicideMocks,
            (Self::BigGuy | Self::SuicideBig, Sfx::MookConfused) => Sfx::BigGuyConfused,
            (Self::BigGuy | Self::SuicideBig, Sfx::MookMocks) => Sfx::BigGuyMocks,
            (Self::Grenadier, Sfx::MookConfused) => Sfx::GrenadierConfused,
            (Self::Grenadier, Sfx::MookMocks) => Sfx::GrenadierMocks,
            (Self::Skinless, Sfx::MookAlert) => Sfx::SkinlessAlert,
            (Self::Skinless, Sfx::MookConfused) => Sfx::SkinlessConfused,
            (Self::Warlock, Sfx::MookAlert) => Sfx::WarlockAlert,
            (Self::Warlock, Sfx::MookConfused) => Sfx::WarlockConfused,
            (Self::Warlock, Sfx::MookPanic) => Sfx::WarlockPanic,
            (Self::Warlock, Sfx::MookDeath) => Sfx::WarlockDeath,
            (Self::HellBoomer | Self::SoulCatcher, Sfx::MookPanic) => Sfx::BoomerPanic,
            (Self::HellBoomer | Self::SoulCatcher, Sfx::MookDeath) => Sfx::BoomerDeath,
            (Self::HellBoomer | Self::SoulCatcher, Sfx::MookConfused) => Sfx::BoomerConfused,
            (Self::HellBigGuy, Sfx::MookConfused) => Sfx::HellBruteConfused,
            (Self::HellBigGuy, Sfx::MookAlert) => Sfx::HellBruteAlert,
            (Self::HellBigGuy, Sfx::MookMocks) => Sfx::BigGuyMocks,
            (Self::HellBigGuy, Sfx::MookPanic) => Sfx::HellBrutePanic,
            (Self::HellBigGuy, Sfx::MookDeath) => Sfx::HellBruteDeath,
            (Self::LostSoul, Sfx::MookAlert) => Sfx::LostSoulAlert,
            (Self::LostSoul, Sfx::MookPanic) => Sfx::LostSoulPanic,
            (Self::LostSoul, Sfx::MookDeath) => Sfx::LostSoulDeath,
            (Self::Dog | Self::MegaDog, Sfx::MookAlert) => Sfx::DogAlert,
            (Self::Dog | Self::MegaDog, Sfx::MookConfused) => Sfx::DogConfused,
            (Self::Dog | Self::MegaDog, Sfx::Melee) => Sfx::DogBite,
            (Self::Dog | Self::MegaDog, Sfx::MookPanic) => Sfx::DogPanic,
            (Self::Dog | Self::MegaDog, Sfx::MookDeath) => Sfx::DogDeath,
            (Self::HellDog, Sfx::MookAlert) => Sfx::HellDogAlert,
            (Self::HellDog, Sfx::MookConfused) => Sfx::HellDogConfused,
            (Self::HellDog, Sfx::MookMocks) => Sfx::HellDogMocks,
            (Self::HellDog, Sfx::Melee) => Sfx::HellDogBite,
            (Self::HellDog, Sfx::MookPanic) => Sfx::HellDogPanic,
            (Self::HellDog, Sfx::MookDeath) => Sfx::HellDogDeath,
            (Self::AlienFaceHugger, Sfx::MookAlert) => Sfx::HuggerAlert,
            (Self::AlienFaceHugger, Sfx::MookConfused) => Sfx::HuggerConfused,
            (Self::AlienFaceHugger, Sfx::MookPanic) => Sfx::HuggerPanic,
            (Self::AlienFaceHugger, Sfx::MookDeath) => Sfx::HuggerDeath,
            (Self::AlienMelter, Sfx::MookAlert) => Sfx::MelterAlert,
            (Self::AlienMelter, Sfx::MookConfused) => Sfx::MelterConfused,
            (Self::AlienMelter, Sfx::MookPanic) => Sfx::MelterPanic,
            (Self::AlienMelter, Sfx::MookDeath) => Sfx::MelterDeath,
            (Self::AlienMelter, Sfx::GibSplat) => Sfx::MelterHit,
            (Self::AlienMelter, Sfx::HuggerDrop) => Sfx::MelterDrop,
            (Self::AlienXenomorph, Sfx::MookAlert) => Sfx::XenoAlert,
            (Self::AlienXenomorph, Sfx::MookConfused) => Sfx::XenoConfused,
            (Self::AlienXenomorph, Sfx::MookPanic) => Sfx::XenoPanic,
            (Self::AlienXenomorph, Sfx::Melee) => Sfx::XenoBite,
            (Self::AlienXenomorph, Sfx::MookDeath) => Sfx::XenoDeath,
            (Self::AlienXenomorph, Sfx::GibSplat) => Sfx::XenoHit,
            (Self::AlienBrute, Sfx::MookConfused) => Sfx::BruteConfused,
            (Self::Pig, Sfx::MookPanic) => Sfx::PigPanic,
            (Self::Pig, Sfx::MookDeath) => Sfx::PigDeath,
            _ => sfx,
        }
    }

    /// `dizzieSounds`.
    pub(super) fn moan(self) -> Option<Sfx> {
        match self {
            Self::Regular
            | Self::Bazooka
            | Self::Grenadier
            | Self::Jetpack
            | Self::RiotShield
            | Self::Suicide
            | Self::Scout
            | Self::Skinless => Some(Sfx::MookDizzy),
            Self::Undead | Self::UndeadBomber => Some(Sfx::UndeadDizzy),
            Self::BigGuy | Self::SuicideBig => Some(Sfx::BigGuyDizzy),
            Self::HellBigGuy => Some(Sfx::HellBruteDizzy),
            Self::HellBoomer | Self::SoulCatcher => Some(Sfx::BoomerDizzy),
            Self::HellDog => Some(Sfx::HellDogDizzy),
            Self::LostSoul => Some(Sfx::LostSoulDizzy),
            Self::Warlock => Some(Sfx::WarlockDizzy),
            _ => None,
        }
    }

    /// `jumpForce` of a dog.
    pub(super) fn pounce(self) -> f32 {
        if self == Self::MegaDog { 184.0 } else { 160.0 }
    }

    /// `PlayJumpSound` of those who leap at the hero.
    pub(crate) fn leap_cry(self) -> Sfx {
        match self {
            Self::Dog | Self::MegaDog => Sfx::DogLeap,
            Self::HellDog => Sfx::HellDogJump,
            _ => Sfx::MookAlert,
        }
    }

    /// `TestVanDammeAnim.PlaySpecialSound` (`EnemyActionType.PlaySpecialSound`).
    pub(crate) fn special_sound(self) -> Sfx {
        match self {
            Self::UndeadBomber => Sfx::BomberCharge,
            Self::Suicide | Self::SuicideBig => Sfx::SuicideScream,
            Self::Skinless => Sfx::SkinlessScream,
            Self::Dog | Self::MegaDog => Sfx::DogLeap,
            Self::HellDog => Sfx::HellDogJump,
            _ => self.voice(Sfx::MookAlert),
        }
    }

    /// `health` of the enemy prefab.
    pub(crate) fn health(self) -> i32 {
        match self {
            Self::Dog | Self::AlienFaceHugger | Self::Snake => 1,
            Self::Bazooka | Self::JetpackBazooka => 4,
            Self::AlienXenomorph => 5,
            Self::Agent => 10,
            Self::Grenadier | Self::MegaDog => 15,
            Self::BigGuy | Self::SuicideBig | Self::HellBoomer | Self::SoulCatcher => 25,
            Self::HellBigGuy => 40,
            Self::AlienBrute => 100,
            _ => 3,
        }
    }

    /// `width` and `height` of the enemy prefab.
    pub(crate) fn unit_size(self) -> Vec2 {
        match self {
            Self::BigGuy | Self::SuicideBig => Vec2::new(12.0, 12.5),
            Self::Grenadier => Vec2::new(12.0, 11.0),
            Self::HellBigGuy => Vec2::new(8.0, 12.5),
            Self::AlienXenomorph => Vec2::new(8.0, 11.0),
            Self::HellBoomer | Self::SoulCatcher => Vec2::new(8.0, 15.0),
            Self::AlienBrute => Vec2::new(25.0, 16.0),
            _ => Vec2::new(8.0, 6.0),
        }
    }

    /// `halfWidth` of those who keep a greater distance from walls than
    /// [`MOOK_HALF`].
    pub(crate) fn half_width(self) -> Option<f32> {
        match self {
            Self::AlienBrute => Some(BRUTE_HALF_WIDTH),
            Self::MegaDog => Some(10.0),
            _ => None,
        }
    }

    /// Half of the box between the walls. `AlienClimber.Start` lowers
    /// `headHeight`.
    pub(crate) fn half(self) -> Vec2 {
        match self {
            Self::AlienFaceHugger | Self::Snake | Self::AlienXenomorph | Self::AlienMelter => {
                Vec2::new(MOOK_HALF.x, 7.5)
            }
            _ => MOOK_HALF,
        }
    }

    /// `standingHeadHeight`.
    pub(super) fn head_height(self) -> f32 {
        match self {
            Self::BigGuy
            | Self::SuicideBig
            | Self::HellBigGuy
            | Self::HellBoomer
            | Self::SoulCatcher => 26.0,
            Self::AlienBrute => 23.0,
            Self::MegaDog => 19.0,
            Self::AlienFaceHugger | Self::Snake | Self::AlienXenomorph | Self::AlienMelter => 12.0,
            _ => 18.0,
        }
    }

    pub fn frame_dims(self) -> (f32, f32, f32) {
        match self {
            Self::BigGuy | Self::SuicideBig | Self::HellBigGuy => (36.0, 32.0, SPRITE_OFFSET_Y),
            Self::HellBoomer | Self::SoulCatcher => (boomer::CELL, boomer::CELL, SPRITE_OFFSET_Y),
            Self::LostSoul => (32.0, 32.0, 8.0),
            Self::AlienXenomorph | Self::MegaDog => (48.0, 48.0, 23.0),
            Self::AlienBrute => (64.0, 64.0, 31.0),
            Self::Pig => (32.0, 32.0, 16.0),
            _ => (32.0, 32.0, SPRITE_OFFSET_Y),
        }
    }
}
