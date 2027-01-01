//! The bone worm of Hell (`HellBoneWormMiniboss`): it breaks out of the ground
//! and bars the way, spits lost souls, sprays fire, and bites.

mod behavior;
mod combat;
mod update;
mod visuals;

use bevy::prelude::*;

use crate::doodads::MookKind;
use crate::flame_worm::PIECES;
use crate::player::PlayerFeedback;
use crate::vfx::{VfxEvent, emit_vfx};

pub use combat::{bar_the_way, strike_bone_worms};
pub use update::raise_bone_worms;
pub use visuals::{bury_bone_worm, draw_bone_worms};

const HEALTH: i32 = 125;
/// `Hell MiniBoss BoneWorm Behind` (`hellEnemies[13]`): rises behind the hero.
const BEHIND_HEALTH: i32 = 150;
const BEHIND_ACTIVATION_X: f32 = 250.0;
/// `Y` of the start, `heightAboveGround`, and `riseSpeed`.
const DEPTH: f32 = -64.0;
const HEIGHT: f32 = 96.0;
const RISE_SPEED: f32 = 170.0;
/// `delay`, `activationOffset`, and `activationScreenOffset`.
const DELAY: f32 = 0.2;
const SIGHT_DEPTH: f32 = 32.0;
const SIGHT_MARGIN: Vec2 = Vec2::splat(32.0);
/// `damageGroundAheadDistance` and `damageGroundRadius` x 0.5.
const AHEAD: f32 = 32.0;
const CRUSH_REACH: f32 = 16.0;
/// `SortOfFollow.Shake` of 0.4 every 0.1 s, as in `update_brute_charges`.
const SHAKE_TIME: f32 = 0.1;
const SHAKE: f32 = 0.57;

/// `wormPlateDistance` and `neckBallsCount`.
const GAP: f32 = 10.0;
const NECK: usize = 8;
/// Half the box of a piece: along the neck and across it.
const PIECE_HALF: Vec2 = Vec2::new(13.0, 18.0);
/// The boxes of the head and of the jaw: the middle and the half.
const HEAD_BOXES: [(Vec2, Vec2); 2] = [
    (Vec2::new(8.0, -4.0), Vec2::new(12.0, 18.0)),
    (Vec2::new(32.0, 0.0), Vec2::new(12.0, 22.0)),
];
/// `SpriteSM.offset` of the head.
const HEAD_OFFSET: Vec2 = Vec2::new(20.0, 5.0);
/// `headFirePointOffset`, `chinKillTransform`, `GrenadeSwallowTrigger`, and the
/// place where it lets a grenade go.
const MUZZLE: Vec2 = Vec2::new(39.0, 15.0);
const CHIN: Vec2 = Vec2::new(15.5, 15.6);
const THROAT: Vec2 = Vec2::new(41.8, 13.8);
const GULLET: Vec2 = Vec2::new(25.8, -2.2);
const SWALLOW_REACH: f32 = 15.0;

/// `minRotationSpeed` and `maxRotationSpeed`, degrees per second.
const SLOW_TURN: f32 = 80.0;
const FAST_TURN: f32 = 120.0;
/// `firingAngleOffset`, `targetAngleAdjustPerUnitDistanceSqrt`, and
/// `targetAngleAdjustPerUnitXSqrt`.
const AIM_OFFSET: f32 = -8.0;
const AIM_BY_DISTANCE: f32 = -0.4;
const AIM_BY_X: f32 = -0.9;

const FIRST_DELAY: f32 = 3.0;
const FIRE_RATE: f32 = 2.1;
const RANGE: f32 = 400.0;
/// He is under the head there.
const NEAR: f32 = 128.0;
const SOUL_SPEED: f32 = 100.0;
const SOUL_FLIGHT: f32 = 0.5;

/// `vomitDuration`, `vomitRate`, and `vomitFireSpeed`.
pub const VOMIT_TIME: f32 = 1.5;
const VOMIT_RATE: f32 = 0.0333;
const FIRE_SPEED: f32 = 130.0;
/// `vomitStartAngle`, `vomitBackwardsStartAngle`, and `vomitAngleSpeed`.
const VOMIT_ANGLE: f32 = 170.0;
const BACK_VOMIT_ANGLE: f32 = -30.0;
const VOMIT_TURN: f32 = 70.0;
const FLAME_DAMAGE: i32 = 8;
const CHIN_REACH: f32 = 32.0;
const NECK_REACH: Vec2 = Vec2::new(30.0, 12.0);

const BITE_DAMAGE: i32 = 30;
const BITE_FORCE: f32 = 150.0;
const BITE_AT: f32 = 30.0;

/// `headDamageUntilStun`.
const STUN_DAMAGE: i32 = 35;
/// `deathDropDelay`, `yI`, and its loss.
const HANG_TIME: f32 = 1.7;
const DEATH_JUMP: f32 = 90.0;
const GRAVITY: f32 = 700.0;
/// `neckRuptureCount`.
const RUPTURES: usize = 12;
/// `MookKind` with red blood.
const FLESH: MookKind = MookKind::Undead;

/// The animations of the head.
#[derive(Clone, Copy, PartialEq)]
enum Clip {
    Rest,
    Spit,
    /// Its last three frames repeat.
    Spray,
    Bite,
    Swallow,
    Dead,
}

impl Clip {
    /// The row, the first column, the count of the frames, and the times of the
    /// first ones.
    fn frames(self) -> (usize, usize, usize, &'static [f32]) {
        match self {
            Self::Rest => (1, 0, 1, &[]),
            Self::Spit => (0, 0, 10, &[0.4, 0.045, 0.045]),
            Self::Spray => (0, 0, 8, &[0.4, 0.045, 0.045]),
            Self::Bite => (3, 0, 11, &[0.045; 3]),
            Self::Swallow => (2, 0, 4, &[0.045; 4]),
            Self::Dead => (1, 10, 2, &[0.045; 2]),
        }
    }
}

/// `vomittingSetup` and `vomitting`.
enum Fire {
    Aims,
    /// The time left, and that up to the next fireball.
    Sprays(f32, f32),
}

/// A grenade or a satchel in the throat.
struct Meal {
    class: &'static str,
    damage: i32,
    range: f32,
    life: f32,
}

/// What a blow at the worm does.
struct Blow {
    at: Vec2,
    damage: i32,
    force: Vec2,
    is_head: bool,
}

#[derive(Component)]
pub struct BoneWorm {
    hp: i32,
    max_hp: i32,
    coop_scaled: bool,
    /// `hellEnemies[13]` (`Hell MiniBoss BoneWorm Behind`): mirrored vertically
    /// so its jaw sits right-side-up when bending rightward toward the hero.
    behind: bool,
    /// `MonoBehaviour.enabled`: `Deactivate` clears it so the worm stays buried
    /// until `Activate` re-enables and awakens it.
    enabled: bool,
    x: f32,
    /// `Y` of the ninth ball + 80, and `highestPoint`.
    y: f32,
    top: f32,
    delay: f32,
    is_awake: bool,
    dig: f32,
    shake: f32,
    /// `wiggleCounter`: below zero it is stunned.
    mood: f32,
    /// `sinCurrentWiggleAngle`, `sinCurrentWiggleSpeed`, and `sinCounter`.
    sway: f32,
    sway_speed: f32,
    phase: f32,
    /// `currentAngle` in degrees from the way up to the left, `rotationSpeed`,
    /// and `maxRotationSpeed`.
    angle: f32,
    turn: f32,
    max_turn: f32,
    /// `fireDelay` and `firingCounter`.
    fire_delay: f32,
    pause: f32,
    clip: Clip,
    clip_time: f32,
    /// `waitingForAnimationToFire`, `fireProjectileCount`,
    /// `waitingForAnimationToBite`, and `biteCooldown`.
    spits: bool,
    souls: u32,
    bites: bool,
    bite_delay: f32,
    fire: Option<Fire>,
    is_backwards: bool,
    /// `throatBulgeCounter`, `throatBulgeMoving`, and `throatBurning`.
    bulge: f32,
    swells: bool,
    burns: bool,
    flame: f32,
    /// The heat of the pieces, and how long they still burn.
    heat: [(f32, f32); PIECES + 1],
    stun_damage: i32,
    pain: f32,
    /// `spewSlimeTime` and `spewSlimeCounter`.
    gore: f32,
    gush: f32,
    meal: Option<Meal>,
    /// `deathDelay`, `deathCounter`, and `deathBallCount`.
    death_delay: f32,
    rot: f32,
    ruptured: usize,
    hang: f32,
    fall: f32,
    is_headless: bool,
    /// The head, and the pieces behind it.
    parts: Vec<Entity>,
}

fn ease(from: f32, to: f32, step: f32) -> f32 {
    from + (to - from) * step.min(1.0)
}

/// A place of the head, `at` its joint and turned by `angle`.
fn local((at, angle): (Vec2, f32), offset: Vec2) -> Vec2 {
    at + Vec2::from_angle(angle).rotate(offset)
}

/// `CreateSlimeParticles` and `CreateBloodParticles` in red.
fn bleed(fb: &mut PlayerFeedback, pos: Vec2, count: u8, force: f32, vel: Vec2) {
    let blood = VfxEvent::Blood {
        kind: FLESH,
        pos,
        count,
        force,
        vel,
    };
    emit_vfx(&mut fb.vfx, blood);
}
