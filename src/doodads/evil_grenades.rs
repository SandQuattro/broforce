//! The grenades of the grenadier (`MookGrenadier`): the one that he throws and the one
//! that he drops when he dies.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::corpses::{CORPSE_LIFE, MookCorpse};
use super::{DoodadSprites, Z_ENEMY_BULLET, feet_of};
use crate::assets::bro_defs::SpecialDef;
use crate::audio::{Sfx, emit_sfx};
use crate::flame_worm::enemy_step;
use crate::hanging::{cell_of, chance};
use crate::parallax::ParallaxCamera;
use crate::player::parachute::{Parachute, knock_hero};
use crate::player::{
    EnemyExplosion, Explosion, GRENADE_FORCE, GRENADE_LIFT, Grenade, GrenadeBlast, Player,
    PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, launch_out_of_wall, warn_of_grenade,
};
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::vehicles::is_near;
use crate::vfx::{BeamFade, VfxEvent, emit_vfx};

/// `gravityM`, `frictionM`, and `angularFrictionM`.
const GRAVITY: f32 = 500.0 * 0.75;
const FRICTION: f32 = 0.44;
const ANGULAR_FRICTION: f32 = 5.0;
/// `minVelocityBounceSound`.
const LOUD_BOUNCE: f32 = 33.0;
/// `range`.
const RANGE: f32 = 42.0;
/// `SortOfFollow.IsItSortOfVisible`: farther outside of the picture it explodes.
const LOST: f32 = 48.0;
/// [`EnemyExplosion`] adds the half of a body to its radius.
const BODY: f32 = 7.5;
/// `CustomLineRenderer`.
const TRAIL_TIME: f32 = 0.25;

/// A prefab: `size`, `lifeM`, and `damage`.
struct Make {
    half: f32,
    life: f32,
    damage: i32,
}

/// `longFuseGrenade`.
const THROWN: Make = Make {
    half: 5.0,
    life: 1.2,
    damage: 10,
};
/// `specialGrenade`.
const DROPPED: Make = Make {
    half: 4.0,
    life: 0.7,
    damage: 8,
};

/// Goes with the [`Grenade`] of a grenadier.
#[derive(Component)]
pub struct EvilGrenade {
    /// `size`.
    half: f32,
    /// `flickerCounter`, `!mainMaterialShowing`, and `pulseCount`.
    flicker: f32,
    pub glows: bool,
    pulses: u32,
}

/// `Grenade.Launch`.
fn launch(commands: &mut Commands, make: &Make, at: Vec2, vel: Vec2) {
    let luck = |n: f32| chance(at.x * 1.7 + at.y + vel.x * 0.31 + n);
    let grenade = Grenade {
        vel,
        life: (2.0 + luck(1.0)) * make.life,
        spin: -vel.x.signum() * (200.0 + luck(2.0) * 300.0).to_radians(),
        def: SpecialDef {
            class: "GrenadeEvilSmall",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 16.0,
            draw_h: 16.0,
            damage: make.damage,
            range: RANGE,
        },
        stuck: false,
    };
    let evil = EvilGrenade {
        half: make.half,
        flicker: 0.0,
        glows: false,
        pulses: 0,
    };
    commands.spawn((
        grenade,
        evil,
        Sprite::from_color(Color::WHITE, Vec2::splat(16.0)),
        // `SpriteSM.offset` of half a pixel.
        Anchor(Vec2::splat(1.0 / 32.0)),
        Transform::from_translation(at.extend(Z_ENEMY_BULLET + luck(3.0) * 0.05)),
    ));
}

/// `MookGrenadier.AnimateThrowingHeldObject`. `hero` are the feet of the one whom he
/// knows of: the farther away he is, the stronger is the throw.
pub(super) fn throw(
    commands: &mut Commands,
    grid: &TerrainGrid,
    feet: Vec2,
    facing: f32,
    hero: Option<Vec2>,
    luck: f32,
) {
    let mut speed = Vec2::splat(130.0);
    if let Some(hero) = hero {
        let way = hero - feet;
        let reach = (70.0 + way.x.abs() * 0.9 + way.y * 0.4) * 0.0046;
        // A `SphereCast` upwards from 18 px over his feet.
        let is_low = [4.0, 12.0].iter().any(|x| {
            let above = feet + Vec2::new(x * facing, 38.0);
            grid.is_solid(cell_of(above.x), cell_of(above.y))
        });
        if is_low {
            speed *= Vec2::new(1.4, 0.4);
        }
        speed *= reach.clamp(0.5, 1.5) * 0.85 + 0.3 * luck;
    }
    let at = feet + Vec2::new(8.0 * facing, 24.0);
    launch(commands, &THROWN, at, speed * Vec2::new(facing, 1.0));
}

/// Where a body has dropped its grenade (`deathGrenadeDropPos`).
#[derive(Component)]
pub struct Dropped(pub Vec2);

/// `MookGrenadier.DropDeathGrenade`. `vel` is the speed of the body.
pub fn drop_grenade(commands: &mut Commands, feet: Vec2, vel: Vec2) {
    let vel = Vec2::new(vel.x * 0.15, vel.y * 0.25 + 110.0);
    launch(commands, &DROPPED, feet + Vec2::Y * 4.0, vel);
}

/// `MookGrenadier.CreateGibEffects`: a body that flies apart drops another grenade if it
/// has lain for long or far away from the first one.
pub fn drop_another(commands: &mut Commands, body: &MookCorpse, feet: Vec2, first: &Dropped) {
    if CORPSE_LIFE - body.life > 1.0 || feet.distance(first.0) > 16.0 {
        drop_grenade(commands, feet, body.vel);
    }
}

impl EvilGrenade {
    /// `Shrapnel.RunMovement` and `Grenade.Bounce`: where it is then, and whether it
    /// strikes a wall loudly.
    fn fly(&self, grid: &TerrainGrid, g: &mut Grenade, at: Vec2, dt: f32) -> (Vec2, bool) {
        g.vel.y -= GRAVITY * dt;
        let half = Vec2::splat(self.half);
        let below = Vec2::Y * self.half;
        let (moved, hit_x, hit_y) = move_and_collide(grid, at - below, half, g.vel * dt);
        if hit_x {
            g.vel.y *= 0.8;
            g.spin = (-g.vel.x.signum() * g.vel.y * ANGULAR_FRICTION).to_radians();
            g.vel.x *= -0.6;
        }
        if hit_y {
            let is_floor = g.vel.y < 0.0;
            g.vel.x *= if is_floor { 0.8 * FRICTION } else { 0.8 };
            let side = if is_floor { -1.0 } else { 1.0 };
            g.spin = (side * g.vel.x * ANGULAR_FRICTION).to_radians();
            g.vel.y *= -0.4;
        }
        let speed = g.vel.x.abs() + g.vel.y.abs();
        (moved + below, (hit_x || hit_y) && speed > LOUD_BOUNCE)
    }

    /// `Grenade.RunWarnings` in the last second: whether the red diamond flares up.
    fn flickers(&mut self, life: f32, dt: f32) -> bool {
        let rate = if life < 0.5 { 0.0667 } else { 0.133 };
        self.flicker += dt;
        if self.flicker <= rate {
            return false;
        }
        self.flicker -= rate;
        self.glows = !self.glows;
        self.pulses += u32::from(self.glows);
        self.glows && !self.pulses.is_multiple_of(2)
    }
}

/// `CustomLineRenderer`: a white strip above its way.
fn trail(commands: &mut Commands, from: Vec2, to: Vec2, z: f32) {
    let way = to - from;
    if way.length() < 0.1 {
        return;
    }
    let fade = BeamFade {
        life: TRAIL_TIME,
        max_life: TRAIL_TIME,
    };
    let middle = from.midpoint(to) + Vec2::Y * 2.5;
    let mut tf = Transform::from_translation(middle.extend(z));
    tf.rotate_z(way.to_angle());
    let size = Vec2::new(way.length() + 1.0, 3.0);
    commands.spawn((Sprite::from_color(Color::WHITE, size), tf, fade));
}

/// `Grenade.Update` and `Death`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_evil_grenades(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    (mut enemy_booms, mut blasts): (
        Option<ResMut<Messages<EnemyExplosion>>>,
        Option<ResMut<Messages<GrenadeBlast>>>,
    ),
    camera: Query<&Transform, (With<ParallaxCamera>, Without<EvilGrenade>)>,
    mut grenades: Query<(
        Entity,
        &mut Grenade,
        &mut EvilGrenade,
        &mut Transform,
        &mut Sprite,
    )>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let view = camera.single().ok();
    for (entity, mut g, mut evil, mut tf, mut sprite) in &mut grenades {
        let mut from = tf.translation.truncate();
        if g.is_added() {
            (from, g.vel) = launch_out_of_wall(&grid, from, g.vel);
        }
        let (at, is_loud) = evil.fly(&grid, &mut g, from, dt);
        if is_loud {
            emit_sfx(&mut fb.sfx, Sfx::GrenadeBounce);
        }
        (tf.translation.x, tf.translation.y) = (at.x, at.y);
        tf.rotate_z(g.spin * dt);
        g.life -= dt;
        if g.life <= 0.0 || view.is_some_and(|view| !is_near(view, at, Vec2::splat(LOST))) {
            commands.entity(entity).try_despawn();
            let (radius, damage) = (g.def.range, g.def.damage);
            if let Some(booms) = fb.booms.as_deref_mut() {
                booms.write(Explosion {
                    pos: at,
                    radius,
                    damage,
                });
            }
            if let Some(blasts) = blasts.as_deref_mut() {
                blasts.write(GrenadeBlast {
                    pos: at,
                    radius,
                    lift: GRENADE_LIFT,
                    is_evil: true,
                });
            }
            if let Some(booms) = enemy_booms.as_deref_mut() {
                booms.write(EnemyExplosion {
                    pos: at,
                    radius: radius - BODY,
                    damage,
                });
            }
            let (pos, strength) = (at, 0.2);
            emit_vfx(&mut fb.vfx, VfxEvent::HotFlash { pos, strength });
            emit_sfx(&mut fb.sfx, Sfx::GrenadeBlast);
            continue;
        }
        if g.life < 0.5 {
            warn_of_grenade(&mut fb.panics, at);
        }
        if g.life < 1.0 && evil.flickers(g.life, dt) {
            let (pos, vel) = (at, g.vel);
            emit_vfx(&mut fb.vfx, VfxEvent::RedWarningDiamond { pos, vel });
        }
        if let Some(sprites) = sprites.as_deref() {
            sprite.image = sprites.evil_grenade[usize::from(evil.glows)].clone();
        }
        // The later pieces lie in front of the earlier ones.
        let depth = tf.translation.z - 0.1 - g.life * 1e-3;
        trail(&mut commands, from, at, depth);
    }
}

/// `Map.ExplodeUnits` of `Grenade.Death` that does not hurt a hero but throws him up:
/// the only one of his own grenades, which spares him in the outer ring (`damageSender`),
/// and the second one of an enemy's, whose first one has killed whoever is nearer.
#[allow(clippy::type_complexity)]
pub fn throw_heroes_up(
    mut blasts: MessageReader<GrenadeBlast>,
    mut fb: PlayerFeedback,
    mut heroes: Query<(
        &Transform,
        &mut Player,
        &mut Parachute,
        Option<&PlayerIntro>,
        Option<&mut PlayerLife>,
    )>,
) {
    let is_away = fb.extraction.as_deref().is_some_and(|e| e.is_boarded())
        || (fb.buffs.as_deref()).is_some_and(|b| b.tank_bro.piloting.is_some());
    for blast in blasts.read() {
        let reach = blast.radius * if blast.is_evil { 1.5 } else { 1.0 };
        for (tf, mut hero, mut chute, intro, mut life) in &mut heroes {
            let is_safe = life.as_deref().is_some_and(|l| l.dead || l.invuln > 0.0);
            if is_away || is_safe || intro.is_some_and(|intro| intro.pending) {
                continue;
            }
            let way = feet_of(tf, SPRITE_OFFSET_Y) + Vec2::new(0.0, 9.5) - blast.pos;
            if way.length() < reach {
                let force = way / way.length().max(65.0) * GRENADE_FORCE + Vec2::Y * blast.lift;
                let buffs = fb.buffs.as_deref_mut();
                knock_hero(&mut hero, &mut chute, buffs, life.as_deref_mut(), force);
            }
        }
    }
}
