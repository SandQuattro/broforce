//! Flashes, frost, and fright that reach every enemy around.

use bevy::prelude::*;

use super::feet_of;
use super::mook_kinds::MookKind;
use super::mooks::{Mook, MookExtra};
use super::pure_evil::{PureEvil, SatanAi};
use crate::audio::{Sfx, emit_sfx};
use crate::hanging::Strung;
use crate::player::SPRITE_OFFSET_Y;
use crate::vfx::{VfxEvent, emit_vfx};

/// Grenade `Grenade.Death` damage: 25 damage, 48 px range kills Mooks and
/// damages PureEvil; friendly fire is off.
pub fn apply_flash_stun(
    mut events: MessageReader<crate::player::FlashStun>,
    mut neural_pulses: Option<ResMut<Messages<crate::player::NeuraliserPulse>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut mooks: Query<(&mut Mook, &Transform)>,
) {
    for ev in events.read() {
        for (mut mook, tf) in &mut mooks {
            if mook.alive && tf.translation.truncate().distance(ev.pos) <= ev.radius {
                mook.stun = mook.stun.max(3.0);
            }
        }
    }
    if let Some(np) = neural_pulses.as_deref_mut() {
        for ev in np.drain() {
            for (mut mook, tf) in &mut mooks {
                let mpos = tf.translation.truncate();
                if mook.alive
                    && (mpos.x - ev.pos.x).abs() <= ev.radius + 8.0
                    && (mpos.y - ev.pos.y).abs() <= ev.radius + 10.0
                {
                    let newly_blinded = mook.stun < ev.blind_time * 0.5;
                    mook.stun = mook.stun.max(ev.blind_time);
                    if newly_blinded {
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::AlertBubble {
                                pos: mpos + Vec2::new(0.0, 14.0),
                            },
                        );
                    }
                }
            }
        }
    }
}

/// Demolition Bro Freeze Bomb: freezes Mooks solid in icy blue tint for 4.5 s.
pub fn apply_freeze_pulse(
    mut events: MessageReader<crate::player::FreezePulse>,
    mut mooks: Query<(&mut Mook, &Transform, &mut Sprite)>,
) {
    for ev in events.read() {
        for (mut mook, tf, mut sprite) in &mut mooks {
            if mook.alive && tf.translation.truncate().distance(ev.pos) <= ev.radius {
                mook.stun = mook.stun.max(4.5);
                sprite.color = Color::srgb(0.45, 0.85, 1.0);
            }
        }
    }
}

/// `MookRiotShield.DisarmShield`.
pub(crate) fn disarm_shield(
    mook: &mut Mook,
    ex: &mut MookExtra,
    center: Vec2,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    ex.has_shield = false;
    mook.vel.y = mook.vel.y.max(70.0);
    mook.grounded = false;
    emit_sfx(sfx, Sfx::TileBreakStone);
    emit_vfx(
        vfx,
        VfxEvent::BlockDestroyed {
            pos: center + Vec2::new(mook.facing * 8.0, 4.0),
            kind: crate::vfx::BlockDebrisKind::Stone,
            blast_origin: center,
        },
    );
}

/// `Mook.Panic`. An enemy that already panics runs on in the same direction,
/// only the time can grow.
pub(crate) fn scare(
    (mook, ex, tf): (&mut Mook, &mut MookExtra, &Transform),
    side: f32,
    (time, forgets): (f32, bool),
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    if !mook.alive
        // The port has one timer for freezing, blinding, and stunning.
        // Only the first two block the panic, and they last long.
        || mook.stun > time
        || ex.kind == MookKind::AlienBrute
    {
        return;
    }
    if ex.panic <= 0.0 {
        ex.mind.panic(forgets);
        ex.panic_dir = side;
        if ex.has_shield {
            disarm_shield(mook, ex, tf.translation.truncate(), sfx, vfx);
        }
        if ex.burning <= 0.0 {
            emit_sfx(sfx, ex.kind.voice(Sfx::MookPanic));
        }
    }
    ex.panic = ex.panic.max(time);
}

/// Frightens the enemies in reach of every [`crate::player::PanicPulse`]
/// (`Map.PanicUnits`).
pub fn apply_panic_pulses(
    mut events: MessageReader<crate::player::PanicPulse>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut mooks: Query<(&mut Mook, &mut MookExtra, &Transform), Without<Strung>>,
    mut satans: Query<(&PureEvil, &mut SatanAi, &Transform)>,
) {
    for ev in events.read() {
        let away = |feet: Vec2| if feet.x >= ev.pos.x { 1.0 } else { -1.0 };
        let reaches = |feet: Vec2, size: Vec2| {
            (feet.x - ev.pos.x).abs() - ev.reach.x < size.x
                && (feet.y + size.y * 0.5 + 3.0 - ev.pos.y).abs() - ev.reach.y < size.y
        };
        for (mut mook, mut ex, tf) in &mut mooks {
            let feet = feet_of(tf, ex.kind.frame_dims().2);
            if !reaches(feet, ex.kind.unit_size()) {
                continue;
            }
            let side = match ev.flee {
                crate::player::Flee::Away => away(feet),
                crate::player::Flee::Side(side) => side,
                crate::player::Flee::Onward => mook.facing,
            };
            let unit = (&mut *mook, &mut *ex, tf);
            scare(unit, side, (ev.time, ev.forgets), &mut sfx, &mut vfx);
        }
        for (evil, mut ai, tf) in &mut satans {
            let feet = feet_of(tf, SPRITE_OFFSET_Y);
            if !evil.alive || ai.invuln > 0.0 || !reaches(feet, MookKind::Regular.unit_size()) {
                continue;
            }
            if ai.panic_timer <= 0.0 {
                ai.flee_dir = match ev.flee {
                    crate::player::Flee::Away => away(feet),
                    crate::player::Flee::Side(side) => side,
                    crate::player::Flee::Onward => ai.facing,
                };
            }
            ai.panic_timer = ai.panic_timer.max(ev.time);
        }
    }
}
