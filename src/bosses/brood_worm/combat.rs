use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use crate::doodads::BlindPulse;
use crate::flame_worm::enemy_step;
use crate::player::{Bullet, Explosion, Grenade, PlayerFeedback, StrikeBox, end_shot, units_of};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{Blow, BroodWorm, Clip, Meal, SWALLOW_REACH, local};

/// Bullet / explosion / melee / grenade-swallow / flashbang handling for Brood Worms.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn strike_brood_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut seen_booms: Local<MessageCursor<Explosion>>,
    mut seen_blinds: Local<MessageCursor<BlindPulse>>,
    blinds: Option<Res<Messages<BlindPulse>>>,
    mut worms: Query<(Entity, &mut BroodWorm)>,
    shots: Query<(Entity, &Bullet, &Transform, Option<&StrikeBox>)>,
    grenades: Query<(Entity, &Grenade, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let blasts: Vec<Explosion> = fb
        .booms
        .as_deref()
        .map_or(vec![], |b| seen_booms.read(b).copied().collect());
    let blind_pulses: Vec<BlindPulse> = blinds
        .as_deref()
        .map_or(vec![], |b| seen_blinds.read(b).copied().collect());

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

        for pulse in &blind_pulses {
            if worm.touch(&pose, pulse.pos, pulse.reach).is_some() {
                worm.blind(5.0);
            }
        }

        for (entity, shot, tf, strike) in &shots {
            let at = tf.translation.truncate();
            let is_satchel = shot.def.class.starts_with("SachelPack");
            if is_satchel && can_eat && is_eaten(tf) {
                meal = Some((
                    entity,
                    Meal {
                        class: shot.def.class,
                        damage: shot.def.damage,
                        range: shot.def.explode_range,
                        life: shot.life,
                    },
                ));
                continue;
            }
            let reach = strike.map_or(0.0, |s| s.half.min_element());
            let Some(is_head) = worm.touch(&pose, at, reach) else {
                continue;
            };
            blow.get_or_insert(Blow {
                at,
                damage: shot.def.damage.max(1),
                force: strike.map_or(shot.vel, |s| s.force),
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

        for (entity, grenade, tf) in &grenades {
            if grenade.def.class != "GrenadeAirstrike" && can_eat && is_eaten(tf) {
                meal = Some((
                    entity,
                    Meal {
                        class: grenade.def.class,
                        damage: grenade.def.damage,
                        range: grenade.def.range,
                        life: grenade.life,
                    },
                ));
            }
        }

        if let Some((entity, food)) = meal {
            commands.entity(entity).try_despawn();
            worm.meal = Some(food);
            worm.play(Clip::Swallow);
            worm.swells = false;
            worm.spits = false;
            worm.bites = false;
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

        let at = pose[0].0;
        worm.play(Clip::Idle);
        let damage = match meal.class {
            "FlashBang" => {
                worm.stun(&mut fb, 2.0);
                worm.blind(5.0);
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
        worm.take(
            &mut fb,
            Blow {
                at,
                damage,
                force: Vec2::ZERO,
                is_head: false,
            },
        );
        if was_alive && worm.hp == 0 {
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
