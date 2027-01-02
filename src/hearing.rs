//! `Map.DisturbWildLife`, `Map.BotherNearbyMooks`, and `HearSound` of the enemies:
//! a sound makes a calm one curious and leads an alerted one to turn round.

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;
pub use platformer_core::hearing::{
    BESIDE, Doubt, Doubts, TURNS_AFTER, is_behind, looks_for, side_of, turns_round,
};

use crate::alien_ai::Climber;
use crate::audio::{Sfx, emit_sfx};
use crate::climbers::Dangling;
use crate::cross::Noises;
use crate::doodads::{
    HeroPlace, Mook, MookExtra, MookKind, Nature, ThrownMook, feet_of, nearest, scare,
    unit_in_reach,
};
use crate::flame_worm::enemy_step;
use crate::hanging::Strung;
use crate::idle::Idle;
use crate::lurker::Lurker;
use crate::pathing::cell_at;
use crate::player::PlayerFeedback;
use crate::scout::is_distracted;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::warlock::Lifted;

/// `MookRiotShield.Alert` of one who has lost his shield.
const DISARMED_PANIC: f32 = 0.9;

/// A sound that not everyone near can hear.
#[derive(Message, Clone, Copy, Debug)]
pub enum Whisper {
    /// `Map.BotherNearbyMooks`.
    Around { at: Vec2, reach: Vec2 },
    /// `Mook.Damage`: who survives a blow hears where it came from.
    Blow { whom: Entity, by: f32 },
    /// `HearSilencedSound`: he does not hear where a silent one came from.
    Prick(Entity),
    /// `Map.DisturbWildLife` of one who screams. [`Noises`] tells of it.
    Cry { at: Vec2, range: f32 },
    /// `Map.ForgetPlayer` near a hero who vanishes from the sight of the soldiers.
    Vanishes { at: Vec2, reach: Vec2 },
}

pub fn emit_whisper(out: &mut Option<ResMut<Messages<Whisper>>>, whisper: Whisper) {
    if let Some(whispers) = out.as_deref_mut() {
        whispers.write(whisper);
    }
}

/// `XenomorphAI.HearSound` of a calm one (adapts world coordinates to grid cells).
pub fn alien_doubts(sound: Vec2, feet: Vec2, seed: f32) -> Doubts {
    Doubts::of_hunter(sound.x, feet.x, cell_at(sound), seed)
}

/// `PolymorphicAI.HearSound` of a calm one.
pub fn enemy_doubts(sound: Vec2, feet: Vec2, seed: f32) -> Doubts {
    Doubts::of_enemy(sound.x, feet.x, seed)
}

/// `PolymorphicAI.HearSound` of one who is not calm, with the sound behind him.
pub fn turning_doubts(sound: Vec2, feet: Vec2, seed: f32) -> Doubts {
    Doubts::turning(sound.x, feet.x, seed)
}

/// `hearingRangeX` and `hearingRangeY`.
pub fn ears(kind: MookKind) -> Option<Vec2> {
    match kind {
        MookKind::Regular
        | MookKind::Undead
        | MookKind::Bazooka
        | MookKind::Grenadier
        | MookKind::Jetpack
        | MookKind::Skinless
        | MookKind::Warlock => Some(Vec2::new(50.0, 0.0)),
        MookKind::RiotShield => Some(Vec2::new(400.0, 350.0)),
        MookKind::Scout => Some(Vec2::new(350.0, 150.0)),
        MookKind::BigGuy => Some(Vec2::new(80.0, 25.0)),
        MookKind::HellBigGuy | MookKind::HellBoomer | MookKind::SoulCatcher => Some(Vec2::ZERO),
        MookKind::Suicide
        | MookKind::SuicideBig
        | MookKind::UndeadBomber
        | MookKind::Dog
        | MookKind::MegaDog
        | MookKind::HellDog => Some(Vec2::new(100.0, 50.0)),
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
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn hear_sounds(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut noises: Noises,
    mut heard: Local<MessageCursor<Whisper>>,
    hero: HeroPlace,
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
    let noises = noises.listen(&fb);
    let heroes = hero.all_feet();
    let whispers = fb.whispers.as_deref().map(|all| heard.read(all));
    let is_quiet = |whisper: &&Whisper| !matches!(whisper, Whisper::Cry { .. });
    let whispers = whispers.into_iter().flatten().filter(is_quiet);
    let whispers: Vec<Whisper> = whispers.copied().collect();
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
        if kind == MookKind::RiotShield && ex.blind > 0.0 {
            continue;
        }
        let is_hit = |whisper: &Whisper| match *whisper {
            Whisper::Blow { whom, .. } | Whisper::Prick(whom) => whom == id,
            _ => false,
        };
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
            Whisper::Cry { .. } | Whisper::Prick(_) | Whisper::Vanishes { .. } => None,
        });
        let nature = Nature::of(kind, false).filter(|_| lurker.is_none());
        if nature.is_some() {
            let seed = time.elapsed_secs() + feet.x;
            for whisper in &whispers {
                match *whisper {
                    Whisper::Prick(whom) if whom == id => ex.mind.wonder(seed),
                    Whisper::Vanishes { at, reach }
                        if unit_in_reach(at, reach, feet, kind.unit_size()) =>
                    {
                        ex.mind.lose_sight(mook.facing, seed);
                    }
                    _ => {}
                }
            }
        }
        for (i, sound) in around.map(|noise| noise.at).chain(near).enumerate() {
            let seed = time.elapsed_secs() + feet.x + i as f32 * 1.7;
            let side = side_of(sound.x, feet.x);
            if let Some(lurker) = lurker.as_deref_mut() {
                lurker.hear(seed);
            } else if let Some(nature) = &nature {
                if kind == MookKind::RiotShield && !ex.has_shield {
                    // `MookRiotShield.Alert`.
                    let unit = (&mut *mook, &mut *ex, tf);
                    let time = (DISARMED_PANIC, false);
                    scare(unit, -side, time, &mut fb.sfx, &mut fb.vfx);
                } else {
                    let place = (feet, mook.facing);
                    let hero = nearest(heroes.iter().copied(), feet);
                    ex.mind.hear(nature, sound, place, hero, seed);
                }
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
        let mut doubts = alien_doubts(first, FEET, 0.4);
        // Ignored while still thinking (before reaching `Go`).
        doubts.follow(cell_at(second), 0.0);
        for _ in 0..300 {
            if doubts.goes() {
                break;
            }
            doubts.step(0.01);
        }
        assert_eq!(doubts.step(0.0), Some(Doubt::Go(cell_at(first))));
        doubts.arrive();
        assert!(doubts.is_over(), "ignored while thinking");

        // Once on a `Go` past 1.0 s, a new sound queues a single redirect and
        // resets the 1.0 s cooldown so immediate follow-ups are ignored.
        let mut doubts = alien_doubts(first, FEET, 0.4);
        for _ in 0..300 {
            if doubts.goes() {
                break;
            }
            doubts.step(0.01);
        }
        run(&mut doubts, 1.1);
        doubts.follow(cell_at(second), 0.0);
        // Immediate second redirect is rejected because `heard` was just reset to 0.
        doubts.follow(cell_at(first), 0.0);
        doubts.arrive();
        assert_eq!(run(&mut doubts, 0.1), [Doubt::Ask]);
        assert_eq!(run(&mut doubts, 0.5).last(), goals_of(second).as_ref());
        doubts.arrive();
        assert!(doubts.is_over(), "only once");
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
