use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookCorpse, MookExtra, MookKind, feet_of, nearest,
    spawn_mook_with_vel, unit_in_reach,
};
use crate::fireballs::{FireKind, throw};
use crate::flame_worm::{CRUSH_DAMAGE, FRAME, dig, enemy_step, strike_all, strike_hero};
use crate::hanging::chance;
use crate::lost_soul::LostSoul;
use crate::parallax::ParallaxCamera;
use crate::player::{EnemyExplosion, PlayerFeedback};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    AHEAD, BEHIND_ACTIVATION_X, BITE_AT, BITE_DAMAGE, BITE_FORCE, BoneWorm, CHIN_REACH,
    CRUSH_REACH, Clip, DEPTH, FAST_TURN, FIRE_RATE, FIRE_SPEED, FLAME_DAMAGE, Fire, GRAVITY,
    HEIGHT, NECK_REACH, RISE_SPEED, RUPTURES, SHAKE, SHAKE_TIME, SIGHT_DEPTH, SIGHT_MARGIN,
    SOUL_FLIGHT, SOUL_SPEED, VOMIT_RATE, VOMIT_TIME, bleed, ease, local,
};

/// `HellBoneWormMiniboss.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn raise_bone_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    roster: Option<Res<crate::coop::CoopRoster>>,
    hero: HeroPlace,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut worms: Query<(Entity, &mut BoneWorm)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut bodies: Query<(&mut MookCorpse, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let sprites = sprites.as_deref();
    let players = roster.as_deref().map_or(1, |r| r.joined_count());
    let heroes = hero.all_feet();
    let middle = |feet: Vec2| feet + Vec2::new(0.0, 9.5);
    for (entity, mut worm) in &mut worms {
        if !worm.coop_scaled {
            worm.coop_scaled = true;
            if players > 1 {
                let scaled = crate::boss_strikes::scale_coop_hp(worm.max_hp, players, 0.33);
                worm.hp = scaled;
                worm.max_hp = scaled;
            }
        }
        if !worm.enabled {
            continue;
        }
        if !worm.is_awake {
            let sight_x = if worm.behind {
                BEHIND_ACTIVATION_X
            } else {
                0.0
            };
            let place = Vec2::new(worm.x + sight_x, worm.top - HEIGHT - SIGHT_DEPTH);
            let is_in_sight = cameras.single().ok().is_none_or(|camera| {
                let away = (place - camera.translation.truncate()).abs();
                away.cmple(view_half(camera) + SIGHT_MARGIN).all()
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
        worm.pain -= dt;
        worm.fire_delay -= dt;
        worm.bite_delay -= dt;
        let mouth = worm.pose()[0];
        let ahead = Vec2::from_angle(mouth.1);

        if worm.y < worm.top && worm.hp > 0 {
            worm.y = (worm.y + RISE_SPEED * dt).min(worm.top);
            if worm.y == worm.top {
                // `AnimatedTextureUltra.Stop`.
                worm.clip_time = f32::INFINITY;
            }
            if worm.y >= worm.top - 64.0 {
                worm.phase += worm.sway_speed * dt;
                worm.turn_to(0.0, dt);
            }
            worm.dig += dt;
            if worm.dig > FRAME {
                worm.dig -= FRAME;
                let at = worm.pose()[0].0 + ahead * AHEAD;
                dig(&mut grid, &mut fb, at);
                strike_all(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites,
                    &mut mooks,
                    &heroes,
                    (CRUSH_DAMAGE, Vec2::new(0.0, 100.0)),
                    |kind, feet| {
                        let reach = Vec2::splat(CRUSH_REACH);
                        unit_in_reach(at, reach, feet, kind.unit_size())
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
        // `RunSpewingSlime`.
        if worm.gore > 0.0 && !worm.is_headless {
            worm.gore -= dt;
            worm.gush += dt;
            if worm.gush >= 0.045 {
                let (rate, from, force) = match worm.hp {
                    0 => (0.03, 8.0, 50.0),
                    _ => (0.045, 16.0, 90.0),
                };
                worm.gush -= rate;
                let at = mouth.0 + ahead * from;
                bleed(&mut fb, at, 12, force, ahead * 210.0);
            }
        }

        if worm.hp <= 0 {
            if worm.death_delay > 0.0 {
                worm.death_delay -= dt;
                if worm.death_delay <= 0.0 {
                    worm.play(Clip::Dead);
                    worm.lose_head(&mut fb);
                }
            } else {
                worm.rot += dt;
                if worm.rot > 0.1 {
                    worm.rot -= 0.066 - chance(time.elapsed_secs()) * 0.045;
                    if worm.ruptured < RUPTURES {
                        worm.ruptured += 1;
                        let at = worm.pose()[worm.ruptured].0;
                        emit_sfx(&mut fb.sfx, Sfx::WormCrack);
                        bleed(&mut fb, at, 24, 120.0, Vec2::ZERO);
                    }
                }
            }
            if worm.hang < 1.0 {
                // It goes limp.
                worm.sway = ease(worm.sway, worm.sway * worm.hang, 16.0 * dt).max(0.0);
            }
            worm.max_turn = ease(worm.max_turn, FAST_TURN * 2.0, 4.0 * dt);
            worm.turn = worm.max_turn;
            let goal = worm.droop();
            worm.turn_to(goal, dt);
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

        worm.swallow_air(dt);
        if worm.spits && worm.frame().is_some_and(|frame| frame >= 6) {
            // `FireProjectile` and `PostFireProjectile`.
            worm.spits = false;
            worm.souls += 1;
            let at = local(mouth, worm.muzzle());
            let vel = ahead * SOUL_SPEED;
            if let Some(sprites) = sprites {
                let kind = MookKind::LostSoul;
                let soul = spawn_mook_with_vel(&mut commands, sprites, at, vel, kind, false, true);
                let flight = LostSoul::spat(kind.health(), vel, SOUL_FLIGHT);
                commands.entity(soul).insert(flight);
            }
            bleed(&mut fb, at, 24, 120.0, ahead * 180.0);
            emit_sfx(&mut fb.sfx, Sfx::WormSpit);
            if worm.souls % 2 == 1 {
                worm.play(Clip::Spit);
                worm.spits = true;
            }
            worm.bite_delay = 1.0;
        }
        let teeth = mouth.0 + ahead * BITE_AT;
        let is_near = |kind: MookKind, feet: Vec2, reach: f32| {
            let middle = feet + Vec2::new(0.0, kind.unit_size().y * 0.5);
            kind != MookKind::LostSoul && middle.distance(teeth) <= reach
        };
        if worm.bites && worm.frame().is_some_and(|frame| frame >= 6) {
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
        if worm.mood < 0.0 {
            let goal = worm.droop();
            worm.turn_to(goal, dt);
        } else if let Some(hero) = nearest(heroes.iter().copied(), mouth.0) {
            worm.hunt(mouth.0, hero, dt);
        }

        // `CheckForUnitToBite`.
        if !worm.bites && worm.bite_delay <= 0.0 && worm.meal.is_none() {
            let heroes = heroes.iter().map(|&feet| (MookKind::Regular, feet));
            let mooks = mooks.iter().map(|(_, _, ex, tf)| {
                let feet = feet_of(tf, ex.kind.frame_dims().2);
                (ex.kind, feet)
            });
            let bodies = bodies.iter().map(|(body, tf)| (body.kind, body.feet(tf)));
            let mut units = heroes.chain(mooks).chain(bodies);
            if units.any(|(kind, feet)| is_near(kind, feet, 30.0)) {
                worm.bite_delay = 2.0;
                worm.bites = true;
                worm.play(Clip::Bite);
            }
        }

        // `RunVomitting`.
        if let Some(Fire::Sprays(left, next)) = &mut worm.fire {
            if *left == VOMIT_TIME {
                emit_sfx(&mut fb.sfx, Sfx::WormVomitRoar);
            }
            *left -= dt;
            *next += dt;
            let is_over = *left <= 0.0;
            let mut shoots = false;
            if *next >= VOMIT_RATE {
                shoots = true;
                *next = (*next - VOMIT_RATE).min(VOMIT_RATE);
            }
            if shoots {
                let at = local(mouth, worm.muzzle());
                throw(
                    &mut commands,
                    sprites,
                    FireKind::Worm,
                    at,
                    ahead * FIRE_SPEED,
                );
                bleed(&mut fb, at, 24, 120.0, ahead * FIRE_SPEED * 0.7);
                emit_sfx(&mut fb.sfx, Sfx::WormVomit);
                let chin = local(mouth, worm.chin());
                for &feet in &heroes {
                    if middle(feet).distance(chin) <= CHIN_REACH {
                        strike_hero(&mut enemy_booms, feet, FLAME_DAMAGE);
                    }
                }
            }
            if is_over {
                worm.fire = None;
                worm.pause = FIRE_RATE;
                worm.play(Clip::Rest);
            }
        } else if worm.fire.is_none() {
            worm.max_turn = ease(worm.max_turn, FAST_TURN, 4.0 * dt);
        }

        // `ThroatBulgeWormBalls`.
        worm.flame += dt;
        let flames = worm.flame >= 0.033;
        if flames {
            worm.flame -= 0.033;
        }
        for (part, &(at, _)) in worm.pose().iter().enumerate() {
            let swelling = worm.swelling(part);
            let (heat, burning) = &mut worm.heat[part];
            *burning = if swelling > 0.7 { 0.3 } else { *burning - dt };
            let step = if *burning > 0.0 { 4.0 } else { -4.0 };
            *heat = (*heat + step * dt).clamp(0.0, 1.0);
            if flames && swelling > 0.3 {
                for flame in 0..4 {
                    let seed = time.elapsed_secs() + (part * 4 + flame) as f32;
                    let spread = Vec2::new(chance(seed), chance(seed + 0.5)) * 2.0 - 1.0;
                    let pos = at + spread * Vec2::new(8.0, 4.0);
                    emit_vfx(&mut fb.vfx, VfxEvent::ThroatFlame { pos });
                }
            }
            for &feet in heroes.iter().filter(|_| flames && swelling > 0.6) {
                if (middle(feet) - at).abs().cmple(NECK_REACH).all() {
                    strike_hero(&mut enemy_booms, feet, FLAME_DAMAGE);
                }
            }
        }
    }
}
