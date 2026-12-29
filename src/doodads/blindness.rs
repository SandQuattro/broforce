//! `Mook.Blind`: whoever has looked into a flash does not see the hero, but goes on
//! acting. Stars rise from his head, and from that of one who is stunned.

use bevy::prelude::*;

use super::mook_kinds::MookKind;
use super::mook_mind::{Nature, blind_wait};
use super::mooks::{Mook, MookExtra, unit_in_reach};
use super::{DoodadSprites, EnemyClock, feet_of};
use crate::audio::{Sfx, emit_sfx};
use crate::face_hugger::OnSoldier;
use crate::hanging::{chance, is_frozen};
use crate::parallax::ParallaxCamera;
use crate::scout::is_asleep;
use crate::villagers::star;

/// The time of `Map.BlindUnits` that nobody changes.
pub const BLIND_TIME: f32 = 9.0;

/// `Map.BlindUnits`.
#[derive(Message, Clone, Copy, Debug)]
pub struct BlindPulse {
    pub pos: Vec2,
    pub reach: f32,
}

/// The bullet of a blind one (`firingPlayerNum` 5): it hurts every enemy but him, and
/// neither the hero nor his friends.
#[derive(Component)]
pub struct Stray(pub Entity);

/// `Mook.Blind`.
pub(crate) fn blind(mook: &mut Mook, ex: &mut MookExtra, time: f32, seed: f32) {
    // `blindTime` is the time of a panic, too.
    ex.blind = ex.blind.max(ex.panic).max(time);
    ex.panic = 0.0;
    ex.moans_in = moans_after(time, seed);
    if let Some(nature) = Nature::of(ex.kind, false) {
        ex.mind.blind(&nature, seed);
        return;
    }
    let holds = match ex.kind {
        // `Blind` turns the AI off, or it does nothing without a hero.
        MookKind::HellBoomer | MookKind::HellBigGuy | MookKind::Warlock | MookKind::LostSoul => {
            ex.blind
        }
        _ => blind_wait(chance(seed)),
    };
    mook.stun = mook.stun.max(holds);
}

/// `Mook.Stun`: he stands still.
pub(crate) fn stun(mook: &mut Mook, ex: &mut MookExtra, time: f32, seed: f32) {
    mook.stun = mook.stun.max(time);
    ex.dazed = ex.dazed.max(time);
    ex.moans_in = moans_after(time, seed);
}

/// `stunVocalDelay`.
fn moans_after(time: f32, seed: f32) -> f32 {
    (0.2 + time * 0.1 + chance(seed + 0.3) * 0.5).clamp(0.2, 0.7)
}

pub fn apply_blind_pulses(
    mut pulses: MessageReader<BlindPulse>,
    time: Res<Time>,
    mut mooks: Query<(&mut Mook, &mut MookExtra, &Transform)>,
) {
    for pulse in pulses.read() {
        for (mut mook, mut ex, tf) in &mut mooks {
            let feet = feet_of(tf, ex.kind.frame_dims().2);
            let reach = Vec2::splat(pulse.reach);
            if unit_in_reach(pulse.pos, reach, feet, ex.kind.unit_size()) {
                blind(&mut mook, &mut ex, BLIND_TIME, time.elapsed_secs() + feet.x);
            }
        }
    }
}

/// `Mook.Update` and `RunBlindStars`.
#[allow(clippy::too_many_arguments)]
pub fn run_blindness(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    hugs: Query<&OnSoldier>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform, &Sprite)>,
) {
    let Some(sprites) = sprites.filter(|_| !is_frozen(&clock)) else {
        return;
    };
    let dt = clock.step(&time);
    let view = cameras.single().ok();
    for (entity, mut mook, mut ex, tf, sprite) in &mut mooks {
        let (_, _, offset_y) = ex.kind.frame_dims();
        let feet = feet_of(tf, offset_y);
        let is_dizzy = ex.blind.max(ex.panic).max(ex.dazed) > 0.0;
        if !(mook.alive && is_dizzy) || is_asleep(view, &mook, feet) {
            continue;
        }
        if ex.moans_in > 0.0 {
            ex.moans_in -= dt;
            if ex.moans_in <= 0.0
                && let Some(moan) = ex.kind.moan()
            {
                emit_sfx(&mut sfx, moan);
            }
        }
        // [`super::apply_freeze_pulse`] paints the frozen.
        let is_ice = ex.blind.max(ex.panic) <= 0.0 && sprite.color != Color::WHITE;
        let hides_head = ex.headless.is_some() || hugs.iter().any(|hug| hug.host == entity);
        if !(is_ice || hides_head || ex.dance > 0.0) {
            ex.star_clock += dt;
            if ex.star_clock > 0.1 {
                ex.star_clock -= 0.5;
                let seed = time.elapsed_secs() + feet.x;
                let rolls = [chance(seed), chance(seed + 1.7)];
                let star = star(&sprites, rolls, ex.kind.unit_size().y, offset_y);
                commands.entity(entity).with_child(star);
            }
        }
        if ex.dazed > 0.0 {
            ex.dazed = (ex.dazed - dt).max(0.0);
            if ex.dazed <= 0.0 {
                // `StopBeingStunned`.
                ex.choke = None;
                ex.mind.open_eyes();
            }
        }
        if ex.blind > 0.0 {
            ex.blind = (ex.blind - dt).max(0.0);
            if ex.blind <= 0.0 {
                // `StopBeingBlind`.
                ex.mind.open_eyes();
                mook.vel.x = 0.0;
            }
        }
    }
}
