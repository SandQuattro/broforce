//! Terrorcopter (`Mookopter`) miniboss AI, attacks, boss HP bar, bombs,
//! and vehicle-wreck damage handling (`update_vehicles_and_bosses`).

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::audio::{Sfx, emit_sfx};
use crate::boss_strikes::Bulk;
use crate::doodads::{DoodadSprites, EnemyBullet, Z_ENEMY_BULLET};
use crate::parallax::ParallaxCamera;
use crate::player::{
    Bullet, EnemyExplosion, Explosion, GRENADE_FORCE, GRENADE_LIFT, Player, PlayerIntro,
    PlayerLife, SPRITE_OFFSET_Y, StrikeBox, end_shot,
};
use crate::terrain::move_and_collide;
use crate::vehicles::trucks::MookTruck;
use crate::vehicles::{WRECK_FIRE, wreck_at};
use crate::vfx::{VfxEvent, emit_vfx};

use super::*;

impl Terrorcopter {
    /// Packs `dead` and facing sign into 1 byte for `ActorSnapshot::extra`.
    pub fn net_pack_state(&self) -> u8 {
        u8::from(self.dead) | (u8::from(self.facing < 0.0) << 1)
    }

    /// Applies Host-replicated `dead` and `facing` flags on a remote Client.
    pub fn net_apply_state(&mut self, extra: u8) {
        self.dead = (extra & 1) != 0;
        self.facing = if (extra & 2) != 0 { -1.0 } else { 1.0 };
    }
}

/// Pure visual rotor/wreck synchronization for `Terrorcopter` on remote Clients
/// (rotors spin while alive, flip with facing, and hide + show wreck frame on death).
#[allow(clippy::type_complexity)]
pub fn sync_terrorcopter_visuals(
    time: Res<Time>,
    mut kopters: Query<
        (&mut Terrorcopter, &mut Sprite),
        (
            Without<TerrorcopterMainRotor>,
            Without<TerrorcopterTailRotor>,
        ),
    >,
    mut main_rotors: Query<
        (&ChildOf, &mut Sprite, &mut Visibility),
        (
            With<TerrorcopterMainRotor>,
            Without<Terrorcopter>,
            Without<TerrorcopterTailRotor>,
        ),
    >,
    mut tail_rotors: Query<
        (&ChildOf, &mut Transform, &mut Visibility),
        (
            With<TerrorcopterTailRotor>,
            Without<Terrorcopter>,
            Without<TerrorcopterMainRotor>,
        ),
    >,
) {
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (mut boss, mut sp) in &mut kopters {
        boss.rotor_time += dt;
        if boss.dead {
            sp.rect = Some(Rect::new(9.0 * 80.0, 0.0, 10.0 * 80.0, 64.0));
        } else {
            sp.flip_x = boss.facing > 0.0;
        }
    }
    for (parent, mut rsp, mut vis) in &mut main_rotors {
        let Ok((boss, _)) = kopters.get(parent.0) else {
            continue;
        };
        if boss.dead {
            *vis = Visibility::Hidden;
        } else {
            *vis = Visibility::Inherited;
            let rframe = ((boss.rotor_time / 0.02) as usize) % 4;
            rsp.rect = Some(Rect::new(
                rframe as f32 * 96.0,
                0.0,
                (rframe + 1) as f32 * 96.0,
                16.0,
            ));
        }
    }
    for (parent, mut ttf, mut vis) in &mut tail_rotors {
        let Ok((boss, _)) = kopters.get(parent.0) else {
            continue;
        };
        if boss.dead {
            *vis = Visibility::Hidden;
        } else {
            *vis = Visibility::Inherited;
            ttf.rotate_z(3000.0_f32.to_radians() * dt);
            ttf.translation.x = if boss.facing < 0.0 { 34.0 } else { -34.0 };
        }
    }
}

/// Shots at `MookTruck`s, and the `Terrorcopter` (`Mookopter`) boss AI/weapons/death
/// sequence, top-of-screen boss HP bar, and falling `EnemyBomb` projectiles.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_vehicles_and_bosses(
    mut commands: Commands,
    time: Res<Time>,
    clock: BossClock,
    mut io: BossIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut player_q: Query<
        (&Transform, Option<&PlayerIntro>, Option<&mut PlayerLife>),
        (
            With<Player>,
            Without<MookTruck>,
            Without<Terrorcopter>,
            Without<EnemyBomb>,
            Without<TerrorcopterTailRotor>,
            Without<BossHpBarFill>,
        ),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform),
        (
            Without<StrikeBox>,
            Without<MookTruck>,
            Without<Terrorcopter>,
            Without<EnemyBomb>,
            Without<TerrorcopterTailRotor>,
            Without<BossHpBarFill>,
        ),
    >,
    mut trucks: Query<
        (&mut MookTruck, &Transform),
        (
            Without<Terrorcopter>,
            Without<EnemyBomb>,
            Without<TerrorcopterMainRotor>,
            Without<TerrorcopterTailRotor>,
            Without<BossHpBarFill>,
        ),
    >,
    mut bosses: Query<
        (&mut Terrorcopter, &mut Transform, &mut Sprite),
        (
            Without<MookTruck>,
            Without<EnemyBomb>,
            Without<TerrorcopterMainRotor>,
            Without<TerrorcopterTailRotor>,
            Without<BossHpBarFill>,
        ),
    >,
    mut rotors: ParamSet<(
        Query<
            (&mut Sprite, &mut Visibility),
            (
                With<TerrorcopterMainRotor>,
                Without<MookTruck>,
                Without<Terrorcopter>,
            ),
        >,
        Query<
            (&mut Transform, &mut Visibility),
            (
                With<TerrorcopterTailRotor>,
                Without<MookTruck>,
                Without<Terrorcopter>,
                Without<EnemyBomb>,
            ),
        >,
        Query<
            (&BossHpBarFill, &mut Sprite, &mut Transform),
            (
                Without<MookTruck>,
                Without<Terrorcopter>,
                Without<EnemyBomb>,
            ),
        >,
        Query<Entity, With<BossHpBarRoot>>,
    )>,
    mut bombs: Query<
        (Entity, &mut EnemyBomb, &mut Transform),
        (
            Without<MookTruck>,
            Without<Terrorcopter>,
            Without<TerrorcopterTailRotor>,
            Without<BossHpBarFill>,
        ),
    >,
) {
    if clock.cutscene.is_some_and(|c| c.active) || clock.fail.is_some_and(|f| f.active) {
        return;
    }
    let slow = if clock.time_slow.is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334) * slow;
    let players = clock.roster.as_deref().map_or(1, |r| r.joined_count());
    for (mut boss, _, _) in &mut bosses {
        boss.damage_cooldown = (boss.damage_cooldown - dt).max(0.0);
        if !boss.coop_scaled {
            boss.coop_scaled = true;
            if players > 1 {
                let scaled = crate::boss_strikes::scale_coop_hp(boss.max_hp, players, 0.33);
                boss.hp = scaled;
                boss.max_hp = scaled;
            }
        }
    }
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();
    let hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    let piloted_tank = clock
        .buffs
        .as_deref()
        .and_then(|b| b.tank_bro.piloting)
        .is_some();
    let hero_invuln = clock.buffs.as_deref().is_some_and(|b| b.is_invulnerable());
    let hero_positions: Vec<Vec2> = player_q
        .iter()
        .filter(|(_, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.as_deref().is_some_and(|l| l.dead)
        })
        .map(|(tf, _, _)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
        .collect();
    let nearest_hero = |pos: Vec2| -> Option<Vec2> {
        hero_positions
            .iter()
            .copied()
            .min_by(|a, b| a.distance_squared(pos).total_cmp(&b.distance_squared(pos)))
    };
    let mut rotor_kill_positions: Vec<Vec2> = Vec::new();

    // 1) Bullets & explosions vs `MookTruck` and `Terrorcopter`.
    for (be, mut bullet, btf) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = bullet.def.damage.max(1);
        let mut consumed = false;
        for (mut tr, ttf) in &mut trucks {
            if tr.is_hit(ttf, bp) {
                tr.hurt(dmg);
                emit_sfx(&mut io.sfx, Sfx::TileBreakStone);
                emit_vfx(&mut io.vfx, VfxEvent::BarrelSparks { pos: bp });
                bullet.pierce_left -= 1;
                consumed = bullet.pierce_left <= 0;
                break;
            }
        }
        if consumed {
            end_shot(&mut commands, &mut io.sfx, &mut io.vfx, be, &bullet, bp);
            continue;
        }
        for (mut boss, bpos_tf, _) in &mut bosses {
            if boss.is_hit(&bpos_tf, bp) {
                boss.hurt(dmg);
                emit_sfx(&mut io.sfx, Sfx::TileBreakStone);
                emit_vfx(&mut io.vfx, VfxEvent::BarrelSparks { pos: bp });
                bullet.pierce_left -= 1;
                consumed = bullet.pierce_left <= 0;
                break;
            }
        }
        if consumed {
            end_shot(&mut commands, &mut io.sfx, &mut io.vfx, be, &bullet, bp);
        }
    }

    for boom in &blasts {
        for (mut tr, ttf) in &mut trucks {
            if !tr.dead && ttf.translation.truncate().distance(boom.pos) <= boom.radius + 32.0 {
                tr.hp -= boom.damage;
            }
        }
        for (mut boss, btf, _) in &mut bosses {
            if !boss.dead && btf.translation.truncate().distance(boom.pos) <= boom.radius + 20.0 {
                boss.hurt(boom.damage);
            }
        }
    }

    // 2) `Terrorcopter` (`Mookopter`) boss AI, minigun, carpet bombs, HP bar & crash finale.
    let world_size = io.grid.world_size();
    for (mut boss, mut tf, mut sp) in &mut bosses {
        boss.rotor_time += dt;
        let pos = tf.translation.truncate();

        // Spawn top-of-screen Boss HP bar once alerted by ANY living hero within view.
        if !boss.alerted
            && hero_positions
                .iter()
                .any(|hf| (hf.x - pos.x).abs() <= 260.0)
        {
            boss.alerted = true;
        }
        if boss.alerted && !boss.hp_bar_spawned && !boss.dead {
            boss.hp_bar_spawned = true;
            if let (Ok(cam), Some(hud)) = (cam_q.single(), io.hud.as_deref()) {
                let bar_w = 180.0;
                commands.entity(cam).with_children(|p| {
                    p.spawn((
                        Transform::from_xyz(0.0, 108.0, 520.0),
                        Visibility::Inherited,
                        BossHpBarRoot,
                    ))
                    .with_children(|bar| {
                        bar.spawn((
                            Sprite {
                                image: hud.white.clone(),
                                color: Color::srgba(0.04, 0.04, 0.08, 0.88),
                                custom_size: Some(Vec2::new(bar_w + 6.0, 12.0)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, 0.0, 0.0),
                        ));
                        bar.spawn((
                            Sprite {
                                image: hud.white.clone(),
                                color: Color::srgb(0.92, 0.12, 0.14),
                                custom_size: Some(Vec2::new(bar_w, 7.0)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, 0.0, 0.2),
                            BossHpBarFill { full_w: bar_w },
                        ));
                        bar.spawn((
                            Text2d::new("TERRORCOPTER"),
                            TextFont {
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.90, 0.25)),
                            Transform::from_xyz(0.0, 11.0, 0.4).with_scale(Vec3::splat(0.45)),
                        ));
                    });
                });
            }
        }

        // Sync Boss HP bar fill width.
        let frac = (boss.hp.max(0) as f32 / boss.max_hp.max(1) as f32).clamp(0.0, 1.0);
        for (fill, mut fsp, mut ftf) in &mut rotors.p2() {
            let w = (fill.full_w * frac).max(0.0);
            fsp.custom_size = Some(Vec2::new(w, 7.0));
            ftf.translation.x = -fill.full_w * 0.5 + w * 0.5;
        }

        // Death transition (`Mookopter.Death` + `MinibossEndCheck`).
        if !boss.dead && boss.hp <= 0 {
            boss.dead = true;
            boss.vel = Vec2::new(boss.facing * 45.0, -40.0);
            sp.rect = Some(Rect::new(9.0 * 80.0, 0.0, 10.0 * 80.0, 64.0));
            for (_, mut vis) in &mut rotors.p0() {
                *vis = Visibility::Hidden;
            }
            for (_, mut vis) in &mut rotors.p1() {
                *vis = Visibility::Hidden;
            }
            for bar_e in &rotors.p3() {
                commands.entity(bar_e).try_despawn();
            }
            emit_sfx(&mut io.sfx, Sfx::SatanDeath);
            emit_sfx(&mut io.sfx, Sfx::Explosion);
            if let Some(wrecks) = io.wrecks.as_deref_mut() {
                let feet = tf.translation.truncate() - Vec2::new(0.0, 20.0);
                wrecks.write(wreck_at(feet).giving_grace());
                commands.spawn(WRECK_FIRE.at(feet));
            }
        }

        if boss.dead {
            if let Some(end) = io.extraction.as_deref_mut() {
                end.finish_miniboss(pos);
            }
            // Fall to the ground smoking and blow up 15 times.
            if !boss.crashed {
                boss.vel.y = (boss.vel.y - GRAVITY * 0.5 * dt).max(-260.0);
                let (moved, _, hit_y) = move_and_collide(
                    &io.grid,
                    pos - Vec2::new(0.0, 20.0),
                    Vec2::new(28.0, 16.0),
                    boss.vel * dt,
                );
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + 20.0;
                if hit_y && boss.vel.y < 0.0 {
                    boss.crashed = true;
                    boss.vel = Vec2::ZERO;
                }
            }
            boss.death_blast_timer += dt;
            if boss.death_blasts_left > 0 && boss.death_blast_timer >= 0.2 {
                boss.death_blast_timer = 0.0;
                boss.death_blasts_left -= 1;
                let idx = boss.death_blasts_left as f32;
                let off = Vec2::new((idx * 2.3).sin() * 28.0, (idx * 3.1).cos() * 18.0);
                io.booms.write(Explosion {
                    pos: tf.translation.truncate() + off,
                    radius: 36.0,
                    damage: 25,
                    ..default()
                });
                emit_sfx(&mut io.sfx, Sfx::Explosion);
            }
            continue;
        }

        // Spin main & tail rotors.
        let rframe = ((boss.rotor_time / 0.02) as usize) % 4;
        for (mut rsp, _) in &mut rotors.p0() {
            rsp.rect = Some(Rect::new(
                rframe as f32 * 96.0,
                0.0,
                (rframe + 1) as f32 * 96.0,
                16.0,
            ));
        }
        for (mut ttf, _) in &mut rotors.p1() {
            ttf.rotate_z(3000.0_f32.to_radians() * dt);
            ttf.translation.x = if boss.facing < 0.0 { 34.0 } else { -34.0 };
        }

        // Damage smoke below 50% HP.
        if boss.hp * 2 < boss.max_hp {
            boss.smoke_timer += dt;
            if boss.smoke_timer >= 0.14 {
                boss.smoke_timer = 0.0;
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::RocketSmoke {
                        pos: pos + Vec2::new(0.0, 18.0),
                    },
                );
            }
        }

        // `RotorHitUnits`: overhead spinning blades kill any touched hero on contact.
        if !piloted_tank && !hero_invuln {
            for &hf in &hero_positions {
                if (hf.x - pos.x).abs() <= 20.0 && (hf.y + 10.0 - (pos.y + 32.0)).abs() <= 10.0 {
                    rotor_kill_positions.push(pos);
                }
            }
        }

        if !boss.alerted {
            continue;
        }

        // Authentic `MookopterPolyAI` sweeping pattern!
        let min_x = (boss.home.x - 140.0).max(64.0);
        let max_x = (boss.home.x + 140.0).min((world_size.x - 64.0).max(64.0));
        let high_y = (boss.home.y + 24.0).min(world_size.y - 48.0);
        let low_y = (ground_top_at(&io.grid, pos) + 46.0).min(high_y - 16.0);
        boss.phase_timer -= dt;
        match boss.phase {
            KopterPhase::Hovering => {
                boss.target = Vec2::new(boss.home.x, high_y);
                if boss.phase_timer <= 0.0 {
                    boss.phase = KopterPhase::MovingLeft;
                    boss.phase_timer = 2.6;
                    boss.bomb_timer = 0.4;
                }
            }
            KopterPhase::MovingLeft => {
                boss.facing = -1.0;
                boss.target = Vec2::new(min_x, high_y);
                // Carpet-bomb pass (`UseSpecial` every `0.45 s`).
                boss.bomb_timer -= dt;
                if boss.bomb_timer <= 0.0 {
                    boss.bomb_timer = if hard { 0.36 } else { 0.50 };
                    spawn_enemy_bomb(
                        &mut commands,
                        io.sprites.as_deref(),
                        pos + Vec2::new(-14.0, -8.0),
                        -60.0,
                    );
                    emit_sfx(&mut io.sfx, Sfx::Cannon);
                }
                if (pos.x - min_x).abs() <= 16.0 || boss.phase_timer <= 0.0 {
                    boss.phase = KopterPhase::StrafingLeft;
                    boss.phase_timer = 2.1;
                    boss.burst_left = 8;
                    boss.fire_timer = 0.35;
                }
            }
            KopterPhase::StrafingLeft => {
                boss.facing = 1.0;
                let target_hero = nearest_hero(pos);
                let aim_y = target_hero
                    .map(|hf| (hf.y + 26.0).clamp(low_y, high_y))
                    .unwrap_or(low_y);
                boss.target = Vec2::new(min_x, aim_y);
                boss.fire_timer -= dt;
                if boss.burst_left > 0 && boss.fire_timer <= 0.0 {
                    boss.burst_left -= 1;
                    boss.fire_timer = if hard { 0.075 } else { 0.10 };
                    fire_boss_bullet(
                        &mut commands,
                        io.sprites.as_deref(),
                        pos,
                        target_hero,
                        1.0,
                        &mut io.sfx,
                        &mut io.vfx,
                    );
                }
                if boss.phase_timer <= 0.0 {
                    boss.phase = KopterPhase::MovingRight;
                    boss.phase_timer = 2.6;
                    boss.bomb_timer = 0.4;
                }
            }
            KopterPhase::MovingRight => {
                boss.facing = 1.0;
                boss.target = Vec2::new(max_x, high_y);
                boss.bomb_timer -= dt;
                if boss.bomb_timer <= 0.0 {
                    boss.bomb_timer = if hard { 0.36 } else { 0.50 };
                    spawn_enemy_bomb(
                        &mut commands,
                        io.sprites.as_deref(),
                        pos + Vec2::new(14.0, -8.0),
                        60.0,
                    );
                    emit_sfx(&mut io.sfx, Sfx::Cannon);
                }
                if (pos.x - max_x).abs() <= 16.0 || boss.phase_timer <= 0.0 {
                    boss.phase = KopterPhase::StrafingRight;
                    boss.phase_timer = 2.1;
                    boss.burst_left = 8;
                    boss.fire_timer = 0.35;
                }
            }
            KopterPhase::StrafingRight => {
                boss.facing = -1.0;
                let target_hero = nearest_hero(pos);
                let aim_y = target_hero
                    .map(|hf| (hf.y + 26.0).clamp(low_y, high_y))
                    .unwrap_or(low_y);
                boss.target = Vec2::new(max_x, aim_y);
                boss.fire_timer -= dt;
                if boss.burst_left > 0 && boss.fire_timer <= 0.0 {
                    boss.burst_left -= 1;
                    boss.fire_timer = if hard { 0.075 } else { 0.10 };
                    fire_boss_bullet(
                        &mut commands,
                        io.sprites.as_deref(),
                        pos,
                        target_hero,
                        -1.0,
                        &mut io.sfx,
                        &mut io.vfx,
                    );
                }
                if boss.phase_timer <= 0.0 {
                    boss.phase = KopterPhase::MovingLeft;
                    boss.phase_timer = 2.6;
                    boss.bomb_timer = 0.4;
                }
            }
        }

        // Exact `Mookopter.RunMovement` spring-damped flight (`* 20`, `* (1 - 5*dt)`).
        let diff = boss.target - pos;
        boss.vel += diff * (dt * 12.0);
        boss.vel *= (1.0 - dt * 5.0).clamp(0.0, 1.0);
        let max_spd = 135.0;
        boss.vel.x = boss.vel.x.clamp(-max_spd, max_spd);
        boss.vel.y = boss.vel.y.clamp(-95.0, 95.0);
        let next = pos + boss.vel * dt;
        let floor_y = ground_top_at(&io.grid, next) + 28.0;
        tf.translation.x = next.x.clamp(48.0, (world_size.x - 48.0).max(48.0));
        tf.translation.y = next.y.max(floor_y).min((world_size.y - 40.0).max(floor_y));
        sp.flip_x = boss.facing > 0.0;
    }

    // 4) Falling `EnemyBomb` projectiles from Terrorcopter carpet runs.
    for (be, mut bomb, mut tf) in &mut bombs {
        bomb.life -= dt;
        bomb.vel.y = (bomb.vel.y - GRAVITY * 0.45 * dt).max(-260.0);
        let next = tf.translation.truncate() + bomb.vel * dt;
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        let tx = ((next.x + TILE * 0.5) / TILE).floor() as i32;
        let ty = ((next.y + TILE * 0.5) / TILE).floor() as i32;
        let hit_hero = hero_positions.iter().any(|hf| hf.distance(next) <= 14.0);
        if bomb.life <= 0.0 || io.grid.is_solid(tx, ty) || hit_hero || next.y < -32.0 {
            commands.entity(be).try_despawn();
            io.booms.write(Explosion {
                pos: next,
                radius: 26.0,
                damage: 25,
                units: UnitBlast::new(39.0, 34.6, GRENADE_FORCE, GRENADE_LIFT),
                ..default()
            });
            io.enemy_booms.write(EnemyExplosion {
                pos: next,
                radius: 26.0,
                damage: 25,
            });
            emit_sfx(&mut io.sfx, Sfx::Explosion);
            let (pos, strength) = (next, 0.2);
            emit_vfx(&mut io.vfx, VfxEvent::HotFlash { pos, strength });
        }
    }

    for rotor_pos in rotor_kill_positions {
        for (tf, intro, life) in &mut player_q {
            if intro.is_some_and(|i| i.pending) {
                continue;
            }
            let hf = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if (hf.x - rotor_pos.x).abs() <= 22.0
                && (hf.y + 10.0 - (rotor_pos.y + 32.0)).abs() <= 12.0
                && let Some(mut life) = life
                && !life.dead
                && life.invuln <= 0.0
            {
                life.dead = true;
                life.timer = 1.8;
                life.hit_applied = false;
            }
        }
    }
}

fn spawn_enemy_bomb(commands: &mut Commands, sprites: Option<&DoodadSprites>, pos: Vec2, vx: f32) {
    let img = sprites.map(|s| s.bullet.clone()).unwrap_or_default();
    commands.spawn((
        EnemyBomb {
            vel: Vec2::new(vx, -20.0),
            life: 3.0,
        },
        Sprite {
            image: img,
            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
            custom_size: Some(Vec2::splat(14.0)),
            color: Color::srgb(1.0, 0.35, 0.15),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_ENEMY_BULLET + 0.15),
    ));
}

fn fire_boss_bullet(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    boss_pos: Vec2,
    hero_feet: Option<Vec2>,
    facing: f32,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    let muzzle = boss_pos + Vec2::new(facing * 26.0, -6.0);
    let dir = hero_feet
        .map(|hf| (hf + Vec2::new(0.0, 10.0) - muzzle).normalize_or_zero())
        .filter(|d| d.length_squared() > 0.1)
        .unwrap_or(Vec2::new(facing, -0.15).normalize());
    let img = sprites.map(|s| s.bullet.clone()).unwrap_or_default();
    commands.spawn((
        EnemyBullet {
            vel: dir * 320.0,
            life: 1.5,
        },
        Sprite {
            image: img,
            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
            custom_size: Some(Vec2::splat(13.0)),
            color: Color::srgb(1.0, 0.65, 0.25),
            flip_x: dir.x < 0.0,
            ..default()
        },
        Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET + 0.05),
    ));
    emit_sfx(sfx, Sfx::Rifle);
    emit_vfx(
        vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing,
        },
    );
}
