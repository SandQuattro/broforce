//! What strikes the solid things that are no blocks but lie in the layer of the
//! ground: the shots end in them, and the blasts dig at them.

use bevy::ecs::message::MessageCursor;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::doodads::EnemyBullet;
use crate::flame_worm::enemy_step;
use crate::player::{
    Bullet, Explosion, PlayerFeedback, StrikeBox, end_shot, shot_half, spares_doodads,
};

/// Half the size of a shot of an enemy that meets a block.
const ENEMY_SHOT_HALF: Vec2 = Vec2::splat(3.0);

/// The collider of a thing: a box with round corners. Without a `half` it is a
/// circle.
#[derive(Clone, Copy)]
pub struct Shell {
    pub center: Vec2,
    pub half: Vec2,
    pub round: f32,
}

impl Shell {
    /// Whether it touches a box around a point.
    pub fn touches(&self, point: Vec2, reach: Vec2) -> bool {
        let gap = (self.center - point).abs() - self.half - reach;
        gap.max(Vec2::ZERO).length() <= self.round
    }
}

/// `Map.DamageDoodads` of a melee around this point, whatever else it strikes.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct DoodadBlow(pub Vec2);

impl DoodadBlow {
    pub const DAMAGE: i32 = 3;
    pub const REACH: f32 = 6.0;
}

#[derive(SystemParam)]
pub struct Blows<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub fb: PlayerFeedback<'w>,
    time: Res<'w, Time>,
    seen: Local<'s, MessageCursor<Explosion>>,
    seen_blows: Local<'s, MessageCursor<DoodadBlow>>,
    shots: Query<
        'w,
        's,
        (
            Entity,
            &'static Bullet,
            &'static Transform,
            Option<&'static StrikeBox>,
        ),
    >,
    enemy_shots: Query<'w, 's, (Entity, &'static EnemyBullet, &'static Transform)>,
}

/// A blow at a doodad that lets the shots pass.
pub struct Passed {
    /// The index of the doodad.
    pub index: usize,
    /// None is a blast or a [`DoodadBlow`].
    pub shot: Option<Entity>,
    pub damage: i32,
    /// The speed of the shot.
    pub force: Vec2,
}

/// What the shells belong to.
#[derive(Clone, Copy, PartialEq)]
enum Layer {
    /// Any shot ends there.
    Ground,
    /// The same for a `Doodad`: a [`DoodadBlow`] strikes it.
    Doodad,
    /// The shots of the enemies pass, and those of the hero end there.
    Unit,
    /// The same, and a blast reaches it as far as the soldiers.
    Body,
}

/// Places on the way of a shot that are near enough to each other to miss nothing.
fn along(from: Vec2, way: Vec2) -> impl Iterator<Item = Vec2> {
    let steps = (way.length() / 4.0).ceil().max(1.0);
    (0..=steps as usize).map(move |i| from + way * (i as f32 / steps))
}

fn without_places(struck: Vec<(usize, i32, Vec2)>) -> Vec<(usize, i32)> {
    let hits = struck.into_iter();
    hits.map(|(i, damage, _)| (i, damage)).collect()
}

impl Blows<'_, '_> {
    /// The index of every struck thing with the damage. A shot strikes the first
    /// one in its way and ends there.
    pub fn at(&mut self, shells: &[Shell]) -> Vec<(usize, i32)> {
        without_places(self.strike(shells, Layer::Ground))
    }

    /// The same for a `Doodad`.
    pub fn at_doodads(&mut self, shells: &[Shell]) -> Vec<(usize, i32)> {
        without_places(self.strike(shells, Layer::Doodad))
    }

    /// The same with the places of the blows.
    pub fn places(&mut self, shells: &[Shell]) -> Vec<(usize, i32, Vec2)> {
        self.strike(shells, Layer::Ground)
    }

    /// The same for an enemy, whom his friends do not hurt.
    pub fn at_enemy(&mut self, shells: &[Shell]) -> Vec<(usize, i32)> {
        without_places(self.strike(shells, Layer::Unit))
    }

    /// The blows at one enemy with their damage and places. The hero learns of his
    /// strikes at him.
    pub fn at_body(&mut self, body: Entity, health: i32, shell: Shell) -> Vec<(i32, Vec2)> {
        let hits = self.at_bodies(&[(body, health, shell)]).into_iter();
        hits.map(|(_, damage, at)| (damage, at)).collect()
    }

    /// The same for several enemies with their health.
    pub fn at_bodies(&mut self, bodies: &[(Entity, i32, Shell)]) -> Vec<(usize, i32, Vec2)> {
        let shells: Vec<_> = bodies.iter().map(|(.., shell)| *shell).collect();
        let struck = self.strike(&shells, Layer::Body);
        if !struck.is_empty()
            && let Some(strikes) = self.fb.strikes.as_deref_mut()
        {
            for (_, _, tf, strike) in &self.shots {
                let at = tf.translation.truncate();
                for (body, health, shell) in bodies {
                    if let Some(strike) = strike.filter(|strike| shell.touches(at, strike.half)) {
                        strikes.hits.push(strike.hit(*body, at, *health));
                    }
                }
            }
        }
        struck
    }

    /// `Map.DamageDoodads` for those that are not `isImpenetrable`: the shots of the
    /// hero strike everything in their way and fly on, and those of the enemies do
    /// nothing. A shot strikes a thing as long as it is in it. The shells are so much
    /// wider than the doodads.
    pub fn through(&mut self, shells: &[Shell], margin: f32) -> Vec<Passed> {
        let Some(dt) = enemy_step(&self.fb, &self.time) else {
            return vec![];
        };
        let mut struck = vec![];
        let mut strike = |shot, damage, force, is_near: &dyn Fn(&Shell) -> bool| {
            let near = (0..shells.len()).filter(|&i| is_near(&shells[i]));
            struck.extend(near.map(|index| Passed {
                index,
                shot,
                damage,
                force,
            }));
        };
        for (shot, bullet, tf, blade) in &self.shots {
            if spares_doodads(&bullet.def, blade) {
                continue;
            }
            let from = tf.translation.truncate();
            let damage = bullet.def.damage.max(1);
            if let Some(blade) = blade {
                strike(Some(shot), damage, Vec2::ZERO, &|shell| {
                    shell.touches(from, blade.half)
                });
                continue;
            }
            strike(Some(shot), damage, bullet.vel, &|shell| {
                along(from, bullet.vel * dt).any(|at| shell.touches(at, Vec2::ZERO))
            });
        }
        let blasts = self.fb.booms.as_deref().map(|b| self.seen.read(b));
        for blast in blasts.into_iter().flatten() {
            strike(None, blast.damage, Vec2::ZERO, &|shell| {
                shell.touches(blast.pos, Vec2::splat(blast.radius))
            });
        }
        let blows = self.fb.doodad_blows.as_deref();
        let blows = blows.map(|blows| self.seen_blows.read(blows));
        for DoodadBlow(at) in blows.into_iter().flatten() {
            let reach = Vec2::splat(DoodadBlow::REACH - margin);
            strike(None, DoodadBlow::DAMAGE, Vec2::ZERO, &|shell| {
                shell.touches(*at, reach)
            });
        }
        struck
    }

    fn strike(&mut self, shells: &[Shell], layer: Layer) -> Vec<(usize, i32, Vec2)> {
        let Some(dt) = enemy_step(&self.fb, &self.time) else {
            return vec![];
        };
        let mut struck = vec![];
        let first = |from: Vec2, way: Vec2, reach: Vec2| {
            along(from, way).find_map(|at| {
                let hit = |shell: &Shell| shell.touches(at, reach);
                shells.iter().position(hit).map(|i| (i, at))
            })
        };
        for (shot, bullet, tf, strike) in &self.shots {
            if layer == Layer::Doodad && spares_doodads(&bullet.def, strike) {
                continue;
            }
            let from = tf.translation.truncate();
            let damage = bullet.def.damage.max(1);
            // The cells of a thing would end the shot at its edge.
            let reach = match layer {
                Layer::Ground | Layer::Doodad => shot_half(&bullet.def),
                Layer::Unit | Layer::Body => Vec2::ZERO,
            };
            if let Some(strike) = strike {
                let all = shells.iter().enumerate();
                let near = all.filter(|(_, shell)| shell.touches(from, strike.half));
                struck.extend(near.map(|(i, _)| (i, damage, from)));
            } else if let Some((i, at)) = first(from, bullet.vel * dt, reach) {
                struck.push((i, damage, at));
                let (sfx, vfx) = (&mut self.fb.sfx, &mut self.fb.vfx);
                end_shot(&mut self.commands, sfx, vfx, shot, bullet, from);
            }
        }
        let is_solid = matches!(layer, Layer::Ground | Layer::Doodad);
        let enemy_shots = self.enemy_shots.iter();
        for (shot, bullet, tf) in enemy_shots.filter(|_| is_solid) {
            if let Some((i, at)) =
                first(tf.translation.truncate(), bullet.vel * dt, ENEMY_SHOT_HALF)
            {
                struck.push((i, 1, at));
                self.commands.entity(shot).try_despawn();
            }
        }
        // `MapController.DamageGround` takes half of the range.
        let share = if layer == Layer::Body { 1.0 } else { 0.5 };
        let blasts = self.fb.booms.as_deref().map(|b| self.seen.read(b));
        for blast in blasts.into_iter().flatten() {
            for (i, shell) in shells.iter().enumerate() {
                let round = shell.round + blast.radius * share;
                if (Shell { round, ..*shell }).touches(blast.pos, Vec2::ZERO) {
                    struck.push((i, blast.damage, blast.pos));
                }
            }
        }
        let blows = self.fb.doodad_blows.as_deref();
        let blows = blows.map(|blows| self.seen_blows.read(blows));
        let blows = blows.into_iter().flatten();
        for DoodadBlow(at) in blows.filter(|_| layer == Layer::Doodad) {
            let reach = Vec2::splat(DoodadBlow::REACH);
            let all = shells.iter().enumerate();
            let near = all.filter(|(_, shell)| shell.touches(*at, reach));
            struck.extend(near.map(|(i, _)| (i, DoodadBlow::DAMAGE, *at)));
        }
        struck
    }
}
