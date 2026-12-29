//! The alien melters (`AlienMelter`, `AlienMelterAI`): they curl up, roll at
//! the hero, and cover everything around in acid.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::MookKind;
use crate::gore;
use crate::player::{AcidExplosion, Explosion, UnitBlast};
use crate::slime::SlimeSpill;
use crate::vfx::{CameraShake, SLIME, VfxEvent, emit_vfx};

/// `suicideTimer`. `AlienMelterAI` runs it down twice in every frame.
pub const FUSE_TIME: f32 = 6.0;
pub const FUSE_SPEED: f32 = 2.0;
/// `IsPlayerNearby`, and what it leaves of the fuse.
pub const NEAR: Vec2 = Vec2::new(44.0, 16.0);
pub const NEAR_FUSE: f32 = 0.5;
/// `IsEnemyUnitNearby`, and what it leaves.
pub const FOE_NEAR: Vec2 = Vec2::new(48.0, 24.0);
pub const FOE_FUSE: f32 = 0.55;
/// `deathCounter` after `Death` and after `ThrowMook`.
pub const DEATH_TIME: f32 = 0.4;
pub const THROWN_TIME: f32 = 1.4;
/// `Land`.
pub const BOUNCES_ABOVE: f32 = 200.0;
pub const BOUNCE: f32 = 0.3;
/// `AnimateMelterRolling`.
pub const FRAME_TIME: f32 = 0.022;
/// `rollingFrameSoundFrequency`.
pub const FRAMES_PER_SOUND: i32 = 5;
/// `suicideDelay`: he curls up in place.
const CURL_TIME: f32 = 0.5;
const CURL_FRAMES: i32 = 10;

/// Whether a melter with this much of the fuse left is still in place.
pub fn curls(fuse: f32) -> bool {
    fuse > FUSE_TIME - CURL_TIME * FUSE_SPEED
}

/// `AnimateIdle` and `AnimateMelterRolling`, by the frames since the start.
pub fn ball_cell(frame: i32) -> (usize, usize) {
    let col = if frame < CURL_FRAMES {
        10 + frame
    } else {
        20 + (frame - CURL_FRAMES) % 12
    };
    (col as usize, 2)
}

/// `MakeEffects`. After a `Gib` it does nothing to the heroes.
pub fn burst(
    commands: &mut Commands,
    acid_blasts: &mut Option<ResMut<Messages<AcidExplosion>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    shake: &mut Option<ResMut<CameraShake>>,
    (feet, is_harmless): (Vec2, bool),
) {
    let above = |y: f32| feet + Vec2::new(0.0, y);
    if let Some(blasts) = acid_blasts.as_deref_mut() {
        blasts.write(AcidExplosion {
            blast: Explosion {
                pos: above(3.0),
                radius: 30.0,
                damage: 9,
                units: UnitBlast::new(46.0, 30.0, 500.0, 300.0),
                ..default()
            },
            heroes: if is_harmless { 0.0 } else { 33.6 },
            ground: (feet, 20.0, 15),
        });
    }
    commands.spawn(SlimeSpill::new(60.0, 15).at(above(8.0)));
    emit_vfx(vfx, VfxEvent::SlimeBlast { pos: feet });
    let kind = MookKind::AlienMelter;
    emit_vfx(vfx, VfxEvent::BloodBlast { kind, feet });
    for (pos, spread, force, vel, count) in [
        (above(6.0), Vec2::new(6.0, 5.0), 300.0, 150.0, 34),
        (feet, Vec2::splat(15.0), 140.0, 0.0, 20),
    ] {
        let drops = VfxEvent::Dots {
            color: SLIME,
            pos,
            spread,
            force,
            vel: Vec2::new(0.0, vel),
            count,
        };
        emit_vfx(vfx, drops);
    }
    if let Some(shake) = shake.as_deref_mut() {
        shake.add(0.9);
    }
    emit_sfx(sfx, Sfx::BomberDeath);
    gore::blow_apart(vfx, kind, feet);
}
