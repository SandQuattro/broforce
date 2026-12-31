use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use crate::doodads::feet_of;
use crate::flame_worm::enemy_step;
use crate::player::{
    Bullet, Explosion, Grenade, Player, PlayerFeedback, SPRITE_OFFSET_Y, StrikeBox, TERRAIN_HALF,
    end_shot, units_of,
};
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{Blow, BoneWorm, Clip, Meal, PIECE_HALF, SWALLOW_REACH, local};

/// The blows at the worms, one in a frame, and the grenades in their throats.
#[allow(clippy::type_complexity)]
pub fn strike_bone_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut seen: Local<MessageCursor<Explosion>>,
    mut worms: Query<(Entity, &mut BoneWorm)>,
    shots: Query<(Entity, &Bullet, &Transform, Option<&StrikeBox>)>,
    grenades: Query<(Entity, &Grenade, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let booms = fb.booms.as_deref();
    let blasts: Vec<Explosion> = booms.map_or(vec![], |b| seen.read(b).copied().collect());
    for (target, mut worm) in &mut worms {
        if !worm.is_awake {
            continue;
        }
        let pose = worm.pose();
        let throat = local(pose[0], worm.throat_offset());
        let is_eaten = |tf: &Transform| tf.translation.truncate().distance(throat) < SWALLOW_REACH;
        let can_eat = worm.meal.is_none() && worm.hp > 0;
        let mut meal = None;
        let mut blow = None;
        for (entity, shot, tf, strike) in &shots {
            let at = tf.translation.truncate();
            let is_satchel = shot.def.class.starts_with("SachelPack");
            if is_satchel && can_eat && is_eaten(tf) {
                let food = Meal {
                    class: shot.def.class,
                    damage: shot.def.damage,
                    range: shot.def.explode_range,
                    life: shot.life,
                };
                meal = Some((entity, food));
                continue;
            }
            let reach = strike.map_or(0.0, |strike| strike.half.min_element());
            let Some(is_head) = worm.touch(&pose, at, reach) else {
                continue;
            };
            blow.get_or_insert(Blow {
                at,
                damage: shot.def.damage.max(1),
                force: strike.map_or(shot.vel, |strike| strike.force),
                is_head,
            });
            if let Some(strike) = strike {
                if let Some(strikes) = fb.strikes.as_deref_mut() {
                    strikes.hits.push(strike.hit(target, at, worm.hp));
                }
            } else {
                let (sfx, vfx) = (&mut fb.sfx, &mut fb.vfx);
                end_shot(&mut commands, sfx, vfx, entity, shot, at);
            }
        }
        for blast in &blasts {
            if let Some(is_head) = worm.touch(&pose, blast.pos, blast.radius) {
                blow.get_or_insert(Blow {
                    at: blast.pos,
                    damage: blast.damage,
                    force: Vec2::ZERO,
                    is_head,
                });
            }
        }
        if let Some(blow) = blow {
            worm.take(&mut fb, blow);
        }

        // `GrenadeSwallowTrigger`. The strike that a beacon calls does not care.
        for (entity, grenade, tf) in &grenades {
            if grenade.def.class != "GrenadeAirstrike" && can_eat && is_eaten(tf) {
                let food = Meal {
                    class: grenade.def.class,
                    damage: grenade.def.damage,
                    range: grenade.def.range,
                    life: grenade.life,
                };
                meal = Some((entity, food));
            }
        }
        if let Some((entity, food)) = meal {
            commands.entity(entity).try_despawn();
            worm.meal = Some(food);
            worm.play(Clip::Swallow);
            (worm.swells, worm.spits, worm.bites) = (false, false, false);
        }
        let Some(meal) = &mut worm.meal else {
            continue;
        };
        meal.life -= dt;
        if meal.life > 0.0 {
            continue;
        }
        let Some(meal) = worm.meal.take() else {
            continue;
        };
        // `ExplodeWithinHead`.
        let at = local(pose[0], worm.gullet());
        worm.play(Clip::Rest);
        let damage = match meal.class {
            "FlashBang" => {
                worm.stun(&mut fb, 2.0);
                emit_vfx(&mut fb.vfx, VfxEvent::FlashBangPuff { pos: at });
                continue;
            }
            "SachelPack" => {
                worm.stun(&mut fb, 0.5);
                meal.damage * 3
            }
            "GrenadePrimaryFire" => {
                worm.stun(&mut fb, 0.3);
                meal.damage * 3
            }
            _ => worm.hp,
        };
        let was_alive = worm.hp > 0;
        let blow = Blow {
            at,
            damage,
            force: Vec2::ZERO,
            is_head: false,
        };
        worm.take(&mut fb, blow);
        if was_alive && worm.hp == 0 {
            worm.lose_head(&mut fb);
            worm.is_headless = true;
            worm.death_delay = 0.0;
        }
        if let Some(booms) = fb.booms.as_deref_mut() {
            booms.write(Explosion {
                pos: at,
                radius: meal.range,
                damage: meal.damage,
                units: units_of(meal.class, meal.range, 0.0),
                ..default()
            });
        }
    }
}

/// The neck is a wall for the hero.
pub fn bar_the_way(
    grid: Res<TerrainGrid>,
    worms: Query<&BoneWorm>,
    mut heroes: Query<(&mut Transform, &mut Player)>,
) {
    for (mut tf, mut player) in &mut heroes {
        let feet = feet_of(&tf, SPRITE_OFFSET_Y);
        let middle = feet + Vec2::new(0.0, TERRAIN_HALF.y);
        for worm in worms
            .iter()
            .filter(|worm| worm.enabled && worm.is_awake && worm.hp > 0)
        {
            for (at, _) in &worm.pose()[1..] {
                let way = middle - at;
                let depth = PIECE_HALF.y + TERRAIN_HALF.x - way.x.abs();
                if depth <= 0.0 || way.y.abs() > PIECE_HALF.x + TERRAIN_HALF.y {
                    continue;
                }
                let side = way.x.signum();
                let step = Vec2::new(side * depth, 0.0);
                let (to, _, _) = move_and_collide(&grid, feet, TERRAIN_HALF, step);
                tf.translation.x = to.x;
                if player.vel.x * side < 0.0 {
                    player.vel.x = 0.0;
                }
                break;
            }
        }
    }
}
