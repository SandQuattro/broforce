//! Prefab parameters (`Nature`), sight checks (`Senses`), and vocalization tokens
//! (`Word`) used by [`super::Mind`].

use bevy::prelude::*;

use crate::doodads::mook_kinds::MookKind;
use crate::doodads::nearest;
use crate::doors::{HALF_WIDTH, door_on_way};
use crate::hearing::side_of;
use crate::terrain::{TerrainGrid, sweep_solid_centered};

/// `CanSeePlayer`: the eyes over the feet, how much nearer to him his sight begins,
/// and how far above the feet its middle is.
pub(super) const EYES: f32 = 6.0;
const BESIDE: f32 = 5.0;
const SIGHT_MIDDLE: f32 = 10.0;

/// `DoAlertedThink` of his `PolymorphicAI`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    Trooper,
    /// `MookBazookaAi`, which the grenadier has, too.
    Bazooka,
    BigGuy,
    /// `PolymorphicAI` itself.
    Plain,
    /// `SkinlessMookAI`, `SuicideAI`, and `UndeadSuicideAI`: they run at the hero.
    Skinless,
    Bomber,
    UndeadBomber,
    /// `DogAI`.
    Dog,
}

/// The numbers of his prefab.
#[derive(Clone, Copy, Debug)]
pub struct Nature {
    pub(super) class: Class,
    /// `sightRangeX` and `sightRangeY`.
    pub(super) sight: Vec2,
    /// `attackTime`, `sightDelay`, and `delayBetweenFiring`.
    pub(super) attack: f32,
    pub(super) reaction: f32,
    pub(super) pause: f32,
    /// `maxIdleWaitDuration`.
    pub(super) longest_wait: f32,
    /// `HalfWidth`.
    pub(super) half_width: f32,
    /// `suicideTimer`.
    pub(super) fuse: Option<f32>,
    /// `PolymorphicAI.Update`: how fast his time goes.
    pub(super) pace: f32,
}

impl Nature {
    /// None: he does not think with a [`super::Mind`].
    pub fn of(kind: MookKind, is_hard: bool) -> Option<Self> {
        let (class, sight_y, [mut attack, reaction, mut pause]) = match kind {
            MookKind::Regular | MookKind::Undead => (Class::Trooper, 20.0, [0.06, 1.66, 1.78]),
            MookKind::Jetpack => (Class::Trooper, 48.0, [0.06, 0.6, 0.33]),
            MookKind::Bazooka => (Class::Bazooka, 64.0, [0.3, 1.66, 1.76]),
            MookKind::Grenadier => (Class::Bazooka, 64.0, [0.5, 0.5, 1.25]),
            MookKind::BigGuy => (Class::BigGuy, 20.0, [1.2, 0.667, 1.8]),
            MookKind::RiotShield => (Class::Plain, 20.0, [7.0, 0.55, 1.25]),
            MookKind::Skinless => (Class::Skinless, 20.0, [0.06, 1.66, 1.78]),
            MookKind::Suicide => (Class::Bomber, 20.0, [7.0, 0.55, 1.25]),
            MookKind::SuicideBig => (Class::Bomber, 20.0, [1.2, 0.5, 1.8]),
            MookKind::UndeadBomber => (Class::UndeadBomber, 20.0, [7.0, 0.55, 1.25]),
            MookKind::Dog | MookKind::MegaDog | MookKind::HellDog => {
                (Class::Dog, 20.0, [0.1, 0.22, 1.1])
            }
            _ => return None,
        };
        if is_hard && class == Class::BigGuy {
            (attack, pause) = (attack * 2.0, pause * 1.5);
        }
        Some(Self {
            class,
            sight: Vec2::new(300.0, sight_y),
            attack,
            reaction,
            pause,
            longest_wait: if class == Class::BigGuy || kind == MookKind::SuicideBig {
                0.8
            } else {
                1.0
            },
            half_width: match kind {
                MookKind::Suicide => 4.0,
                MookKind::SuicideBig => 6.0,
                MookKind::MegaDog => 10.0,
                _ => HALF_WIDTH,
            },
            fuse: match class {
                Class::Bomber => Some(4.0),
                Class::UndeadBomber => Some(8.0),
                _ => None,
            },
            pace: if is_hard { 2.5 } else { 1.0 },
        })
    }

    /// Whether he shoots when he fires. A dog bites, a bomber blows himself up, and
    /// `UseFire` of the others is empty.
    pub fn has_gun(&self) -> bool {
        matches!(self.class, Class::Trooper | Class::Bazooka | Class::BigGuy)
    }
}

/// Whom he has noticed (`seenEnemyNum`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Foe {
    #[default]
    Nobody,
    Alien,
    /// He gets the number of a player who does not exist.
    Villager,
    /// The hero or his hologram, and the place.
    Hero(Vec2),
}

impl Foe {
    /// `seenEnemyNum >= 0`.
    pub(super) fn is_player(self) -> bool {
        matches!(self, Self::Villager | Self::Hero(_))
    }
}

/// What he says, with the bubble over him.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Greeting,
    Question,
    Laugh,
    Scream,
    /// Only the bubble.
    Start,
}

/// How long a blinded one does nothing (`PolymorphicAI.Blind`).
pub(in crate::doodads) fn blind_wait(chance: f32) -> f32 {
    1.0 + 0.85 * chance
}

/// What a soldier can see and where he stands.
pub struct Senses<'a> {
    pub grid: &'a TerrainGrid,
    pub feet: Vec2,
    /// On the ground or on his jetpack.
    pub stands: bool,
    /// The feet of the heroes, and then of their holograms.
    pub heroes: &'a [Vec2],
    /// The others whom he fights, and the points of them at which he looks.
    pub others: &'a [(Foe, Vec2)],
    /// `Map.IsEnemyUnitNearby`: one of them is next to him.
    pub is_touched: bool,
    /// `blindTime`: he does not see the hero.
    pub is_blind: bool,
    pub seed: f32,
}

/// Whether neither ground nor a closed door is between two points.
pub(super) fn is_open(grid: &TerrainGrid, from: Vec2, to: Vec2) -> bool {
    !sweep_solid_centered(grid, from, to, Vec2::splat(0.1)) && door_on_way(grid, from, to).is_none()
}

impl Senses<'_> {
    /// The hero next to this place: where a soldier has seen one, that is still he.
    pub(super) fn nearest_hero(&self, at: Vec2) -> Option<Vec2> {
        nearest(self.heroes.iter().copied(), at)
    }

    /// `HeroController.CanSeePlayer`. Without a side (0) he sees to both.
    pub(super) fn hero_in_sight(&self, side: f32, sight: Vec2) -> Option<Vec2> {
        let eyes = self.feet + Vec2::Y * EYES;
        let is_seen = |hero: &Vec2| {
            let way = *hero - self.feet;
            let gap = way + Vec2::new(side * BESIDE, -SIGHT_MIDDLE);
            let reach = way.clamp_length_max((way.length() - 6.0).max(0.0));
            (side == 0.0 || side_of(gap.x, 0.0) == side)
                && gap.abs().cmple(sight).all()
                && is_open(self.grid, eyes, eyes + reach)
        };
        let seen = self.heroes.iter().copied().filter(is_seen);
        seen.min_by(|a, b| {
            let [a, b] = [a, b].map(|hero| (hero.x - self.feet.x).abs());
            a.total_cmp(&b)
        })
    }

    /// `Map.CanSeeNPCEnemyUnit`.
    pub(super) fn other_in_sight(&self, side: f32, sight: Vec2) -> Option<(Foe, Vec2)> {
        let eyes = self.feet + Vec2::Y * 8.0;
        self.others.iter().copied().find(|&(_, at)| {
            let gap = at - self.feet;
            side_of(gap.x, 0.0) == side
                && gap.abs().cmplt(sight).all()
                && is_open(self.grid, eyes, eyes + gap)
        })
    }
}
