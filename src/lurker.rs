//! `MentalState.Hiding`: a soldier with a jetpack lies in the long grass until the
//! hero is near, and jumps out at him.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{Mook, MookExtra, MookGun, MookKind, feet_of, nearest, settle};
use crate::flame_worm::enemy_step;
use crate::grass::Blade;
use crate::hanging::chance;
use crate::hearing::{Doubt, Doubts, ask, side_of};
use crate::player::{Player, PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::scout::is_distracted;
use crate::terrain::TerrainGrid;

/// `hidingLookXRange` and the height, from `EYES` over his feet.
const SIGHT: Vec2 = Vec2::new(64.0, 20.0);
const EYES: f32 = 8.0;
/// `jumpForce`, and how long he holds the key.
const JUMP: f32 = 200.0;
const HOLDS: f32 = 0.07;
/// `lastHidingTime`: for so long he may roll, unless he falls faster than this.
const ROLLS: f32 = 2.0;
const ROLLS_ABOVE: f32 = -150.0;

/// He lies in the grass, and [`crate::doodads::update_mooks`] leaves him alone.
#[derive(Component)]
pub struct Lurker {
    doubts: Doubts,
    /// For how long he has been looking out of the grass (`animatingRevealPosition`).
    peeps: Option<f32>,
}

/// For how long he has been in the air (`JumpOutOfHiding`).
#[derive(Component, Default)]
pub struct Leaper(f32);

impl Lurker {
    /// `hearingRangeX` and `hearingRangeY`.
    pub const EARS: Vec2 = Vec2::new(50.0, 0.0);

    /// `PolymorphicAI.HearSound`.
    pub fn hear(&mut self, seed: f32) {
        self.doubts = Doubts::in_hiding(seed);
    }
}

/// The frame of one who looks out of the grass. It rests three times.
fn peep(age: f32) -> Option<i32> {
    let mut left = age;
    (0..15).find(|frame| {
        left -= if matches!(frame, 4 | 6 | 9) {
            0.25
        } else {
            0.04
        };
        left < 0.0
    })
}

/// Shows a cell of his sheet, which has his arms in it.
fn pose(
    (col, row): (i32, i32),
    mook: &Mook,
    sprite: &mut Sprite,
    guns: &mut Query<&mut Visibility, With<MookGun>>,
) {
    let corner = Vec2::new(col as f32, row as f32) * 32.0;
    sprite.rect = Some(Rect::from_corners(corner, corner + 32.0));
    sprite.flip_x = mook.facing < 0.0;
    if let Ok(mut gun) = guns.get_mut(mook.gun) {
        *gun = Visibility::Hidden;
    }
}

/// `PolymorphicAI.InitialSetup` with `canHideInGrass`.
pub fn hide_soldiers(
    mut commands: Commands,
    grass: Query<&Blade>,
    soldiers: Query<(Entity, &MookExtra, &Transform), Added<MookExtra>>,
) {
    for (id, ex, tf) in &soldiers {
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        if ex.kind == MookKind::Jetpack && grass.iter().any(|blade| blade.hides(feet)) {
            commands.entity(id).insert(Lurker {
                doubts: Doubts::pausing(1.0 + chance(feet.x)),
                peeps: None,
            });
        }
    }
}

/// `DoHidingThink`, and `FullyAlert` of one who hides.
#[allow(clippy::type_complexity)]
pub fn lurk(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut fb: PlayerFeedback,
    heroes: Query<(&Transform, Option<&PlayerIntro>, Option<&PlayerLife>), With<Player>>,
    mut lurkers: Query<
        (
            Entity,
            &mut Lurker,
            &mut Mook,
            &mut MookExtra,
            &mut Transform,
            &mut Sprite,
        ),
        Without<Player>,
    >,
    mut guns: Query<&mut Visibility, With<MookGun>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let heroes: Vec<Vec2> = (heroes.iter())
        .filter(|(_, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
        })
        .map(|(tf, ..)| feet_of(tf, SPRITE_OFFSET_Y))
        .collect();
    for (id, mut lurker, mut mook, mut ex, mut tf, mut sprite) in &mut lurkers {
        if mook.stun > 0.0 || is_distracted(&ex) {
            commands.entity(id).remove::<Lurker>();
            continue;
        }
        settle(&grid, &mut mook, &mut tf, SPRITE_OFFSET_Y, dt);
        let feet = feet_of(&tf, SPRITE_OFFSET_Y);
        let seed = feet.x + time.elapsed_secs();
        if lurker.doubts.is_over() {
            lurker.doubts = Doubts::watching(seed);
        }
        let mut looks = false;
        match lurker.doubts.step(dt) {
            Some(Doubt::Ask) => {
                ask(&mut fb.sfx, &mut fb.vfx, id, ex.kind);
                lurker.peeps.get_or_insert(0.0);
            }
            Some(Doubt::Look) => looks = true,
            _ => {}
        }
        let is_near = |hero: &Vec2| {
            let way = hero - feet - Vec2::Y * EYES;
            way.abs().cmple(SIGHT).all()
        };
        let hero = nearest(heroes.iter().copied().filter(is_near), feet);
        if let Some(hero) = hero.filter(|_| looks) {
            let side = side_of(hero.x, feet.x);
            let wait = 1.0 + 0.1 * chance(seed);
            mook.facing = side;
            (mook.vel, mook.grounded) = (Vec2::new(5.0 * side, JUMP), false);
            ex.mind.leap_out(hero, side, wait);
            emit_sfx(&mut fb.sfx, Sfx::MookLaugh);
            commands.entity(id).remove::<Lurker>().insert(Leaper(0.0));
            continue;
        }
        let frame = lurker.peeps.and_then(peep);
        lurker.peeps = frame.and(lurker.peeps).map(|age| age + dt);
        pose((5 + frame.unwrap_or(0), 6), &mook, &mut sprite, &mut guns);
    }
}

/// `Mook.AnimateActualJumpingFrames` after he has jumped out.
pub fn leap_out(
    mut commands: Commands,
    time: Res<Time>,
    fb: PlayerFeedback,
    mut leapers: Query<(Entity, &mut Leaper, &mut Mook, &MookExtra, &mut Sprite)>,
    mut guns: Query<&mut Visibility, With<MookGun>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (id, mut leaper, mut mook, ex, mut sprite) in &mut leapers {
        let age = leaper.0;
        leaper.0 += dt;
        if mook.grounded || age > ROLLS || mook.stun > 0.0 || is_distracted(ex) {
            commands.entity(id).remove::<Leaper>();
            continue;
        }
        if age < HOLDS {
            mook.vel.y = JUMP;
        }
        if mook.vel.y >= ROLLS_ABOVE {
            let frame = (age / 0.025) as i32 % 10;
            pose((21 + frame, 2), &mook, &mut sprite, &mut guns);
        }
    }
}
