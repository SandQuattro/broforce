use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookCorpse, MookExtra, MookKind, feet_of, nearest,
    spawn_mook_with_vel, unit_in_reach,
};
use crate::face_hugger::Leap;
use crate::flame_worm::{CRUSH_DAMAGE, FRAME, enemy_step, strike_all};
use crate::hanging::chance;
use crate::parallax::ParallaxCamera;
use crate::player::{EnemyExplosion, PlayerFeedback};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;

use super::{
    BITE_AT, BITE_DAMAGE, BITE_FORCE, BroodWorm, CRUSH_REACH, Clip, DEPTH, DIG_AHEAD, GRAVITY,
    NECK_RUPTURES, RISE_SPEED, SHAKE, SHAKE_TIME, WORM_BALLS, bleed_slime, dig_brood, ease,
    is_alien_kind, local,
};

/// `AlienWormFacehuggerLauncher.Update` & `AlienMinibossSandWorm.RunWormActivated`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_brood_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut worms: Query<(Entity, &mut BroodWorm)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut bodies: Query<(&mut MookCorpse, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let elapsed = time.elapsed_secs();
    let sprites = sprites.as_deref();
    let heroes = hero.all_feet();

    for (entity, mut worm) in &mut worms {
        if !worm.enabled {
            continue;
        }
        if !worm.is_awake {
            let place = worm.activation_point();
            let off = worm.screen_offset();
            let is_in_sight = cameras.single().ok().is_none_or(|cam| {
                let away = (place - cam.translation.truncate()).abs();
                let limit = (view_half(cam) + Vec2::splat(off)).max(Vec2::ZERO);
                away.cmple(limit).all()
            });
            if is_in_sight {
                worm.delay -= dt;
            }
            if worm.delay > 0.0 {
                continue;
            }
            worm.activate(&mut fb.sfx);
        }

        worm.clip_time += dt;
        worm.pain = (worm.pain - dt).max(0.0);
        worm.fire_delay -= dt;
        worm.bite_delay -= dt;
        if worm.hp > 0 && worm.blind_time > 0.0 {
            worm.blind_time = (worm.blind_time - dt).max(0.0);
        }

        let mouth = worm.pose()[0];
        let ahead = Vec2::from_angle(mouth.1);

        if worm.y < worm.top && worm.hp > 0 {
            worm.y = (worm.y + RISE_SPEED * dt).min(worm.top);
            if worm.y == worm.top {
                worm.play(Clip::Idle);
            }
            if worm.y >= worm.top - 64.0 {
                worm.phase += worm.sway_speed * dt;
                worm.turn_to(0.0, dt, elapsed);
            }
            worm.dig += dt;
            if worm.dig > FRAME {
                worm.dig -= FRAME;
                let at = worm.pose()[0].0 + ahead * DIG_AHEAD;
                dig_brood(&mut grid, &mut fb, at);
                strike_all(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites,
                    &mut mooks,
                    &heroes,
                    (CRUSH_DAMAGE, Vec2::new(0.0, 100.0)),
                    |kind, feet| {
                        unit_in_reach(at, Vec2::splat(CRUSH_REACH), feet, kind.unit_size())
                    },
                );
            }
            worm.shake += dt;
            if worm.shake > SHAKE_TIME {
                worm.shake -= SHAKE_TIME;
                if let Some(shake) = fb.shake.as_deref_mut() {
                    shake.trauma = shake.trauma.max(SHAKE);
                }
            }
            continue;
        }

        worm.wiggle(dt);

        if worm.gore > 0.0 && worm.y > -50.0 && !worm.is_headless {
            worm.gore -= dt;
            worm.gush += dt;
            if worm.gush >= 0.045 {
                worm.gush -= 0.045;
                let at = mouth.0 + ahead * 16.0;
                bleed_slime(&mut fb, at, 12, 90.0, ahead * 210.0);
            }
        }

        if worm.hp <= 0 {
            if worm.death_delay > 0.0 {
                worm.death_delay -= dt;
                if worm.death_delay <= 0.0 && !worm.is_headless {
                    worm.play(Clip::Dead);
                }
            } else {
                worm.rot += dt;
                if worm.rot > 0.1 {
                    worm.rot -= 0.066 - chance(elapsed) * 0.045;
                    if worm.ruptured < NECK_RUPTURES.min(WORM_BALLS) {
                        worm.ruptured += 1;
                        let at = worm.pose()[worm.ruptured].0;
                        emit_sfx(&mut fb.sfx, Sfx::WormCrack);
                        bleed_slime(&mut fb, at, 24, 120.0, Vec2::ZERO);
                    }
                }
            }
            if worm.hang < 1.0 {
                worm.sway = ease(worm.sway, worm.sway * worm.hang, 16.0 * dt).max(0.0);
            }
            let goal = worm.droop();
            worm.turn_to(goal, dt, elapsed);
            worm.hang -= dt;
            if worm.hang <= 0.0 {
                worm.fall -= GRAVITY * dt;
                worm.y += worm.fall * dt;
            }
            if worm.y < DEPTH - 64.0 {
                commands.entity(entity).try_despawn();
            }
            continue;
        }

        if worm.meal.is_none() {
            worm.advance_bulge(dt);
            if worm.spits && worm.frame().is_some_and(|f| f >= 6) {
                worm.spits = false;
                worm.spits_count += 1;
                let at = local(mouth, worm.muzzle_offset());
                let rand_x = 0.85 + chance(elapsed + worm.x + worm.spits_count as f32) * 0.3;
                let vel = Vec2::new(
                    ahead.x * worm.current_fire_speed * rand_x,
                    ahead.y * worm.current_fire_speed,
                );
                if let Some(sprites) = sprites {
                    let hugger = spawn_mook_with_vel(
                        &mut commands,
                        sprites,
                        at,
                        vel,
                        MookKind::AlienFaceHugger,
                        false,
                        false,
                    );
                    commands.entity(hugger).insert(Leap::launched());
                    if worm.blind_time > 0.0 {
                        commands
                            .entity(hugger)
                            .entry::<MookExtra>()
                            .and_modify(|mut ex| ex.blind = ex.blind.max(5.0));
                    }
                }
                bleed_slime(
                    &mut fb,
                    at,
                    24,
                    120.0,
                    ahead * worm.current_fire_speed * 0.7,
                );
                emit_sfx(&mut fb.sfx, Sfx::WormSpit);
            }

            let teeth = mouth.0 + ahead * BITE_AT;
            let is_near = |kind: MookKind, feet: Vec2, reach: f32| {
                let mid = feet + Vec2::new(0.0, kind.unit_size().y * 0.5);
                !is_alien_kind(kind) && mid.distance(teeth) <= reach
            };
            if worm.bites && worm.frame().is_some_and(|f| f >= 6) {
                worm.bites = false;
                let blow = (BITE_DAMAGE, ahead * BITE_FORCE);
                strike_all(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites,
                    &mut mooks,
                    &heroes,
                    blow,
                    |kind, feet| is_near(kind, feet, 20.0),
                );
                for (mut body, tf) in &mut bodies {
                    if is_near(body.kind, body.feet(tf), 20.0) {
                        body.hp -= BITE_DAMAGE;
                        body.blow = blow.1;
                    }
                }
            }
            if !worm.bites && worm.bite_delay <= 0.0 {
                let hero_units = heroes.iter().map(|&feet| (MookKind::Regular, feet));
                let mook_units = mooks
                    .iter()
                    .map(|(_, _, ex, tf)| (ex.kind, feet_of(tf, ex.kind.frame_dims().2)));
                let body_units = bodies.iter().map(|(body, tf)| (body.kind, body.feet(tf)));
                if hero_units
                    .chain(mook_units)
                    .chain(body_units)
                    .any(|(kind, feet)| is_near(kind, feet, 30.0))
                {
                    worm.bite_delay = 2.0;
                    worm.bites = true;
                    worm.play(Clip::Bite);
                }
            }
        }

        if worm.mood < 0.0 {
            let goal = worm.droop();
            worm.turn_to(goal, dt, elapsed);
        } else if let Some(hero_feet) = nearest(heroes.iter().copied(), mouth.0) {
            worm.hunt(mouth.0, hero_feet, dt, elapsed);
        }
    }
}
