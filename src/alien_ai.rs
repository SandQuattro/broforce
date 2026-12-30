//! `XenomorphAI`, `FacehuggerAI`, and `AlienMelterAI` until it is on the ground:
//! an alien hunts the hero over floors, walls, and ceilings.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::alien_war::Sides;
use crate::audio::{Sfx, emit_sfx};
use crate::boomer::sees_within;
use crate::climbers::{Climbing, Dangling, Hold, let_go};
use crate::dogs::Growing;
use crate::doodads::{HeroPlace, Mook, MookExtra, MookKind, ThrownMook, feet_of};
use crate::face_hugger::Leap;
use crate::flame_worm::enemy_step;
use crate::hanging::Strung;
use crate::hearing::{Doubt, Doubts, Whisper, ask, ears, emit_whisper, is_behind, side_of};
use crate::idle::Idle;
use crate::parallax::{ParallaxCamera, TILE};
use crate::pathing::{Cell, Keys, Place, Skills, cell_at};
use crate::player::{HologramDecoy, Player, PlayerFeedback};
use crate::scenes::{Acting, Order, Stance};
use crate::scout::{Errand, Led, is_distracted};
use crate::terrain::TerrainGrid;
use crate::vehicles::is_near;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::villagers::{ACTIVE_MARGIN, Villager};
use crate::warlock::Lifted;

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
            skills: Skills::HUGGER,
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
                skills: Skills::XENOMORPH,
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
    /// [`Idle`].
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
    /// `PressSpecial`: it starts a [`Leap`].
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

impl Climber {
    fn new(kind: MookKind, feet: Vec2, alerted: bool) -> Self {
        Self {
            mind: if alerted {
                Mind::Hunts(None)
            } else {
                Mind::Calm
            },
            prey: Prey {
                at: feet,
                is_hero: true,
            },
            unseen: 0,
            numb: 0.0,
            hp: kind.health(),
            strike: 0.0,
            rested: LEAPS_EACH,
            winds_up: false,
        }
    }

    /// `FullyAlert` of a new one: it comes from here and knows of the hero.
    pub fn roused(kind: MookKind, at: Vec2) -> Self {
        let mut climber = Self::new(kind, at, false);
        climber.alert(climber.prey);
        climber
    }

    /// A new one that goes to a cell.
    pub fn sent(kind: MookKind, feet: Vec2, goal: Cell) -> Self {
        let mut climber = Self::new(kind, feet, false);
        if let Some(nature) = Nature::of(kind) {
            climber.mind = Mind::Comes(Errand::to(goal, nature.skills), COMING_TIME);
        }
        climber
    }

    fn is_calm(&self) -> bool {
        matches!(self.mind, Mind::Calm | Mind::Comes(..) | Mind::Wonders(..))
    }

    /// Whether [`crate::doodads::update_mooks`] does not lead a melter yet.
    fn is_led(&self) -> bool {
        matches!(self.mind, Mind::Comes(..) | Mind::Wonders(..))
    }

    /// `FullyAlert`.
    pub fn alert(&mut self, prey: Prey) {
        if self.is_calm() {
            self.prey = prey;
            self.unseen = 0;
            self.mind = Mind::Greets(0.0);
        }
    }

    /// `PolymorphicAI.BecomeAlert`: enters `MentalState.Alerted` directly so
    /// `XenomorphAI.DoAlertedThink` hunts the nearest hero without a greeting delay.
    pub fn become_alert(&mut self, prey: Prey) {
        self.prey = prey;
        self.unseen = 0;
        self.mind = Mind::Hunts(None);
    }

    #[cfg(test)]
    pub fn is_hunting(&self) -> bool {
        matches!(
            self.mind,
            Mind::Greets(_) | Mind::Hunts(_) | Mind::Runs(..) | Mind::Rests(_) | Mind::Drops
        )
    }

    #[cfg(test)]
    pub fn is_coming(&self) -> bool {
        matches!(self.mind, Mind::Comes(..))
    }

    /// `XenomorphAI.HearSound` and `FacehuggerAI.HearSound`.
    pub fn hear(&mut self, sound: Vec2, (kind, feet): (MookKind, Vec2), mook: &Mook, seed: f32) {
        let near = ears(kind).unwrap_or_default() * 0.5;
        if (sound - feet).abs().cmplt(near).all() {
            self.alert(Prey {
                at: sound,
                is_hero: true,
            });
            return;
        }
        match &mut self.mind {
            Mind::Calm | Mind::Comes(..) => {
                self.mind = Mind::Wonders(Doubts::of_alien(sound, feet, seed), None);
            }
            Mind::Wonders(doubts, _) if mook.grounded => doubts.follow(sound, seed),
            Mind::Wonders(..) => {}
            _ if kind == MookKind::AlienFaceHugger => {}
            mind => {
                self.unseen = 0;
                let is_busy = match mind {
                    Mind::Greets(_) | Mind::Drops => true,
                    Mind::Turns(doubts) => doubts.turns(),
                    _ => false,
                };
                if !is_busy && is_behind(sound, feet, mook.facing) {
                    *mind = Mind::Turns(Doubts::turning(sound, feet, seed));
                }
            }
        }
    }

    /// `Alien.FallDamage`.
    fn land(&mut self, kind: MookKind, fall_speed: f32, idle: &mut Idle) {
        let limit = if kind == MookKind::AlienMelter {
            MELTER_DEEP_FALL
        } else {
            DEEP_FALL
        };
        if fall_speed <= limit {
            return;
        }
        self.mind = match self.mind {
            Mind::Calm | Mind::Comes(..) => {
                idle.rest(LANDING_REST);
                Mind::Calm
            }
            Mind::Wonders(..) => Mind::Wonders(Doubts::pausing(LANDING_REST), None),
            _ => Mind::Rests(LANDING_REST),
        };
    }

    /// `AlienClimber.Damage`, and that of the small ones who hang.
    fn feel(&mut self, mook: &mut Mook, hp: i32, falls: bool, dt: f32) {
        self.numb -= dt;
        self.rested += dt;
        let damage = std::mem::replace(&mut self.hp, hp) - hp;
        if damage <= 0 {
            return;
        }
        self.numb = 0.1 + 0.2 * damage as f32;
        if falls {
            mook.stun = mook.stun.max(FALL_STUN);
            if let Mind::Wonders(..) = self.mind {
                self.mind = Mind::Wonders(Doubts::pausing(FALL_REST), None);
            } else if !self.is_calm() {
                self.mind = Mind::Rests(FALL_REST);
            }
        }
    }

    /// Something else moves it. It goes on with a new thought.
    fn pause(&mut self) {
        self.strike = 0.0;
        if matches!(self.mind, Mind::Hunts(_) | Mind::Runs(..)) {
            self.mind = Mind::Hunts(None);
        }
    }

    fn can_leap(&self, kind: MookKind) -> bool {
        kind == MookKind::AlienFaceHugger && self.rested >= LEAPS_EACH
    }

    /// `XenomorphAI.Update`: the prey is right before it.
    fn attack(&mut self, me: &Me, facing: f32) {
        if self.can_leap(me.kind) {
            self.winds_up = true;
            self.mind = Mind::Rests(LEAP_TIME);
        } else {
            self.strike = LUNGE_TIME + BITE_TIME;
            self.mind = Mind::Runs(cell_at(me.feet).0 + RUNS_PAST * facing as i32, RUN_TIME);
        }
        self.rested = 0.0;
    }

    /// `DoAlertedThink`.
    fn think(&mut self, me: &Me) -> Mind {
        let seen = me.sees();
        if let Some(prey) = seen {
            (self.prey, self.unseen) = (prey, 0);
            let way = prey.at - me.feet;
            if way.length() < NEAR {
                let col = cell_at(me.feet).0 + 2 * side_of(prey.at.x, me.feet.x) as i32;
                return Mind::Runs(col, RUN_TIME);
            }
            if me.place.grounded && way.x.abs() <= LEAPS_WITHIN && self.can_leap(me.kind) {
                self.winds_up = true;
                return Mind::Rests(LEAP_TIME);
            }
        } else {
            if self.prey.is_hero {
                let Some(hero) = me.prey.iter().find(|prey| prey.is_hero) else {
                    return Mind::Calm;
                };
                self.prey = *hero;
            }
            self.unseen += 1;
            if self.unseen > PATIENCE {
                return Mind::Calm;
            }
        }
        let goal = match seen {
            Some(prey) => me.goal_at(prey.at),
            None => cell_at(self.prey.at),
        };
        Mind::Hunts(Some(Errand::to(goal, me.nature.skills)))
    }

    /// `RunQueue` with a way to go. None: it is not on its way.
    fn follow(&mut self, me: &Me, dt: f32) -> Option<Keys> {
        let Mind::Hunts(Some(errand)) = &mut self.mind else {
            return None;
        };
        let is_far = errand.end().distance(self.prey.at) > STRAYS;
        (!is_far).then(|| errand.keys(me.grid, &me.place, dt))?
    }

    /// The keys that it holds. It may turn round.
    fn act(
        &mut self,
        me: &Me,
        idle: &mut Idle,
        facing: &mut f32,
        fb: &mut PlayerFeedback,
        (now, dt): (f32, f32),
    ) -> Keys {
        let mut keys = Keys::default();
        if me.sticks()
            && let Some(prey) = me.is_above()
        {
            (self.prey, self.mind) = (prey, Mind::Drops);
            emit_sfx(&mut fb.sfx, me.kind.voice(Sfx::HuggerDrop));
            return keys;
        }
        let looks_out = match self.mind {
            Mind::Calm => true,
            Mind::Comes(..) => me.place.grounded,
            Mind::Wonders(ref doubts, _) => me.place.grounded && doubts.goes(),
            _ => false,
        };
        if looks_out && let Some(prey) = me.notices() {
            self.alert(prey);
        }
        if !(self.is_calm() || matches!(self.mind, Mind::Drops))
            && self.rested > STRIKES_EACH
            && let Some(prey) = me.reaches()
        {
            self.prey = prey;
            self.attack(me, *facing);
            keys.leaps = self.strike > 0.0;
        }
        if !self.is_calm()
            && let Some(prey) = me.sees()
        {
            self.prey = prey;
        }
        let mut follows = false;
        let mut looks = false;
        match &mut self.mind {
            Mind::Calm if me.sticks() => {
                keys.turn(idle.step(dt, now, me.grid, me.kind, me.feet, facing));
            }
            Mind::Calm => {}
            Mind::Comes(errand, left) => {
                *left -= dt;
                let way = errand.keys(me.grid, &me.place, dt);
                if let Some(way) = way.filter(|_| *left > 0.0) {
                    (keys, follows) = (way, true);
                    keys.climb |= *left > COMING_TIME - FORCED_CLIMB;
                } else {
                    self.mind = Mind::Calm;
                }
            }
            Mind::Wonders(doubts, errand) => {
                if doubts.is_over() {
                    doubts.think(*facing, me.feet.x + now);
                }
                match doubts.step(dt) {
                    Some(Doubt::Ask) => ask(&mut fb.sfx, &mut fb.vfx, me.id, me.kind),
                    Some(Doubt::Face(side)) => *facing = side,
                    Some(Doubt::Look) => looks = true,
                    Some(Doubt::Go(cell)) => {
                        let way = errand
                            .get_or_insert_with(|| Errand::to(cell, me.nature.skills))
                            .keys(me.grid, &me.place, dt);
                        follows = way.is_some();
                        keys = way.unwrap_or_default();
                        if !follows {
                            doubts.arrive();
                            *errand = None;
                        }
                    }
                    _ => {}
                }
            }
            Mind::Turns(doubts) => {
                if let Some(Doubt::Face(side)) = doubts.step(dt) {
                    *facing = side;
                }
                if doubts.is_over() {
                    self.mind = Mind::Hunts(None);
                }
            }
            Mind::Greets(age) => {
                let has_greeted = *age >= GREETS_AT;
                *age += dt;
                if !has_greeted && *age >= GREETS_AT {
                    emit_sfx(&mut fb.sfx, me.kind.voice(Sfx::MookAlert));
                    let pos = me.feet + Vec2::new(0.0, 28.0);
                    emit_vfx(&mut fb.vfx, VfxEvent::AlertBubble { pos });
                    if me.kind == MookKind::AlienXenomorph {
                        let cry = Whisper::Around {
                            at: me.feet,
                            reach: CRY_REACH,
                        };
                        emit_whisper(&mut fb.whispers, cry);
                    }
                }
                if *age >= REACTS_AT {
                    *facing = side_of(self.prey.at.x, me.feet.x);
                    self.mind = Mind::Hunts(None);
                }
            }
            Mind::Hunts(_) => {
                let way = self.follow(me, dt).or_else(|| {
                    self.mind = self.think(me);
                    self.follow(me, dt)
                });
                follows = way.is_some();
                keys = way.unwrap_or_default();
            }
            Mind::Runs(col, left) => {
                let gap = *col as f32 * TILE - me.feet.x;
                *left -= dt;
                keys.turn(gap);
                if *left <= 0.0 || gap.abs() < HALF_WIDTH {
                    self.mind = Mind::Rests(RUN_REST);
                }
            }
            Mind::Rests(left) => {
                *left -= dt;
                if *left <= 0.0 {
                    self.mind = Mind::Hunts(None);
                }
            }
            Mind::Drops => {
                if me.place.grounded {
                    self.mind = Mind::Hunts(None);
                }
            }
        }
        if looks && let Some(prey) = me.notices() {
            self.alert(prey);
        }
        if self.winds_up {
            self.rested = 0.0;
            *facing = side_of(self.prey.at.x, me.feet.x);
        }
        if self.strike > 0.0 {
            // `RunJumpAttackingInput`.
            keys.turn(*facing);
            keys.jump = self.strike > BITE_TIME;
            self.strike -= dt;
        }
        if me.sticks() && !follows {
            (keys.up, keys.climb) = (true, true);
        }
        keys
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

/// The aliens that climb: what they think, and how they move on walls and
/// ceilings. On their feet they move in [`crate::doodads::update_mooks`].
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_climbers(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut fb: PlayerFeedback,
    hero: HeroPlace,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    others: Query<
        (&Transform, Option<&Villager>),
        (Or<(With<HologramDecoy>, With<Villager>)>, Without<Mook>),
    >,
    lures: Query<
        (&Transform, &crate::ammo_box::AlienPheromoneLure),
        (Without<Mook>, Without<HologramDecoy>, Without<Villager>),
    >,
    sides: Option<Res<Sides>>,
    held: Query<(), Or<(With<ThrownMook>, With<Strung>, With<Lifted>)>>,
    mut aliens: Query<
        (
            Entity,
            (&mut Climber, &mut Led, &mut Idle),
            (&mut Mook, &mut MookExtra),
            (&mut Transform, &mut Sprite, &mut Anchor),
            Option<&mut Dangling>,
            Option<&mut Acting>,
            Has<Leap>,
        ),
        (
            Without<Growing>,
            Without<Player>,
            Without<HologramDecoy>,
            Without<Villager>,
            Without<ParallaxCamera>,
        ),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let buffs = fb.buffs.as_deref();
    let boarded = fb.extraction.as_deref().is_some_and(|e| e.is_boarded());
    let hides = boarded || buffs.is_some_and(|b| b.hides_player());
    let forgets = buffs.is_some_and(|b| b.double_bro_seven.forget_mooks_pending || b.has_just_hid);
    let hero = hero.feet().filter(|_| !hides);
    let mut prey: Vec<Prey> = hero
        .map(|at| Prey { at, is_hero: true })
        .into_iter()
        .collect();
    for (tf, villager) in &others {
        if villager.is_none_or(|villager| villager.is_on_screen) {
            prey.push(Prey {
                at: feet_of(tf, crate::player::SPRITE_OFFSET_Y),
                is_hero: false,
            });
        }
    }
    let soldiers = sides.as_deref().map_or(&[][..], |sides| &sides.soldiers);
    prey.extend(soldiers.iter().map(|soldier| Prey {
        at: soldier.feet,
        is_hero: false,
    }));
    let active_lures: Vec<Vec2> = lures
        .iter()
        .filter(|(_, lure)| lure.is_active())
        .map(|(tf, _)| tf.translation.truncate())
        .collect();
    prey.extend(active_lures.iter().map(|&at| Prey { at, is_hero: false }));
    let view = cameras.single().ok();
    for (alien, minds, body, look, mut grip, mut acting, leaps) in &mut aliens {
        let (mut climber, mut led, mut idle) = minds;
        let (mut mook, mut ex) = body;
        let (mut tf, mut sprite, mut anchor) = look;
        let kind = ex.kind;
        let Some(nature) = Nature::of(kind).filter(|_| mook.alive) else {
            continue;
        };
        let offset = kind.frame_dims().2;
        let mut feet = feet_of(&tf, offset);
        // `Map.AttractAliens` (`GrenaderAlienPheromones.cs:35`): draws nearby aliens
        // within `128 × 96` px around `lure + (0, 32)`.
        for &lure_pos in &active_lures {
            let center = lure_pos + Vec2::Y * crate::ammo_box::PHEROMONE_Y_OFFSET;
            let dx = (feet.x - center.x).abs();
            let dy = (feet.y + offset - center.y).abs();
            if dx < crate::ammo_box::PHEROMONE_X_RANGE && dy < crate::ammo_box::PHEROMONE_Y_RANGE {
                climber.become_alert(Prey {
                    at: lure_pos,
                    is_hero: false,
                });
            }
        }
        (led.keys, led.bites) = (None, false);
        let landed_with = led.landed_with.take();
        let is_held = held.contains(alien);
        let is_scripted = acting.is_some() || matches!(climber.mind, Mind::Comes(..));
        mook.grounded &= grip.is_none();
        let is_still = mook.grounded || grip.is_some();
        if is_still
            && !is_held
            && !is_scripted
            && view.is_some_and(|view| !is_near(view, feet, ACTIVE_MARGIN))
        {
            continue;
        }
        let hold = grip.as_deref().map(|grip| grip.hold);
        let falls = hold == Some(Hold::Roof) && kind != MookKind::AlienXenomorph;
        climber.feel(&mut mook, ex.hp, falls, dt);
        if forgets || ex.attracted || ex.lure.is_some() {
            climber.mind = Mind::Calm;
        }
        if let Some(fall_speed) = landed_with {
            climber.land(kind, fall_speed, &mut idle);
        }
        let is_upset = is_held || mook.stun > 0.0 || is_distracted(&ex);
        let rolls = kind == MookKind::AlienMelter
            && mook.grounded
            && (ex.suicide_armed || !climber.is_led());
        // `Launch` out of an egg.
        let is_launched = leaps && climber.is_calm();
        let mut keys = Keys::default();
        let mut led_by_scene = false;
        if is_upset {
            climber.pause();
        } else if matches!(climber.mind, Mind::Comes(..)) && acting.is_some() {
            // Wait for the active `Order::Path` errand (`Mind::Comes`) to reach its
            // waypoint or expire before advancing to the next scripted command
            // (`TestVanDammeAnim.CheckTriggerActionInput`).
            led_by_scene = false;
        } else if let Some(script) = acting.as_deref_mut() {
            led_by_scene = true;
            let me = Me {
                id: alien,
                grid: &grid,
                kind,
                feet,
                facing: mook.facing,
                place: Place {
                    feet,
                    grounded: mook.grounded,
                    airborne: !mook.grounded && hold != Some(Hold::Roof),
                    on_wall: matches!(hold, Some(Hold::Left | Hold::Right)),
                    on_roof: hold == Some(Hold::Roof),
                },
                hold,
                prey: &prey,
                nature,
            };
            match script.front() {
                None => {
                    commands.entity(alien).remove::<Acting>();
                    led_by_scene = false;
                }
                Some(Order::Path(goal)) => {
                    script.pop_front();
                    climber.mind = Mind::Comes(Errand::to(goal, me.nature.skills), COMING_TIME);
                    // `Mind::Comes` handles climbing to `goal` and noticing enemies on arrival.
                    if matches!(script.front(), None | Some(Order::Look)) {
                        commands.entity(alien).remove::<Acting>();
                    }
                    led_by_scene = false;
                }
                Some(Order::Alert) => {
                    script.pop_front();
                    if let Some(target) = me
                        .prey
                        .iter()
                        .copied()
                        .find(|p| p.is_hero)
                        .or_else(|| me.notices())
                    {
                        climber.become_alert(target);
                    }
                    if script.is_empty() {
                        commands.entity(alien).remove::<Acting>();
                    }
                    led_by_scene = false;
                }
                Some(Order::Look) => {
                    script.pop_front();
                    if let Some(target) = me.notices() {
                        climber.alert(target);
                    }
                    if script.is_empty() {
                        commands.entity(alien).remove::<Acting>();
                    }
                    led_by_scene = false;
                }
                Some(_) => {
                    climber.pause();
                    let stance = Stance {
                        feet,
                        facing: mook.facing,
                        grounded: mook.grounded,
                        half_width: Some(HALF_WIDTH),
                    };
                    if let Some(deed) = script.step(&grid, stance, dt) {
                        keys.left = deed.side < 0.0;
                        keys.right = deed.side > 0.0;
                        if deed.side != 0.0 {
                            mook.facing = deed.side;
                        }
                    } else {
                        commands.entity(alien).remove::<Acting>();
                    }
                }
            }
        }
        if !led_by_scene && !is_upset {
            if rolls {
                // From here on [`crate::doodads::update_mooks`] leads it.
                match std::mem::replace(&mut climber.mind, Mind::Calm) {
                    Mind::Calm => {}
                    Mind::Drops => (ex.suicide_armed, ex.suicide_timer) = (true, 0.0),
                    _ => ex.roused = true,
                }
            } else if !is_launched {
                let me = Me {
                    id: alien,
                    grid: &grid,
                    kind,
                    feet,
                    facing: mook.facing,
                    place: Place {
                        feet,
                        grounded: mook.grounded,
                        airborne: !mook.grounded && hold != Some(Hold::Roof),
                        on_wall: matches!(hold, Some(Hold::Left | Hold::Right)),
                        on_roof: hold == Some(Hold::Roof),
                    },
                    hold,
                    prey: &prey,
                    nature,
                };
                let clock = (time.elapsed_secs(), dt);
                keys = climber.act(&me, &mut idle, &mut mook.facing, &mut fb, clock);
                if std::mem::take(&mut climber.winds_up) {
                    commands
                        .entity(alien)
                        .insert(Leap::wind_up(climber.prey.is_hero));
                    emit_sfx(&mut fb.sfx, Sfx::HuggerWindup);
                }
                led.gait.jump = if climber.strike > 0.0 {
                    me.nature.lunge
                } else {
                    me.nature.jump
                };
            }
        }
        led.bites = match climber.mind {
            Mind::Drops => true,
            _ => (0.0..BITE_TIME).contains(&climber.strike) && climber.strike > 0.0,
        };
        let is_calm = climber.is_calm() && !led_by_scene;
        led.hurries = !is_calm;
        if mook.grounded {
            let (calm, alerted, _) = kind.run_speeds();
            led.gait.speed = if is_calm { calm } else { alerted };
        }
        if !matches!(climber.mind, Mind::Calm) || led_by_scene {
            idle.forget();
            led.keys = (!is_upset).then_some(Keys {
                up: false,
                down: false,
                ..keys
            });
        }

        let can_climb = !leaps && climber.numb <= 0.0;
        let mut found = None;
        let grip = match grip.as_deref_mut() {
            Some(grip) => grip,
            None if !(can_climb && keys.climb) => continue,
            None => match Dangling::grip(&grid, &mut feet, mook.grounded, &keys) {
                Some(grip) => found.insert(grip),
                None => continue,
            },
        };
        let climbing = Climbing::of(kind, led.gait.speed);
        if can_climb && grip.climb(&grid, &climbing, &keys, &mut feet, &mut mook.vel, dt) {
            if grip.hold == Hold::Roof && keys.side() != 0.0 {
                mook.facing = keys.side();
            }
            grip.animate(kind, &keys, dt);
            grip.pose(kind, mook.facing, &mut tf, &mut sprite, &mut anchor);
            if let Some(grip) = found {
                commands.entity(alien).insert(grip);
            }
        } else {
            let_go(&grid, kind, &mut feet, &mut tf, &mut sprite, &mut anchor);
            mook.frame = 0;
            commands.entity(alien).remove::<Dangling>();
        }
        tf.translation.x = feet.x;
        tf.translation.y = feet.y + offset;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pathing::tests::map;

    const FEET: Vec2 = Vec2::new(10.0 * TILE, 8.0);

    fn hall() -> TerrainGrid {
        let (rock, air) = ("#".repeat(40), ".".repeat(40));
        map(&[&rock, &air, &air, &rock])
    }

    fn hero(away: Vec2) -> Prey {
        Prey {
            at: FEET + away,
            is_hero: true,
        }
    }

    /// One that stands at `FEET` and looks to the left.
    fn me<'a>(grid: &'a TerrainGrid, kind: MookKind, prey: &'a [Prey]) -> Me<'a> {
        Me {
            id: Entity::PLACEHOLDER,
            grid,
            kind,
            nature: Nature::of(kind).unwrap(),
            feet: FEET,
            facing: -1.0,
            place: Place {
                feet: FEET,
                grounded: true,
                airborne: false,
                on_wall: false,
                on_roof: false,
            },
            hold: None,
            prey,
        }
    }

    fn hunter(kind: MookKind) -> Climber {
        Climber::new(kind, FEET, true)
    }

    /// `XenomorphAI.Update`: three columns on, for 1 s; a facehugger leaps instead
    /// if its last attack was 1.5 s ago.
    #[test]
    fn it_runs_past_its_prey() {
        let grid = hall();
        for (kind, rested, leaps) in [
            (MookKind::AlienXenomorph, 9.0, false),
            (MookKind::AlienFaceHugger, 1.4, false),
            (MookKind::AlienFaceHugger, 1.5, true),
        ] {
            let mut alien = hunter(kind);
            alien.rested = rested;
            alien.attack(&me(&grid, kind, &[]), -1.0);
            assert_eq!((alien.winds_up, alien.rested), (leaps, 0.0), "{rested}");
            match alien.mind {
                Mind::Runs(col, left) => assert_eq!((col, left, leaps), (7, 1.0, false)),
                Mind::Rests(left) => assert_eq!((left, leaps), (1.55, true)),
                _ => panic!("{kind:?}"),
            }
            assert_eq!(alien.strike > 0.0, !leaps);
        }
    }

    /// `DoAlertedThink` with `nearDistance`.
    #[test]
    fn it_steps_through_who_is_too_near() {
        let grid = hall();
        for (way, steps) in [(-8.0, Some(8)), (8.0, Some(12)), (10.0, None)] {
            let prey = [hero(Vec2::new(way, 0.0))];
            let kind = MookKind::AlienXenomorph;
            let mind = hunter(kind).think(&me(&grid, kind, &prey));
            let runs = match mind {
                Mind::Runs(col, left) => Some((col, left)),
                _ => None,
            };
            assert_eq!(runs, steps.map(|col| (col, 1.0)), "{way}");
        }
    }

    /// `XenomorphAI.Update`: its way must end near the hero.
    #[test]
    fn it_gives_up_a_way_that_leads_elsewhere() {
        let grid = hall();
        let kind = MookKind::AlienXenomorph;
        let me = me(&grid, kind, &[]);
        for (away, follows) in [(63.0, true), (66.0, false)] {
            let mut alien = hunter(kind);
            let errand = Errand::to((20, 1), me.nature.skills);
            alien.prey.at = errand.end() + Vec2::X * away;
            alien.mind = Mind::Hunts(Some(errand));
            assert_eq!(alien.follow(&me, 0.01).is_some(), follows, "{away}");
        }
    }

    fn standing(facing: f32) -> Mook {
        Mook {
            vel: Vec2::ZERO,
            facing,
            grounded: true,
            frame: 0,
            frame_counter: 0.0,
            gun_frame: 0,
            fire_timer: 0.0,
            fire_anim: 0.0,
            alive: true,
            gun: Entity::PLACEHOLDER,
            stun: 0.0,
        }
    }

    /// `PolymorphicAI.HearSound` of an alerted one; `FacehuggerAI` does nothing.
    #[test]
    fn a_hunter_turns_to_a_sound_behind_it() {
        let turned = || Mind::Turns(Doubts::pausing(0.1));
        let turning = || Mind::Turns(Doubts::turning(FEET + Vec2::X, FEET, 0.0));
        let (xenomorph, hugger) = (MookKind::AlienXenomorph, MookKind::AlienFaceHugger);
        for (i, (kind, mind, away, turns)) in [
            (xenomorph, Mind::Hunts(None), 80.0, true),
            (xenomorph, Mind::Hunts(None), -80.0, false),
            (xenomorph, Mind::Runs(3, 1.0), 80.0, true),
            (xenomorph, Mind::Rests(1.0), 80.0, true),
            (xenomorph, Mind::Greets(0.0), 80.0, false),
            (xenomorph, turned(), 80.0, true),
            (xenomorph, turning(), 80.0, false),
            (hugger, Mind::Hunts(None), 80.0, false),
        ]
        .into_iter()
        .enumerate()
        {
            let mut alien = hunter(kind);
            (alien.mind, alien.unseen) = (mind, 5);
            let sound = FEET + Vec2::X * away;
            alien.hear(sound, (kind, FEET), &standing(-1.0), 7.0);
            assert_eq!(alien.unseen, if kind == hugger { 5 } else { 0 }, "{i}");
            // A new queue starts with 0.35 s.
            let Mind::Turns(doubts) = &mut alien.mind else {
                assert!(!turns, "{i}");
                continue;
            };
            let is_new = doubts.step(0.34).is_none() && doubts.step(0.02).is_none();
            let starts = is_new && doubts.step(0.0) == Some(Doubt::Face(1.0));
            assert!(starts, "{i}");
            assert_eq!(turns, i != 6, "{i}");
        }
    }

    /// `Alien.FallDamage`, and `AlienClimber.Damage` of a curious one.
    #[test]
    fn a_fall_cuts_its_deeds_short() {
        let waits = |mind: &mut Mind, time: f32| {
            let Mind::Wonders(doubts, None) = mind else {
                return false;
            };
            let starts = doubts.step(time - 0.01).is_none() && !doubts.is_over();
            starts && doubts.step(0.02).is_none() && doubts.is_over()
        };
        let sound = FEET + Vec2::X * 80.0;
        let wonders = || Mind::Wonders(Doubts::of_alien(sound, FEET, 0.0), None);
        let (xenomorph, melter) = (MookKind::AlienXenomorph, MookKind::AlienMelter);
        for (kind, fall_speed, is_deep) in [
            (xenomorph, 345.0, false),
            (xenomorph, 355.0, true),
            (melter, 365.0, false),
            (melter, 375.0, true),
        ] {
            let land = |mind: Mind| {
                let mut alien = hunter(kind);
                alien.mind = mind;
                alien.land(kind, fall_speed, &mut Idle::default());
                alien.mind
            };
            let hunts = land(Mind::Runs(1, 1.0));
            let rests = matches!(hunts, Mind::Rests(left) if left == 0.4);
            assert_eq!(rests, is_deep, "{kind:?} {fall_speed}");
            assert_eq!(waits(&mut land(wonders()), 0.4), is_deep);
            let comes = Errand::to((20, 1), Skills::XENOMORPH);
            let calms_down = matches!(land(Mind::Comes(comes, 1.0)), Mind::Calm);
            assert_eq!(calms_down, is_deep);
        }
        let mut alien = hunter(melter);
        alien.mind = wonders();
        let hp = alien.hp - 1;
        alien.feel(&mut standing(-1.0), hp, true, 0.01);
        assert!(waits(&mut alien.mind, 0.7));
    }

    /// `AlienClimber.Damage`.
    #[test]
    fn a_blow_that_knocks_it_down_makes_it_wait() {
        for (alerted, falls, rests) in [
            (true, true, true),
            (true, false, false),
            (false, true, false),
        ] {
            let mut alien = Climber::new(MookKind::AlienMelter, FEET, alerted);
            let mut mook = standing(-1.0);
            let hp = alien.hp - 2;
            alien.feel(&mut mook, hp, falls, 0.01);
            assert!((alien.numb - 0.5).abs() < 0.001, "{}", alien.numb);
            assert_eq!(mook.stun, if falls { 0.3 } else { 0.0 });
            let waits = matches!(alien.mind, Mind::Rests(left) if left == 0.7);
            assert_eq!(waits, rests, "{alerted} {falls}");
            alien.feel(&mut mook, hp, falls, 0.5);
            assert!(alien.numb <= 0.001, "only once");
        }
    }

    /// `IsAboveAnEnemy`: from the edge of a ceiling it does not see a hero in the
    /// air above it.
    #[test]
    fn it_does_not_drop_on_whom_is_above() {
        let grid = map(&["....", "....", "##..", "....", "....", "####"]);
        for (at, falls) in [(Vec2::new(29.0, 8.0), true), (Vec2::new(38.0, 60.0), false)] {
            let prey = [Prey { at, is_hero: true }];
            let mut me = me(&grid, MookKind::AlienFaceHugger, &prey);
            (me.feet, me.facing) = (Vec2::new(24.0, 28.0), 1.0);
            assert_eq!(me.is_above().is_some(), falls, "{at}");
        }
    }
}
