use bevy::prelude::*;

use super::{Z_VFX, Z_VFX_STEP};
use crate::assets::decor_prefabs::{Bit, Bits};

/// Terrain block material for `Block.EffectsDestroyed` / `BridgeBlock.EffectsDestroyed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockDebrisKind {
    Dirt,
    Stone,
    Wood,
}

/// Dust sheets of `EffectsController`: running, jumping, landing, and dash puffs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DustKind {
    Foot,
    Jump,
    Land,
    Dash,
}

/// Fall speed that raises landing dust (`TestVanDammeAnim.Land`).
pub const LAND_DUST_MIN_FALL: f32 = 70.0;
/// The one that shakes the grass ([`VfxEvent::HardLanding`]).
pub const HARD_LANDING: f32 = 100.0;

pub fn foot_dust(pos: Vec2, vel: Vec2, bloody: bool) -> VfxEvent {
    VfxEvent::Dust {
        kind: DustKind::Foot,
        pos,
        vel,
        flip: false,
        bloody,
    }
}

/// Dust kicked backwards by a stride (`AnimateActualNewRunningFrames`).
pub fn run_dust(feet: Vec2, facing: f32, bloody: bool) -> VfxEvent {
    foot_dust(
        feet + Vec2::new(0.0, 2.0),
        Vec2::new(-60.5 * facing, 1.0),
        bloody,
    )
}

/// Dust of a jump or a landing: it blows against the motion of a unit that moves
/// faster than 30 px/s.
pub fn puff_dust(kind: DustKind, feet: Vec2, vel_x: f32, facing: f32, bloody: bool) -> VfxEvent {
    VfxEvent::Dust {
        kind,
        pos: feet,
        vel: Vec2::ZERO,
        flip: vel_x.abs() >= 30.0 && facing > 0.0,
        bloody,
    }
}

/// Dust of a starting dash (`CreateDashPoofEffect_Local`): it turns with a bro
/// who already moves.
pub fn dash_dust(feet: Vec2, vel_x: f32, facing: f32) -> VfxEvent {
    VfxEvent::Dust {
        kind: DustKind::Dash,
        pos: feet,
        vel: Vec2::ZERO,
        flip: vel_x.abs() >= 1.0 && facing < 0.0,
        bloody: false,
    }
}

/// A doodad with a `gibHolderPrefab`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Breakable {
    SawBlade,
    /// Of a `MookDoorSliding`.
    DoorLeaf,
    Beehive,
    Cross,
    Egg,
    /// The rest of an egg after so many quarter turns to the left.
    OpenEgg(i32),
    /// Of a pipe of the aliens.
    Mouth,
    /// Of a `ProctolSpike`.
    Bone(crate::bone_trap::Stain),
    Helicopter,
}

/// Combat visual effect requests dispatched from gameplay systems.
#[derive(Message, Clone, Copy, Debug)]
pub enum VfxEvent {
    /// `TestVanDammeAnim.CreateGibEffects`: an enemy flies apart. `vel` is his
    /// speed and the force of the blow.
    Gibs {
        kind: crate::doodads::MookKind,
        headless: bool,
        feet: Vec2,
        vel: Vec2,
        crushed: bool,
    },
    /// The head of an enemy flies off (`decapitationGib`).
    Head {
        kind: crate::doodads::MookKind,
        feet: Vec2,
        vel: Vec2,
    },
    /// `EffectsController.CreateBloodParticles`.
    Blood {
        kind: crate::doodads::MookKind,
        pos: Vec2,
        count: u8,
        force: f32,
        vel: Vec2,
    },
    /// `EffectsController.CreateBloodParticles(BloodColor.Sewerage, ...)`
    /// (`PoopParticlesBig`/`Small`/`Dots` from City sewers).
    Sewage {
        pos: Vec2,
        count: u8,
        force: f32,
        vel: Vec2,
    },
    /// `EffectsController.CreateBloodGushEffect`: `vel` is the speed of the bullet.
    BloodGush {
        kind: crate::doodads::MookKind,
        pos: Vec2,
        vel: Vec2,
        /// Of a unit: with drops, and with stains on the back wall.
        is_wound: bool,
    },
    /// `Block.Bloody`: blood on one side of a block. `fully`: the whole side.
    StainBlock {
        cell: (i32, i32),
        side: crate::stains::Side,
        kind: crate::doodads::MookKind,
        fully: bool,
        /// `DecalInfo.position`: where a drop has hit the block.
        drop: Option<f32>,
    },
    /// `TestVanDammeAnim.Land` of somebody faster than 100 px/s. [`crate::grass`] tells
    /// whether one hears the ground or the leaves.
    HardLanding {
        feet: Vec2,
        who: crate::footsteps::Walker,
    },
    /// `EffectsController.SprayBlood`: blood on every block around.
    BloodBlast {
        kind: crate::doodads::MookKind,
        feet: Vec2,
    },
    /// `EffectsController.CreateBloodParticlesDrip`.
    BloodDrip {
        kind: crate::doodads::MookKind,
        pos: Vec2,
    },
    /// `EffectsController.CreateWaterDrip`.
    WaterDrip {
        pos: Vec2,
    },
    /// Drop of a tired bro (`BroBase.CreateSweatParticle`, `waterParticlesDrip`):
    /// `vel` is the velocity of the bro.
    Sweat {
        pos: Vec2,
        vel: Vec2,
    },
    Explosion {
        pos: Vec2,
        radius: f32,
    },
    /// `FullScreenFlashEffect.FlashHot`: the whole picture glows for a moment.
    HotFlash {
        pos: Vec2,
        strength: f32,
    },
    /// `FullScreenFlashEffect.FlashLightning`.
    Lightning {
        strength: f32,
    },
    /// Per-tile destruction shower (`Block.EffectsDestroyed` / `BridgeBlock.EffectsDestroyed`):
    /// 25 dirt/stone particles (dots + 4x4 clods) or 24 wood splinters per destroyed tile!
    BlockDestroyed {
        pos: Vec2,
        kind: BlockDebrisKind,
        blast_origin: Vec2,
    },
    NoisyExplosion {
        pos: Vec2,
        radius: f32,
    },
    NoisyBeamSegment {
        pos: Vec2,
        frame_time: f32,
    },
    NoisyMuzzleKick {
        pos: Vec2,
        facing: f32,
    },
    ShellCasing {
        pos: Vec2,
        facing: f32,
    },
    /// `Rambro.FireWeapon` exact `MachineGunShell` `Shrapnel` ejection:
    /// high over-the-shoulder arc `(-80*dir ± 30, +170 ± 30)`, `500 px/s²`
    /// gravity, `2.0..3.0 s` lifetime, and 90° right-angle pixel tumbling.
    RambroShellCasing {
        pos: Vec2,
        facing: f32,
    },
    /// `Grenade.CreateWarningEffect` (`puff_WarningRed Bigger`, 32×32×6 @ 0.025 s).
    RedWarningPulse {
        pos: Vec2,
    },
    /// `EffectsController.CreateRedWarningDiamondHuge`, which moves with the grenade.
    RedWarningDiamond {
        pos: Vec2,
        vel: Vec2,
    },
    /// `EffectsController.CreateUndeadSelfReviveEffect` at the feet.
    UndeadRise {
        pos: Vec2,
    },
    /// `EffectsController.CreateSummonMagicParticle`.
    Magic {
        pos: Vec2,
        vel: Vec2,
    },
    /// `EffectsController.CreateSlimeTrailParticle`.
    SlimeTrail {
        pos: Vec2,
    },
    /// `EffectsController.CreateBackgroundFlameParticle`: behind the enemies.
    BackFlame {
        pos: Vec2,
    },
    /// The same before the neck of a bone worm.
    ThroatFlame {
        pos: Vec2,
    },
    /// The head of a bone worm flies apart around its joint.
    WormHead {
        pos: Vec2,
        angle: f32,
    },
    /// The flash of `EffectsController.CreateSlimeExplosionSmall`.
    SlimePop {
        pos: Vec2,
    },
    /// The flash of `EffectsController.CreateSlimeExplosion`.
    SlimeBlast {
        pos: Vec2,
    },
    /// `EffectsController.CreatePuffDisappearRingEffect`.
    PuffRing {
        pos: Vec2,
    },
    /// `EffectsController.CreatePuffDisappearEffect`.
    PuffDisappear {
        pos: Vec2,
    },
    /// Parts of a broken doodad: `force` throws them away from the middle.
    DoodadGibs {
        doodad: Breakable,
        pos: Vec2,
        force: Vec2,
        vel: Vec2,
    },
    /// `EffectsController.CreateSlimeParticles`, `CreateSparkParticles` and
    /// `CreateDustParticles`: tiny squares of one colour.
    Dots {
        color: Color,
        pos: Vec2,
        spread: Vec2,
        force: f32,
        vel: Vec2,
        count: u8,
    },
    /// `FlashBangExplosion.lightExplosion` (`WhiteBallsExplosion`, 40×64×21 @ 0.02223 s).
    FlashBangPuff {
        pos: Vec2,
    },
    PlasmaTrail {
        pos: Vec2,
    },
    RocketSmoke {
        pos: Vec2,
    },
    BloodBurst {
        pos: Vec2,
        count: u8,
        big: bool,
    },
    GibSplat {
        pos: Vec2,
        vel: Vec2,
    },
    BloodDrop {
        pos: Vec2,
        vel: Vec2,
    },
    WoodDebris {
        pos: Vec2,
    },
    CageDebris {
        pos: Vec2,
    },
    /// `EffectsController.CreateScrapParticles`.
    Scrap {
        pos: Vec2,
    },
    /// What flies away from a broken decoration.
    Bits {
        bits: Bits,
        pos: Vec2,
        spread: f32,
        force: f32,
        vel: Vec2,
    },
    /// One piece of a kind.
    Bit {
        bits: Bits,
        kind: usize,
        pos: Vec2,
        vel: Vec2,
    },
    TileChip {
        pos: Vec2,
        wood: bool,
        count: u8,
    },
    MuzzleFlash {
        pos: Vec2,
        facing: f32,
    },
    AlertBubble {
        pos: Vec2,
    },
    /// `ReactionBubble` with the question mark, `over` the middle of a unit.
    QuestionBubble {
        whom: Entity,
        over: f32,
    },
    FlamePuff {
        pos: Vec2,
    },
    /// `Mook.flames`: a flame on a burning enemy.
    BodyFlame {
        pos: Vec2,
    },
    BarrelSparks {
        pos: Vec2,
    },
    CeilingDebris {
        pos: Vec2,
        stone: bool,
    },
    /// Dark demonic smoke wisps released by `Satan.ShootOffEvilSpunk` /
    /// `EvilParticle` during fade-in and death disintegration.
    EvilSpunk {
        pos: Vec2,
        count: u8,
    },
    /// Standalone fullscreen space-warp shockwave ring (`DistortionWobbleRing`,
    /// used by Anderbro's `MakeDashBlast`).
    DistortionRing {
        pos: Vec2,
    },
    /// Rising dust plume emitted by `ExplosionGroundWave` (`CreateGroundExplodePoofEffect`).
    GroundWavePoof {
        pos: Vec2,
        height_loss: f32,
        giant: bool,
    },
    /// Dust raised by feet (`EffectsController.CreateFootPoofEffect`,
    /// `CreateJumpPoofEffect`, and `CreateLandPoofEffect`).
    Dust {
        kind: DustKind,
        pos: Vec2,
        vel: Vec2,
        flip: bool,
        bloody: bool,
    },
    /// Start of an air dash (`EffectsController.CreateAirDashPoofEffect`):
    /// `vel` drifts and turns it.
    AirDashPoof {
        pos: Vec2,
        vel: Vec2,
    },
    /// Yellow ring of a hit (`EffectsController.CreateProjectilePopEffect` and
    /// `CreateProjectileLargePopEffect`): 16x16x4 or 32x32x5 @ `0.0334 s`.
    ProjectilePop {
        pos: Vec2,
        large: bool,
    },
    /// Crisp white impact flash (`EffectsController.CreateProjectilePopWhiteEffect`).
    WhitePop {
        pos: Vec2,
    },
    /// Cyan electric spark burst emitted at `ElectricZap` impact points.
    ElectricSparks {
        pos: Vec2,
    },
    /// `FlameWallExplosion` cell puff (`FlameWallTestFlame{7,4rendered,5}`,
    /// 32×32, 20 frames @ `0.0234 s`, `SpriteSM.offset.y = +6`).
    FlameWallPuff {
        pos: Vec2,
        dir: i32,
        delay: f32,
        /// Of the brute of Hell.
        hellish: bool,
    },
    /// `sparkParticleFloat` at the tip of the baton.
    TazerSpark {
        pos: Vec2,
    },
    /// `EffectsController.CreateElectricShock` before an enemy.
    ElectricShock {
        pos: Vec2,
    },
    /// `EffectsController.CreateWhiteFlashPop`.
    WhiteFlash {
        pos: Vec2,
    },
    /// `ExplosionTearGas` before the units or behind them.
    TearGas {
        pos: Vec2,
        in_front: bool,
    },
    /// `FreezeExplosion` cell puff (`DemolitionSpecialSpread`,
    /// 16×16, 8 frames @ `0.045 s`, `SpriteSM.offset.y = +8`).
    FreezeSpreadPuff {
        pos: Vec2,
    },
    /// `MatildaTargettingWave` cell wave (`TargettingWaveEffect`,
    /// 16×64, 32 frames @ `0.011 s`, `rotateExplosionSprite = 1`).
    TargettingWavePuff {
        pos: Vec2,
        dir_col: i32,
        dir_row: i32,
    },
    /// Standalone arcing smoke-plume burst (`EffectsController.CreatePlumes`,
    /// e.g. `RemoteControlExplosiveCar.MakeEffects`: 5 plumes @ `360 px/s`).
    Plumes {
        pos: Vec2,
        count: u8,
        speed: f32,
    },
    /// Directed laser beam segment (`DoubleBroSeven.StepLaser` `LineRenderer`).
    LaserBeam {
        start: Vec2,
        end: Vec2,
        width: f32,
        color: Color,
    },
    /// Pink smoke plumes emitted by Tank Bro's `callInTank` beacon (`GrenadeAirstrike.MakeEffects`).
    PinkPlumes {
        pos: Vec2,
    },
    /// Expanding blast flash ring (`EffectsController.CreateExplosionRangePop`, used by `TankbroBazookaBlast`).
    ExplosionRangePop {
        pos: Vec2,
        radius: f32,
    },
}

/// Helper so gameplay systems can emit VFX without failing in minimal headless
/// unit tests that do not register `Messages<VfxEvent>`.
pub fn emit_vfx(out: &mut Option<ResMut<Messages<VfxEvent>>>, ev: VfxEvent) {
    if let Some(msgs) = out.as_deref_mut() {
        msgs.write(ev);
    }
}

/// One-shot horizontal sprite-sheet animation (explosions, smoke, blood burst,
/// muzzle flash, `!` alert bubble).
#[derive(Component)]
pub struct AnimatedVfx {
    pub frame_w: f32,
    pub frame_h: f32,
    pub start_frame: usize,
    pub frames: usize,
    pub frame_time: f32,
    pub delay: f32,
    pub elapsed: f32,
    pub vel: Vec2,
}

/// Slows the puff down with [`PUFF_DRAG`].
#[derive(Component)]
pub struct PuffDrag;

/// Ballistic particle (blood droplets, spinning gibs, dirt/grass/wood shrapnel).
#[derive(Component)]
pub struct DebrisParticle {
    pub vel: Vec2,
    pub spin: f32,
    pub life: f32,
    pub max_life: f32,
    pub half: Vec2,
    pub bounce: f32,
}

/// Short-lived rotated solid-color beam sprite (e.g. Bond's Laser Wrist Watch).
#[derive(Component, Clone, Copy, Debug)]
pub struct BeamFade {
    pub life: f32,
    pub max_life: f32,
}

/// Optional 2D sprite-sheet grid layout (`cols` columns per row) for
/// `AnimatedVfx` sheets like `PlumePuffAnim` (`32x32` = 4x4 of `8x8`).
#[derive(Component, Clone, Copy, Debug)]
pub struct GridSheet {
    pub cols: usize,
}

/// Optional arcing smoke-plume emitter attached to fast explosion shrapnel
/// (`EffectsController.CreatePlumes` -> `PlumePuffAnim` fire-to-smoke trails).
#[derive(Component, Clone, Copy, Debug)]
pub struct PlumeTrail {
    pub timer: f32,
    pub interval: f32,
}

/// Optional authentic `Shrapnel` override for Rambro's `MachineGunShell`
/// casings: `500 px/s²` gravity and crisp 90° right-angle rotation snapping
/// (`rotateAtRightAngles = true`, `Shrapnel.cs:251`).
#[derive(Component)]
pub struct RightAngleShrapnel {
    pub angle: f32,
    pub gravity: f32,
}

/// `Shrapnel.seeSawFalling` and `deathOnBounce`.
#[derive(Component)]
pub struct Leaf {
    swing: f32,
    pace: f32,
}

impl Leaf {
    pub(super) fn sway(&mut self, vel: &mut Vec2, dt: f32) {
        const SWAY: f32 = 300.0;
        *vel *= Vec2::ONE - Vec2::new(1.0, 2.0) * dt;
        self.swing += self.pace * dt;
        if vel.y < -8.0 {
            vel.x += self.swing.sin() * SWAY * dt;
        }
        if vel.y < 7.0 {
            vel.y -= (self.swing * 2.0).sin() * SWAY * dt;
        }
    }
}

pub(crate) fn next_unit(seed: &mut u32) -> f32 {
    if *seed == 0 {
        *seed = 0x4252_4F56;
    }
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*seed >> 8) as f32) / ((1u32 << 24) as f32)
}

pub(crate) fn next_z(seq: &mut u32, layer_bias: f32) -> f32 {
    let z = Z_VFX + layer_bias + ((*seq % 40_000) as f32) * Z_VFX_STEP;
    *seq = seq.wrapping_add(1);
    z
}

/// `Shrapnel.Launch`: one of the pictures in `strip`.
pub(crate) fn throw_bit(
    commands: &mut Commands,
    strip: &Handle<Image>,
    (bits, bit): (Bits, &Bit),
    at: Vec3,
    vel: Vec2,
    rng: &mut u32,
) {
    throw_bit_tinted(commands, strip, (bits, bit), at, vel, Color::WHITE, rng);
}

pub(crate) fn throw_bit_tinted(
    commands: &mut Commands,
    strip: &Handle<Image>,
    (bits, bit): (Bits, &Bit),
    at: Vec3,
    vel: Vec2,
    color: Color,
    rng: &mut u32,
) {
    let mut unit = || next_unit(rng);
    let life = (2.0 + unit()) * bit.life;
    let spin = (200.0 + unit() * 300.0) * bit.spin;
    let [left, top, w, h] = bit.rect;
    let sprite = Sprite {
        image: strip.clone(),
        rect: Some(Rect::new(left, top, left + w, top + h)),
        custom_size: Some(Vec2::new(w, h)),
        color,
        ..default()
    };
    let is_leaf = matches!(bits, Bits::Leaf | Bits::GrassLeaf | Bits::DryGrassLeaf);
    let debris = DebrisParticle {
        vel,
        spin: -vel.x.signum() * spin.to_radians(),
        life,
        max_life: life,
        half: Vec2::splat(bit.half),
        bounce: if is_leaf { 0.0 } else { 0.4 },
    };
    let falls = RightAngleShrapnel {
        angle: 0.0,
        gravity: bit.gravity,
    };
    let mut piece = commands.spawn((sprite, Transform::from_translation(at), debris, falls));
    if is_leaf {
        piece.insert(Leaf {
            swing: unit() * 100.0,
            pace: 8.0 + unit() * 5.0,
        });
    }
}
