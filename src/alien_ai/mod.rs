//! `XenomorphAI`, `FacehuggerAI`, and `AlienMelterAI` until it is on the ground:
//! an alien hunts the hero over floors, walls, and ceilings.

mod behavior;
mod systems;
#[cfg(test)]
mod tests;

use bevy::prelude::*;

use crate::boomer::sees_within;
use crate::climbers::Hold;
use crate::doodads::MookKind;
use crate::hearing::Doubts;
use crate::pathing::{Cell, HUGGER, Place, Skills, XENOMORPH, cell_at};
use crate::scout::{Errand, Led};
use crate::terrain::TerrainGrid;

pub use systems::run_climbers;

/// `Alien.JUMP_TIME`.
const JUMP_TIME: f32 = 0.215;
/// `FullyAlert`: the time to the cry, and to the first thought.
const GREETS_AT: f32 = 0.2;
const REACTS_AT: f32 = 0.42;
/// `GetEnemyDistanceInfo`: how far above and below an alerted one sees.
const ALERT_SIGHT: f32 = 16.0;
/// `nearDistance`.
const NEAR: f32 = 9.0;
/// How far the hero gets from the end of its way before it thinks again.
const STRAYS: f32 = 64.0;
/// After so many thoughts without the hero it calms down.
const PATIENCE: u8 = 6;
/// `hangingSightRangeAboveX` and `hangingSightRangeAboveY`.
const SEES_BELOW: Vec2 = Vec2::new(16.0, 128.0);
/// `PerformMediumRangeAttack` of a facehugger: it leaps from this far, so long
/// after the last attack, and waits.
const LEAPS_WITHIN: f32 = 90.0;
const LEAPS_EACH: f32 = 1.5;
const LEAP_TIME: f32 = 1.55;
/// `IsEnemyNearbyInAttackRange`: the middle of the box, from its feet.
const REACH_AT: Vec2 = Vec2::new(7.0, 16.0);
/// From one strike to the next.
const STRIKES_EACH: f32 = 0.4;
/// `attackHoldFireDelay`, in which it holds the jump, and
/// `attackHoldFireDuration`, in which it bites.
const LUNGE_TIME: f32 = 0.08;
const BITE_TIME: f32 = 0.5;
/// The run after a strike: how many columns and for how long, and the rest.
const RUNS_PAST: i32 = 3;
const RUN_TIME: f32 = 1.0;
const RUN_REST: f32 = 0.1;
/// `CreateAlienSpawnAttack`: how long it follows its way at most, and how long
/// `ForceClimbing` holds the key.
const COMING_TIME: f32 = 5.0;
const FORCED_CLIMB: f32 = 0.4;
/// `AlienClimber.halfWidth`.
const HALF_WIDTH: f32 = 8.0;
/// `Damage` while it hangs: `stunTime`, and the wait that follows.
const FALL_STUN: f32 = 0.3;
const FALL_REST: f32 = 0.7;
/// `Alien.FallDamage`: whoever falls faster than this waits.
const DEEP_FALL: f32 = 350.0;
const MELTER_DEEP_FALL: f32 = 370.0;
const LANDING_REST: f32 = 0.4;
/// `PlayGreetingSound` of a xenomorph: how far the others hear it.
const CRY_REACH: Vec2 = Vec2::new(80.0, 32.0);

/// The numbers of the prefab.
#[derive(Clone, Copy)]
struct Nature {
    /// `sightRangeX` and `sightRangeY`.
    sight: Vec2,
    /// `attackRangeX` and `attackRangeY`.
    reach: Vec2,
    speed: f32,
    jump: f32,
    /// `attackJumpForce`.
    lunge: f32,
    skills: Skills,
}

impl Nature {
    fn of(kind: MookKind) -> Option<Self> {
        let small = Self {
            sight: Vec2::new(240.0, 32.0),
            reach: Vec2::new(26.0, 26.0),
            speed: 45.0,
            jump: 160.0,
            lunge: 130.0,
            skills: HUGGER,
        };
        match kind {
            MookKind::AlienFaceHugger => Some(small),
            MookKind::AlienMelter => Some(Self {
                jump: 150.0,
                ..small
            }),
            MookKind::AlienXenomorph => Some(Self {
                sight: Vec2::new(300.0, 30.0),
                reach: Vec2::new(26.0, 16.0),
                speed: 85.0,
                jump: 205.0,
                lunge: 120.0,
                skills: XENOMORPH,
            }),
            _ => None,
        }
    }
}

/// Whom it hunts.
#[derive(Clone, Copy, Debug)]
pub struct Prey {
    /// `lastSafeHeroX` and `lastSafeHeroY`: the feet.
    pub at: Vec2,
    /// It knows where he is without seeing him. The others it only remembers.
    pub is_hero: bool,
}

enum Mind {
    /// [`crate::idle::Idle`].
    Calm,
    /// `FullyAlert`, with the time since then.
    Greets(f32),
    /// `EnemyActionType.FollowPath`; without a way it thinks.
    Hunts(Option<Errand>),
    /// `EnemyActionType.Move` to a column for some time.
    Runs(i32, f32),
    /// `EnemyActionType.Wait`.
    Rests(f32),
    /// `dropDownHoldFire`: off the ceiling, on the prey.
    Drops,
    /// `EnemyActionType.FollowPath` of one that does not know of the hero yet, with
    /// the time left.
    Comes(Errand, f32),
    /// `MentalState.Suspicious`, with the way to the sound.
    Wonders(Doubts, Option<Errand>),
    /// It turns to a sound and hunts on.
    Turns(Doubts),
}

/// The mind of an alien that climbs.
#[derive(Component)]
pub struct Climber {
    mind: Mind,
    prey: Prey,
    /// `thoughtsSincePlayerSeen`.
    unseen: u8,
    /// `climbStunTime`: after a blow it can not hold on.
    numb: f32,
    /// Its health in the last frame.
    hp: i32,
    /// `fireDelay` and `holdFireTime`.
    strike: f32,
    /// The time since `lastForcedAttackTime`.
    rested: f32,
    /// `PressSpecial`: it starts a [`crate::face_hugger::Leap`].
    winds_up: bool,
}

/// What it knows at the moment.
struct Me<'a> {
    id: Entity,
    grid: &'a TerrainGrid,
    kind: MookKind,
    nature: Nature,
    feet: Vec2,
    facing: f32,
    place: Place,
    hold: Option<Hold>,
    prey: &'a [Prey],
}

impl Me<'_> {
    fn nearest(&self, is_seen: impl Fn(Vec2) -> bool) -> Option<Prey> {
        let seen = self.prey.iter().copied().filter(|prey| is_seen(prey.at));
        let far = |prey: &Prey| prey.at.distance_squared(self.feet);
        seen.min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// The hero next to this place.
    fn nearest_hero(&self, to: Vec2) -> Option<Prey> {
        let heroes = self.prey.iter().copied().filter(|prey| prey.is_hero);
        let far = |prey: &Prey| prey.at.distance_squared(to);
        heroes.min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// `LookForEnemy`: only in front of it.
    fn notices(&self) -> Option<Prey> {
        self.nearest(|at| sees_within(self.nature.sight, self.grid, self.feet, self.facing, at))
    }

    /// `GetEnemyDistanceInfo`: on both sides.
    fn sees(&self) -> Option<Prey> {
        let sight = Vec2::new(self.nature.sight.x, ALERT_SIGHT);
        self.nearest(|at| {
            let side = (at.x - self.feet.x).signum();
            sees_within(sight, self.grid, self.feet, side, at)
        })
    }

    /// `IsAboveAnEnemy`.
    fn is_above(&self) -> Option<Prey> {
        self.nearest(|at| {
            at.y < self.feet.y && sees_within(SEES_BELOW, self.grid, self.feet, self.facing, at)
        })
    }

    /// `IsEnemyNearbyInAttackRange`.
    fn reaches(&self) -> Option<Prey> {
        let middle = self.feet + REACH_AT * Vec2::new(self.facing, 1.0);
        let reach = self.nature.reach + 0.1;
        self.nearest(|at| (at - middle).abs().cmple(reach).all())
            .filter(|_| self.place.grounded)
    }

    /// `isOnRoof`: one that likes ceilings stays there without a goal, too.
    fn sticks(&self) -> bool {
        self.hold == Some(Hold::Roof) && self.nature.skills.prefers_roofs()
    }

    /// `AdjustForCeilingPreference`.
    fn goal_at(&self, prey: Vec2) -> Cell {
        let (col, row) = cell_at(prey);
        let is_under_roof = !self.grid.is_solid(col, row + 1) && self.grid.is_solid(col, row + 2);
        let is_higher = self.nature.skills.prefers_roofs() && is_under_roof;
        (col, row + i32::from(is_higher))
    }
}

/// What makes an alien of these kinds climb.
pub fn enlist(commands: &mut Commands, kind: MookKind, mook: Entity, feet: Vec2, alerted: bool) {
    let Some(nature) = Nature::of(kind) else {
        return;
    };
    let mut led = Led::new(feet, nature.speed, nature.jump);
    led.gait.jump_time = JUMP_TIME;
    commands
        .entity(mook)
        .insert((Climber::new(kind, feet, alerted), led));
}
