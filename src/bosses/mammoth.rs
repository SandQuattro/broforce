//! `Mook_Tank_Mammoth`: a tank with rockets and a minigun.

use bevy::prelude::*;

use super::{
    BossFightRes, BossIo, GRAVITY, InteractiveSprites, fill_boss_bar, ground_top_at,
    spawn_named_boss_bar,
};
use crate::audio::{Sfx, emit_sfx};
use crate::boss_strikes::Bulk;
use crate::doodads::{EnemyBullet, HeroPlace, Z_ENEMY_BULLET, nearest};
use crate::enemies::{BossHpBarFill, BossHpBarRoot, EnemyRocket};
use crate::parallax::ParallaxCamera;
use crate::player::{Bullet, Explosion, Player, StrikeBox, end_shot};
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::vfx::{VfxEvent, emit_vfx};

/// `128×64` armored boss tank with dual rocket salvos and heavy minigun sweeps!
#[derive(Component, Debug, Clone)]
pub struct MammothTankBoss {
    pub hp: i32,
    pub max_hp: i32,
    pub dead: bool,
    pub alerted: bool,
    pub vel: Vec2,
    pub facing: f32,
    pub fire_timer: f32,
    pub salvo_left: u8,
    pub salvo_tick: f32,
    pub use_rockets: bool,
    pub hp_bar_spawned: bool,
    pub death_blasts: u8,
    pub death_timer: f32,
    pub damage_cooldown: f32,
    pub coop_scaled: bool,
}

pub(super) fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    pos: Vec2,
    z: f32,
) {
    let gy = ground_top_at(grid, pos);
    commands.spawn((
        Sprite {
            image: sprites.mammoth_tank.clone(),
            rect: Some(Rect::new(0.0, 0.0, 128.0, 64.0)),
            custom_size: Some(Vec2::new(128.0, 64.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, gy + 31.0, z),
        MammothTankBoss {
            // `Mook_Tank_Mammoth` (`TankBig`) prefab `health = 350`.
            hp: 350,
            max_hp: 350,
            dead: false,
            alerted: false,
            vel: Vec2::ZERO,
            facing: -1.0,
            fire_timer: 1.0,
            salvo_left: 0,
            salvo_tick: 0.0,
            use_rockets: true,
            hp_bar_spawned: false,
            death_blasts: 15,
            death_timer: 0.0,
            damage_cooldown: 0.0,
            coop_scaled: false,
        },
    ));
}

/// Its fight, its health bar, and the end of the level.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_mammoth_tank(
    mut commands: Commands,
    time: Res<Time>,
    mut res: BossFightRes,
    mut io: BossIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    hero: HeroPlace,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform),
        (
            Without<StrikeBox>,
            Without<MammothTankBoss>,
            Without<BossHpBarFill>,
        ),
    >,
    mut mammoths: Query<
        (Entity, &mut MammothTankBoss, &mut Transform, &mut Sprite),
        (Without<BossHpBarFill>, Without<Player>),
    >,
    mut bar_fill: Query<(&BossHpBarFill, &mut Sprite, &mut Transform), Without<Player>>,
    bar_root: Query<Entity, With<BossHpBarRoot>>,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let players = res.roster.as_deref().map_or(1, |r| r.joined_count());
    for (_, mut m, _, _) in &mut mammoths {
        m.damage_cooldown = (m.damage_cooldown - dt).max(0.0);
        if !m.coop_scaled {
            m.coop_scaled = true;
            if players > 1 {
                let scaled = crate::boss_strikes::scale_coop_hp(m.max_hp, players, 0.33);
                m.hp = scaled;
                m.max_hp = scaled;
            }
        }
    }
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();
    let heroes = hero.all_feet();

    for (be, mut b, btf) in &mut bullets {
        let bp = btf.translation.truncate();
        let hit = mammoths.iter_mut().find(|(_, m, mtf, _)| m.is_hit(mtf, bp));
        if let Some((_, mut m, ..)) = hit {
            m.hurt(b.def.damage.max(1));
            emit_vfx(&mut io.vfx, VfxEvent::BarrelSparks { pos: bp });
            b.pierce_left -= 1;
            if b.pierce_left <= 0 {
                end_shot(&mut commands, &mut io.sfx, &mut io.vfx, be, &b, bp);
            }
        }
    }

    for blast in &blasts {
        for (_, mut m, mtf, _) in &mut mammoths {
            if !m.dead && mtf.translation.truncate().distance(blast.pos) <= blast.radius + 54.0 {
                m.hurt(blast.damage);
                m.hp = m.hp.max(0);
            }
        }
    }

    let mut active_boss_ratio: Option<f32> = None;

    for (me, mut m, mut mtf, mut msp) in &mut mammoths {
        let mut feet = mtf.translation.truncate() - Vec2::new(0.0, 31.0);
        let hero_feet = nearest(heroes.iter().copied(), feet);
        if !m.hp_bar_spawned
            && let Some(hf) = hero_feet
            && (hf.x - feet.x).abs() <= 260.0
            && let Ok(cam) = cam_q.single()
        {
            m.alerted = true;
            m.hp_bar_spawned = true;
            spawn_named_boss_bar(&mut commands, cam, res.hud.as_deref(), "MAMMOTH TANK");
        }
        if m.hp <= 0 && !m.dead {
            m.dead = true;
            m.death_timer = 0.0;
        }
        if m.dead {
            if let Some(end) = res.extraction.as_deref_mut() {
                end.finish_miniboss(mtf.translation.truncate());
            }
            m.death_timer -= dt;
            if m.death_timer <= 0.0 {
                m.death_timer = 0.2;
                if m.death_blasts > 0 {
                    m.death_blasts -= 1;
                    let off = Vec2::new(
                        ((m.death_blasts as f32 * 37.0).sin()) * 42.0,
                        16.0 + ((m.death_blasts as f32 * 19.0).cos()) * 20.0,
                    );
                    let pos = feet + off;
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 48.0 });
                } else {
                    commands.entity(me).try_despawn();
                    for r in &bar_root {
                        commands.entity(r).try_despawn();
                    }
                    continue;
                }
            }
        } else if m.alerted
            && let Some(hf) = hero_feet
        {
            let dx = hf.x - feet.x;
            if dx.abs() > 16.0 {
                m.facing = dx.signum();
            }
            m.vel.x = if dx.abs() > 115.0 {
                m.facing * 32.0
            } else {
                0.0
            };
            m.vel.y = (m.vel.y - GRAVITY * dt).max(-380.0);
            let (moved, _, hit_y) =
                move_and_collide(&io.grid, feet, Vec2::new(50.0, 26.0), m.vel * dt);
            if hit_y {
                m.vel.y = 0.0;
            }
            feet = moved;
            mtf.translation.x = feet.x;
            mtf.translation.y = feet.y + 31.0;
            msp.flip_x = m.facing > 0.0;

            m.fire_timer -= dt;
            if m.salvo_left > 0 {
                m.salvo_tick -= dt;
                if m.salvo_tick <= 0.0 {
                    m.salvo_left -= 1;
                    m.salvo_tick = if m.use_rockets { 0.24 } else { 0.09 };
                    let muzzle = feet + Vec2::new(m.facing * 52.0, 34.0);
                    if m.use_rockets {
                        let rimg = res
                            .doodad_sprites
                            .as_deref()
                            .map(|s| s.enemy_rocket.clone())
                            .unwrap_or_default();
                        EnemyRocket::new(
                            Vec2::new(m.facing * 155.0, (m.salvo_left as f32 - 1.0) * 14.0),
                            2.5,
                        )
                        .launch(
                            &mut commands,
                            rimg,
                            muzzle.extend(Z_ENEMY_BULLET + 0.1),
                        );
                        emit_sfx(&mut io.sfx, Sfx::Rocket);
                    } else {
                        let bimg = res
                            .doodad_sprites
                            .as_deref()
                            .map(|s| s.bullet.clone())
                            .unwrap_or_default();
                        commands.spawn((
                            EnemyBullet {
                                vel: Vec2::new(
                                    m.facing * 320.0,
                                    (m.salvo_left as f32 - 2.5) * 16.0,
                                ),
                                life: 1.4,
                            },
                            Sprite {
                                image: bimg,
                                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                custom_size: Some(Vec2::splat(13.0)),
                                color: Color::srgb(1.0, 0.65, 0.20),
                                ..default()
                            },
                            Transform::from_xyz(muzzle.x, muzzle.y - 6.0, Z_ENEMY_BULLET),
                        ));
                        emit_sfx(&mut io.sfx, Sfx::Rifle);
                    }
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: muzzle,
                            facing: m.facing,
                        },
                    );
                }
            } else if m.fire_timer <= 0.0 {
                m.use_rockets = !m.use_rockets;
                m.salvo_left = if m.use_rockets { 3 } else { 6 };
                m.salvo_tick = 0.0;
                m.fire_timer = 1.65;
            }
        }
        if m.hp_bar_spawned {
            active_boss_ratio = Some((m.hp as f32 / m.max_hp.max(1) as f32).clamp(0.0, 1.0));
        }
    }

    if let Some(ratio) = active_boss_ratio {
        fill_boss_bar(&mut bar_fill, ratio);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{flat_grid, test_player};
    use super::*;
    use crate::extraction::{ExtractionState, update_extraction};
    use std::time::Duration;

    /// `MinibossEndCheck`: 15 blasts within three seconds, then the end.
    #[test]
    fn the_tank_blows_up_and_ends_the_level() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.init_resource::<ExtractionState>();
        app.init_resource::<crate::flow::MissionFail>();
        let grid = flat_grid();
        let sprites = InteractiveSprites::default();
        spawn(
            &mut app.world_mut().commands(),
            &sprites,
            &grid,
            Vec2::new(160.0, 48.0),
            0.0,
        );
        app.insert_resource(grid);
        app.world_mut().spawn(test_player(Vec2::new(40.0, 40.0)));
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_mammoth_tank,
                update_extraction,
            )
                .chain(),
        );
        app.update();
        let world = app.world_mut();
        let mut tanks = world.query::<&mut MammothTankBoss>();
        tanks.single_mut(world).unwrap().hp = 0;
        let mut blasts = 0;
        let mut frames = 0;
        while !app.world().resource::<ExtractionState>().is_over() && frames < 600 {
            app.update();
            frames += 1;
            let mut effects = app.world_mut().resource_mut::<Messages<VfxEvent>>();
            blasts += effects
                .drain()
                .filter(|effect| matches!(effect, VfxEvent::Explosion { .. }))
                .count();
        }
        assert_eq!(blasts, 15);
        assert!((180..=192).contains(&frames), "{frames}");
    }
}
