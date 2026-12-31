use super::super::*;
use crate::assets::bro_defs::{self, BroDef};
use crate::doodads::Blaze;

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
    SummonTwinBro,
}

pub fn special_kind(def: &BroDef) -> BroSpecialKind {
    match def.id {
        // 0 Rambro (Grenade), 2 Broracus (Cluster), 3 Brodell (Airstrike),
        // 4 BroHard (FlashBang), 9 Snake (Hologram+Teleport), 21 Broddock (Cluster),
        // 32 DirtyBrory (Molotov), 33 TankBro (callInTank Beacon),
        // 36 DemolitionBro (FreezeBomb), 39 Broffy (HolyWater),
        // 41 BroneyRoss (GrenadeSticky), 46 TollBroad (Cluster),
        // 47 TrentBroser (Airstrike)
        0 | 2 | 3 | 4 | 9 | 21 | 32 | 33 | 36 | 39 | 41 | 46 | 47 => BroSpecialKind::Grenade,
        1 => BroSpecialKind::DrunkRocketBarrage, // Brommando
        5 => BroSpecialKind::TurkeyBomb,         // MacBrover: explosive TURKEY decoy
        6 => BroSpecialKind::KatanaDash,         // Brade
        7 => BroSpecialKind::RemoteRocket,       // BroDredd: rocket_dredd homing
        8 => BroSpecialKind::Neuralyzer,         // BroInBlack (Brononymous): Neuralyzer
        10 => BroSpecialKind::MetalMode,         // Brominator: T-800 Metal Mode
        11 => BroSpecialKind::LockOnVolley,      // Brobocop: Auto-lock burst
        12 => BroSpecialKind::IndianaRevolver,   // Indiana: Revolver fan + indierope whip
        13 => BroSpecialKind::ChainsawRampage,   // Ash: Chainsaw Rampage
        15 => BroSpecialKind::SummonTwinBro,     // Boondock: Billy Connolly twin burst
        _ => BroSpecialKind::Grenade,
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

/// Child projectile kind spawned by a multi-wave [`ClusterWaves`] grenade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClusterChild {
    MolotovFire,
    Shrapnel,
}

/// Multi-wave cluster state attached to `GrenadeCluster` specials from
/// Broddock (`id = 21`) and Toll Broad (`id = 46`) (`GrenadeCluster.cs:10-41`).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ClusterWaves {
    pub left: u8,
    pub delay: f32,
    pub force_m: f32,
    pub child: ClusterChild,
}

/// `GrenadeMolotovFire`: a flame that flies out of a Molotov.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct MolotovFire {
    /// `flameCounter` and `flameCount`.
    pub(super) clock: f32,
    pub(super) flames: u32,
}

/// Decoy spawned by `GrenadeHologram`; fades out after 2 s.
#[derive(Component)]
pub struct HologramDecoy {
    pub timer: f32,
}

/// `BarrelBlock.Explode`: 12 to the enemies, and 1 more to everyone.
pub const BARREL_DAMAGE: i32 = 13;

/// Among the variants of the barrels: a pipe.
pub const PIPE_BLAST: usize = 5;

/// A barrel that blows up here (`BarrelBlock.Explode`).
#[derive(Component)]
pub struct BarrelExplosion {
    /// See [`TerrainGrid::roll_barrels`].
    pub variant: usize,
}

/// A blast after a delay (`ExplodingHeartCountDown`).
#[derive(Component)]
pub struct DelayExplosion {
    pub timer: f32,
    pub radius: f32,
    pub damage: i32,
    pub units: UnitBlast,
    pub blaze: Blaze,
}

/// Freeze pulse emitted by Demolition Bro's Freeze Bomb (`FreezeGrenade`).
#[derive(Message)]
pub struct FreezePulse {
    pub pos: Vec2,
    pub radius: f32,
}

/// Where a [`PanicPulse`] sends the enemies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flee {
    /// Away from the point of the pulse.
    Away,
    /// To the given side for every enemy.
    Side(f32),
    /// On in the direction in which the enemy walks (`runRandomDirection`).
    Onward,
}

/// Frightens the enemies around a point (`Map.PanicUnits`). Walls do not
/// protect from it.
#[derive(Message, Clone, Copy, Debug)]
pub struct PanicPulse {
    pub pos: Vec2,
    /// `xRange` and `yRange`; the size of the enemy is added to them.
    pub reach: Vec2,
    pub flee: Flee,
    pub time: f32,
    /// `forgetPlayer`: a soldier who has seen the hero is calm afterwards.
    pub forgets: bool,
}

/// `Map.HitProjectiles` of an attack without a bullet: it damages the enemy
/// missiles in a box. Without a `delay` a destroyed one explodes at once.
#[derive(Message, Clone, Copy, Debug)]
pub struct MissileHit {
    pub pos: Vec2,
    pub reach: Vec2,
    pub damage: i32,
    pub delay: f32,
}

pub(crate) fn emit_missile_hit(
    out: &mut Option<ResMut<Messages<MissileHit>>>,
    pos: Vec2,
    reach: Vec2,
    damage: i32,
    delay: f32,
) {
    if let Some(msgs) = out.as_deref_mut() {
        msgs.write(MissileHit {
            pos,
            reach,
            damage,
            delay,
        });
    }
}

pub(crate) fn emit_panic(
    out: &mut Option<ResMut<Messages<PanicPulse>>>,
    pos: Vec2,
    reach: Vec2,
    flee: Flee,
    (time, forgets): (f32, bool),
) {
    if let Some(msgs) = out.as_deref_mut() {
        msgs.write(PanicPulse {
            pos,
            reach,
            flee,
            time,
            forgets,
        });
    }
}

/// `Grenade.RunWarnings`: in the last half second of the fuse the enemies run
/// on in their own direction, sometimes over the grenade.
pub(crate) fn warn_of_grenade(out: &mut Option<ResMut<Messages<PanicPulse>>>, pos: Vec2) {
    emit_panic(out, pos, Vec2::splat(28.0), Flee::Onward, (0.9, false));
}

/// Bronnar Jensen's drivable RC Explosive Buggy (`Dolph_Buggy_anim`, 32×32,
/// `RemoteControlExplosiveCar.cs:1-113`).
#[derive(Component)]
pub struct RemoteControlCar {
    pub vel: Vec2,
    pub dir: f32,
    pub life: f32,
    pub anim_time: f32,
    pub noise_delay: f32,
    pub grounded: bool,
    pub jump_hold: f32,
    pub was_jump: bool,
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

#[derive(Message, Clone, Copy, Debug, Default)]
pub struct Explosion {
    pub pos: Vec2,
    /// Of what it shows, digs, and breaks.
    pub radius: f32,
    pub damage: i32,
    /// `DamageType.Fire` of its `DamageGround`: wood catches fire instead of breaking.
    pub is_fire: bool,
    /// By default it touches nobody.
    pub units: UnitBlast,
}

/// What `Map.ExplodeUnits` does to the units: it hurts the enemies nearby, and it throws
/// the others and the heroes whom it does not hurt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UnitBlast {
    /// How near the middle of a unit must be.
    pub range: f32,
    /// `killRange`: nearer than that it hurts the enemies.
    pub kill: f32,
    pub force: f32,
    /// `yI`.
    pub lift: f32,
    /// How far its middle is above that of the [`Explosion`].
    pub rise: f32,
    /// The hero is its `damageSender`, whom it throws only within `killRange`.
    pub is_own: bool,
    /// `DamageType.Fire`: it sets the enemies alight.
    pub is_fire: bool,
    /// `DamageType.Plasma`: whomever it hurts blows up a moment later, too.
    pub is_plasma: bool,
}

impl UnitBlast {
    /// In the order of `Map.ExplodeUnits`.
    pub const fn new(range: f32, kill: f32, force: f32, lift: f32) -> Self {
        Self {
            range,
            kill,
            force,
            lift,
            rise: 0.0,
            is_own: false,
            is_fire: false,
            is_plasma: false,
        }
    }

    pub const fn raised(self, rise: f32) -> Self {
        Self { rise, ..self }
    }

    pub const fn own(self) -> Self {
        Self {
            is_own: true,
            ..self
        }
    }

    pub const fn fiery(self) -> Self {
        Self {
            is_fire: true,
            ..self
        }
    }

    pub const fn charging(self) -> Self {
        Self {
            is_plasma: true,
            ..self
        }
    }

    /// How a blast at `pos` throws a hero whom it does not hurt.
    pub fn force_on_hero(&self, pos: Vec2, feet: Vec2) -> Option<Vec2> {
        let way = feet + HERO_MIDDLE - Vec2::Y * self.rise - pos;
        let force = way / way.length().max(65.0) * self.force + Vec2::Y * self.lift;
        let reach = if self.is_own { self.kill } else { self.range };
        (way.length() < reach && self.force > 0.0).then_some(force)
    }
}

/// `Map.ExplodeUnits` of the end of a vehicle: it touches only the units and hurts only
/// the enemies.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct WreckBlast {
    pub pos: Vec2,
    pub damage: i32,
    pub units: UnitBlast,
    /// `GiveHeroesDeathGrace`.
    pub gives_grace: bool,
}

impl WreckBlast {
    pub const fn giving_grace(self) -> Self {
        Self {
            gives_grace: true,
            ..self
        }
    }
}

/// Hostile explosion emitted by enemy bombers (`MookSuicide.cs:204-260`) that
/// damages tanks and kills the hero unless invulnerable.
#[derive(Message, Clone, Copy, Debug)]
pub struct EnemyExplosion {
    pub pos: Vec2,
    pub radius: f32,
    pub damage: i32,
}

/// `MookSuicide.MakeEffects` and `MookJetpack.Explode`, from his feet.
pub const BOMBER_BLAST: UnitBlast = UnitBlast::new(40.0, 40.0, 800.0, 300.0);

/// `unit.height / 2` of every hero and villager, from the feet.
pub const HERO_MIDDLE: Vec2 = Vec2::new(0.0, 3.0);

/// `blastForce` of all grenades.
pub const GRENADE_FORCE: f32 = 50.0;
/// `yI` of `Map.ExplodeUnits` in `Grenade.Death`.
pub const GRENADE_LIFT: f32 = 400.0;

/// `Grenade.Death` in the middle of its [`Explosion`]: how it looks and sounds.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct GrenadeBlast {
    pub pos: Vec2,
    pub radius: f32,
    /// `friendlyFire`: it strikes the enemies near it twice, and those farther away once.
    pub is_evil: bool,
}

/// `Grenade.Death` of a hero's grenade.
pub(crate) fn blow_up_grenade(
    booms: &mut MessageWriter<Explosion>,
    grenades: &mut Option<ResMut<Messages<GrenadeBlast>>>,
    boom: Explosion,
    lift: f32,
) {
    let units = UnitBlast::new(boom.radius * 1.3, boom.radius, GRENADE_FORCE, lift);
    booms.write(Explosion {
        units: units.own(),
        ..boom
    });
    if let Some(grenades) = grenades.as_deref_mut() {
        grenades.write(GrenadeBlast {
            pos: boom.pos,
            radius: boom.radius,
            is_evil: false,
        });
    }
}

/// Blue plasma sonic explosion emitted by Bro in Black's `NoisyCricket`.
#[derive(Message, Clone, Copy, Debug)]
pub struct NoisyExplosion(pub Explosion);

/// A blast that covers the units in acid.
#[derive(Message, Clone, Copy, Debug)]
pub struct AcidExplosion {
    pub blast: Explosion,
    /// How near the heroes must be.
    pub heroes: f32,
    /// Its middle for the ground, the range of `MapController.DamageGround`, and
    /// the damage.
    pub ground: (Vec2, f32, i32),
}

/// The middle of a pipe that blows up. It digs less than any other blast.
#[derive(Message, Clone, Copy, Debug)]
pub struct PipeBlast(pub Vec2);
