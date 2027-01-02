//! The brute of Hell (`MookHellBigGuy`, `BigGuyAI`): he stands still and sends
//! walls of flame at the hero.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::boomer::sees;
use crate::coop::PlayerSlot;
use crate::doodads::{
    EnemyClock, HeroPlace, Mook, MookExtra, MookKind, ThrownMook, feet_of, nearest, stun,
};
use crate::hanging::{chance, is_frozen};
use crate::player::SPRITE_OFFSET_Y;
use crate::player::bros::flame_wall::{HELL_WALL, WallDir, spawn_flame_wall};
use crate::scenes::Acting;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

/// The waits of `PolymorphicAI.FullyAlert`.
const GREETING_DELAY: f32 = 0.2;
const SIGHT_DELAY: f32 = 0.4;
/// `attackTime`, the pause of `BigGuyAI.DoAlertedThink`, and
/// `delayBetweenFiring`; the first and the last are longer in the hard mode.
const CYCLE: f32 = 0.3 + 0.4 + 1.0;
const HARD_CYCLE: f32 = 0.6 + 0.4 + 1.5;
/// `MookHellBigGuy.Damage`.
const STUNNED_ABOVE: i32 = 7;
const STUN: f32 = 3.0;

/// He has seen the hero (`MentalState.Alerted`).
struct Hunt {
    has_greeted: bool,
    /// Up to the next thought.
    rest: f32,
    /// `attackingDirection`.
    side: f32,
    /// `thoughtsSincePlayerSeen`.
    lost: u32,
}

#[derive(Component)]
pub struct Brute {
    hp: i32,
    hunt: Option<Hunt>,
}

impl Brute {
    /// An unhurt one with this health.
    pub fn new(hp: i32) -> Self {
        Self { hp, hunt: None }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn raise_flames(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    hero: HeroPlace,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut brutes: Query<
        (&mut Brute, &mut Mook, &mut MookExtra, &Transform),
        (Without<ThrownMook>, Without<Acting>),
    >,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    let hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    let heroes = hero.all_feet();
    for (mut brute, mut mook, mut ex, tf) in &mut brutes {
        if !mook.alive {
            continue;
        }
        if brute.hp - ex.hp > STUNNED_ABOVE {
            stun(
                &mut mook,
                &mut ex,
                STUN,
                time.elapsed_secs() + tf.translation.x,
            );
        }
        brute.hp = ex.hp;
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        if mook.stun > 0.0 || ex.panic > 0.0 || ex.burning > 0.0 || ex.dance > 0.0 {
            brute.hunt = None;
            ex.lure = None;
            continue;
        }
        let sees = |facing| {
            let heroes = heroes.iter().copied();
            nearest(heroes.filter(|&hero| sees(&grid, feet, facing, hero)), feet)
        };
        let Some(hunt) = &mut brute.hunt else {
            if let Some(prey) = sees(mook.facing) {
                brute.hunt = Some(Hunt {
                    has_greeted: false,
                    rest: GREETING_DELAY,
                    side: if prey.x < feet.x { -1.0 } else { 1.0 },
                    lost: 0,
                });
                ex.lure = Some(feet);
            }
            continue;
        };
        ex.lure = Some(feet);
        hunt.rest -= dt;
        if hunt.rest > 0.0 {
            continue;
        }
        if !hunt.has_greeted {
            hunt.has_greeted = true;
            hunt.rest += SIGHT_DELAY;
            mook.facing = hunt.side;
            emit_sfx(&mut sfx, MookKind::HellBigGuy.voice(Sfx::MookAlert));
            let pos = feet + Vec2::new(0.0, 28.0);
            emit_vfx(&mut vfx, VfxEvent::AlertBubble { pos });
            continue;
        }
        if hunt.lost > 6 {
            brute.hunt = None;
            ex.lure = None;
            continue;
        }
        if mook.facing != hunt.side {
            mook.facing = hunt.side;
            hunt.rest += SIGHT_DELAY;
            continue;
        }
        let dir = if mook.facing < 0.0 {
            WallDir::Left
        } else {
            WallDir::Right
        };
        let from = feet + Vec2::new(5.0 * mook.facing, 9.0);
        spawn_flame_wall(&mut commands, &HELL_WALL, PlayerSlot::P1, from, dir);
        mook.gun_frame = 6;
        mook.fire_anim = 0.0;
        hunt.rest += if hard { HARD_CYCLE } else { CYCLE };
        hunt.lost = match sees(mook.facing) {
            Some(_) => 0,
            None => hunt.lost + 1,
        };
        if hunt.lost > 2 {
            let is_right = chance(time.elapsed_secs() + feet.x) > 0.5;
            hunt.side = if is_right { 1.0 } else { -1.0 };
        }
    }
}
