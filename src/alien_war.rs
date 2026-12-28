//! The aliens and the soldiers fight each other: `playerNum` -2 and -1 in
//! `GameModeController.DoesPlayerNumDamage`.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, MookKind, batter_mook, feet_of, scare, unit_in_reach,
};
use crate::flame_worm::enemy_step;
use crate::gore;
use crate::parallax::ParallaxCamera;
use crate::player::{EnemyExplosion, PlayerFeedback};
use crate::scout::Led;
use crate::vehicles::is_near;

/// `CanSeeNPCEnemyUnit`: how far outside of the picture a unit is still seen.
const SEEN_MARGIN: Vec2 = Vec2::new(80.0, 64.0);
/// `Alien.Update`: how near the soldiers get frightened, for how long, and how
/// often.
const SCARES_WITHIN: Vec2 = Vec2::splat(36.0);
const SCARE_TIME: f32 = 2.0;
const SCARES_EACH: f32 = 0.2;
/// `AlienXenomorph.RunFiring`: the middle of the jaws from its feet, their reach,
/// and the damage.
pub const JAWS_AT: Vec2 = Vec2::new(11.0, 6.0);
pub const JAWS: Vec2 = Vec2::new(3.0, 8.0);
const BITE_DAMAGE: i32 = 6;

#[derive(Clone, Copy, Debug)]
pub struct Fighter {
    pub who: Entity,
    pub feet: Vec2,
    kind: MookKind,
}

impl Fighter {
    /// The box test of `Map`.
    pub fn is_in_reach(&self, point: Vec2, reach: Vec2) -> bool {
        unit_in_reach(point, reach, self.feet, self.kind.unit_size())
    }

    /// Where `Map.CanSeeNPCEnemyUnit` looks for him.
    pub fn middle(&self) -> Vec2 {
        let size = self.kind.unit_size();
        self.feet + Vec2::Y * ((size.y.min(4.0) + size.x * 0.5) * 0.5 + 5.0)
    }
}

/// The living units of both sides that the others can see.
#[derive(Resource, Default)]
pub struct Sides {
    pub aliens: Vec<Fighter>,
    pub soldiers: Vec<Fighter>,
}

impl Sides {
    pub fn foes_of(&self, kind: MookKind) -> &[Fighter] {
        if kind.is_enemy_of_mooks() {
            &self.soldiers
        } else {
            &self.aliens
        }
    }
}

/// Finds the units of both sides in every frame.
pub fn muster(
    mut sides: ResMut<Sides>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mooks: Query<(Entity, &Mook, &MookExtra, &Transform)>,
) {
    let view = cameras.single().ok();
    sides.aliens.clear();
    sides.soldiers.clear();
    for (who, mook, ex, tf) in &mooks {
        let kind = ex.kind;
        let feet = feet_of(tf, kind.frame_dims().2);
        if !mook.alive || view.is_some_and(|view| !is_near(view, feet, SEEN_MARGIN)) {
            continue;
        }
        let side = if kind.is_enemy_of_mooks() {
            &mut sides.aliens
        } else {
            &mut sides.soldiers
        };
        side.push(Fighter { who, feet, kind });
    }
}

/// What the aliens do to the soldiers: the alerted ones frighten them, and a
/// xenomorph bites. [`crate::doodads::update_mooks`] sees to the hero.
#[allow(clippy::too_many_arguments)]
pub fn wage_war(
    mut commands: Commands,
    time: Res<Time>,
    sides: Res<Sides>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    minds: Query<&Led>,
    mut mooks: Query<(&mut Mook, &mut MookExtra, &Transform)>,
    mut wait: Local<f32>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    *wait -= dt;
    let scares = *wait < 0.0;
    if scares {
        *wait = SCARES_EACH;
    }
    for alien in &sides.aliens {
        let Ok((mook, ex, tf)) = mooks.get(alien.who) else {
            continue;
        };
        let feet = feet_of(tf, ex.kind.frame_dims().2);
        let (facing, vel) = (mook.facing, mook.vel);
        let led = minds.get(alien.who).ok();
        let is_alerted = led.is_some_and(|led| led.hurries) || ex.brute.on || ex.suicide_armed;
        let is_upset = mook.stun > 0.0 || ex.panic > 0.0 || ex.burning > 0.0;
        if !mook.alive || is_upset {
            continue;
        }
        let bites = ex.kind == MookKind::AlienXenomorph && led.is_some_and(|led| led.bites);
        if scares && is_alerted {
            let near = |soldier: &&Fighter| soldier.is_in_reach(feet, SCARES_WITHIN);
            for soldier in sides.soldiers.iter().filter(near) {
                let Ok((mut mook, mut ex, tf)) = mooks.get_mut(soldier.who) else {
                    continue;
                };
                let away = if soldier.feet.x >= feet.x { 1.0 } else { -1.0 };
                let unit = (&mut *mook, &mut *ex, tf);
                scare(unit, away, (SCARE_TIME, false), &mut fb.sfx, &mut fb.vfx);
            }
        }
        if !bites {
            continue;
        }
        let jaws = feet + JAWS_AT * Vec2::new(facing, 1.0);
        let victim = sides.soldiers.iter().find(|soldier| {
            let lives = |who| mooks.get(who).is_ok_and(|(mook, ..)| mook.alive);
            soldier.is_in_reach(jaws, JAWS) && lives(soldier.who)
        });
        let Some(victim) = victim.map(|soldier| soldier.who) else {
            continue;
        };
        if let Ok((mut mook, mut ex, tf)) = mooks.get_mut(victim) {
            batter_mook(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                (victim, &mut mook, &mut ex, tf),
                BITE_DAMAGE,
                gore::thrown_by(vel),
            );
            emit_sfx(&mut fb.sfx, MookKind::AlienXenomorph.voice(Sfx::Melee));
        }
    }
}
