//! `Map.DisturbWildLife`, `Map.BotherNearbyMooks`, and `HearSound` of the enemies:
//! a sound makes a calm one curious and leads an alerted one to turn round.

use std::collections::VecDeque;

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use crate::alien_ai::Climber;
use crate::audio::{Sfx, emit_sfx};
use crate::climbers::Dangling;
use crate::cross::Noises;
use crate::doodads::{Mook, MookExtra, MookKind, ThrownMook, feet_of, unit_in_reach};
use crate::flame_worm::enemy_step;
use crate::hanging::{Strung, chance};
use crate::idle::Idle;
use crate::lurker::Lurker;
use crate::pathing::{Cell, cell_at};
use crate::player::PlayerFeedback;
use crate::scout::is_distracted;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::warlock::Lifted;

/// `sightDelay` of the aliens.
const SIGHT_DELAY: f32 = 0.22;
/// Up to here a sound is not behind.
const BESIDE: f32 = 12.0;
/// `lastSuspiciousSoundHearTime`: how long one sound leads it.
const LEADS_FOR: f32 = 1.0;

/// A sound that not everyone near can hear.
#[derive(Message, Clone, Copy, Debug)]
pub enum Whisper {
    /// `Map.BotherNearbyMooks`.
    Around { at: Vec2, reach: Vec2 },
    /// `Mook.Damage`: who survives a blow hears where it came from.
    Blow { whom: Entity, by: f32 },
}

pub fn emit_whisper(out: &mut Option<ResMut<Messages<Whisper>>>, whisper: Whisper) {
    if let Some(whispers) = out.as_deref_mut() {
        whispers.write(whisper);
    }
}

/// An action of [`Doubts`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Doubt {
    Wait(f32),
    /// `EnemyActionType.QuestionMark`.
    Ask,
    /// `EnemyActionType.FacePoint`, to a side.
    Face(f32),
    /// `EnemyActionType.LookForEnemy`.
    Look,
    /// `EnemyActionType.FollowPath`.
    Go(Cell),
}

/// `MentalState.Suspicious`, and the queue of one who turns to a sound.
#[derive(Clone, Debug, Default)]
pub struct Doubts {
    steps: VecDeque<Doubt>,
    /// The time since `lastSuspiciousSoundHearTime`.
    heard: f32,
    /// `suspciousThinkCount`.
    thoughts: u8,
}

/// The side of `sound` for one at `x`.
pub fn side_of(sound: f32, x: f32) -> f32 {
    if sound < x { -1.0 } else { 1.0 }
}

/// `PolymorphicAI.HearSound`: only a sound behind him makes him turn.
pub fn is_behind(sound: Vec2, feet: Vec2, facing: f32) -> bool {
    let gap = sound.x - feet.x;
    gap.abs() > BESIDE && gap * facing < 0.0
}

/// `Random.Range(0.1f, 0.4f)`.
fn moment(seed: f32) -> Doubt {
    Doubt::Wait(0.1 + 0.3 * chance(seed))
}

impl Doubts {
    fn new(steps: impl Into<VecDeque<Doubt>>) -> Self {
        Self {
            steps: steps.into(),
            ..default()
        }
    }

    pub fn pausing(time: f32) -> Self {
        Self::new([Doubt::Wait(time)])
    }

    /// `XenomorphAI.HearSound` of a calm one.
    pub fn of_alien(sound: Vec2, feet: Vec2, seed: f32) -> Self {
        Self::new([
            Doubt::Wait(0.1 + chance(seed)),
            Doubt::Ask,
            Doubt::Face(side_of(sound.x, feet.x)),
            moment(seed + 0.3),
            Doubt::Look,
            moment(seed + 0.7),
            Doubt::Look,
            moment(seed + 1.1),
            Doubt::Go(cell_at(sound)),
        ])
    }

    /// `XenomorphAI.HearSound` of a curious one.
    pub fn follow(&mut self, sound: Vec2, seed: f32) {
        let is_free = match self.steps.front() {
            None => true,
            Some(Doubt::Go(_)) => self.heard > LEADS_FOR,
            Some(_) => false,
        };
        if is_free {
            self.heard = 0.0;
            let way = [Doubt::Ask, moment(seed), Doubt::Go(cell_at(sound))];
            self.steps.extend(way);
        }
    }

    /// `PolymorphicAI.DoHidingThink`.
    pub fn watching(seed: f32) -> Self {
        Self::new([Doubt::Wait(0.25 + 0.05 * chance(seed)), Doubt::Look])
    }

    /// `PolymorphicAI.HearSound` of one who hides.
    pub fn in_hiding(seed: f32) -> Self {
        Self::new([
            Doubt::Wait(0.1 + chance(seed)),
            Doubt::Ask,
            Doubt::Wait(0.4),
        ])
    }

    /// `PolymorphicAI.HearSound` of a calm one.
    pub fn of_enemy(sound: Vec2, feet: Vec2, seed: f32) -> Self {
        Self::new([
            Doubt::Wait(0.2 + 0.9 * chance(seed)),
            Doubt::Ask,
            Doubt::Face(side_of(sound.x, feet.x)),
            Doubt::Wait(0.4),
        ])
    }

    /// `PolymorphicAI.HearSound` of one who is not calm, with the sound behind him.
    pub fn turning(sound: Vec2, feet: Vec2, seed: f32) -> Self {
        Self::new([
            Doubt::Wait(TURNS_AFTER),
            Doubt::Face(side_of(sound.x, feet.x)),
            Doubt::Wait(looks_for(seed)),
        ])
    }

    /// Whether he is about to turn.
    pub fn turns(&self) -> bool {
        self.steps.iter().any(|step| matches!(step, Doubt::Face(_)))
    }

    pub fn is_over(&self) -> bool {
        self.steps.is_empty()
    }

    /// Whether it is on its way.
    pub fn goes(&self) -> bool {
        matches!(self.steps.front(), Some(Doubt::Go(_)))
    }

    /// The end of the way that [`Doubt::Go`] leads.
    pub fn arrive(&mut self) {
        self.steps.pop_front();
    }

    /// `RunQueue`: one action for each frame. [`Doubt::Go`] lasts until
    /// [`Self::arrive`].
    pub fn step(&mut self, dt: f32) -> Option<Doubt> {
        self.heard += dt;
        match self.steps.front_mut()? {
            Doubt::Wait(left) => {
                *left -= dt;
                if *left <= 0.0 {
                    self.steps.pop_front();
                }
                None
            }
            Doubt::Go(cell) => Some(Doubt::Go(*cell)),
            _ => self.steps.pop_front(),
        }
    }

    /// `DoSuspiciousThink`.
    pub fn think(&mut self, facing: f32, seed: f32) {
        self.thoughts += 1;
        self.steps.extend([Doubt::Wait(0.3), Doubt::Look]);
        if self.thoughts > 10 && chance(seed) > 0.8 {
            self.thoughts = 8;
            self.steps.push_back(Doubt::Face(-facing));
        }
        self.steps.push_back(Doubt::Wait(0.3));
    }
}

/// `PolymorphicAI.HearSound`: the time until he turns to a sound.
pub const TURNS_AFTER: f32 = 0.35;

/// `FaceDirectionWhileAlerted`: how long he looks there.
pub fn looks_for(seed: f32) -> f32 {
    SIGHT_DELAY * 0.3 + 0.1 + 0.4 * chance(seed)
}

/// `hearingRangeX` and `hearingRangeY`.
pub fn ears(kind: MookKind) -> Option<Vec2> {
    match kind {
        MookKind::AlienFaceHugger | MookKind::AlienMelter => Some(Vec2::new(40.0, 0.0)),
        MookKind::AlienXenomorph | MookKind::AlienBrute => Some(Vec2::new(100.0, 50.0)),
        _ => None,
    }
}

/// `EnemyActionType.QuestionMark`.
pub fn ask(
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    whom: Entity,
    kind: MookKind,
) {
    emit_sfx(sfx, kind.voice(Sfx::MookConfused));
    let over = 36.0 - kind.frame_dims().2;
    emit_vfx(vfx, VfxEvent::QuestionBubble { whom, over });
}

/// Who hears what.
#[allow(clippy::type_complexity)]
pub fn hear_sounds(
    mut commands: Commands,
    time: Res<Time>,
    fb: PlayerFeedback,
    mut noises: Noises,
    mut heard: Local<MessageCursor<Whisper>>,
    held: Query<(), Or<(With<ThrownMook>, With<Strung>, With<Lifted>)>>,
    mut enemies: Query<(
        Entity,
        &Transform,
        (&mut Mook, &mut MookExtra, &mut Idle),
        Option<&mut Climber>,
        Option<&mut Lurker>,
        Has<Dangling>,
    )>,
) {
    let noises = noises.listen(fb.booms.as_deref());
    let whispers = fb.whispers.as_deref().map(|all| heard.read(all));
    let whispers: Vec<Whisper> = whispers.into_iter().flatten().copied().collect();
    if enemy_step(&fb, &time).is_none() {
        return;
    }
    let loud: Vec<_> = noises.iter().filter(|noise| !noise.is_hostile).collect();
    if loud.is_empty() && whispers.is_empty() {
        return;
    }
    for (id, tf, body, mut climber, mut lurker, hangs) in &mut enemies {
        let (mut mook, mut ex, mut idle) = body;
        let kind = ex.kind;
        let ears = match lurker {
            Some(_) => Some(Lurker::EARS),
            None => ears(kind),
        };
        let Some(ears) = ears.filter(|_| mook.alive) else {
            continue;
        };
        if mook.stun > 0.0 || is_distracted(&ex) || held.contains(id) {
            continue;
        }
        let is_hit = |whisper| matches!(whisper, &Whisper::Blow { whom, .. } if whom == id);
        if lurker.is_some() && whispers.iter().any(is_hit) {
            // `PolymorphicAI.SetRevealed`.
            commands.entity(id).remove::<Lurker>();
            lurker = None;
        }
        let feet = feet_of(tf, kind.frame_dims().2);
        let around = loud.iter().filter(|noise| {
            let gap = (noise.at - feet).abs();
            !hangs && gap.cmplt(ears + noise.range).all()
        });
        let near = whispers.iter().filter_map(|whisper| match *whisper {
            Whisper::Around { at, reach } => {
                let hears = !hangs && unit_in_reach(at, reach, feet, kind.unit_size());
                hears.then_some(at)
            }
            // `AlienClimber.Damage`: it has let go already.
            Whisper::Blow { whom, .. } if hangs => {
                (whom == id && kind != MookKind::AlienXenomorph).then_some(feet)
            }
            Whisper::Blow { whom, by } => (whom == id).then_some(feet - Vec2::X * by),
        });
        for (i, sound) in around.map(|noise| noise.at).chain(near).enumerate() {
            let seed = time.elapsed_secs() + feet.x + i as f32 * 1.7;
            let side = side_of(sound.x, feet.x);
            if let Some(lurker) = lurker.as_deref_mut() {
                lurker.hear(seed);
            } else if kind == MookKind::AlienMelter && ex.suicide_armed {
                // `AlienMelterAI.HearSound`.
                if (sound.x - feet.x).abs() > BESIDE {
                    mook.facing = side;
                }
            } else if let Some(climber) = climber.as_deref_mut() {
                climber.hear(sound, (kind, feet), &mook, seed);
            } else if !ex.brute.on {
                idle.hear(sound, feet, mook.facing, seed);
            } else if is_behind(sound, feet, mook.facing) {
                ex.brute.turn_to(sound.x, looks_for(seed));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEET: Vec2 = Vec2::new(160.0, 8.0);

    /// Everything it does within `seconds`.
    fn run(doubts: &mut Doubts, seconds: f32) -> Vec<Doubt> {
        let frames = (seconds * 60.0) as usize;
        let steps = (0..frames).filter_map(|_| doubts.step(1.0 / 60.0));
        steps.collect()
    }

    /// `XenomorphAI.HearSound` of one that is on its way to a sound.
    #[test]
    fn a_new_sound_leads_it_on_after_a_second() {
        let [first, second] = [300.0, 400.0].map(|x| Vec2::new(x, 8.0));
        let goals = |doubts: &Doubts| -> Vec<Cell> {
            let goals = doubts.steps.iter().filter_map(|step| match step {
                Doubt::Go(cell) => Some(*cell),
                _ => None,
            });
            goals.collect()
        };
        let mut doubts = Doubts::of_alien(first, FEET, 0.4);
        doubts.follow(second, 0.0);
        assert_eq!(goals(&doubts), [cell_at(first)], "it only thinks yet");
        doubts.steps.drain(..8);
        doubts.heard = 0.9;
        doubts.follow(second, 0.0);
        assert_eq!(goals(&doubts), [cell_at(first)], "too early");
        run(&mut doubts, 0.2);
        doubts.follow(second, 0.0);
        doubts.follow(first, 0.0);
        assert_eq!(goals(&doubts), [first, second].map(cell_at), "only once");
        doubts.arrive();
        assert_eq!(run(&mut doubts, 0.1), [Doubt::Ask]);
        assert_eq!(run(&mut doubts, 0.5).last(), goals_of(second).as_ref());
    }

    fn goals_of(sound: Vec2) -> Option<Doubt> {
        Some(Doubt::Go(cell_at(sound)))
    }

    /// `DoSuspiciousThink`: it turns round now and then after ten thoughts.
    #[test]
    fn a_curious_one_looks_round() {
        let mut doubts = Doubts::default();
        let mut turns = vec![];
        for i in 0..200 {
            assert!(doubts.is_over());
            doubts.think(1.0, i as f32);
            let mut done = run(&mut doubts, 0.55);
            assert!(!doubts.is_over(), "{i}");
            done.extend(run(&mut doubts, 0.15));
            assert_eq!(done[0], Doubt::Look, "{i}");
            match done[..] {
                [_] => {}
                [_, Doubt::Face(-1.0)] => turns.push(i),
                _ => panic!("{done:?}"),
            }
        }
        assert!(turns[0] >= 10, "{turns:?}");
        assert!(turns.windows(2).all(|two| two[1] - two[0] >= 3));
        assert!((15..50).contains(&turns.len()), "{}", turns.len());
    }
}
